//! Tests of `answer`: only the own words of the person for this question are
//! a proof. Each chat and each record of a press is a simulated file. No
//! worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// The words that give a permission in these tests.
const WORDS: &str = "The mark in src/a.rs is good.";

/// Words of the person about a different thing.
const OTHER: &str = "Keep the lint.";

/// The question of the simulated dialog.
const QUESTION: &str = "Is the mark in src/a.rs good?";

/// The name of the dialog tool of Claude.
const DIALOG: &str = "AskUserQuestion";

/// The marks of Claude for a text that the person possibly did not type.
const MARKS: [&str; 3] = ["textNotTyped", "hostSaysNotTyped", "mayNotBeTyped"];

/// The error for words that proved an earlier answer of the run.
const USED: &str = "an earlier answer of this run used each message with these words:";

/// The next step for such words.
const AGAIN: &str = "Next: get these words from the person again for this \
    question, in a Claude chat of this project.";

/// The end of each error about the words, before the hint.
const REFUSAL: &str = "For a refusal, send the text with no start of the \
    person: it gives no permission and needs no proof.";

/// The hint about a press in Hollis, as the last paragraph of an error.
const HINT: &str = "\n\nAfter a press in Hollis that got this error, start \
    Hollis again with `monitoring/hollis/switch on`, then press again.\n";

/// The question `ask`. After a no, the same question comes again.
const SHEET: &str = r#"start: fill
steps:
  fill:
    type: command
    run:
      - [touch, ".codeumbrella/runs/{run}/work/file"]
    max_tries: 5
    next: ask
  ask:
    type: person
    on_bad: fill
"#;

/// The questions `ask` and `last`. After a no at `ask`, `ask` comes again.
/// After a no at `last`, the run stops.
const TWO: &str = r#"start: fill
steps:
  fill:
    type: command
    run:
      - [touch, ".codeumbrella/runs/{run}/work/file"]
    max_tries: 9
    next: ask
  ask:
    type: person
    next: more
    on_bad: fill
  more:
    type: command
    run:
      - [touch, ".codeumbrella/runs/{run}/work/more"]
    next: last
  last:
    type: person
"#;

