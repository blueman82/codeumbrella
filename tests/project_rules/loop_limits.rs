//! Tests of the loops in the scripts of the tests. A kill of a test lets no
//! clean-up run. So each loop that waits ends by itself after a maximum time.
//! Most of these tests read the text of the test files.
//!
//! The check knows a maximum as a counter in the head of the loop. The counter
//! gets the value 0 directly before the loop. A `for` loop and one long
//! `sleep` end by themselves, so the check skips them.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// This file. Its samples are bad loops.
const OWN: &str = "project_rules/loop_limits.rs";

/// The maximum time in seconds that a loop can wait.
const LONGEST: f64 = 3600.0;

/// The time in seconds of a loop that waits for its test. It is longer than
/// all waits of one test together.
const LONG: f64 = 1800.0;

/// The file with its own check in `a_loop_waits_longer_than_its_test`. Only its
/// loops with the file `ticks.txt` wait for their test.
const TICKS_FILE: &str = "sheet/required_checks.rs";

/// The files where each loop with a `sleep` waits for its test. A different
/// file with a long loop gets the same check with no name here.
const LONG_FILES: [&str; 8] = [
    "engine/load_wait.rs",
    "engine/test_position.rs",
    "engine/worker_limit.rs",
    "main/conductor.rs",
    "main/goal_kills.rs",
    "main/goal_page.rs",
    "main/stop.rs",
    "sheet/local_checks.rs",
];

/// Texts with one loop that has no good maximum.
const BAD: [&str; 13] = [
    "while :; do sleep 1; done",
    r#"while [ ! -f "$d/go" ]; do sleep 0.05; done"#,
    // The folder stays after a kill.
    r#"while [ -d "$d" ] && [ ! -f "$d/go" ]; do sleep 0.05; done"#,
    r#"until mkdir "$d" 2> /dev/null; do sleep 0.1; done"#,
    "while [ ! -f go ]; do :; done",
    // The first condition alone keeps this loop at work.
    r#"i=0; while [ ! -f go ] || [ "$i" -lt 9 ]; do sleep 1; i=$((i + 1)); done"#,
    // Nothing changes this counter.
    r#"i=0; while [ "$i" -lt 9 ]; do sleep 1; done"#,
    r#"i=0; while [ "$i" -lt 999999999 ]; do sleep 1; i=$((i + 1)); done"#,
    // This counter has no start value, so the loop does not wait.
    r#"while [ ! -f go ] && [ "$i" -lt 9 ]; do sleep 1; i=$((i + 1)); done"#,
    "while [ ! -f go ] &&\n  [ -d x ]\ndo\n  sleep 1\ndone\n",
    r#"let a = "while test ! -f \"$d/go\"; do sleep 1; done\n";"#,
    "while True:\n    signal.pause()\n",
    "    while not ready(): time.sleep(.1)\n",
];

/// Texts with loops that end by themselves.
const GOOD: [&str; 9] = [
    r#"i=0; while [ ! -f go ] && [ "$i" -lt 36000 ]; do sleep 0.05; i=$((i + 1)); done"#,
    "i=0\n  until \"$@\" || [ $i -ge 6000 ]; do sleep .1; i=$((i + 1)); done",
    "while [ $# -gt 0 ]; do shift; done",
    r#"while read -r x; do echo "$x"; done < list"#,
    r#"while [ -f "$d.$n" ]; do n=$((n+1)); done"#,
    "for i in $(seq 9); do sleep 1; done",
    "while time.time() < end:\n    time.sleep(.1)\n",
    "while True:\n    if not read(): break\ntime.sleep(1)\n",
    "while !ready() {\n    thread::sleep(TICK);\n}\n",
];

/// Starts two parts of the test file of Hollis with a `sleep` that only counts.
/// The first part is the simulated `tailscale`. The second part is the wait for
/// the file `long`: with no file, with an empty file and with text in it.
const HOLLIS: &str = r#"
import os, signal, sys, textwrap, time
path, home = sys.argv[1:]
with open(path, encoding="utf-8") as file:
    text = file.read()
total = 0

def sleep(seconds):
    global total
    total += seconds
    assert total <= 3600, "a wait has no maximum"

def pause():
    raise AssertionError("a pause has no maximum")

time.sleep, signal.pause = sleep, pause

def part(first, last):
    start = text.index(first)
    return textwrap.dedent(text[start:text.index(last, start)])

