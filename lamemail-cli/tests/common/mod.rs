use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const SECRET_TOOL: &str = r#"#!/bin/sh
for account; do :; done
item="$KEYRING/$account"
case $1 in
  store) cat >"$item" ;;
  lookup) [ -f "$item" ] && cat "$item" ;;
  clear) rm -f "$item" ;;
esac
"#;

pub const ADD_PRIVATE: [&str; 7] = [
    "account",
    "add",
    "private",
    "--host",
    "imap.example.com",
    "--user",
    "me@example.com",
];

pub struct Mailbox {
    pub base: PathBuf,
}

impl Mailbox {
    pub fn new(name: &str) -> Mailbox {
        let base = std::env::temp_dir().join(format!("lamemail-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let mailbox = Mailbox { base };
        fs::create_dir_all(mailbox.base.join("bin")).unwrap();
        fs::create_dir_all(mailbox.base.join("keyring")).unwrap();
        let tool = mailbox.base.join("bin/secret-tool");
        fs::write(&tool, SECRET_TOOL).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        mailbox.folder("INBOX", None);
        mailbox.folder("Drafts", Some("drafts"));
        fs::write(
            mailbox.server("INBOX/1,S.eml"),
            include_bytes!("../fixtures/plain.eml"),
        )
        .unwrap();
        mailbox.run(&["init"], "");
        mailbox
    }

    pub fn server(&self, path: &str) -> PathBuf {
        self.base.join("server/private").join(path)
    }

    pub fn folder(&self, name: &str, special: Option<&str>) {
        let folder = self.server(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(".uidvalidity"), "1").unwrap();
        if let Some(special) = special {
            fs::write(folder.join(".special"), special).unwrap();
        }
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let path = std::env::var("PATH").unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_lamemail"));
        command
            .arg("--dir")
            .arg(self.base.join("mirror"))
            .args(arguments)
            .env("LC_ALL", "C")
            .env(
                "PATH",
                format!("{}:{path}", self.base.join("bin").display()),
            )
            .env("KEYRING", self.base.join("keyring"))
            .env_remove("LAMEMAIL_DEV")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    pub fn lamemail(&self, arguments: &[&str], input: &str) -> Output {
        let mut child = self.command(arguments).spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    pub fn run(&self, arguments: &[&str], input: &str) -> String {
        let server = self.base.join("server");
        let output = self.lamemail(
            &[&["--dev", server.to_str().unwrap()], arguments].concat(),
            input,
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }
}

impl Drop for Mailbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}
