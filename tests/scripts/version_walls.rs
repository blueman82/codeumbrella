//! Tests of the walls of `scripts/set-version`: a setting for signatures, a
//! file name or a setting name with a backslash, and a `.git` folder. The last
//! part tests that a `plugin.json` keeps each other version. Real git, no
//! worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const HISTORY: &str = "docs/decisions.md";
const MASTER: &str = "refs/remotes/origin/master";

/// The decisions of master. The run adds a second entry D2.
const ENTRIES: &str = "# Decisions

## D1. One

The first text.

## D2. Master

The text of master.
";

/// The git settings of the person.
const PERSON: &str = "[user]\n\tname = t\n\temail = t@t\n";

/// A simulated `gpg`. It makes the file `mark`.
const GPG: &str = "#!/bin/sh\ntouch \"$CU_DATA/mark\"\n";

/// The lines of a signature in a commit. The simulated `gpg` does not read it.
const SIGNATURE: &str = concat!(
    "gpgsig -----BEGIN PGP SIGNATURE-----\n",
    " \n x\n",
    " -----END PGP SIGNATURE-----\n"
);

/// File names of the run. `echo` of `sh` on macOS changes each one.
const NAMES: [&str; 5] = [
    r"docs/a\tb.md",
    r"docs/b\cc.md",
    r"docs/c\\d.md",
    r"docs/e\0101.md",
    r"tests/f\nb.rs",
];

/// The lines of the script about the files in `NAMES`.
const SAID: &str = r"set-version: docs/decisions.md: D2 -> D3
set-version: changed docs/a\tb.md
set-version: changed docs/b\cc.md
set-version: changed docs/c\\d.md
set-version: changed docs/e\0101.md
set-version: not changed, below tests/: tests/f\nb.rs";

/// Setting names of a worker. `echo` of `sh` on macOS changes each one.
const SETTINGS: [&str; 5] = [
    r"filter.a\tb.clean",
    r"filter.c\\d.clean",
    r"filter.e\0101.clean",
    r"filter.f\nb.clean",
    r"filter.b\cc.clean",
];

/// The two files with the version number in a JSON text.
const PLUGINS: [&str; 2] = [".claude-plugin/plugin.json", ".codex-plugin/plugin.json"];

/// Texts of a `plugin.json`. `NUMBER` is the version number of the project.
/// Each other text must stay, also a different version with the same number.
const LAYOUTS: [&str; 6] = [
    r#"{
  "version": "NUMBER",
  "engine": {
    "version": "0.7.3"
  }
}
"#,
    r#"{
  "servers": [
    {
      "version": "0.7.3"
    }
  ],
  "version": "NUMBER"
}
"#,
    // The nested version has the two spaces of a usual first level.
    r#"{
"engine": {
  "version": "0.7.3"
},
"version": "NUMBER"
}
"#,
    r#"{"engine":{"version":"0.7.3"},"version":"NUMBER","id":"0.7.3"}
"#,
    // Brackets and quotation marks in a value are only text.
    r#"{
  "description": "a { \" [ \"version\": \"0.7.3\"",
  "mark": "\\",
  "note": "version",
  "version": "NUMBER",
  "last": "0.7.3 }"
}
"#,
    // The last line has no line end.
    "{\r\n  \"version\": \"NUMBER\"\r\n}",
];

/// The decisions of the run, with its own entry at `number`.
fn decisions(number: u32) -> String {
    format!("{ENTRIES}\n## D{number}. The run\n\nThe text of the run.\n")
}