def waits(code, **names):
    global total
    total = 0
    exec(code, names)
    return round(total)

def put(name, words):
    with open(home + "/" + name, "w") as file:
        file.write(words)

os.mkdir(home + "/bin")
tool = part("open(home + '/bin/tailscale', 'w')", "os.chmod(")
exec(tool, dict(home=home, sys=sys))
put("https", "")
with open(home + "/bin/tailscale") as file:
    tool = file.read()
sys.argv = ["tailscale", "serve"]
found = [waits(tool)]
loop = part("    long.start()", "    key = computer")
loop = loop.replace("long.start()", "")
names = dict(home=home, os=os, time=time)
found.append(waits(loop, **names))
put("long", "")
found.append(waits(loop, **names))
put("long", "7")
found.append(waits(loop, **names))
assert found == [1800, 1800, 1800, 0], found
"#;

/// One `while` or `until` loop of a shell script. `before` is the last word
/// before the loop.
struct Loop {
    word: &'static str,
    before: String,
    head: String,
    body: String,
}

impl Loop {
    fn shown(&self) -> String {
        format!("{} {}", self.word, self.head)
    }
}

fn tests() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

/// The text of a file in `tests`.
fn read(name: &str) -> String {
    let text = fs::read_to_string(tests().join(name));
    text.unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The name and the text of each script or test in `tests`.
fn files() -> Vec<(String, String)> {
    let top = tests();
    let mut found = Vec::new();
    let mut todo = vec![top.clone()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).expect("read a folder") {
            let path = entry.expect("read an entry").path();
            let kind = path.extension().and_then(|e| e.to_str());
            if path.is_dir() {
                todo.push(path);
            } else if matches!(kind, Some("rs" | "py" | "sh")) {
                let name = path.strip_prefix(&top).expect("in tests");
                let name = name.to_string_lossy().into_owned();
                let text = read(&name);
                found.push((name, text));
            }
        }
    }
    found.sort();
    found
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The positions of a full word.
fn words_at(text: &str, word: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices(word) {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        if !before.is_some_and(in_name) && !after.is_some_and(in_name) {
            found.push(at);
        }
    }
    found
}

/// The position of each command `do` and `done`. A `do` has the number 1, and
/// a `done` has the number -1.
fn marks(text: &str) -> Vec<(usize, i32)> {
    let mut found = Vec::new();
    for (word, step) in [("do", 1), ("done", -1)] {
        for at in words_at(text, word) {
            let before = text[..at].trim_end_matches([' ', '\t']);
            if before.is_empty() || before.ends_with(['\n', ';', '&']) {
                found.push((at, step));
            }
        }
    }
    found.sort_unstable();
    found
}

/// Tells if a text is one shell condition. Each line of it continues on the
/// next line. The text of a Rust loop or of a comment does not.
fn one_condition(head: &str) -> bool {
    let mut lines = head.lines().rev().skip(1);
    lines.all(|line| line.trim_end().ends_with(['&', '|', '\\']))
}

/// The position of the `done` for the `do` at the start of `marks`.
fn end_of(marks: &[(usize, i32)]) -> Option<usize> {
    let mut depth = 0;
    for (at, step) in marks {
        depth += step;
        if depth == 0 {
            return Some(*at);
        }
    }
    None
}

/// The last word of a text, with no mark of the shell or of a string.
fn last_word(text: &str) -> &str {
    let mark = |c: char| c.is_whitespace() || ";\"'(".contains(c);
    let text = text.trim_end_matches(mark);
    text.rsplit(mark).next().unwrap_or_default()
}

/// Each `while` and `until` loop of the shell scripts in a text.
fn loops(text: &str) -> Vec<Loop> {
    // A usual Rust string has these two marks.
    let text = text.replace("\\\"", "\"").replace("\\n", "\n");
    let marks = marks(&text);
    let mut found = Vec::new();
    for word in ["while", "until"] {
        for at in words_at(&text, word) {
            let first = marks.partition_point(|(mark, _)| *mark < at);
            let Some(&(start, 1)) = marks.get(first) else {
                continue;
            };
            let head = text[at + word.len()..start].trim();
            let head = head.trim_end_matches([';', ' ']);
            if !one_condition(head) {
                continue;
            }
            let end = end_of(&marks[first..]).unwrap_or(text.len());
            let body = text[start + "do".len()..end].to_owned();
            found.push(Loop {
                word,
                before: last_word(&text[..at]).to_owned(),
                head: head.to_owned(),
                body,
            });
        }
    }
    found
}

/// A text with no white space and no `$`.
fn packed(text: &str) -> String {
    let text: String = text.split_whitespace().collect();
    text.replace('$', "")
}

/// The seconds of all `sleep` commands in a loop. A time that is not a number
/// gives `None`.
fn pause(body: &str) -> Option<f64> {
    let mut sum = 0.0;
    for at in words_at(body, "sleep") {
        let rest = &body[at + "sleep".len()..];
        let time = rest.split_whitespace().next()?;
        sum += time.trim_end_matches(';').parse::<f64>().ok()?;
    }
    Some(sum)
}

/// The maximum time of a loop in seconds. A loop with no counter that always
/// ends it gives `None`.
fn seconds(one: &Loop) -> Option<f64> {
    let (signs, bad) = match one.word {
        "while" => (["-lt", "-le"], "||"),
        _ => (["-ge", "-gt"], "&&"),
    };
    if one.head.contains(bad) {
        return None;
    }
    let body = packed(&one.body);
    let words: Vec<&str> = one.head.split_whitespace().collect();
    let count = words.windows(3).find_map(|three| {
        let name = three[0].trim_matches(['"', '$', '{', '}']);
        let counted = body.contains(&format!("{name}=(({name}+1))"));
        let started = one.before == format!("{name}=0");
        let limit = three[2].trim_matches('"').parse::<f64>().ok();
        limit.filter(|_| started && counted && signs.contains(&three[1]))
    })?;
    Some(count * pause(&one.body)?)
}

/// Tells if a loop waits for something.
fn waits(one: &Loop) -> bool {
    let sleeps = |text: &str| !words_at(text, "sleep").is_empty();
    let head = one.head.as_str();
    sleeps(head) || sleeps(&one.body) || matches!(head, ":" | "true")
}

/// Tells if the maximum of a loop is long enough for its test.
fn is_long(one: &Loop) -> bool {
    seconds(one).is_some_and(|time| time.round() >= LONG)
}

/// Each loop that waits for its test, with the name of its file. These are the
/// loops with a wait in each file of `list`. They are also the loops with a
/// wait in each other file that has one or more long loops.
fn waiting_loops<'a>(files: &'a [(String, String)], list: &[&str]) -> Vec<(&'a str, Loop)> {
    for name in list {
        let there = files.iter().any(|(file, _)| file == name);
        assert!(there, "{name}: no such file");
    }
    let mut waiting = Vec::new();
    for (name, text) in files {
        let name = name.as_str();
        if name == OWN || name == TICKS_FILE {
            continue;
        }
        let mut found = loops(text);
        if list.contains(&name) || found.iter().any(is_long) {
            found.retain(waits);
            waiting.extend(found.into_iter().map(|one| (name, one)));
        }
    }
    waiting
}

