//! Tests of the line `Note:` with control characters and terminal codes
//! in the note of the run. They use the built command and a simulated
//! `claude`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The start of the line `Note:`. The value starts at character 11.
const HEAD: &str = "Note:     ";

/// The start of the line `Cause:`.
const CAUSE: &str = "Cause:    ";

/// A new empty folder. The path is the full one, as the computer gives it.
fn folder(name: &str) -> common::TempDir {
    common::temp_folder(&format!("note-{name}"))
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.env("GIT_AUTHOR_NAME", "t");
    command.env("GIT_AUTHOR_EMAIL", "t@t");
    command.env("GIT_COMMITTER_NAME", "t");
    command.env("GIT_COMMITTER_EMAIL", "t@t");
    assert!(command.status().unwrap().success());
}

/// The built command, with the simulated tools first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let bin = dir.join("bin").display().to_string();
    let path = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{bin}:{path}"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.output().expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// The lines that the command printed on its standard output.
fn lines(o: &Output) -> Vec<String> {
    let text = String::from_utf8_lossy(&o.stdout);
    text.lines().map(str::to_owned).collect()
}

/// The value of the line that starts with `start`. The output must have
/// one such line.
fn value(o: &Output, start: &str) -> String {
    let all = lines(o);
    let values = all.iter().filter_map(|l| l.strip_prefix(start));
    let found: Vec<&str> = values.collect();
    assert_eq!(found.len(), 1, "{}", out(o));
    found[0].to_owned()
}

/// The value of the line `Note:`.
fn note(o: &Output) -> String {
    value(o, HEAD)
}

/// Each character of the set of D1 of the spec.
fn hidden() -> Vec<char> {
    let mut codes: Vec<u32> = (0..=0x1f).collect();
    codes.extend(0x7f..=0x9f);
    codes.push(0x61c);
    codes.extend(0x200e..=0x200f);
    codes.extend(0x2028..=0x202e);
    codes.extend(0x2066..=0x2069);
    codes.into_iter().filter_map(char::from_u32).collect()
}

/// The characters of the set that start a terminal code.
const STARTS: [char; 7] = [
    '\u{1b}', '\u{90}', '\u{98}', '\u{9b}', '\u{9d}', '\u{9e}', '\u{9f}',
];

/// Each character of the set that `status` prints as one space.
fn spaced() -> Vec<char> {
    let all = hidden().into_iter();
    all.filter(|c| !STARTS.contains(c)).collect()
}

/// True for a character that the standard output must not have.
/// The line end of each line is the one permitted control character.
fn bad(c: char) -> bool {
    c != '\n' && hidden().contains(&c)
}

/// Characters next to the hidden ones, and two plain ones. Each one stays.
const KEPT: &str = " ~\u{a0}\u{61b}\u{61d}\u{2010}\u{2027}\u{202f}é\u{1f44d}";

/// The second line that a stopped run prints about `resume`.
const RESUME: &str = "Resume only after the person says yes. An AI must not give this approval.";

fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

/// A notebook of a run with this status, task and note, at the step `at`.
fn notebook(status: &str, task: &str, at: &str, note: &str) -> Value {
    json!({
        "task": task,
        "status": status,
        "at": at,
        "note": note,
        "answer": null,
        "tries": {},
        "results": {},
        "prints": {},
        "last": null
    })
}

/// A notebook of a run that stopped at the step `build` with the note `note`.
fn stopped(note: &str) -> Value {
    notebook("Stopped", "a task", "build", note)
}

/// Writes `value` as the notebook of the run `id` in the project `dir`.
fn write_run(dir: &Path, id: &str, value: &Value) -> PathBuf {
    let run = run_dir(dir, id);
    fs::create_dir_all(&run).unwrap();
    let text = serde_json::to_string_pretty(value).unwrap();
    fs::write(run.join("state.json"), text).unwrap();
    run
}

/// Runs `status` on a stopped run with the note `raw`. Checks that the
/// output has no hidden character. Gives back the value of `Note:`.
fn shown(dir: &Path, raw: &str) -> String {
    write_run(dir, "run-1", &stopped(raw));
    let o = cu(dir, &["status", "run-1"]);
    assert!(o.status.success(), "{raw:?}: {}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{raw:?}: {}", out(&o));
    note(&o)
}

/// Checks each pair of a raw note and the value of `Note:` that it gives.
fn check_all(name: &str, pairs: &[(&str, &str)]) {
    let dir = folder(name);
    for (raw, want) in pairs {
        assert_eq!(shown(&dir, raw), *want, "{raw:?}");
    }
}

