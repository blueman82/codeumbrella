//! A test of Hollis for a run that the factory started itself. No worker, no
//! AI and no network.
//!
//! With no `python3`, the test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

/// Hollis notes the options of a run at work from the text of its command.
/// Without them, an `order` answers no question of that run.
const OPTIONS: &str = r"
import json, os, sys
from unittest import mock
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
sheet = ['--sheet', '.codeumbrella/other.yaml', '--step-minutes', '90']
for n, options in enumerate([[], sheet]):
    folder = f'{shop}/runs/run-{n}'
    os.makedirs(folder)
    at = '2025-12-01T11:10:00Z'
    state = dict(task='A task', status='Running', at='build', since=at)
    with open(folder + '/state.json', 'w') as f:
        json.dump(state, f)
    with open(folder + '/lock', 'w') as f:
        f.write('4242\n')
    acts = act.Acts(share + '/codeumbrella/hollis', [], 'opus')
    line = ' '.join(['/home/bin/codeumbrella', *options, 'auto-start\n'])
    live = mock.Mock(stdout=line)
    with mock.patch.object(act.subprocess, 'run', return_value=live):
        acts.see_options()
    key = f'shop/run-{n}'
    assert key in acts.options, acts.options
    found = acts.settings(acts.find(key))
    assert found == options, (line, found)
";

#[test]
fn hollis_knows_the_command_auto_start() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("hollis-auto-start");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", OPTIONS]);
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