/// Each loop with a maximum that is too short for its test.
fn short_maximums(waiting: &[(&str, Loop)]) -> Vec<String> {
    let mut short = Vec::new();
    for (name, one) in waiting {
        if !is_long(one) {
            short.push(format!("{name}: {}", one.shown()));
        }
    }
    short
}

/// Tells if a loop goes through its words, its lines or a list of numbers.
fn moves(one: &Loop) -> bool {
    let body = packed(&one.body);
    let counted = one.head.split('$').skip(1).any(|rest| {
        let rest = rest.trim_start_matches('{');
        let name = rest.split(|c: char| !in_name(c)).next();
        let name = name.unwrap_or_default();
        !name.is_empty() && body.contains(&format!("{name}=(({name}"))
    });
    let shifts = !words_at(&one.body, "shift").is_empty();
    let reads = !words_at(&one.head, "read").is_empty();
    !waits(one) && (counted || shifts || reads)
}

/// The count of spaces before a line.
fn depth(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Tells if a Python line waits.
fn python_waits(line: &str) -> bool {
    line.contains("sleep(") || line.contains("pause(")
}

/// Each `while` loop of a Python script that waits with no look at the clock.
fn python_problems(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut bad = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let head = line.trim();
        let python = head.ends_with(':') || head.contains(": ");
        let shell = head.contains("; do");
        let clock = head.contains("time.time()") || head.contains("monotonic()");
        if !head.starts_with("while ") || !python || shell || clock {
            continue;
        }
        let mut found = python_waits(line);
        for next in &lines[at + 1..] {
            if !next.trim().is_empty() && depth(next) <= depth(line) {
                break;
            }
            found = found || python_waits(next);
        }
        if found {
            bad.push(head.to_owned());
        }
    }
    bad
}