// ---------------------------------------------------------------------
// `status` on run folders that the test writes. There is no `lock` file,
// so the repair does nothing and makes no call of `ps`.
// ---------------------------------------------------------------------

#[test]
fn status_removes_the_codes_and_prints_a_space_for_each_other_character() {
    let raw = "Step build: a\u{1b}[2Kb\nStatus:   Done\rc\td\u{7f}e\u{9b}f\u{0}g";
    let dir = folder("status");
    let run = write_run(&dir, "run-1", &stopped(raw));
    let before = fs::read(run.join("state.json")).unwrap();
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = [
        "Run:      run-1".to_owned(),
        "Status:   Stopped".to_owned(),
        "Note:     Step build: ab Status:   Done c d e g".to_owned(),
        "To continue: codeumbrella resume run-1".to_owned(),
        RESUME.to_owned(),
        format!("More:     {}", run.join("log.jsonl").display()),
    ];
    assert_eq!(lines(&o), want, "{}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{}", out(&o));
    // The command does not change the notebook.
    assert_eq!(fs::read(run.join("state.json")).unwrap(), before);
}

#[test]
fn each_other_hidden_character_of_the_note_becomes_one_space() {
    let dir = folder("each");
    for c in spaced() {
        let code = u32::from(c);
        let raw = format!("a{c}b");
        assert_eq!(shown(&dir, &raw), "a b", "{code:#x}");
    }
}

#[test]
fn status_keeps_each_other_character_of_the_note() {
    let dir = folder("kept");
    for c in KEPT.chars() {
        let code = u32::from(c);
        let raw = format!("a{c}b");
        write_run(&dir, "run-1", &stopped(&raw));
        let o = cu(&dir, &["status", "run-1"]);
        assert!(o.status.success(), "{code:#x}: {}", out(&o));
        assert_eq!(note(&o), raw, "{code:#x}: {}", out(&o));
    }
}

#[test]
fn a_csi_code_with_esc_goes_away_in_full() {
    check_all(
        "csi",
        &[
            ("a\u{1b}[31mb", "ab"),
            ("a\u{1b}[1;31mb", "ab"),
            ("a\u{1b}[?25lb", "ab"),
            ("a\u{1b}[1 qb", "ab"),
            ("a\u{1b}[mb", "ab"),
            ("a\u{1b}[2J\u{1b}[Hb", "ab"),
        ],
    );
}

#[test]
fn an_osc_code_with_esc_goes_away_in_full() {
    check_all(
        "osc",
        &[
            ("a\u{1b}]0;title\u{7}b", "ab"),
            ("a\u{1b}]8;;https://x\u{1b}\\b", "ab"),
            ("a\u{1b}]0;x\u{1b}[31m\u{7}b", "ab"),
            ("a\u{1b}]0;x y\u{1b}\\b\u{7}c", "ab c"),
        ],
    );
}

#[test]
fn each_other_esc_goes_away_with_its_next_character() {
    check_all(
        "esc",
        &[
            ("a\u{1b}cb", "ab"),
            ("a\u{1b}7b", "ab"),
            ("a\u{1b}Mb", "ab"),
            ("a\u{1b}\\b", "ab"),
            ("a\u{1b}\nb", "ab"),
        ],
    );
}

#[test]
fn a_second_esc_starts_a_new_code() {
    check_all(
        "esc-esc",
        &[
            ("a\u{1b}\u{1b}[31mb", "ab"),
            ("a\u{1b}\u{1b}7b", "ab"),
            ("a\u{1b}\u{1b}]0;t\u{7}b", "ab"),
            ("a\u{1b}\u{1b}\u{1b}(0b", "ab"),
        ],
    );
}

#[test]
fn hide_works_on_characters_not_on_bytes() {
    check_all(
        "chars",
        &[
            ("a\u{1b}éb", "ab"),
            ("a\u{1b}\u{1f44d}b", "ab"),
            ("a\u{9b}1;2\u{e9}b", "aéb"),
            ("a\u{1b}[1\u{1b}[2mb", "ab"),
        ],
    );
}

#[test]
fn a_string_code_with_esc_goes_away_in_full() {
    check_all(
        "string",
        &[
            ("a\u{1b}Pq#0;2\u{1b}\\b", "ab"),
            ("a\u{1b}Xx y\u{1b}\\b", "ab"),
            ("a\u{1b}^x\u{9c}b", "ab"),
            ("a\u{1b}_Gf=1;x\u{1b}\\b", "ab"),
            ("a\u{1b}Px\u{7}y\u{1b}\\b", "ab"),
            ("a\u{1b}Px\u{1b}[31my\u{9c}b", "ab"),
        ],
    );
}

