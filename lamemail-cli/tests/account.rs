mod common;

use std::fs;
use std::net::TcpListener;

use common::{ADD_PRIVATE, Mailbox};
use serde_json::{Value, json};

fn login(mailbox: &Mailbox) -> Value {
    let account = &settings(mailbox)["accounts"]["private"];
    json!([account["host"], account["port"], account["username"]])
}

fn settings(mailbox: &Mailbox) -> Value {
    let settings = fs::read(mailbox.base.join("mirror/settings.json")).unwrap();
    serde_json::from_slice(&settings).unwrap()
}

fn passwords(mailbox: &Mailbox) -> Vec<(String, String)> {
    fs::read_dir(mailbox.base.join("keyring"))
        .unwrap()
        .map(|item| {
            let item = item.unwrap();
            let name = item.file_name().into_string().unwrap();
            (name, fs::read_to_string(item.path()).unwrap())
        })
        .collect()
}

fn synced(mailbox: &Mailbox) -> [Value; 3] {
    let lines = mailbox.run(&["sync", "--json"], "");
    let done: Value = serde_json::from_str(lines.lines().last().unwrap()).unwrap();
    ["new", "removed", "updated"].map(|count| done[count].clone())
}

fn listed(mailbox: &Mailbox) -> String {
    let line = mailbox.run(&["list", "--kind", "inbox", "--json"], "");
    let mail: Value = serde_json::from_str(line.trim()).unwrap();
    mail["path"].as_str().unwrap().to_string()
}

#[test]
fn a_failed_login_leaves_the_account_and_its_password_as_they_were() {
    let mailbox = Mailbox::new("login-failed");
    mailbox.run(&ADD_PRIVATE, "");
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port().to_string()
    };
    let server = ["--host", "127.0.0.1", "--port", &port];
    let refused = |arguments: &[&str]| {
        let output = mailbox.lamemail(arguments, "new");
        assert!(!output.status.success());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("connecting to 127.0.0.1"), "{error}");
    };
    let elsewhere = [&["account", "imap", "private", "--password"], &server[..]].concat();

    refused(&elsewhere);
    assert_eq!(passwords(&mailbox), []);

    let old = [("private".to_string(), "old\n".to_string())];
    fs::write(mailbox.base.join("keyring/private"), "old\n").unwrap();
    refused(&elsewhere);
    assert_eq!(passwords(&mailbox), old);
    assert_eq!(
        login(&mailbox),
        json!(["imap.example.com", 993, "me@example.com"])
    );

    refused(&[&["account", "add", "work", "--user", "-me"], &server[..]].concat());
    assert_eq!(passwords(&mailbox), old);
    assert_eq!(settings(&mailbox)["accounts"]["work"], Value::Null);

    mailbox.run(&[&["account", "imap", "private"], &server[..]].concat(), "");
    refused(&["account", "password", "private"]);
    assert_eq!(passwords(&mailbox), old);
}

#[test]
fn another_mailbox_is_fetched_anew_and_gets_no_change_meant_for_the_old_one() {
    let mailbox = Mailbox::new("other-mailbox");
    mailbox.folder("Sent", None);
    mailbox.run(&ADD_PRIVATE, "");
    assert_eq!(synced(&mailbox), [1, 0, 0]);

    let change = |option: &str, value: &str| {
        let done = mailbox.run(&["account", "imap", "private", option, value], "");
        assert!(done.ends_with("`private`: IMAP login saved\n"), "{done}");
    };
    change("--port", "1993");
    change("--host", "IMAP.example.com");
    assert_eq!(synced(&mailbox), [0, 0, 0]);

    for (option, value) in [("--host", "mail.example.com"), ("--user", "-you")] {
        mailbox.run(&["flag", &listed(&mailbox), "flagged"], "");
        change(option, value);
        assert_eq!(synced(&mailbox), [1, 1, 0]);
        assert_eq!(mailbox.run(&["journal", "--json"], ""), "");
        assert!(mailbox.server("INBOX/1,S.eml").exists());
        assert_eq!(synced(&mailbox), [0, 0, 0]);
    }
    assert_eq!(login(&mailbox), json!(["mail.example.com", 1993, "-you"]));

    let kind = || settings(&mailbox)["accounts"]["private"]["folders"]["sent"]["kind"].clone();
    assert_eq!(kind(), "other");
    fs::write(mailbox.server("Sent/.special"), "sent").unwrap();
    synced(&mailbox);
    assert_eq!(kind(), "other");
    change("--user", "me@example.com");
    synced(&mailbox);
    assert_eq!(kind(), "sent");
}

