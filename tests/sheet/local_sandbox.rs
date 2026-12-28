//! A test of the walls of a local check with the actual `sandbox-exec` of
//! macOS. No sandbox can start in a sandbox. So the test skips itself in the
//! sandbox of a worker.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::local_checks::{LOCAL, Local};
use crate::merge_checks::base;

use std::fs;
use std::net::TcpListener;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The check. It tells for each wall if it is open. One `perl` command is the
/// server and its client. The computer selects a free number for the server,
/// so no second test can take that number. The client connects before the
/// server accepts, so no wait is necessary.
const CHECK: &str = r#"w() { if "$@" > /dev/null 2>&1; then echo open; else echo shut; fi; }
echo "copy: $(w touch made.txt)"
echo "temp: $(w touch "$TMPDIR/made.txt")"
echo "other folder: $(w touch 'BASE/made.txt')"
echo "home file: $(w cat "$HOME/plain.txt")"
echo "secret: $(w cat "$HOME/.ssh/id")"
echo "socket: $(w /usr/bin/nc -w 2 -U 'SOCKET')"
echo "names: $(w python3 -I 'BASE/look.py' com.apple.system.notification_center)"
echo "keychain: $(w python3 -I 'BASE/look.py' com.apple.SecurityServer)"
echo "user keychain: $(w python3 -I 'BASE/look.py' com.apple.securityd.xpc)"
echo "client: $(w /usr/bin/nc -z -w 5 127.0.0.1 PORT)"
echo "internet: $(w /usr/bin/nc -z -w 5 1.1.1.1 443)"
/usr/bin/perl -MIO::Socket::INET -e '
$s = IO::Socket::INET->new(Listen => 1, LocalAddr => "127.0.0.1") or die;
$c = IO::Socket::INET->new(PeerAddr => "127.0.0.1", PeerPort => $s->sockport)
  or die;
$p = $s->accept or die;
print $c "hello\n";
close $c;
print <$p>;
' > got.txt || :
echo "server: $(cat got.txt)"
"#;

/// Asks macOS for the system service with this name. The exit code is 0 only
/// if macOS gives the service. It reads no key, so no window opens.
const LOOK: &str = r#"import ctypes, sys
lib = ctypes.CDLL(None)
own = ctypes.c_uint.in_dll(lib, "bootstrap_port")
found = ctypes.c_uint()
name = sys.argv[1].encode()
code = lib.bootstrap_look_up(own, name, ctypes.byref(found))
sys.exit(0 if code == 0 else 1)
"#;

/// Tells if this computer can start a sandbox at this time.
fn can_start() -> bool {
    let mut command = Command::new("/usr/bin/sandbox-exec");
    command.args(["-p", "(version 1)(allow default)", "/usr/bin/true"]);
    command.output().is_ok_and(|o| o.status.success())
}

/// Makes a home folder with a secret and a file that is no secret.
fn home(folder: &Path) -> PathBuf {
    let home = folder.join("home");
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(home.join(".ssh/id"), "a key\n").unwrap();
    fs::write(home.join("plain.txt"), "x\n").unwrap();
    home
}

#[test]
#[allow(clippy::print_stderr)]
fn the_actual_sandbox_has_its_walls() {
    if !can_start() {
        eprintln!("skipped: no sandbox can start here");
        return;
    }
    let mut local = Local::with_home(LOCAL, home);
    let folder = base(&local.flow);
    fs::remove_file(folder.join("bin/sandbox-exec")).unwrap();
    // With no sandbox, macOS gives the service of the keychain.
    let look = folder.join("look.py");
    fs::write(&look, LOOK).unwrap();
    let mut python = Command::new("python3");
    python.arg("-I").arg(&look).arg("com.apple.SecurityServer");
    let status = python.status().unwrap();
    assert!(status.success(), "no service of the keychain: {status}");
    // The path of a socket has about 100 characters at the maximum.
    let short = common::temp_folder("s");
    let socket = short.join("s");
    let server = UnixListener::bind(&socket).unwrap();
    server.set_nonblocking(true).unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = tcp.local_addr().unwrap().port();
    let command = CHECK
        .replace("BASE", &folder.display().to_string())
        .replace("SOCKET", &socket.display().to_string())
        .replace("PORT", &port.to_string());
    local.check("walls", &command);
    local.ask();
    let note = local.question();
    let log = local.log("walls");
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}\n{log}");
    for line in [
        "copy: open",
        "temp: open",
        "other folder: shut",
        "home file: open",
        "secret: shut",
        "socket: shut",
        "names: open",
        "keychain: shut",
        "user keychain: shut",
        "client: open",
        "internet: shut",
        "server: hello",
    ] {
        assert!(log.lines().any(|l| l == line), "no {line}: {log}");
    }
    assert!(server.accept().is_err(), "the check got to the socket");
    let made = folder.join("made.txt").exists();
    assert!(!made, "the check wrote into a different folder");
}
