use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use async_imap::extensions::idle::IdleResponse;
use async_imap::imap_proto::{
    AttributeValue, MailboxDatum, MailboxListData, Outcome, RequestId, Response, ResponseCode,
    Status,
};
use async_imap::types::{Flag, NameAttribute};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;

use crate::folder_name;
use crate::message::Flags;
use crate::net::{self, CLOSED, KeptOpen, RESPONSE_TIMEOUT, Refused};

pub trait Wire: AsyncRead + AsyncWrite + Unpin + fmt::Debug + Send + Sync {
    fn wait_at_most(&mut self, patience: Option<Duration>);
}

impl<S: AsyncRead + AsyncWrite + Unpin + fmt::Debug + Send + Sync> Wire for KeptOpen<S> {
    fn wait_at_most(&mut self, patience: Option<Duration>) {
        KeptOpen::wait_at_most(self, patience);
    }
}

pub type Session = async_imap::Session<Box<dyn Wire>>;

pub const INBOX: &str = "INBOX";
const INTERNAL_DATE: &str = "%d-%b-%Y %H:%M:%S %z";
const UNAVAILABLE: &str = "[UNAVAILABLE]";
const MAY_CREATE: &str = "\\*";

#[derive(Debug)]
pub struct CredentialError(pub String);

impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CredentialError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Special {
    Sent,
    Drafts,
    Junk,
    Trash,
    Archive,
    All,
}

#[derive(Debug, Clone)]
pub struct Folder {
    pub name: String,
    pub delimiter: Option<String>,
    pub selectable: bool,
    pub special: Option<Special>,
}

impl Folder {
    pub fn is_inbox(&self) -> bool {
        self.name.eq_ignore_ascii_case(INBOX)
    }

    pub fn local_path(&self) -> Result<PathBuf> {
        folder_name::local_path(&self.name, self.delimiter.as_deref())
    }

    pub fn shown(&self) -> Result<String> {
        folder_name::shown(&self.name, self.delimiter.as_deref())
    }

    pub fn is_at(&self, local: &str) -> bool {
        self.local_path()
            .is_ok_and(|path| path.to_string_lossy() == local)
    }
}

#[derive(Debug, Default)]
pub struct Mailbox {
    pub uid_validity: Option<u32>,
    pub exists: u32,
    pub keywords: bool,
}

pub struct RawMessage {
    pub uid: u32,
    pub flags: Flags,
    pub received: i64,
    pub size: u64,
    pub body: Vec<u8>,
}

pub async fn connect(host: &str, port: u16, username: &str, password: &str) -> Result<Session> {
    let tls = net::tls(host, net::tcp(host, port).await?).await?;
    login(Box::new(KeptOpen::new(tls)), username, password).await
}

async fn login(wire: Box<dyn Wire>, username: &str, password: &str) -> Result<Session> {
    let mut client = async_imap::Client::new(wire);
    client
        .read_response()
        .await
        .context("reading the server greeting")?
        .context(CLOSED)?;
    client
        .login(username, password)
        .await
        .map_err(|(err, _)| match err {
            async_imap::error::Error::No(info) | async_imap::error::Error::Bad(info) => {
                let failed = format!("login as {username} failed: {}", server_words(&info));
                if info.contains(UNAVAILABLE) {
                    anyhow!(failed)
                } else {
                    CredentialError(failed).into()
                }
            }
            err => anyhow!("login as {username} failed: {err}"),
        })
}

pub async fn idle(
    mut session: Session,
    known: Option<u32>,
    limit: Duration,
) -> Result<(Session, bool)> {
    let exists = examine(&mut session, INBOX).await?.exists;
    if known.is_some_and(|known| known != exists) {
        return Ok((session, true));
    }
    session.as_mut().wait_at_most(None);
    let mut handle = session.idle();
    timeout(RESPONSE_TIMEOUT, handle.init())
        .await
        .context("IDLE")?
        .context("IDLE")?;
    let (waiting, _stop) = handle.wait();
    let response = match timeout(limit, waiting).await {
        Ok(response) => response.context("IDLE")?,
        Err(_) => IdleResponse::Timeout,
    };
    if response == IdleResponse::ManualInterrupt {
        bail!("IDLE: {CLOSED}");
    }
    let mut session = timeout(RESPONSE_TIMEOUT, handle.done())
        .await
        .context("DONE")?
        .context("DONE")?;
    session.as_mut().wait_at_most(Some(RESPONSE_TIMEOUT));
    Ok((session, matches!(response, IdleResponse::NewData(_))))
}