#[test]
fn waiting_drafts_outlast_the_change_of_the_mailbox_but_not_with_its_attachments() {
    let mailbox = Mailbox::new("waiting-drafts");
    let with_file = "From: jane@example.com\r\nTo: me@example.com\r\nSubject: Notes\r\nMessage-ID: <n1@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nSee the notes.\r\n--b\r\nContent-Type: text/plain; name=notes.txt\r\nContent-Disposition: attachment; filename=notes.txt\r\n\r\nday one\r\n--b--\r\n";
    fs::write(mailbox.server("INBOX/1,S.eml"), with_file).unwrap();
    mailbox.run(&ADD_PRIVATE, "");
    synced(&mailbox);
    let attachment = format!("{}:0", listed(&mailbox));
    mailbox.run(&["draft", "private"], "Half done");
    mailbox.run(
        &["draft", "private", "--attachment", &attachment],
        "With the notes",
    );

    fs::rename(mailbox.server("Drafts"), mailbox.server("Unsent")).unwrap();
    mailbox.run(&["account", "imap", "private", "--user", "you"], "");
    synced(&mailbox);
    let waiting = mailbox.run(&["journal", "--json"], "");
    assert_eq!(waiting.lines().count(), 2, "{waiting}");

    mailbox.run(&["push"], "");
    assert_eq!(mailbox.run(&["journal", "--json"], ""), "");
    let saved = fs::read_to_string(mailbox.server("Unsent/1,SD.eml")).unwrap();
    assert!(saved.contains("Half done"));
    assert!(!mailbox.server("Unsent/2,SD.eml").exists());
}

#[test]
fn another_server_removes_the_smtp_server_and_waiting_mail_stays_until_one_is_set() {
    let mailbox = Mailbox::new("smtp-removed");
    mailbox.run(&ADD_PRIVATE, "");
    synced(&mailbox);
    let smtp = || settings(&mailbox)["accounts"]["private"]["smtp"]["host"].clone();
    let set_smtp = |host: &str| {
        mailbox.run(&["account", "smtp", "private", "--host", host], "");
        assert_eq!(smtp(), host);
    };
    set_smtp("smtp.example.com");
    mailbox.run(
        &["send", "private", "--to", "jane@example.com"],
        "On my way",
    );

    mailbox.run(&["account", "imap", "private", "--user", "you"], "");
    assert_eq!(smtp(), "smtp.example.com");
    mailbox.run(
        &["account", "imap", "private", "--host", "imap.example.org"],
        "",
    );
    assert_eq!(smtp(), Value::Null);

    assert_eq!(synced(&mailbox), [1, 1, 0]);
    let server = mailbox.base.join("server");
    let output = mailbox.lamemail(&["--dev", server.to_str().unwrap(), "push", "--json"], "");
    assert!(!output.status.success());
    let pushed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(pushed["pushed"], 0);
    assert!(
        pushed["error"]
            .as_str()
            .unwrap()
            .starts_with("no SMTP server")
    );
    assert!(!mailbox.server(".smtp").exists());

    set_smtp("smtp.example.org");
    synced(&mailbox);
    assert_eq!(mailbox.run(&["journal", "--json"], ""), "");
    assert_eq!(fs::read_dir(mailbox.server(".smtp")).unwrap().count(), 1);
}
