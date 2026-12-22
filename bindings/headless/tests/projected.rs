//! The note's projection in the object model: sections, tasks, tables, links and properties are
//! projected objects of kition-sdk (computed from the body, never stored), so `note_query` and the
//! object model's batch reach them. An agent writes through the commands (`note_run`); the batch
//! is what kit-env, workspace scripts and extensions write with (`model.batch`), which kition-sdk's
//! tools run for `note_batch` on the environment's route (`call_as_environment`); an agent is not
//! offered `_batch` (kit.json has no `agent.batch`). Raw batch writes apply only to types that declare a premise contract (the
//! shared comment types), and a raw write of the body is refused.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::path::PathBuf;

use common::*;
use kition_env::{EnvKit, GenerateOptions, Oracle, OracleOptions};
use serde_json::{Value, json};

/// The id `note_inspect` lists for the section whose heading path joined by ` › ` is `label`, or
/// the task whose text is `label`.
async fn id_where(f: &Fixture, kind: &str, label: &str) -> String {
    let details = f.ok("inspect", json!({})).await["details"].clone();
    let (list, read): (&Value, fn(&Value) -> String) = match kind {
        "section" => {
            (&details["outline"], |item| item["path"].as_array().unwrap().iter().map(|part| part.as_str().unwrap()).collect::<Vec<_>>().join(" › "))
        }
        "task" => (&details["tasks"]["list"], |item| item["text"].as_str().unwrap().to_owned()),
        other => panic!("no list of {other}"),
    };
    list.as_array().unwrap().iter().find(|item| read(item) == label).unwrap_or_else(|| panic!("{details}"))["id"].as_str().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn sections_hold_their_tasks_and_tables_in_the_object_model() {
    let f = Fixture::new();
    let tasks = id_where(&f, "section", "Launch plan › Tasks").await;
    let timeline = id_where(&f, "section", "Launch plan › Timeline").await;
    let read = f.ok("query", json!({ "objects": [tasks, timeline, "root"] })).await;
    let objects = read["objects"].as_array().unwrap();
    assert_eq!(objects[0]["fields"]["level"], json!(2), "{read}");
    assert_eq!(objects[0]["fields"]["tasks"].as_array().map(Vec::len), Some(2), "{read}");
    assert_eq!(objects[1]["fields"]["tables"].as_array().map(Vec::len), Some(1), "{read}");
    // Sections nest by heading level: `## Tasks` is among the sections of `# Launch plan`.
    let top = id_where(&f, "section", "Launch plan").await;
    assert_eq!(objects[2]["fields"]["sections"], json!([top]), "{read}");
    let read = f.ok("query", json!({ "objects": [top] })).await;
    assert_eq!(read["objects"][0]["fields"]["sections"].as_array().map(Vec::len), Some(5), "{read}");
    assert!(read["objects"][0]["fields"]["sections"].as_array().unwrap().contains(&json!(tasks)), "{read}");
    // Nothing projected is written into the file.
    assert_eq!(f.text(), NOTE);
    f.shutdown().await;
}

/// A task's box set through the object model runs `task.set`; another writer's change of the
/// same task since `basis` refuses it (`changed`), a change elsewhere does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_batch_set_of_a_task_box_rests_on_that_box() {
    let f = Fixture::new();
    let book = id_where(&f, "task", "Book the review meeting ^book").await;
    let set = |basis: &str| json!({ "basis": basis, "ops": [{ "op": "set", "target": book, "field": "checked", "value": true }] });
    let basis = f.observe().await;
    f.colleague(&[("text.findReplace", json!({ "find": "Some closing notes.", "replace": "Other notes." }))]);
    f.batch(set(&basis)).await.unwrap();
    assert!(f.text().contains("- [x] Book the review meeting ^book"), "{}", f.text());
    let basis = f.observe().await;
    f.colleague(&[("task.set", json!({ "blockId": "book", "checked": false }))]);
    let refused = f.batch(set(&basis)).await.unwrap_err();
    assert_eq!(reasons(&refused), "changed", "{refused}");
    assert!(f.text().contains("- [ ] Book the review meeting ^book"), "{}", f.text());
    f.shutdown().await;
}

