//! Tests of the merge of the sheet in `codeumbrella init --update`. Small
//! sheets go to `merge_sheet`. The other tests start the real command in a
//! new temp folder. No Claude, no Codex, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::{SheetMerge, merge_sheet};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use yaml_serde::Value;

/// A small sheet.
const BASE: &str = r"# The sheet of a small factory.
inspector: {role: inspector, provider: claude, model: sonnet, effort: medium, max_starts: 3, max_dollars: 200, no_start: [push]}

start: plan
steps:
  plan:
    role: planner
    provider: claude
    model: opus
    effort: medium
    next: show
  # This step shows the checks.
  show:
    type: command
    run:
      - - sh
        - -c
        - |
          limit=3600 first=300 quiet=30
          echo end
    next: push
  push:
    type: command
    run: [[git, push]]
";

/// The block `global_override` as one line.
const OVERRIDE: &str =
    "global_override: {enabled: false, provider: claude, model: sonnet, effort: medium}\n";

/// The block `busy` as one line.
const BUSY: &str = "busy: {max_load: 100, max_wait_minutes: 30, no_wait: [push]}\n";

/// A step that only the person has.
const OWN_STEP: &str = "  own:\n    type: command\n    run: [[echo, own]]\n";

/// A step that comes with the new default, or goes away with it.
const OTHER_STEP: &str = "  other:\n    type: command\n    run: [[echo, a]]\n";

/// The line for settings that all stay.
const KEPT: &str = "Your settings: all kept.";

/// The first line of the report after one replaced change.
const ONE_REPLACED: &str = "Your settings: 1 is replaced.";

/// The start of the list of the steps and lines that differ.
const OWN: &str = "These steps and lines differ from the default:";

/// The two last lines about one change that the update replaced.
const LINE_IN_USE: &str =
    "The factory's line is in use now. To see your old sheet: .codeumbrella/graph.yaml.before";
const NOTHING: &str = "You do not have to do anything.";

/// The last line of a good update.
const LAST: &str = "The factory files are in .codeumbrella/. Change them for this project.";

/// The first line of an update that changed no file.
const NOT_CHANGED: &str = "Not changed: .codeumbrella/graph.yaml";

/// The last line after a bad sheet.
const REPAIR: &str = concat!(
    "No factory file changed. Give these lines to your chat. ",
    "After the repair, run `codeumbrella init --update` again."
);

/// The last line after a refusal for a run.
const AFTER_RUNS: &str = concat!(
    "No factory file changed. When no such run is there, ",
    "run `codeumbrella init --update` again."
);

/// The line of that refusal about a run after a kill.
const DEAD_RUN: &str = "`codeumbrella status <run-id>` repairs a run with a dead command.";

/// The line of that refusal about the automatic starts.
const STARTS_OFF: &str = concat!(
    "To stop the automatic starts, make the file `.codeumbrella/auto-start.off`. ",
    "Remove it after the update."
);

/// A step that the default sheet does not have. A run can wait there.
const ASK: &str = "  ask: {type: person}\n";

/// The words of the update.
const UPDATE: [&str; 2] = ["init", "--update"];

/// The times of the default sheet in the step `show_github_checks`.
const TIMES: &str = "limit=3600 first=300 quiet=120";

/// The times of a default of before.
const TIMES_BEFORE: &str = "limit=3600 first=300 quiet=30";

/// The times of the person.
const TIMES_OWN: &str = "limit=3600 first=60 quiet=30";

/// A line that only the person has.
const STE: &str = "ste: [a, b]\n";

/// A notebook with the status `STATUS` at the step `STEP`.
const STATE: &str = r#"{"task": "a task", "status": "STATUS", "at": "STEP", "note": "",
"tries": {}, "results": {}, "prints": {}, "last": null}"#;

/// Puts `to` in the one position of `from`.
fn swap(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from:?}");
    text.replace(from, to)
}

/// Merges three sheets. The folder for the texts must go away.
fn merge(base: &str, mine: &str, new: &str) -> SheetMerge {
    let dir = common::temp_folder("sheet-update");
    let temp = dir.join("merge");
    let done = merge_sheet(&temp, base, mine, new).expect("merge");
    assert!(!temp.exists(), "the folder {} stays", temp.display());
    done
}

/// The read value of a sheet.
fn value(text: &str) -> Value {
    yaml_serde::from_str(text).expect("read a sheet")
}

/// The line for settings that the two sides changed.
fn changed(what: &str) -> String {
    format!("{KEPT} The default changed for {what}. Yours stays:")
}

/// Fails if no line of the report is `want`.
fn says(done: &SheetMerge, want: &str) {
    let found = done.report.iter().any(|l| l == want);
    assert!(found, "no line {want:?} in {:#?}", done.report);
}

/// The line for a step to which no path goes after the merge.
fn no_path(step: &str) -> String {
    let line = format!("No path goes to the step {step}, so it does not run.");
    format!("{line} Write its name into a line `next` of a different step.")
}

/// The three lines of a key. An empty value gives no line.
fn key_lines(key: &str, values: [&str; 3]) -> [String; 3] {
    values.map(|v| {
        if v.is_empty() {
            String::new()
        } else {
            format!("{key}: {v}\n")
        }
    })
}

/// Merges three sheets with different texts at one position of `sheet`. The
/// texts are the default of before, the text of the person and the new default.
/// The person must win, and the report must name the step or the line.
fn mine_wins(sheet: &str, at: &str, texts: [String; 3], place: &str) {
    let [base, mine, new] = texts.map(|t| swap(sheet, at, &t));
    let done = merge(&base, &mine, &new);
    assert_eq!(value(&done.text), value(&mine), "{}", done.text);
    says(&done, &changed(&format!("1 of them, in the {place}")));
    assert!(!done.keep_before, "{:#?}", done.report);
}

// ---------------------------------------------------------------------
// The merge of small sheets
// ---------------------------------------------------------------------

#[test]
fn max_dollars_and_no_start_on_one_line_are_two_keys() {
    let at = "max_dollars: 200, no_start: [push]";
    let mine = swap(BASE, at, "max_dollars: 900, no_start: [push, show]");
    let new = swap(BASE, at, "max_dollars: 250, no_start: [push, plan]");
    let done = merge(BASE, &mine, &new);
    let want = "max_dollars: 900, no_start: [push, plan, show]";
    assert_eq!(done.text, swap(BASE, at, want));
    let head = changed("1 of them, in the line inspector");
    let list = format!("{OWN} the line inspector");
    let report = [
        head.as_str(),
        "  Yours:        max_dollars: 900",
        "  New default:  max_dollars: 250",
        "New: the inspector does not start the step plan.",
        list.as_str(),
    ];
    assert_eq!(done.report, report);
    assert!(!done.keep_before);
}

#[test]
fn model_and_effort_on_lines_that_touch_are_two_clashes() {
    let at = "    model: opus\n    effort: medium\n";
    let own = "    model: claude-opus-5-6\n    effort: high\n";
    let mine = swap(BASE, at, own);
    let new = swap(BASE, at, "    model: sonnet\n    effort: low\n");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, mine);
    let head = changed("2 of them");
    let report = [
        head.as_str(),
        "In the step plan:",
        "  Yours:        model: claude-opus-5-6",
        "  New default:  model: sonnet",
        "In the step plan:",
        "  Yours:        effort: high",
        "  New default:  effort: low",
    ];
    assert_eq!(done.report, report);
    assert!(!done.keep_before);
}

#[test]
fn each_setting_of_a_step_wins_a_clash() {
    let at = "    provider: claude\n    model: opus\n    effort: medium\n";
    let rows = [
        ["provider", "", "codex", "claude"],
        ["model", "opus", "haiku", "sonnet"],
        ["effort", "medium", "high", "low"],
        ["again_model", "{codex: a}", "{codex: b}", "{codex: c}"],
        ["max_tries", "3", "5", "4"],
    ];
    for [key, values @ ..] in rows {
        let texts = key_lines(&format!("    {key}"), values);
        mine_wins(BASE, at, texts, "step plan");
    }
}

#[test]
fn each_setting_of_a_block_wins_a_clash() {
    let sheet = format!("{BUSY}{BASE}");
    let rows = [
        ["inspector", "max_starts", "3", "5", "4"],
        ["inspector", "max_dollars", "200", "900", "250"],
        ["busy", "max_load", "100", "50", "80"],
        ["busy", "max_wait_minutes", "30", "20", "40"],
    ];
    for [block, key, values @ ..] in rows {
        let texts = values.map(|v| format!("{key}: {v}"));
        let at = texts[0].clone();
        mine_wins(&sheet, &at, texts, &format!("line {block}"));
    }
}

#[test]
fn each_setting_at_the_top_wins_a_clash() {
    let start = "start: plan\n";
    let macos = "macos_checks_let_worker_code_read_tokens";
    let rows = [
        ["checks", "", "local", "github"],
        [macos, "", "true", "false"],
        ["ste", "[a, b]", "[c, d]", "[e, f]"],
    ];
    for [key, values @ ..] in rows {
        let texts = key_lines(key, values).map(|t| format!("{t}{start}"));
        mine_wins(BASE, start, texts, &format!("line {key}"));
    }
    // The person and the new default added the block, with one difference.
    let on = OVERRIDE.replace("false", "true");
    let blocks = ["", on.as_str(), OVERRIDE];
    let texts = blocks.map(|b| format!("{b}{start}"));
    mine_wins(BASE, start, texts, "line global_override");
}

#[test]
fn a_setting_that_the_person_removed_stays_away() {
    let at = "    next: show\n";
    let base = swap(BASE, at, "    next: show\n    max_tries: 3\n");
    let new = swap(BASE, at, "    next: show\n    max_tries: 4\n");
    let done = merge(&base, BASE, &new);
    assert_eq!(done.text, BASE);
    assert_eq!(done.report, [KEPT]);
    assert!(!done.keep_before);
}