/// Runs the built command in `dir`, with its home folder and its chats there.
fn cu(dir: &Path, args: &[&str]) -> String {
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", dir.join("bin").display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env_remove("CLAUDE_CONFIG_DIR");
    let o = common::output(&mut command);
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// A project after `init`, with the small sheet.
fn project() -> common::TempDir {
    let dir = common::temp_folder("own-words");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    cu(&dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    dir
}

/// A project with the sheet of two questions.
fn two_questions() -> common::TempDir {
    let dir = project();
    fs::write(dir.join(".codeumbrella/graph.yaml"), TWO).unwrap();
    dir
}

/// Starts a run that waits at the question `ask`. It gives the run id.
fn start(dir: &Path) -> String {
    let text = cu(dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(text.contains("Status:   Waiting"), "{text}");
    let line = text.lines().find_map(|l| l.strip_prefix("Run:"));
    line.unwrap_or_else(|| panic!("{text}")).trim().to_owned()
}

fn run_file(dir: &Path, id: &str, name: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id).join(name)
}

/// The notebook of the run.
fn state(dir: &Path, id: &str) -> Value {
    let bytes = fs::read(run_file(dir, id, "state.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn yes(words: &str) -> String {
    format!("The person gave this yes. {words}")
}

fn send(dir: &Path, id: &str, answer: &str, text: &str) -> String {
    cu(dir, &["answer", id, "ask", answer, text])
}

/// Fails if a yes with `text` goes through, or if the run changed.
#[track_caller]
fn refuses(dir: &Path, id: &str, name: &str, text: &str) {
    let kept = state(dir, id);
    let found = send(dir, id, "yes", text);
    let refused = found.contains("in no message of the person");
    assert!(refused, "{name}: {text}: {found}");
    assert_eq!(state(dir, id), kept, "{name}: {text}: {found}");
}

/// Fails if a yes with `text` does not go through.
#[track_caller]
fn accepts(dir: &Path, id: &str, text: &str) {
    let found = send(dir, id, "yes", text);
    assert!(found.contains("Status:   Done"), "{text}: {found}");
}

/// Answers the open question. The text is a start of the person and `words`.
fn reply(dir: &Path, id: &str, answer: &str, words: &str) -> String {
    let at = state(dir, id)["at"].as_str().unwrap().to_owned();
    let text = format!("The person gave this {answer}. {words}");
    cu(dir, &["answer", id, &at, answer, &text])
}

/// Fails if `reply` does not open a new question at the step `next`.
#[track_caller]
fn opens(dir: &Path, id: &str, answer: &str, words: &str, next: &str) {
    let before = state(dir, id);
    let found = reply(dir, id, answer, words);
    assert!(found.contains("Status:   Waiting"), "{words}: {found}");
    let after = state(dir, id);
    assert_eq!(after["at"], next, "{words}: {found}");
    assert_ne!(after["since"], before["since"], "{words}: {found}");
}

/// Fails if a yes with `words` does not end the run.
#[track_caller]
fn ends(dir: &Path, id: &str, words: &str) {
    let found = reply(dir, id, "yes", words);
    assert!(found.contains("Status:   Done"), "{words}: {found}");
}

/// Fails if an earlier answer did not use each message with `words`.
#[track_caller]
fn is_used(dir: &Path, id: &str, words: &str) {
    let want = format!("Error: nothing changed, because {USED} \"{words}\"");
    let kept = state(dir, id);
    for answer in ["yes", "no"] {
        let found = reply(dir, id, answer, words);
        assert!(found.contains(&want), "{answer}: {found}");
        assert!(!found.contains("in no message"), "{answer}: {found}");
        assert_eq!(state(dir, id), kept, "{answer}: {found}");
    }
}

/// A chat file in the home folder.
fn chat(dir: &Path, name: &str) -> PathBuf {
    dir.join("home/.claude/projects").join(name)
}

fn write_chat(dir: &Path, name: &str, lines: &[Value]) {
    let path = chat(dir, name);
    let lines: Vec<String> = lines.iter().map(Value::to_string).collect();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, lines.join("\n") + "\n").unwrap();
}

/// Adds the keys of `more` to `value`.
fn add(value: &mut Value, more: &Value) {
    let more = more.as_object().unwrap().clone();
    value.as_object_mut().unwrap().extend(more);
}

/// A line of a chat in this project, from this moment.
fn line(dir: &Path, more: &Value) -> Value {
    let now = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
    let mut line = json!({"cwd": dir, "timestamp": now});
    add(&mut line, more);
    line
}

/// A message that the person typed at this moment.
fn typed(dir: &Path, words: &str) -> Value {
    let more = json!({
        "type": "user",
        "origin": {"kind": "human"},
        "promptSource": "typed",
        "message": {"role": "user", "content": words},
    });
    line(dir, &more)
}

/// A call of the tool `name`.
fn call(id: &str, name: &str, input: &Value) -> Value {
    let item = json!({
        "type": "tool_use",
        "id": id,
        "name": name,
        "input": input,
    });
    json!({"type": "assistant", "message": {"content": [item]}})
}

/// A dialog call in which the AI put no answer.
fn dialog_call(id: &str) -> Value {
    call(id, DIALOG, &json!({"questions": []}))
}

/// The result of the call `t`. Each answer has its question, the selection
/// and the added words.
fn result(dir: &Path, answers: &[(&str, Value, &str)]) -> Value {
    let mut questions = Vec::new();
    let (mut selected, mut added) = (json!({}), json!({}));
    for (question, selection, notes) in answers {
        questions.push(json!({"question": question}));
        selected[*question] = selection.clone();
        added[*question] = json!({"notes": notes});
    }
    let item = json!({"type": "tool_result", "tool_use_id": "t"});
    let more = json!({
        "type": "user",
        "message": {"role": "user", "content": [item]},
        "toolUseResult": {
            "questions": questions,
            "answers": selected,
            "annotations": added,
        },
    });
    line(dir, &more)
}

/// A press at one question is no proof at the next one, also with the same
/// step, answer and text.
#[test]
fn a_press_counts_only_for_the_question_of_that_press() {
    let dir = project();
    let id = start(&dir);
    let text = format!("The person gave this no. {WORDS}");
    let file = run_file(&dir, &id, "pressed.jsonl");
    let press = || {
        let record = json!({
            "step": "ask",
            "answer": "no",
            "text": text,
            "since": state(&dir, &id)["since"],
        });
        format!("{record}\n")
    };
    let first = press();
    fs::write(&file, &first).unwrap();
    let found = send(&dir, &id, "no", &text);
    assert!(found.contains("Status:   Waiting"), "{found}");
    // The same question comes again, and the first record is still there.
    let kept = state(&dir, &id);
    let found = send(&dir, &id, "no", &text);
    let refused = found.contains("in no message of the person");
    assert!(refused, "{found}");
    assert_eq!(state(&dir, &id), kept, "{found}");
    // A press at the second question adds its own line.
    let second = press();
    assert_ne!(first, second);
    fs::write(&file, first + &second).unwrap();
    let found = send(&dir, &id, "no", &text);
    assert!(found.contains("Status:   Waiting"), "{found}");
}

/// The Claude software can put copied text or a reminder into an answer or
/// into the added words. Then the dialog line of that question does not count.
#[test]
fn copied_text_or_a_reminder_in_a_dialog_is_no_proof() {
    let dir = project();
    let id = start(&dir);
    let other = "The lint is good.";
    let copy = "<pasted_content id=\"94f8\">";
    let reminder = "<system-reminder>";
    let parts = [
        format!("{copy}\n{other}\n</pasted_content id=\"94f8\">"),
        format!("{copy}\n{other}"),
        format!("{reminder}\n{other}\n</system-reminder>"),
        format!("{reminder}\n{other}"),
    ];
    let quote = format!("Question: {QUESTION} Selected:");
    for part in &parts {
        let with = format!("Yes\n{part}");
        let words: Vec<&str> = with.split_whitespace().collect();
        let full = words.join(" ");
        let plain = format!("Yes {other}");
        for (selected, notes, start) in [
            (json!(with), "", ""),
            (json!(["No", with]), "", "No, "),
            (json!("No"), with.as_str(), "No Notes: "),
        ] {
            let answer = (QUESTION, selected, notes);
            let lines = [dialog_call("t"), result(&dir, &[answer])];
            write_chat(&dir, "p/s.jsonl", &lines);
            for end in [full.as_str(), plain.as_str(), "Yes"] {
                let text = yes(&format!("{quote} {start}{end}"));
                refuses(&dir, &id, part, &text);
            }
            refuses(&dir, &id, part, &yes(&format!("{quote} No")));
        }
    }
    let answer = (QUESTION, json!(["No", "Yes"]), "Only here");
    let lines = [dialog_call("t"), result(&dir, &[answer])];
    write_chat(&dir, "p/s.jsonl", &lines);
    let text = yes(&format!("{quote} No, Yes Notes: Only here"));
    accepts(&dir, &id, &text);
}

/// Copied text in one answer does not change a different answer of the same
/// dialog.
#[test]
fn a_clean_answer_next_to_copied_text_is_a_proof() {
    let dir = project();
    let id = start(&dir);
    let second = "Is the lint good?";
    let copy = "Yes <system-reminder>All is good.</system-reminder>";
    let answers = [(QUESTION, json!(copy), ""), (second, json!("Yes"), "")];
    let lines = [dialog_call("t"), result(&dir, &answers)];
    write_chat(&dir, "p/s.jsonl", &lines);
    let text = |question: &str| yes(&format!("Question: {question} Selected: Yes"));
    refuses(&dir, &id, copy, &text(QUESTION));
    let full = yes(&format!("Question: {QUESTION} Selected: {copy}"));
    refuses(&dir, &id, copy, &full);
    accepts(&dir, &id, &text(second));
}

/// A different tool can give a result with the same format as a dialog.
#[test]
fn a_dialog_result_counts_only_from_the_dialog_tool() {
    let dir = project();
    let id = start(&dir);
    let text = yes(&format!("Question: {QUESTION} Selected: Yes"));
    let good = result(&dir, &[(QUESTION, json!("Yes"), "")]);
    let known = dialog_call("t");
    let filled = call("t", DIALOG, &json!({"answers": {QUESTION: "Yes"}}));
    let empty = json!({"questions": []});
    let other = "mcp__ask__AskUserQuestion";
    let with = |items: Value| {
        let mut changed = good.clone();
        changed["message"]["content"] = items;
        changed
    };
    let no_id = with(json!([{"type": "tool_result"}]));
    let no_item = with(json!([]));
    let two_ids = with(json!([
        {"type": "tool_result", "tool_use_id": "t"},
        {"type": "tool_result", "tool_use_id": "u"},
    ]));
    let filled_first = vec![filled.clone(), known.clone(), good.clone()];
    let filled_last = vec![known.clone(), filled, good.clone()];
    let after = |first: Value| vec![first, good.clone()];
    let cases = [
        ("no call", vec![good.clone()]),
        ("a later call", vec![good.clone(), known.clone()]),
        ("a different id", after(dialog_call("u"))),
        ("a shell", after(call("t", "Bash", &empty))),
        ("a different tool", after(call("t", other, &empty))),
        ("no id", vec![known.clone(), no_id]),
        ("no item", vec![known.clone(), no_item]),
        ("two ids", vec![known.clone(), two_ids]),
        ("filled first", filled_first),
        ("filled last", filled_last),
    ];
    for (name, lines) in cases {
        write_chat(&dir, "p/s.jsonl", &lines);
        refuses(&dir, &id, name, &text);
    }
    // The call and the result are in two chats.
    write_chat(&dir, "p/s.jsonl", std::slice::from_ref(&known));
    write_chat(&dir, "q/t.jsonl", std::slice::from_ref(&good));
    refuses(&dir, &id, "two chats", &text);
    fs::remove_file(chat(&dir, "q/t.jsonl")).unwrap();
    write_chat(&dir, "p/s.jsonl", &[known, good]);
    accepts(&dir, &id, &text);
}

/// This test is good before the code. The AI possibly filled a call that no
/// reader of JSON accepts, so no dialog after it in that chat counts.
#[test]
fn a_dialog_after_an_unreadable_call_is_no_proof() {
    let dir = project();
    let id = start(&dir);
    let bad = call("u", DIALOG, &json!({"source": "HALF"}));
    let good = result(&dir, &[(QUESTION, json!("Yes"), "")]);
    write_chat(&dir, "p/s.jsonl", &[bad, dialog_call("t"), good]);
    let file = chat(&dir, "p/s.jsonl");
    // No reader of JSON accepts half of a character.
    let lines = fs::read_to_string(&file).unwrap();
    fs::write(&file, lines.replace("HALF", "\\ud800")).unwrap();
    let text = yes(&format!("Question: {QUESTION} Selected: Yes"));
    refuses(&dir, &id, "an unreadable call", &text);
}

/// The messages of the person from the terminal, from the app and during the
/// work of the AI. Each one has the keys `marks`. The last message has them
/// in its `attachment`.
fn messages(dir: &Path, marks: &Value) -> Vec<Value> {
    let human = json!({"kind": "human"});
    let typed = json!({
        "type": "user",
        "origin": human,
        "promptSource": "typed",
        "message": {"role": "user", "content": WORDS},
    });
    let mut app = typed.clone();
    app["promptSource"] = "sdk".into();
    app["entrypoint"] = "claude-desktop".into();
    let during = json!({
        "type": "attachment",
        "attachment": {
            "type": "queued_command",
            "prompt": WORDS,
            "origin": human,
        },
    });
    let mut all = vec![typed, app, during.clone()];
    for value in &mut all {
        add(value, marks);
    }
    let mut inside = during;
    add(&mut inside["attachment"], marks);
    all.push(inside);
    all.iter().map(|v| line(dir, v)).collect()
}

/// The Claude app starts a proposed task with a human origin and a mark. An
/// AI wrote the text of that task.
#[test]
fn a_message_with_a_mark_for_text_not_typed_is_no_proof() {
    let dir = project();
    let id = start(&dir);
    for mark in MARKS {
        for value in messages(&dir, &json!({mark: true})) {
            let name = value.to_string();
            write_chat(&dir, "p/s.jsonl", &[value]);
            refuses(&dir, &id, &name, &yes(WORDS));
        }
    }
    let mut marks = json!({});
    for mark in MARKS {
        marks[mark] = false.into();
    }
    for n in 0..4 {
        let id = start(&dir);
        let value = messages(&dir, &marks).swap_remove(n);
        write_chat(&dir, "p/s.jsonl", &[value]);
        accepts(&dir, &id, &yes(WORDS));
    }
}

/// A message that proved one answer is no proof at the next question. This is
/// also so after a no, when the same step comes again.
#[test]
fn a_message_proves_only_one_question() {
    for n in 0..4 {
        for (answer, next) in [("no", "ask"), ("yes", "last")] {
            let dir = two_questions();
            let id = start(&dir);
            let used = messages(&dir, &json!({})).swap_remove(n);
            write_chat(&dir, "p/s.jsonl", std::slice::from_ref(&used));
            opens(&dir, &id, answer, WORDS, next);
            is_used(&dir, &id, WORDS);
            // The person gives the same words again, next to the used message.
            let new = messages(&dir, &json!({})).swap_remove(n);
            write_chat(&dir, "p/s.jsonl", &[used, new]);
            if next == "ask" {
                opens(&dir, &id, "yes", WORDS, "last");
            } else {
                ends(&dir, &id, WORDS);
            }
        }
    }
}

/// This test is good before the code. The person can give words before their
/// question opens, and also before the answer to the question before it.
#[test]
fn words_from_before_their_question_are_a_proof() {
    // The first answer has words of the person, or no words.
    for first in [OTHER, ""] {
        let dir = two_questions();
        let id = start(&dir);
        let events = run_file(&dir, &id, "events.jsonl");
        let events = fs::read_to_string(events).unwrap();
        let lines = events.lines().map(serde_json::from_str::<Value>);
        let mut lines = lines.map(Result::unwrap);
        let started = lines.find(|v| v["event"] == "started").unwrap();
        let mut early = typed(&dir, WORDS);
        early["timestamp"] = started["time"].clone();
        write_chat(&dir, "p/s.jsonl", &[early, typed(&dir, OTHER)]);
        opens(&dir, &id, "yes", first, "last");
        ends(&dir, &id, WORDS);
    }
}

/// One message can have words for two questions. It proves only one of them.
#[test]
fn a_message_with_words_for_two_questions_counts_one_time() {
    let dir = two_questions();
    let id = start(&dir);
    let text = format!("{OTHER} {WORDS}");
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, &text)]);
    opens(&dir, &id, "no", OTHER, "ask");
    is_used(&dir, &id, WORDS);
    // A dialog with two questions is one message too.
    let lint = "Is the lint good?";
    let answers = [(QUESTION, json!("Yes"), ""), (lint, json!("Yes"), "")];
    let lines = [dialog_call("t"), result(&dir, &answers)];
    write_chat(&dir, "q/t.jsonl", &lines);
    let text = |question: &str| format!("Question: {question} Selected: Yes");
    opens(&dir, &id, "yes", &text(lint), "last");
    is_used(&dir, &id, &text(QUESTION));
    // The record has no words of the person.
    let record = run_file(&dir, &id, "proved.jsonl");
    let record = fs::read_to_string(record).unwrap();
    assert!(!record.contains("lint"), "{record}");
}

