//! Tests of the merge of one checked commit. A yes at `approval` is for the
//! commit in the file `pushed`. The steps of the default sheet run with
//! actual git folders and a simulated `gh`. No worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};
use std::{env, fs};

/// The run folder, from the project folder.
const RUN: &str = ".codeumbrella/runs/run-1";

/// The branch of the run.
const BRANCH: &str = "codeumbrella/run-1";

/// The full name of that branch on the server.
const HEADS: &str = "refs/heads/codeumbrella/run-1";

/// The name of that branch in a copy that fetched it.
const TRACK: &str = "refs/remotes/origin/codeumbrella/run-1";

/// The full name of the default branch on the server.
const MASTER: &str = "refs/heads/master";

/// The PR link of the simulated `gh`.
pub const LINK: &str = "https://github.com/o/r/pull/7";

/// The commit that the simulated GitHub makes for the merge.
pub const MERGE_COMMIT: &str = "c0dec0dec0dec0dec0dec0dec0dec0dec0dec0de";

/// The text of the paper `lessons`.
const LESSONS: &str = "Runs read to: run-1\n\n- A lesson. (25 December 2026)\n";

/// The file with the history of the project.
pub const HISTORY_FILE: &str = "docs/decisions.md";

/// The text of that file on the first master.
pub const HISTORY: &str = "# Decisions\n\n## D1. One\n\nThe first text.\n";

/// The entry that the run adds at the end of that file.
pub const RUN_ENTRY: &str = "\n## D2. The run\n\nA text of the run.\n";

/// One line of `AGENTS.md` and of `docs/rules/page.md`. On the first master,
/// each of the two files has it 100 times.
pub const RULES: &str = "A rule of the project.\n";

/// `check_tests` and the four parts of the fan `check`. The fan parts run at
/// the same time, and `check_tests` runs after them.
pub const PARTS: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

/// The steps of the default sheet that run their own commands here.
const REAL: [&str; 18] = [
    "copy_tests",
    "take_master",
    "look_for_outdated_test",
    "size_check",
    "no_locked_files",
    "push",
    "find_pr",
    "open_pr",
    "show_github_checks",
    "same_master",
    "join_master",
    "wait_for_joined_checks",
    "merge",
    "wait_for_merge",
    "save_lessons",
    "tidy_lessons",
    "queue_follow_ups",
    "clean_up",
];

/// The steps from a good `take_master` to the next PR question.
pub const AGAIN: [&str; 15] = [
    "take_master",
    "learn",
    "look_for_stops",
    "set_version",
    "write_pr",
    "size_check",
    "ste_check",
    "check",
    "run_tests",
    "no_locked_files",
    "push",
    "follow_up",
    "check_follow_ups",
    "find_pr",
    "show_github_checks",
];

/// Runs the words after `$2` in the folder `$1`. The simulated tools of the
/// folder `$2` come first on the `PATH`. They get the paths of the test from
/// the values with the start `CU_`.
const WRAP: &str = r#"cd "$1" && PATH="$2:$PATH" && export PATH &&
export CU_PROJECT="$1" CU_DATA="$2/../data" CU_SERVER="$2/../server.git" &&
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null &&
shift 2 && exec "$@""#;

/// Moves the branch of the run on the server, if the file `swap` is there.
const SWAP: &str = r#"[ ! -f "$2/swap" ] || {
git --git-dir="$1" update-ref refs/heads/codeumbrella/run-1 "$(cat "$2/swap")" &&
rm "$2/swap"; }"#;

/// The simulated `gh`. It keeps one PR in the files of the folder `CU_DATA`:
///
/// - `calls` has each call, `merges` has the commit of each good merge.
/// - `subjects` has the title that each good merge gives to its commit.
/// - `title` is the title of the PR on GitHub.
/// - `title-error` is the error text of each read that names the title.
/// - `base` is the branch that the PR goes into.
/// - `body` is the text of the PR, and `bodies` has each text of the PR.
/// - `gh-checks` is the answer of `pr checks`: a JSON list, `NONE` or
///   `ERROR`. With no such file, the PR has one good check.
/// - `refuse` is the error text of a merge.
/// - `late-error` is the error text of a merge that GitHub did.
/// - `refuse-edit` and `refuse-create` are the same for these two calls.
/// - `swap-merge` and `swap-open` move the branch in a merge or in a read.
/// - `left` is the count of reads that give `OPEN` after the merge.
/// - `at` is the time of the end of the PR, on the simulated clock.
/// - `end`, `end-head` and `end-base` are the last status, head and target.
/// - `no-commit` is the count of `MERGED` reads with no merge commit.
/// - `errors` is the count of reads that give an error after the merge.
/// - `empty` is the count of good reads with no output after the merge.
/// - `odd` is the count of reads that give a status with no meaning.
/// - `broken` is the error text of each read, before the merge too.
/// - `break-later` becomes `broken` when a merge gives an error.
/// - `head` is a head that is not the branch of the server.
///
/// A read gives only the fields that the command names. It makes
/// `too-soon` if a lesson or a task is there before the end. A list of open
/// PRs gives the PR of the run, if that PR is there and open.
///
/// With the file `queue`, the target branch has a merge queue. Then these
/// files count too. Each time is on the simulated clock.
///
/// - `enters` is the time when the PR goes into the queue after a merge.
/// - `leaves` is the time when it goes out. `fate` is `merge` or `remove`.
/// - `in-queue` is there while the PR is in the queue. It has the entry time.
/// - `reason` is the reason of the next removal. With no file, it is null.
/// - `events` has the number and the time of each removal.
/// - `reason-1` is the reason of the removal with the number 1.
/// - `no-event` stops the event of a removal.
/// - `lag` is the count of reads that give `OPEN` after a merge.
/// - `api-errors` and `api-empty` are counts for `gh api graphql`.
/// - `api-odd` is the count of its answers that have no PR.
/// - `second-errors`, `second-empty` and `second-odd` become `errors`,
///   `empty` and `odd` when a queue read shows that the PR is out.
/// - `api-head` is the head that only `gh api graphql` gives.
const GH: &str = r#"#!/bin/sh
d=$CU_DATA
s=$CU_SERVER
p=$CU_PROJECT/.codeumbrella
b=refs/heads/codeumbrella/run-1
link=https://github.com/o/r/pull/7
printf '%s\n' "$*" >> "$d/calls"
# A start of `cat` or `git` costs much more time than a `read` of the shell.
# `get` and `tip` set `v`, because each `$(...)` of a function is one more
# `process`.
get() {
  v=$2
  if [ -f "$d/$1" ]; then v=; read -r v < "$d/$1" || :; fi
}
tip() {
  v=
  if [ -f "$s/$b" ] && read -r v < "$s/$b"; then return; fi
  v=$(git --git-dir="$s" rev-parse --verify --quiet "$b")
}
move() {
  [ -f "$d/$1" ] || return 0
  git --git-dir="$s" update-ref "$b" "$(cat "$d/$1")"
  rm "$d/$1"
}
used() {
  get "$1" 0; n=$v
  [ "$n" -gt 0 ] || return 1
  echo $((n - 1)) > "$d/$1"
}
deny() {
  [ -f "$d/refuse-$1" ] || return 0
  cat "$d/refuse-$1" >&2
  exit 1
}
keep() {
  [ -n "$body" ] || return 0
  cat "$body" > "$d/body"
  cat "$body" >> "$d/bodies"
}
fail() {
  [ ! -f "$d/break-later" ] || mv "$d/break-later" "$d/broken"
  cat "$d/$1" >&2
  exit 1
}
tick() {
  get clock 0; now=$v
  get enters 0
  if [ -f "$d/waiting" ] && [ "$now" -ge "$v" ]; then
    rm "$d/waiting"
    echo "$now" > "$d/in-queue"
  fi
  [ -f "$d/in-queue" ] || return 0
  get leaves 60
  [ "$now" -ge "$v" ] || return 0
  rm "$d/in-queue"
  get fate merge
  if [ "$v" = merge ]; then echo MERGED > "$d/state"; fi
  [ ! -f "$d/no-event" ] || return 0
  touch "$d/events"
  count=1
  while read -r _; do count=$((count + 1)); done < "$d/events"
  echo "$count $now" >> "$d/events"
  if [ -f "$d/reason" ]; then cp "$d/reason" "$d/reason-$count"; fi
}
verb="$1 $2"
expr=.
fields=
match=
subject=
query=
given=
from=
body=
want=open
while [ $# -gt 0 ]; do
  case $1 in
    --jq | -q) expr=$2; shift ;;
    --jq=*) expr=${1#--jq=} ;;
    --json) fields=$2; shift ;;
    --json=*) fields=${1#--json=} ;;
    --head | -H) from=$2; shift ;;
    --head=*) from=${1#--head=} ;;
    --state | -s) want=$2; shift ;;
    --state=*) want=${1#--state=} ;;
    --match-head-commit) match=$2; shift ;;
    --match-head-commit=*) match=${1#--match-head-commit=} ;;
    --subject | -t) subject=$2; shift ;;
    --subject=*) subject=${1#--subject=} ;;
    --body-file) body=$2; shift ;;
    --body-file=*) body=${1#--body-file=} ;;
    -f | -F | --raw-field | --field)
      case $2 in
        query=*) query=${2#query=} ;;
        *) given="$given$2