/// Each loop of a text that can have no end.
fn problems(text: &str) -> Vec<String> {
    let mut bad = python_problems(text);
    for one in loops(text) {
        let ends = seconds(&one).is_some_and(|time| time <= LONGEST);
        if !moves(&one) && !ends {
            bad.push(one.shown());
        }
    }
    bad
}

/// The script in the constant `name` of a test file. The constant is a string
/// with an `r` at its start.
fn script(file: &str, name: &str) -> String {
    let text = read(file);
    let start = format!("const {name}: &str = r");
    let (_, text) = text.split_once(&start).expect("the constant");
    let (hashes, text) = text.split_once('"').expect("its start");
    let end = format!("\"{hashes};");
    let (script, _) = text.split_once(&end).expect("its end");
    script.to_owned()
}

/// The simulated `df` of the kill tests that waits for the file `go`.
fn slow_df() -> String {
    script("main/goal_kills.rs", "SLOW_DF")
}

/// The lines of the simulated merge that wait for its lock, from the start
/// value of the counter to the `trap`.
fn merge_lock() -> String {
    let text = read("main/conductor.rs");
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let at = |word: &str| lines.iter().position(|l| l.contains(word));
    let head = at("merge.d\" 2>").expect("the loop of the merge");
    let trap = at("trap 'rmdir").expect("the trap of the merge");
    lines[head - 1..=trap].join("\n")
}

/// Starts a script in the folder `dir` and gives its output.
fn start(script: &str, dir: &Path) -> Output {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script]).env("CU_DATA", dir);
    command.current_dir(dir);
    let found = common::output_in(&mut command, common::SILENCE);
    found.expect("a loop of the script stays")
}

#[test]
fn the_check_finds_a_loop_with_no_maximum() {
    for text in BAD {
        assert_eq!(problems(text).len(), 1, "{text}");
    }
}

#[test]
fn the_check_accepts_a_loop_that_ends() {
    for text in GOOD {
        assert_eq!(problems(text), Vec::<String>::new(), "{text}");
    }
}

