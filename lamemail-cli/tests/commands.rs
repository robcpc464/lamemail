mod common;

use std::fs::{self, File};
use std::io::Write;
use std::process::{Child, Output};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use common::{ADD_PRIVATE, Mailbox};
use serde_json::Value;

fn lines(output: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(output)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn ended(mut child: Child) -> Output {
    let begun = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if begun.elapsed() > Duration::from_secs(10) {
            child.kill().unwrap();
            panic!("the command goes on");
        }
        thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn an_account_without_a_password_stops_no_other_and_its_watch_ends() {
    let mailbox = Mailbox::new("no-password");
    mailbox.run(&ADD_PRIVATE, "");
    fs::rename(
        mailbox.base.join("server/private"),
        mailbox.base.join("server/work"),
    )
    .unwrap();
    let work = [
        "account",
        "add",
        "work",
        "--host",
        "127.0.0.1",
        "--port",
        "1",
        "--user",
        "me",
    ];
    mailbox.run(&work, "");
    fs::write(mailbox.base.join("keyring/work"), "secret\n").unwrap();

    let output = mailbox.lamemail(&["sync", "--json"], "");
    assert!(!output.status.success());
    let mut failed = lines(&output.stdout);
    failed.sort_by_key(|line| line["account"].to_string());
    let reason = |line: &Value| line["error"].as_str().unwrap().to_string();
    assert_eq!(failed.len(), 2);
    assert!(reason(&failed[0]).starts_with("no password"), "{failed:?}");
    assert!(
        reason(&failed[1]).starts_with("connecting to 127.0.0.1"),
        "{failed:?}"
    );

    let watching = mailbox.command(&["watch", "private", "--json"]).spawn();
    let stopped = lines(&ended(watching.unwrap()).stdout);
    assert_eq!(stopped.len(), 1);
    assert_eq!(stopped[0]["retry"], Value::Null);
}

#[test]
fn a_signature_typed_slowly_undoes_no_other_change() {
    let mailbox = Mailbox::new("signature");
    mailbox.run(&ADD_PRIVATE, "");
    let mut typing = mailbox
        .command(&["account", "signature", "private"])
        .spawn()
        .unwrap();
    thread::sleep(Duration::from_millis(200));
    mailbox.run(&["account", "color", "private", "magenta"], "");
    typing.stdin.take().unwrap().write_all(b"Robin").unwrap();
    assert!(typing.wait().unwrap().success());
    let account = &lines(mailbox.run(&["account", "list", "--json"], "").as_bytes())[0];
    assert_eq!(account["signature"], "Robin");
    assert_eq!(account["color"], "magenta");
}

#[test]
fn mail_of_one_minute_is_listed_by_the_second_it_arrived() {
    let mailbox = Mailbox::new("order");
    mailbox.folder("Sent", Some("sent"));
    let minute = SystemTime::UNIX_EPOCH + Duration::from_secs(29_000_000 * 60);
    for (file, second) in [
        ("INBOX/2.eml", 50),
        ("INBOX/3.eml", 5),
        ("Sent/9,S.eml", 20),
    ] {
        let mail = format!(
            "From: jane@example.com\r\nTo: me@example.com\r\nSubject: {second}\r\n\r\nHi\r\n"
        );
        fs::write(mailbox.server(file), mail).unwrap();
        fs::File::options()
            .write(true)
            .open(mailbox.server(file))
            .unwrap()
            .set_modified(minute + Duration::from_secs(second))
            .unwrap();
    }
    fs::remove_file(mailbox.server("INBOX/1,S.eml")).unwrap();
    mailbox.run(&ADD_PRIVATE, "");
    mailbox.run(&["sync"], "");
    let subjects: Vec<String> = lines(mailbox.run(&["list", "--json"], "").as_bytes())
        .iter()
        .map(|mail| mail["subject"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(subjects, ["50", "20", "5"]);
}

#[test]
fn control_characters_of_mail_stored_before_reach_no_terminal() {
    let mailbox = Mailbox::new("escapes");
    mailbox.run(&ADD_PRIVATE, "");
    mailbox.run(&["sync"], "");
    let listed = &lines(mailbox.run(&["list", "--json"], "").as_bytes())[0];
    let path = listed["path"].as_str().unwrap();
    let file = mailbox.base.join("mirror").join(path);
    let mut mail: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    mail["body"] = "a\u{1b}]52;c;Y3VybA==\u{7}b\n\tc\n".into();
    mail["from"][0]["address"] = "a\u{1b}[8m@example.com".into();
    fs::write(&file, mail.to_string()).unwrap();
    let shown = mailbox.run(&["show", path], "");
    assert!(shown.contains("a]52;c;Y3VybA==b\n\tc\n"), "{shown:?}");
    assert!(!shown.contains('\u{1b}'), "{shown:?}");
}

#[test]
fn discard_takes_a_waiting_mail_back_and_says_when_there_is_nothing() {
    let mailbox = Mailbox::new("take-back");
    mailbox.run(&ADD_PRIVATE, "");
    mailbox.run(
        &["account", "smtp", "private", "--host", "smtp.example.com"],
        "",
    );
    let to = ["send", "private", "--to", "ann@later.test", "--json"];
    let noted = &lines(mailbox.run(&to, "Hi").as_bytes())[0];
    let id = noted["message_id"].as_str().unwrap();
    let discard = |json: bool| {
        let arguments = ["discard", "private", id, "--json"];
        mailbox.run(&arguments[..if json { 4 } else { 3 }], "")
    };
    let waiting = mailbox.run(&["journal"], "");
    assert!(
        waiting.starts_with(&format!("private {id} → ")),
        "{waiting}"
    );
    assert_eq!(lines(discard(true).as_bytes())[0]["mail"], true);
    assert_eq!(mailbox.run(&["journal", "--json"], ""), "");
    assert!(discard(false).starts_with("nothing to discard"));
}

#[test]
fn a_push_of_nothing_waits_for_no_sync() {
    let mailbox = Mailbox::new("empty-push");
    mailbox.run(&ADD_PRIVATE, "");
    let syncing = File::create(mailbox.base.join("mirror/.lock")).unwrap();
    syncing.lock().unwrap();
    let push = mailbox.command(&["push", "--json"]).spawn();
    let output = ended(push.unwrap());
    assert!(output.status.success() && output.stdout.is_empty());
}
