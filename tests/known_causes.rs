//! Tests of the known causes of a stop: the chat page and the documents.
//! They only read files. No worker and no network.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::PathBuf;

const SKILL: &str = "skills/codeumbrella/SKILL.md";

const OTHER_STOPS: &str =
    "Each other stop goes to the person. Run `resume` only after a yes of the person.";

fn text(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    let read = fs::read_to_string(path);
    read.unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

/// The text of the sub-part `### Known causes` in the part of the stop rules.
fn known_causes() -> String {
    let page = text(SKILL);
    let part = page.split_once("\n## A stop with a rule\n");
    let (_, part) = part.expect("SKILL.md: no part A stop with a rule");
    let part = part.split("\n## ").next().unwrap_or_default();
    let sub = part.split_once("\n### Known causes\n");
    let (_, sub) = sub.expect("SKILL.md: no sub-part Known causes");
    sub.to_owned()
}

fn chat_page_has(wanted: &[&str]) {
    let part = known_causes();
    for want in wanted {
        assert!(part.contains(want), "SKILL.md: not there: {want}");
    }
}

#[test]
fn the_chat_page_resumes_with_no_question_for_a_known_cause() {
    chat_page_has(&[
        "For a known cause only, start `codeumbrella resume <run id>` with no question to the person.",
        "The line of the stopped run that says to wait for a yes does not count for a known cause.",
        "Read the full note in `state.json` of the run folder, because the status cuts a long note.",
    ]);
    let page = text(SKILL);
    assert!(page.contains(OTHER_STOPS), "SKILL.md: {OTHER_STOPS}");
}

#[test]
fn the_chat_page_has_the_list_of_known_causes() {
    chat_page_has(&[
        "Network: the note has `claude reported an error:` and also `Can't reach the API server` or `ENOTFOUND`.",
        "A note with `gave a bad result` is not the network cause.",
        "Merge: the note starts with `Step merge gave a bad result:` and has `the base branch policy prohibits the merge`.",
        "For the merge cause, a GitHub check also had no result at the stop.",
        r#"Run `gh pr checks "codeumbrella/<run id>" --json name,bucket,completedAt` to see the checks."#,
        "A check had no result if its `bucket` is `pending`.",
        "It also had no result if its `completedAt` is after the start of the step `merge`.",
        "The line of `merge` in `log.jsonl` gives that start: `time` minus `seconds`.",
        "With no such check, the stop goes to the person.",
    ]);
}

#[test]
fn the_chat_page_waits_before_the_resume() {
    chat_page_has(&[
        "Run `curl` and `gh` with no sandbox, because they use the network.",
        "For the network cause, run `curl -sS -o /dev/null --max-time 10 https://api.anthropic.com` each minute.",
        "Wait until that call ends with no error, which shows that the server gave an answer.",
        r#"For the merge cause, run `gh pr checks "codeumbrella/<run id>" --watch` until the GitHub checks end."#,
        "Then read the checks again with `--json`.",
        "A check is good only with the `bucket` `pass` or `skipping`.",
        "If a check is bad, the stop goes to the person.",
        "If `gh` cannot show the checks, the stop goes to the person.",
    ]);
}

#[test]
fn the_chat_page_has_the_one_time_rule() {
    chat_page_has(&[
        "For a known cause, the chat starts `resume` one time for each stop.",
        "Before the `resume` of a known cause, read `log.jsonl` of the run.",
        "A second stop of the same step with the same cause goes to the person.",
        "The last line of `log.jsonl` is this stop.",
        "In `log.jsonl`, a `summary` does not have the words `Step merge gave a bad result:`.",
        "There, the merge cause is a `summary` with `the base branch policy prohibits the merge`.",
        "There, the network cause is a `summary` with `claude reported an error:` and one network text.",
        r#"An earlier line shows a second stop if it has this `step`, `"ok":false` and the same cause."#,
    ]);
}

#[test]
fn the_chat_page_tells_the_person_each_resume() {
    chat_page_has(&[
        "Tell the person each such `resume` in one line, at the next question.",
        "The line gives the run id, the step and the cause.",
        "If no question comes, tell that line when the run is `Done` or `Stopped`.",
    ]);
}

#[test]
fn each_sentence_that_starts_a_resume_names_a_known_cause() {
    let page = text(SKILL);
    let mut count = 0;
    for sentence in page.lines().flat_map(|l| l.split(". ")) {
        let low = sentence.to_lowercase();
        let starts = low.contains("starts `resume`")
            || low.contains("start `resume`")
            || low.contains("start `codeumbrella resume");
        if starts {
            count += 1;
            assert!(low.contains("known cause"), "{SKILL}: {sentence}");
        }
    }
    assert!(count > 0, "{SKILL}: no sentence starts a resume");
}