#[test]
fn a_change_of_model_and_a_new_default_effort_are_no_clash() {
    let mine = swap(BASE, "    model: opus\n", "    model: haiku\n");
    let new = swap(BASE, "    effort: medium\n", "    effort: low\n");
    let done = merge(BASE, &mine, &new);
    let want = swap(&mine, "    effort: medium\n", "    effort: low\n");
    assert_eq!(done.text, want);
    assert_eq!(done.report, [KEPT]);
    assert!(!done.keep_before);
}

#[test]
fn a_command_line_that_the_two_sides_changed_gets_the_new_default() {
    let mine = swap(BASE, TIMES_BEFORE, TIMES_OWN);
    let new = swap(BASE, TIMES_BEFORE, TIMES);
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, new);
    let report = [
        ONE_REPLACED,
        "1 change of yours is replaced, in the step show:",
        "  Yours:   limit=3600 first=60 quiet=30",
        "  Now:     limit=3600 first=300 quiet=120",
        LINE_IN_USE,
        NOTHING,
    ];
    assert_eq!(done.report, report);
    assert!(done.keep_before);
}

#[test]
fn two_replaced_changes_each_name_their_step() {
    let mine = swap(BASE, TIMES_BEFORE, TIMES_OWN);
    let mine = swap(&mine, "role: planner", "role: thinker # mine");
    let new = swap(BASE, TIMES_BEFORE, TIMES);
    let new = swap(&new, "role: planner", "role: writer");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, new);
    let in_use = LINE_IN_USE.replace("line is", "lines are");
    let report = [
        "Your settings: 2 are replaced.",
        "2 changes of yours are replaced:",
        "In the step plan:",
        "  Yours:   role: thinker # mine",
        "  Now:     role: writer",
        "In the step show:",
        "  Yours:   limit=3600 first=60 quiet=30",
        "  Now:     limit=3600 first=300 quiet=120",
        in_use.as_str(),
        NOTHING,
    ];
    assert_eq!(done.report, report);
}

/// The first line counts the removed items and the replaced changes.
#[test]
fn the_first_line_counts_what_the_update_removed_and_replaced() {
    let base = format!("{OVERRIDE}{BASE}");
    let mine = swap(&base, TIMES_BEFORE, TIMES_OWN);
    let new = swap(BASE, TIMES_BEFORE, TIMES);
    let done = merge(&base, &mine, &new);
    let head = "Your settings: 1 is removed, 1 is replaced.";
    assert_eq!(done.report[0], head);
    // One more removed step, one more replaced line and one clash of a setting.
    let base = format!("{base}{OTHER_STEP}");
    let mine = format!("{mine}{OTHER_STEP}");
    let mine = swap(&mine, "role: planner", "role: thinker");
    let mine = swap(&mine, "    model: opus\n", "    model: haiku\n");
    let new = swap(&new, "role: planner", "role: writer");
    let new = swap(&new, "    model: opus\n", "    model: sonnet\n");
    let done = merge(&base, &mine, &new);
    let head = "Your settings: 2 are removed, 2 are replaced.";
    let want = changed("1 of them, in the step plan").replace(KEPT, head);
    assert_eq!(done.report[0], want);
}

/// The person changed two lines of one command. The default changed one of
/// them. The command is then the full command of the default.
#[test]
fn a_clash_in_a_command_gives_the_full_command_of_the_default() {
    let echoes = "echo a\n          echo b\n          echo c";
    let base = swap(BASE, "echo end", echoes);
    let mine = swap(&base, TIMES_BEFORE, TIMES_OWN);
    let mine = swap(&mine, "echo c", "echo mine");
    let new = swap(&base, TIMES_BEFORE, TIMES);
    let done = merge(&base, &mine, &new);
    assert_eq!(done.text, new);
    says(&done, "  Yours:   limit=3600 first=60 quiet=30 echo mine");
    says(&done, "  Now:     limit=3600 first=300 quiet=120 echo c");
}

/// The letter has two bytes, so a cut at 300 bytes gives a different text.
#[test]
fn a_long_text_ends_after_300_characters() {
    let long = "é".repeat(400);
    let mine = swap(BASE, "echo end", &format!("echo {long}"));
    let new = swap(BASE, "echo end", "echo new");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, new);
    let shown = "é".repeat(295);
    says(&done, &format!("  Yours:   echo {shown} ..."));
}

#[test]
fn a_line_that_the_person_removed_and_the_default_changed_comes_back() {
    let mine = swap(BASE, "    next: show\n", "");
    let new = swap(BASE, "    next: show\n", "    next: other\n");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, new);
    says(&done, "  Yours:   (no line)");
    says(&done, "  Now:     next: other");
    assert!(done.keep_before);
}

#[test]
fn one_line_tells_a_removed_and_a_changed_setting() {
    let base = format!("{OVERRIDE}{BASE}");
    let mine = swap(&base, "    model: opus\n", "    model: haiku\n");
    let new = swap(BASE, "    model: opus\n", "    model: sonnet\n");
    let done = merge(&base, &mine, &new);
    let removed = "Your settings: 1 is removed.";
    let head = changed("1 of them, in the step plan");
    says(&done, &head.replace(KEPT, removed));
    says(&done, "  Yours:        model: haiku");
    says(&done, "  New default:  model: sonnet");
}

#[test]
fn one_setting_in_a_block_that_comes_or_goes_names_its_block() {
    let less = swap(BASE, "max_starts: 3, ", "");
    let done = merge(BASE, BASE, &less);
    assert_eq!(done.text, less);
    let removed = "Removed setting: max_starts, in the line inspector.";
    says(&done, &format!("{removed} Your value: max_starts: 3."));
    let done = merge(&less, &less, BASE);
    assert_eq!(done.text, BASE);
    let added = "New setting: max_starts, in the line inspector,";
    says(&done, &format!("{added} with the default value."));
}

#[test]
fn a_comment_that_the_two_sides_changed_gets_the_new_default() {
    let at = "# This step shows the checks.";
    let mine = swap(BASE, at, "# My words.");
    let new = swap(BASE, at, "# New words.");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, new);
    let report = [
        ONE_REPLACED,
        "1 change of yours is replaced, in a comment:",
        "  Yours:   # My words.",
        "  Now:     # New words.",
        LINE_IN_USE,
        NOTHING,
    ];
    assert_eq!(done.report, report);
    assert!(done.keep_before);
}

#[test]
fn a_clash_of_a_top_line_names_that_line() {
    let mine = swap(BASE, "start: plan", "start: show");
    let new = swap(BASE, "start: plan", "start: push");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, new);
    // The sheet of the person had a path to `show`, and none to `plan`. The
    // new default has a path to neither of the two.
    let lost = no_path("show");
    let report = [
        ONE_REPLACED,
        "1 change of yours is replaced, in the line start:",
        "  Yours:   start: show",
        "  Now:     start: push",
        LINE_IN_USE,
        lost.as_str(),
    ];
    assert_eq!(done.report, report);
    assert!(done.keep_before);
}

/// The person put the step `my_scan` after `plan`. The new default has a
/// different step there. No sheet has a path to the step `own`.
#[test]
fn a_step_that_lost_its_path_gets_one_line() {
    let scan = "  my_scan:\n    type: command\n    run: [[scan]]\n    next: show\n";
    let mine = swap(BASE, "next: show", "next: my_scan");
    let mine = format!("{mine}{scan}{OWN_STEP}");
    let new = swap(BASE, "next: show", "next: other");
    let new = format!("{new}{OTHER_STEP}    next: show\n");
    let done = merge(BASE, &mine, &new);
    let want = format!("{new}{scan}{OWN_STEP}");
    assert_eq!(value(&done.text), value(&want));
    let lost = no_path("my_scan");
    let differ = format!("{OWN} my_scan, own");
    let report = [
        ONE_REPLACED,
        "1 change of yours is replaced, in the step plan:",
        "  Yours:   next: my_scan",
        "  Now:     next: other",
        LINE_IN_USE,
        lost.as_str(),
        differ.as_str(),
    ];
    assert_eq!(done.report, report);
}

/// The person had a path to `extra` through `plan`. The new default replaces
/// that line. In each row but the first, it has a different path to `extra`.
#[test]
fn each_type_of_path_counts() {
    let extra = "  extra:\n    type: command\n    run: [[echo, x]]\n    next: show\n";
    let next = "conductor: {max_runs: 1, after: push, next: extra, again: show}\n";
    let again = "conductor: {max_runs: 1, after: push, next: show, again: extra}\n";
    let rows = [
        ("", ""),
        ("", "    next: extra\n"),
        ("", "    on_bad: extra\n"),
        ("", "    fan: [show, extra]\n"),
        ("goal: extra\n", ""),
        (next, ""),
        (again, ""),
    ];
    let base = format!("{BASE}{extra}");
    let at = "    next: show\n  # This";
    let mine = swap(&base, at, "    next: extra\n  # This");
    let new = swap(&base, at, "    next: push\n  # This");
    let push = "    run: [[git, push]]\n";
    for (row, (top, line)) in rows.into_iter().enumerate() {
        let new = swap(&new, push, &format!("{push}{line}"));
        let done = merge(&base, &mine, &format!("{top}{new}"));
        let lines = &done.report;
        let count = |want: &str| lines.iter().filter(|l| *l == want).count();
        // Only the first row has no path.
        let lost = usize::from(row == 0);
        assert_eq!(count(&no_path("extra")), lost, "row {row}: {lines:#?}");
        assert_eq!(count(NOTHING), 1 - lost, "row {row}: {lines:#?}");
    }
}

/// The step `plan` is the last step of the new default.
#[test]
fn a_step_that_moves_keeps_the_model_of_the_person() {
    let mine = swap(BASE, "    model: opus\n", "    model: haiku\n");
    let (head, rest) = BASE.split_once("  plan:\n").expect("plan");
    let (plan, last) = rest.split_once("  # This").expect("show");
    let new = format!("{head}  # This{last}  plan:\n{plan}");
    let done = merge(BASE, &mine, &new);
    let want = swap(&new, "    model: opus\n", "    model: haiku\n");
    assert_eq!(value(&done.text), value(&want));
    assert_eq!(done.text.matches("  plan:\n").count(), 1);
    assert_eq!(done.report, [KEPT]);
    assert!(!done.keep_before);
}

