//! Tests of the rule for tests of documents. No worker, no network.
//!
//! A test of a document looks for names. It holds no full sentence of
//! the document. A test of a rules page can hold a full sentence.
//! A part from the middle of a sentence is a name. So is a heading.

use std::fs;
use std::path::{Path, PathBuf};

/// The documents of this project. The sheet comments are one too.
const DOCUMENTS: [&str; 3] = ["AGENTS.md", "README.md", "ARCHITECTURE.md"];

/// The sheet. Only its comment lines are a document.
const SHEET: &str = "graph.example.yaml";

/// The folders with text that is not a document.
const OTHER_FOLDERS: [&str; 7] = [
    "roles",
    "skills",
    "src",
    "scripts",
    ".claude-plugin",
    ".codex-plugin",
    ".agents",
];

/// The files with text that is not a document.
const OTHER_FILES: [&str; 5] = [
    "install.sh",
    "default.set-version",
    "default.gitignore",
    "Cargo.toml",
    "deny.toml",
];

/// The test files that the check does not read. Two of them count
/// the words of sentences. The third is this file.
const SKIPPED: [&str; 3] = [
    "tests/plain_words.rs",
    "tests/language_pages.rs",
    "tests/document_tests.rs",
];

/// A text with this count of plain words or more is a sentence.
const SENTENCE_WORDS: usize = 5;

/// The marks around a plain word.
const MARKS: [char; 8] = ['.', ',', ':', '?', '!', '(', ')', '"'];

/// The marks that can come before the start of a sentence. They end
/// a sentence or start a list item, a table cell or a quote.
const STARTS: [char; 8] = ['.', '?', '!', ':', '-', '|', '*', '>'];

/// The char for an escape that the check does not read.
const UNREAD: char = '\u{fffd}';

/// The test files of today. Each one stays.
const TEST_FILES: [&str; 52] = [
    "approval_goes_to_planner.rs",
    "attacker.rs",
    "attacker_words.rs",
    "bad_repair.rs",
    "check_no.rs",
    "clean_up.rs",
    "copy_repairs.rs",
    "copy_tests.rs",
    "disk_space.rs",
    "engine.rs",
    "find_each_point.rs",
    "follow_ups.rs",
    "for_the_person.rs",
    "full_check.rs",
    "fuzz_crashes.rs",
    "fuzz_plan.rs",
    "fuzz_repair.rs",
    "github_check.rs",
    "init_update.rs",
    "install_temp.rs",
    "kill_repair.rs",
    "known_causes.rs",
    "language_pages.rs",
    "learner.rs",
    "lessons_keep.rs",
    "locked_copies.rs",
    "new_roles.rs",
    "not_in_run.rs",
    "packaging.rs",
    "plain_words.rs",
    "pr_text.rs",
    "queue.rs",
    "queue_rules.rs",
    "reset_tries.rs",
    "rules_repairs.rs",
    "run_id.rs",
    "run_tool.rs",
    "run_total.rs",
    "same_time.rs",
    "scratch_folder.rs",
    "small_repairs.rs",
    "ste_check.rs",
    "ste_check_plan.rs",
    "step_tools.rs",
    "stop.rs",
    "supervisor_lines.rs",
    "test_parts.rs",
    "user_checker.rs",
    "walls.rs",
    "word_rounds.rs",
    "work_copy.rs",
    "writer_fix.rs",
];

/// The new sentences of rule 6 of the planner.
const PLANNER_LINES: [&str; 7] = [
    "A test of a document looks only for names.",
    "A name is a step name, a file name, a command, a number or a date.",
    "It can look for 2 or 3 names in one line or one list item.",
    "Such a test does not hold a full sentence of the document.",
    "Thus a change of words makes no test bad.",
    "A document is a text for a person, for example `README.md`.",
    "A rules page or a settings file is not a document.",
];

/// The new sentences of rule 5 of the attacker, in one sub-point.
const ATTACKER_LINES: [&str; 3] = [
    "A paper test that holds a full sentence of a document is a problem.",
    "Name each such test.",
    "A rules page or a settings file is not a document.",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    let path = root().join(rel);
    let msg = format!("read {rel}");
    fs::read_to_string(path).expect(&msg)
}

/// The text with each run of white space as one space.
fn flat(body: &str) -> String {
    let words: Vec<&str> = body.split_whitespace().collect();
    words.join(" ")
}

/// A document with flat white space. `starts` has the position of
/// the first word of each paragraph.
struct Doc {
    flat: String,
    starts: Vec<usize>,
}

