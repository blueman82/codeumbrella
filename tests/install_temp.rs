//! Tests of the temp folder of `install.sh`. The script makes the folder
//! in `TMPDIR`. It removes the folder at its end, also after an error.
//! It removes no other folder, and a removal with an error prints nothing.

#![cfg(all(target_os = "macos", target_arch = "aarch64"))]
#![deny(clippy::let_underscore_must_use)]

#[allow(dead_code)]
mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// A simulated tool that does nothing.
const NOTHING: &str = "#!/bin/sh\nexit 0\n";

/// A simulated `curl`. It writes its words into the file `$LOG`. Then it
/// runs the curl of the computer.
const CURL: &str = r#"#!/bin/sh
echo "$*" >> "$LOG"
exec /usr/bin/curl "$@"
"#;

/// Makes the commit of the folder `repo`, and the store with its tag.
const STORE: &str = "set -e
cd repo
git init -q
git add .
git -c user.name=t -c user.email=t@t.t commit -q -m t
cd ..
git clone -q --bare repo store
git -C store tag v7.8.9 HEAD
";

/// Puts the two release files into the store, at the address of GitHub.
const PACK: &str = r#"set -e
d=store/releases/download/v7.8.9
f=codeumbrella-7.8.9-aarch64-apple-darwin.tar.gz
mkdir -p pack "$d"
cp "$PACKED" pack/codeumbrella
tar -czf "$d/$f" -C pack codeumbrella
(cd "$d" && shasum -a 256 "$f") > "$d/$f.sha256"
"#;

/// Makes the checksum file of the store bad.
const BAD_SUM: &str = "sed -i.x 's/^..../0000/' store/releases/download/*/*.sha256\n";

/// Puts a release into the store with a command that does not run.
const BAD_COMMAND: &str = r#"set -e
d=store/releases/download/v7.8.9
f=codeumbrella-7.8.9-aarch64-apple-darwin.tar.gz
mkdir -p pack "$d"
printf '#!/bin/sh\nexit 1\n' > pack/codeumbrella
chmod +x pack/codeumbrella
tar -czf "$d/$f" -C pack codeumbrella
(cd "$d" && shasum -a 256 "$f") > "$d/$f.sha256"
"#;

/// Makes a file in the place of the folder `.cargo` of the home.
const NO_BIN: &str = ": > home/.cargo\n";

/// Makes the folder of the command with no write permission.
const LOCKED_BIN: &str = "mkdir -p home/.cargo/bin
chmod 555 home/.cargo/bin
";

/// Makes the folder of a second install, with a file, in the temp folder
/// of the script. Its name has the shape of a name of `mktemp`.
const OTHER: &str = "mkdir tmp/codeumbrella.abcdef
echo data > tmp/codeumbrella.abcdef/file
";

/// The name of the folder of the second install.
const OTHER_NAME: &str = "codeumbrella.abcdef";

/// The standard output of a good install, with `DIR` for the test folder.
/// These are the exact lines of the script. The last line has the exit
/// code.
const GOOD: &str = "Tools: git, gh and an AI tool found.
Download of the built command for this commit: found. Checksum: OK.
The codeumbrella command is installed in DIR/home/.cargo/bin.
Your shell does not find the codeumbrella command. Add DIR/home/.cargo/bin to your PATH.
The chat command /codeumbrella is in DIR/home/.claude/skills.
Complete. In a project, type /codeumbrella and your task.
Keep this folder where it is: the chat command is a link to it.
exit 0";

/// Puts a simulated `rm` before the `rm` of the computer. It prints a
/// line on the two outputs. It removes nothing and gives an error.
const BAD_RM: &str = r"printf '#!/bin/sh\necho rm noise\necho rm noise >&2\nexit 1\n' > bin/rm
chmod +x bin/rm
";

/// Runs the script. Then it prints `exit` and the exit code of the script.
const SCRIPT: &str = "./install.sh\necho \"exit $?\"\n";

