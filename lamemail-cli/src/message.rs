use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};
use mail_parser::{Address, HeaderValue, Message, MessageParser, MimeHeaders, PartType};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeSet;

use crate::html;

pub const FORMAT_VERSION: u32 = 1;
const MINUTE_CHARS: usize = 16;
const UNLISTED: &[&str] = &[
    "text/x-amp-html",
    "application/pkcs7-signature",
    "application/x-pkcs7-signature",
    "application/pgp-signature",
];
const CID: &str = "cid:";
const BOUNDARY: &str = "boundary";
const MAX_BOUNDARY: usize = 200;

#[derive(Debug, Serialize, Deserialize)]
pub struct MailFile {
    pub format: u32,
    pub account: String,
    pub folder: String,
    pub uid: u32,
    pub flags: Flags,
    pub received: String,
    pub date: Option<String>,
    pub size: u64,
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub from: Vec<Addr>,
    pub reply_to: Vec<Addr>,
    pub to: Vec<Addr>,
    pub cc: Vec<Addr>,
    pub bcc: Vec<Addr>,
    pub subject: String,
    pub body: String,
    pub body_source: BodySource,
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub headers: String,
}

pub const FORWARDED: &str = "$Forwarded";
pub const JUNK: &str = "$Junk";
pub const NOT_JUNK: &str = "$NotJunk";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flags {
    pub seen: bool,
    pub answered: bool,
    pub flagged: bool,
    pub draft: bool,
    pub keywords: Vec<String>,
}

impl Flags {
    pub fn has(&self, keyword: &str) -> bool {
        self.keywords
            .iter()
            .any(|known| known.eq_ignore_ascii_case(keyword))
    }