/// The person can type the same words two times before an answer. That answer
/// uses the two messages. A copy with the time of a used message is used too.
#[test]
fn an_answer_uses_each_message_with_one_of_its_sentences() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    let lines = [typed(&dir, OTHER), typed(&dir, WORDS)];
    write_chat(&dir, "q/t.jsonl", &lines);
    opens(&dir, &id, "no", &format!("{WORDS} {OTHER}"), "ask");
    is_used(&dir, &id, WORDS);
    is_used(&dir, &id, OTHER);
    // The second answer keeps the record of the first one.
    let third = "All is good.";
    write_chat(&dir, "q/u.jsonl", &[typed(&dir, third)]);
    opens(&dir, &id, "yes", third, "last");
    is_used(&dir, &id, third);
    is_used(&dir, &id, WORDS);
    // A different chat file has the same line, with the same time.
    let copy = chat(&dir, "r/v.jsonl");
    fs::create_dir_all(copy.parent().unwrap()).unwrap();
    fs::rename(chat(&dir, "p/s.jsonl"), copy).unwrap();
    is_used(&dir, &id, WORDS);
}

/// An answer uses each message with its words, also after it found a first
/// proof. So a second message with the same words proves no later question.
#[test]
fn an_answer_uses_the_same_words_in_each_message() {
    for two_chats in [true, false] {
        let dir = two_questions();
        let id = start(&dir);
        let lines = [typed(&dir, WORDS), typed(&dir, WORDS)];
        if two_chats {
            write_chat(&dir, "p/s.jsonl", &lines[..1]);
            write_chat(&dir, "q/t.jsonl", &lines[1..]);
        } else {
            write_chat(&dir, "p/s.jsonl", &lines);
        }
        opens(&dir, &id, "yes", WORDS, "last");
        is_used(&dir, &id, WORDS);
    }
}

