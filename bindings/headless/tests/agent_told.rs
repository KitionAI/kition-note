//! What an agent is told is so, through the kits' MCP server's tools on the `kition-note`
//! executable:
//!
//! - A member a command cannot do without is listed as required, and a call without it is refused
//!   by the member's name, never by one only the editor has.
//! - Ticking a task leaves the note's word count.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::path::PathBuf;

use common::{FILE, ME, NOTE, kit};
use kition_kits::KitManager;
use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use serde_json::{Value, json};

struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-note-told-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        std::fs::write(dir.join(FILE), NOTE).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-note"))))]);
        Self { kits, dir }
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), ME).await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, &input).await.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    async fn close(self) {
        self.kits.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_id_a_command_cannot_do_without_is_listed_as_required() {
    let ws = Workspace::new("required");
    // Each command, with a call that gives everything but the member named.
    for (command, missing, params) in [
        ("block.setId", "blockId", json!({ "to": "x" })),
        ("heading.setLevel", "id", json!({ "level": 2 })),
        ("link.update", "id", json!({ "destination": "Plan" })),
        ("section.delete", "id", json!({})),
        ("section.move", "id", json!({ "to": "section:2", "position": "after" })),
        ("section.move", "to", json!({ "id": "section:2", "position": "after" })),
        ("section.read", "id", json!({})),
        ("section.replace", "id", json!({ "markdown": "Text" })),
        ("table.align", "id", json!({ "column": 0, "align": "left" })),
        ("table.deleteColumn", "id", json!({ "column": 0 })),
        ("table.deleteRow", "id", json!({ "row": 1 })),
        ("table.format", "id", json!({})),
        ("table.insertColumn", "id", json!({ "at": 0 })),
        ("table.insertRow", "id", json!({ "at": 1 })),
        ("table.moveColumn", "id", json!({ "from": 0, "to": 1 })),
        ("table.moveRow", "id", json!({ "from": 1, "to": 2 })),
        ("table.read", "id", json!({})),
        ("table.setCell", "id", json!({ "row": 1, "column": 0, "text": "3" })),
        ("task.set", "id", json!({ "checked": true })),
    ] {
        let listed = ws.ok("note_commands", json!({ "path": FILE, "query": command, "detail": true })).await;
        let schema = &listed["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == command).unwrap()["params"];
        let required = schema["required"].as_array().unwrap_or_else(|| panic!("{command}: {schema}"));
        assert!(required.iter().any(|name| name == missing), "{command}: `{missing}` is not listed as required: {schema}");
        let refused = ws.call("note_run", &json!({ "path": FILE, "steps": [{ "command": command, "params": params }] })).await.map(|ran| ran.output);
        let refused = refused.err().unwrap_or_else(|| panic!("{command} ran without `{missing}`")).message;
        assert!(refused.contains(&format!("`{missing}`")), "{command}: names `{missing}`: {refused}");
        for editors in ["table is required", "line is required"] {
            assert!(!refused.contains(editors), "{command}: {refused}");
        }
    }
    // A section or a table goes at the note's end when no section is named.
    for command in ["section.insert", "table.add"] {
        let listed = ws.ok("note_commands", json!({ "path": FILE, "query": command, "detail": true })).await;
        let schema = &listed["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == command).unwrap()["params"];
        assert!(!schema["required"].as_array().unwrap().iter().any(|name| name == "id"), "{command}: {schema}");
    }
    assert_eq!(std::fs::read_to_string(ws.dir.join(FILE)).unwrap(), NOTE, "nothing ran");
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ticking_a_task_leaves_the_word_count() {
    let ws = Workspace::new("words");
    let before = ws.ok("note_inspect", json!({ "path": FILE })).await["details"].clone();
    let task = before["tasks"]["list"][0]["id"].clone();
    ws.ok("note_run", json!({ "path": FILE, "steps": [{ "command": "task.set", "params": { "id": task, "checked": true } }] })).await;
    let after = ws.ok("note_inspect", json!({ "path": FILE })).await["details"].clone();
    assert_eq!(after["tasks"]["list"][0]["checked"], true, "{}", after["tasks"]);
    assert!(before["words"].as_u64().is_some(), "{before}");
    assert_eq!(after["words"], before["words"]);
    ws.close().await;
}