" ;;
      esac
      shift
      ;;
  esac
  shift
done
tick
case $verb in
  "pr create") deny create; keep; touch "$d/pr"; echo "$link" ;;
  "pr edit") deny edit; keep; echo "$link" ;;
  "pr checks")
    answer='[{"name": "build", "bucket": "pass", "link": "https://github.com/o/r/actions/runs/1"}]'
    if [ -f "$d/gh-checks" ]; then answer=$(cat "$d/gh-checks"); fi
    case $answer in
      NONE) echo "no checks reported on the 'codeumbrella/run-1' branch" >&2; exit 1 ;;
      ERROR) echo "HTTP 502: Bad Gateway" >&2; exit 1 ;;
    esac
    printf '%s\n' "$answer" | jq -rc "$expr"
    ;;
  "pr list")
    if [ "$want" = merged ]; then
      if [ "$fields" = mergedAt,statusCheckRollup ]; then echo '[]' | jq -rc "$expr"; exit; fi
      if [ "$fields" != number ]; then echo "unknown fields" >&2; exit 1; fi
      echo '[{"number": 7}]' | jq -r "$expr"
      exit
    fi
    if [ "$want $from" != "open codeumbrella/run-1" ]; then
      echo "unknown list: $want $from" >&2
      exit 1
    fi
    if [ -f "$d/broken" ]; then cat "$d/broken" >&2; exit 1; fi
    there=false
    get state OPEN
    if [ -f "$d/pr" ] && [ "$v" = OPEN ]; then there=true; fi
    tip; get head "$v"; h=$v
    get base master
    jq -nrc --argjson t "$there" --arg h "$h" \
      --arg b "$v" --arg u "$link" --arg f "$fields" '
      [select($t) | {state: "OPEN", headRefOid: $h, number: 7, url: $u,
       headRefName: "codeumbrella/run-1", baseRefName: $b,
       isCrossRepository: false}
      | with_entries(select(.key as $k | $f | split(",") | index($k)))]
      | '"($expr)"
    ;;
  "pr merge")
    move swap-merge
    if [ -f "$d/refuse" ]; then fail refuse; fi
    tip
    if [ "$match" != "$v" ]; then
      echo "GraphQL: Head branch was modified (mergePullRequest)" >&2
      exit 1
    fi
    echo "$match" >> "$d/merges"
    printf '%s\n' "$subject" >> "$d/subjects"
    echo "$match" > "$d/asked"
    if [ -f "$d/queue" ]; then touch "$d/waiting"; fi
    if [ -f "$d/late-error" ]; then fail late-error; fi
    ;;
  "pr view")
    if [ ! -f "$d/pr" ]; then echo "no pull requests found" >&2; exit 1; fi
    if [ -f "$d/broken" ]; then cat "$d/broken" >&2; exit 1; fi
    case ,$fields, in
      *,title,*) if [ -f "$d/title-error" ]; then fail title-error; fi ;;
    esac
    get state OPEN; state=$v
    if [ "$state" = MERGED ] && used lag; then state=OPEN; fi
    if [ -f "$d/asked" ] && [ "$state" = OPEN ]; then
      echo view >> "$d/views"
      if [ -e "$p/lessons.md" ] || [ -e "$p/queue" ]; then touch "$d/too-soon"; fi
      if used errors; then echo "HTTP 502: Bad Gateway" >&2; exit 1; fi
      if used empty; then exit 0; fi
      move swap-open
      n=0
      while read -r _; do n=$((n + 1)); done < "$d/views"
      if [ "$n" -gt 2000 ]; then
        state=CLOSED
      elif used odd; then
        state=UNKNOWN
      elif [ -f "$d/queue" ]; then
        state=OPEN
      elif ! used left && get clock 0 && c=$v && get at 0 && [ "$c" -ge "$v" ]; then
        get end MERGED; state=$v
      fi
      case $state in
        MERGED | CLOSED) echo "$state" > "$d/state" ;;
      esac
    fi
    tip; get head "$v"; h=$v
    get base master; base=$v
    m=
    if [ "$state" = MERGED ]; then
      read -r asked < "$d/asked"
      get end-head "$asked"; h=$v
      get end-base "$base"; base=$v
      if ! used no-commit; then m=SQUASHED; fi
    fi
    get title "A title"; title=$v
    jq -nr --arg s "$state" --arg h "$h" --arg b "$base" \
      --arg u "$link" --arg m "$m" --arg f "$fields" \
      --arg t "$title" '
      {state: $s, headRefOid: $h, headRefName: "codeumbrella/run-1",
       baseRefName: $b, url: $u, number: 7, title: $t,
       mergeCommit: (if $m == "" then null else {oid: $m} end)}
      | with_entries(select(.key as $k | $f | split(",") | index($k)))
      | '"($expr)"
    ;;
  "api graphql")
    if [ -f "$d/broken" ]; then cat "$d/broken" >&2; exit 1; fi
    if used api-errors; then echo "HTTP 502: Bad Gateway" >&2; exit 1; fi
    if used api-empty; then exit 0; fi
    if used api-odd; then
      echo '{"data": {"resource": null}}' | jq -r "$expr"
      exit
    fi
    tip; get head "$v"
    get api-head "$v"; h=$v
    # The same question about the same files gets the kept answer, because a
    # start of `python3` is slow.
    asked="$h|$given|$query|$(cd "$d" && tail -n +1 state base queue in-queue events reason-* 2>&1)"
    if [ "$asked" != "$(cat "$d/api-asked" 2> /dev/null)" ]; then
      python3 -I -B "$d/graphql.py" "$d" "$h" "$query" "$given" > "$d/api-answer" 2> "$d/api-problem" || {
        cat "$d/api-problem" >&2
        exit 1
      }
      printf '%s\n' "$asked" > "$d/api-asked"
    fi
    if [ -f "$d/asked" ] && [ ! -f "$d/waiting" ] && [ ! -f "$d/in-queue" ]; then
      for kind in errors empty odd; do
        [ ! -f "$d/second-$kind" ] || mv "$d/second-$kind" "$d/$kind"
      done
    fi
    jq -r "$expr" "$d/api-answer"
    ;;
  *) echo "the simulated gh does not know: $verb" >&2; exit 1 ;;