fn server_words(info: &str) -> &str {
    let quoted = |start: &str, end: &str| info.split_once(start)?.1.strip_suffix(end);
    quoted("information: Some(\"", "\") }")
        .or_else(|| quoted("info: Some(\"", "\")"))
        .unwrap_or(info)
}

enum Answer {
    Done,
    Refused(String),
    GoOn,
}

async fn answer(
    session: &mut Session,
    label: &'static str,
    tag: &RequestId,
    mut each: impl FnMut(&Response<'_>),
) -> Result<Answer> {
    loop {
        let response = session
            .read_response()
            .await
            .context(label)?
            .with_context(|| format!("{label}: {CLOSED}"))?;
        match response.parsed() {
            Response::Done {
                tag: done,
                status,
                outcome,
            } if done == tag => {
                return Ok(match status {
                    Status::Ok => Answer::Done,
                    _ => Answer::Refused(words(outcome)),
                });
            }
            Response::Data {
                status: Status::Bye,
                outcome,
            } => bail!("{label}: {CLOSED}: {}", words(outcome)),
            Response::Continue { .. } => return Ok(Answer::GoOn),
            other => each(other),
        }
    }
}

async fn answered(
    session: &mut Session,
    label: &'static str,
    command: &str,
    each: impl FnMut(&Response<'_>),
) -> Result<Option<String>> {
    let tag = session.run_command(command).await.context(label)?;
    match answer(session, label, &tag, each).await? {
        Answer::Done => Ok(None),
        Answer::Refused(words) => Ok(Some(words)),
        Answer::GoOn => bail!("{label}: the server waits for more"),
    }
}

fn words(outcome: &Outcome<'_>) -> String {
    outcome
        .information
        .as_deref()
        .unwrap_or("no reason given")
        .to_string()
}

async fn query(
    session: &mut Session,
    label: &'static str,
    command: &str,
    each: impl FnMut(&Response<'_>),
) -> Result<()> {
    match answered(session, label, command, each).await? {
        None => Ok(()),
        Some(refusal) => bail!("{label}: {refusal}"),
    }
}

async fn change(session: &mut Session, label: &'static str, command: &str) -> Result<()> {
    match answered(session, label, command, |_| {}).await? {
        None => Ok(()),
        Some(words) => Err(refusal(label, &words)),
    }
}

fn refusal(command: &str, words: &str) -> anyhow::Error {
    let failed = format!("{command}: {words}");
    if words.contains(UNAVAILABLE) {
        anyhow!(failed)
    } else {
        Refused(failed).into()
    }
}

pub async fn list_folders(session: &mut Session) -> Result<Vec<Folder>> {
    let mut folders = Vec::new();
    query(session, "LIST", "LIST \"\" *", |response| {
        folders.extend(folder_of(response));
    })
    .await?;
    Ok(folders)
}

fn folder_of(response: &Response<'_>) -> Option<Folder> {
    let Response::MailboxData(MailboxDatum::List(MailboxListData {
        name_attributes,
        delimiter,
        name,
    })) = response
    else {
        return None;
    };
    Some(Folder {
        name: name.to_string(),
        delimiter: delimiter.as_deref().map(str::to_string),
        selectable: !name_attributes
            .iter()
            .any(|a| matches!(a, NameAttribute::NoSelect)),
        special: name_attributes.iter().find_map(special_of),
    })
}

fn special_of(attribute: &NameAttribute) -> Option<Special> {
    match attribute {
        NameAttribute::Sent => Some(Special::Sent),
        NameAttribute::Drafts => Some(Special::Drafts),
        NameAttribute::Junk => Some(Special::Junk),
        NameAttribute::Trash => Some(Special::Trash),
        NameAttribute::Archive => Some(Special::Archive),
        NameAttribute::All => Some(Special::All),
        _ => None,
    }
}

pub async fn examine(session: &mut Session, name: &str) -> Result<Mailbox> {
    open(session, "EXAMINE", name).await
}

pub async fn select(session: &mut Session, name: &str) -> Result<Mailbox> {
    open(session, "SELECT", name).await
}

async fn open(session: &mut Session, label: &'static str, name: &str) -> Result<Mailbox> {
    let mut mailbox = Mailbox::default();
    let command = format!("{label} {}", quoted(name)?);
    let refused = answered(session, label, &command, |response| match response {
        Response::MailboxData(MailboxDatum::Exists(count)) => mailbox.exists = *count,
        Response::Data {
            status: Status::Ok,
            outcome,
        } => match &outcome.code {
            Some(ResponseCode::UidValidity(uid_validity)) => {
                mailbox.uid_validity = Some(*uid_validity);
            }
            Some(ResponseCode::PermanentFlags(flags)) => {
                mailbox.keywords = flags.iter().any(|flag| flag == MAY_CREATE);
            }
            _ => {}
        },
        _ => {}
    })
    .await?;
    match refused {
        None => Ok(mailbox),
        Some(words) => Err(refusal(&format!("{label} {name}"), &words)),
    }
}

fn quoted(name: &str) -> Result<String> {
    if name.contains(['\r', '\n']) {
        bail!("a folder name cannot hold a line break");
    }
    Ok(format!(
        "\"{}\"",
        name.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

pub async fn status(session: &mut Session, name: &str) -> Result<async_imap::types::Mailbox> {
    session
        .status(name, "(UIDNEXT UIDVALIDITY)")
        .await
        .map_err(|err| refused_or(err, &format!("STATUS {name}")))
}

pub async fn create(session: &mut Session, name: &str) -> Result<()> {
    session
        .create(name)
        .await
        .map_err(|err| refused_or(err, &format!("CREATE {name}")))
}

pub async fn subscribe(session: &mut Session, name: &str) -> Result<()> {
    session
        .subscribe(name)
        .await
        .map_err(|err| refused_or(err, &format!("SUBSCRIBE {name}")))
}

pub async fn move_uids(session: &mut Session, uids: &[u32], name: &str) -> Result<()> {
    let set = uid_set(uids);
    if can(session, "MOVE").await? {
        return session
            .uid_mv(set, name)
            .await
            .map_err(|err| refused_or(err, &format!("UID MOVE {name}")));
    }
    session
        .uid_copy(set, name)
        .await
        .map_err(|err| refused_or(err, &format!("UID COPY {name}")))?;
    expunge(session, uids).await
}

async fn can(session: &mut Session, capability: &str) -> Result<bool> {
    let capabilities = session.capabilities().await.context("CAPABILITY")?;
    Ok(capabilities.has_str(capability))
}

fn refused_or(err: async_imap::error::Error, command: &str) -> anyhow::Error {
    match err {
        async_imap::error::Error::No(info) | async_imap::error::Error::Bad(info) => {
            refusal(command, server_words(&info))
        }
        err => anyhow::Error::new(err).context(command.to_string()),
    }
}

pub fn uid_set(uids: &[u32]) -> String {
    let mut sorted = uids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for uid in sorted {
        match runs.last_mut() {
            Some((_, last)) if *last == uid - 1 => *last = uid,
            _ => runs.push((uid, uid)),
        }
    }
    runs.iter()
        .map(|&(first, last)| {
            if first == last {
                first.to_string()
            } else {
                format!("{first}:{last}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub async fn store(session: &mut Session, uids: &[u32], flags: &str) -> Result<()> {
    let command = format!("UID STORE {} {flags}", uid_set(uids));
    change(session, "UID STORE", &command).await
}

pub async fn append(session: &mut Session, name: &str, flags: &str, message: &[u8]) -> Result<()> {
    let label = "APPEND";
    let command = format!("{label} {} {flags} {{{}}}", quoted(name)?, message.len());
    let tag = session.run_command(command).await.context(label)?;
    let mut answered = answer(session, label, &tag, |_| {}).await?;
    let asked = matches!(answered, Answer::GoOn);
    if asked {
        let wire = session.as_mut();
        wire.write_all(message).await.context(label)?;
        wire.write_all(b"\r\n").await.context(label)?;
        wire.flush().await.context(label)?;
        answered = answer(session, label, &tag, |_| {}).await?;
    }
    match answered {
        Answer::Done if asked => Ok(()),
        Answer::Refused(words) => Err(refusal(&format!("{label} {name}"), &words)),
        _ => bail!("{label} {name}: the server did not take the message"),
    }
}

pub async fn expunge(session: &mut Session, uids: &[u32]) -> Result<()> {
    store(session, uids, "+FLAGS.SILENT (\\Deleted)").await?;
    if can(session, "UIDPLUS").await? {
        let command = format!("UID EXPUNGE {}", uid_set(uids));
        change(session, "UID EXPUNGE", &command).await
    } else {
        change(session, "EXPUNGE", "EXPUNGE").await
    }
}

pub async fn fetch_flags(session: &mut Session, uids: &str) -> Result<BTreeMap<u32, Flags>> {
    let mut map = BTreeMap::new();
    let command = format!("UID FETCH {uids} (FLAGS)");
    query(session, "UID FETCH FLAGS", &command, |response| {
        if let Response::Fetch(_, attributes) = response
            && let Some(uid) = uid_of(attributes)
        {
            map.insert(uid, flags_of(attributes));
        }
    })
    .await?;
    Ok(map)
}

pub async fn fetch_flags_of(session: &mut Session, uids: &[u32]) -> Result<BTreeMap<u32, Flags>> {
    if uids.is_empty() {
        return Ok(BTreeMap::new());
    }
    fetch_flags(session, &uid_set(uids)).await
}

pub async fn fetch_messages(
    session: &mut Session,
    uids: &[u32],
    each: impl FnMut(RawMessage) -> Result<()>,
) -> Result<()> {
    if uids.is_empty() {
        return Ok(());
    }
    fetch_bodies(session, &uid_set(uids), each).await
}

pub async fn fetch_from(
    session: &mut Session,
    first: u32,
    mut each: impl FnMut(RawMessage) -> Result<()>,
) -> Result<()> {
    fetch_bodies(session, &format!("{first}:*"), |message| {
        if message.uid < first {
            return Ok(());
        }
        each(message)
    })
    .await
}

async fn fetch_bodies(
    session: &mut Session,
    set: &str,
    mut each: impl FnMut(RawMessage) -> Result<()>,
) -> Result<()> {
    let mut taken = Ok(());
    let command = format!("UID FETCH {set} (UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[])");
    query(session, "UID FETCH", &command, |response| {
        if taken.is_ok()
            && let Response::Fetch(_, attributes) = response
            && let Some(message) = message_of(attributes)
        {
            taken = each(message);
        }
    })
    .await?;
    taken
}

fn message_of(attributes: &[AttributeValue<'_>]) -> Option<RawMessage> {
    let (mut received, mut size, mut body) = (0, None, None);
    for attribute in attributes {
        match attribute {
            AttributeValue::InternalDate(date) => received = seconds_of(date).unwrap_or(0),
            AttributeValue::Rfc822Size(octets) => size = Some(u64::from(*octets)),
            AttributeValue::BodySection {
                section: None,
                data: Some(data),
                ..
            } => body = Some(data),
            _ => {}
        }
    }
    let body = body?;
    Some(RawMessage {
        uid: uid_of(attributes)?,
        flags: flags_of(attributes),
        received,
        size: size.unwrap_or(body.len() as u64),
        body: body.to_vec(),
    })
}

fn seconds_of(internal_date: &str) -> Option<i64> {
    let time = jiff::fmt::strtime::parse(INTERNAL_DATE, internal_date).ok()?;
    Some(time.to_timestamp().ok()?.as_second())
}

fn uid_of(attributes: &[AttributeValue<'_>]) -> Option<u32> {
    attributes.iter().find_map(|attribute| match attribute {
        AttributeValue::Uid(uid) => Some(*uid),
        _ => None,
    })
}

fn flags_of(attributes: &[AttributeValue<'_>]) -> Flags {
    let mut flags = Flags::default();
    let names = attributes.iter().filter_map(|attribute| match attribute {
        AttributeValue::Flags(names) => Some(names),
        _ => None,
    });
    for name in names.flatten() {
        match Flag::from(name.as_ref()) {
            Flag::Seen => flags.seen = true,
            Flag::Answered => flags.answered = true,
            Flag::Flagged => flags.flagged = true,
            Flag::Draft => flags.draft = true,
            Flag::Custom(keyword) => flags.keywords.push(keyword.to_string()),
            _ => {}
        }
    }
    flags.keywords.sort();
    flags
}

#[cfg(test)]
mod tests {
    use std::ops::{Deref, DerefMut};
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
    use tokio::time::Instant;

    use super::*;

    type Script = Vec<(&'static str, &'static str)>;
    type Missing = Arc<Mutex<Vec<&'static str>>>;

    const DONE: &str = "TAG OK done\r\n";
    const LIST: &str = "LIST \"\" *";
    const FLAGS: &str = "UID FETCH 1:* (FLAGS)";
    const SEEN: &str = "+FLAGS.SILENT (\\Seen)";
    const KEEPALIVE: Duration = Duration::from_secs(120);
    const STILL_HERE: &[u8] = b"* OK Still here\r\n";
    const PLAIN: (&str, &str) = ("CAPABILITY", "* CAPABILITY IMAP4rev1\r\nTAG OK done\r\n");

    struct Scripted {
        session: Option<Session>,
        missing: Missing,
    }

    impl Deref for Scripted {
        type Target = Session;

        fn deref(&self) -> &Session {
            self.session.as_ref().unwrap()
        }
    }

    impl DerefMut for Scripted {
        fn deref_mut(&mut self) -> &mut Session {
            self.session.as_mut().unwrap()
        }
    }

    impl Drop for Scripted {
        fn drop(&mut self) {
            let missing = self.missing.lock().unwrap();
            if !std::thread::panicking() {
                assert!(missing.is_empty(), "never sent: {missing:?}");
            }
        }
    }

    async fn logged_in(script: &[(&'static str, &'static str)]) -> Scripted {
        let missing: Missing =
            Arc::new(Mutex::new(script.iter().map(|(asked, _)| *asked).collect()));
        let (client, server) = tokio::io::duplex(4096);
        tokio::spawn(serve(server, script.to_vec(), missing.clone()));
        let session = login(Box::new(KeptOpen::new(client)), "me", "secret").await;
        Scripted {
            session: Some(session.unwrap()),
            missing,
        }
    }

    async fn serve(stream: DuplexStream, script: Script, missing: Missing) {
        let (reading, mut writing) = tokio::io::split(stream);
        let mut lines = BufReader::new(reading).lines();
        let mut reply = "* OK ready\r\n".to_string();
        let mut waiting: Option<String> = None;
        loop {
            if writing.write_all(reply.as_bytes()).await.is_err() || reply.is_empty() {
                return;
            }
            let line = loop {
                match timeout(KEEPALIVE, lines.next_line()).await {
                    Ok(Ok(Some(line))) => break line,
                    Ok(_) => return,
                    Err(_) => writing.write_all(STILL_HERE).await.unwrap(),
                }
            };
            let (tag, command) = match waiting.take() {
                Some(tag) => (tag, line),
                None => {
                    let (tag, command) = line.split_once(' ').unwrap();
                    (tag.to_string(), command.to_string())
                }
            };
            missing.lock().unwrap().retain(|asked| *asked != command);
            let scripted = script.iter().find(|(asked, _)| *asked == command);
            reply = match scripted {
                Some((_, reply)) if reply.contains("TAG") => reply.replace("TAG", &tag),
                Some((_, go_on)) if go_on.starts_with('+') => {
                    waiting = Some(tag);
                    go_on.to_string()
                }
                Some((_, cut_off)) => {
                    let _ = writing.write_all(cut_off.as_bytes()).await;
                    return;
                }
                None if command.starts_with("LOGIN ") => DONE.replace("TAG", &tag),
                None => return,
            };
        }
    }

    fn words(err: &anyhow::Error) -> String {
        format!("{err:#}")
    }

    #[test]
    fn a_uid_set_writes_consecutive_uids_as_ranges() {
        assert_eq!(uid_set(&[]), "");
        assert_eq!(uid_set(&[4]), "4");
        assert_eq!(uid_set(&[9, 1, 2, 3, 5, 6, 2, 12]), "1:3,5:6,9,12");
        assert_eq!(
            uid_set(&[0, u32::MAX - 1, u32::MAX]),
            format!("0,{}:{}", u32::MAX - 1, u32::MAX)
        );
    }

    #[tokio::test]
    async fn folders_are_listed_with_their_markings() {
        let listed = "* LIST (\\HasNoChildren) \"/\" INBOX\r\n\
                      A9999 NO left over from another command\r\n\
                      * NO a warning\r\n\
                      * LIST (\\HasNoChildren \\Sent) \"/\" Sent\r\n\
                      * LIST (\\Noselect \\HasChildren) \"/\" \"[Gmail]\"\r\n\
                      TAG OK done\r\n";
        let mut session = logged_in(&[(LIST, listed)]).await;
        let folders = list_folders(&mut session).await.unwrap();
        let folders: Vec<_> = folders
            .iter()
            .map(|folder| {
                (
                    folder.name.as_str(),
                    folder.delimiter.as_deref(),
                    folder.selectable,
                    folder.special,
                )
            })
            .collect();
        assert_eq!(
            folders,
            [
                ("INBOX", Some("/"), true, None),
                ("Sent", Some("/"), true, Some(Special::Sent)),
                ("[Gmail]", Some("/"), false, None),
            ]
        );
    }

    #[tokio::test]
    async fn a_refused_list_is_an_error_and_never_an_empty_list() {
        for refusal in [
            "TAG NO Temporary failure\r\n",
            "TAG BAD Temporary failure\r\n",
        ] {
            let mut session = logged_in(&[(LIST, refusal)]).await;
            let err = list_folders(&mut session).await.unwrap_err();
            assert_eq!(words(&err), "LIST: Temporary failure");
            assert!(!err.is::<Refused>());
        }
    }

    #[tokio::test]
    async fn a_list_the_server_hangs_up_on_is_an_error() {
        for cut_off in ["", "* LIST (\\HasNoChildren) \"/\" INBOX\r\n"] {
            let mut session = logged_in(&[(LIST, cut_off)]).await;
            let err = list_folders(&mut session).await.unwrap_err();
            assert_eq!(words(&err), format!("LIST: {CLOSED}"));
        }
        let mut session = logged_in(&[(LIST, "* BYE Disconnected for inactivity.\r\n")]).await;
        let err = list_folders(&mut session).await.unwrap_err();
        assert_eq!(
            words(&err),
            format!("LIST: {CLOSED}: Disconnected for inactivity.")
        );
    }

    #[tokio::test]
    async fn a_folder_the_server_hangs_up_on_while_it_opens_is_an_error() {
        let cut_off = "* OK [UIDVALIDITY 7] UIDs valid\r\n";
        let mut session = logged_in(&[("EXAMINE \"INBOX\"", cut_off)]).await;
        let err = examine(&mut session, INBOX).await.unwrap_err();
        assert!(words(&err).ends_with(CLOSED), "{err:#}");
    }

    #[tokio::test]
    async fn flags_come_by_uid_and_a_refused_or_cut_off_answer_is_an_error() {
        let fetched = "* 1 FETCH (UID 7 FLAGS (\\Seen $label1))\r\n\
                       * 2 FETCH (FLAGS (\\Flagged \\Draft) UID 9)\r\n\
                       * 3 FETCH (FLAGS (\\Seen))\r\n\
                       TAG OK done\r\n";
        let mut session = logged_in(&[(FLAGS, fetched)]).await;
        let flags = fetch_flags(&mut session, "1:*").await.unwrap();
        assert_eq!(flags.keys().copied().collect::<Vec<_>>(), [7, 9]);
        assert!(flags[&7].seen && !flags[&7].flagged);
        assert_eq!(flags[&7].keywords, ["$label1"]);
        assert!(flags[&9].flagged && flags[&9].draft && !flags[&9].seen);

        let mut session = logged_in(&[(FLAGS, "TAG NO Internal error\r\n")]).await;
        let err = fetch_flags(&mut session, "1:*").await.unwrap_err();
        assert_eq!(words(&err), "UID FETCH FLAGS: Internal error");
        assert!(!err.is::<Refused>());

        let cut_off = "* 1 FETCH (UID 7 FLAGS (\\Seen))\r\n";
        let mut session = logged_in(&[(FLAGS, cut_off)]).await;
        let err = fetch_flags(&mut session, "1:*").await.unwrap_err();
        assert_eq!(words(&err), format!("UID FETCH FLAGS: {CLOSED}"));
    }

    #[tokio::test]
    async fn nothing_is_asked_for_no_uids() {
        let mut session = logged_in(&[]).await;
        assert!(fetch_flags_of(&mut session, &[]).await.unwrap().is_empty());
        fetch_messages(&mut session, &[], |_| Ok(())).await.unwrap();
    }

    #[tokio::test]
    async fn a_message_comes_with_its_time_size_flags_and_body() {
        let fetch = "UID FETCH 7:8 (UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[])";
        let fetched = "* 1 FETCH (UID 7 FLAGS (\\Answered) \
                       INTERNALDATE \" 5-Jan-2026 09:03:07 +0100\" RFC822.SIZE 9 BODY[] {5}\r\n\
                       hello)\r\n\
                       * 2 FETCH (UID 8 FLAGS () BODY[] {2}\r\n\
                       hi)\r\n\
                       * 3 FETCH (FLAGS (\\Seen))\r\n\
                       TAG OK done\r\n";
        let mut session = logged_in(&[(fetch, fetched)]).await;
        let mut messages = Vec::new();
        fetch_messages(&mut session, &[7, 8], |message| {
            messages.push(message);
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].uid, 7);
        assert!(messages[0].flags.answered);
        assert_eq!(messages[0].received, 1_767_600_187);
        assert_eq!(messages[0].size, 9);
        assert_eq!(messages[0].body, b"hello");
        assert_eq!((messages[1].uid, messages[1].received), (8, 0));
        assert_eq!(messages[1].size, 2);
        assert_eq!(messages[1].body, b"hi");
        assert_eq!(seconds_of("17-Jul-1996 02:44:25 -0700"), Some(837_596_665));
        assert_eq!(seconds_of("yesterday"), None);

        let mut session = logged_in(&[(fetch, "TAG NO Internal error\r\n")]).await;
        let refused = fetch_messages(&mut session, &[7, 8], |_| Ok(())).await;
        assert!(refused.is_err());

        let mut session = logged_in(&[(fetch, fetched)]).await;
        let full = |_| bail!("the disk is full");
        let failed = fetch_messages(&mut session, &[7, 8], full).await;
        assert_eq!(words(&failed.unwrap_err()), "the disk is full");
    }

    #[tokio::test]
    async fn a_refused_change_is_refused_and_a_cut_off_one_fails() {
        let command = "UID STORE 4:5 +FLAGS.SILENT (\\Seen)";
        let mut session = logged_in(&[(command, DONE)]).await;
        store(&mut session, &[4, 5], SEEN).await.unwrap();

        let mut session = logged_in(&[(command, "TAG NO Mailbox is read-only\r\n")]).await;
        let err = store(&mut session, &[4, 5], SEEN).await.unwrap_err();
        assert!(err.is::<Refused>());
        assert_eq!(words(&err), "UID STORE: Mailbox is read-only");

        let mut session = logged_in(&[(command, "")]).await;
        let err = store(&mut session, &[4, 5], SEEN).await.unwrap_err();
        assert!(!err.is::<Refused>());
    }

    #[tokio::test]
    async fn a_refused_login_gives_the_servers_words() {
        let attempt = |reply: &'static str| async move {
            let (client, server) = tokio::io::duplex(4096);
            let script = vec![("LOGIN \"me\" \"secret\"", reply)];
            tokio::spawn(serve(server, script, Missing::default()));
            let logged_in = login(Box::new(KeptOpen::new(client)), "me", "secret").await;
            logged_in.map(drop).unwrap_err()
        };
        let err = attempt("TAG NO Invalid credentials\r\n").await;
        assert!(err.is::<CredentialError>());
        assert_eq!(words(&err), "login as me failed: Invalid credentials");
        let err = attempt("TAG NO [UNAVAILABLE] Try again later\r\n").await;
        assert!(!err.is::<CredentialError>());
        assert_eq!(
            words(&err),
            "login as me failed: [UNAVAILABLE] Try again later"
        );
    }

    #[tokio::test]
    async fn a_refusal_while_the_server_is_unavailable_is_no_last_word() {
        let down = "TAG NO [UNAVAILABLE] Temporary failure\r\n";
        let store_seen = "UID STORE 4 +FLAGS.SILENT (\\Seen)";
        let open = "SELECT \"INBOX\"";
        let mut session = logged_in(&[(store_seen, down), (open, down)]).await;
        let err = store(&mut session, &[4], SEEN).await.unwrap_err();
        assert!(!err.is::<Refused>());
        assert_eq!(words(&err), "UID STORE: [UNAVAILABLE] Temporary failure");
        let err = select(&mut session, INBOX).await.unwrap_err();
        assert!(!err.is::<Refused>());
        assert_eq!(words(&err), "SELECT INBOX: [UNAVAILABLE] Temporary failure");

        let gone = "TAG NO Mailbox doesn't exist\r\n";
        let mut session = logged_in(&[(open, gone)]).await;
        let err = select(&mut session, INBOX).await.unwrap_err();
        assert!(err.is::<Refused>());
    }

    #[tokio::test]
    async fn messages_are_expunged_by_uid_where_the_server_can() {
        let deleted = ("UID STORE 4 +FLAGS.SILENT (\\Deleted)", DONE);
        let with_uidplus = (
            "CAPABILITY",
            "* CAPABILITY IMAP4rev1 UIDPLUS\r\nTAG OK done\r\n",
        );
        let expunged = "* 1 EXPUNGE\r\nTAG OK done\r\n";

        let mut session = logged_in(&[deleted, with_uidplus, ("UID EXPUNGE 4", expunged)]).await;
        expunge(&mut session, &[4]).await.unwrap();

        let mut session = logged_in(&[deleted, PLAIN, ("EXPUNGE", expunged)]).await;
        expunge(&mut session, &[4]).await.unwrap();

        let refusal = ("UID EXPUNGE 4", "TAG NO Permission denied\r\n");
        let mut session = logged_in(&[deleted, with_uidplus, refusal]).await;
        let err = expunge(&mut session, &[4]).await.unwrap_err();
        assert!(err.is::<Refused>());
        assert_eq!(words(&err), "UID EXPUNGE: Permission denied");
    }

    #[tokio::test]
    async fn a_warning_while_a_folder_opens_is_no_refusal() {
        let opened = "* 12 EXISTS\r\n\
                      * NO [ALERT] Mailbox is at 95% of quota\r\n\
                      * OK [UIDVALIDITY 7] UIDs valid\r\n\
                      * OK [PERMANENTFLAGS (\\Seen \\*)] Flags permitted\r\n\
                      TAG OK done\r\n";
        let mut session = logged_in(&[("SELECT \"a \\\"b\\\"\"", opened)]).await;
        let mailbox = select(&mut session, "a \"b\"").await.unwrap();
        assert_eq!((mailbox.uid_validity, mailbox.exists), (Some(7), 12));
        assert!(mailbox.keywords);
        assert!(select(&mut session, "a\r\nb").await.is_err());

        let gone = "TAG NO Mailbox doesn't exist\r\n";
        let mut session = logged_in(&[("EXAMINE \"Old\"", gone)]).await;
        let err = examine(&mut session, "Old").await.unwrap_err();
        assert!(err.is::<Refused>());
    }

    #[tokio::test]
    async fn without_move_messages_are_copied_and_expunged() {
        let can_move = (
            "CAPABILITY",
            "* CAPABILITY IMAP4rev1 MOVE\r\nTAG OK done\r\n",
        );
        let mut session = logged_in(&[can_move, ("UID MOVE 4:5 \"Trash\"", DONE)]).await;
        move_uids(&mut session, &[4, 5], "Trash").await.unwrap();

        let copy = "UID COPY 4:5 \"Trash\"";
        let deleted = ("UID STORE 4:5 +FLAGS.SILENT (\\Deleted)", DONE);
        let mut session = logged_in(&[PLAIN, (copy, DONE), deleted, ("EXPUNGE", DONE)]).await;
        move_uids(&mut session, &[4, 5], "Trash").await.unwrap();

        let mut session = logged_in(&[PLAIN, (copy, "TAG NO Over quota\r\n")]).await;
        let err = move_uids(&mut session, &[4, 5], "Trash").await.unwrap_err();
        assert!(err.is::<Refused>());
    }

    #[tokio::test]
    async fn a_message_refused_before_or_after_it_was_sent_is_refused() {
        let command = "APPEND \"Sent\" (\\Seen) {5}";
        let append = async |script: &[(&'static str, &'static str)]| {
            let mut session = logged_in(script).await;
            append(&mut session, "Sent", "(\\Seen)", b"hello").await
        };
        append(&[(command, "+ go ahead\r\n"), ("hello", DONE)])
            .await
            .unwrap();

        let full = "TAG NO [OVERQUOTA] Quota exceeded\r\n";
        for script in [
            vec![(command, full)],
            vec![(command, "+ go ahead\r\n"), ("hello", full)],
        ] {
            let err = append(&script).await.unwrap_err();
            assert!(err.is::<Refused>());
            assert!(words(&err).starts_with("APPEND Sent: "), "{err:#}");
        }

        let err = append(&[(command, "+ go ahead\r\n"), ("hello", "")]).await;
        assert!(!err.unwrap_err().is::<Refused>());
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_ends_after_its_limit_although_the_server_keeps_talking() {
        let limit = Duration::from_secs(300);
        let opened = ("EXAMINE \"INBOX\"", "* 3 EXISTS\r\nTAG OK done\r\n");
        let idling = ("IDLE", "+ idling\r\n");
        let wait = async |script: &[(&'static str, &'static str)], known| {
            let mut scripted = logged_in(script).await;
            let begun = Instant::now();
            let waiting = idle(scripted.session.take().unwrap(), known, limit);
            let (_, changed) = timeout(10 * limit, waiting).await.unwrap().unwrap();
            (changed, begun.elapsed())
        };

        let (changed, took) = wait(&[opened, idling, ("DONE", DONE)], Some(3)).await;
        assert!(!changed);
        assert!(took >= limit && took < limit + KEEPALIVE, "{took:?}");

        let (changed, took) = wait(&[opened], Some(2)).await;
        assert!(changed && took < limit);

        let arriving = ("IDLE", "+ idling\r\n* 4 EXISTS\r\n");
        let (changed, took) = wait(&[opened, arriving, ("DONE", DONE)], None).await;
        assert!(changed && took < limit);
    }
}