/// Reads `body` as a document. A paragraph starts after an empty
/// line, after a heading and after a code fence. With `headings`, a
/// line that starts with a hash mark is a heading and no paragraph.
fn document(body: &str, headings: bool) -> Doc {
    let mut flat = String::new();
    let mut starts = Vec::new();
    let mut fresh = true;
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            fresh = true;
            continue;
        }
        let heading = headings && trimmed.starts_with('#');
        for word in trimmed.split_whitespace() {
            if !flat.is_empty() {
                flat.push(' ');
            }
            if fresh && !heading {
                starts.push(flat.len());
            }
            fresh = false;
            flat.push_str(word);
        }
        fresh = heading || trimmed.starts_with("```");
    }
    Doc { flat, starts }
}

/// The comments of the sheet, and its other lines. A line that is
/// no comment ends a paragraph of the comments.
fn sheet_parts() -> (Vec<Doc>, String) {
    let sheet = text(SHEET);
    let mut marked = Vec::new();
    let mut bare = Vec::new();
    let mut rest = Vec::new();
    for line in sheet.lines() {
        let trimmed = line.trim();
        if let Some(comment) = trimmed.strip_prefix('#') {
            marked.push(trimmed);
            bare.push(comment.trim());
        } else {
            marked.push("");
            bare.push("");
            rest.push(line);
        }
    }
    let with_marks = document(&marked.join("\n"), false);
    let with_none = document(&bare.join("\n"), false);
    (vec![with_marks, with_none], flat(&rest.join("\n")))
}