esac
"#;

/// The simulated GraphQL server for `gh api graphql`. It reads the query and
/// gives only the fields that the query names. An unknown field is an error.
///
/// It knows only a read with `resource(url: ...)`. The commit in
/// `mergeQueueEntry` is a commit of the queue, not of the PR. The events of
/// `timelineItems` are there only with the item type of a removal.
const GRAPHQL: &str = r#"import os, re, sys
from datetime import datetime, timezone
import json

folder, head, query, words = sys.argv[1:5]
given = dict(w.split("=", 1) for w in words.splitlines() if w)
LINK = "https://github.com/o/r/pull/7"
KIND = "REMOVED_FROM_MERGE_QUEUE_EVENT"


def path(name):
    return os.path.join(folder, name)


def read(name, other):
    if not os.path.exists(path(name)):
        return other
    with open(path(name), encoding="utf-8") as file:
        text = file.read()
    return text[:-1] if text.endswith("\n") else text


def when(clock):
    moment = datetime.fromtimestamp(1800000000 + int(clock), timezone.utc)
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def removals(args):
    rows = []
    for line in read("events", "").splitlines():
        number, clock = line.split()
        rows.append({
            "__typename": "RemovedFromMergeQueueEvent",
            "id": "RE_" + number,
            "createdAt": when(clock),
            "reason": read("reason-" + number, None),
            "beforeCommit": {"oid": "e" * 40},
        })
    if KIND not in args.get("itemTypes", []):
        rows = []
    if "last" in args:
        rows = rows[-int(args["last"]):]
    else:
        rows = rows[:int(args["first"])]
    return {"nodes": rows}


entry = None
if os.path.exists(path("in-queue")):
    entry = {
        "id": "MQE_1",
        "state": "AWAITING_CHECKS",
        "enqueuedAt": when(read("in-queue", "0")),
        "headCommit": {"oid": "f" * 40},
    }

pr = {
    "__typename": "PullRequest",
    "id": "PR_7",
    "number": 7,
    "url": LINK,
    "state": read("state", "OPEN"),
    "headRefOid": head,
    "baseRefName": read("base", "master"),
    "isMergeQueueEnabled": os.path.exists(path("queue")),
    "isInMergeQueue": entry is not None,
    "mergeQueueEntry": entry,
    "timelineItems": removals,
}

root = {"resource": lambda args: pr if args["url"] == LINK else None}
tokens = re.findall(r'"[^"]*"|\.\.\.|\$?\w+|[^\s,\w]', query)


def value(token):
    if token.startswith("$"):
        return given[token[1:]]
    return token.strip('"')


def arguments(at):
    found = {}
    if tokens[at] != "(":
        return found, at
    at += 1
    while tokens[at] != ")":
        name = tokens[at]
        at += 2
        if tokens[at] == "[":
            end = tokens.index("]", at)
            found[name] = tokens[at + 1:end]
            at = end + 1
        else:
            found[name] = value(tokens[at])
            at += 1
    return found, at + 1


def fragment(at, full):
    kind = None
    if tokens[at] == "on":
        kind = tokens[at + 1]
        at += 2
    same = full is not None and kind in (None, full.get("__typename"))
    return select(at, full if same else None)


def select(at, full):
    out = {}
    at += 1
    while tokens[at] != "}":
        if tokens[at] == "...":
            part, at = fragment(at + 1, full)
            out.update(part)
            continue
        key = name = tokens[at]
        at += 1
        if tokens[at] == ":":
            name = tokens[at + 1]
            at += 2
        args, at = arguments(at)
        got = None
        if full is not None:
            if name not in full:
                sys.exit("gh: Field '" + name + "' does not exist")
            got = full[name]
            if callable(got):
                got = got(args)
        if tokens[at] == "{":
            if isinstance(got, list):
                rows = [select(at, one)[0] for one in got]
                at = select(at, None)[1]
                got = rows
            else:
                part, at = select(at, got)
                got = None if got is None else part
        elif isinstance(got, (dict, list)):
            sys.exit("gh: Field '" + name + "' must have selections")
        if full is not None:
            out[key] = got
    return out, at + 1


if tokens[0] not in ("query", "{"):
    sys.exit("the simulated GraphQL server only reads")
data = select(tokens.index("{"), root)[0]
print(json.dumps({"data": data}))
"#;

/// The simulated `sleep`. It only moves the simulated clock.
const SLEEP: &str = r#"#!/bin/sh
c=0
[ ! -f "$CU_DATA/clock" ] || read -r c < "$CU_DATA/clock"
echo $((c + ${1%s})) > "$CU_DATA/clock"
"#;

/// The simulated `date`. The seconds come from the simulated clock.
const DATE: &str = r#"#!/bin/sh
[ "$*" = "+%s" ] || exec /bin/date "$@"
c=0
[ ! -f "$CU_DATA/clock" ] || read -r c < "$CU_DATA/clock"
echo $((1800000000 + c))
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

/// Runs `git` in a folder with no settings of the computer. Gives its text.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Makes a commit with this file in a git folder. Gives the commit.
pub fn commit(dir: &Path, name: &str, body: &str) -> String {
    fs::write(dir.join(name), body).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "--quiet", "-m", name]);
    git(dir, &["rev-parse", "HEAD"])
}

/// The two parents of a merge commit in a folder.
pub fn parents(dir: &Path, sha: &str) -> Vec<String> {
    let line = git(dir, &["rev-list", "--parents", "-n", "1", sha]);
    line.split(' ').skip(1).map(str::to_owned).collect()
}

/// An answer of the simulated checker of `check_joined`.
pub enum Answer {
    /// A bad result with this summary.
    Problem(String),
    /// An error of the worker, with no result.
    NoResult,
}

/// The error of [`Answer::NoResult`].
pub const NO_RESULT: &str = "the worker used all its minutes";

/// What the simulated checker of `check_joined` saw.
pub struct Joined {
    /// The result before the step.
    pub before: String,
    /// The commit of the run branch on the server at that time.
    pub on_server: String,
    /// The commit in the file `tested` at that time.
    pub tested: String,
    /// Tells if the lock of the merge was there at that time.
    pub locked: bool,
}

/// The commit in the file `tested` of a run folder. Empty with no such file.
fn tested_in(run: &Path) -> String {
    let text = fs::read_to_string(run.join("tested"));
    text.unwrap_or_default().trim_end().to_owned()
}

/// A simulated worker. It writes its papers and gives a good result. The
/// step `build` makes one commit in the work copy.
#[derive(Default)]
struct Sim {
    calls: Mutex<Vec<String>>,
    server: PathBuf,
    /// The answers of `check_joined`, last one first. With none, it is good.
    answers: Mutex<Vec<Answer>>,
    /// The commits that master gets while `check_joined` works.
    masters: Mutex<Vec<String>>,
    joined: Mutex<Vec<Joined>>,
    /// The summary of a bad result of the next `fix_merge`.
    bad_fix: Mutex<Option<String>>,
}