/// The output text of a command with a good result.
fn text_of(out: &Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The work copy of a run after a merge of master.
struct Project {
    top: common::TempDir,
    work: PathBuf,
}

impl Project {
    /// Master has one commit. The run adds its entry D2 and the `files`, each
    /// one with the mark D2.
    fn new(files: &[&str]) -> Self {
        let top = common::temp_folder("version-walls");
        let work = top.join("work");
        let project = Self { top, work };
        project.settings("");
        let own = "name = \"codeumbrella\"\nversion = \"0.7.3\"\n";
        let plugin = "{\n  \"version\": \"0.7.3\"\n}\n";
        for (name, text) in [
            ("Cargo.toml", own),
            ("Cargo.lock", own),
            (".claude-plugin/plugin.json", plugin),
            (".codex-plugin/plugin.json", plugin),
            ("CHANGELOG.md", "## [Unreleased]\n"),
            (HISTORY, ENTRIES),
        ] {
            project.put(name, text);
        }
        project.git(&["init", "--quiet", "-b", "codeumbrella/run-1"]);
        project.commit();
        project.git(&["update-ref", MASTER, "HEAD"]);
        project.put(HISTORY, &decisions(2));
        for name in files {
            project.put(name, "Rule D2.\n");
        }
        project.commit();
        project
    }

    /// Writes the git settings of the person, with the lines `more`.
    fn settings(&self, more: &str) {
        let path = self.top.join("settings");
        fs::write(path, format!("{PERSON}{more}")).unwrap();
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.work.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        let text = fs::read_to_string(self.work.join(name));
        text.unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    /// Starts a command in the work copy with the settings of the person.
    fn start(&self, name: &str, args: &[&str]) -> Output {
        let mut command = Command::new(name);
        command.args(args).current_dir(&self.work);
        command.env("CU_DATA", self.top.path());
        command.env("GIT_CONFIG_GLOBAL", self.top.join("settings"));
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        common::output(&mut command)
    }

    fn git(&self, args: &[&str]) -> String {
        text_of(&self.start("git", args))
    }

    /// Starts git with `text` as its input.
    fn give(&self, args: &[&str], text: &str) -> String {
        fs::write(self.top.join("input"), text).unwrap();
        let line = "exec git \"$@\" < \"$CU_DATA/input\"";
        let mut all = vec!["-c", line, "sh"];
        all.extend(args);
        text_of(&self.start("sh", &all))
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "-m", "change"]);
    }

    /// Gives the person the setting that shows signatures, with the simulated
    /// `gpg`. Gives the path of the file that this `gpg` makes.
    fn show_signatures(&self) -> PathBuf {
        let gpg = common::put_tool(&self.top, "gpg", GPG);
        let gpg = gpg.display();
        let log = "[log]\n\tshowSignature = true\n";
        self.settings(&format!("{log}[gpg]\n\tprogram = {gpg}\n"));
        self.top.join("mark")
    }

    /// Puts a commit with the files of `tree` on master. Gives its id.
    fn master_gets(&self, tree: &str) -> String {
        let new = ["commit-tree", tree, "-p", MASTER, "-m", "forged"];
        let commit = self.git(&new);
        self.git(&["update-ref", MASTER, &commit]);
        commit
    }

    /// Gives the commit of master a signature.
    fn sign(&self) {
        let text = self.git(&["cat-file", "commit", MASTER]);
        let (head, message) = text.split_once("\n\n").unwrap();
        let signed = format!("{head}\n{SIGNATURE}\n{message}\n");
        let write = ["hash-object", "-t", "commit", "-w", "--stdin"];
        let commit = self.give(&write, &signed);
        self.git(&["update-ref", MASTER, &commit]);
    }

    /// Adds the file `name` to master. Git does not check the name here, but
    /// it refuses a `.git` folder in the index. Gives the id of the file.
    fn forge(&self, name: &str) -> String {
        let write = ["hash-object", "-w", "--stdin"];
        let file = self.give(&write, "Master.\n");
        let mut entry = format!("100644 blob {file}");
        let mut rest = name;
        while let Some((folder, last)) = rest.rsplit_once('/') {
            let tree = self.give(&["mktree"], &format!("{entry}\t{last}\n"));
            entry = format!("040000 tree {tree}");
            rest = folder;
        }
        let top = self.git(&["ls-tree", MASTER]);
        let all = format!("{top}\n{entry}\t{rest}\n");
        let tree = self.give(&["mktree"], &all);
        self.master_gets(&tree);
        file
    }

    fn script(&self) -> Output {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/set-version");
        self.start("sh", &[script, self.work.to_str().unwrap()])
    }

    /// The commit and the open changes of the work copy.
    fn look(&self) -> [String; 2] {
        let asks = [["rev-parse", "HEAD"], ["status", "--porcelain"]];
        asks.map(|ask| self.git(&ask))
    }

    /// The script stops with the full `line` in its error. It changes nothing.
    fn stops(&self, line: &str) {
        let before = self.look();
        let out = self.script();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.lines().any(|l| l == line), "no {line}: {error}");
        assert_eq!(self.look(), before, "the work copy changed");
    }
}

