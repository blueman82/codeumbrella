//! Tests of the newest merged PR of the project. Comments on earlier merged
//! PRs must not hide it, because its checks are the checks of the project.
//! The clock, `sleep` and `gh` are simulated. No worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::merge_checks::{base, merged, ready, stopped};
use crate::merge_head::Flow;

use serde_json::{Value, json};
use std::fs;

/// A simulated `gh` in front of the one of `ready`, which is `gh-before`. It
/// gives the merged PRs of the file `prs`. It knows `--limit`, and in
/// `--search` the words `sort:updated-desc`, `merged:>` and `merged:>=`.
///
/// A file `bad><time>` or `bad>=<time>` changes only the list with that sign
/// and that merge time. The list then gives the text of the file. The text
/// `ERROR` gives an error.
const GH: &str = r#"#!/bin/sh
case "$*" in
  "pr list "*statusCheckRollup*) ;;
  *) exec "$0-before" "$@" ;;
esac
case "$*" in
  *"--state merged"*"--base master"*) ;;
  *) echo "unknown list: $*" >&2; exit 1 ;;
esac
order=.createdAt
limit=30
after=
while [ $# -gt 0 ]; do
  case $1 in
    --search | -S)
      case $2 in *sort:updated-desc*) order=.updatedAt ;; esac
      case $2 in *merged:*) after=${2#*merged:}; after=${after%% *} ;; esac
      shift
      ;;
    --limit | -L) limit=$2; shift ;;
  esac
  shift
done
case $after in
  "") keep=true ;;
  ">="*) keep=".mergedAt >= \"${after#??}\"" ;;
  ">"*) keep=".mergedAt > \"${after#?}\"" ;;
  *) echo "unknown merge time: $after" >&2; exit 1 ;;
esac
bad=$CU_DATA/bad$after
if [ -n "$after" ] && [ -f "$bad" ]; then
  text=$(cat "$bad")
  [ "$text" != ERROR ] || { echo "HTTP 502: Bad Gateway" >&2; exit 1; }
  printf '%s\n' "$text"
  exit 0
fi
filter="map(select($keep)) | sort_by($order) | reverse | .[:$limit]"
jq -c "$filter" "$CU_DATA/prs"
"#;

/// A time on this day of December.
fn day(n: u32) -> String {
    format!("2026-12-{n:02}T08:00:00Z")
}

/// A PR that merged and changed last on these days of December. It has these
/// checks of `ci`.
fn pr(joined: u32, last: u32, names: &[&str]) -> Value {
    let row = |name: &&str| json!({"name": name, "workflowName": "ci"});
    let rows: Vec<Value> = names.iter().map(row).collect();
    json!({"createdAt": day(joined), "mergedAt": day(joined),
           "updatedAt": day(last), "statusCheckRollup": rows})
}

/// Six PRs merged on the days 10 to 15. Each one got a comment after the
/// last merge. That merge is on day 20, and it added the check `fresh`.
fn with_comments() -> Vec<Value> {
    let earlier = (10..16).map(|n| pr(n, n + 11, &["lint"]));
    let mut prs: Vec<Value> = earlier.collect();
    prs.push(pr(20, 20, &["lint", "fresh"]));
    prs
}

/// Five PRs with a new comment, five with an earlier comment, and then the
/// last two merges. The newest merge in the first two lists is not the last.
fn with_many_comments() -> Vec<Value> {
    let newest = (1..6).map(|n| pr(n, n + 24, &["lint"]));
    let next = (6..11).map(|n| pr(n, n + 14, &["lint"]));
    let mut prs: Vec<Value> = newest.chain(next).collect();
    prs.push(pr(11, 11, &["lint"]));
    prs.push(pr(12, 12, &["lint", "fresh"]));
    prs
}

/// Two PRs merged last, in the same second of day 20. One added `fresh` and
/// changed last on the day `fresh`. The other one changed on the day `other`.
/// Six earlier PRs got a comment on the days 22 to 27.
fn with_two_last_merges(fresh: u32, other: u32) -> Vec<Value> {
    let earlier = (10..16).map(|n| pr(n, n + 12, &["lint"]));
    let mut prs: Vec<Value> = earlier.collect();
    prs.push(pr(20, other, &["lint"]));
    prs.push(pr(20, fresh, &["lint", "fresh"]));
    prs
}

