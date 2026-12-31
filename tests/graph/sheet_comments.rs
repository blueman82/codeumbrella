//! The comments and the quotes of the person in `merge_sheet`.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::{SheetMerge, merge_sheet};

/// A small sheet with two comment lines and a one-line block.
const BASE: &str = "inspector: {max_dollars: 200, no_start: [push]}
# First words.
# Second words.
start: push
steps:
  push:
    type: command
    run: [[git, push]]
";

/// A step that only the new default has.
const JOIN: &str = "  join:
    type: command
    run: [[git, pull]]
";

fn merge(base: &str, mine: &str, new: &str) -> SheetMerge {
    let dir = common::temp_folder("sheet-comments");
    merge_sheet(&dir.join("merge"), base, mine, new).expect("merge")
}

#[test]
fn an_added_comment_stays_when_a_comment_next_to_it_clashes() {
    let mine = BASE.replace("# First words.\n", "# My words.\n# My own line.\n");
    let new = BASE.replace("# First words.", "# New words.");
    let done = merge(BASE, &mine, &new);
    assert!(done.text.contains("# New words.\n"), "{}", done.text);
    assert!(done.text.contains("# My own line.\n"), "{}", done.text);
    assert!(!done.text.contains("# My words."), "{}", done.text);
    assert!(done.keep_before);
}

#[test]
fn a_comment_after_a_one_line_map_that_both_changed_is_reported() {
    let base = BASE.replace("[push]}", "[push]} # Old.");
    let mine = BASE.replace("[push]}", "[push]} # Mine.");
    let new = BASE.replace("[push]}", "[push]} # New.");
    let done = merge(&base, &mine, &new);
    assert!(done.keep_before);
    let report = done.report.join("\n");
    assert!(report.contains("# Mine."), "{report}");
}

#[test]
fn a_comment_stays_when_the_one_line_map_gets_a_block() {
    let block = "inspector:\n  max_dollars: 300\n  no_start: [push]\n";
    let line = "inspector: {max_dollars: 200, no_start: [push]}\n";
    let mine = BASE.replace("[push]}", "[push]} # Mine.");
    let new = BASE.replace(line, block);
    let done = merge(BASE, &mine, &new);
    assert!(done.text.contains("  # Mine.\n"), "{}", done.text);
}

#[test]
fn a_comment_in_a_block_list_of_names_stays() {
    let list = "inspector:\n  max_dollars: 200\n  no_start:\n    # Mine.\n    - push\n";
    let line = "inspector: {max_dollars: 200, no_start: [push]}\n";
    let mine = BASE.replace(line, list);
    // The new name makes the two sides change the list.
    let new = BASE.replace("[push]}", "[push, join]}") + JOIN;
    let done = merge(BASE, &mine, &new);
    assert!(done.text.contains("# Mine."), "{}", done.text);
    assert!(done.text.contains("join]"), "{}", done.text);
}

#[test]
fn a_bracket_in_a_comment_of_a_name_list_does_not_get_the_names() {
    // No step has the name `gone`, so the update writes the list again.
    let list =
        "inspector:\n  max_dollars: 200\n  no_start:\n    # [push] off\n    - push\n    - gone\n";
    let line = "inspector: {max_dollars: 200, no_start: [push]}\n";
    let mine = BASE.replace(line, list);
    let done = merge(BASE, &mine, BASE);
    assert!(done.text.contains("# [push] off"), "{}", done.text);
    assert!(done.text.contains("no_start: [push]\n"), "{}", done.text);
    assert!(!done.text.contains("- gone"), "{}", done.text);
}

#[test]
fn a_comment_after_a_tab_keeps_the_block_map_good() {
    let block = "inspector:\n  max_dollars: 100\t# Mine.\n  no_start: [push]\n";
    let line = "inspector: {max_dollars: 200, no_start: [push]}\n";
    let new = BASE.replace("max_dollars: 200", "max_dollars: 300");
    let done = merge(BASE, &BASE.replace(line, block), &new);
    assert!(done.text.contains("\t# Mine.\n"), "{}", done.text);
}

#[test]
fn a_comment_after_a_tab_stays_when_the_one_line_map_gets_a_block() {
    let block = "inspector:\n  max_dollars: 300\n  no_start: [push]\n";
    let line = "inspector: {max_dollars: 200, no_start: [push]}\n";
    let mine = BASE.replace("[push]}", "[push]}\t# Mine.");
    let new = BASE.replace(line, block);
    let done = merge(BASE, &mine, &new);
    assert!(done.text.contains("  # Mine.\n"), "{}", done.text);
}