#[test]
fn the_one_character_starts_of_a_string_code_go_away_in_full() {
    check_all(
        "string-c1",
        &[
            ("a\u{90}q#0\u{1b}\\b", "ab"),
            ("a\u{98}x y\u{9c}b", "ab"),
            ("a\u{9e}x\u{1b}\\b", "ab"),
            ("a\u{9f}x\u{9c}b", "ab"),
        ],
    );
}

#[test]
fn an_osc_code_also_ends_at_the_one_character_end() {
    check_all(
        "osc-end",
        &[
            ("a\u{1b}]0;t\u{9c}b", "ab"),
            ("a\u{9d}0;t\u{9c}b", "ab"),
            ("a\u{9c}b", "a b"),
        ],
    );
}

#[test]
fn an_esc_with_middle_characters_goes_away_in_full() {
    check_all(
        "nf",
        &[
            ("a\u{1b}(0b", "ab"),
            ("a\u{1b}(Bb", "ab"),
            ("a\u{1b}#8b", "ab"),
            ("a\u{1b} %Gb", "ab"),
            ("a\u{1b}(\nb", "a b"),
            ("a\u{1b}(éb", "aéb"),
        ],
    );
}

#[test]
fn the_one_character_starts_of_csi_and_osc_go_away_in_full() {
    check_all(
        "c1",
        &[
            ("a\u{9b}31mb", "ab"),
            ("a\u{9b}?25hb", "ab"),
            ("a\u{9d}0;t\u{7}b", "ab"),
            ("a\u{9d}0;t\u{1b}\\b", "ab"),
        ],
    );
}

#[test]
fn a_code_with_no_end_goes_away_up_to_the_end_of_the_note() {
    check_all(
        "open",
        &[
            ("a\u{1b}", "a"),
            ("a\u{1b}[", "a"),
            ("a\u{1b}[12;3", "a"),
            ("a\u{1b}]0;title b", "a"),
            ("a\u{1b}]0;t\u{1b}", "a"),
            ("a\u{9b}", "a"),
            ("a\u{9b}1;2", "a"),
            ("a\u{9d}8;;x b", "a"),
            ("a\u{1b}Pq b", "a"),
            ("a\u{1b}_x\u{7}b", "a"),
            ("a\u{90}x b", "a"),
            ("a\u{9f}", "a"),
            ("a\u{1b}(", "a"),
            ("a\u{1b} %", "a"),
        ],
    );
}

#[test]
fn a_csi_code_ends_before_a_character_that_is_not_a_code_character() {
    check_all(
        "csi-end",
        &[
            ("a\u{1b}[1\nb", "a b"),
            ("a\u{1b}[1éb", "aéb"),
            ("a\u{1b}[1\u{202e}b", "a b"),
        ],
    );
}

#[test]
fn a_bracket_with_no_esc_before_it_stays() {
    check_all(
        "bracket",
        &[
            ("a[31mb", "a[31mb"),
            ("[2K]0;x\\c", "[2K]0;x\\c"),
            ("a [?25l b", "a [?25l b"),
        ],
    );
}

#[test]
fn the_limit_of_the_note_comes_after_hide() {
    let dir = folder("limit");
    let codes = format!("{}{}", "\u{1b}[31m".repeat(100), "é".repeat(350));
    assert_eq!(shown(&dir, &codes), "é".repeat(300));
    let tabs = format!("{}{}", "\t".repeat(150), "é".repeat(250));
    let want = format!("{}{}", " ".repeat(150), "é".repeat(150));
    assert_eq!(shown(&dir, &tabs), want);
    // A code at the limit does not use one of the 300 characters.
    let edge = format!("{}\u{1b}[31mxyz", "é".repeat(299));
    assert_eq!(shown(&dir, &edge), format!("{}x", "é".repeat(299)));
}

