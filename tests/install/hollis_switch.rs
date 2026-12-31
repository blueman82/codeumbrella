//! Tests of the Hollis part of `install.sh` and of `monitoring/hollis/switch`.
//! Each command that touches the computer is simulated: a home folder of the
//! test does not stop the real `launchctl`. `PATH` has no other folder than
//! the simulated commands and the folders of the system.

#![cfg(target_os = "macos")]
#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const HOLLIS: &str = "codeumbrella.hollis";
const EXPORTER: &str = "codeumbrella.metrics-exporter";
const CHARTS: &str = "codeumbrella.monitoring";

/// The simulated commands: the name and the lines. `$T/loaded.<label>` is
/// there if the simulated launchd has that label. `$T/bad.<label>` makes its
/// start bad one time. `$T/slow.<label>` makes its start wait one time.
const TOOLS: [(&str, &str); 9] = [
    (
        "launchctl",
        r#"verb=$1 what=${3:-$2}
label=${what##*/}
label=${label%.plist}
case "$verb" in
  print) [ -f "$T/loaded.$label" ]; exit ;;
  bootstrap | kickstart) echo "$verb $label" >> "$T/calls"
    [ ! -f "$T/bad.$label" ] || { rm "$T/bad.$label"; echo 'Bootstrap failed: 5: Input/output error' >&2; exit 5; }
    : > "$T/loaded.$label"
    [ ! -f "$T/slow.$label" ] || { rm "$T/slow.$label"; : > "$T/waits"; exec /bin/sleep 600; } ;;
  bootout) [ ! -f "$T/loaded.$label" ] || { echo "bootout $label" >> "$T/calls"; rm "$T/loaded.$label"; } ;;
