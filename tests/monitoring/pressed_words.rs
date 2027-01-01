//! Tests of the record that Hollis writes at a press. The factory command
//! reads it as the proof of the words. No AI and no network.
//!
//! With no `python3`, a test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::io::{self, Write};
use std::path::Path;
use std::process::Command;
use std::{env, fs};

/// The start of each script: the project `shop` in a new home folder. `card`
/// makes the card for one answer.
const START: &str = r"
import json, os, sys
root, home, bin = sys.argv[1:4]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
os.environ.update(PATH=bin + ':' + os.environ['PATH'])
os.environ.pop('CLAUDE_CONFIG_DIR', None)
shop = home + '/shop'
runs = shop + '/.codeumbrella/runs/'
WORDS = 'The mark in src/a.rs is good; $(touch x) é'

def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as f:
        f.write(text)

write(config + '/codeumbrella/projects', shop + '\n')
os.makedirs(share + '/codeumbrella/hollis')
import act
acts = act.Acts(share + '/codeumbrella/hollis', [], 'opus')

def card(rid, yes, text, read=False):
    q = dict(do='answer', task='shop/' + rid, yes=yes, text=text)
    return acts.propose(q, 'words', lambda k: k, read=read)
";

/// A simulated command. At its start, it keeps its words and the record.
const SIMULATED: &str = r"
write(shop + '/.codeumbrella/graph.yaml', '')
write(bin + '/codeumbrella', f'''#!{sys.executable}
import json, os, sys
a = sys.argv[1:]
path = {runs!r} + a[1] + '/pressed.jsonl'
text = open(path).read() if os.path.isfile(path) else None
with open({home!r} + '/calls', 'a') as f:
    f.write(json.dumps([a, text]) + chr(10))
''')
os.chmod(bin + '/codeumbrella', 0o755)
SINCE = '2025-12-01T11:10:00Z'

def waits(n, step, since=SINCE):
    d = f'{runs}run-{n}/'
    state = dict(task='Make it', status='Waiting', at=step, since=since)
    write(d + 'papers/spec/spec.md', '# Spec\n')
    write(d + 'state.json', json.dumps(dict(state, note='Look')))
    write(d + 'log.jsonl', '')
    return f'run-{n}'

def calls():
    path = home + '/calls'
    if not os.path.exists(path):
        return []
    with open(path) as f:
        found = [json.loads(line) for line in f]
    os.remove(path)
    return found
";

/// The record is complete before the command starts.
const BEFORE: &str = r"
for n, (step, yes, read) in enumerate([
    ('approval', True, False),
    ('look_at_tests', True, True),
    ('look_at_tests', False, True),
]):
    rid = waits(n, step)
    shown = card(rid, yes, WORDS, read)
    assert shown['press'], shown
    path = f'{runs}{rid}/pressed.jsonl'
    assert not os.path.exists(path), 'a card is no press'
    acts.press(shown['id'])
    [(args, text)] = calls()
    word = 'yes' if yes else 'no'
    assert args == ['answer', rid, step, word, args[4]], args
    assert args[4] == f'The person gave this {word}. {WORDS}', args
    assert text and text.endswith('\n'), text
    [line] = [json.loads(x) for x in text.splitlines()]
    found = [line['step'], line['answer'], line['text']]
    assert found == args[2:], (found, args)
    assert line.get('since') == SINCE, line

# A press at the next question adds a line, and the first line stays. Each
# line has the time of its own question.
later = '2025-12-01T12:20:00Z'
waits(0, 'approval', later)
acts.press(card('run-0', True, 'More words')['id'])
[(args, text)] = calls()
lines = [json.loads(x) for x in text.splitlines()]
assert len(lines) == 2 and lines[1]['text'] == args[4], lines
assert [x.get('since') for x in lines] == [SINCE, later], lines
";

/// An answer that does not name the person gets no record.
const NO_RECORD: &str = r"
for n, (step, yes, text) in enumerate([
    ('approval', True, ''),
    ('look_at_tests', True, ''),
    ('look_at_tests', True, WORDS),
    ('look_at_tests', False, WORDS),
    ('approval', False, WORDS),
]):
    rid = waits(n, step)
    acts.press(card(rid, yes, text)['id'])
    [(args, record)] = calls()
    assert record is None, (step, yes, text, record)
    assert args[4:] == ([text] if text else []), args
