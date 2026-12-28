//! Tests of `monitoring/hollis/switch`, the part of `install.sh` that turns
//! Hollis on or off. Each command that touches the computer is simulated:
//! a home folder of the test does not stop the real `launchctl`.

#![cfg(target_os = "macos")]
#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The simulated commands: the name and the lines. `$T/loaded` is there if
/// the simulated launchd has Hollis. `$T/bad` makes the start bad one time.
const TOOLS: [(&str, &str); 7] = [
    (
        "launchctl",
        r#"case "$1" in
  print) [ -f "$T/loaded" ]; exit ;;
  bootstrap) echo bootstrap >> "$T/calls"; [ ! -f "$T/bad" ] || { rm "$T/bad"; exit 5; }; : > "$T/loaded" ;;
  bootout) echo bootout >> "$T/calls"; [ ! -f "$T/loaded" ] || rm "$T/loaded" ;;
  *) echo "unknown $1" >> "$T/calls" ;;
esac"#,
    ),
    ("curl", "[ -f \"$T/loaded\" ]"),
    ("lsof", "[ ! -f \"$T/busy\" ] || echo 4242"),
    ("sleep", ":"),
    ("uv", "exit 1"),
    ("claude", ":"),
    ("uname", "cat \"$T/system\""),
];

/// A folder with the switch, a small Hollis and the simulated commands. The
/// home has a space and the character `&` in its name.
struct Place {
    dir: common::TempDir,
}

impl Place {
    fn new(label: &str) -> Self {
        let dir = common::temp_folder(label);
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("monitoring");
        fs::create_dir_all(dir.join("m/hollis")).expect("make a folder");
        fs::create_dir_all(dir.join("bin")).expect("make a folder");
        fs::create_dir_all(dir.join("a & b")).expect("make a folder");
        let list = "codeumbrella.hollis.plist";
        fs::copy(here.join(list), dir.join("m").join(list)).expect("copy the list");
        fs::copy(here.join("hollis/switch"), dir.join("m/hollis/switch")).expect("copy");
        fs::create_dir_all(dir.join("m/grafana/dashboards")).expect("make a folder");
        let place = Self { dir };
        place.write("system", "Darwin\n");
        place.write(
            "m/hollis/server.py",
            "import sys\nopen(sys.argv[0] + '.opened', 'w')\n",
        );
        place.write("m/hollis/hollis.html", "one\n");
        place.write("m/grafana/dashboards/codeumbrella.json", "{}\n");
        place.write("m/hollis/setup", "#!/bin/sh\necho setup >> \"$T/calls\"\n");
        place.runs("m/hollis/setup");
        for (name, lines) in TOOLS {
            place.write(&format!("bin/{name}"), &format!("#!/bin/sh\n{lines}\n"));
            place.runs(&format!("bin/{name}"));
        }
        place
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.dir.join(name), text).expect("write a file");
    }

    fn runs(&self, name: &str) {
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(self.dir.join(name), mode).expect("set the mode");
    }

    fn list(&self) -> PathBuf {
        let name = "a & b/Library/LaunchAgents/codeumbrella.hollis.plist";
        self.dir.join(name)
    }

    fn data(&self) -> PathBuf {
        self.dir.join("a & b/.local/share/codeumbrella/hollis")
    }

    /// The page of the copy that runs.
    fn page(&self) -> String {
        fs::read_to_string(self.data().join("app/hollis.html")).unwrap_or_default()
    }

    /// The calls since the last look.
    fn calls(&self) -> String {
        let path = self.dir.join("calls");
        let text = fs::read_to_string(&path).unwrap_or_default();
        self.write("calls", "");
        text.replace('\n', " ").trim().to_owned()
    }

    /// Runs the shell lines, with the switch as `$S`. It gives the output
    /// and the exit code.
    fn sh(&self, lines: &str) -> (String, i32) {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", lines]).env("T", &*self.dir);
        command.env("S", self.dir.join("m/hollis/switch"));
        command.env("HOME", self.dir.join("a & b"));
        let path = std::env::var("PATH").unwrap_or_default();
        command.env("PATH", format!("{}:{path}", self.dir.join("bin").display()));
        let out = command.output().expect("start a shell");
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        (text, out.status.code().unwrap_or(-1))
    }

    /// Answers the question in a simulated terminal. A sandbox can refuse a
    /// terminal. Then the copy of the switch gets a test that is always true
    /// in place of `-t`, and a line with `skipped:` tells that.
    #[allow(clippy::print_stderr)]
    fn answer(&self, word: &str) -> String {
        let python = "import os, pty, subprocess, sys
try:
    pid, fd = pty.fork()
except OSError as error:
    if 'CI' in os.environ: raise
    print('skipped: the check of `-t`, no terminal here:', error, flush=True)
    text = open(sys.argv[1]).read().replace('-t 0', '-e /dev/null').replace('-t 1', '-e /dev/null')
    open(sys.argv[1], 'w').write(text)
    sys.exit(subprocess.run([sys.argv[1], 'ask'], input=sys.argv[2] + '\\n', text=True, stderr=subprocess.STDOUT).returncode)
if not pid: os.execv(sys.argv[1], [sys.argv[1], 'ask'])
out, sent = b'', False
while True:
    try: part = os.read(fd, 1000)
    except OSError: break
    if not part: break
    out += part
    if b'[y/N]' in out and not sent: sent = os.write(fd, sys.argv[2].encode() + b'\\n')
os.waitpid(pid, 0)
print(out.decode())";
        self.write("answer.py", python);
        let line = format!("python3 -B \"$T/answer.py\" \"$S\" '{word}'");
        let text = self.sh(&line).0;
        for line in text.lines().filter(|l| l.starts_with("skipped:")) {
            eprintln!("{line}");
        }
        text
    }
}

