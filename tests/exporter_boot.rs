//! Tests of the kill class `reboot` of `scripts/metrics-exporter`. A
//! simulated `sysctl` on the `PATH` gives the boot time. So no test
//! reads the boot time of this computer, and no test skips for it.
//!
//! A test prints one line and ends good if `python3` cannot run. With
//! the value `CI` in the environment, such a test fails.

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The stopped run of each test.
const RUN: &str = "run-1796400005-0005";

/// The events of a kill. `REP` is the time of the repair, and `ALIVE`
/// is the last time of the file `alive`.
const KILL: &str = r#"
{"seq":1,"time":"REP","event":"stopped","step":"build","why":"kill"}
{"seq":2,"time":"REP","event":"repaired","step":"build","last_alive":"ALIVE"}
"#;

/// 2001-09-09T01:46:40Z. Each time of a test is near this time.
const BASE: i64 = 1_000_000_000;

/// The seconds from the last time of `alive` to `BASE`. The text of
/// that time also gets the fraction `.734`.
const ALIVE_AGO: i64 = 100;

/// The seconds from the repair to `BASE`.
const REPAIR_AGO: i64 = 70;

/// A simulated `sysctl` with the output layout of macOS. It prints the
/// boot time `SEC`, and it ends bad for each other question.
const SYSCTL: &str = r#"#!/bin/sh
if [ "$1" != "-n" ] || [ "$2" != "kern.boottime" ]; then
  exit 1
fi
echo "{ sec = SEC, usec = 123456 } Sun Sep  9 01:45:00 2001"
"#;

/// A simulated `sysctl` that ends good and prints no text.
const SILENT: &str = "#!/bin/sh\nexit 0\n";

/// A simulated `sysctl` that ends bad.
const BROKEN: &str = "#!/bin/sh\nexit 1\n";

/// Prints the rows of a query, one JSON array for each row.
const QUERY: &str = r"
import json, sqlite3, sys
con = sqlite3.connect(sys.argv[1])
for row in con.execute(sys.argv[2]):
    print(json.dumps(list(row)))
";

// ---------------------------------------------------------------------
// Helpers

/// A new empty folder in the temp folder, with its full path.
fn folder() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-boot-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
}

fn script() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.join("scripts/metrics-exporter")
}

fn db(dir: &Path) -> PathBuf {
    dir.join("metrics.db")
}

/// True if `python3` with `sqlite3` cannot run here. With the value
/// `CI` in the environment, the test fails and does not skip.
#[allow(clippy::print_stderr)]
fn skip() -> bool {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", "import sqlite3"]);
    let ok = py.output().is_ok_and(|o| o.status.success());
    let ci = env::var_os("CI").is_some();
    assert!(ok || !ci, "python3 with sqlite3 cannot run, and CI is set");
    if !ok {
        eprintln!("skipped: python3 cannot run here");
    }
    !ok
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// The RFC 3339 text of `secs` Unix seconds, in UTC.
fn stamp(secs: i64) -> String {
    let at = time::OffsetDateTime::from_unix_timestamp(secs).unwrap();
    let rfc = &time::format_description::well_known::Rfc3339;
    at.format(rfc).unwrap()
}

/// The text of the `state.json` of a stopped run.
fn state() -> String {
    let value = json!({
        "task": "Purpose: Kill.\n", "tool": "claude", "status": "Stopped",
        "at": "build", "note": "", "since": "", "starts": 1
    });
    value.to_string()
}

/// The exporter with `python3 -I`. `HOME` and the XDG folders are in
/// `dir`, and `dir/bin` comes first on the `PATH`.
fn exporter(dir: &Path) -> Command {
    let path = env::var("PATH").unwrap_or_default();
    let bin = dir.join("bin");
    let mut cmd = Command::new("python3");
    cmd.arg("-I").arg(script());
    cmd.env("PATH", format!("{}:{path}", bin.display()));
    cmd.env("HOME", dir.join("home"));
    cmd.env("XDG_CONFIG_HOME", dir.join("config"));
    cmd.env("XDG_DATA_HOME", dir.join("data"));
    cmd
}

/// The rows of `sql` in the database of `dir`.
fn rows(dir: &Path, sql: &str) -> Vec<Value> {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", QUERY]).arg(db(dir)).arg(sql);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{sql}: {}", stderr(&out));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.lines().map(parse).collect()
}

/// The text of a simulated `sysctl` with the boot time `boot`.
fn boot_script(boot: i64) -> String {
    SYSCTL.replace("SEC", &boot.to_string())
}

/// The stops of one exporter run with `sysctl` as the simulated tool.
/// The run of the fixture has a kill and an exit line with the code 137.
fn stops_with(sysctl: &str) -> Value {
    let dir = folder();
    let fake = dir.join("bin/sysctl");
    write(&fake, sysctl);
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&fake, mode).unwrap();
    let kappa = dir.join("projects/kappa");
    let tick = stamp(BASE - ALIVE_AGO);
    // The exit line has full seconds, and `last_alive` has a fraction.
    let alive = tick.replace('Z', ".734Z");
    let rep = stamp(BASE - REPAIR_AGO);
    let events = KILL.replace("REP", &rep).replace("ALIVE", &alive);
    let run = kappa.join(".codeumbrella/runs").join(RUN);
    write(&run.join("state.json"), &state());
    write(&run.join("events.jsonl"), events.trim_start());
    let line = format!("exit 137 {tick}\n");
    write(&kappa.join(".codeumbrella/out-1.txt"), &line);
    let mut cmd = exporter(&dir);
    cmd.args(["--once", "--no-notify"]);
    cmd.arg("--project").arg(&kappa);
    cmd.arg("--db").arg(db(&dir));
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let got = rows(&dir, "SELECT run_id, cause_class FROM stops");
    fs::remove_dir_all(&dir).unwrap();
    Value::Array(got)
}

// ---------------------------------------------------------------------
// The kill class with a simulated boot time

#[test]
fn a_kill_before_the_boot_is_a_reboot() {
    if skip() {
        return;
    }
    // The last boot time is the time of the repair.
    for ago in [ALIVE_AGO - 1, ALIVE_AGO - 15, REPAIR_AGO] {
        let got = stops_with(&boot_script(BASE - ago));
        assert_eq!(got, json!([[RUN, "reboot"]]), "{ago}: {got}");
    }
}

#[test]
fn a_boot_out_of_the_kill_window_is_a_sigkill() {
    if skip() {
        return;
    }
    // The second boot time is in the same second as `last_alive`.
    for ago in [ALIVE_AGO + 30, ALIVE_AGO, REPAIR_AGO - 1, 0] {
        let got = stops_with(&boot_script(BASE - ago));
        assert_eq!(got, json!([[RUN, "sigkill"]]), "{ago}: {got}");
    }
}

#[test]
fn a_sysctl_with_no_boot_time_gives_the_class_of_the_exit_line() {
    if skip() {
        return;
    }
    for sysctl in [SILENT, BROKEN] {
        let got = stops_with(sysctl);
        assert_eq!(got, json!([[RUN, "sigkill"]]), "{sysctl}: {got}");
    }
}
