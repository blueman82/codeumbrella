//! Tests of the notes of the checkers for the person, in the question of
//! Hollis at `approval`. No worker, no AI and no network.
//!
//! The last tests are also about the tests question, where only a check of an
//! attack counts.
//!
//! With no `python3`, a test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

/// The start of each script: a project `shop` in a new home folder. `run`
/// writes a run that waits at `approval`, with good checks and a link.
const START: &str = r"
import json, os, sys, time
from unittest import mock
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
shop, at = home + '/shop', '2025-12-01T11:10:00Z'
pr = 'Checks: 1 good, 0 bad.\nCommit: abc123\nhttps://github.com/a/b/pull/1'

def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as f:
        f.write(text)

def did(step, text, ok=True):
    return dict(step=step, ok=ok, time=at, seconds=1, summary=text)

def run(n, *log):
    d = f'{shop}/.codeumbrella/runs/run-{n}/'
    write(d + 'papers/spec/spec.md', '# Spec\n')
    state = dict(task='Make it', status='Waiting', at='approval')
    write(d + 'state.json', json.dumps(dict(state, since=at, note=pr)))
    saved = dict(commit='abc123', missing=[])
    saved['checks'] = [dict(name='test', result='good')]
    write(d + 'pushed', 'abc123\n')
    write(d + 'github-checks', json.dumps(saved) + '\n')
    log = [*log, did('show_github_checks', pr)]
    write(d + 'log.jsonl', ''.join(json.dumps(x) + '\n' for x in log))
    return f'shop/run-{n}'

write(shop + '/.codeumbrella/graph.yaml', '')
write(config + '/codeumbrella/projects', shop + '\n')
os.makedirs(share + '/codeumbrella/hollis')
import act
acts = act.Acts(share + '/codeumbrella/hollis', [], 'opus')

def asked(n, *log):
    more, wait = acts.question(acts.find(run(n, *log)))
    return '\n'.join(t + '\n' + x for t, x in more), wait
";

/// A subsequent check does not have the note. The question still has it.
const EARLIER: &str = r"
first = did('check_safety', 'Good.\n\nFor the person: The gate is wider.')
shown, wait = asked(1, first, did('check_safety', 'All is good.'))
assert 'The gate is wider.' in shown, shown
assert 'check_safety' in shown, shown
assert len(wait) == 1, wait
";

/// The forms of the line that checkers wrote: with more words before the
/// colon, with a list below it, and with a mark before it.
const FORMS: &str = r"
forms = [
    'Good.\n\nFor the person, not a fault: The gate is wider.',
    'Good.\nFor the person:\n- The gate is wider.\n- The door is open.',
    'Good.\n- For the person: The gate is wider.',
    'Good.\n**For the person:** The gate is wider.',
    'For the person: The gate is wider.',
]
for n, text in enumerate(forms):
    shown, wait = asked(n, did('check_review', text))
    assert 'The gate is wider.' in shown, (text, shown)
    assert len(wait) == 1, (text, wait)
    if 'door' in text:
        assert 'The door is open.' in shown, shown
";

/// Two notes both show. One note shows one time, also when a second check
/// has it and when the line `check` has all reports.
const EACH: &str = r"
one = 'For the person: The gate is wider.'
two = 'For the person: The door is open.'
log = [
    did('check_safety', 'Good.\n' + one),
    did('check_tests', 'Bad.\n' + two, ok=False),
    did('check', 'check_safety (good): Good.\n' + one, ok=False),
    did('check_safety', 'Good again.\n' + one),
]
shown, wait = asked(1, *log)
assert shown.count('The gate is wider.') == 1, shown
assert shown.count('The door is open.') == 1, shown
assert 'check_safety' in shown and 'check_tests' in shown, shown
assert len(wait) == 1, wait
";

/// With no such line of a checker, Hollis has no reason to wait.
const NONE: &str = r"
part = 'Good. The part `## For the person` of `spec.md` is correct.'
logs = [
    [did('check_safety', 'Good.')],
    [did('check_review', part)],
    [did('build', 'Done.\nFor the person: The gate is wider.')],
]
for n, log in enumerate(logs):
    shown, wait = asked(n, *log)
    assert wait == [], (log, wait)
    assert 'The gate is wider.' not in shown, shown
";

/// An order of Hollis gives no yes while such a note is there.
const ORDER: &str = r"
def order(n, *log):
    key = run(n, *log)
    end = time.time() + 600
    acts.order = dict(runs=[key], until=end, day='', log=[], tried={})
    acts.awake = mock.Mock()
    good = dict(verdict='yes', reason='Good.')
    acts.read = mock.Mock(return_value=good)
    acts.command = mock.Mock(return_value=True)
    gh = mock.Mock(stdout='abc123\n', returncode=0)
    with mock.patch.object(act.subprocess, 'run', return_value=gh):
        acts.look()
    told = acts.order['log'][-1][2]
    return acts.read.called, acts.command.called, told

read, sent, told = order(1, did('check_safety', 'Good.'))
assert read and sent and 'got a yes' in told, told
note = did('check_safety', 'Good.\n\nFor the person: The gate is wider.')
read, sent, told = order(2, note, did('check_safety', 'All is good.'))
assert not read and not sent and 'waits for you' in told, told
";

/// This comes after `ORDER`. Each run now waits at the tests question. The
/// second check of a step has no note, and the question still has the first
/// one. A line of a different step gives no reason to wait there.
const AT_TESTS: &str = r"
at_approval = run
def run(n, *log):
    key = at_approval(n, *log)
    path = f'{shop}/.codeumbrella/runs/run-{n}/state.json'
    state = dict(task='Make it', status='Waiting', at='look_at_tests')
    write(path, json.dumps(dict(state, since=at, note='No problem.')))
    return key