/// The new line comes directly after the line that the person changed.
#[test]
fn a_new_line_next_to_a_setting_of_the_person_stays() {
    let at = "    effort: medium\n";
    let mine = swap(BASE, at, "    effort: high\n");
    let new = swap(BASE, at, "    effort: medium\n    exit_codes: true\n");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, swap(&new, at, "    effort: high\n"));
    assert_eq!(done.report, [KEPT]);
    assert!(!done.keep_before);
}

/// The line `busy` comes directly after a line that the two sides changed.
#[test]
fn a_top_line_of_the_person_next_to_a_changed_line_stays() {
    let at = "max_dollars: 200, no_start: [push]}\n";
    let own = "max_dollars: 900, no_start: [push]}\n";
    let mine = swap(BASE, at, &format!("{own}{BUSY}"));
    let names = "max_dollars: 250, no_start: [push, plan]}\n";
    let new = swap(BASE, at, names);
    let done = merge(BASE, &mine, &new);
    let both = "max_dollars: 900, no_start: [push, plan]}\n";
    let want = swap(BASE, at, &format!("{both}{BUSY}"));
    assert_eq!(value(&done.text), value(&want));
    assert!(!done.keep_before);
}

#[test]
fn a_removed_key_of_a_step_that_stays_gets_one_line() {
    let at = "    next: show\n";
    let base = swap(BASE, at, "    next: show\n    exit_codes: true\n");
    let mine = swap(&base, "exit_codes: true", "exit_codes: false");
    let done = merge(&base, &mine, BASE);
    assert_eq!(done.text, BASE);
    let line = "Removed line: exit_codes, in the step plan.";
    let line = format!("{line} Your value: exit_codes: false.");
    let head = "Your settings: 1 is removed.";
    assert_eq!(done.report, [head, line.as_str()]);
    assert!(done.keep_before);
}

#[test]
fn a_removed_block_and_a_new_block_get_one_line_each() {
    let base = format!("{OVERRIDE}{BASE}");
    let mine = swap(&base, TIMES_BEFORE, TIMES_OWN);
    let mine = swap(&mine, "[[git, push]]", "[[git, push, mine]]");
    let names = "no_start: [push, plan]";
    let new = format!("{BUSY}{}", swap(BASE, "no_start: [push]", names));
    let done = merge(&base, &mine, &new);
    let want = swap(&new, TIMES_BEFORE, TIMES_OWN);
    let want = swap(&want, "[[git, push]]", "[[git, push, mine]]");
    assert_eq!(done.text, want);
    let list = format!("{OWN} show, push");
    let report = [
        "Your settings: 1 is removed.",
        "New setting: busy, with the default value.",
        "Removed setting: global_override. Your value: enabled: false.",
        "New: the inspector does not start the step plan.",
        list.as_str(),
    ];
    assert_eq!(done.report, report);
    assert!(done.keep_before);
}

#[test]
fn a_removed_key_goes_away_also_if_the_person_changed_it() {
    let at = "    effort: medium\n";
    let tries = "    effort: medium\n    max_tries: 3\n";
    let base = format!("{OVERRIDE}{}", swap(BASE, at, tries));
    let mine = swap(&base, "max_tries: 3", "max_tries: 5");
    let mine = swap(&mine, "enabled: false", "enabled: true");
    let done = merge(&base, &mine, BASE);
    assert_eq!(done.text, BASE);
    let all = "enabled: true, provider: claude, model: sonnet, effort: medium";
    let block = format!("Removed setting: global_override. Your value: {all}.");
    let report = [
        "Your settings: 2 are removed.",
        block.as_str(),
        "Removed setting: max_tries, in the step plan. Your value: max_tries: 5.",
    ];
    assert_eq!(done.report, report);
    assert!(done.keep_before);
}

#[test]
fn a_removed_step_goes_away_and_a_step_of_the_person_stays() {
    let base = format!("{BASE}{OTHER_STEP}");
    let mine = swap(&base, "[[echo, a]]", "[[echo, mine]]");
    let mine = format!("{mine}{OWN_STEP}");
    let done = merge(&base, &mine, BASE);
    assert_eq!(done.text, format!("{BASE}{OWN_STEP}"));
    let list = format!("{OWN} own");
    let report = [
        "Your settings: 2 are removed.",
        "Removed step: other.",
        "Removed line: run, in the step other. Your value: run: [[echo, mine]].",
        list.as_str(),
    ];
    assert_eq!(done.report, report);
    assert!(done.keep_before);
}

#[test]
fn a_step_of_the_person_next_to_a_new_step_stays() {
    let mine = format!("{BASE}{OWN_STEP}");
    let new = format!("{BASE}{OTHER_STEP}");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, format!("{new}{OWN_STEP}"));
    assert_eq!(done.report, [KEPT.to_owned(), format!("{OWN} own")]);
    assert!(!done.keep_before);
}

#[test]
fn two_new_keys_at_one_position_stay() {
    let at = "    next: show\n";
    let mine = swap(BASE, at, "    next: show\n    max_tries: 4\n");
    let new = swap(BASE, at, "    next: show\n    exit_codes: true\n");
    let done = merge(BASE, &mine, &new);
    let two = "    next: show\n    exit_codes: true\n    max_tries: 4\n";
    assert_eq!(value(&done.text), value(&swap(BASE, at, two)));
    assert!(!done.keep_before);
}

/// Git merges the two texts with no clash, and the step then has two lines
/// `model:`.
#[test]
fn a_new_key_at_two_positions_comes_one_time() {
    let base = swap(BASE, "    model: opus\n", "");
    let mine = swap(&base, "  plan:\n", "  plan:\n    model: haiku\n");
    let done = merge(&base, &mine, BASE);
    let want = swap(BASE, "    model: opus\n", "    model: haiku\n");
    assert_eq!(value(&done.text), value(&want));
    says(&done, &changed("1 of them, in the step plan"));
    says(&done, "  Yours:        model: haiku");
    says(&done, "  New default:  model: opus");
}

#[test]
fn a_name_that_the_new_default_removed_goes_out_of_no_start() {
    let at = "no_start: [push]";
    let base = swap(BASE, at, "no_start: [push, show]");
    let mine = swap(BASE, at, "no_start: [push, show, plan]");
    let done = merge(&base, &mine, BASE);
    let want = swap(BASE, at, "no_start: [push, plan]");
    assert_eq!(done.text, want);
}

/// The default did not change, so git finds no clash.
#[test]
fn a_name_that_the_person_removed_comes_back_at_each_update() {
    let mine = swap(BASE, "no_start: [push]", "no_start: []");
    let done = merge(BASE, &mine, BASE);
    assert_eq!(done.text, BASE);
    let line = "Back again: the inspector does not start the step push.";
    assert_eq!(done.report, [KEPT, line]);
    assert!(done.keep_before);
}

#[test]
fn a_name_with_no_step_goes_out_of_no_start() {
    let at = "no_start: [push]";
    let base = format!("{BASE}{OTHER_STEP}");
    let mine = swap(&base, at, "no_start: [push, other]");
    let done = merge(&base, &mine, BASE);
    assert_eq!(done.text, BASE);
    let line = "Removed name: other, in no_start. The sheet has no such step.";
    says(&done, line);
    // The step `other` and its name went out.
    says(&done, "Your settings: 2 are removed.");
    assert!(done.keep_before);
    // The name `push` does not come back to a sheet with no such step.
    let step = "  push:\n    type: command\n    run: [[git, push]]\n";
    let mine = swap(BASE, step, "");
    let mine = swap(&mine, at, "no_start: []");
    assert_eq!(merge(BASE, &mine, BASE).text, mine);
}

#[test]
fn a_step_that_the_person_removed_comes_back_only_with_a_new_default() {
    let (first, rest) = BASE.split_once("  # This step").expect("show");
    let (_, last) = rest.split_once("  push:\n").expect("push");
    let mine = format!("{first}  push:\n{last}");
    assert_eq!(merge(BASE, &mine, BASE).text, mine);
    let new = swap(BASE, TIMES_BEFORE, TIMES);
    let done = merge(BASE, &mine, &new);
    assert_eq!(value(&done.text), value(&new));
    let line = "Back again: the step show. The default changed it.";
    assert_eq!(done.report, [KEPT, line]);
    assert!(done.keep_before);
}

/// The small sheet with no step `show`. The path goes around that step.
fn no_show() -> String {
    let (first, rest) = BASE.split_once("  # This step").expect("show");
    let (_, last) = rest.split_once("  push:\n").expect("push");
    let text = format!("{first}  push:\n{last}");
    swap(&text, "next: show", "next: push")
}

/// Fails if the sheet of the person changed, or if the report does not tell
/// why `what` stays away.
fn stays_away(done: &SheetMerge, mine: &str, what: &str, needs: &str) {
    assert_eq!(done.text, mine);
    let line = format!("Stays away: {what}. It needs {needs},");
    says(done, &format!("{line} which the sheet does not have."));
    assert!(!done.keep_before, "{:#?}", done.report);
}

/// The default changed the step `other`, but not the step `show`.
#[test]
fn a_removed_step_stays_away_if_the_sheet_has_no_next_step_for_it() {
    let base = format!("{BASE}{OTHER_STEP}    next: show\n");
    let new = swap(&base, "[[echo, a]]", "[[echo, b]]");
    let mine = no_show();
    let done = merge(&base, &mine, &new);
    stays_away(&done, &mine, "the step other", "the step show");
    // The copy can be the one of before after an error, or the new default.
    let done = merge(&new, &mine, &new);
    assert_eq!(done.text, mine);
}