#[test]
fn a_question_note_gets_hide_also_in_its_start() {
    let dir = folder("question");
    let task = "Fix\u{1b}[31m it\nmore text";
    let start = "Fix\u{1b}[31m it (run-1): ";
    let rest = format!("Step approval: x\u{1b}]8;;y\u{7}z{}", "w".repeat(400));
    let raw = format!("{start}{rest}");
    let value = notebook("Waiting", task, "approval", &raw);
    let run = write_run(&dir, "run-1", &value);
    let before = fs::read(run.join("state.json")).unwrap();
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let plain = format!("Step approval: xz{}", "w".repeat(400));
    let kept: String = plain.chars().take(300).collect();
    assert_eq!(note(&o), format!("Fix it (run-1): {kept}"), "{}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{}", out(&o));
    assert_eq!(fs::read(run.join("state.json")).unwrap(), before);
}

#[test]
fn the_pr_link_at_the_end_of_a_question_note_stays() {
    let dir = folder("link");
    let task = "Fix\u{1b}[31m it";
    let start = "Fix\u{1b}[31m it (run-1): ";
    let codes = "\u{1b}[2K".repeat(200);
    let raw = format!("{start}Step approval: x{codes} https://h/pull/1");
    let value = notebook("Waiting", task, "approval", &raw);
    write_run(&dir, "run-1", &value);
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = "Fix it (run-1): Step approval: x https://h/pull/1";
    assert_eq!(note(&o), want, "{}", out(&o));
}

#[test]
fn a_code_with_no_end_in_the_start_stops_at_the_end_of_the_start() {
    let dir = folder("open-start");
    let task = "Fix\u{1b}]0;t it";
    let start = "Fix\u{1b}]0;t it (run-1): ";
    let raw = format!("{start}Step approval: x");
    let value = notebook("Waiting", task, "approval", &raw);
    write_run(&dir, "run-1", &value);
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = "Fix (run-1): Step approval: x";
    assert_eq!(note(&o), want, "{}", out(&o));
}

#[test]
fn a_task_with_a_bracket_gets_hide_after_the_bracket() {
    let dir = folder("split");
    let pairs = [
        ("a (b\u{1b}[2J", "a (b"),
        ("x (run-1): y\u{1b}[31m", "x (run-1): y"),
        ("p (q) r\u{1b}]0;t\u{7}s", "p (q) rs"),
    ];
    for (task, shown) in pairs {
        let raw = format!("{task} (run-1): Step approval: x");
        let value = notebook("Waiting", task, "approval", &raw);
        write_run(&dir, "run-1", &value);
        let o = cu(&dir, &["status", "run-1"]);
        assert!(o.status.success(), "{task:?}: {}", out(&o));
        let want = format!("{shown} (run-1): Step approval: x");
        assert_eq!(note(&o), want, "{task:?}: {}", out(&o));
        let text = String::from_utf8_lossy(&o.stdout);
        assert!(!text.contains(bad), "{task:?}: {}", out(&o));
    }
}

#[test]
fn a_code_that_the_cut_at_80_characters_splits_keeps_the_run_id() {
    let dir = folder("cut");
    for n in [77, 79] {
        let task = format!("{}\u{1b}[31mb", "a".repeat(n));
        let first: String = task.chars().take(80).collect();
        let raw = format!("{first} (run-1): Step approval: x");
        let value = notebook("Waiting", &task, "approval", &raw);
        write_run(&dir, "run-1", &value);
        let o = cu(&dir, &["status", "run-1"]);
        assert!(o.status.success(), "{n}: {}", out(&o));
        let want = format!("{} (run-1): Step approval: x", "a".repeat(n));
        assert_eq!(note(&o), want, "{n}: {}", out(&o));
        let text = String::from_utf8_lossy(&o.stdout);
        assert!(!text.contains(bad), "{n}: {}", out(&o));
    }
}

#[test]
fn a_note_of_only_codes_prints_no_line_note() {
    let dir = folder("empty");
    let raw = "\u{1b}[31m\u{9d}0;t";
    let run = write_run(&dir, "run-1", &stopped(raw));
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = [
        "Run:      run-1".to_owned(),
        "Status:   Stopped".to_owned(),
        "To continue: codeumbrella resume run-1".to_owned(),
        RESUME.to_owned(),
        format!("More:     {}", run.join("log.jsonl").display()),
    ];
    assert_eq!(lines(&o), want, "{}", out(&o));
}

#[test]
fn the_line_cause_also_removes_the_codes() {
    let dir = folder("cause");
    let mut book = stopped("a note");
    book["inspector"] = json!("a\u{1b}[31mb\u{7}c\u{9d}0;t");
    write_run(&dir, "run-1", &book);
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    assert_eq!(value(&o, CAUSE), "ab c", "{}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{}", out(&o));
}

