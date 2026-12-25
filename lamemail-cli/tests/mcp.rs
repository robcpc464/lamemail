mod common;

use std::fs;

use common::{ADD_PRIVATE, Mailbox};
use serde_json::{Value, json};

fn serve(mailbox: &Mailbox, requests: &[Value]) -> Vec<Value> {
    let input: String = requests
        .iter()
        .map(|request| format!("{request}\n"))
        .collect();
    mailbox
        .run(&["mcp"], &input)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn call(id: u32, name: &str, arguments: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments }
    })
}

fn text(reply: &Value) -> &str {
    reply["result"]["content"][0]["text"].as_str().unwrap()
}

#[test]
fn agents_read_the_mail_and_write_drafts_through_the_lamemail_commands() {
    let mailbox = Mailbox::new("mcp");
    let added = mailbox.run(&ADD_PRIVATE, "");
    assert!(
        added.contains("no folder for sent, junk, trash, archive"),
        "{added}"
    );
    mailbox.run(&["sync"], "");
    let listed: Value = serde_json::from_str(mailbox.run(&["list", "--json"], "").trim()).unwrap();
    let path = listed["path"].as_str().unwrap();

    let replies = serve(
        &mailbox,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            call(2, "list_messages", json!({"search": "offer"})),
            call(3, "list_messages", json!({"search": "nothing like this"})),
            call(4, "show_thread", json!({"path": path})),
            call(5, "list_contacts", json!({"search": "JANE"})),
            call(
                6,
                "create_draft",
                json!({"reply_to": path, "text": "Thanks, Tuesday works."}),
            ),
            call(
                7,
                "show_message",
                json!({"path": "private/inbox/nothing-9.json"}),
            ),
            call(
                8,
                "create_draft",
                json!({"forward": path, "to": ["tom@example.com"], "attachments": [0]}),
            ),
        ],
    );
    assert_eq!(replies.len(), 8);
    assert_eq!(replies[0]["result"]["capabilities"]["tools"], json!({}));
    let hit: Value = serde_json::from_str(text(&replies[1])).unwrap();
    assert_eq!(hit["subject"], "Offer for project");
    assert_eq!(text(&replies[2]), "");
    assert!(text(&replies[3]).contains("Offer for project"));
    assert!(text(&replies[4]).contains("jane@example.com"));
    let draft: Value = serde_json::from_str(text(&replies[5])).unwrap();
    assert_eq!(draft["action"], "draft");
    assert_eq!(draft["subject"], "Re: Offer for project");
    assert_eq!(replies[6]["result"]["isError"], true);
    assert_eq!(replies[7]["result"]["isError"], true);
    assert!(text(&replies[7]).contains(&format!("{path} has no attachment 0")));

    let journal = mailbox.run(&["journal", "--json"], "");
    assert!(journal.contains("Thanks, Tuesday works."));
    mailbox.run(&["push"], "");
    let drafts: Vec<_> = fs::read_dir(mailbox.server("Drafts"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "eml"))
        .collect();
    assert_eq!(drafts.len(), 1);
}