// ---------------------------------------------------------------------
// The setting for signatures
// ---------------------------------------------------------------------

/// The first `git log` shows that the setting starts `gpg` in this setup.
#[test]
fn a_setting_of_the_person_for_signatures_starts_no_command() {
    let project = Project::new(&[]);
    project.sign();
    let mark = project.show_signatures();
    let shown = project.git(&["log", "--format=%H", MASTER]);
    assert!(mark.exists(), "the setting starts no command: {shown}");
    fs::remove_file(&mark).unwrap();
    let out = project.script();
    assert!(out.status.success(), "{out:?}");
    assert!(!mark.exists(), "the command started: {out:?}");
    let toml = project.read("Cargo.toml");
    assert!(toml.contains("\"0.7.4\""), "{toml}");
}

/// A worker can put a signed commit in the place of `Cargo.toml` on master.
/// The first `git show` shows that a read of that place can start `gpg`. The
/// last part has the signed commit only in an earlier commit of master.
#[test]
fn a_commit_in_the_place_of_cargo_toml_starts_no_command() {
    let project = Project::new(&[]);
    project.sign();
    let signed = project.git(&["rev-parse", MASTER]);
    let files = project.git(&["ls-tree", MASTER]);
    let mut entries = format!("160000 commit {signed}\tCargo.toml\n");
    for line in files.lines().filter(|l| !l.ends_with("\tCargo.toml")) {
        entries.push_str(line);
        entries.push('\n');
    }
    let tree = project.give(&["mktree"], &entries);
    let link = project.master_gets(&tree);
    let mark = project.show_signatures();
    let place = format!("{MASTER}:Cargo.toml");
    let shown = project.git(&["show", "--format=%H", &place]);
    assert!(mark.exists(), "the setting starts no command: {shown}");
    fs::remove_file(&mark).unwrap();
    let out = project.script();
    assert!(!mark.exists(), "the command started: {out:?}");
    let start = "set-version: git cannot read Cargo.toml of";
    project.stops(&format!("{start} origin/master"));
    project.master_gets(&format!("{signed}^{{tree}}"));
    project.stops(&format!("{start} {link}"));
    assert!(!mark.exists(), "the command started");
}

/// The check of the setting names stays. It comes before the `git log`.
#[test]
fn a_setting_of_a_worker_for_signatures_stops_the_script() {
    let project = Project::new(&[]);
    project.sign();
    let gpg = common::put_tool(&project.top, "gpg", GPG);
    let gpg = gpg.display().to_string();
    project.git(&["config", "log.showSignature", "true"]);
    project.git(&["config", "gpg.program", &gpg]);
    let start = "set-version: the config of the work copy has:";
    project.stops(&format!("{start} log.showsignature"));
    let mark = project.top.join("mark");
    assert!(!mark.exists(), "the command started");
}

// ---------------------------------------------------------------------
// A file name or a setting name with a backslash
// ---------------------------------------------------------------------