/// The step `again` has the command of `show` through an alias.
#[test]
fn a_removed_step_stays_away_if_the_sheet_has_no_anchor_for_it() {
    let base = swap(BASE, "    run:\n", "    run: &show_run\n");
    let again = "  again:\n    type: command\n    run: *show_run\n";
    let base = format!("{base}{again}");
    let new = format!("{base}    next: push\n");
    let mine = no_show();
    let done = merge(&base, &mine, &new);
    stays_away(&done, &mine, "the step again", "the anchor &show_run");
}

/// The step `other` needs `last`, and `last` needs `show`.
#[test]
fn a_removed_step_stays_away_if_the_step_that_it_needs_stays_away() {
    let other = format!("{OTHER_STEP}    next: last\n");
    let last = "  last:\n    type: command\n    run: [[echo, c]]\n    next: show\n";
    let base = format!("{BASE}{other}{last}");
    let new = swap(&base, "[[echo, a]]", "[[echo, b]]");
    let new = swap(&new, "[[echo, c]]", "[[echo, d]]");
    let mine = no_show();
    let done = merge(&base, &mine, &new);
    stays_away(&done, &mine, "the step other", "the step last");
    stays_away(&done, &mine, "the step last", "the step show");
    // With a new default of `show`, the three steps come back.
    let new = swap(&new, TIMES_BEFORE, TIMES);
    let done = merge(&base, &mine, &new);
    for name in ["show", "other", "last"] {
        let line = format!("Back again: the step {name}.");
        says(&done, &format!("{line} The default changed it."));
    }
    let want = swap(&new, "next: show\n  # This", "next: push\n  # This");
    assert_eq!(value(&done.text), value(&want));
}

#[test]
fn a_removed_top_line_stays_away_if_the_sheet_has_no_step_for_it() {
    let base = format!("goal: push\n{BASE}");
    let new = format!("goal: show\n{BASE}");
    let mine = no_show();
    let done = merge(&base, &mine, &new);
    stays_away(&done, &mine, "the line goal", "the step show");
}

/// The step `show` is not in the sheet of the person.
#[test]
fn each_line_with_the_name_of_a_removed_step_counts() {
    let mine = no_show();
    for line in ["on_bad: show", "fan: [show]", "reset_tries: [show]"] {
        let base = format!("{BASE}{OTHER_STEP}    {line}\n");
        let new = swap(&base, "[[echo, a]]", "[[echo, b]]");
        let done = merge(&base, &mine, &new);
        stays_away(&done, &mine, "the step other", "the step show");
    }
    for names in [
        "after: show, next: push, again: push",
        "after: push, next: show, again: push",
        "after: push, next: push, again: show",
    ] {
        let base = format!("conductor: {{max_runs: 1, {names}}}\n{BASE}");
        let new = swap(&base, "max_runs: 1", "max_runs: 2");
        let done = merge(&base, &mine, &new);
        stays_away(&done, &mine, "the line conductor", "the step show");
    }
}

#[test]
fn the_block_busy_keeps_each_setting_and_the_names_of_the_two_sides() {
    let block = |values: &str| format!("busy: {{{values}}}\n{BASE}");
    let base = format!("{BUSY}{BASE}");
    let mine = block("max_load: 50, max_wait_minutes: 30, no_wait: [show]");
    let new = block("max_load: 80, max_wait_minutes: 20, no_wait: [push, plan]");
    let done = merge(&base, &mine, &new);
    let want = "max_load: 50, max_wait_minutes: 20, no_wait: [push, plan, show]";
    assert_eq!(done.text, block(want));
    says(&done, "New: the step plan does not wait for the load.");
    let back = "Back again: the step push does not wait for the load.";
    says(&done, back);
    says(&done, &format!("{OWN} the line busy"));
}

#[test]
fn a_block_that_the_person_removed_stays_away() {
    let line = BASE.lines().nth(1).expect("the line inspector");
    let line = format!("{line}\n");
    let mine = swap(BASE, &line, "");
    let new = swap(BASE, "no_start: [push]", "no_start: [push, plan]");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, mine);
    let list = format!("{OWN} the line inspector");
    assert_eq!(done.report, [KEPT.to_owned(), list]);
}

#[test]
fn the_list_names_a_removed_step_and_a_changed_top_line() {
    let base = format!("{BASE}{OTHER_STEP}");
    let mine = swap(BASE, "start: plan", "start: show");
    let done = merge(&base, &mine, &base);
    assert_eq!(done.text, mine);
    says(&done, &format!("{OWN} other, the line start"));
}

/// The step `again` has the command of `show` through an alias.
#[test]
fn a_hand_edit_with_an_alias_shows_two_steps_in_the_list() {
    let base = swap(BASE, "    run:\n", "    run: &show_run\n");
    let again = "  again:\n    type: command\n    run: *show_run\n";
    let base = format!("{base}{again}");
    let mine = swap(&base, TIMES_BEFORE, TIMES_OWN);
    let done = merge(&base, &mine, &base);
    assert_eq!(done.text, mine);
    let list = format!("{OWN} show, again");
    assert_eq!(done.report, [KEPT.to_owned(), list]);
}

#[test]
fn a_setting_keeps_the_new_anchor_of_the_default() {
    let at = "    next: show\n";
    let base = swap(BASE, at, "    max_tries: 3\n    next: show\n");
    let mine = swap(&base, "max_tries: 3", "max_tries: 5");
    let uses = "    history: [[echo, *plan_tries]]\n    next: show\n";
    let lines = format!("    max_tries: &plan_tries 4\n{uses}");
    let new = swap(BASE, at, &lines);
    let done = merge(&base, &mine, &new);
    let want = swap(&new, "&plan_tries 4", "&plan_tries 5");
    assert_eq!(done.text, want);
}

/// The command text has lines that look like a map, a key and a mark of git.
#[test]
fn a_text_that_looks_like_a_map_does_not_change() {
    let hard = r"          plan: {model: opus, effort: medium}
          # no_start: [a, b], {c: 1, d: 2}
          <<<<<<< a
          =======
          >>>>>>> b
          echo '{run}, {a: 1, b: 2}'
";
    let step = "  quoted: {type: command, run: [[echo, \"a, b: {c}\", 'd: 1']]}\n";
    let base = swap(BASE, "          echo end\n", hard);
    let base = format!("{base}{step}");
    let mine = swap(&base, "max_dollars: 200", "max_dollars: 900");
    let new = swap(&base, "no_start: [push]", "no_start: [push, plan]");
    let new = swap(&new, "first=300", "first=400");
    let done = merge(&base, &mine, &new);
    let want = swap(&new, "max_dollars: 200", "max_dollars: 900");
    assert_eq!(done.text, want);
}

#[test]
fn the_layout_of_a_line_of_the_person_stays() {
    let own = "busy: { max_load: 50,  max_wait_minutes: 30 } # my computer\n";
    let mine = format!("{own}{BASE}");
    let new = swap(BASE, "    model: opus\n", "    model: sonnet\n");
    let done = merge(BASE, &mine, &new);
    assert_eq!(done.text, format!("{own}{new}"));
}

/// The cause for a map on more than one line.
fn wrapped(name: &str, line: usize) -> String {
    let map = format!("the map `{name}: {{...}}` at line {line}");
    let what = "is on more than one line. The update cannot merge";
    let work = "Write the key and its map on one line.";
    format!("{map} {what} a change of the new default into it. {work}")
}

/// Merges three sheets. The merge must stop with these causes.
fn stops(base: &str, mine: &str, new: &str, causes: &[String]) {
    let done = merge(base, mine, new);
    assert_eq!(done.cause, Some(causes.join("\n")), "{mine}");
    assert_eq!(done.text, mine);
    assert_eq!(done.report, Vec::<String>::new());
    assert!(!done.keep_before);
}

/// The shapes of the line `inspector` on more than one line. Each row has a
/// text of the line and the text that replaces it.
const SHAPES: [[&str; 2]; 7] = [
    ["{role", "{\n  role"],
    [", model", ",\n  model"],
    ["[push]}", "[push]\n  }"],
    ["[push]}", "[\n    push]}"],
    [" {role", "\n  {role"],
    [" {role", " # mine\n  {role"],
    [" {role", " &look\n  {role"],
];

#[test]
fn a_changed_map_on_more_than_one_line_stops_the_merge() {
    let new = swap(BASE, "max_dollars: 200", "max_dollars: 250");
    let own = swap(BASE, "max_dollars: 200", "max_dollars: 900");
    for [from, to] in SHAPES {
        let mine = swap(&own, from, to);
        stops(BASE, &mine, &new, &[wrapped("inspector", 2)]);
    }
}

#[test]
fn each_block_on_more_than_one_line_stops_the_merge() {
    let conductor = "conductor: {max_runs: 2, after: plan, next: show, again: push}\n";
    let rows = [
        ["busy", BUSY, "100", "80"],
        ["global_override", OVERRIDE, "medium", "low"],
        ["conductor", conductor, "2", "3"],
        ["auto_start", "auto_start: {max_runs: 2}\n", "2", "3"],
    ];
    for [name, line, from, to] in rows {
        let base = format!("{line}{BASE}");
        let mine = format!("{}{BASE}", swap(line, "{", "{\n  "));
        let new = format!("{}{BASE}", swap(line, from, to));
        stops(&base, &mine, &new, &[wrapped(name, 1)]);
        // The new default removed the block.
        stops(&base, &mine, BASE, &[wrapped(name, 1)]);
        // The person and the new default added the block.
        stops(BASE, &mine, &new, &[wrapped(name, 1)]);
    }
}