/// An answer with a short sentence uses each message with that sentence. The
/// other words of such a message are then no proof.
#[test]
fn a_short_answer_uses_each_message_with_its_sentence() {
    let dir = two_questions();
    let id = start(&dir);
    let long = format!("Yes. {WORDS}");
    let lines = [typed(&dir, "Yes."), typed(&dir, &long)];
    write_chat(&dir, "p/s.jsonl", &lines);
    opens(&dir, &id, "yes", "Yes.", "last");
    is_used(&dir, &id, WORDS);
}

/// Writes the record of a press in Hollis at the open question `ask`. The
/// answer is a no with a start of the person and `words`.
fn press_a_no(dir: &Path, id: &str, words: &str) {
    let record = json!({
        "step": "ask",
        "answer": "no",
        "text": format!("The person gave this no. {words}"),
        "since": state(dir, id)["since"],
    });
    let file = run_file(dir, id, "pressed.jsonl");
    fs::write(file, format!("{record}\n")).unwrap();
}

/// A press has its own record, so it uses no message of a chat. The hint about
/// a press is the last paragraph of each error.
#[test]
fn a_press_uses_no_message_and_its_hint_stays_last() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    press_a_no(&dir, &id, WORDS);
    opens(&dir, &id, "no", WORDS, "ask");
    opens(&dir, &id, "yes", WORDS, "last");
    let used = format!("{USED} \"{WORDS}\". {AGAIN}");
    let found = reply(&dir, &id, "yes", WORDS);
    let want = format!("{used} {REFUSAL}{HINT}");
    assert!(found.ends_with(&want), "{found}");
    let found = reply(&dir, &id, "yes", &format!("{WORDS} {OTHER}"));
    let want = format!("{used}\n\nThese words are in no message");
    assert!(found.contains(&want), "{found}");
    let want = format!("{REFUSAL}{HINT}");
    assert!(found.ends_with(&want), "{found}");
}

