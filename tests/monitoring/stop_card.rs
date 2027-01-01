//! A test of the card of Hollis for a stop. No worker, no AI and no network.
//!
//! With no `python3`, the test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

/// A stop can remove the work files of a run, and no command gets them back. So
/// the card tells that, and it needs the button.
const CARDS: &str = r"
import json, os, sys
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
shop = home + '/shop/.codeumbrella'
os.makedirs(config + '/codeumbrella')
with open(config + '/codeumbrella/projects', 'w') as f:
    f.write(home + '/shop\n')
os.makedirs(share + '/codeumbrella/hollis')

import act
acts = act.Acts(share + '/codeumbrella/hollis', [], 'opus')

for n, status in enumerate(('Running', 'Waiting')):
    folder = f'{shop}/runs/run-{n}'
    os.makedirs(folder)
    state = dict(task='A task', status=status, at='build', note='Look')
    state.update(since='2025-12-01T11:10:00Z')
    with open(folder + '/state.json', 'w') as f:
        json.dump(state, f)
    ask = dict(do='stop', task=f'shop/run-{n}')
    c = acts.propose(ask, 'words', lambda k: k)
    assert 'work files can go away' in c['text'], c
    assert 'cannot undo' in c['text'], c
    assert 'start it again' not in c['text'], c
    assert c['press'], c
    assert acts.card['args'] == ['stop', f'run-{n}'], acts.card
";

#[test]
fn the_card_for_a_stop_tells_that_the_work_files_can_go_away() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("hollis-stop-card");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", CARDS]);
    match command.arg(root).arg(&*home).output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            let line = format!("skipped: no python3: {e}");
            // The test tool hides the output of a good test, but not this.
            writeln!(io::stderr(), "{line}").expect("write the line");
        }
        Err(e) => panic!("no python3: {e}"),
    }
}