/// The default has the step as a block. The person wrote it as `{...}`. The
/// cause names each such map, in the sequence of the sheet.
#[test]
fn a_step_on_more_than_one_line_stops_the_merge() {
    let block = "  push:\n    type: command\n    run: [[git, push]]\n";
    let own = "  push: {type: command,\n    run: [[git, push, -v]]}\n";
    let mine = swap(BASE, block, own);
    let new = swap(BASE, "[[git, push]]", "[[git, push, -q]]");
    stops(BASE, &mine, &new, &[wrapped("push", 22)]);
    let mine = swap(&mine, ", model", ",\n  model");
    let new = swap(&new, "max_dollars: 200", "max_dollars: 250");
    let causes = [wrapped("inspector", 2), wrapped("push", 23)];
    stops(BASE, &mine, &new, &causes);
    // The person wrote all steps as one map.
    let (top, _) = BASE.split_once("steps:\n").expect("the steps");
    let mine = format!("{top}steps: {{\n  push: {{type: command}}}}\n");
    stops(BASE, &mine, &new, &[wrapped("steps", 5)]);
    // The new default removed the step.
    let base = format!("{BASE}{OTHER_STEP}");
    let own = "  other: {type: command,\n    run: [[echo, a]]}\n";
    let mine = format!("{BASE}{own}");
    stops(&base, &mine, BASE, &[wrapped("other", 25)]);
}

#[test]
fn a_map_that_the_default_did_not_change_can_have_more_lines() {
    let new = swap(BASE, "    model: opus\n", "    model: haiku\n");
    let own = swap(BASE, "max_dollars: 200", "max_dollars: 900");
    for [from, to] in SHAPES {
        let mine = swap(&own, from, to);
        // First with a new default, and then with the same one.
        let want = swap(&mine, "    model: opus\n", "    model: haiku\n");
        for (default, want) in [(new.as_str(), &want), (BASE, &mine)] {
            let done = merge(BASE, &mine, default);
            assert_eq!(done.cause, None);
            assert_eq!(done.text, *want);
            assert_eq!(done.report, [KEPT]);
        }
    }
}

/// The line `again_model` is one key of the step. The person wins there. The
/// block `busy` is only in the sheet of the person.
#[test]
fn other_values_on_more_than_one_line_do_not_stop_the_merge() {
    let at = "    next: show\n";
    let line = "    again_model: {claude: opus}\n";
    let own = "    again_model: {claude: haiku,\n      codex: a}\n";
    let base = swap(BASE, at, &format!("{line}{at}"));
    let mine = swap(BASE, at, &format!("{own}{at}"));
    let new = swap(&base, "{claude: opus}", "{claude: sonnet}");
    let busy = swap(BUSY, "{", "{\n  ");
    let mine = format!("{busy}{mine}");
    let done = merge(&base, &mine, &new);
    assert_eq!(done.cause, None);
    assert_eq!(done.text, mine);
}

/// The steps of the small sheet as one map on more than one line.
const ONE_MAP: &str = r#"steps: {
  plan: {role: planner, provider: claude, model: opus, effort: medium, next: show},
  show: {type: command, run: [[sh, -c, "limit=3600 first=300 quiet=30\necho end\n"]],
    next: push},
  push: {type: command, run: [[git, push]]}}
"#;

/// The merge cannot read these steps key by key. The default did not change
/// them, so the update goes on. No wall can go away then.
#[test]
fn one_long_map_of_all_steps_keeps_the_names_of_its_steps() {
    let (top, _) = BASE.split_once("steps:\n").expect("the steps");
    let base = format!("{BUSY}{BASE}");
    for head in ["steps: {", "steps: &all {"] {
        let steps = swap(ONE_MAP, "steps: {", head);
        let own = format!("{BUSY}{top}{steps}");
        assert_eq!(value(&own), value(&base));
        let done = merge(&base, &own, &base);
        assert_eq!(done.text, own);
        assert_eq!(done.report, [KEPT]);
        assert!(!done.keep_before);
        // The person removed the names of the default.
        let mine = swap(&own, "no_start: [push]", "no_start: []");
        let mine = swap(&mine, "no_wait: [push]", "no_wait: []");
        let done = merge(&base, &mine, &base);
        assert_eq!(done.text, own);
        let back = [
            KEPT,
            "Back again: the inspector does not start the step push.",
            "Back again: the step push does not wait for the load.",
        ];
        assert_eq!(done.report, back);
        // The new default and the person each added a name.
        let new = swap(&base, "no_start: [push]", "no_start: [push, plan]");
        let mine = swap(&own, "no_start: [push]", "no_start: [push, show]");
        let want = swap(&own, "no_start: [push]", "no_start: [push, plan, show]");
        assert_eq!(merge(&base, &mine, &new).text, want);
        // The long map does not have the step `push`.
        let push = ",\n  push: {type: command, run: [[git, push]]}}\n";
        let mine = swap(&own, push, "}\n");
        let done = merge(&base, &mine, &base);
        let want = swap(&mine, "no_start: [push]", "no_start: []");
        let want = swap(&want, "no_wait: [push]", "no_wait: []");
        assert_eq!(done.text, want);
        let line = "Removed name: push, in no_start. The sheet has no such step.";
        says(&done, line);
        // A top line that comes back finds its step in the long map.
        let old = format!("goal: push\n{base}");
        let new = format!("goal: show\n{base}");
        let done = merge(&old, &own, &new);
        assert_eq!(done.text, format!("goal: show\n{own}"));
    }
}

/// The merge cannot read these steps key by key, but git merges them with no
/// clash. The names of the steps come from the merged sheet.
#[test]
fn a_tab_after_the_anchor_of_the_steps_keeps_the_names_of_the_merged_steps() {
    let own = |sheet: &str| swap(sheet, "steps:\n", "steps: &all\t# my steps\n");
    let short = format!("{BUSY}{BASE}");
    let long = format!("{short}{OTHER_STEP}");
    // The new default has a new step and its names.
    let new = swap(&long, "no_start: [push]", "no_start: [push, other]");
    let new = swap(&new, "no_wait: [push]", "no_wait: [push, other]");
    let done = merge(&short, &own(&short), &new);
    assert_eq!(done.text, own(&new));
    let report = [
        KEPT,
        "New: the inspector does not start the step other.",
        "New: the step other does not wait for the load.",
    ];
    assert_eq!(done.report, report);
    assert!(!done.keep_before);
    // The new default removed a step, and the person had added its name.
    let mine = swap(&own(&long), "no_start: [push]", "no_start: [push, other]");
    let done = merge(&long, &mine, &short);
    assert_eq!(done.text, own(&short));
    let line = "Removed name: other, in no_start. The sheet has no such step.";
    says(&done, line);
}

/// The step `my_scan` of the person has a tab after its `:`. The sheet has
/// that step, so the name stays.
#[test]
fn a_tab_after_the_key_of_a_step_keeps_its_name_in_no_start() {
    let step = "  my_scan:\t{run: [[\"true\"]]}\n";
    let mine = swap(BASE, "no_start: [push]", "no_start: [push, my_scan]");
    let mine = format!("{mine}{step}");
    let new = swap(BASE, TIMES_BEFORE, TIMES);
    let merged = swap(&mine, TIMES_BEFORE, TIMES);
    let list = format!("{OWN} my_scan, the line inspector");
    // First with the same default, and then with a new one.
    for (default, want) in [(BASE, &mine), (new.as_str(), &merged)] {
        let done = merge(BASE, &mine, default);
        assert_eq!(done.text, *want);
        assert_eq!(done.report, [KEPT, list.as_str()]);
        assert!(!done.keep_before);
    }
}

#[test]
fn a_second_update_changes_nothing() {
    let mine = swap(BASE, "max_dollars: 200", "max_dollars: 900");
    let mine = swap(&mine, "    model: opus\n", "    model: haiku\n");
    let mine = swap(&mine, TIMES_BEFORE, TIMES_OWN);
    let mine = format!("{STE}{mine}{OWN_STEP}");
    let new = swap(BASE, "max_dollars: 200", "max_dollars: 250");
    let new = swap(&new, "    model: opus\n", "    model: sonnet\n");
    let new = swap(&new, TIMES_BEFORE, TIMES);
    let new = format!("{new}{OTHER_STEP}");
    let first = merge(BASE, &mine, &new);
    let text = value(&first.text);
    assert_eq!(text["inspector"]["max_dollars"], Value::from(900));
    assert_eq!(text["steps"]["plan"]["model"], Value::from("haiku"));
    assert!(first.text.starts_with(STE), "{}", first.text);
    assert!(first.keep_before);
    // The copy can be the new default, or the one of before after an error.
    for copy in [new.as_str(), BASE] {
        let second = merge(copy, &first.text, &new);
        assert_eq!(second.text, first.text);
        assert!(!second.keep_before, "{:#?}", second.report);
    }
}

#[test]
fn a_sheet_with_no_change_gets_the_new_default() {
    let base = format!("{OVERRIDE}{BASE}{OTHER_STEP}");
    let new = swap(BASE, "max_dollars: 200", "max_dollars: 250");
    let done = merge(&base, &base, &new);
    assert_eq!(done.text, new);
    assert!(!done.keep_before);
}

#[test]
fn the_merge_refuses_a_temp_folder_that_is_there() {
    let dir = common::temp_folder("sheet-update");
    let mine = swap(BASE, "max_dollars: 200", "max_dollars: 900");
    let new = swap(BASE, "    model: opus\n", "    model: sonnet\n");
    let target = dir.join("target");
    fs::create_dir(&target).expect("make a folder");
    let temp = dir.join("merge");
    symlink(&target, &temp).expect("make a link");
    assert!(merge_sheet(&temp, BASE, &mine, &new).is_err());
    let count = fs::read_dir(&target).expect("read a folder").count();
    assert_eq!(count, 0, "the merge wrote through the link");
    assert!(temp.is_symlink(), "the link is gone");
}

// ---------------------------------------------------------------------
// The real command
// ---------------------------------------------------------------------