#[test]
fn a_changed_paper_note_still_asks_for_the_paper() {
    let dir = folder("changed");
    let raw = "Step build: the paper spec is not as its writer left it.\u{1b}[2K";
    write_run(&dir, "run-1", &stopped(raw));
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = "Step build: the paper spec is not as its writer left it.";
    assert_eq!(note(&o), want, "{}", out(&o));
    let all = lines(&o);
    let back = "A person must put the paper back first.";
    assert!(all.iter().any(|l| l == back), "{}", out(&o));
}

#[test]
fn status_wait_prints_the_note_with_no_codes() {
    let dir = folder("wait");
    let raw = "Step build: a\u{1b}[2Kb\u{202e}c";
    write_run(&dir, "run-1", &stopped(raw));
    let o = cu(&dir, &["status", "--wait", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    assert_eq!(note(&o), "Step build: ab c", "{}", out(&o));
}

// ---------------------------------------------------------------------
// The lines `About the task:` of a question note
// ---------------------------------------------------------------------

/// The note of a question for the task `Fix it`, up to the result before.
const ASKED: &str = "Fix it (run-1): Step look_at_tests is for you. Result before:";

/// A line of the first attack.
const ABOUT: &str = "About the task: size_check does this work today.";

/// Runs `status` on a run with a question after the result `result`. Gives
/// the lines from `Note:` up to `Cause:`. Checks each line before and after.
fn asked(name: &str, result: &str) -> Vec<String> {
    let dir = folder(name);
    let raw = format!("{ASKED} {result}");
    let mut book = notebook("Waiting", "Fix it", "look_at_tests", &raw);
    book["inspector"] = json!("a cause");
    let run = write_run(&dir, "run-1", &book);
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{result:?}: {}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{result:?}: {}", out(&o));
    let mut all = lines(&o);
    let more = format!("More:     {}", run.join("log.jsonl").display());
    assert_eq!(all.pop(), Some(more), "{}", out(&o));
    let cause = all.pop();
    assert_eq!(cause.as_deref(), Some("Cause:    a cause"));
    assert_eq!(all[..2], ["Run:      run-1", "Status:   Waiting"]);
    all.split_off(2)
}

/// The line `Note:` with the text `rest` of the result, and then a line for
/// each item of `about`. Its text starts at character 11.
fn wanted(rest: &str, about: &[&str]) -> Vec<String> {
    let mut all = vec![format!("{HEAD}{ASKED} {rest}")];
    all.extend(about.iter().map(|line| format!("          {line}")));
    all
}

/// The first line comes directly after the words `Result before:`.
#[test]
fn each_line_about_the_task_gets_its_own_line() {
    let other = "About the task: a smaller change is sufficient.";
    let result = format!("{ABOUT}\n{other}\nno fault\nExamined: a");
    let want = wanted("no fault Examined: a", &[ABOUT, other]);
    assert_eq!(asked("about", &result), want);
}

#[test]
fn only_a_line_that_starts_with_the_words_gets_its_own_line() {
    let not = "See About the task: x\n About the task: y\nAbout the task z";
    let result = format!("Not complete: a\n{ABOUT}\n{not}");
    let rest = "Not complete: a See About the task: x  About the task: y About the task z";
    assert_eq!(asked("about-start", &result), wanted(rest, &[ABOUT]));
}

/// The line `Note:` has its 300 characters, and so has each other line.
#[test]
fn a_line_about_the_task_uses_none_of_the_300_characters_of_the_note() {
    let long = "é".repeat(400);
    let about = ["a", "b", "c"].map(|n| format!("About the task: {n}{long}"));
    let result = format!("{}\n{long}", about.join("\n"));
    let all = asked("about-limit", &result);
    let cut = |text: &str| text.chars().take(300).collect::<String>();
    // The start with the run id uses none of the limit.
    let (start, step) = ASKED.split_once(": ").expect("a start");
    let note = cut(&format!("{step} {long}"));
    assert_eq!(all[0], format!("{HEAD}{start}: {note}"));
    let want = about.map(|line| format!("          {}", cut(&line)));
    assert_eq!(all[1..], want);
}

/// The text of a worker has a false fact and codes. The last code has no end.
#[test]
fn a_line_about_the_task_cannot_look_like_a_different_fact() {
    let raw = "About the task: a\u{1b}[2Kb\rStatus:   Done\u{202e}c\u{2028}d\u{1b}]0;t";
    let result = format!("{raw}\n{ABOUT}\nStatus:   Done");
    let shown = "About the task: ab Status:   Done c d";
    let want = wanted("Status:   Done", &[shown, ABOUT]);
    assert_eq!(asked("about-codes", &result), want);
}

#[test]
fn a_code_with_no_end_does_not_hide_a_line_about_the_task() {
    let result = format!("x\u{1b}]0;t\n{ABOUT}\ny");
    assert_eq!(asked("about-open", &result), wanted("x", &[ABOUT]));
}

/// The first line of a task can have the same words. It stays in `Note:`.
#[test]
fn the_first_line_of_the_task_stays_in_the_note() {
    let dir = folder("about-task");
    for task in ["About the task: x", "Result before: About the task: x"] {
        let start = format!("{task} (run-1): Step ask: Result before:");
        let raw = format!("{start} {ABOUT}\nno fault");
        let value = notebook("Waiting", task, "ask", &raw);
        write_run(&dir, "run-1", &value);
        let o = cu(&dir, &["status", "run-1"]);
        assert!(o.status.success(), "{task}: {}", out(&o));
        let all = lines(&o);
        let note = format!("{HEAD}{start} no fault");
        assert_eq!(all[2], note, "{}", out(&o));
        let about = format!("          {ABOUT}");
        assert_eq!(all[3], about, "{}", out(&o));
    }
}

/// This behaviour is there before the change, and it stays. The second note
/// is the note of a question.
#[test]
fn the_note_of_a_stopped_run_stays_on_one_line() {
    let dir = folder("about-stop");
    for start in ["Step build: a", ASKED] {
        let raw = format!("{start} {ABOUT}\n{ABOUT}\nb");
        let value = notebook("Stopped", "Fix it", "look_at_tests", &raw);
        write_run(&dir, "run-1", &value);
        let o = cu(&dir, &["status", "run-1"]);
        assert!(o.status.success(), "{start}: {}", out(&o));
        let want = format!("{start} {ABOUT} {ABOUT} b");
        assert_eq!(note(&o), want, "{}", out(&o));
    }
}

// ---------------------------------------------------------------------
// A run with a simulated `claude`
// ---------------------------------------------------------------------

/// A sheet with no inspector: copy, then one worker.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: builder
    provider: claude
    model: m
    effort: low
";

/// The summary of the worker, with control characters.
const SUMMARY: &str = "a\u{1b}[2Jb\nStatus:   Done\u{7}c";

/// A result line of `claude` with a bad result and the summary `SUMMARY`.
fn reply() -> String {
    let out = json!({"ok": false, "summary": SUMMARY});
    let line = json!({
        "type": "result",
        "is_error": false,
        "result": "",
        "structured_output": out,
        "total_cost_usd": 0.25
    });
    format!("{line}\n")
}

/// A new project with the factory files, the sheet and the simulated tool.
fn project() -> common::TempDir {
    let dir = folder("cli");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let reply_file = dir.join("bin/reply");
    fs::write(&reply_file, reply()).unwrap();
    let script = format!("#!/bin/sh\ncat '{}'\n", reply_file.display());
    let path = dir.join("bin/claude");
    fs::write(&path, script).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
    dir
}

/// The run id in the line `Run:`.
fn id(o: &Output) -> String {
    let all = lines(o);
    let line = all.iter().find(|l| l.starts_with("Run:"));
    let line = line.unwrap_or_else(|| panic!("no line Run:\n{}", out(o)));
    line["Run:".len()..].trim().to_owned()
}

#[test]
fn a_bad_worker_summary_prints_with_no_codes() {
    let dir = project();
    let args = ["--min-free-gb", "0", "run", "a task"];
    let o = cu(&dir, &args);
    let shown = "ab Status:   Done c";
    let value = note(&o);
    assert!(value.contains(shown), "{}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{}", out(&o));
    let errors = String::from_utf8_lossy(&o.stderr);
    assert!(!errors.contains(bad), "{}", out(&o));
    let status: Vec<String> = lines(&o)
        .into_iter()
        .filter(|l| l.starts_with("Status:"))
        .collect();
    // The run stopped at the bad result, not at the setup.
    assert_eq!(status, ["Status:   Stopped"], "{}", out(&o));
    let id = id(&o);
    let o = cu(&dir, &["status", id.as_str()]);
    assert!(note(&o).contains(shown), "{}", out(&o));
    // The notebook keeps the summary as the worker gave it.
    let path = run_dir(&dir, &id).join("state.json");
    let state: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let kept = state["note"].as_str().unwrap_or_default();
    assert!(kept.contains(SUMMARY), "{state}");
}