";

/// With no record, the factory refuses the words. So Hollis sends nothing.
const NOT_WRITTEN: &str = r"
rid = waits(1, 'approval')
os.makedirs(f'{runs}{rid}/pressed.jsonl')
shown = card(rid, True, WORDS)
try:
    acts.press(shown['id'])
except act.Refused as e:
    assert str(e), 'no cause'
else:
    raise AssertionError('not refused')
assert calls() == [], 'the command started'
";

/// The real command accepts the words of a press. No chat has them.
const REAL: &str = r"
[rid] = [x for x in os.listdir(runs) if x.startswith('run-')]
words = 'One is good. Two is ' + WORDS
acts.press(card(rid, True, words)['id'])
for command in acts.running:
    command.wait()
with open(f'{runs}{rid}/state.json') as f:
    state = json.load(f)
assert state['status'] == 'Done', state
";

/// Hollis of an earlier version writes no time into the record. Then the real
/// command refuses the press, and Hollis shows the cause before the hint.
const EARLIER: &str = r#"
[rid] = [x for x in os.listdir(runs) if x.startswith('run-')]
write_record = act.record_press
act.record_press = lambda p, args, since: write_record(p, args, None)
long = ' '.join(f'w{n}' for n in range(300))
for words in ['One is good. Two is ' + WORDS, long]:
    try:
        acts.press(card(rid, True, words)['id'])
    except act.Refused as e:
        found = str(e)
    else:
        raise AssertionError('not refused')
    cause = 'in no message of the person in this run: "' + words[:8]
    assert cause in found, found
    assert 'start Hollis again with' in found, found
    assert found.endswith('then press again.'), found
"#;

/// `refused` gives what Hollis shows after a press. The simulated command
/// prints `text` and gives an error. `shown` gives the part after the start.
const SHOWN: &str = r"
START = 'The factory refused it: '

def refused(text):
    rid = waits(1, 'look_at_tests')
    write(bin + '/codeumbrella', f'''#!{sys.executable}
import sys
sys.stderr.write({text!r})
sys.exit(1)
''')
    try:
        acts.press(card(rid, True, '')['id'])
    except act.Refused as e:
        return str(e)
    raise AssertionError('not refused')

def shown(text):
    found = refused(text)
    assert found.startswith(START), found
    return found[len(START):]
";

/// Each paragraph before the last one is a cause. Its next step is for the AI
/// of a chat, so Hollis does not show it.
const PARAGRAPHS: &str = r#"
for text, want in [
    (
        'Run:      run-1\nError: it is not good: "Keep it. Next: all".'
        ' Not read: one. Next: send it.\n\nPress again.\n',
        'it is not good: "Keep it. Next: all". Not read: one. Press again.',
    ),
    (
        'Error: one is bad. Next: do it.\n\n'
        'Two is bad. Next: do two.\n\nPress again.\n',
        'one is bad. Two is bad. Press again.',
    ),
    (
        'Error: cannot read it\n\nCaused by:\n    No such thing\n',
        'cannot read it Caused by: No such thing',
    ),
    (
        'Error: it is bad\n\nCaused by:\n    0: one\n    1: two\n',
        'it is bad Caused by: 0: one 1: two',
    ),
    (
        'Error: one is bad. Next: do it.\n\nWait.\n'
        'Error: two is bad. Next: do two.\n\nPress again.\n',
        'two is bad. Press again.',
    ),
]:
    found = shown(text)
    assert found == want, (found, want)
"#;

/// A long cause gets a cut, and the hint after it stays complete.
const LONG_CAUSE: &str = r"
hint = ' Press again.'
text = 'Error: ' + 'word ' * 400 + 'Next: go.\n\nPress again.\n'
found = shown(text)
assert found.startswith('word word'), found
assert found.endswith(hint), found
cause = found[:-len(hint)]
assert cause.endswith('…'), found
assert 200 < len(cause) <= 240, (len(cause), found)
";

/// The last paragraph has its own limit, after a short cause and after a long
/// one.
const LONG_HINT: &str = r"
last = 'x' * 240
text = 'Error: it is bad. Next: go.\n\n' + 'x' * 300 + '\n'
found = shown(text)
assert found == 'it is bad. ' + last, found
text = 'Error: ' + 'word ' * 400 + 'Next: go.\n\n' + 'x' * 300 + '\n'
found = shown(text)
assert found.endswith('… ' + last), found
cause = found[:-len(' ' + last)]
assert 200 < len(cause) <= 240, (len(cause), found)
";