fn cu(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// Fails if no line of stdout is `want`.
fn prints(o: &Output, want: &str) {
    let text = out(o);
    let found = text.lines().any(|l| l.trim_end() == want);
    assert!(found, "no line {want:?} in:\n{text}{}", err(o));
}

/// A path in the folder of the factory.
fn home(dir: &Path, rel: &str) -> PathBuf {
    dir.join(".codeumbrella").join(rel)
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn put(dir: &Path, rel: &str, text: &str) {
    fs::write(home(dir, rel), text).expect("write a file");
}

fn set_mode(path: &Path, bits: u32) {
    let mode = fs::Permissions::from_mode(bits);
    fs::set_permissions(path, mode).expect("set the mode");
}

/// A project after `init`.
fn project() -> common::TempDir {
    let dir = common::temp_folder("sheet-update");
    let o = cu(&dir, &["init"]);
    assert!(o.status.success(), "{}", err(&o));
    dir
}

/// Gives the project the sheet `mine` and the default of before `base`.
fn sheets(dir: &Path, base: &str, mine: &str) {
    put(dir, "defaults/graph.yaml", base);
    put(dir, "graph.yaml", mine);
}

/// Each file of the folder of the factory, with its bytes.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut todo = vec![home(dir, "")];
    while let Some(folder) = todo.pop() {
        for entry in fs::read_dir(&folder).expect("read a folder") {
            let path = entry.expect("read an entry").path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let bytes = fs::read(&path).expect("read a file");
                found.insert(path, bytes);
            }
        }
    }
    found
}

/// Runs the update with its own temp folder. The project is not in that
/// folder, so a good update adds it to the list of projects.
fn update_out_of_temp(dir: &Path) -> Output {
    let tmp = dir.join("tmp");
    fs::create_dir_all(&tmp).expect("make a folder");
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(UPDATE)
        .current_dir(dir)
        .env("TMPDIR", &tmp)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella")
}

/// Runs the update. It must give the exit code 1 and change no file.
fn refused(dir: &Path) -> Output {
    let before = tree(dir);
    let o = cu(dir, &UPDATE);
    assert_eq!(o.status.code(), Some(1), "{}{}", out(&o), err(&o));
    let after = tree(dir);
    let names: Vec<_> = after.keys().collect();
    assert_eq!(before.keys().collect::<Vec<_>>(), names);
    for (path, bytes) in &before {
        assert!(after[path] == *bytes, "{} changed", path.display());
    }
    prints(&o, NOT_CHANGED);
    o
}

/// Writes a run with this status at this step.
fn put_run(dir: &Path, id: &str, status: &str, step: &str) {
    let folder = home(dir, "runs").join(id);
    fs::create_dir_all(&folder).expect("make a run folder");
    let text = STATE.replace("STATUS", status).replace("STEP", step);
    fs::write(folder.join("state.json"), text).expect("write a notebook");
}

/// A setting of git for the layout of a clash has no effect.
#[test]
fn one_clash_gives_the_full_output_and_the_three_files() {
    for style in ["merge", "diff3", "zdiff3"] {
        let dir = project();
        let git = Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .status();
        assert!(git.expect("start git").success());
        fs::create_dir_all(dir.join("home")).expect("make a folder");
        let config = format!("[merge]\n\tconflictStyle = {style}\n");
        fs::write(dir.join("home/.gitconfig"), config).expect("write");
        let new = read(&home(&dir, "graph.yaml"));
        let base = swap(&new, TIMES, TIMES_BEFORE);
        let mine = swap(&new, TIMES, TIMES_OWN);
        sheets(&dir, &base, &mine);
        let o = cu(&dir, &UPDATE);
        assert!(o.status.success(), "{}", err(&o));
        let text = out(&o);
        let other = |l: &&str| !l.starts_with("Sheet change:");
        let shown: Vec<&str> = text.lines().filter(other).collect();
        let want = [
            "Merged .codeumbrella/graph.yaml",
            ONE_REPLACED,
            "1 change of yours is replaced, in the step show_github_checks:",
            "  Yours:   limit=3600 first=60 quiet=30",
            "  Now:     limit=3600 first=300 quiet=120",
            LINE_IN_USE,
            NOTHING,
            LAST,
        ];
        assert_eq!(shown, want, "{style}");
        assert_eq!(read(&home(&dir, "graph.yaml")), new);
        assert_eq!(read(&home(&dir, "graph.yaml.before")), mine);
        assert_eq!(read(&home(&dir, "defaults/graph.yaml")), new);
    }
}

/// The default of before has no line of the three in a step.
#[test]
fn the_default_sheet_keeps_the_settings_of_the_person() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let gone = ["provider:", "model:", "effort:"];
    let stays = |l: &&str| !gone.iter().any(|g| l.trim_start().starts_with(g));
    let base: String = new.split_inclusive('\n').filter(stays).collect();
    assert_ne!(base, new, "the default sheet has no such lines");
    let mine = swap(&base, "\n  plan:\n", "\n  plan:\n    model: haiku\n");
    let mine = format!("{mine}{STE}");
    sheets(&dir, &base, &mine);
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let mut want = value(&new);
    want["steps"]["plan"]["model"] = Value::from("haiku");
    want["ste"] = value("[a, b]");
    let sheet = value(&read(&home(&dir, "graph.yaml")));
    assert!(sheet == want, "the sheet has a different value");
    assert!(!home(&dir, "graph.yaml.before").exists());
}

#[test]
fn a_setting_stays_with_no_before_file() {
    let line = "    model: sonnet\n";
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let own = new.replacen(line, "    model: haiku\n", 1);
    assert_ne!(own, new, "no line {line:?}");
    // First with the same default, and then with a new one.
    for start in ["", "# a dead line\n"] {
        let base = format!("{start}{new}");
        sheets(&dir, &base, &format!("{start}{own}"));
        let o = cu(&dir, &UPDATE);
        assert!(o.status.success(), "{}", err(&o));
        prints(&o, KEPT);
        assert_eq!(read(&home(&dir, "graph.yaml")), own);
        assert!(!home(&dir, "graph.yaml.before").exists());
    }
}

#[test]
fn a_bad_result_changes_no_file_and_a_next_update_tries_again() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    let line = "role: no_such_page, provider: claude, model: m, effort: low";
    let mine = format!("{base}  extra: {{{line}}}\n");
    sheets(&dir, &base, &mine);
    // An update that goes on also writes these files.
    put(&dir, "roles/builder.md", "a page of before\n");
    put(&dir, "defaults/roles/builder.md", "a page of before\n");
    fs::remove_file(home(&dir, "roles/user.md")).expect("remove");
    fs::remove_file(home(&dir, "set-version")).expect("remove");
    let o = refused(&dir);
    // The full line, so it does not tell the person to run this command.
    let cause = "Cause: step extra: there is no rules page for the role no_such_page.";
    prints(&o, cause);
    prints(&o, REPAIR);
    put(&dir, "graph.yaml", &base);
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
    assert_eq!(read(&home(&dir, "defaults/graph.yaml")), new);
    assert!(home(&dir, "roles/user.md").is_file());
}

/// The person wrote the line `inspector` on two lines, with a new value.
#[test]
fn a_changed_map_on_two_lines_changes_no_file() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, "max_dollars: 200", "max_dollars: 100");
    let own = swap(&new, "max_dollars: 200", "max_dollars: 900");
    let mine = swap(&own, " max_dollars: 900", "\n  max_dollars: 900");
    sheets(&dir, &base, &mine);
    let o = refused(&dir);
    let above = new.lines().take_while(|l| !l.starts_with("inspector:"));
    let line = above.count() + 1;
    let cause = format!("Cause: {}", wrapped("inspector", line));
    let text = out(&o);
    let shown: Vec<&str> = text.lines().collect();
    assert_eq!(shown, [NOT_CHANGED, cause.as_str(), REPAIR]);
    // The person writes the map on one line.
    put(&dir, "graph.yaml", &own);
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    prints(&o, &changed("1 of them, in the line inspector"));
    assert_eq!(read(&home(&dir, "graph.yaml")), own);
}

/// The person removed the step `recall`. The new default changed the line
/// `next` of a different step, and that line names `recall`.
#[test]
fn a_new_next_line_to_a_removed_step_stops_the_update() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, "next: recall", "next: before");
    let own = swap(&new, "next: recall", "next: plan");
    let (first, rest) = own.split_once("\n  recall:\n").expect("recall");
    let (_, last) = rest.split_once("\n  plan:\n").expect("plan");
    sheets(&dir, &base, &format!("{first}\n  plan:\n{last}"));
    let o = refused(&dir);
    let text = out(&o);
    let cause = text.split_once("Cause: ").expect("Cause:").1;
    let want = "there is no step with the name recall";
    assert!(cause.contains(want), "{text}");
    prints(&o, REPAIR);
    // The person puts the step back.
    put(&dir, "graph.yaml", &own);
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
}

#[test]
fn a_refused_update_adds_nothing_to_the_list_of_projects() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let list = dir.join("config/codeumbrella/projects");
    // A bad sheet, a run at work, and a run at a step that is not there.
    let rows = [
        ("x", "Done", "approval"),
        (new.as_str(), "Running", "approval"),
        (new.as_str(), "Waiting", "ask"),
    ];
    for (sheet, status, step) in rows {
        put(&dir, "graph.yaml", sheet);
        put_run(&dir, "run-1", status, step);
        let o = update_out_of_temp(&dir);
        assert_eq!(o.status.code(), Some(1), "{status}: {}", err(&o));
        prints(&o, NOT_CHANGED);
        assert!(!list.exists(), "{status}: the list has the project");
    }
    put_run(&dir, "run-1", "Done", "approval");
    let o = update_out_of_temp(&dir);
    assert!(o.status.success(), "{}", err(&o));
    assert!(list.is_file(), "no list: {}", err(&o));
}

#[test]
fn the_cause_names_each_missing_line() {
    let mine = r"start: a
inspector: {role: inspector, tool: codex, max_starts: 3, max_dollars: 2}
steps:
  a: {role: planner, tool: codex, model: opus, effort: low, next: b}
  b: {role: builder, model: opus, next: c}
  c: {role: builder, provider: codex, model: m, effort: low}
";
    let dir = project();
    put(&dir, "graph.yaml", mine);
    let o = refused(&dir);
    prints(&o, "step a: write `provider:`, not `tool:`");
    prints(&o, "step b: add `provider:`, `effort:`");
    prints(&o, "the inspector line: write `provider:`, not `tool:`");
    prints(&o, "the inspector line: add `model:`, `effort:`");
    prints(&o, REPAIR);
}