#[test]
fn with_no_terminal_there_is_no_question_and_no_start() {
    let p = Place::new("hollis-no-terminal");
    let (text, code) = p.sh("\"$S\" ask < /dev/null");
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("is off") && !text.contains("[y/N]"), "{text}");
    assert_eq!(p.calls(), "");
    assert!(!p.list().exists() && !p.data().exists());
}

#[test]
fn only_a_yes_turns_hollis_on() {
    for word in ["", "n", "yess", "what"] {
        let p = Place::new("hollis-no");
        let text = p.answer(word);
        assert!(
            text.contains("[y/N]") && text.contains("stays off"),
            "{text}"
        );
        assert_eq!(p.calls(), "", "{word}");
        assert!(!p.list().exists());
        // The answer counts for the next install too.
        assert!(!p.answer("y").contains("[y/N]"));
        assert_eq!(p.calls(), "");
    }
    let p = Place::new("hollis-yes");
    let text = p.answer("y");
    assert!(text.contains("Hollis is on"), "{text}");
    assert_eq!(p.calls(), "setup bootout bootstrap");
    assert_eq!(p.page(), "one\n");
    assert!(
        p.data().join("app/server.py.opened").exists(),
        "the page opens"
    );
    let (home, code) = p.sh("plutil -extract ProgramArguments.3 raw \"$HOME/Library/LaunchAgents/codeumbrella.hollis.plist\"");
    assert_eq!(code, 0, "{home}");
    let server = p.data().join("app/server.py");
    assert_eq!(home.trim(), server.display().to_string());
}

#[test]
fn an_update_starts_hollis_again_only_after_a_change() {
    let p = Place::new("hollis-update");
    assert_eq!(p.sh("\"$S\" on").1, 0);
    fs::write(p.data().join("events"), "data").expect("write data");
    p.calls();
    let (text, _) = p.sh("\"$S\" ask < /dev/null");
    assert!(text.contains("newest version"), "{text}");
    assert_eq!(p.calls(), "");
    let more = "<!-- a line of the person -->\n";
    let list = fs::read_to_string(p.list()).expect("read the list") + more;
    fs::write(p.list(), &list).expect("write the list");
    p.write("m/hollis/hollis.html", "two\n");
    assert_eq!(p.sh("\"$S\" ask < /dev/null").1, 0);
    assert_eq!(p.calls(), "setup bootout bootstrap");
    assert_eq!(p.page(), "two\n");
    assert_eq!(fs::read_to_string(p.list()).ok(), Some(list));
    assert!(p.data().join("events").exists());
}

#[test]
fn a_bad_new_version_brings_the_version_from_before_back() {
    let p = Place::new("hollis-bad");
    p.write("bad", "");
    let (text, code) = p.sh("\"$S\" on");
    assert_eq!(code, 1, "{text}");
    assert!(!p.list().exists() && !p.data().join("app").exists());
    assert_eq!(p.sh("\"$S\" on").1, 0);
    p.write("m/hollis/hollis.html", "two\n");
    p.write("bad", "");
    let (text, code) = p.sh("\"$S\" on");
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("from before is on again"), "{text}");
    assert_eq!(p.page(), "one\n");
    assert!(p.list().exists() && p.dir.join("loaded").exists());
}

#[test]
fn a_used_address_or_a_bad_download_is_told() {
    let p = Place::new("hollis-busy");
    p.write("busy", "");
    let (text, code) = p.sh("\"$S\" on");
    assert!(code == 1 && text.contains("process 4242"), "{text}");
    assert!(!p.list().exists() && !p.calls().contains("bootstrap"));
    fs::remove_file(p.dir.join("busy")).expect("remove a file");
    p.write("m/hollis/setup", "#!/bin/sh\nexit 1\n");
    let (text, code) = p.sh("\"$S\" on");
    assert!(
        code == 0 && text.contains("You can type to Hollis"),
        "{text}"
    );
    assert!(text.contains("Hollis is on"), "{text}");
}

#[test]
fn off_keeps_the_data_and_no_other_system_gets_hollis() {
    let p = Place::new("hollis-off");
    assert_eq!(p.sh("\"$S\" on").1, 0);
    fs::write(p.data().join("events"), "data").expect("write data");
    assert_eq!(p.sh("\"$S\" off").1, 0);
    assert!(!p.list().exists() && !p.dir.join("loaded").exists());
    assert!(!p.data().join("app").exists() && p.data().join("events").exists());
    p.write("system", "Linux\n");
    p.calls();
    assert_eq!(p.sh("\"$S\" ask"), (String::new(), 0));
    assert_eq!(p.sh("\"$S\" on").1, 1);
    assert_eq!(p.calls(), "");
}