/// YAML lets a `{...}` map continue at the column of its key.
#[test]
fn a_map_that_continues_at_the_column_of_its_key_stops_the_merge() {
    let base = BASE;
    let rows = [
        ("{max_dollars: 200,\nno_start: [push]}", "inspector", 1),
        (
            "\n  {max_dollars: 200,\nno_start: [push]\n}",
            "inspector",
            1,
        ),
    ];
    let new = base.replace("200", "250");
    for (value, name, line) in rows {
        let mine = base.replace("{max_dollars: 200, no_start: [push]}", value);
        let done = merge(base, &mine, &new);
        let want = format!("the map `{name}: {{...}}` at line {line} is on more than one line.");
        assert!(
            done.cause.as_deref().is_some_and(|c| c.starts_with(&want)),
            "{value:?}: {:?}",
            done.cause
        );
        assert_eq!(done.text, mine);
    }
    let step = "  push: {type: command,\n  run: [[git, push]]}\n";
    let mine = base.replace("  push:\n    type: command\n    run: [[git, push]]\n", step);
    let new = base.replace("[[git, push]]", "[[git, push, -q]]");
    let done = merge(base, &mine, &new);
    let want = "the map `push: {...}` at line 6 is on more than one line.";
    assert!(
        done.cause.as_deref().is_some_and(|c| c.starts_with(want)),
        "{:?}",
        done.cause
    );
}

/// An apostrophe in a word opens no quoted text, and `''` closes none.
#[test]
fn a_quote_sign_in_a_word_does_not_stop_the_split_of_a_one_line_map() {
    for word in ["don't", "'it''s, {x'"] {
        let step = |model: &str, tries: u8| {
            let map = format!(
                "{{type: command, model: {model}, max_tries: {tries}, run: [[echo, {word}]]}}"
            );
            BASE.replace(
                "\n    type: command\n    run: [[git, push]]",
                &format!(" {map}"),
            )
        };
        let done = merge(&step("a", 1), &step("mine", 1), &step("new", 2));
        assert_eq!(done.text, step("mine", 2), "{word}");
    }
}

/// A `#` in a quoted text starts no comment.
#[test]
fn a_hash_in_a_quoted_text_of_a_removed_step_is_no_comment() {
    let step =
        |word: &str| format!("  gone:\n    type: command\n    run: [[echo, \"fix #{word}\"]]\n");
    let done = merge(
        &(BASE.to_owned() + &step("1")),
        &(BASE.to_owned() + &step("2")),
        BASE,
    );
    let report = done.report.join("\n");
    assert!(report.contains("Removed step: gone."), "{report}");
    assert!(!report.contains("in a comment"), "{report}");
}

/// `''` in a quoted key is one quote, so the key does not end there.
#[test]
fn a_doubled_quote_in_a_quoted_key_keeps_the_key_whole() {
    let step = |model: &str, tries: u8| {
        format!("{BASE}  'it''s':\n    type: command\n    model: {model}\n    max_tries: {tries}\n")
    };
    let done = merge(&step("a", 1), &step("mine", 1), &step("new", 2));
    assert_eq!(done.text, step("mine", 2), "{:?}", done.report);
}

/// The check reads a sheet with a step two times, but the merge cannot read
/// its values. So it cannot tell which names stay in `no_start`.
#[test]
fn a_step_two_times_after_the_merge_or_before_it_gives_a_cause() {
    // The check reads this block, so it needs each of its keys.
    let block = "{role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 200, no_start: [push]}";
    let base = BASE.replace("{max_dollars: 200, no_start: [push]}", block) + JOIN;
    let other = "  other:\n    type: command\n    run: [[echo, a]]\n";
    let mine = base.replace("steps:\n", "steps: &all\t# my steps\n") + other;
    let new = base.replace(JOIN, &format!("{other}{JOIN}"));
    for own in [mine.clone(), mine + other] {
        let done = merge(&base, &own, &new);
        let cause = done.cause.expect("a cause");
        assert!(
            cause.starts_with("the merged sheet is not readable: "),
            "{cause}"
        );
        assert_eq!(done.text, own);
        assert!(done.report.is_empty(), "{:?}", done.report);
        assert!(!done.keep_before);
    }
}

#[test]
fn a_removed_name_of_no_wait_counts_as_removed() {
    let base = format!("busy: {{no_wait: [push]}}\n{BASE}");
    let mine = base.replace("no_wait: [push]", "no_wait: [push, gone]");
    let done = merge(&base, &mine, &base);
    assert_eq!(done.report[0], "Your settings: 1 is removed.");
}

#[test]
fn each_count_of_the_first_line_has_its_own_verb() {
    let step = |name: &str, word: &str| {
        format!("  {name}:\n    type: command\n    run: [[echo, {word}]]\n")
    };
    let sheet = |one: &str, two: &str| format!("{BASE}{}{}", step("one", one), step("two", two));
    let base = sheet("a", "a") + &step("gone", "a");
    let mine = sheet("mine", "mine") + &step("gone", "a");
    let done = merge(&base, &mine, &sheet("new", "new"));
    let head = "Your settings: 1 is removed, 2 are replaced.";
    assert_eq!(done.report[0], head, "{:?}", done.report);
}