/// Runs shell lines in `cwd`. The home, the temp folder and the tools
/// are in `dir`. It gives the output and the result.
fn sh(dir: &Path, cwd: &Path, lines: &str) -> (String, bool) {
    let path = format!("{}:/usr/bin:/bin", dir.join("bin").display());
    let store = format!("file://{}/store", dir.display());
    let mut command = Command::new("/bin/sh");
    command.args(["-c", lines]).current_dir(cwd);
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("TMPDIR", dir.join("tmp"));
    command.env("PATH", path);
    command.env("LOG", dir.join("curl.log"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.env("PACKED", env!("CARGO_BIN_EXE_codeumbrella"));
    command.env("CODEUMBRELLA_STORE", store);
    let out = command.output().expect("start a shell");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (text, out.status.success())
}

/// Runs a copy of `install.sh` in a new git folder with a store. The
/// lines of `extra` run in the test folder before the script. It gives
/// the guard of the test folder and the output of the script. That
/// output has a line with `exit` and the exit code.
fn install(name: &str, extra: &str) -> (common::TempDir, String) {
    let dir = common::temp_folder(name);
    for folder in ["repo", "bin", "tmp", "home/.claude"] {
        fs::create_dir_all(dir.join(folder)).expect("make a folder");
    }
    for (tool, body) in [("gh", NOTHING), ("claude", NOTHING), ("curl", CURL)] {
        let path = dir.join("bin").join(tool);
        fs::write(&path, body).expect("write a tool");
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&path, mode).expect("set the mode");
    }
    let repo = dir.join("repo");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh");
    fs::copy(script, repo.join("install.sh")).expect("copy install.sh");
    let toml = "[package]\nname = \"fixture\"\nversion = \"7.8.9\"\n";
    fs::write(repo.join("Cargo.toml"), toml).expect("write Cargo.toml");
    let (text, ok) = sh(&dir, &dir, STORE);
    assert!(ok, "store: {text}");
    let (text, ok) = sh(&dir, &dir, extra);
    assert!(ok, "before the script: {text}");
    let (text, _) = sh(&dir, &repo, SCRIPT);
    (dir, text)
}

/// The text of the file in the folder of a second install. With no such
/// file, it gives the error.
fn other(dir: &Path) -> String {
    let path = dir.join("tmp").join(OTHER_NAME).join("file");
    fs::read_to_string(path).unwrap_or_else(|e| e.to_string())
}

/// The output of the script, with `DIR` for the path of the test folder.
fn plain(dir: &Path, text: &str) -> String {
    text.replace(&dir.display().to_string(), "DIR")
}

/// The standard output of the script. Its last line has `exit` and the
/// exit code. In `text`, the error output comes after that line.
fn standard(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.lines() {
        lines.push(line);
        if line.starts_with("exit ") {
            break;
        }
    }
    lines.join("\n")
}

/// The names in the temp folder of the script that start with
/// `codeumbrella`.
fn kept(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir.join("tmp")).expect("read tmp");
    let mut names = Vec::new();
    for entry in entries {
        let name = entry.expect("read an entry").file_name();
        let name = name.to_string_lossy().into_owned();
        if name.starts_with("codeumbrella") {
            names.push(name);
        }
    }
    names
}

/// The words of each start of the simulated `curl`.
fn curl_words(dir: &Path) -> String {
    fs::read_to_string(dir.join("curl.log")).expect("read curl.log")
}

#[test]
fn install_script_makes_its_temp_folder_in_tmpdir() {
    let (dir, text) = install("install-temp", "");
    assert!(text.contains("has no file of the built command"), "{text}");
    let words = curl_words(&dir);
    let wanted = format!("-o {}/codeumbrella.", dir.join("tmp").display());
    assert!(words.contains(&wanted), "no {wanted} in: {words}");
}

#[test]
fn install_script_removes_its_temp_folder_when_the_release_has_no_file() {
    let (dir, text) = install("install-no-file", "");
    assert!(text.contains("has no file of the built command"), "{text}");
    assert_eq!(kept(&dir), Vec::<String>::new(), "{text}");
}

