//! The comments of the person in `merge_sheet`.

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