/// A good check, as `gh pr checks` gives it.
fn good(name: &str, workflow: &str) -> Value {
    let link = "https://github.com/o/r/actions/runs/1";
    json!({"name": name, "bucket": "pass", "link": link,
           "workflow": workflow})
}

/// Writes a JSON list as a file of the simulated `gh`.
fn put(flow: &Flow, name: &str, rows: &[Value]) {
    flow.put(name, &serde_json::to_string(rows).unwrap());
}

/// The checks of this PR are `build` and each one of `names`.
fn checks(flow: &Flow, names: &[&str]) {
    let mut rows = vec![good("build", "")];
    rows.extend(names.iter().map(|name| good(name, "ci")));
    put(flow, "now-checks", &rows);
}

/// A run at the PR question, in a project with these merged PRs.
fn project(prs: &[Value]) -> Flow {
    let flow = ready();
    let bin = base(&flow).join("bin");
    for (from, to) in [("gh", "gh-before"), ("gh-flow", "gh-before-flow")] {
        let text = fs::read_to_string(bin.join(from)).unwrap();
        flow.tool(to, &text);
    }
    flow.tool("gh", GH);
    put(&flow, "prs", prs);
    flow
}

/// With two merges in one second, each one can be the first in its list. The
/// first list has only the other one, the two, or none of them.
#[test]
fn comments_on_earlier_merged_prs_do_not_hide_the_last_merge() {
    let lists = [
        ("one list", with_comments()),
        ("two lists", with_many_comments()),
        ("one second, only the other", with_two_last_merges(20, 28)),
        ("one second, the two", with_two_last_merges(29, 28)),
        ("one second, none", with_two_last_merges(21, 20)),
    ];
    for (kind, prs) in lists {
        let mut flow = project(&prs);
        checks(&flow, &["lint"]);
        flow.yes();
        let error = stopped(&flow);
        assert!(error.contains("fresh"), "{kind}: {error}");
        assert!(!error.contains("lint"), "{kind}: {error}");
        checks(&flow, &["lint", "fresh"]);
        flow.go();
        merged(&flow);
    }
}

/// The last merge removed the check `gone`, which the earlier PRs have. After
/// the comments, the first list gives `gone`, so its check stays necessary.
/// This test is good before the work too. It is a guard of today.
#[test]
fn a_check_that_only_the_first_list_gives_stops_the_merge() {
    let earlier = (10..16).map(|n| pr(n, n + 11, &["lint", "gone"]));
    let mut prs: Vec<Value> = earlier.collect();
    prs.push(pr(20, 20, &["lint"]));
    let mut flow = project(&prs);
    checks(&flow, &["lint"]);
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains("gone"), "{error}");
    assert!(!error.contains("lint"), "{error}");
    checks(&flow, &["lint", "gone"]);
    flow.go();
    merged(&flow);
}

/// Only one list after the first one is bad, and each other list is good. The
/// step cannot know the last merge then, so nothing merges. After a repair of
/// `gh`, the next try merges.
#[test]
fn a_bad_answer_for_a_later_merge_stops_the_merge() {
    for (prs, sign, last, bad) in [
        (with_comments(), ">", 15, "ERROR"),
        (with_comments(), ">", 15, ""),
        (with_comments(), ">", 15, r#"[{"mergedAt":"#),
        (with_comments(), ">", 15, "{}"),
        (with_many_comments(), ">", 10, "ERROR"),
        (with_comments(), ">=", 20, "ERROR"),
        (with_comments(), ">=", 20, ""),
    ] {
        let mut flow = project(&prs);
        checks(&flow, &["lint", "fresh"]);
        let file = format!("bad{sign}{}", day(last));
        flow.put(&file, bad);
        flow.yes();
        let error = stopped(&flow);
        assert!(error.contains("error of gh"), "{file} {bad:?}: {error}");
        flow.remove(&file);
        flow.go();
        merged(&flow);
    }
}