/// The full line, so it does not tell the person to run this command.
#[test]
fn the_cause_names_the_missing_page_of_the_inspector() {
    let mine = r"start: a
inspector: {role: no_such_page, provider: codex, model: m, effort: low, max_starts: 3, max_dollars: 2}
steps:
  a: {role: builder, provider: codex, model: m, effort: low}
";
    let dir = project();
    put(&dir, "graph.yaml", mine);
    let o = refused(&dir);
    let cause = "there is no rules page for the role no_such_page.";
    prints(&o, &format!("Cause: the inspector line: {cause}"));
    prints(&o, REPAIR);
}

#[test]
fn a_sheet_that_the_update_cannot_read_stays() {
    let gemini = "start: a\nsteps:\n  a: {role: builder, provider: gemini}\n";
    let bad: [(&[u8], &str); 4] = [
        (b"\xFF\n", "UTF-8"),
        (b"\xFF\x00\n", "UTF-8"),
        (b"x", ""),
        (gemini.as_bytes(), "gemini"),
    ];
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    // First with the same default, and then with a new one. A new default can
    // change the steps of the last sheet, so that sheet comes only first.
    for (copy, count) in [(new, 4), (base, 3)] {
        put(&dir, "defaults/graph.yaml", &copy);
        for &(sheet, want) in &bad[..count] {
            fs::write(home(&dir, "graph.yaml"), sheet).expect("write");
            let o = refused(&dir);
            let text = out(&o);
            let cause = text.split_once("Cause: ").expect("Cause:").1;
            assert!(cause.contains(want), "no {want:?} in:\n{text}");
            prints(&o, REPAIR);
        }
    }
}

#[test]
fn a_copy_that_the_update_cannot_read_stops_the_update() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let own = format!("{new}{STE}");
    put(&dir, "graph.yaml", &own);
    let copy = home(&dir, "defaults/graph.yaml");
    let stops = |want: &str| {
        let o = refused(&dir);
        let text = out(&o);
        let cause = text.split_once("Cause: ").expect("Cause:").1;
        for word in ["defaults/graph.yaml", want] {
            assert!(cause.contains(word), "no {word:?} in:\n{text}");
        }
        prints(&o, REPAIR);
    };
    fs::write(&copy, b"\xFF\n").expect("write a file");
    stops("UTF-8");
    // A folder at the name of the copy gives an error of the computer.
    fs::remove_file(&copy).expect("remove the copy");
    fs::create_dir(&copy).expect("make a folder");
    fs::write(copy.join("keep"), "x").expect("write a file");
    stops("directory");
    fs::remove_dir_all(&copy).expect("remove the folder");
    put(&dir, "defaults/graph.yaml", &new);
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), own);
}

#[test]
fn a_run_at_work_stops_the_update_before_each_change() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    sheets(&dir, &base, &format!("{base}{STE}"));
    put_run(&dir, "run-1", "Running", "approval");
    put_run(&dir, "run-2", "Done", "approval");
    let o = refused(&dir);
    prints(&o, "Cause: these runs are at work: run-1");
    for line in [AFTER_RUNS, DEAD_RUN, STARTS_OFF] {
        prints(&o, line);
    }
    // A new run folder has no notebook in its first moments.
    fs::create_dir(home(&dir, "runs/run-3")).expect("make a run folder");
    let o = refused(&dir);
    prints(&o, "Cause: these runs are at work: run-1, run-3");
    // A project with no copies gets the same refusal.
    let copies = home(&dir, "defaults");
    let moved = dir.join("moved");
    fs::rename(&copies, &moved).expect("move the copies");
    refused(&dir);
    fs::rename(&moved, &copies).expect("move the copies back");
    // The new sheet has the step of the stopped run, so that run gets no line.
    put_run(&dir, "run-1", "Stopped", "approval");
    put_run(&dir, "run-3", "Done", "approval");
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    assert!(!out(&o).contains("run-1"), "{}", out(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), format!("{new}{STE}"));
}

/// The default has the step of the first run. Only the person has the step of
/// the second run.
#[test]
fn a_run_that_waits_goes_on_with_the_new_sheet() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    sheets(&dir, &base, &format!("{base}{ASK}"));
    put_run(&dir, "run-1", "Waiting", "approval");
    put_run(&dir, "run-2", "Waiting", "ask");
    let ids = ["run-1", "run-2"];
    let books = || ids.map(|id| read(&home(&dir, "runs").join(id).join("state.json")));
    let before = books();
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    for id in ids {
        prints(&o, &format!("{id} goes on with the new sheet."));
    }
    assert_eq!(out(&o).lines().next_back(), Some(LAST));
    assert_eq!(read(&home(&dir, "graph.yaml")), format!("{new}{ASK}"));
    assert_eq!(books(), before);
}

/// The new default does not have the step `ask` of the default of before.
#[test]
fn a_run_that_waits_at_a_removed_step_stops_the_update() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = format!("{new}{ASK}");
    sheets(&dir, &base, &format!("{STE}{base}"));
    put_run(&dir, "run-1", "Waiting", "ask");
    put_run(&dir, "run-2", "Waiting", "approval");
    let o = refused(&dir);
    let gone = "at the step ask, and the new sheet does not have this step.";
    let cause = format!("Cause: run-1 waits {gone} Answer this run or stop it.");
    for line in [cause.as_str(), AFTER_RUNS, DEAD_RUN, STARTS_OFF] {
        prints(&o, line);
    }
    assert!(!out(&o).contains("run-2"), "{}", out(&o));
    // A stopped run does not stop the update.
    put_run(&dir, "run-1", "Stopped", "ask");
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let error = "So `codeumbrella resume run-1` gives an error.";
    prints(&o, &format!("run-1 stopped {gone} {error}"));
    assert_eq!(read(&home(&dir, "graph.yaml")), format!("{STE}{new}"));
}

/// Such a notebook names no step, so the new sheet has nothing to miss.
#[test]
fn a_run_with_no_step_in_its_notebook_does_not_stop_the_update() {
    let dir = project();
    for (id, status) in [("run-1", "Waiting"), ("run-2", "Stopped")] {
        put_run(&dir, id, status, "approval");
        let book = format!("runs/{id}/state.json");
        let text = read(&home(&dir, &book));
        put(&dir, &book, &swap(&text, "\"approval\"", "null"));
    }
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    prints(&o, "run-1 goes on with the new sheet.");
    assert!(!out(&o).contains("run-2"), "{}", out(&o));
}

#[test]
fn a_run_with_a_notebook_that_nobody_can_read_stops_the_update() {
    let dir = project();
    put_run(&dir, "run-1", "Done", "approval");
    put(&dir, "runs/run-1/state.json", "{}");
    let o = refused(&dir);
    let cause = "Cause: the notebook of run-1 is not readable.";
    let work = "Move its folder out of .codeumbrella/runs/.";
    prints(&o, &format!("{cause} {work}"));
    prints(&o, AFTER_RUNS);
}

/// The name of a step has a code for a red text.
#[test]
fn a_printed_line_has_no_control_character() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let name = "  \"odd\\e[31m\"";
    let codes = |o: &Output| {
        let text = out(o);
        let code = |c: &char| c.is_control() && *c != '\n';
        text.chars().filter(code).count()
    };
    // The cause has more than one line, and each line end stays.
    let bad = format!("{new}{name}: {{role: planner, model: m}}\n");
    put(&dir, "graph.yaml", &bad);
    let o = refused(&dir);
    prints(&o, "step odd [31m: add `provider:`, `effort:`");
    assert_eq!(codes(&o), 0, "{:?}", out(&o));
    let good = format!("{new}{name}: {{type: command, run: [[echo, a]]}}\n");
    put(&dir, "graph.yaml", &good);
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    prints(&o, &format!("{OWN} odd [31m"));
    assert_eq!(codes(&o), 0, "{:?}", out(&o));
}

/// The simulated git prints a full sheet and then gives an error. So code
/// that does not look at the end of git gives a good result.
#[test]
fn an_error_of_git_changes_no_file() {
    let cat = "#!/bin/sh\n/bin/cat .codeumbrella/graph.yaml";
    for end in ["exit 128", "exit 255", "kill -9 $$"] {
        let dir = project();
        let new = read(&home(&dir, "graph.yaml"));
        let base = swap(&new, TIMES, TIMES_BEFORE);
        sheets(&dir, &base, &format!("{base}{STE}"));
        let (bin, tmp) = (dir.join("bin"), dir.join("tmp"));
        fs::create_dir(&bin).expect("make a folder");
        fs::create_dir(&tmp).expect("make a folder");
        common::put_tool(&bin, "git", &format!("{cat}\n{end}\n"));
        let before = tree(&dir);
        let o = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
            .args(UPDATE)
            .current_dir(&dir)
            .env("PATH", &bin)
            .env("TMPDIR", &tmp)
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("HOME", dir.join("home"))
            .output()
            .expect("start codeumbrella");
        assert!(!o.status.success(), "{end}: {}", out(&o));
        assert!(tree(&dir) == before, "{end}: a file changed");
        let text = err(&o);
        assert!(text.contains("git"), "{end}: {text}");
        assert!(text.contains("graph.yaml"), "{end}: {text}");
        let count = fs::read_dir(&tmp).expect("read a folder").count();
        assert_eq!(count, 0, "{end}: the temp folder stays");
    }
}

