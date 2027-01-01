//! Tests of the click robot of Hollis: the sequence of the rows of a phone, as
//! the screen shows them. The page is simulated. No browser, no worker and no
//! network.
//!
//! With no `node`, a test prints one line and ends good. But with the value
//! `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::io::{self, Write};
use std::path::Path;
use std::process::Command;
use std::{env, fs};

/// The line of the robot after its functions. The code after it starts the
/// server and the browser.
const START: &str = "// ---------- the start";

/// The names that a test uses from the robot.
const NAMES: &str = "export { late, STOPPED };\n";

/// A simulated phone. A row has a name, and `old` is true for a row of the
/// small list. `place` gives the box of each row on the screen. A box with no
/// size is a hidden row.
const PHONE: &str = r"
import assert from 'node:assert/strict';
import { late, STOPPED } from './robot.mjs';

const MIXED = 'a row of a stream comes after a row of the small list';
const PAGE = `phone: ${MIXED}`, SCREEN = `phone: on the screen, ${MIXED}`;
const box = (left, top, width = 250, height = 50) => ({
  left, top, width, height, x: left, y: top,
  right: left + width, bottom: top + height,
});
const down = k => box(16, 500 + 55 * k);
const across = k => box(16 + 258 * k, 620);
const nowhere = () => box(0, 0, 0, 0);

const row = (name, old, place) => {
  const shown = place.width > 0, is = { '.old': old, ':not(.old)': !old };
  return {
    old, textContent: name, checkVisibility: () => shown,
    matches: s => { assert.ok(s in is, `no selector ${s}`); return is[s]; },
    getBoundingClientRect: () => place,
    getClientRects: () => shown ? [place] : [],
  };
};
// The first three tasks have a stream, and the others are in the small list.
const rows = place => STOPPED.map((name, k) => row(name, k > 2, place(k)));

async function faults(all, size = 'phone') {
  const old = all.filter(r => r.old), streams = all.filter(r => !r.old);
  const lists = {
    '#rows b': all, '#names .name b, #rest b': all, '#rows button': all,
    '#rows .old': old, '#rows button.old': old, '#rest button': old,
    '#rows button:not(.old)': streams,
  };
  const document = {
    querySelector: s => { assert.equal(s, '#home.talk'); return null; },
    querySelectorAll: s => {
      assert.ok(s in lists, `no selector ${s}`); return lists[s];
    },
  };
  const js = async text => {
    const answer = new Function('document', `return (${text})`)(document);
    return JSON.parse(JSON.stringify(await answer));
  };
  const found = new Map();
  await late({ load: async () => {}, js }, size, found);
  return [...found.keys()].sort();
}
";

const CORRECT: &str = r"
for (const place of [down, across]) {
  assert.deepEqual(await faults(rows(place)), [], place.name);
}
";

/// The page code has the correct sequence, but the screen shows a different
/// one. In the second try, only two rows changed their positions. In the
/// third one, only the last row of the small list comes before a stream.
const WRONG_SCREEN: &str = r"
const last = k => (k + 7) % 10, two = k => ({ 2: 3, 3: 2 })[k] ?? k;
const one = k => k === 9 ? 2 : k > 1 ? k + 1 : k;
for (const place of [down, across]) for (const move of [last, two, one]) {
  const found = await faults(rows(k => place(move(k))));
  assert.deepEqual(found, [SCREEN], `${place.name} ${move.name}`);
}
";

/// The page code has the rows of the small list first. The screen shows the
/// correct sequence, and then the sequence of the page code.
const WRONG_PAGE: &str = r"
const turn = all => [...all.slice(3), ...all.slice(0, 3)];
for (const place of [down, across]) {
  const good = turn(rows(place));
  assert.deepEqual(await faults(good), [PAGE], place.name);
  const bad = turn(rows(k => place((k + 7) % 10)));
  assert.deepEqual(await faults(bad), [PAGE, SCREEN].sort(), place.name);
}
";

/// A hidden row has no position. On one line, a row can start some pixels
/// higher than the row at its left.
const EDGES: &str = r"
const streams = [row('a hidden stream', false, nowhere())];
const small = [row('a hidden row', true, nowhere())];
for (const place of [down, across]) {
  const all = [...streams, ...rows(place), ...small];
  assert.deepEqual(await faults(all), [], place.name);
}
const high = k => box(16 + 258 * k, k > 2 ? 617 : 620);
assert.deepEqual(await faults(rows(high)), []);
";

/// The Mac page shows no such rows, so their boxes do not count.
const MAC: &str = r"
const all = rows(k => down((k + 7) % 10));
assert.deepEqual(await faults(all, 'Mac'), []);
";

/// Runs a script with the functions of the robot.
fn robot(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("monitoring/hollis/check_clicks.mjs");
    let text = fs::read_to_string(path).expect("read the robot");
    let (functions, _) = text.split_once(START).expect("the start line");
    let dir = common::temp_folder("phone-rows");
    let text = format!("{functions}{NAMES}");
    fs::write(dir.join("robot.mjs"), text).unwrap();
    let text = format!("{PHONE}{script}");
    fs::write(dir.join("test.mjs"), text).unwrap();
    let mut command = Command::new("node");
    match command.arg("test.mjs").current_dir(&dir).output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            // The test tool hides the output of a good test, but not this.
            let line = format!("skipped: no node: {e}");
            writeln!(io::stderr(), "{line}").expect("write the line");
        }
        Err(e) => panic!("no node: {e}"),
    }
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn the_rows_of_the_small_list_at_the_end_give_no_fault() {
    robot(CORRECT);
}

#[test]
fn a_row_of_the_small_list_before_a_stream_on_the_screen_is_a_fault() {
    robot(WRONG_SCREEN);
}

#[test]
fn the_robot_still_checks_the_sequence_in_the_page_code() {
    robot(WRONG_PAGE);
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn a_hidden_row_and_a_row_some_pixels_higher_give_no_fault() {
    robot(EDGES);
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn the_mac_size_has_no_check_of_the_phone_rows() {
    robot(MAC);
}