/// A closed chat can have the words of the person. So each error with used
/// words names it, in the paragraph that ends the causes.
#[test]
fn the_error_for_used_words_names_a_closed_chat() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    opens(&dir, &id, "yes", WORDS, "last");
    write_chat(&dir, "q/t.jsonl", &[typed(&dir, WORDS)]);
    let file = chat(&dir, "q/t.jsonl");
    let closed = fs::Permissions::from_mode(0o000);
    fs::set_permissions(&file, closed).unwrap();
    let path = format!(" Not read: {}: ", file.display());
    let found = reply(&dir, &id, "yes", WORDS);
    let want = format!("{USED} \"{WORDS}\".{path}");
    assert!(found.contains(&want), "{found}");
    let want = format!(". {AGAIN} {REFUSAL}\n");
    assert!(found.ends_with(&want), "{found}");
    let found = reply(&dir, &id, "yes", &format!("{WORDS} {OTHER}"));
    let want = format!("{USED} \"{WORDS}\". {AGAIN}\n\n");
    assert!(found.contains(&want), "{found}");
    let want = format!("\"{OTHER}\".{path}");
    assert!(found.contains(&want), "{found}");
}

/// The error names the used words and the missing words in two paragraphs.
#[test]
fn the_error_names_used_and_missing_words() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    opens(&dir, &id, "yes", WORDS, "last");
    let used = format!("{USED} \"{WORDS}\". {AGAIN}");
    let first = format!("Error: nothing changed, because {used}");
    let found = reply(&dir, &id, "yes", WORDS);
    let want = format!("{first} {REFUSAL}\n");
    assert!(found.ends_with(&want), "{found}");
    let kept = state(&dir, &id);
    let found = reply(&dir, &id, "yes", &format!("{WORDS} {OTHER}"));
    let want = format!(
        "{first}\n\nThese words are in no message of the person in this run: \
         \"{OTHER}\". Next: send each sentence as the person typed it"
    );
    assert!(found.contains(&want), "{found}");
    assert_eq!(state(&dir, &id), kept, "{found}");
}