esac"#,
    ),
    (
        "curl",
        r#"for url; do :; done
case "$url" in
  *:8851/*) label=codeumbrella.hollis ;;
  *:9477/*) label=codeumbrella.metrics-exporter ;;
  *:3000/*) label=codeumbrella.monitoring ;;
  *) echo "curl $url" >> "$T/calls"; exit 22 ;;
esac
[ -f "$T/loaded.$label" ]"#,
    ),
    (
        "lsof",
        r#"for a; do case "$a" in -iTCP:*) [ ! -f "$T/busy.${a#-iTCP:}" ] || echo 4242 ;; esac; done"#,
    ),
    (
        "sleep",
        "case \"$1\" in 1) : ;; *) /bin/sleep \"$1\" ;; esac",
    ),
    ("uv", "exit 1"),
    ("claude", ":"),
    ("gh", ":"),
    (
        "uname",
        "read -r s < \"$T/system\"\n[ \"$1\" != -sm ] || s=\"$s x86_64\"\necho \"$s\"",
    ),
    (
        "cargo",
        "echo '   Compiling codeumbrella v0.0.0' >&2\necho cargo >> \"$T/calls\"",
    ),
];

const DOCKER: &str = r#"#!/bin/sh
echo "docker $*" >> "$T/calls"
[ ! -f "$T/nodaemon" ] || { echo 'Cannot connect to the Docker daemon' >&2; exit 1; }
"#;

/// Runs `install.sh` in a simulated terminal. It sends one answer for each
/// question. With the answer `^C`, or when the file `waits` comes, it sends
/// Ctrl-C. The last line of its output has the exit code.
const TERMINAL: &str = r"import fcntl, os, pty, re, select, signal, struct, sys, termios
script, folder, columns, answers = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4:]
pid, fd = pty.fork()
if not pid:
    # A test in the background gets a Ctrl-C that does nothing, and `bash` keeps that.
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 24, columns, 0, 0))
    os.execv('/bin/bash', ['bash', script])
out, sent, stopped = b'', 0, False
while True:
    if not stopped and os.path.exists(folder + '/waits'):
        os.write(fd, b'\x03')
        stopped = True
    if not select.select([fd], [], [], 0.1)[0]: continue
    try: part = os.read(fd, 65536)
    except OSError: break
    if not part: break
    out += part
    asked = out.rfind(b'[y/N]')
    if out.count(b'[y/N]') > sent and out.rfind(b'\x1b[?25h') > asked:
        word = answers[sent] if sent < len(answers) else ''
        os.write(fd, b'\x03' if word == '^C' else word.encode() + b'\n')
        sent += 1
code = os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1])
text = re.sub(r'\x1b\[[0-9;?]*[A-Za-z]', '', out.decode('utf-8', 'replace'))
print(text.replace('\r', ''))
print('questions', out.count(b'[y/N]'))
print('cursor', out.rfind(b'\x1b[?25h') >= out.rfind(b'\x1b[?25l'))
print('exit', code)
";

/// The sandbox of the workers refuses a new terminal, and the picture and the
/// questions need one. So these tests end there with a line. GitHub has a
/// terminal, so there it is an error.
#[allow(clippy::print_stderr)]
fn no_terminal() -> bool {
    let code = "import os, pty\npid, _ = pty.fork()\nif not pid: os._exit(0)\nos.waitpid(pid, 0)";
    let out = Command::new("python3").args(["-c", code]).output();
    let out = out.expect("start python3");
    if out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(std::env::var_os("CI").is_none(), "no terminal: {text}");
    eprintln!("skipped: this sandbox gives no terminal");
    true
}

/// A copy of the project with the install script, the monitoring files, a
/// small Hollis and the simulated commands. The home has a space and the
/// character `&` in its name.
struct Place {
    dir: common::TempDir,
}

impl Place {
    fn new(label: &str) -> Self {
        let dir = common::temp_folder(label);
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for folder in [
            "repo/monitoring/hollis",
            "repo/monitoring/grafana/dashboards",
            "repo/skills/codeumbrella",
            "bin",
            "a & b/.claude",
        ] {
            fs::create_dir_all(dir.join(folder)).expect("make a folder");
        }
        for file in [
            "install.sh",
            "monitoring/codeumbrella.hollis.plist",
            "monitoring/codeumbrella.metrics-exporter.plist",
            "monitoring/codeumbrella.monitoring.plist",
            "monitoring/hollis/switch",
            "monitoring/hollis/check_clicks.mjs",
            "monitoring/hollis/icon.png",
            "monitoring/hollis/sw.js",
            "monitoring/hollis/film.sh",
            "monitoring/hollis/frames.pack.gz",
        ] {
            fs::copy(root.join(file), dir.join("repo").join(file)).expect("copy a file");
        }
        let place = Self { dir };
        place.write("system", "Darwin\n");
        place.write(
            "repo/monitoring/hollis/server.py",
            "import os\nopen(os.environ['T'] + '/opened', 'w')\n",
        );
        place.write("repo/monitoring/hollis/hollis.html", "one\n");
        place.write(
            "repo/monitoring/grafana/dashboards/codeumbrella.json",
            "{}\n",
        );
        place.write(
            "repo/monitoring/hollis/setup",
            "#!/bin/sh\necho setup >> \"$T/calls\"\n",
        );
        place.runs("repo/monitoring/hollis/setup");
        place.write("bin/docker", DOCKER);
        place.runs("bin/docker");
        for (name, lines) in TOOLS {
            place.write(&format!("bin/{name}"), &format!("#!/bin/sh\n{lines}\n"));
            place.runs(&format!("bin/{name}"));
        }
        place.write("terminal.py", TERMINAL);
        place
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.dir.join(name), text).expect("write a file");
    }

    fn runs(&self, name: &str) {
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(self.dir.join(name), mode).expect("set the mode");
    }

    fn home(&self, name: &str) -> PathBuf {
        self.dir.join("a & b").join(name)
    }

    fn list(&self, label: &str) -> PathBuf {
        self.home(&format!("Library/LaunchAgents/{label}.plist"))
    }

    fn data(&self) -> PathBuf {
        self.home(".local/share/codeumbrella/hollis")
    }

    fn loaded(&self, label: &str) -> bool {
        self.dir.join(format!("loaded.{label}")).exists()
    }

    /// The person made a password file. It is a file of the test.
    fn password(&self) {
        fs::create_dir_all(self.home(".config/codeumbrella")).expect("make a folder");
        fs::write(self.home(".config/codeumbrella/grafana-password"), "test\n").expect("write");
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
        text.replace('\n', ", ")
            .trim_end_matches([',', ' '])
            .to_owned()
    }

    /// Runs the shell lines, with the switch as `$S` and the project as
    /// `$R`. It gives the output and the exit code.
    fn sh(&self, lines: &str) -> (String, i32) {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", lines]).env("T", &*self.dir);
        command.env("R", self.dir.join("repo"));
        command.env("S", self.dir.join("repo/monitoring/hollis/switch"));
        command.env("HOME", self.home(""));
        command.env("TMPDIR", &*self.dir);
        command.env("TERM", "xterm-256color");
        command.env("LANG", "en_US.UTF-8");
        for name in ["CI", "NO_COLOR", "LC_ALL", "LC_CTYPE", "COLORTERM"] {
            command.env_remove(name);
        }
        let path = format!("{}:/usr/bin:/bin", self.dir.join("bin").display());
        command.env("PATH", path);
        let out = command.output().expect("start a shell");
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        (text, out.status.code().unwrap_or(-1))
    }

    /// Runs `install.sh` in a terminal of 80 columns, with these answers.
    fn install(&self, answers: &str) -> String {
        let line = format!("python3 -B \"$T/terminal.py\" \"$R/install.sh\" \"$T\" 80 {answers}");
        self.sh(&line).0
    }
}

#[test]
fn with_no_picture_there_is_no_question_and_no_start() {
    if no_terminal() {
        return;
    }
    let p = Place::new("hollis-plain");
    let (text, code) = p.sh("\"$R/install.sh\" < /dev/null");
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("Hollis, the page with a voice, is off.") && text.contains("switch on"),
        "{text}"
    );
    assert!(
        !text.contains("[y/N]") && !text.contains('\u{1b}'),
        "{text}"
    );
    assert_eq!(p.calls(), "cargo");
    for more in ["NO_COLOR=1", "TERM=dumb", "CI=1", "LC_ALL=C"] {
        let line = format!("{more} python3 -B \"$T/terminal.py\" \"$R/install.sh\" \"$T\" 80");
        let text = p.sh(&line).0;
        assert!(
            text.contains("questions 0") && text.contains("exit 0"),
            "{more}: {text}"
        );
    }
    let text = p
        .sh("python3 -B \"$T/terminal.py\" \"$R/install.sh\" \"$T\" 59")
        .0;
    assert!(text.contains("questions 0"), "{text}");
    assert!(!p.list(HOLLIS).exists() && !p.list(EXPORTER).exists() && !p.data().exists());
}

#[test]
fn a_yes_and_a_yes_start_history_charts_and_hollis() {
    if no_terminal() {
        return;
    }
    let p = Place::new("hollis-yes-yes");
    p.password();
    let text = p.install("y y");
    assert!(
        text.contains("questions 2") && text.contains("exit 0"),
        "{text}"
    );
    assert!(text.contains("task texts of all runs"), "{text}");
    assert!(
        text.contains("Hollis is on. Your browser is open."),
        "{text}"
    );
    assert!(text.contains("cursor True"), "{text}");
    assert_eq!(
        p.calls(),
        "cargo, bootstrap codeumbrella.metrics-exporter, docker compose pull, \
         bootstrap codeumbrella.monitoring, setup, bootstrap codeumbrella.hollis"
    );
    assert!(p.dir.join("opened").exists(), "the page opens");
    let (args, code) =
        p.sh("plutil -extract ProgramArguments json -o - \"$HOME/Library/LaunchAgents/codeumbrella.metrics-exporter.plist\"");
    assert_eq!(code, 0, "{args}");
    assert!(
        args.ends_with("scripts\\/metrics-exporter\"]"),
        "no hidden project, no option: {args}"
    );
    // The same script again: nothing is new, and no question.
    let text = p.install("");
    assert!(
        text.contains("questions 0") && text.contains("Up to date."),
        "{text}"
    );
    assert_eq!(p.calls(), "cargo");
}

#[test]
fn a_no_is_kept_and_only_a_yes_starts() {
    if no_terminal() {
        return;
    }
    for word in ["n", "yess", "''"] {
        let p = Place::new("hollis-no");
        let text = p.install(&format!("{word} n"));
        assert!(
            text.contains("questions 2") && text.contains("Hollis stays off."),
            "{text}"
        );
        assert_eq!(p.calls(), "cargo", "{word}");
        assert!(!p.list(HOLLIS).exists() && !p.list(EXPORTER).exists());
        let text = p.install("y y");
        assert!(text.contains("questions 0"), "{text}");
        assert_eq!(p.calls(), "cargo");
    }
    let p = Place::new("hollis-yes-no");
    p.password();
    let text = p.install("y n");
    assert!(text.contains("Hollis is on."), "{text}");
    assert!(!p.calls().contains("docker"));
    assert!(p.loaded(EXPORTER) && p.loaded(HOLLIS) && !p.list(CHARTS).exists());
    assert!(p.install("y y").contains("questions 0"));
    assert!(!p.calls().contains("docker"));
}

#[test]
fn what_is_on_already_is_not_changed_and_not_asked() {
    if no_terminal() {
        return;
    }
    let p = Place::new("hollis-already");
    p.password();
    let (text, code) = p.sh("\"$S\" on && \"$S\" charts");
    assert_eq!(code, 0, "{text}");
    for label in [HOLLIS, EXPORTER, CHARTS] {
        let text = fs::read_to_string(p.list(label)).expect("read the list");
        fs::write(p.list(label), text + "<!-- a line of the person -->\n").expect("write");
    }
    let lists = || [HOLLIS, EXPORTER, CHARTS].map(|l| fs::read_to_string(p.list(l)).ok());
    let before = lists();
    // Hollis starts one time with his changed list. After that, nothing changes.
    assert_eq!(p.sh("\"$S\" on").1, 0);
    p.calls();
    let text = p.install("");
    assert!(
        text.contains("questions 0") && text.contains("exit 0"),
        "{text}"
    );
    assert_eq!(p.calls(), "cargo");
    let (text, code) = p.sh("\"$R/install.sh\" < /dev/null");
    assert!(code == 0 && text.contains("newest version"), "{text}");
    assert_eq!(lists(), before);
}

#[test]
fn a_hidden_project_stays_hidden() {
    let p = Place::new("hollis-hidden");
    let (text, code) = p.sh(
        "mkdir -p \"$HOME/.local/share/codeumbrella\" && python3 -c '
import os, sqlite3
c = sqlite3.connect(os.environ[\"HOME\"] + \"/.local/share/codeumbrella/metrics.db\")
c.execute(\"create table projects (path text, hide_text integer)\")
c.executemany(\"insert into projects values (?, ?)\", [(\"/x/secret one\", 1), (\"/x/open\", 0)])
c.commit()' && \"$S\" history",
    );
    assert_eq!(code, 0, "{text}");
    let (args, _) =
        p.sh("plutil -extract ProgramArguments json -o - \"$HOME/Library/LaunchAgents/codeumbrella.metrics-exporter.plist\"");
    assert!(args.ends_with("\"--hide-text\",\"secret one\"]"), "{args}");
}

#[test]
fn an_error_of_a_part_is_shown_and_does_not_stop_the_install() {
    if no_terminal() {
        return;
    }
    let p = Place::new("hollis-exporter-error");
    p.write("bad.codeumbrella.metrics-exporter", "");
    let text = p.install("y n");
    assert!(text.contains("exit 0"), "{text}");
    assert!(
        text.contains("It did not start. The cause is in") && text.contains("history.log"),
        "{text}"
    );
    assert!(text.contains("Hollis is on."), "{text}");
    assert!(text.contains("Bootstrap failed: 5"), "{text}");
    assert!(!p.list(EXPORTER).exists() && p.loaded(HOLLIS));

    let p = Place::new("hollis-bad-database");
    let (text, code) = p.sh(
        "mkdir -p \"$HOME/.local/share/codeumbrella\" && echo no > \"$HOME/.local/share/codeumbrella/metrics.db\" && \"$S\" history",
    );
    assert!(
        code == 1 && text.contains("cannot read which projects"),
        "{text}"
    );
    assert!(!p.list(EXPORTER).exists() && !p.calls().contains("bootstrap"));

    let p = Place::new("hollis-charts-address");
    p.password();
    p.write("busy.3000", "");
    let text = p.install("n y");
    assert!(
        text.contains("process 4242") && text.contains("exit 0"),
        "{text}"
    );
    assert_eq!(p.calls(), "cargo");
    assert!(!p.list(CHARTS).exists());

    let p = Place::new("hollis-docker-error");
    p.password();
    p.write("nodaemon", "");
    let text = p.install("n y");
    assert!(text.contains("exit 0"), "{text}");
    assert!(
        text.contains("Cannot connect to the Docker daemon") && text.contains("charts.log"),
        "{text}"
    );
    assert!(!p.list(CHARTS).exists());
}

#[test]
fn charts_wait_for_the_password_of_the_person() {
    if no_terminal() {
        return;
    }
    let p = Place::new("hollis-password");
    let text = p.install("n y");
    assert!(
        text.contains("do step 1 of monitoring/README.md") && text.contains("exit 0"),
        "{text}"
    );
    assert_eq!(p.calls(), "cargo");
    p.password();
    let text = p.install("");
    assert!(text.contains("questions 0"), "{text}");
    assert!(p.loaded(CHARTS) && p.loaded(EXPORTER), "{text}");
    // The person turns the charts off: no install starts them again.
    fs::remove_file(p.list(CHARTS)).expect("remove a file");
    fs::remove_file(p.dir.join(format!("loaded.{CHARTS}"))).expect("remove a file");
    p.calls();
    assert_eq!(p.sh("\"$R/install.sh\" < /dev/null").1, 0);
    assert_eq!(p.calls(), "cargo");
}

#[test]
fn ctrl_c_leaves_the_terminal_and_no_half_install() {
    if no_terminal() {
        return;
    }
    let p = Place::new("hollis-ctrl-c");
    let text = p.install("'^C'");
    assert!(
        text.contains("Stopped by you") && text.contains("exit 130"),
        "{text}"
    );
    assert!(text.contains("cursor True"), "{text}");
    assert_eq!(p.calls(), "");
    assert!(!p.data().exists());
    // In the start of the history: its list goes away again.
    p.write("slow.codeumbrella.metrics-exporter", "");
    let text = p.install("y n");
    assert!(text.contains("exit 130"), "{text}");
    assert!(!p.list(EXPORTER).exists() && !p.loaded(EXPORTER), "{text}");
    // In the change to a new version: the version from before comes back.
    fs::remove_file(p.dir.join("waits")).expect("remove a file");
    assert_eq!(p.sh("\"$S\" on").1, 0);
    p.write("repo/monitoring/hollis/hollis.html", "two\n");
    p.write("slow.codeumbrella.hollis", "");
    let text = p.install("n");
    assert!(text.contains("exit 130"), "{text}");
    assert_eq!(p.page(), "one\n", "{text}");
    assert!(p.list(HOLLIS).exists() && p.loaded(HOLLIS), "{text}");
}

#[test]
fn an_update_starts_hollis_again_only_after_a_change() {
    let p = Place::new("hollis-update");
    assert_eq!(p.sh("\"$S\" on").1, 0);
    fs::write(p.data().join("events"), "data").expect("write data");
    p.calls();
    let (text, _) = p.sh("\"$S\" on");
    assert!(text.contains("newest version"), "{text}");
    assert_eq!(p.calls(), "");
    p.write("repo/monitoring/hollis/hollis.html", "two\n");
    assert_eq!(p.sh("\"$S\" on").1, 0);
    // The address is never free: no stop between the two versions.
    assert_eq!(p.calls(), "setup, kickstart codeumbrella.hollis");
    assert_eq!(p.page(), "two\n");
    assert!(p.data().join("events").exists());
    // A change of the person in the list counts, also with no new version.
    let list = fs::read_to_string(p.list(HOLLIS)).expect("read the list");
    let hides = list.replace(
        "app/server.py</string>",
        "app/server.py</string><string>--hide-text=a</string>",
    );
    fs::write(p.list(HOLLIS), hides).expect("write the list");
    assert_eq!(p.sh("\"$S\" on").1, 0);
    assert_eq!(
        p.calls(),
        "setup, bootout codeumbrella.hollis, bootstrap codeumbrella.hollis"
    );
    assert_eq!(p.sh("\"$S\" on").1, 0);
    assert_eq!(p.calls(), "");
    // The list of an earlier version gets the address. Its other lines stay.
    let new = fs::read_to_string(p.list(HOLLIS)).expect("read the list");
    let (start, rest) = new.split_once("<key>Sockets</key>").expect("no address");
    let end = rest.split_once("<key>RunAtLoad</key>").expect("no start").1;
    let old = format!("{start}<key>Mine</key><true/><key>RunAtLoad</key>{end}");
    fs::write(p.list(HOLLIS), old).expect("write the list");
    p.write("repo/monitoring/hollis/hollis.html", "three\n");
    assert_eq!(p.sh("\"$S\" on").1, 0);
    assert_eq!(
        p.calls(),
        "setup, bootout codeumbrella.hollis, bootstrap codeumbrella.hollis"
    );
    let new = fs::read_to_string(p.list(HOLLIS)).expect("read the list");
    assert!(new.contains("8851") && new.contains("Mine"), "{new}");
}

#[test]
fn a_bad_new_version_brings_the_version_from_before_back() {
    let p = Place::new("hollis-bad");
    p.write("bad.codeumbrella.hollis", "");
    let (text, code) = p.sh("\"$S\" on");
    assert_eq!(code, 1, "{text}");
    assert!(!p.list(HOLLIS).exists() && !p.data().join("app").exists());
    assert_eq!(p.sh("\"$S\" on").1, 0);
    p.write("repo/monitoring/hollis/hollis.html", "two\n");
    p.write("bad.codeumbrella.hollis", "");
    let (text, code) = p.sh("\"$S\" on");
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("from before is on again"), "{text}");
    assert_eq!(p.page(), "one\n");
    assert!(p.list(HOLLIS).exists() && p.loaded(HOLLIS));
}

#[test]
fn a_used_address_or_a_bad_download_is_told() {
    if no_terminal() {
        return;
    }
    let p = Place::new("hollis-busy");
    p.write("busy.8851", "");
    let (text, code) = p.sh("\"$S\" on");
    assert!(code == 1 && text.contains("process 4242"), "{text}");
    assert!(!p.list(HOLLIS).exists() && !p.calls().contains("bootstrap"));
    fs::remove_file(p.dir.join("busy.8851")).expect("remove a file");
    p.write("repo/monitoring/hollis/setup", "#!/bin/sh\nexit 1\n");
    let text = p.install("y n");
    assert!(
        text.contains("You can type to Hollis. The voice is not there."),
        "{text}"
    );
    assert!(
        text.contains("The download of the ears and the voice stopped."),
        "{text}"
    );
    assert!(!text.contains("hear a hello"), "{text}");
}

#[test]
fn off_keeps_the_data_and_no_other_system_gets_hollis() {
    if no_terminal() {
        return;
    }
    let p = Place::new("hollis-off");
    assert_eq!(p.sh("\"$S\" on").1, 0);
    fs::write(p.data().join("events"), "data").expect("write data");
    assert_eq!(p.sh("\"$S\" off").1, 0);
    assert!(!p.list(HOLLIS).exists() && !p.loaded(HOLLIS));
    assert!(!p.data().join("app").exists() && p.data().join("events").exists());
    p.write("system", "Linux\n");
    p.calls();
    let text = p.install("y y");
    assert!(
        text.contains("questions 0") && !text.contains("Hollis"),
        "{text}"
    );
    assert_eq!(p.sh("\"$S\" on").1, 1);
    assert_eq!(p.calls(), "cargo");
}