impl Sim {
    /// The checker of the merged code.
    fn check_joined(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map_or_else(String::new, |o| o.summary.clone());
        let on_server = git(&self.server, &["rev-parse", HEADS]);
        let home = job.dir.ancestors().nth(2).unwrap();
        let seen = Joined {
            before,
            on_server,
            tested: tested_in(job.dir),
            locked: home.join("merge.lock").exists(),
        };
        self.joined.lock().unwrap().push(seen);
        let mut masters = self.masters.lock().unwrap();
        if !masters.is_empty() {
            let next = masters.remove(0);
            git(&self.server, &["update-ref", MASTER, &next]);
        }
        let answer = self.answers.lock().unwrap().pop();
        let (ok, summary) = match answer {
            Some(Answer::Problem(text)) => (false, text),
            Some(Answer::NoResult) => bail!(NO_RESULT),
            None => (true, "check_joined ran".to_owned()),
        };
        Ok(Outcome { ok, summary })
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.calls.lock().unwrap().push(job.step.to_owned());
        if job.step == "check_joined" {
            return self.check_joined(job);
        }
        if job.step == "fix_merge"
            && let Some(summary) = self.bad_fix.lock().unwrap().take()
        {
            return Ok(Outcome { ok: false, summary });
        }
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            match paper.as_str() {
                "pr" => {
                    fs::write(path.join("title.txt"), "A title\n")?;
                    fs::write(path.join("body.md"), "A text\n")?;
                }
                "lessons" => fs::write(path.join("lessons.md"), LESSONS)?,
                "follow_ups" => fs::write(path.join("1-task.txt"), "A task\n")?,
                _ => fs::write(path.join("file.md"), job.step)?,
            }
        }
        if job.step == "build" {
            let work = job.dir.join("work");
            let path = work.join(HISTORY_FILE);
            let text = fs::read_to_string(&path)? + RUN_ENTRY;
            fs::write(path, text)?;
            commit(&work, "built.txt", "built\n");
        }
        Ok(Outcome {
            ok: true,
            summary: format!("{} ran", job.step),
        })
    }
}

/// The count of the setups that made [`AT_APPROVAL`].
static FULL_SETUPS: AtomicU32 = AtomicU32::new(0);

/// The folder of a run at the PR question, and the steps of its worker.
static AT_APPROVAL: LazyLock<(common::Kept, Vec<String>)> = LazyLock::new(|| {
    FULL_SETUPS.fetch_add(1, Ordering::SeqCst);
    let mut flow = Flow::new();
    flow.go_to_approval();
    let calls = flow.sim.calls.lock().unwrap().clone();
    (common::Kept::read(&flow.base), calls)
});

/// A server copy, a project with that `origin`, a run and the simulated
/// tools. The sheet is the default sheet with the commands of `REAL`.
pub struct Flow {
    base: common::TempDir,
    /// The bare git folder that is the server.
    pub server: PathBuf,
    project: PathBuf,
    data: PathBuf,
    graph: Graph,
    sim: Sim,
    /// The run of the test.
    pub run: Run,
}

impl Flow {
    /// Makes the folders and the run. No step of the run ran.
    fn new() -> Self {
        let base = common::temp_folder("merge");
        let names = ["server.git", "project", "bin", "data"];
        let [server, project, bin, data] = names.map(|n| base.join(n));
        for dir in [&server, &project, &bin, &data] {
            fs::create_dir_all(dir).unwrap();
        }
        for (name, text) in [("gh", GH), ("sleep", SLEEP), ("date", DATE)] {
            let text = text.replace("SQUASHED", MERGE_COMMIT);
            common::put_tool(&bin, name, &text);
        }
        fs::write(data.join("graphql.py"), GRAPHQL).unwrap();
        let branch = "--initial-branch=master";
        git(&server, &["init", "--quiet", "--bare", branch]);
        git(&project, &["init", "--quiet", branch]);
        git(&project, &["config", "user.name", "t"]);
        git(&project, &["config", "user.email", "t@t"]);
        first_files(&project);
        commit(&project, "file", "one\n");
        let url = server.display().to_string();
        git(&project, &["remote", "add", "origin", &url]);
        git(&project, &["push", "--quiet", "origin", "master"]);
        let graph = common::default_sheet();
        let run = Run::start(project.join(RUN), "a task", &graph).unwrap();
        // The step `copy` clones the project folder into `work`.
        let work = run.dir.join("work");
        let to = work.display().to_string();
        git(&project, &["clone", "--quiet", "--no-hardlinks", ".", &to]);
        git(&work, &["config", "user.name", "t"]);
        git(&work, &["config", "user.email", "t@t"]);
        git(&work, &["checkout", "--quiet", "-b", BRANCH]);
        let flow = Self::with(base, run, Vec::new());
        flow.set_version("exit 0\n");
        flow
    }

    /// The `Flow` for the folders in `base`. The simulated worker did the
    /// steps `calls` before.
    fn with(base: common::TempDir, run: Run, calls: Vec<String>) -> Self {
        let names = ["server.git", "project", "data"];
        let [server, project, data] = names.map(|n| base.join(n));
        let sim = Sim {
            calls: Mutex::new(calls),
            server: server.clone(),
            ..Sim::default()
        };
        let mut flow = Self {
            base,
            server,
            project,
            data,
            graph: common::default_sheet(),
            sim,
            run,
        };
        flow.graph = flow.sheet();
        flow
    }