/// A folder at the name of the `.before` file of a page stops that write. The
/// three files of the sheet come after each page.
#[test]
fn a_failed_write_of_a_page_changes_no_file_of_the_sheet() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    let mine = swap(&new, TIMES, TIMES_OWN);
    sheets(&dir, &base, &mine);
    put(&dir, "defaults/roles/builder.md", "a text of before\n");
    put(&dir, "roles/builder.md", "a text of the person\n");
    let block = home(&dir, "roles/builder.md.before");
    fs::create_dir(&block).expect("make a folder");
    fs::write(block.join("keep"), "x").expect("write a file");
    let o = cu(&dir, &UPDATE);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains("builder.md.before"), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), mine);
    assert_eq!(read(&home(&dir, "defaults/graph.yaml")), base);
    assert!(!home(&dir, "graph.yaml.before").exists());
}

/// A folder at the name of the `.before` file stops that write.
#[test]
fn a_failed_write_of_the_before_file_changes_no_file() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    sheets(&dir, &base, &swap(&new, TIMES, TIMES_OWN));
    let block = home(&dir, "graph.yaml.before");
    fs::create_dir(&block).expect("make a folder");
    fs::write(block.join("keep"), "x").expect("write a file");
    let before = tree(&dir);
    let o = cu(&dir, &UPDATE);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains("graph.yaml.before"), "{}", err(&o));
    assert!(tree(&dir) == before, "a file changed or stays");
}

/// The sheet is a link to a file in a folder with no write right. A write into
/// that file is possible there, but a new file and a rename are not.
#[test]
fn a_failed_write_of_the_sheet_leaves_the_sheet_and_the_copy() {
    let dir = project();
    let sheet = home(&dir, "graph.yaml");
    let new = read(&sheet);
    let mine = swap(&new, TIMES, TIMES_OWN);
    let base = swap(&new, TIMES, TIMES_BEFORE);
    put(&dir, "defaults/graph.yaml", &base);
    let folder = dir.join("shared");
    fs::create_dir(&folder).expect("make a folder");
    let shared = folder.join("graph.yaml");
    fs::write(&shared, &mine).expect("write a file");
    fs::remove_file(&sheet).expect("remove the sheet");
    symlink(&shared, &sheet).expect("make a link");
    // The old `.before` file has a second name. A write into it changes both.
    let before = home(&dir, "graph.yaml.before");
    let second = dir.join("second");
    fs::write(&second, "old\n").expect("write a file");
    fs::hard_link(&second, &before).expect("make a link");
    let mut want = tree(&dir);
    want.insert(before, mine.into_bytes());
    set_mode(&folder, 0o555);
    let o = cu(&dir, &UPDATE);
    set_mode(&folder, 0o755);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains("graph.yaml"), "{}", err(&o));
    assert!(tree(&dir) == want, "a different file changed or stays");
    assert_eq!(read(&second), "old\n");
    let count = fs::read_dir(&folder).expect("read a folder").count();
    assert_eq!(count, 1, "a new file stays");
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    assert!(sheet.is_symlink(), "the link is gone");
    assert_eq!(read(&shared), new);
    assert_eq!(read(&home(&dir, "defaults/graph.yaml")), new);
}

/// The folder of the copies has no write right, so the last write fails.
#[test]
fn a_failed_write_of_the_copy_leaves_a_full_sheet_and_the_copy_of_before() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    let mine = format!("{}{STE}", swap(&new, TIMES, TIMES_OWN));
    sheets(&dir, &base, &mine);
    let mut names: Vec<PathBuf> = tree(&dir).into_keys().collect();
    names.push(home(&dir, "graph.yaml.before"));
    names.sort();
    let copies = home(&dir, "defaults");
    set_mode(&copies, 0o555);
    let o = cu(&dir, &UPDATE);
    set_mode(&copies, 0o755);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains("defaults/graph.yaml"), "{}", err(&o));
    let want = format!("{new}{STE}");
    assert_eq!(read(&home(&dir, "graph.yaml")), want);
    assert_eq!(read(&home(&dir, "graph.yaml.before")), mine);
    assert_eq!(read(&home(&dir, "defaults/graph.yaml")), base);
    assert_eq!(tree(&dir).into_keys().collect::<Vec<_>>(), names);
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), want);
    assert_eq!(read(&home(&dir, "graph.yaml.before")), mine);
    assert_eq!(read(&home(&dir, "defaults/graph.yaml")), new);
}

/// The new sheet is in use after its own write. So the person sees the report
/// also if the write of the copy fails.
#[test]
fn the_report_comes_before_a_failed_write_of_the_copy() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    sheets(&dir, &base, &swap(&new, TIMES, TIMES_OWN));
    put_run(&dir, "run-1", "Waiting", "approval");
    let copies = home(&dir, "defaults");
    set_mode(&copies, 0o555);
    let o = cu(&dir, &UPDATE);
    set_mode(&copies, 0o755);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(err(&o).contains("defaults/graph.yaml"), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
    assert_eq!(read(&home(&dir, "defaults/graph.yaml")), base);
    let text = out(&o);
    let other = |l: &&str| !l.starts_with("Sheet change:");
    let shown: Vec<&str> = text.lines().filter(other).collect();
    // The update is not complete, so its last line does not come.
    let want = [
        "Merged .codeumbrella/graph.yaml",
        ONE_REPLACED,
        "1 change of yours is replaced, in the step show_github_checks:",
        "  Yours:   limit=3600 first=60 quiet=30",
        "  Now:     limit=3600 first=300 quiet=120",
        LINE_IN_USE,
        NOTHING,
        "run-1 goes on with the new sheet.",
        "A new check before its step does not run for it.",
    ];
    assert_eq!(shown, want);
}

/// The sheet is a link to a file in a folder with no write right. The new
/// sheet is not in use, so no line tells of it.
#[test]
fn a_failed_write_of_the_sheet_gives_no_report() {
    let dir = project();
    let sheet = home(&dir, "graph.yaml");
    let new = read(&sheet);
    let base = swap(&new, TIMES, TIMES_BEFORE);
    put(&dir, "defaults/graph.yaml", &base);
    let folder = dir.join("shared");
    fs::create_dir(&folder).expect("make a folder");
    let shared = folder.join("graph.yaml");
    fs::write(&shared, swap(&new, TIMES, TIMES_OWN)).expect("write a file");
    fs::remove_file(&sheet).expect("remove the sheet");
    symlink(&shared, &sheet).expect("make a link");
    set_mode(&folder, 0o555);
    let o = cu(&dir, &UPDATE);
    set_mode(&folder, 0o755);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert_eq!(out(&o), "");
}

#[test]
fn a_sheet_that_is_a_link_stays_a_link_and_keeps_its_mode() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    put(&dir, "defaults/graph.yaml", &base);
    let shared = dir.join("shared.yaml");
    fs::write(&shared, format!("{base}{STE}")).expect("write");
    set_mode(&shared, 0o600);
    let sheet = home(&dir, "graph.yaml");
    fs::remove_file(&sheet).expect("remove the sheet");
    symlink(&shared, &sheet).expect("make a link");
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    assert!(sheet.is_symlink(), "the link is gone");
    assert_eq!(read(&shared), format!("{new}{STE}"));
    let data = fs::metadata(&shared).expect("read the mode");
    assert_eq!(data.permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_role_page_that_this_update_adds_counts_in_the_check() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let base = swap(&new, TIMES, TIMES_BEFORE);
    sheets(&dir, &base, &format!("{base}{STE}"));
    for rel in ["roles/attacker.md", "defaults/roles/attacker.md"] {
        fs::remove_file(home(&dir, rel)).expect("remove a page");
    }
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), format!("{new}{STE}"));
    assert!(home(&dir, "roles/attacker.md").is_file());
}

#[test]
fn the_update_names_each_role_file_that_it_cannot_merge() {
    let dir = project();
    let files = ["roles/builder.md", "roles/builder.claude.json"];
    for rel in files {
        put(&dir, &format!("defaults/{rel}"), "a text of before\n");
        put(&dir, rel, "a text of the person\n");
    }
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    for rel in files {
        prints(&o, &format!("Kept as .before .codeumbrella/{rel}"));
        let kept = read(&home(&dir, &format!("{rel}.before")));
        assert_eq!(kept, "a text of the person\n");
    }
}

/// The new default removed the first line of the page. The person added a line
/// at its end.
#[test]
fn a_role_page_with_no_clash_keeps_the_changes_of_the_two_sides() {
    let dir = project();
    let page = home(&dir, "roles/builder.md");
    let new = read(&page);
    let base = format!("# An old line\n{new}");
    put(&dir, "defaults/roles/builder.md", &base);
    put(&dir, "roles/builder.md", &format!("{base}My line.\n"));
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    prints(&o, "Merged .codeumbrella/roles/builder.md");
    assert_eq!(read(&page), format!("{new}My line.\n"));
    assert_eq!(read(&home(&dir, "defaults/roles/builder.md")), new);
    assert!(!home(&dir, "roles/builder.md.before").exists());
}

#[test]
fn a_role_page_that_is_not_utf8_stays_as_the_before_file() {
    let dir = project();
    let page = home(&dir, "roles/builder.md");
    let new = read(&page);
    let base = format!("# An old line\n{new}");
    put(&dir, "defaults/roles/builder.md", &base);
    let mut mine = b"\xFF\n".to_vec();
    mine.extend_from_slice(base.as_bytes());
    fs::write(&page, &mine).expect("write a page");
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    prints(&o, "Kept as .before .codeumbrella/roles/builder.md");
    assert_eq!(read(&page), new);
    let kept = fs::read(home(&dir, "roles/builder.md.before"));
    assert!(kept.expect("read the page") == mine, "a byte changed");
}

#[test]
fn a_project_with_no_copies_gets_the_new_default_as_before() {
    let dir = project();
    let new = read(&home(&dir, "graph.yaml"));
    let mine = swap(&new, TIMES, TIMES_OWN);
    put(&dir, "graph.yaml", &mine);
    fs::remove_dir_all(home(&dir, "defaults")).expect("remove");
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", err(&o));
    prints(&o, "Kept as .before .codeumbrella/graph.yaml");
    let values = "The values of your project are in the `.before` file of the sheet.";
    prints(&o, values);
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
    assert_eq!(read(&home(&dir, "graph.yaml.before")), mine);
}