/// The second start changes nothing, so it names no file.
#[test]
fn the_output_and_the_commit_have_each_backslash_of_a_file_name() {
    let project = Project::new(&NAMES);
    let out = project.script();
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    let last = "set-version: 0.7.3 -> 0.7.4: no new line\n";
    assert_eq!(said, format!("{SAID}\n{last}"));
    let message = project.git(&["show", "-s", "--format=%B"]);
    assert_eq!(message, format!("Version 0.7.4\n\n{SAID}"));
    assert_eq!(project.read(HISTORY), decisions(3));
    for name in NAMES {
        let below = name.starts_with("tests/");
        let mark = if below { "D2" } else { "D3" };
        assert_eq!(project.read(name), format!("Rule {mark}.\n"), "{name}");
    }
    let after = project.look();
    assert_eq!(after[1], "", "an open change");
    let out = project.script();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), last);
    assert_eq!(project.look(), after, "a second commit");
}

/// The first error needs a file of master that git cannot read.
#[test]
fn an_error_has_each_backslash_of_a_file_name() {
    let name = r"far/a\tb.md";
    let project = Project::new(&[name]);
    let file = project.forge(name);
    let (folder, rest) = file.split_at(2);
    let object = format!(".git/objects/{folder}/{rest}");
    fs::remove_file(project.work.join(object)).unwrap();
    let line = r"set-version: git cannot read far/a\tb.md of origin/master";
    project.stops(line);
    let project = Project::new(&[]);
    project.forge(r".git/a\tb");
    project.stops(r"set-version: a bad file name: .git/a\tb");
}

/// The error has only these names, one on each line.
#[test]
fn an_error_has_each_backslash_of_a_setting_name() {
    let project = Project::new(&[]);
    for name in SETTINGS {
        project.git(&["config", name, "cat"]);
    }
    let before = project.look();
    let out = project.script();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let error = String::from_utf8_lossy(&out.stderr);
    let start = "set-version: the config of the work copy has:";
    assert_eq!(error, format!("{start} {}\n", SETTINGS.join("\n")));
    assert_eq!(project.look(), before, "the work copy changed");
}

// ---------------------------------------------------------------------
// A `.git` folder
// ---------------------------------------------------------------------

/// On macOS, each of the first five names is the same file in `.git`. Its mark
/// D2 must stay.
#[test]
fn a_git_folder_with_capital_letters_stops_the_script() {
    let project = Project::new(&[]);
    let note = ".git/info/note";
    project.put(note, "Rule D2.\n");
    let master = project.git(&["rev-parse", MASTER]);
    for name in [
        note,
        ".Git/info/note",
        ".gIt/info/note",
        ".giT/info/note",
        ".GIT/info/note",
        "far/.GIT/note",
        "far/.GIT",
    ] {
        project.forge(name);
        project.stops(&format!("set-version: a bad file name: {name}"));
        assert_eq!(project.read(note), "Rule D2.\n", "{name}");
        project.git(&["update-ref", MASTER, &master]);
    }
}

#[test]
fn a_name_that_only_looks_like_a_git_folder_gets_the_new_number() {
    let names = [
        ".GITS/page.md",
        "docs/.GIT-a/page.md",
        "docs/GIT/page.md",
        "docs/a.GIT/page.md",
    ];
    let project = Project::new(&names);
    let out = project.script();
    assert!(out.status.success(), "{out:?}");
    for name in names {
        assert_eq!(project.read(name), "Rule D3.\n", "{name}");
    }
}

// ---------------------------------------------------------------------
// The version number in a `plugin.json`
// ---------------------------------------------------------------------

/// The second start sets the same number again.
#[test]
fn only_the_version_of_the_project_changes_in_a_plugin_file() {
    for text in LAYOUTS {
        let project = Project::new(&[]);
        for name in PLUGINS {
            project.put(name, &text.replace("NUMBER", "0.7.3"));
        }
        project.commit();
        let want = text.replace("NUMBER", "0.7.4");
        for start in ["first", "second"] {
            let out = project.script();
            assert!(out.status.success(), "{out:?}");
            for name in PLUGINS {
                assert_eq!(project.read(name), want, "{start}: {name}");
            }
        }
    }
}