    /// The command of a step of the default sheet in the project folder,
    /// with no simulated tools.
    pub fn command(&self, name: &str) -> Command {
        let sheet = common::default_sheet();
        let step = sheet.step(name).unwrap();
        let [words] = &step.run[..] else {
            panic!("not one command: {:?}", step.run);
        };
        let own = |word: &String| word.replace("{run}", "run-1");
        let words: Vec<String> = words.iter().map(own).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]);
        command.current_dir(&self.project);
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        command
    }

    /// Gives the run a good correction of two texts, and a proof for it.
    pub fn add_a_correction(&self) {
        self.set_version("# two-texts\nexit 0\n");
        let head = git(&self.run.dir.join("work"), &["rev-parse", "HEAD"]);
        let record = self.run.dir.join("two-texts");
        fs::write(record, format!("{head}\n")).unwrap();
        let path = self.run.dir.join("log.jsonl");
        let proof = "Outdated test: file.md | one_try | CHANGELOG.md:1 | left: 2";
        let line = json!({"step": "fix_merge", "ok": false, "summary": proof});
        let log = fs::read_to_string(&path).unwrap();
        fs::write(path, format!("{log}{line}\n")).unwrap();
    }

    /// Writes the version script of the project.
    pub fn set_version(&self, text: &str) {
        fs::write(self.home().join("set-version"), text).unwrap();
    }

    /// The words of a command that runs in the project with the simulated
    /// tools.
    fn wrapped(&self, words: &[String]) -> Vec<String> {
        let project = self.project.display().to_string();
        let bin = self.base.join("bin").display().to_string();
        let mut all: Vec<String> = Vec::new();
        for word in ["sh", "-c", WRAP, "sh", &project, &bin] {
            all.push(word.to_owned());
        }
        all.extend_from_slice(words);
        all
    }

    /// The default sheet. The steps of `REAL` run their commands in the
    /// project. Each other command step does nothing. The step `merge` first
    /// moves the branch of the server, if a test wants that.
    fn sheet(&self) -> Graph {
        let mut graph = common::default_sheet();
        for (name, step) in &mut graph.steps {
            if REAL.contains(&name.as_str()) {
                for words in &mut step.run {
                    *words = self.wrapped(words);
                }
            } else if !step.run.is_empty() {
                step.run = vec![vec!["true".to_owned()]];
            }
        }
        let server = self.server.display().to_string();
        let data = self.data.display().to_string();
        let swap = ["sh", "-c", SWAP, "sh", &server, &data];
        let swap = swap.map(str::to_owned).to_vec();
        let merge = graph.steps.get_mut("merge").unwrap();
        merge.run.insert(0, swap);
        graph
    }

    /// Does steps until the run ends, stops or waits.
    pub fn go(&mut self) {
        self.run.go(&self.graph, &roles(), &self.sim).unwrap();
    }

    /// Says yes to the question of the run and goes on.
    pub fn yes(&mut self) {
        self.run.answer(true, "").unwrap();
        self.go();
    }

    /// Goes to the PR question. The branch is on the server at that time.
    fn go_to_approval(&mut self) {
        self.go();
        let at = self.run.state.at.as_deref();
        assert_eq!(at, Some("look_at_tests"), "{}", self.run.state.note);
        self.yes();
        self.waits_at_approval();
        // The clock of the next steps starts at 0.
        self.remove("clock");
    }

    /// A run that waits at the PR question. It is a copy of one shared run.
    pub fn at_approval() -> Self {
        let (kept, calls) = &*AT_APPROVAL;
        let base = common::temp_folder("merge");
        kept.write(&base);
        let run = Run::open(base.join("project").join(RUN)).unwrap();
        // The files of the copy have new times, so git reads them again.
        for name in ["work", "clean"] {
            git(&run.dir.join(name), &["status", "--porcelain"]);
        }
        Self::with(base, run, calls.clone())
    }

    /// How many times this `process` made the shared run of `at_approval`.
    pub fn full_setups() -> u32 {
        FULL_SETUPS.load(Ordering::SeqCst)
    }

    /// Checks that the run waits at the PR question.
    pub fn waits_at_approval(&self) {
        let state = &self.run.state;
        assert_eq!(state.status, Status::Waiting, "{}", state.note);
        assert_eq!(state.at.as_deref(), Some("approval"), "{}", state.note);
    }

    /// Checks that the run stopped at the step `name`.
    pub fn stopped_at(&self, name: &str) {
        let state = &self.run.state;
        assert_eq!(state.status, Status::Stopped, "{}", state.note);
        assert_eq!(state.at.as_deref(), Some(name), "{}", state.note);
    }

    /// Does one step and no step after it. Gives `true` for a good result.
    pub fn alone(&mut self, name: &str) -> bool {
        let mut graph = self.graph.clone();
        let step = graph.steps.get_mut(name).unwrap();
        step.next = None;
        step.on_bad = None;
        self.run.state.at = Some(name.to_owned());
        self.run.state.tries.clear();
        self.run.go(&graph, &roles(), &self.sim).unwrap();
        self.run.state.status == Status::Done
    }

    /// Writes a file of the simulated `gh`.
    pub fn put(&self, name: &str, text: &str) {
        fs::write(self.data.join(name), format!("{text}\n")).unwrap();
    }

    /// Removes a file of the simulated `gh`.
    pub fn remove(&self, name: &str) {
        fs::remove_file(self.data.join(name)).unwrap();
    }

    /// The text of a file of the simulated `gh`. Empty with no such file.
    pub fn data(&self, name: &str) -> String {
        fs::read_to_string(self.data.join(name)).unwrap_or_default()
    }

    /// Writes one more simulated tool. Gives its path.
    pub fn tool(&self, name: &str, text: &str) -> PathBuf {
        common::put_tool(&self.base.join("bin"), name, text)
    }

    /// The folder `.codeumbrella` of the project.
    pub fn home(&self) -> PathBuf {
        self.project.join(".codeumbrella")
    }

    /// The text of the record of the merge, if the file is there.
    pub fn record(&self) -> Option<String> {
        fs::read_to_string(self.run.dir.join("merged")).ok()
    }

    /// The commit in the file `pushed` of the run folder.
    pub fn pushed(&self) -> String {
        let read = fs::read_to_string(self.run.dir.join("pushed"));
        let text = read.unwrap_or_else(|e| panic!("cannot read pushed: {e}"));
        text.trim_end().to_owned()
    }

    /// The commit in the file `tested` of the run folder, if it is there.
    pub fn tested(&self) -> String {
        tested_in(&self.run.dir)
    }

    /// The commit of the run branch on the server.
    pub fn tip(&self) -> String {
        git(&self.server, &["rev-parse", HEADS])
    }

    /// The commits that the simulated `gh` merged.
    pub fn merges(&self) -> Vec<String> {
        self.data("merges").lines().map(str::to_owned).collect()
    }

    /// How many times a step started `gh pr merge`.
    pub fn merge_calls(&self) -> usize {
        let calls = self.data("calls");
        calls.lines().filter(|l| l.starts_with("pr merge")).count()
    }

    /// The error text of the stop note, with no text of the command.
    pub fn error(&self) -> String {
        let note = &self.run.state.note;
        let end = note.find("\nThe command `").unwrap_or(note.len());
        note[..end].to_owned()
    }

    /// The steps after the last answer at `approval`, with their results.
    pub fn after_yes(&self) -> Vec<(String, bool)> {
        let log = fs::read_to_string(self.run.dir.join("log.jsonl")).unwrap();
        let mut found = Vec::new();
        for line in log.lines() {
            let value: Value = serde_json::from_str(line).unwrap();
            let step = value["step"].as_str().unwrap().to_owned();
            if step == "approval" {
                found.clear();
            } else if !PARTS.contains(&step.as_str()) {
                found.push((step, value["ok"].as_bool().unwrap()));
            }
        }
        found
    }

    /// The log line that comes right after the last line of a step.
    fn after_step(&self, name: &str) -> Option<(String, bool)> {
        let all = self.after_yes();
        let at = all.iter().rposition(|(s, _)| s == name)?;
        all.get(at + 1).cloned()
    }

    /// Makes a commit of a different person on top of the run branch. The
    /// server gets it, but its branch does not move. Gives the commit.
    pub fn stranger(&self, name: &str, text: &str) -> String {
        let other = self.base.join("other");
        let from = self.server.display().to_string();
        let to = other.display().to_string();
        let words = ["clone", "--quiet", "--branch", BRANCH, &from, &to];
        git(&self.project, &words);
        let made = commit(&other, name, text);
        let words = ["push", "--quiet", "origin", "HEAD:refs/keep/next"];
        git(&other, &words);
        made
    }

    /// Moves the run branch of the server to a commit.
    pub fn move_branch(&self, sha: &str) {
        git(&self.server, &["update-ref", HEADS, sha]);
    }

    /// A new clone of master of the server, in its own folder.
    fn master_copy(&self) -> PathBuf {
        let mut paths = (0..).map(|n| self.base.join(format!("master-{n}")));
        let path = paths.find(|p| !p.exists()).unwrap();
        let from = self.server.display().to_string();
        let to = path.display().to_string();
        git(&self.project, &["clone", "--quiet", &from, &to]);
        path
    }

    /// A different run merges this file into master. Gives the commit.
    pub fn new_master(&self, name: &str, text: &str) -> String {
        let copy = self.master_copy();
        let made = commit(&copy, name, text);
        let to = format!("HEAD:{MASTER}");
        git(&copy, &["push", "--quiet", "origin", &to]);
        made
    }

    /// Master gets one more commit in each of the next calls of
    /// `check_joined`. Each commit has one new file with that name.
    pub fn later_masters(&self, names: &[&str]) -> Vec<String> {
        let copy = self.master_copy();
        let mut made = Vec::new();
        for name in names {
            made.push(commit(&copy, name, "later\n"));
            let to = format!("HEAD:refs/keep/{name}");
            git(&copy, &["push", "--quiet", "origin", &to]);
        }
        self.sim.masters.lock().unwrap().clone_from(&made);
        made
    }

    /// The next `fix_merge` gives a bad result with this summary.
    pub fn fail_fix_merge(&self, summary: &str) {
        *self.sim.bad_fix.lock().unwrap() = Some(summary.to_owned());
    }

    /// The next call of `check_joined` gives this answer.
    pub fn answer_joined(&self, answer: Answer) {
        self.sim.answers.lock().unwrap().push(answer);
    }

    /// Takes what each call of `check_joined` saw, in sequence.
    pub fn joined(&self) -> Vec<Joined> {
        self.sim.joined.lock().unwrap().drain(..).collect()
    }

    /// Checks that the project got no lesson and no follow-up task.
    pub fn wrote_nothing(&self) {
        for name in ["lessons.md", "queue"] {
            let path = self.project.join(".codeumbrella").join(name);
            assert!(!path.exists(), "{} is there", path.display());
        }
    }

    /// Checks that the run ended with the lesson and one follow-up task,
    /// and that the two came after the merge.
    pub fn done_with_lessons(&self) {
        let state = &self.run.state;
        assert_eq!(state.status, Status::Done, "{}", state.note);
        let home = self.project.join(".codeumbrella");
        let lessons = fs::read_to_string(home.join("lessons.md")).unwrap();
        assert_eq!(lessons, LESSONS);
        assert_eq!(fs::read_dir(home.join("queue")).unwrap().count(), 1);
        let soon = self.data.join("too-soon").exists();
        assert!(!soon, "a lesson or a task was there before the merge");
    }

    /// How many times the worker did the step.
    pub fn count(&self, step: &str) -> usize {
        let calls = self.sim.calls.lock().unwrap();
        calls.iter().filter(|c| *c == step).count()
    }

    /// Checks a run that came back to the PR question with a new commit.
    /// `first` is the commit of the yes, and `other` is the new commit.
    fn came_back(&self, first: &str, other: &str) {
        self.waits_at_approval();
        assert_eq!(self.merges(), Vec::<String>::new());
        self.wrote_nothing();
        for part in PARTS {
            assert_eq!(self.count(part), 2, "{part}");
        }
        let new = self.pushed();
        assert_eq!(self.tip(), new);
        // A merge commit with the two commits. So the push is a plain push.
        assert_eq!(parents(&self.server, &new), [first, other]);
        self.note_shows(&new);
    }

    /// Checks the last two lines of the note: the commit, then the link.
    pub fn note_shows(&self, sha: &str) {
        let note = &self.run.state.note;
        let mut lines = note.trim_end().lines().rev();
        assert_eq!(lines.next(), Some(LINK), "{note}");
        let line = lines.next().unwrap_or_default();
        assert!(line.contains(sha), "no {sha} before the link: {note}");
    }
}