/// The answer for a run that a different command works on comes before the
/// cause of the error.
const BUSY: &str = r"
text = 'Error: another command works on this run. Next: go.\n\nPress.\n'
found = refused(text)
want = 'A chat or a command works on that task at this moment.'
assert found.startswith(want), found
assert 'Press' not in found, found
";

/// These errors have one paragraph, no line of the command, or no text.
const AS_BEFORE: &str = r"
for text, want in [
    ('Error: it is held. Next: wait.\n', 'it is held. Next: wait.'),
    ('Error: ' + 'x' * 300 + '\n', 'x' * 240),
    ('error: no such word\n\nUsage: it\n', 'Usage: it'),
    ('', ''),
]:
    found = shown(text)
    assert found == want, (found, want)
";

/// The one question of the real run. Hollis knows its name.
const SHEET: &str = r#"start: fill
steps:
  fill:
    type: command
    run:
      - [touch, ".codeumbrella/runs/{run}/work/file"]
    next: approval
  approval:
    type: person
"#;

/// Runs a script of this file with `python3`. `bin` comes first on the
/// `PATH` of the script.
fn python(home: &Path, bin: &Path, script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = format!("{START}{script}");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", &script]);
    command.arg(root).arg(home).arg(bin);
    match command.output() {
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

/// Runs a script with the simulated command.
fn simulated(script: &str) {
    let home = common::temp_folder("pressed-words");
    let bin = home.join("bin");
    python(&home, &bin, &format!("{SIMULATED}{script}"));
}

/// Runs the built command in the folder `shop` of `home`.
fn cu(home: &Path, args: &[&str]) {
    let bin = home.join("bin");
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(home.join("shop"));
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", home);
    command.env("XDG_CONFIG_HOME", home.join("config"));
    let out = common::output(&mut command);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {error}");
}

/// Runs a script with the built command and a run that waits.
fn real(script: &str) {
    let home = common::temp_folder("pressed-words");
    let bin = home.join("bin");
    fs::create_dir_all(home.join("shop")).expect("make the project");
    fs::create_dir_all(&bin).expect("make a folder");
    common::simulated_muninn(&bin);
    cu(&home, &["init"]);
    let sheet = home.join("shop/.codeumbrella/graph.yaml");
    fs::write(sheet, SHEET).expect("write the sheet");
    cu(&home, &["--min-free-gb", "0", "run", "a task"]);
    let built = Path::new(env!("CARGO_BIN_EXE_codeumbrella"));
    let folder = built.parent().expect("the folder of the command");
    python(&home, folder, script);
}

#[test]
fn a_press_writes_its_record_before_the_command_starts() {
    simulated(BEFORE);
}

#[test]
fn an_answer_with_no_start_of_the_person_has_no_record() {
    simulated(NO_RECORD);
}

#[test]
fn with_no_record_hollis_starts_no_command() {
    simulated(NOT_WRITTEN);
}

/// This test is good before the code, because no command refuses words.
#[test]
fn the_real_command_accepts_the_words_of_a_press() {
    real(REAL);
}

#[test]
fn a_refused_press_shows_the_cause_and_the_hint() {
    real(EARLIER);
}

#[test]
fn an_error_with_paragraphs_shows_each_cause_and_the_last_paragraph() {
    simulated(&format!("{SHOWN}{PARAGRAPHS}"));
}

#[test]
fn a_long_cause_does_not_remove_the_hint() {
    simulated(&format!("{SHOWN}{LONG_CAUSE}"));
}

#[test]
fn the_last_paragraph_has_its_own_limit() {
    simulated(&format!("{SHOWN}{LONG_HINT}"));
}

/// This test is good before the code.
#[test]
fn a_busy_run_gets_its_own_answer_before_each_cause() {
    simulated(&format!("{SHOWN}{BUSY}"));
}

/// This test is good before the code.
#[test]
fn an_error_with_one_paragraph_shows_as_before() {
    simulated(&format!("{SHOWN}{AS_BEFORE}"));
}