/// The standard output is the exact lines of the script, so a new line
/// of the removal gives a bad result.
#[test]
fn install_script_removes_its_temp_folder_after_a_good_install() {
    let (dir, text) = install("install-good", PACK);
    assert_eq!(plain(&dir, &standard(&text)), GOOD, "{text}");
    let command = dir.join("home/.cargo/bin/codeumbrella");
    assert!(command.is_file(), "no installed command: {text}");
    assert_eq!(kept(&dir), Vec::<String>::new(), "{text}");
}

#[test]
fn install_script_removes_its_temp_folder_after_a_bad_checksum() {
    let lines = format!("{PACK}{BAD_SUM}");
    let (dir, text) = install("install-bad-sum", &lines);
    let cause = "the checksum of the downloaded file does not agree";
    assert!(text.contains(cause), "{text}");
    assert_eq!(kept(&dir), Vec::<String>::new(), "{text}");
}

#[test]
fn install_script_removes_its_temp_folder_when_the_command_does_not_run() {
    let (dir, text) = install("install-bad-command", BAD_COMMAND);
    let cause = "the downloaded command does not run on this computer";
    assert!(text.contains(cause), "{text}");
    assert_eq!(kept(&dir), Vec::<String>::new(), "{text}");
}

#[test]
fn install_script_removes_its_temp_folder_with_no_command_folder() {
    let lines = format!("{PACK}{NO_BIN}");
    let (dir, text) = install("install-no-bin", &lines);
    assert!(text.contains("cannot make the folder"), "{text}");
    assert_eq!(kept(&dir), Vec::<String>::new(), "{text}");
}

#[test]
fn install_script_removes_its_temp_folder_when_the_copy_is_bad() {
    let lines = format!("{PACK}{LOCKED_BIN}");
    let (dir, text) = install("install-locked-bin", &lines);
    assert!(text.contains("cannot put the command into"), "{text}");
    assert_eq!(kept(&dir), Vec::<String>::new(), "{text}");
}

#[test]
fn install_script_keeps_the_folder_of_a_second_install() {
    let lines = format!("{PACK}{OTHER}");
    let (dir, text) = install("install-other", &lines);
    assert!(text.contains("Checksum: OK"), "{text}");
    assert!(text.contains("\nexit 0\n"), "{text}");
    assert_eq!(kept(&dir), [OTHER_NAME], "{text}");
    assert_eq!(other(&dir), "data\n", "{text}");
}

#[test]
fn install_script_keeps_the_folder_of_a_second_install_after_an_error() {
    let (dir, text) = install("install-other-error", OTHER);
    assert!(text.contains("has no file of the built command"), "{text}");
    assert_eq!(kept(&dir), [OTHER_NAME], "{text}");
    assert_eq!(other(&dir), "data\n", "{text}");
}

/// The simulated `rm` removes nothing, so the folder of the script stays.
/// The standard output and the exit code are the same as with a good
/// removal. No output has the line of the simulated `rm`.
#[test]
fn a_removal_with_an_error_prints_nothing_after_a_good_install() {
    let (first, base) = install("install-rm-good", PACK);
    assert!(base.contains("Checksum: OK"), "{base}");
    assert!(base.contains("\nexit 0\n"), "{base}");
    let lines = format!("{PACK}{BAD_RM}");
    let (second, text) = install("install-rm-bad", &lines);
    assert_eq!(kept(&second).len(), 1, "no simulated rm: {text}");
    assert!(!text.contains("rm noise"), "{text}");
    let wanted = plain(&first, &standard(&base));
    assert_eq!(plain(&second, &standard(&text)), wanted, "{text}");
}

/// The simulated `rm` removes nothing, so the folder of the script stays.
/// The standard output and the exit code are the same as with a good
/// removal. No output has the line of the simulated `rm`.
#[test]
fn a_removal_with_an_error_prints_nothing_after_an_error() {
    let (first, base) = install("install-rm-error", "");
    assert!(base.contains("has no file of the built command"), "{base}");
    let (second, text) = install("install-rm-bad-error", BAD_RM);
    assert_eq!(kept(&second).len(), 1, "no simulated rm: {text}");
    assert!(!text.contains("rm noise"), "{text}");
    let wanted = plain(&first, &standard(&base));
    assert_eq!(plain(&second, &standard(&text)), wanted, "{text}");
}