/// Writes the history and the `.gitattributes` of this project into a new
/// project. Before the work, the second file is empty. The new project also
/// has an `AGENTS.md` and a page in `docs/rules/`. The two are not near their
/// limits.
fn first_files(project: &Path) {
    fs::create_dir_all(project.join("docs/rules")).unwrap();
    for name in ["AGENTS.md", "docs/rules/page.md"] {
        fs::write(project.join(name), RULES.repeat(100)).unwrap();
    }
    fs::write(project.join(HISTORY_FILE), HISTORY).unwrap();
    let rules = fs::read(root().join(".gitattributes")).unwrap_or_default();
    fs::write(project.join(".gitattributes"), rules).unwrap();
}

/// The log lines of a list of steps with a good result.
pub fn good(names: &[&str]) -> Vec<(String, bool)> {
    names.iter().map(|n| ((*n).to_owned(), true)).collect()
}

/// One log line: a step and its result.
pub fn pair(name: &str, ok: bool) -> (String, bool) {
    (name.to_owned(), ok)
}

/// The path of today after a bad `same_master` and a bad `join_master`.
fn path_of_today() -> Vec<(String, bool)> {
    let mut path = vec![pair("same_master", false), pair("join_master", false)];
    path.extend(good(&AGAIN));
    path
}

#[test]
fn a_usual_run_merges_the_pushed_commit_and_then_writes_the_lessons() {
    let mut flow = Flow::at_approval();
    let sha = flow.pushed();
    let hex = sha.chars().all(|c| c.is_ascii_hexdigit());
    assert!(hex && sha.len() >= 40, "not a full SHA: {sha}");
    assert_eq!(flow.tip(), sha);
    flow.wrote_nothing();
    flow.yes();
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [sha]);
    let want = [
        "same_master",
        "merge",
        "wait_for_merge",
        "save_lessons",
        "tidy_lessons",
        "queue_follow_ups",
        "clean_up",
    ];
    assert_eq!(flow.after_yes(), good(&want));
    // After the merge, the run only reads the PR.
    let calls = flow.data("calls");
    let (_, later) = calls.split_once("pr merge").expect("no merge");
    let after: Vec<&str> = later.lines().skip(1).collect();
    assert_eq!(after.len(), 1, "{calls}");
    assert!(after[0].starts_with("pr view"), "{calls}");
}

#[test]
fn the_note_at_the_pr_question_shows_the_commit_before_the_link() {
    let mut flow = Flow::at_approval();
    // The first time, `open_pr` prints it.
    let opened = flow.after_step("find_pr");
    assert_eq!(opened, Some(pair("open_pr", true)));
    flow.note_shows(&flow.pushed());
    // The PR is there at this time, so `find_pr` prints it.
    assert!(flow.alone("find_pr"), "{}", flow.run.state.note);
    let last = flow.run.state.last.clone().unwrap().summary;
    let want = [flow.pushed(), LINK.to_owned()];
    let lines: Vec<&str> = last.lines().collect();
    assert_eq!(lines.len(), 2, "{last}");
    assert!(lines[0].contains(&want[0]), "{last}");
    assert_eq!(lines[1], want[1], "{last}");
}

#[test]
fn push_writes_the_commit_of_the_clean_copy_and_not_of_the_work_copy() {
    let mut flow = Flow::at_approval();
    let sha = flow.pushed();
    let work = flow.run.dir.join("work");
    let new = commit(&work, "later.txt", "x\n");
    assert_ne!(new, sha);
    fs::remove_file(flow.run.dir.join("pushed")).unwrap();
    assert!(flow.alone("push"), "{}", flow.run.state.note);
    assert_eq!(flow.pushed(), sha);
    assert_eq!(flow.tip(), sha);
}

#[test]
fn a_new_commit_after_the_push_gets_all_checks_and_a_new_question() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    let other = flow.stranger("stranger.txt", "x\n");
    flow.move_branch(&other);
    flow.yes();
    let path = path_of_today();
    assert_eq!(flow.after_yes(), path, "{}", flow.run.state.note);
    assert_eq!(flow.merge_calls(), 0);
    flow.came_back(&first, &other);
    // The second yes is for the new commit.
    let new = flow.pushed();
    flow.yes();
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [new]);
}

#[test]
fn a_project_that_fetches_only_master_also_sees_the_new_commit() {
    let mut flow = Flow::new();
    let only = "+refs/heads/master:refs/remotes/origin/master";
    git(&flow.project, &["config", "remote.origin.fetch", only]);
    flow.go_to_approval();
    let first = flow.pushed();
    let other = flow.stranger("stranger.txt", "x\n");
    flow.move_branch(&other);
    flow.yes();
    flow.came_back(&first, &other);
    // With no more change, the same project gets to the merge.
    let new = flow.pushed();
    flow.yes();
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [new]);
}

/// The branch moves after a good `same_master`. The file `name` tells the
/// moment of the move.
fn moves_after_same_master(name: &str) {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    let other = flow.stranger("stranger.txt", "x\n");
    flow.put(name, &other);
    flow.yes();
    let mut path = vec![pair("same_master", true), pair("merge", false)];
    path.extend(path_of_today());
    assert_eq!(flow.after_yes(), path, "{}", flow.run.state.note);
    flow.came_back(&first, &other);
}

#[test]
fn a_change_between_same_master_and_merge_goes_to_same_master() {
    moves_after_same_master("swap");
}

#[test]
fn a_change_at_the_moment_of_the_merge_goes_to_same_master() {
    moves_after_same_master("swap-merge");
}