line = 'Good.\n\nFor the person: The gate is wider.'
checks = ['check_attack', 'check_attack_2', 'check_attack_3']
for n, step in enumerate([*checks, 'check_fresh_attack']):
    log = [did(step, line), did(step, 'All is good.')]
    shown, wait = asked(10 + n, *log)
    assert step + ': For the person: The gate is wider.' in shown, shown
    assert len(wait) == 1, (step, wait)
    read, sent, told = order(20 + n, *log)
    assert not read and not sent and 'waits for you' in told, told

part = 'Good. I write no line `For the person:`.'
logs = [
    did('check_attack', part),
    did('check_safety', line),
    did('attack_risks', line),
]
for n, entry in enumerate(logs):
    read, sent, told = order(30 + n, entry)
    assert read and sent and 'got a yes' in told, (entry, told)
";

/// This comes after `ORDER`, and can also come after `AT_TESTS`. The first
/// shapes are those that only the supervisor found before. The next shapes
/// are those that Hollis found before, and each one continues to count. The
/// loop adds each mark on the two sides of a number.
const SHAPES: &str = r"
gate = ' The gate is wider.'
shapes = [
    'for the person:' + gate,
    'FOR THE PERSON:' + gate,
    'For The Person:' + gate,
    'For the person' + gate,
    'For the person,' + gate,
    '## For the person' + gate,
    '### for the person:' + gate,
    '> For the person:' + gate,
    '- * + For the person:' + gate,
    '-For the person:' + gate,
    '1.For the person:' + gate,
    '- 12) **for the person**' + gate,
    '1. - For the person:' + gate,
    '1) > For the person:' + gate,
    '1.' + chr(0xa0) + 'For the person:' + gate,
    'For the person.' + gate,
    'For the persons:' + gate,
    '***For the person:***' + gate,
    '_For the person:_' + gate,
    chr(0xfeff) + 'For the person:' + gate,
    chr(0xa0) + chr(0x3000) + 'For the person:' + gate,
    'for the person\n- The gate is wider.\n- The door is open.',
    'For the person:' + gate,
    'For the person, not a fault:' + gate,
    ' \t- For the person:' + gate,
    '2) __For the person:__' + gate,
    chr(0x661) + '. For the person:' + gate,
    'a' + chr(0x2028) + 'For the person:' + gate,
]
# Each mark can come before the number and after it.
for mark in '-*+#>_' + chr(0xfeff):
    shapes.append(mark + '1)' + mark + 'For the person:' + gate)
for n, shape in enumerate(shapes):
    note = did('check_attack', 'Good.\n' + shape)
    shown, wait = asked(100 + n, note)
    assert 'The gate is wider.' in shown, (shape, shown)
    assert 'door' not in shape or 'The door is open.' in shown, shown
    assert len(wait) == 1, (shape, wait)
    read, sent, told = order(200 + n, note)
    assert not read and not sent, (shape, told)
    assert 'waits for you' in told, (shape, told)
";

/// This has the same positions as `SHAPES`. The supervisor does not find these
/// lines, so they do not stop an order of Hollis.
const OTHER_LINES: &str = r"
lines = [
    'See for the person: x',
    'For  the person: x',
    'For a person: x',
    '`For the person:` x',
    '(For the person) x',
    '1 For the person: x',
    'a. For the person: x',
]
for n, line in enumerate(lines):
    note = did('check_attack', 'Good.\n' + line)
    shown, wait = asked(300 + n, note)
    assert wait == [], (line, wait)
    read, sent, told = order(400 + n, note)
    assert read and sent and 'got a yes' in told, (line, told)
";

/// Runs a script of this file with `python3`.
fn python(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("checker-notes");
    let script = format!("{START}{script}");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", &script]);
    match command.arg(root).arg(&*home).output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            writeln!(io::stderr(), "skipped: no python3: {e}").ok();
        }
        Err(e) => panic!("no python3: {e}"),
    }
}

#[test]
fn the_question_has_the_note_of_an_earlier_check() {
    python(EARLIER);
}

#[test]
fn the_question_has_each_form_of_the_note() {
    python(FORMS);
}

#[test]
fn the_question_has_each_different_note_one_time() {
    python(EACH);
}

#[test]
fn a_usual_report_gives_no_reason_to_wait() {
    python(NONE);
}

#[test]
fn an_order_gives_no_yes_while_a_note_is_there() {
    python(ORDER);
}

/// This is a wall. The line of a check of an attack also holds the order at
/// the tests question.
#[test]
fn an_order_gives_no_yes_to_the_tests_after_a_note_about_the_attack() {
    python(&format!("{ORDER}{AT_TESTS}"));
}

/// This is a wall. Hollis finds each shape of the line that the supervisor
/// finds.
#[test]
fn each_shape_of_the_note_holds_the_order_at_the_tests() {
    python(&format!("{ORDER}{AT_TESTS}{SHAPES}"));
}

/// This is the same wall at the question `approval`.
#[test]
fn each_shape_of_the_note_holds_the_order_at_approval() {
    python(&format!("{ORDER}{SHAPES}"));
}

#[test]
fn a_line_that_is_no_note_does_not_hold_the_order() {
    python(&format!("{ORDER}{OTHER_LINES}"));
    python(&format!("{ORDER}{AT_TESTS}{OTHER_LINES}"));
}