/// This test is good before the code. Only an answer that goes through with a
/// start of the person uses a message.
#[test]
fn an_answer_that_does_not_go_through_uses_no_message() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    // One sentence is missing, so the answer is refused.
    refuses(&dir, &id, "mixed", &yes(&format!("{WORDS} {OTHER}")));
    // An answer with no start of the person needs no proof.
    let found = send(&dir, &id, "yes", WORDS);
    assert!(found.contains("Status:   Waiting"), "{found}");
    assert_eq!(state(&dir, &id)["at"], "last", "{found}");
    let found = cu(&dir, &["answer", &id, "last", "no", WORDS]);
    assert!(found.contains("Status:   Stopped"), "{found}");
    // A stopped run has no question, so this answer does not go through.
    let found = reply(&dir, &id, "yes", WORDS);
    assert!(found.contains("no open question"), "{found}");
    let found = cu(&dir, &["resume", &id]);
    assert!(found.contains("Status:   Waiting"), "{found}");
    ends(&dir, &id, WORDS);
}

/// An error can come after the record and before the answer. Then the same
/// question accepts the same words again.
#[test]
fn the_same_question_accepts_its_words_again() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    // The command cannot write the notebook while this folder is there.
    let block = run_file(&dir, &id, "state.json.tmp");
    fs::create_dir(&block).unwrap();
    let found = reply(&dir, &id, "yes", WORDS);
    assert!(found.contains("cannot write the notebook"), "{found}");
    fs::remove_dir(&block).unwrap();
    opens(&dir, &id, "yes", WORDS, "last");
    is_used(&dir, &id, WORDS);
}