/// GitHub can give a head that is not the commit of the branch. Then
/// `same_master` is good and `merge` is bad each time.
#[test]
fn the_steps_same_master_and_merge_make_no_circle_with_no_end() {
    let mut flow = Flow::at_approval();
    flow.put("head", &"0".repeat(40));
    flow.yes();
    flow.stopped_at("same_master");
    let mut path = Vec::new();
    for _ in 0..3 {
        path.push(pair("same_master", true));
        path.push(pair("merge", false));
    }
    assert_eq!(flow.after_yes(), path);
    let note = &flow.run.state.note;
    assert!(note.contains("maximum of 3 tries"), "{note}");
    assert_eq!(flow.merges(), Vec::<String>::new());
    flow.wrote_nothing();
}

#[test]
fn an_error_of_the_merge_with_the_same_head_stops_the_run() {
    let mut flow = Flow::at_approval();
    let text = "X Pull request o/r#7: the base branch policy prohibits the merge";
    flow.put("refuse", text);
    flow.yes();
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.starts_with("Step merge: Error:"), "{error}");
    assert!(error.contains(text), "{error}");
    let path = [pair("same_master", true), pair("merge", false)];
    assert_eq!(flow.after_yes(), path);
    assert_eq!(flow.merges(), Vec::<String>::new());
    flow.wrote_nothing();
    // The cause is gone, so the next try of the same step merges.
    flow.remove("refuse");
    flow.go();
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [flow.pushed()]);
}

#[test]
fn a_pr_into_a_different_branch_does_not_merge() {
    let mut flow = Flow::at_approval();
    flow.put("base", "release");
    flow.yes();
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.starts_with("Step merge: Error:"), "{error}");
    assert!(error.contains("release"), "{error}");
    assert!(error.contains("master"), "{error}");
    assert_eq!(flow.merge_calls(), 0);
    flow.wrote_nothing();
}

#[test]
fn a_run_with_no_file_pushed_does_not_merge() {
    let mut flow = Flow::at_approval();
    fs::remove_file(flow.run.dir.join("pushed")).unwrap();
    flow.yes();
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.starts_with("Step merge: Error:"), "{error}");
    assert!(error.contains("pushed"), "{error}");
    assert!(error.contains("Look at the PR"), "{error}");
    assert_eq!(flow.merge_calls(), 0);
    flow.wrote_nothing();
}

/// The step `merge` starts with a file `pushed` that a stop or a person
/// broke. A result that goes to `same_master` is not a stop at `merge`.
#[test]
fn a_file_pushed_that_is_not_one_full_sha_does_not_merge() {
    let mut flow = Flow::at_approval();
    let sha = flow.pushed();
    let texts = [
        String::new(),
        "\n".to_owned(),
        format!("{}\n", &sha[..12]),
        format!("{BRANCH}\n"),
        format!("{}\n", "z".repeat(40)),
        format!("{sha}\n{sha}\n"),
    ];
    for text in texts {
        fs::write(flow.run.dir.join("pushed"), &text).unwrap();
        flow.run.state.at = Some("merge".to_owned());
        flow.go();
        flow.stopped_at("merge");
        let error = flow.error();
        let stop = error.starts_with("Step merge: Error:");
        assert!(stop, "{text:?}: {error}");
        assert!(error.contains("pushed"), "{text:?}: {error}");
        assert_eq!(flow.merge_calls(), 0, "{text:?}");
    }
    flow.wrote_nothing();
}

#[test]
fn an_error_of_the_read_before_the_merge_stops_the_run() {
    let mut flow = Flow::at_approval();
    flow.put("broken", "HTTP 502: Bad Gateway");
    flow.yes();
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.starts_with("Step merge: Error:"), "{error}");
    let path = [pair("same_master", true), pair("merge", false)];
    assert_eq!(flow.after_yes(), path);
    assert_eq!(flow.merge_calls(), 0);
    flow.wrote_nothing();
    // GitHub answers again, so the next try of the same step merges.
    flow.remove("broken");
    flow.go();
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [flow.pushed()]);
}

/// The step cannot know the head after the merge gave an error. That is not
/// a changed head.
#[test]
fn an_error_of_the_read_after_a_bad_merge_stops_the_run() {
    let mut flow = Flow::at_approval();
    flow.put("refuse", "the merge has an error");
    flow.put("break-later", "HTTP 502: Bad Gateway");
    flow.yes();
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.starts_with("Step merge: Error:"), "{error}");
    let path = [pair("same_master", true), pair("merge", false)];
    assert_eq!(flow.after_yes(), path);
    assert_eq!(flow.merge_calls(), 1);
    assert_eq!(flow.merges(), Vec::<String>::new());
    flow.wrote_nothing();
}

// ---------------------------------------------------------------------
// The title of the merge commit
// ---------------------------------------------------------------------

/// A person changed the title on GitHub, so it is not the title of the paper
/// `pr`.
#[test]
fn the_merge_gets_the_title_of_the_pr_and_its_number() {
    let mut flow = Flow::at_approval();
    flow.put("title", "Add a test for the limits");
    flow.yes();
    flow.done_with_lessons();
    let want = "Add a test for the limits (#7)\n";
    assert_eq!(flow.data("subjects"), want);
    assert_eq!(flow.merges(), [flow.pushed()]);
}

/// The step runs no part of the title and changes no character of it.
#[test]
fn the_title_of_the_pr_is_data() {
    let titles = [
        "Use \"one\" and 'two' $(touch ran) `touch ran`",
        "Keep a \\n b \\\\ c, 5%s,  $HOME * | d; touch ran",
        "--admin é (#3)",
    ];
    for title in titles {
        let mut flow = Flow::at_approval();
        flow.put("title", title);
        flow.yes();
        flow.done_with_lessons();
        let want = format!("{title} (#7)\n");
        assert_eq!(flow.data("subjects"), want);
        assert_eq!(flow.merges(), [flow.pushed()], "{title}");
        let ran = flow.home().with_file_name("ran");
        assert!(!ran.exists(), "the step ran a part of: {title}");
    }
}

#[test]
fn an_empty_title_merges_nothing() {
    for title in ["", "  "] {
        let mut flow = Flow::at_approval();
        flow.put("title", title);
        flow.yes();
        flow.stopped_at("merge");
        let error = flow.error();
        let stop = error.starts_with("Step merge: Error:");
        assert!(stop, "{title:?}: {error}");
        assert!(error.contains("title"), "{title:?}: {error}");
        assert_eq!(flow.merge_calls(), 0, "{title:?}");
        flow.wrote_nothing();
        // A person wrote a title on GitHub, so the next try merges.
        flow.put("title", "A new title");
        flow.go();
        flow.done_with_lessons();
        assert_eq!(flow.data("subjects"), "A new title (#7)\n");
    }
}

#[test]
fn a_title_that_gh_cannot_read_merges_nothing() {
    let mut flow = Flow::at_approval();
    let text = "HTTP 502: no title";
    flow.put("title-error", text);
    flow.yes();
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.starts_with("Step merge: Error:"), "{error}");
    assert!(error.contains(text), "{error}");
    assert_eq!(flow.merge_calls(), 0);
    flow.wrote_nothing();
    flow.remove("title-error");
    flow.go();
    flow.done_with_lessons();
    assert_eq!(flow.data("subjects"), "A title (#7)\n");
}