/// This test reads the text of the test files.
#[test]
fn each_loop_of_a_test_ends_by_itself() {
    let mut bad = Vec::new();
    for (name, text) in files() {
        if name == OWN {
            continue;
        }
        for one in problems(&text) {
            bad.push(format!("{name}: {one}"));
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "a loop with no maximum");
}

/// This test reads the text of the test files. A short maximum makes a test
/// depend on the speed of the computer.
#[test]
fn a_loop_waits_longer_than_its_test() {
    let all = files();
    let mut waiting = waiting_loops(&all, &LONG_FILES);
    for one in loops(&read(TICKS_FILE)) {
        if one.head.contains("ticks.txt") {
            waiting.push((TICKS_FILE, one));
        }
    }
    assert!(!waiting.is_empty(), "no loop that waits");
    let short = short_maximums(&waiting);
    assert_eq!(short, Vec::<String>::new(), "a short maximum");
}

/// The two sample files have the same text, and only one is in the sample list.
/// A short loop in the other file is bad only together with a long loop.
#[test]
fn a_new_file_with_a_long_loop_gets_the_check_with_no_name_in_the_list() {
    let long = r#"i=0; while [ "$i" -lt 1800 ]; do sleep 1; i=$((i + 1)); done"#;
    let short = r#"n=0; while [ "$n" -lt 1799 ]; do sleep 1; n=$((n + 1)); done"#;
    let both = format!("{long}\n{short}\n");
    let found = |text: &str| {
        let names = ["listed.rs", "new.rs"];
        let files = names.map(|name| (name.to_owned(), text.to_owned()));
        short_maximums(&waiting_loops(&files, &["listed.rs"]))
    };
    let listed = r#"listed.rs: while [ "$n" -lt 1799 ]"#;
    let new = r#"new.rs: while [ "$n" -lt 1799 ]"#;
    assert_eq!(found(long), Vec::<String>::new(), "only a long loop");
    assert_eq!(found(short), [listed], "only a short loop");
    assert_eq!(found(&both), [listed, new], "a long and a short loop");
}

/// Starts the simulated `df` and waits for the start of its loop. Then
/// `change` changes the folder of the loop. The result is `None` if the loop
/// continues for the time [`common::SILENCE`].
fn df_after(change: impl Fn(&Path)) -> Option<bool> {
    let dir = common::temp_folder("slow-df");
    let data = dir.join("data");
    fs::create_dir(&data).expect("make a folder");
    let tool = common::put_tool(&dir, "df", &slow_df());
    let mut command = Command::new(&tool);
    command.env("CU_DATA", &data).process_group(0);
    command.stdin(Stdio::null()).stdout(Stdio::null());
    command.stderr(Stdio::null());
    let mut child = command.spawn().expect("start the command");
    let there = data.join("df.pid");
    let what = "the start of the loop";
    common::wait_for(common::SILENCE, what, || 0, || there.exists());
    change(&data);
    common::ended(&mut child, &there, common::SILENCE)
}

#[test]
fn the_slow_df_ends_when_its_folder_goes_away() {
    let good = df_after(|data| {
        fs::remove_dir_all(data).expect("remove the folder");
    });
    assert_eq!(good, Some(true), "the loop stays with no folder");
}

/// The folder stays here, so only the file `go` can end the loop before its
/// maximum.
#[test]
fn the_slow_df_ends_when_the_file_go_comes() {
    let good = df_after(|data| {
        fs::write(data.join("go"), "").expect("write a file");
    });
    assert_eq!(good, Some(true), "the loop stays after the file `go`");
}

/// A kill of a test keeps the folder, and the file `go` does not come. Here
/// `sleep` takes no time, so only the counter ends the loop.
#[test]
fn the_slow_df_ends_when_its_folder_stays() {
    let dir = common::temp_folder("slow-df-stays");
    let script = format!("sleep() {{ :; }}\n{}", slow_df());
    let found = start(&script, dir.path());
    let shown = String::from_utf8_lossy(&found.stdout).into_owned();
    assert!(found.status.success(), "{shown}");
    assert!(shown.contains("disk 100"), "no answer: {shown}");
}

/// Here `sleep` takes no time, and `mkdir` always gives the same exit code.
/// With no lock, the merge ends before the `trap`. So it does not remove the
/// lock of a different run.
#[test]
fn a_merge_with_no_lock_ends_with_an_error() {
    let dir = common::temp_folder("merge-lock");
    let tools = "sleep() { :; }\nrmdir() { echo removed; }\n";
    let lock = merge_lock();
    for (code, wanted) in [(1, ""), (0, "merged\nremoved\n")] {
        let own = format!("mkdir() {{ return {code}; }}\n");
        let script = format!("{tools}{own}{lock}\necho merged\n");
        let found = start(&script, dir.path());
        let error = String::from_utf8_lossy(&found.stderr);
        assert_eq!(found.status.code(), Some(code), "{error}");
        assert_eq!(String::from_utf8_lossy(&found.stdout), wanted);
    }
}

/// The folder has no file `typed.txt`, as after the end of its test. Here
/// each `sleep` ends its shell with an error, so the loop must not wait.
#[test]
fn the_runner_does_not_wait_for_a_tick_with_no_folder() {
    let dir = common::temp_folder("ticks");
    let ticks = script("sheet/required_checks.rs", "TICKS");
    let ticks = ticks.replace("END", "echo the end");
    let script = format!("sleep() {{ exit 3; }}\n{ticks}");
    let found = start(&script, dir.path());
    let shown = String::from_utf8_lossy(&found.stdout);
    assert_eq!(found.status.code(), Some(0), "the loop waits");
    assert_eq!(shown, "the end\n");
}

/// This test reads two parts of the test file of Hollis and starts them. The
/// simulated `tailscale` waits 1800 seconds. The wait for the file `long` also
/// has this maximum, and it ends when the file has text.
#[test]
fn the_waits_of_hollis_have_their_maximum() {
    let home = common::temp_folder("hollis-waits");
    let mut command = Command::new("/usr/bin/python3");
    command.args(["-I", "-B", "-c", HOLLIS]);
    command.arg(tests().join("monitoring/hollis.rs"));
    command.arg(home.path());
    let found = common::output(&mut command);
    let error = String::from_utf8_lossy(&found.stderr);
    assert!(found.status.success(), "{error}");
}