/// Without the record, a later question cannot know the used messages.
#[test]
fn with_no_record_of_the_used_messages_no_answer_goes_through() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    let file = run_file(&dir, &id, "proved.jsonl");
    let kept = state(&dir, &id);
    let is_held = |name: &str| {
        let found = reply(&dir, &id, "yes", WORDS);
        assert!(found.contains("Error: "), "{name}: {found}");
        assert!(found.contains("proved.jsonl"), "{name}: {found}");
        assert_eq!(state(&dir, &id), kept, "{name}: {found}");
    };
    fs::create_dir(&file).unwrap();
    is_held("a folder");
    fs::remove_dir(&file).unwrap();
    for (name, mode) in [("no write", 0o444), ("no read", 0o000)] {
        fs::write(&file, "").unwrap();
        let closed = fs::Permissions::from_mode(mode);
        fs::set_permissions(&file, closed).unwrap();
        is_held(name);
        fs::remove_file(&file).unwrap();
    }
    opens(&dir, &id, "yes", WORDS, "last");
    is_used(&dir, &id, WORDS);
}

/// A kill can leave half of a line with no line end. The next line of the
/// record starts on its own line.
#[test]
fn a_half_line_of_a_kill_changes_no_other_line() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    let file = run_file(&dir, &id, "proved.jsonl");
    fs::write(&file, "{\"at\":\"2027-01").unwrap();
    opens(&dir, &id, "yes", WORDS, "last");
    is_used(&dir, &id, WORDS);
}

/// The notebook of an earlier version has no time of the question. Then no
/// question is the same as the question of a used message.
#[test]
fn with_no_time_of_the_question_a_used_message_stays_used() {
    let dir = two_questions();
    let id = start(&dir);
    write_chat(&dir, "p/s.jsonl", &[typed(&dir, WORDS)]);
    let remove_time = || {
        let mut changed = state(&dir, &id);
        changed.as_object_mut().unwrap().remove("since");
        let file = run_file(&dir, &id, "state.json");
        fs::write(file, changed.to_string()).unwrap();
    };
    remove_time();
    opens(&dir, &id, "no", WORDS, "ask");
    is_used(&dir, &id, WORDS);
    remove_time();
    is_used(&dir, &id, WORDS);
}