    pub fn set(&mut self, keyword: &str, on: bool) {
        self.keywords
            .retain(|known| !known.eq_ignore_ascii_case(keyword));
        if on {
            self.keywords.push(keyword.to_string());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Addr {
    pub name: Option<String>,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BodySource {
    Text,
    Html,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub index: u32,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub content_type: String,
    pub size: u64,
    #[serde(default)]
    pub inline: bool,
}

pub struct Meta<'a> {
    pub account: &'a str,
    pub folder: &'a str,
    pub uid: u32,
    pub flags: Flags,
    pub received: i64,
    pub size: u64,
}

fn parsed<T>(raw: &[u8], read: impl FnOnce(&Message<'_>) -> T) -> Option<T> {
    let closed = closed(raw);
    let message = MessageParser::new().parse(closed.as_ref())?;
    let result = read(&message);
    take_apart(message);
    Some(result)
}

fn closed(raw: &[u8]) -> Cow<'_, [u8]> {
    let end = MessageParser::new()
        .parse_headers(raw)
        .and_then(|head| {
            let boundary = head.content_type()?.attribute(BOUNDARY)?;
            (boundary.len() <= MAX_BOUNDARY).then(|| format!("--{boundary}--"))
        })
        .filter(|end| {
            !raw.windows(end.len())
                .rev()
                .any(|window| window == end.as_bytes())
        });
    match end {
        Some(end) => [raw, b"\r\n", end.as_bytes(), b"\r\n"].concat().into(),
        None => raw.into(),
    }
}

fn take_apart(message: Message<'_>) {
    let mut parts = message.parts;
    while let Some(part) = parts.pop() {
        if let PartType::Message(inner) = part.body {
            parts.extend(inner.parts);
        }
    }
}

pub fn convert(raw: &[u8], meta: Meta<'_>) -> MailFile {
    let mut file = MailFile {
        format: FORMAT_VERSION,
        account: meta.account.to_string(),
        folder: meta.folder.to_string(),
        uid: meta.uid,
        flags: meta.flags,
        received: format_local(meta.received),
        date: None,
        size: meta.size,
        message_id: None,
        in_reply_to: None,
        references: Vec::new(),
        from: Vec::new(),
        reply_to: Vec::new(),
        to: Vec::new(),
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: String::new(),
        body: String::new(),
        body_source: BodySource::None,
        attachments: Vec::new(),
        headers: String::new(),
    };
    parsed(raw, |message| {
        file.headers = header_block(message);
        fill_headers(&mut file, message);
        fill_body(&mut file, message);
        fill_attachments(&mut file, message);
    });
    file
}

fn header_block(message: &Message<'_>) -> String {
    let block = message
        .parts
        .first()
        .and_then(|root| {
            message
                .raw_message
                .get(root.offset_header as usize..root.offset_body as usize)
        })
        .unwrap_or_default();
    String::from_utf8_lossy(block)
        .lines()
        .map(|line| {
            line.chars()
                .filter(|c| *c == '\t' || !c.is_control())
                .collect()
        })
        .collect::<Vec<String>>()
        .join("\n")
        .trim_end()
        .to_string()
}

fn fill_headers(file: &mut MailFile, message: &Message<'_>) {
    file.date = message.date().filter(|d| d.is_valid()).and_then(|d| {
        let offset = Offset::from_seconds(
            (i32::from(d.tz_hour) * 3600 + i32::from(d.tz_minute) * 60)
                * if d.tz_before_gmt { -1 } else { 1 },
        )
        .ok()?;
        let timestamp = Timestamp::from_second(d.to_timestamp()).ok()?;
        Some(format_rfc3339(
            &timestamp.to_zoned_datetime(TimeZone::fixed(offset)),
        ))
    });
    file.message_id = message.message_id().map(str::to_string);
    file.in_reply_to = text_list(message.in_reply_to()).into_iter().next();
    file.references = text_list(message.references());
    file.from = addrs(message.from());
    file.reply_to = addrs(message.reply_to());
    file.to = message.all_to().flat_map(|a| addrs(Some(a))).collect();
    file.cc = message.all_cc().flat_map(|a| addrs(Some(a))).collect();
    file.bcc = message.all_bcc().flat_map(|a| addrs(Some(a))).collect();
    file.subject = one_line(message.subject().unwrap_or_default());
}

fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn one_line(text: &str) -> String {
    text.chars()
        .filter(|c| !is_direction_mark(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn fill_body(file: &mut MailFile, message: &Message<'_>) {
    let paired = message.text_body.len() == message.html_body.len();
    let mut source = None;
    let mut texts = Vec::new();
    for (index, part) in message.html_bodies().enumerate() {
        let (from, text) = match &part.body {
            PartType::Html(html) => match html::to_text(html) {
                converted if !converted.is_empty() => (BodySource::Html, converted),
                _ => match paired.then(|| text_alternative(message, index)).flatten() {
                    Some(text) => (BodySource::Text, text),
                    None => continue,
                },
            },
            PartType::Text(text) => (BodySource::Text, text.to_string()),
            _ => continue,
        };
        source.get_or_insert(from);
        texts.extend(Some(tidy(&text)).filter(|text| !text.is_empty()));
    }
    if texts.is_empty() {
        source = Some(BodySource::Text);
        texts.extend(
            message
                .text_bodies()
                .filter_map(|part| match &part.body {
                    PartType::Text(text) => Some(tidy(text)),
                    _ => None,
                })
                .filter(|text| !text.is_empty()),
        );
    }
    file.body = texts.join("\n");
    if !file.body.is_empty() {
        file.body_source = source.unwrap_or(BodySource::None);
    }
}

fn text_alternative(message: &Message<'_>, index: usize) -> Option<String> {
    match &message.text_part(u32::try_from(index).ok()?)?.body {
        PartType::Text(text) => Some(text.to_string()),
        _ => None,
    }
}

pub fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
        .collect()
}

fn tidy(text: &str) -> String {
    let text = printable(&text.replace("\r\n", "\n").replace('\r', "\n"));
    let mut tidy = String::new();
    let mut gap = false;
    for line in text.lines() {
        if line
            .chars()
            .all(|c| c.is_whitespace() || html::is_invisible(c))
        {
            gap = !tidy.is_empty();
            continue;
        }
        if std::mem::take(&mut gap) {
            tidy.push('\n');
        }
        tidy.push_str(line);
        tidy.push('\n');
    }
    tidy
}

fn fill_attachments(file: &mut MailFile, message: &Message<'_>) {
    let shown = shown_ids(message);
    file.attachments = message
        .attachments()
        .enumerate()
        .map(|(index, part)| Attachment {
            index: u32::try_from(index).unwrap_or(u32::MAX),
            name: part.attachment_name().map(one_line),
            content_type: part
                .content_type()
                .map(|ct| match &ct.c_subtype {
                    Some(sub) => format!("{}/{}", ct.c_type, sub),
                    None => ct.c_type.to_string(),
                })
                .unwrap_or_else(|| "application/octet-stream".to_string()),
            size: part.contents().len() as u64,
            inline: part
                .content_id()
                .map(|id| id.trim().trim_start_matches('<').trim_end_matches('>'))
                .is_some_and(|id| !id.is_empty() && shown.contains(&id.to_ascii_lowercase())),
        })
        .filter(|attachment| {
            !UNLISTED
                .iter()
                .any(|unlisted| attachment.content_type.eq_ignore_ascii_case(unlisted))
        })
        .collect();
}

fn shown_ids(message: &Message<'_>) -> BTreeSet<String> {
    let mut shown = BTreeSet::new();
    for part in message.html_bodies() {
        let PartType::Html(html) = &part.body else {
            continue;
        };
        let html = html.to_ascii_lowercase();
        let mut rest = html.as_str();
        while let Some((_, id)) = rest.split_once(CID) {
            let end = id
                .find(|c: char| c.is_whitespace() || "\"'()<>".contains(c))
                .unwrap_or(id.len());
            if end > 0 {
                shown.insert(id[..end].to_string());
            }
            rest = &id[end..];
        }
    }
    shown
}

pub fn attachment_content(raw: &[u8], index: u32) -> Option<Vec<u8>> {
    let index = usize::try_from(index).ok()?;
    parsed(raw, |message| {
        let part = message.attachments().nth(index)?;
        Some(part.contents().to_vec())
    })?
}

fn addrs(address: Option<&Address<'_>>) -> Vec<Addr> {
    address
        .map(|a| {
            a.iter()
                .map(|addr| Addr {
                    name: addr.name().map(one_line),
                    address: addr.address().map(one_line),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn text_list(value: &HeaderValue<'_>) -> Vec<String> {
    match value {
        HeaderValue::Text(text) => vec![text.to_string()],
        HeaderValue::TextList(list) => list.iter().map(ToString::to_string).collect(),
        _ => Vec::new(),
    }
}

pub fn format_rfc3339(zoned: &jiff::ZonedDateTime) -> String {
    zoned.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

pub fn minute(rfc3339: &str) -> String {
    rfc3339
        .chars()
        .take(MINUTE_CHARS)
        .map(|c| if c == 'T' { ' ' } else { c })
        .collect()
}

pub fn moment(received: &str, uid: u32) -> (Option<Timestamp>, u32) {
    (received.parse().ok(), uid)
}

pub fn local_zoned(unix_seconds: i64) -> jiff::ZonedDateTime {
    Timestamp::from_second(unix_seconds)
        .unwrap_or_default()
        .to_zoned_datetime(TimeZone::system())
}

pub fn format_local(unix_seconds: i64) -> String {
    format_rfc3339(&local_zoned(unix_seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minute_drops_seconds_and_offset() {
        assert_eq!(minute("2026-09-15T14:32:05+02:00"), "2026-09-15 14:32");
        assert_eq!(minute(""), "");
    }

    fn meta() -> Meta<'static> {
        Meta {
            account: "private",
            folder: "INBOX",
            uid: 4711,
            flags: Flags {
                seen: true,
                ..Flags::default()
            },
            received: 1_757_939_525,
            size: 1234,
        }
    }

    #[test]
    fn plain_text_mail() {
        let file = convert(include_bytes!("../tests/fixtures/plain.eml"), meta());
        assert_eq!(file.format, 1);
        assert_eq!(file.uid, 4711);
        assert!(file.flags.seen);
        assert_eq!(file.subject, "Offer for project");
        assert_eq!(file.from[0].name.as_deref(), Some("Jane Doe"));
        assert_eq!(file.from[0].address.as_deref(), Some("jane@example.com"));
        assert_eq!(file.to[0].address.as_deref(), Some("me@example.com"));
        assert_eq!(file.message_id.as_deref(), Some("a1b2c3@example.com"));
        assert_eq!(file.in_reply_to.as_deref(), Some("x9y8@example.com"));
        assert_eq!(
            file.references,
            vec!["root@example.com", "x9y8@example.com"]
        );
        assert_eq!(file.date.as_deref(), Some("2026-09-15T14:32:00+02:00"));
        assert_eq!(
            file.body,
            "Hi,\n\nplease find the offer attached.\n\nJane\n"
        );
        assert_eq!(file.body_source, BodySource::Text);
        assert!(file.attachments.is_empty());
        assert!(
            file.headers
                .starts_with("From: Jane Doe <jane@example.com>\nTo: ")
        );
        assert!(file.headers.ends_with("\nContent-Transfer-Encoding: 8bit"));
    }

    #[test]
    fn the_header_block_is_kept_as_delivered_without_control_characters() {
        let raw = b"Received: from mx.example.net (mx.example.net [192.0.2.7])\r\n\
                    \tby mail.example.com; Tue, 15 Sep 2026 14:32:03 +0200\r\n\
                    Authentication-Results: mail.example.com;\r\n spf=fail smtp.mailfrom=example.org\r\n\
                    Subject: =?UTF-8?Q?Gr=C3=BC=C3=9Fe?=\r\n\
                    X-Odd: a\x1b[31mb\xff\r\n\
                    Received: from sender.example.org\r\n\
                    \r\n\
                    Received: no header, the text\r\n";
        let file = convert(raw, meta());
        assert_eq!(
            file.headers,
            "Received: from mx.example.net (mx.example.net [192.0.2.7])\n\
             \tby mail.example.com; Tue, 15 Sep 2026 14:32:03 +0200\n\
             Authentication-Results: mail.example.com;\n spf=fail smtp.mailfrom=example.org\n\
             Subject: =?UTF-8?Q?Gr=C3=BC=C3=9Fe?=\n\
             X-Odd: a[31mb\u{fffd}\n\
             Received: from sender.example.org"
        );
        assert_eq!(file.subject, "Grüße");
        let old: MailFile = serde_json::from_str(
            &serde_json::to_string(&file)
                .unwrap()
                .replace(",\"headers\":", ",\"unknown\":"),
        )
        .unwrap();
        assert_eq!(old.headers, "");
    }

    #[test]
    fn html_only_mail_becomes_text() {
        let file = convert(include_bytes!("../tests/fixtures/html-only.eml"), meta());
        assert_eq!(file.body_source, BodySource::Html);
        assert_eq!(
            file.body,
            "Newsletter\n\nHello reader,\nthis is the September issue.\n\n\
             [Read more](https://example.com/more)\n"
        );
    }

    #[test]
    fn blank_lines_shrink_to_one_across_parts_and_invisible_lines() {
        let raw = "Subject: Parts\r\nMIME-Version: 1.0\r\n\
                   Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
                   --b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
                   Hi,\r\n\r\n\r\n\r\nnews.\r\n\u{200e}\r\n\u{200b} \u{a0}\r\nBye\r\n\r\n\r\n\
                   --b\r\nContent-Type: image/png\r\nContent-Disposition: inline\r\n\r\nx\r\n\
                   --b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\r\nMore.\r\n\
                   --b--\r\n";
        let file = convert(raw.as_bytes(), meta());
        assert_eq!(file.body, "Hi,\n\nnews.\n\nBye\n\nMore.\n");
    }

    #[test]
    fn html_wins_over_its_text_part_unless_it_leaves_no_text() {
        let raw = |html: &str| {
            format!(
                "Subject: Both\r\nMIME-Version: 1.0\r\n\
                 Content-Type: multipart/alternative; boundary=\"b\"\r\n\r\n\
                 --b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHello,\r\n\r\nnews as text.\r\n\
                 --b\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n--b--\r\n"
            )
        };
        let file = convert(raw("<p>Hello,</p><p>news.</p>").as_bytes(), meta());
        assert_eq!(file.body_source, BodySource::Html);
        assert_eq!(file.body, "Hello,\n\nnews.\n");
        let file = convert(
            raw("<img src=\"cid:all\"><div style=\"display:none\">x</div>").as_bytes(),
            meta(),
        );
        assert_eq!(file.body_source, BodySource::Text);
        assert_eq!(file.body, "Hello,\n\nnews as text.\n");
        let text_only = "Subject: Text\r\n\r\nA line break is <br />.\r\n";
        let file = convert(text_only.as_bytes(), meta());
        assert_eq!(file.body_source, BodySource::Text);
        assert_eq!(file.body, "A line break is <br />.\n");
    }

    #[test]
    fn html_in_place_of_its_text_part_keeps_the_rest() {
        let raw = |html: &str| {
            format!(
                "Subject: Mixed\r\nMIME-Version: 1.0\r\n\
                 Content-Type: multipart/mixed; boundary=\"m\"\r\n\r\n\
                 --m\r\nContent-Type: multipart/alternative; boundary=\"a\"\r\n\r\n\
                 --a\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHello as text,\r\n\
                 --a\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n--a--\r\n\
                 --m\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nFooter of the list.\r\n\
                 --m--\r\n"
            )
        };
        let file = convert(raw("<p>Hello,</p>").as_bytes(), meta());
        assert_eq!(file.body_source, BodySource::Html);
        assert_eq!(file.body, "Hello,\n\nFooter of the list.\n");
        let file = convert(raw("").as_bytes(), meta());
        assert_eq!(file.body_source, BodySource::Text);
        assert_eq!(file.body, "Hello as text,\n\nFooter of the list.\n");
    }

    #[test]
    fn multipart_with_attachment() {
        let raw = include_bytes!("../tests/fixtures/multipart-attachment.eml");
        let file = convert(raw, meta());
        assert_eq!(file.body_source, BodySource::Html);
        assert_eq!(file.body.trim(), "HTML version.");
        assert_eq!(file.attachments.len(), 1);
        assert_eq!(file.attachments[0].index, 0);
        assert_eq!(file.attachments[0].name.as_deref(), Some("offer.pdf"));
        assert_eq!(file.attachments[0].content_type, "application/pdf");
        assert_eq!(file.attachments[0].size, 13);
        assert_eq!(
            attachment_content(raw, 0).as_deref(),
            Some(&b"%PDF-1.4 fake"[..])
        );
        assert_eq!(attachment_content(raw, 1), None);
        assert_eq!(file.subject, "Angebot für Projekt");
    }

    #[test]
    fn control_characters_leave_subjects_and_names_of_people_and_attachments() {
        let raw = "From: =?UTF-8?Q?Jane=09Doe?= <jane@example.com>\r\n\
                   Subject: =?UTF-8?Q?Invoice_ready=0D=0A?=\r\n\r\nHi\r\n";
        let file = convert(raw.as_bytes(), meta());
        assert_eq!(file.subject, "Invoice ready");
        assert_eq!(file.from[0].name.as_deref(), Some("Jane Doe"));

        let attached = "Subject: Files\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
                        --b\r\nContent-Type: text/plain\r\n\r\nHi\r\n\
                        --b\r\nContent-Type: application/pdf\r\n\
                        Content-Disposition: attachment; filename*=UTF-8''a%0A%0ASubject%3A%20b%1B.pdf\r\n\r\n\
                        x\r\n--b--\r\n";
        let file = convert(attached.as_bytes(), meta());
        assert_eq!(
            file.attachments[0].name.as_deref(),
            Some("a  Subject: b .pdf")
        );
    }

    #[test]
    fn an_amp_part_is_no_attachment_and_indexes_stay() {
        let raw = "Subject: Amp\r\nMIME-Version: 1.0\r\n\
                   Content-Type: multipart/mixed; boundary=\"m\"\r\n\r\n\
                   --m\r\nContent-Type: multipart/alternative; boundary=\"a\"\r\n\r\n\
                   --a\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nText\r\n\
                   --a\r\nContent-Type: text/x-amp-html; charset=utf-8\r\n\r\n<html amp4email></html>\r\n\
                   --a\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>Hello</p>\r\n--a--\r\n\
                   --m\r\nContent-Type: application/pdf; name=\"offer.pdf\"\r\n\
                   Content-Disposition: attachment; filename=\"offer.pdf\"\r\n\r\n%PDF\r\n--m--\r\n";
        let file = convert(raw.as_bytes(), meta());
        assert_eq!(file.body, "Hello\n");
        assert_eq!(file.attachments.len(), 1);
        let offer = &file.attachments[0];
        assert_eq!(offer.name.as_deref(), Some("offer.pdf"));
        assert_eq!(
            attachment_content(raw.as_bytes(), offer.index).as_deref(),
            Some(&b"%PDF"[..])
        );
    }

    #[test]
    fn an_image_the_html_shows_is_inline() {
        let raw = "Subject: Logo\r\nMIME-Version: 1.0\r\n\
                   Content-Type: multipart/mixed; boundary=\"m\"\r\n\r\n\
                   --m\r\nContent-Type: multipart/related; boundary=\"r\"\r\n\r\n\
                   --r\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
                   <img src=\"CID:Logo@Example\" alt=\"Shop\"><p>Hello</p>\r\n\
                   --r\r\nContent-Type: image/png\r\nContent-ID: <logo@example>\r\n\
                   Content-Disposition: inline; filename=\"logo.png\"\r\n\r\npng\r\n--r--\r\n\
                   --m\r\nContent-Type: image/png; name=\"photo.png\"\r\nContent-ID: <photo@example>\r\n\
                   Content-Disposition: attachment; filename=\"photo.png\"\r\n\r\npng\r\n--m--\r\n";
        let file = convert(raw.as_bytes(), meta());
        let listed: Vec<_> = file
            .attachments
            .iter()
            .map(|attachment| (attachment.name.as_deref(), attachment.inline))
            .collect();
        assert_eq!(
            listed,
            [(Some("logo.png"), true), (Some("photo.png"), false)]
        );
        let old: Attachment =
            serde_json::from_str(r#"{"index":0,"name":null,"type":"image/png","size":3}"#).unwrap();
        assert!(!old.inline);
    }

    #[test]
    fn a_signature_part_is_no_attachment() {
        let raw = "Subject: Signed\r\nMIME-Version: 1.0\r\n\
                   Content-Type: multipart/signed; protocol=\"application/pkcs7-signature\"; \
                   boundary=\"s\"\r\n\r\n\
                   --s\r\nContent-Type: multipart/mixed; boundary=\"m\"\r\n\r\n\
                   --m\r\nContent-Type: text/plain\r\n\r\nSigned.\r\n\
                   --m\r\nContent-Type: application/pdf\r\n\
                   Content-Disposition: attachment; filename=\"offer.pdf\"\r\n\r\n%PDF\r\n--m--\r\n\
                   --s\r\nContent-Type: application/x-pkcs7-signature; name=\"smime.p7s\"\r\n\
                   Content-Disposition: attachment; filename=\"smime.p7s\"\r\n\r\nsig\r\n--s--\r\n";
        let file = convert(raw.as_bytes(), meta());
        assert_eq!(file.body, "Signed.\n");
        assert_eq!(file.attachments.len(), 1);
        let offer = &file.attachments[0];
        assert_eq!(offer.name.as_deref(), Some("offer.pdf"));
        assert_eq!(
            attachment_content(raw.as_bytes(), offer.index).as_deref(),
            Some(&b"%PDF"[..])
        );
    }

    #[test]
    fn broken_charset_does_not_panic() {
        let file = convert(
            include_bytes!("../tests/fixtures/broken-charset.eml"),
            meta(),
        );
        assert_eq!(file.body_source, BodySource::Text);
        assert!(file.body.contains("Gr"), "{}", file.body);
    }

    #[test]
    fn missing_date_is_null() {
        let file = convert(include_bytes!("../tests/fixtures/no-date.eml"), meta());
        assert_eq!(file.date, None);
        assert_eq!(file.subject, "");
        assert_eq!(file.body_source, BodySource::Text);
    }

    #[test]
    fn a_multipart_mail_cut_off_before_its_end_keeps_text_and_attachments() {
        let alternative = b"Content-Type: multipart/alternative; boundary=\"ZZ\"\r\n\r\n\
            --ZZ\r\nContent-Type: text/plain\r\n\r\ntext v\r\n\
            --ZZ\r\nContent-Type: text/html\r\n\r\n<p>html v</p>";
        for end in ["", "\r\n", "\r\n--ZZ", "\r\n--ZZ--", "\r\n--ZZ--\r\n"] {
            let file = convert(&[alternative, end.as_bytes()].concat(), meta());
            assert_eq!(
                (file.body.as_str(), file.body_source),
                ("html v\n", BodySource::Html)
            );
            assert!(file.attachments.is_empty(), "{end:?}");
        }

        let mixed = b"Content-Type: multipart/mixed; boundary=ZZ\r\n\r\n\
            --ZZ\r\nContent-Type: text/html\r\n\r\n<p>Hello</p>\r\n\
            --ZZ\r\nContent-Type: application/pdf; name=a.pdf\r\n\
            Content-Transfer-Encoding: base64\r\n\r\nQUJDRA==";
        let file = convert(mixed, meta());
        assert_eq!(file.body, "Hello\n");
        assert_eq!(file.attachments.len(), 1);
        assert_eq!(file.attachments[0].size, 4);
        assert_eq!(attachment_content(mixed, 0).unwrap(), b"ABCD");

        let inner = b"Content-Type: multipart/mixed; boundary=AA\r\n\r\n\
            --AA\r\nContent-Type: multipart/alternative; boundary=BB\r\n\r\n\
            --BB\r\nContent-Type: text/plain\r\n\r\ntext v\r\n\
            --BB\r\nContent-Type: text/html\r\n\r\n<p>html v</p>\r\n\
            --AA--\r\n";
        let file = convert(inner, meta());
        assert_eq!(
            (file.body.as_str(), file.body_source),
            ("text v\n", BodySource::Text)
        );
    }

    #[test]
    fn hostile_nesting_and_repeated_ids_end_soon() {
        let nested = "Content-Type: message/rfc822\n\n".repeat(200_000);
        convert(nested.as_bytes(), meta());
        attachment_content(nested.as_bytes(), 0);

        let ids = format!("Content-Type: text/html\n\nHi {}", "cid:".repeat(1_000_000));
        assert!(convert(ids.as_bytes(), meta()).body.starts_with("Hi"));
    }

    #[test]
    fn terminal_sequences_and_direction_marks_are_dropped() {
        let raw = "From: \"a\u{1b}[31mb\"@example.com\r\n\
            Subject: \u{202e}fdp\u{2066}.html\r\n\
            Content-Type: text/plain; charset=utf-8\r\n\r\n\
            one\rtwo\u{1b}]52;c;Y3VybA==\u{7}\r\n\tthree\u{9b}8m\r\n";
        let file = convert(raw.as_bytes(), meta());
        assert_eq!(file.subject, "fdp.html");
        assert_eq!(file.body, "one\ntwo]52;c;Y3VybA==\n\tthree8m\n");
        let address = file.from[0].address.as_deref().unwrap();
        assert!(!address.contains(char::is_control), "{address:?}");

        let html = "Content-Type: text/html\r\n\r\n<p>a&#27;[8mb</p>";
        assert_eq!(convert(html.as_bytes(), meta()).body, "a[8mb\n");
    }

    #[test]
    fn garbage_still_produces_a_file() {
        let file = convert(b"\xff\xfe not a mail", meta());
        assert_eq!(file.uid, 4711);
        assert_eq!(file.subject, "");
    }
}