/// Raw writes need their type's premise contract (`batchOps`). The body is written by commands
/// and declares none, so a raw write of it is refused before anything runs. The comment types are
/// kition-sdk's shared ones, which declare theirs, so a raw write of a thread's `resolved` or of
/// its anchor applies.
#[tokio::test(flavor = "multi_thread")]
async fn raw_batch_writes_apply_only_to_types_with_a_premise_contract() {
    let f = Fixture::new();
    let added =
        f.ok("run", json!({ "steps": [{ "command": "comment.add", "params": { "anchor": { "quote": "Beta build" }, "body": "Which?" } }] })).await;
    let thread = added["completed"][0]["result"]["id"].as_str().unwrap().to_owned();
    // The object model names the thread by the KDM state's id.
    let object = thread.trim_start_matches("thread:").to_owned();
    let refused = f.batch(json!({ "ops": [{ "op": "text.insert", "target": "root", "field": "body", "index": 0, "text": "x" }] })).await.unwrap_err();
    assert!(refused.to_string().contains("premise contract"), "{refused}");
    assert_eq!(f.text(), NOTE);
    f.batch(json!({ "ops": [{ "op": "set", "target": object, "field": "resolved", "value": true }] })).await.unwrap();
    // An anchor is a `kdm.CommentAnchor`: a range's ends outside `range` are refused.
    let refused =
        f.batch(json!({ "ops": [{ "op": "set", "target": object, "field": "anchor", "value": { "start": 0, "end": 1 } }] })).await.unwrap_err();
    assert!(refused.to_string().contains("CommentThread.anchor"), "{refused}");
    f.batch(json!({ "ops": [{ "op": "set", "target": object, "field": "anchor", "value": { "range": { "start": 0, "end": 1 } } }] })).await.unwrap();
    let read = f.ok("run", json!({ "steps": [{ "command": "comment.list", "params": {} }] })).await;
    let threads = read["completed"][0]["result"]["threads"].as_array().unwrap().clone();
    let written = threads.iter().find(|candidate| candidate["id"] == json!(thread)).unwrap_or_else(|| panic!("{read}"));
    assert_eq!(written["resolved"], json!(true), "{read}");
    assert_eq!(f.text(), NOTE);
    f.shutdown().await;
}

/// A generated task's object-model operations as the commands an agent runs for them, by the
/// kit's own declaration (`model/schema.json` `projectedOps`): `set` of `Task.checked` is
/// `task.set {id, checked}`, of `Section.level` `heading.setLevel {id, level}`, a section's
/// `delete` `section.delete {id}`.
fn as_steps(ops: &[Value]) -> Vec<Value> {
    let schema: Value = serde_json::from_str(include_str!("../../../crates/kdm/kdm-model/model/schema.json")).unwrap();
    ops.iter()
        .map(|op| {
            let target = op["target"].as_str().unwrap_or_else(|| panic!("an operation on a projected object: {op}"));
            let ty = match target.split_once(':').map(|(kind, _)| kind) {
                Some("task") => "Task",
                Some("section") => "Section",
                other => panic!("no projected operations on {other:?}: {op}"),
            };
            let key = match op["op"].as_str() {
                Some("set") => format!("set.{}", op["field"].as_str().unwrap()),
                Some("delete") => "delete".to_owned(),
                other => panic!("no projected operation {other:?}: {op}"),
            };
            let declared = &schema["types"][ty]["projectedOps"][&key];
            let mut params = serde_json::Map::new();
            for (param, from) in declared["params"].as_object().unwrap_or_else(|| panic!("{ty} declares {key}: {op}")) {
                params.insert(param.clone(), if from == "target" { json!(target) } else { op[from.as_str().unwrap()].clone() });
            }
            json!({ "command": declared["command"], "params": params })
        })
        .collect()
}

/// kit-env samples edits of the projection (a task's box, a heading's level, a section deleted)
/// and every task's oracle trace scores 1, replayed as an agent replays it: kit-env generates them
/// as operations of the object model, and the note offers an agent its commands, not `_batch`, so
/// each task's solution is the commands the kit declares for those operations (`as_steps`), which
/// the oracle runs through `note_run`.
#[tokio::test(flavor = "multi_thread")]
async fn kit_env_makes_tasks_from_the_projection() {
    let f = Fixture::new();
    let kit = EnvKit::new(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-note"))));
    let generated =
        kition_env::generate(&kit, &f.workspace, &GenerateOptions { count: 12, seed: 7, inverse_share: 0.0, ..Default::default() }).await.unwrap();
    assert!(generated.skipped.is_empty(), "{:?}", generated.skipped);
    assert!(!generated.tasks.is_empty(), "given up {:?}, excluded {:?}", generated.given_up, generated.excluded);
    let mut kinds = std::collections::BTreeSet::new();
    for task in &generated.tasks {
        let truth: &Value = &task.ground_truth;
        kinds.insert(truth.to_string().contains("\"Task\"") || truth.to_string().contains("\"Section\""));
        let mut task = task.clone();
        task.solution = as_steps(&task.solution);
        let mut oracle = Oracle::new(&task, OracleOptions::default());
        let trace = kition_env::trace(&kit, &f.workspace, &task, &mut oracle).await.unwrap();
        assert_eq!(trace.reward.reward, 1.0, "{}", trace.to_line());
    }
    assert!(kinds.contains(&true), "{:?}", generated.tasks.iter().map(|task| task.instruction.clone()).collect::<Vec<_>>());
    f.shutdown().await;
}