/// The file `merge-queue` tells that the run starts a merge. With no title,
/// the step starts none, so it writes no such file.
#[test]
fn an_empty_title_puts_no_pr_into_the_merge_queue() {
    let mut flow = Flow::at_approval();
    flow.put("queue", "on");
    flow.put("title", "");
    flow.yes();
    flow.stopped_at("merge");
    assert!(flow.error().contains("title"), "{}", flow.error());
    assert_eq!(flow.merge_calls(), 0);
    let fact = flow.run.dir.join("merge-queue");
    assert!(!fact.exists(), "the step wrote {}", fact.display());
    flow.put("title", "A new title");
    flow.go();
    flow.done_with_lessons();
    assert_eq!(flow.data("subjects"), "A new title (#7)\n");
}

/// GitHub merged the PR, or a person put it into the queue. The step then
/// starts no merge, so it uses no title.
#[test]
fn an_empty_title_does_not_stop_a_run_that_starts_no_merge() {
    for name in ["state", "queue"] {
        let mut flow = Flow::at_approval();
        flow.put("title", "");
        flow.put("asked", &flow.pushed());
        if name == "state" {
            flow.put("state", "MERGED");
        } else {
            flow.put("queue", "on");
            flow.put("in-queue", "0");
        }
        flow.yes();
        flow.done_with_lessons();
        assert_eq!(flow.merge_calls(), 0, "{name}");
    }
}

/// The queue removed the PR after this run started its merge. The step then
/// starts no second merge, so it uses no title.
#[test]
fn an_empty_title_does_not_stop_a_run_after_a_removal_from_the_queue() {
    let mut flow = Flow::at_approval();
    flow.put("queue", "on");
    flow.put("fate", "remove");
    flow.put("leaves", "90");
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    assert_eq!(flow.merge_calls(), 1);
    // The PR is out of the queue at this time.
    flow.put("clock", "100");
    flow.put("title", "");
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    assert_eq!(flow.merge_calls(), 1);
}

/// The step checks the commit of the PR first. So the run goes to
/// `same_master` and does not stop for the title.
#[test]
fn a_changed_head_comes_before_an_empty_title() {
    let mut flow = Flow::at_approval();
    let other = "0".repeat(40);
    flow.put("head", &other);
    flow.put("title", "");
    assert!(!flow.alone("merge"), "a good result");
    let error = flow.error();
    assert!(error.contains(&other), "{error}");
    assert!(!error.contains("title"), "{error}");
    assert_eq!(flow.merge_calls(), 0);
}

/// The clean copy has the ref of the branch from the push. The fetch must
/// remove that ref.
#[test]
fn a_run_branch_that_is_not_on_the_server_does_not_merge() {
    let mut flow = Flow::at_approval();
    let sha = flow.pushed();
    let clean = flow.run.dir.join("clean");
    assert_eq!(git(&clean, &["rev-parse", TRACK]), sha);
    git(&flow.server, &["update-ref", "-d", HEADS]);
    flow.yes();
    // `take_master` is good with no such branch.
    let path = path_of_today();
    assert_eq!(flow.after_yes(), path, "{}", flow.run.state.note);
    flow.waits_at_approval();
    assert_eq!(flow.merge_calls(), 0);
    flow.wrote_nothing();
    // The error names the branch.
    git(&flow.server, &["update-ref", "-d", HEADS]);
    assert!(!flow.alone("same_master"), "a good result");
    let error = flow.error();
    assert!(error.contains(BRANCH), "{error}");
}

/// Tells if a word of a command names `gh`, also in `$(gh pr view)`.
fn names_gh(word: &str) -> bool {
    let in_name = |c: char| c.is_ascii_alphanumeric() || "-_./".contains(c);
    word.split(|c| !in_name(c)).any(|part| part == "gh")
}

#[test]
fn each_command_that_names_gh_reads_the_clean_copy() {
    let git_dir = "GIT_DIR=.codeumbrella/runs/{run}/clean/.git";
    let mut found = Vec::new();
    for (name, step) in &common::default_sheet().steps {
        for words in &step.run {
            if words.iter().any(|w| names_gh(w)) {
                assert_eq!(words[..2], ["env", git_dir], "{name}: {words:?}");
                found.push(name.clone());
            }
        }
    }
    found.dedup();
    let want = [
        "check_goal_pr",
        "find_pr",
        "merge",
        "merge_goal",
        "open_goal_pr",
        "open_pr",
        "show_github_checks",
        "tidy_lessons",
        "wait_for_goal",
        "wait_for_joined_checks",
        "wait_for_merge",
    ];
    assert_eq!(found, want);
}

#[test]
fn with_no_file_pushed_the_pr_steps_print_a_line_and_the_link() {
    let mut flow = Flow::at_approval();
    fs::remove_file(flow.run.dir.join("pushed")).unwrap();
    for name in ["find_pr", "open_pr"] {
        assert!(flow.alone(name), "{name}: {}", flow.run.state.note);
        let last = flow.run.state.last.clone().unwrap().summary;
        let lines: Vec<&str> = last.lines().collect();
        assert_eq!(lines.len(), 2, "{name}: {last}");
        assert!(lines[0].starts_with("No SHA:"), "{name}: {last}");
        assert_eq!(lines[1], LINK, "{name}: {last}");
    }
}

/// The two steps print the commit and then run `gh`. The print must not hide
/// an error of `gh pr edit` or `gh pr create`.
#[test]
fn an_error_of_gh_in_the_pr_steps_is_a_bad_result() {
    let mut flow = Flow::at_approval();
    let text = "HTTP 502: Bad Gateway";
    flow.put("refuse-edit", text);
    flow.put("refuse-create", text);
    for name in ["find_pr", "open_pr"] {
        assert!(!flow.alone(name), "{name}: a good result");
        let error = flow.error();
        assert!(error.contains(text), "{name}: {error}");
    }
    // The result is the same with no file `pushed`.
    fs::remove_file(flow.run.dir.join("pushed")).unwrap();
    for name in ["find_pr", "open_pr"] {
        assert!(!flow.alone(name), "{name}: a good result");
        let error = flow.error();
        assert!(error.contains(text), "{name}: {error}");
    }
}

#[test]
fn an_error_of_gh_pr_create_gives_no_pr_question() {
    let mut flow = Flow::new();
    let text = "HTTP 502: Bad Gateway";
    flow.put("refuse-create", text);
    flow.go();
    flow.yes();
    flow.stopped_at("open_pr");
    let error = flow.error();
    assert!(error.contains(text), "{error}");
}

/// The builder of `fix_merge` gets the open merge, and the error names the
/// branch and the file. That branch is in the work copy.
#[test]
fn two_changes_to_one_line_of_the_run_branch_go_to_fix_merge() {
    let mut flow = Flow::at_approval();
    let other = flow.stranger("built.txt", "theirs\n");
    flow.move_branch(&other);
    let work = flow.run.dir.join("work");
    let mine = commit(&work, "built.txt", "mine\n");
    assert!(!flow.alone("take_master"), "a good result");
    let error = flow.error();
    assert!(error.contains(TRACK), "{error}");
    assert!(error.contains("built.txt"), "{error}");
    assert_eq!(git(&work, &["rev-parse", "MERGE_HEAD"]), other);
    assert_eq!(git(&work, &["rev-parse", "HEAD"]), mine);
    let status = git(&work, &["status", "--porcelain"]);
    assert_eq!(status, "UU built.txt");
    assert_eq!(git(&work, &["rev-parse", TRACK]), other);
}

#[test]
fn a_run_branch_with_no_new_commit_gets_no_merge_commit() {
    let mut flow = Flow::at_approval();
    let work = flow.run.dir.join("work");
    let before = git(&work, &["rev-parse", "HEAD"]);
    assert_eq!(before, flow.pushed());
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    assert_eq!(git(&work, &["rev-parse", "HEAD"]), before);
    // The step gets the branch from GitHub into the work copy.
    assert_eq!(git(&work, &["rev-parse", TRACK]), before);
}