/// Each file under `dir`, with the files of its folders.
fn files_in(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("read a folder entry").path();
        if path.is_dir() {
            files_in(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// The texts that are not a document, each with flat white space.
fn other_texts(sheet_rest: &str) -> Vec<String> {
    let mut files = Vec::new();
    for folder in OTHER_FOLDERS {
        files_in(&root().join(folder), &mut files);
    }
    for file in OTHER_FILES {
        files.push(root().join(file));
    }
    let mut found = vec![flat(sheet_rest)];
    for file in files {
        // A binary file holds no sentence.
        if let Ok(body) = fs::read_to_string(&file) {
            found.push(flat(&body));
        }
    }
    found
}

/// Each `.rs` file in the folder `tests`.
fn test_files() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let dir = root().join("tests");
    for entry in fs::read_dir(dir).expect("read tests") {
        let path = entry.expect("read tests").path();
        let rust = path.extension().is_some_and(|e| e == "rs");
        if rust && path.is_file() {
            found.push(path);
        }
    }
    found
}

/// The path of a test file from the project folder.
fn rel_name(path: &Path) -> String {
    let name = path.file_name().expect("a file name");
    format!("tests/{}", name.to_string_lossy())
}

/// The texts in quote marks of Rust code, with their escapes read.
/// Comments, chars and lifetimes do not count.
fn literals(code: &str) -> Vec<String> {
    let chars: Vec<char> = code.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let here = chars[at];
        let next = chars.get(at + 1).copied();
        if here == '/' && next == Some('/') {
            at = line_end(&chars, at);
        } else if here == '/' && next == Some('*') {
            at = after_block(&chars, at);
        } else if here == '\'' {
            at = after_quote(&chars, at);
        } else if here == 'r' && raw_start(&chars, at) {
            let (body, end) = raw_string(&chars, at);
            found.push(body);
            at = end;
        } else if here == '"' {
            let (body, end) = plain_string(&chars, at + 1);
            found.push(body);
            at = end;
        } else {
            at += 1;
        }
    }
    found
}

/// The position of the line end after `at`.
fn line_end(chars: &[char], at: usize) -> usize {
    let mut end = at;
    while end < chars.len() && chars[end] != '\n' {
        end += 1;
    }
    end
}

/// The position after the block comment at `at`.
fn after_block(chars: &[char], at: usize) -> usize {
    let mut end = at + 2;
    while end + 1 < chars.len() {
        if chars[end] == '*' && chars[end + 1] == '/' {
            return end + 2;
        }
        end += 1;
    }
    chars.len()
}

/// The position after the char or the lifetime at `at`.
fn after_quote(chars: &[char], at: usize) -> usize {
    if chars.get(at + 1) == Some(&'\\') {
        let mut end = at + 3;
        while end < chars.len() && chars[end] != '\'' {
            end += 1;
        }
        return end + 1;
    }
    if chars.get(at + 2) == Some(&'\'') {
        return at + 3;
    }
    at + 1
}

/// True if the char before `at` is part of a name.
fn name_before(chars: &[char], at: usize) -> bool {
    at > 0 && (chars[at - 1].is_alphanumeric() || chars[at - 1] == '_')
}

/// True if a raw string such as `r#"text"#` starts at `at`.
fn raw_start(chars: &[char], at: usize) -> bool {
    let byte = at > 0 && chars[at - 1] == 'b' && !name_before(chars, at - 1);
    if name_before(chars, at) && !byte {
        return false;
    }
    let mut end = at + 1;
    while chars.get(end) == Some(&'#') {
        end += 1;
    }
    chars.get(end) == Some(&'"')
}

/// The body of the raw string at `at`, and the position after it.
fn raw_string(chars: &[char], at: usize) -> (String, usize) {
    let mut start = at + 1;
    let mut hashes = 0;
    while chars.get(start) == Some(&'#') {
        hashes += 1;
        start += 1;
    }
    // The quote mark is at `start`.
    start += 1;
    let mut end = start;
    while end < chars.len() {
        if closes(chars, end, hashes) {
            let body = chars[start..end].iter().collect();
            return (body, end + 1 + hashes);
        }
        end += 1;
    }
    (chars[start..].iter().collect(), chars.len())
}

/// True if a quote mark and `hashes` hash marks are at `at`.
fn closes(chars: &[char], at: usize, hashes: usize) -> bool {
    let tail = (1..=hashes).all(|k| chars.get(at + k) == Some(&'#'));
    chars[at] == '"' && tail
}

/// The body of the string from `from`, and the position after it.
fn plain_string(chars: &[char], from: usize) -> (String, usize) {
    let mut body = String::new();
    let mut at = from;
    while at < chars.len() {
        let here = chars[at];
        if here == '"' {
            return (body, at + 1);
        }
        if here == '\\' {
            at = escape(chars, at + 1, &mut body);
        } else {
            body.push(here);
            at += 1;
        }
    }
    (body, at)
}

/// Reads the escape after a backslash into `body`. Gives the
/// position after the escape.
fn escape(chars: &[char], at: usize, body: &mut String) -> usize {
    let Some(&kind) = chars.get(at) else {
        return at;
    };
    match kind {
        'n' => body.push('\n'),
        't' => body.push('\t'),
        'r' => body.push('\r'),
        '0' => body.push('\0'),
        '\n' => return after_space(chars, at + 1),
        'x' => {
            body.push(UNREAD);
            return at + 3;
        }
        'u' => {
            body.push(UNREAD);
            return after_brace(chars, at);
        }
        _ => body.push(kind),
    }
    at + 1
}

/// The position of the first char from `at` that is not white space.
fn after_space(chars: &[char], at: usize) -> usize {
    let mut end = at;
    while end < chars.len() && chars[end].is_whitespace() {
        end += 1;
    }
    end
}

/// The position after the closing brace from `at`.
fn after_brace(chars: &[char], at: usize) -> usize {
    let mut end = at;
    while end < chars.len() && chars[end] != '}' {
        end += 1;
    }
    end + 1
}

/// The count of the words of `line` that have only letters.
fn plain_words(line: &str) -> usize {
    let mut count = 0;
    for word in line.split_whitespace() {
        let bare = word.trim_matches(MARKS);
        let letters = !bare.contains(|c: char| !c.is_ascii_alphabetic());
        if !bare.is_empty() && letters {
            count += 1;
        }
    }
    count
}

/// True if a sentence can start at `at` in `doc`.
/// A paragraph starts there, or the text before it is empty.
/// Or that text ends with a mark of `STARTS` and white space.
/// A heading mark is not in `STARTS`, so a heading is a name.
fn starts_sentence(doc: &Doc, at: usize) -> bool {
    if doc.starts.contains(&at) {
        return true;
    }
    let before = &doc.flat[..at];
    let bare = before.trim_end();
    if !before.is_empty() && bare.len() == before.len() {
        return false;
    }
    match bare.chars().last() {
        Some(last) => STARTS.contains(&last),
        None => true,
    }
}

/// True if `doc` holds `line` from the start of a sentence.
fn holds_from_start(doc: &Doc, line: &str) -> bool {
    if line.starts_with(STARTS) {
        return doc.flat.contains(line);
    }
    let mut places = doc.flat.match_indices(line);
    places.any(|(at, _)| starts_sentence(doc, at))
}

/// True if `line` is a sentence that only a document holds.
fn document_sentence(line: &str, documents: &[Doc], others: &[String]) -> bool {
    if plain_words(line) < SENTENCE_WORDS {
        return false;
    }
    let in_document = documents.iter().any(|d| holds_from_start(d, line));
    in_document && !others.iter().any(|o| o.contains(line))
}

#[test]
fn a_part_of_a_sentence_and_a_heading_are_not_a_sentence() {
    let lines = [
        "## The path of a task",
        "",
        "A run starts with no free space here.",
        "",
        "- One. So is a command with no words.",
        "",
        "### Free disk space",
        "`clean` removes the copies of each run.",
    ];
    let docs = [document(&lines.join("\n"), true)];
    let none: [String; 0] = [];
    let part = "a command with no words";
    assert!(!document_sentence(part, &docs, &none));
    let heading = "The path of a task";
    assert!(!document_sentence(heading, &docs, &none));
    let full = "So is a command with no words";
    assert!(document_sentence(full, &docs, &none));
    let others = ["So is a command with no words.".to_owned()];
    assert!(!document_sentence(full, &docs, &others));
    // A paragraph after a heading starts a sentence.
    let after_empty = "A run starts with no free space";
    assert!(document_sentence(after_empty, &docs, &none));
    let after_heading = "`clean` removes the copies of each run";
    assert!(document_sentence(after_heading, &docs, &none));
}

#[test]
fn no_test_file_holds_a_full_sentence_of_a_document() {
    let (notes, rest) = sheet_parts();
    let mut documents = notes;
    for rel in DOCUMENTS {
        documents.push(document(&text(rel), true));
    }
    let others = other_texts(&rest);
    let mut bad = Vec::new();
    for path in test_files() {
        let rel = rel_name(&path);
        if SKIPPED.contains(&rel.as_str()) {
            continue;
        }
        let msg = format!("read {rel}");
        let code = fs::read_to_string(&path).expect(&msg);
        for found in literals(&code) {
            let line = flat(&found);
            if document_sentence(&line, &documents, &others) {
                bad.push(format!("{rel}: {line}"));
            }
        }
    }
    let count = bad.len();
    let list = bad.join("\n");
    assert!(bad.is_empty(), "{count} found:\n{list}");
}

#[test]
fn each_test_file_of_today_stays_with_a_test() {
    for name in TEST_FILES {
        let rel = format!("tests/{name}");
        let body = text(&rel);
        assert!(body.contains("#[test]"), "{rel} has no test");
    }
}

/// The lines of the rule with this number, with its sub-points.
fn rule(rel: &str, number: usize) -> String {
    let page = text(rel);
    let head = format!("{number}. ");
    let next = format!("{}. ", number + 1);
    let from = page.lines().skip_while(|l| !l.starts_with(&head));
    let lines: Vec<&str> = from.take_while(|l| !l.starts_with(&next)).collect();
    assert!(!lines.is_empty(), "{rel}: no rule {number}");
    lines.join("\n")
}

#[test]
fn rule_6_of_the_planner_tells_how_to_test_a_document() {
    let found = rule("roles/planner.md", 6);
    for sentence in PLANNER_LINES {
        assert!(found.contains(sentence), "{sentence}: {found}");
    }
}

#[test]
fn rule_5_of_the_attacker_makes_a_document_sentence_a_problem() {
    let found = rule("roles/attacker.md", 5);
    let first = ATTACKER_LINES[0];
    let line = found.lines().find(|l| l.contains(first));
    let line = line.unwrap_or_else(|| panic!("no line: {first}"));
    assert!(line.starts_with("   - "), "{line}");
    for sentence in ATTACKER_LINES {
        assert!(line.contains(sentence), "{sentence}: {line}");
    }
}

/// The lines of the part `## title` of `AGENTS.md`.
fn part(title: &str) -> Vec<String> {
    let page = text("AGENTS.md");
    let head = format!("## {title}");
    let from = page.lines().skip_while(|l| *l != head).skip(1);
    let lines = from.take_while(|l| !l.starts_with("## "));
    lines.map(str::to_owned).collect()
}

#[test]
fn the_rust_rules_of_agents_md_name_the_documents() {
    let rules = part("Rust rules");
    let row = rules.iter().find(|l| l.starts_with("| Tests |"));
    let row = row.expect("no row Tests");
    let names = [
        "`AGENTS.md`",
        "`README.md`",
        "`ARCHITECTURE.md`",
        "`graph.example.yaml`",
        "simulated worker",
    ];
    for name in names {
        assert!(row.contains(name), "{name}: {row}");
    }
}

#[test]
fn agents_md_has_a_row_for_the_new_test_file() {
    let rows = part("Structure");
    let head = "| `tests/document_tests.rs` |";
    let found = rows.iter().any(|l| l.starts_with(head));
    assert!(found, "no row {head}");
}

#[test]
fn the_safety_rules_give_the_cause_and_the_date() {
    let rules = part("Safety rules");
    let prs = ["PR 77", "PR 80", "PR 82", "PR 84", "PR 87"];
    let cause = rules.iter().any(|l| prs.iter().all(|p| l.contains(p)));
    assert!(cause, "no item names {prs:?}");
    let date = rules.iter().any(|l| l.contains("1 December 2026"));
    assert!(date, "no item with the date");
}
