//! Tests of the plugin files, the README and `install.sh`. They do not
//! start Claude, Codex or the network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&text(rel)).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

/// The path of a marketplace entry: a string, or an object with `path`.
fn source_path(plugin: &Value) -> String {
    let s = &plugin["source"];
    s.as_str()
        .or_else(|| s["path"].as_str())
        .unwrap_or_else(|| panic!("plugin has no source path: {plugin}"))
        .to_string()
}

fn entries(marketplace: &str) -> Vec<Value> {
    json(marketplace)["plugins"]
        .as_array()
        .expect("plugins is a list")
        .clone()
}

fn plugin_dir(marketplace: &str) -> PathBuf {
    let list = entries(marketplace);
    let p = list
        .iter()
        .find(|p| p["name"] == "codeumbrella")
        .expect("marketplace lists the plugin codeumbrella");
    root().join(source_path(p))
}

#[test]
fn claude_manifest_names_the_plugin() {
    let m = json(".claude-plugin/plugin.json");
    assert_eq!(m["name"], "codeumbrella");
    assert!(m["description"].as_str().is_some_and(|d| !d.is_empty()));
}

#[test]
fn codex_manifest_names_the_plugin() {
    let m = json(".codex-plugin/plugin.json");
    assert_eq!(m["name"], "codeumbrella");
    assert!(m["description"].as_str().is_some_and(|d| !d.is_empty()));
}

#[test]
fn both_manifests_have_the_same_version_as_cargo() {
    let cargo = text("Cargo.toml");
    let v = cargo
        .lines()
        .find_map(|l| l.strip_prefix("version = \""))
        .and_then(|l| l.strip_suffix('"'))
        .expect("Cargo.toml has a version");
    for f in [".claude-plugin/plugin.json", ".codex-plugin/plugin.json"] {
        assert_eq!(json(f)["version"], v, "{f}");
    }
}

#[test]
fn codex_manifest_points_to_the_skills_folder() {
    let m = json(".codex-plugin/plugin.json");
    let rel = m["skills"].as_str().expect("`skills` is a path");
    assert!(
        root().join(rel).join("codeumbrella/SKILL.md").is_file(),
        "`skills` = {rel} does not lead to codeumbrella/SKILL.md"
    );
}

#[test]
fn claude_marketplace_leads_to_a_plugin_folder() {
    let m = json(".claude-plugin/marketplace.json");
    assert!(m["name"].as_str().is_some_and(|n| !n.is_empty()));
    let dir = plugin_dir(".claude-plugin/marketplace.json");
    assert!(dir.join(".claude-plugin/plugin.json").is_file());
    // Claude finds the skills in `skills/` of the plugin folder.
    assert!(dir.join("skills/codeumbrella/SKILL.md").is_file());
}

#[test]
fn codex_marketplace_leads_to_a_plugin_folder() {
    let m = json(".agents/plugins/marketplace.json");
    assert!(m["name"].as_str().is_some_and(|n| !n.is_empty()));
    let dir = plugin_dir(".agents/plugins/marketplace.json");
    assert!(dir.join(".codex-plugin/plugin.json").is_file());
}

#[test]
fn claude_marketplace_has_an_owner() {
    let m = json(".claude-plugin/marketplace.json");
    assert!(
        m["owner"]["name"].as_str().is_some_and(|n| !n.is_empty()),
        "owner.name must be a non-empty text"
    );
}

#[test]
fn marketplace_entry_names_equal_the_plugin_json_names() {
    for (market, manifest) in [
        (
            ".claude-plugin/marketplace.json",
            ".claude-plugin/plugin.json",
        ),
        (
            ".agents/plugins/marketplace.json",
            ".codex-plugin/plugin.json",
        ),
    ] {
        let list = entries(market);
        assert!(!list.is_empty(), "{market} has no entries");
        for p in &list {
            let file = root().join(source_path(p)).join(manifest);
            let content = std::fs::read_to_string(&file)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()));
            let m: Value = serde_json::from_str(&content)
                .unwrap_or_else(|e| panic!("{} is not JSON: {e}", file.display()));
            assert_eq!(p["name"], m["name"], "{market}");
        }
    }
}

#[test]
fn codex_marketplace_entry_has_policy_and_category() {
    let list = entries(".agents/plugins/marketplace.json");
    assert!(!list.is_empty(), "marketplace has no entries");
    for p in &list {
        assert_eq!(p["policy"]["installation"], "AVAILABLE", "{p}");
        assert_eq!(p["policy"]["authentication"], "ON_INSTALL", "{p}");
        assert_eq!(p["category"], "Productivity", "{p}");
    }
}

fn find_skill_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        if name == "target" || name == ".git" || name == ".codeumbrella" {
            continue;
        }
        if p.is_dir() {
            find_skill_files(&p, out);
        } else if name == "SKILL.md" {
            out.push(p);
        }
    }
}

#[test]
fn skill_md_has_one_source_only() {
    let mut found = Vec::new();
    find_skill_files(&root(), &mut found);
    assert_eq!(
        found,
        vec![root().join("skills/codeumbrella/SKILL.md")],
        "SKILL.md must exist in one place only (no copy, no link in the plugin files)"
    );
}

#[test]
fn skill_keeps_its_name() {
    let s = text("skills/codeumbrella/SKILL.md");
    assert!(s.starts_with("---\nname: codeumbrella\n"));
}

#[test]
fn install_script_still_installs_the_command() {
    let s = text("install.sh");
    assert!(s.contains("cargo install --path . --locked"));
}

/// The version in `Cargo.toml` of the test folder. It is a test value, not
/// the version of this project.
const FIXTURE_VERSION: &str = "7.8.9";

/// The name and the mail address of each test commit and tag.
const WHO: &str = "-c user.name=t -c user.email=t@t.t";

/// The shell lines that put the two release files into the store, at the
/// download address of GitHub. `$v` is the version.
const PACK: &str = "set -e
    d=store/releases/download/v$v f=codeumbrella-$v-aarch64-apple-darwin.tar.gz
    mkdir -p pack $d && cp \"$PACKED\" pack/codeumbrella
    tar -czf $d/$f -C pack codeumbrella
    (cd $d && shasum -a 256 $f) > $d/$f.sha256";

/// Runs a copy of `install.sh` in a new git folder. The tools `gh` and
/// `claude` are simulated, `cargo` is not there, and the store is a folder.
/// The store is a bare git copy of the folder with the tag `v7.8.9`. Its
/// release files are in `releases/download/v7.8.9`, as GitHub has them.
/// `store` is `good`, `bad` (a checksum that does not agree), `tag` (no
/// release files) or `none` (no store).
///
/// `before` is a shell line that runs in the test folder, after the commit
/// and the store, and before the script. That folder has `repo`, `store`,
/// `home` and `bin`, the folder of the simulated tools.
/// It gives the output, the result and the home folder.
fn run_install(label: &str, store: &str, before: &str) -> (String, bool, PathBuf, common::TempDir) {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    let dir = common::temp_folder(&format!("install-{label}"));
    let (repo, home, bin) = (dir.join("repo"), dir.join("home"), dir.join("bin"));
    for d in [
        &repo.join("skills/codeumbrella"),
        &home.join(".claude"),
        &bin,
    ] {
        std::fs::create_dir_all(d).expect("make a folder");
    }
    std::fs::copy(root().join("install.sh"), repo.join("install.sh")).expect("copy install.sh");
    std::fs::write(repo.join("skills/codeumbrella/SKILL.md"), "x").expect("write a page");
    let toml = format!("[package]\nname = \"fixture\"\nversion = \"{FIXTURE_VERSION}\"\n");
    std::fs::write(repo.join("Cargo.toml"), toml).expect("write Cargo.toml");
    for tool in ["gh", "claude"] {
        std::fs::write(bin.join(tool), "#!/bin/sh\nexit 0\n").expect("write a tool");
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(bin.join(tool), mode).expect("set the mode");
    }
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let sh = |cwd: &Path, line: &str| {
        let out = Command::new("/bin/sh")
            .args(["-c", line])
            .current_dir(cwd)
            .env("HOME", &home)
            .env("PATH", &path)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("PACKED", env!("CARGO_BIN_EXE_codeumbrella"))
            .env(
                "CODEUMBRELLA_STORE",
                format!("file://{}/store", dir.display()),
            )
            .output()
            .expect("start a shell");
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        (text, out.status.success())
    };
    let commit = format!("git init -q && git add . && git {WHO} commit -q -m t");
    let (text, ok) = sh(&repo, &commit);
    assert!(ok, "git: {text}");
    if store != "none" {
        // A bare copy with the tag of the version on the commit of the folder.
        let tag = format!("git -C store tag v{FIXTURE_VERSION} HEAD");
        let made = format!("git clone -q --bare repo store && {tag}");
        let (text, ok) = sh(&dir, &made);
        assert!(ok, "store: {text}");
    }
    if store == "good" || store == "bad" {
        let (text, ok) = sh(&dir, &format!("v={FIXTURE_VERSION}; {PACK}"));
        assert!(ok, "pack: {text}");
    }
    if store == "bad" {
        let (text, ok) = sh(
            &dir,
            "for f in store/releases/download/*/*.sha256; do sed -i.x 's/^..../0000/' $f; done",
        );
        assert!(ok, "bad checksum: {text}");
    }
    let (text, ok) = sh(&dir, before);
    assert!(ok, "before: {text}");
    let (text, ok) = sh(&repo, "./install.sh");
    (text, ok, home, dir)
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_downloads_the_built_command_with_no_cargo() {
    let before = fake_tool("curl", LOG_CURL);
    let (text, ok, home, _dir) = run_install("good", "good", &before);
    assert!(ok, "{text}");
    assert!(text.contains("Checksum: OK"), "{text}");
    assert!(home.join(".cargo/bin/codeumbrella").is_file(), "{text}");
    assert!(home.join(".claude/skills/codeumbrella").exists(), "{text}");
    let read = std::fs::read_to_string(home.with_file_name("bin").join("curl.log"));
    let log = read.expect("the script downloads with curl");
    let v = FIXTURE_VERSION;
    let dir = format!("releases/download/v{v}");
    let tar = format!("{dir}/codeumbrella-{v}-aarch64-apple-darwin.tar.gz");
    let sum = format!("{tar}.sha256");
    let got_tar = log.lines().any(|l| l.contains(&tar) && !l.contains(&sum));
    assert!(got_tar, "no download of {tar}: {log}");
    let got_sum = log.lines().any(|l| l.contains(&sum));
    assert!(got_sum, "no download of {sum}: {log}");
    // A good checksum at the first try gives no second download.
    assert_eq!(downloads(&home), (1, 1), "{log}");
}

/// The body of a simulated `curl`. It writes its words into `curl.log`,
/// and then runs the curl of the computer.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const LOG_CURL: &str = r#"echo "$*" >> "$0.log"; /usr/bin/curl "$@""#;

#[test]
fn install_script_tells_how_to_get_cargo_when_the_store_has_no_file() {
    let (text, ok, home, _dir) = run_install("none", "none", "");
    assert!(!ok, "{text}");
    for part in ["Not found: cargo", "sh.rustup.rs", "Nothing was installed."] {
        assert!(text.contains(part), "the output lacks `{part}`: {text}");
    }
    assert!(!home.join(".cargo").exists(), "{text}");
    assert!(!home.join(".claude/skills").exists(), "{text}");
}

/// The path of the checksum file of the release, from the test folder.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn store_sum() -> String {
    let v = FIXTURE_VERSION;
    let dir = format!("store/releases/download/v{v}");
    format!("{dir}/codeumbrella-{v}-aarch64-apple-darwin.tar.gz.sha256")
}

/// The number of downloads of the archive and of its checksum file, from
/// the log of the simulated `curl`.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn downloads(home: &Path) -> (usize, usize) {
    let read = std::fs::read_to_string(home.with_file_name("bin").join("curl.log"));
    let log = read.expect("the script downloads with curl");
    let sum = log.lines().filter(|l| l.contains(".tar.gz.sha256")).count();
    let all = log.lines().filter(|l| l.contains(".tar.gz")).count();
    (all - sum, sum)
}

/// A simulated `cargo`. It writes its words into `cargo.log`.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const LOG_CARGO: &str = r#"echo "$*" >> "$0.log""#;

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_downloads_again_after_a_bad_checksum() {
    // The first checksum file is bad. After its download, the simulated
    // `curl` puts the good checksum file back into the store.
    let sum = store_sum();
    let save = format!("cp {sum} good.sha256 && sed -i.x 's/^..../0000/' {sum}");
    let top = "${0%/bin/curl}";
    let fix = format!("cp {top}/good.sha256 {top}/{sum}");
    let fix = format!("case $last in *.sha256) {fix};; esac");
    let body = format!("{LOG_CURL}; r=$?; {fix}; exit $r");
    let curl = fake_tool("curl", &body);
    let cargo = fake_tool("cargo", LOG_CARGO);
    let before = format!("{save} && {curl} && {cargo}");
    let (text, ok, home, _dir) = run_install("again", "good", &before);
    assert!(ok, "{text}");
    assert!(text.contains("Checksum: OK"), "{text}");
    assert!(home.join(".cargo/bin/codeumbrella").is_file(), "{text}");
    let built = home.with_file_name("bin").join("cargo.log");
    assert!(!built.exists(), "the script started cargo: {text}");
    assert_eq!(downloads(&home), (2, 2), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_builds_after_two_bad_checksums() {
    // The checksum stays bad. The install goes on with a build by `cargo`.
    let curl = fake_tool("curl", LOG_CURL);
    let cargo = fake_tool("cargo", LOG_CARGO);
    let (text, ok, home, _dir) = run_install("bad", "bad", &format!("{curl} && {cargo}"));
    assert!(ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    assert!(!text.contains("Stop:"), "{text}");
    let wanted = "the checksum of the downloaded file does not agree";
    assert_eq!(cause_of(&text), wanted, "{text}");
    let read = std::fs::read_to_string(home.with_file_name("bin").join("cargo.log"));
    let built = read.expect("the script starts cargo");
    assert!(built.contains("install"), "{built}");
    // The script uses no file with a bad checksum.
    assert_eq!(installed(&home), Vec::<String>::new(), "{text}");
    assert!(home.join(".claude/skills/codeumbrella").exists(), "{text}");
    assert_eq!(downloads(&home), (2, 2), "{text}");
}

/// The value of the first line that starts with `key`, with no quote marks.
fn value_of<'a>(body: &'a str, key: &str) -> &'a str {
    body.lines()
        .find_map(|row| row.trim_start().strip_prefix(key))
        .unwrap_or_else(|| panic!("no line starts with {key}"))
        .trim_matches('"')
}

#[test]
fn install_script_and_release_have_the_same_file_names() {
    let script = text("install.sh");
    let release = text(".github/workflows/release.yml");
    let wanted = "codeumbrella-$version-aarch64-apple-darwin.tar.gz";
    assert_eq!(value_of(&release, "named="), wanted);
    assert_eq!(value_of(&script, "file="), wanted);
}

#[test]
fn install_script_gets_the_release_from_the_github_project() {
    let script = text("install.sh");
    let line = r#"store="${CODEUMBRELLA_STORE:-https://github.com/blueman82/codeumbrella}""#;
    let found = script.lines().any(|row| row.trim() == line);
    assert!(found, "install.sh lacks the line: {line}");
}

#[test]
fn install_script_names_no_cloudsmith() {
    let script = text("install.sh").to_lowercase();
    assert!(
        !script.contains("cloudsmith"),
        "install.sh names Cloudsmith"
    );
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_does_not_download_for_a_folder_with_changes() {
    let before = "echo more >> repo/skills/codeumbrella/SKILL.md";
    let (text, ok, home, _dir) = run_install("changes", "good", before);
    assert!(!ok, "{text}");
    assert!(text.contains("changes of its own"), "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_downloads_with_a_file_that_git_does_not_have() {
    let before = "mkdir repo/notes && echo more > repo/notes/page.txt";
    let (text, ok, home, _dir) = run_install("untracked", "good", before);
    assert!(ok, "{text}");
    assert!(text.contains("Checksum: OK"), "{text}");
    assert!(home.join(".cargo/bin/codeumbrella").is_file(), "{text}");
}

#[test]
fn install_script_stops_when_a_tool_is_not_there() {
    let (text, ok, home, _dir) = run_install("no-gh", "none", "rm bin/gh");
    assert!(!ok, "{text}");
    assert!(text.contains("Not found: gh"), "{text}");
    assert!(text.contains("Nothing was installed."), "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

/// The names of the files in `.cargo/bin` of a home folder.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn installed(home: &Path) -> Vec<String> {
    let Ok(list) = std::fs::read_dir(home.join(".cargo/bin")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = list
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The cause that the script prints for no download. It is one line.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn cause_of(output: &str) -> &str {
    let mut rows = output.lines();
    let first = rows
        .find_map(|row| row.strip_prefix("No download of the built command: "))
        .unwrap_or_else(|| panic!("no cause line: {output}"));
    assert_eq!(
        rows.next(),
        Some("The script builds the command on this computer."),
        "the cause is not one line: {output}"
    );
    first
        .strip_suffix('.')
        .expect("the cause ends with a point")
}

/// A shell line that puts a simulated tool into `bin`. In `body`, `$last`
/// is the last word that the tool got.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn fake_tool(name: &str, body: &str) -> String {
    let lines = "'#!/bin/sh' 'for last; do :; done'";
    let make = format!("printf '%s\\n' {lines} '{body}' > bin/{name}");
    format!("{make} && chmod +x bin/{name}")
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_names_the_folder_that_it_cannot_write_to() {
    use std::os::unix::fs::PermissionsExt;
    let before = "mkdir -p home/.cargo/bin && chmod 555 home/.cargo/bin";
    let (text, ok, home, _dir) = run_install("locked", "good", before);
    let folder = home.join(".cargo/bin");
    let found = installed(&home);
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&folder, mode).expect("set the mode");
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let named = folder.display().to_string();
    assert!(cause_of(&text).contains(&named), "{text}");
    assert_eq!(found, Vec::<String>::new(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_moves_a_side_file_to_the_command_name() {
    use std::process::Command;
    let first = "mkdir -p home/.cargo/bin && echo before > home/.cargo/bin/codeumbrella";
    let body = r#"printf "%s\n" "$@" >> "$0.log"; /bin/mv "$@""#;
    let before = format!("{first} && {}", fake_tool("mv", body));
    let (text, ok, home, _dir) = run_install("side", "good", &before);
    assert!(ok, "{text}");
    let moved = std::fs::read_to_string(home.with_file_name("bin").join("mv.log"));
    let moved = moved.expect("the script uses mv");
    let words: Vec<&str> = moved.lines().collect();
    let [.., from, to] = words[..] else {
        panic!("mv did not get two files: {moved}")
    };
    let folder = home.join(".cargo/bin");
    assert_eq!(Path::new(to), folder.join("codeumbrella"), "{moved}");
    let parent = Path::new(from).parent();
    assert_eq!(parent, Some(folder.as_path()), "{moved}");
    let name = Path::new(from).file_name().expect("a name");
    let dot = name.to_string_lossy().starts_with('.');
    assert!(dot, "the side name does not start with a dot: {moved}");
    assert_eq!(installed(&home), ["codeumbrella"], "{text}");
    let command = folder.join("codeumbrella");
    let out = Command::new(&command).arg("--version").output();
    let out = out.expect("the installed command starts");
    assert!(out.status.success(), "{text}");
}

/// A bad `tool` in `.cargo/bin`: the command from before stays as it is.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn keeps_the_command_from_before(label: &str, tool: &str, body: &str) {
    let first = "mkdir -p home/.cargo/bin && echo before > home/.cargo/bin/codeumbrella";
    let before = format!("{first} && {}", fake_tool(tool, body));
    let (text, ok, home, _dir) = run_install(label, "good", &before);
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let folder = home.join(".cargo/bin").display().to_string();
    assert!(cause_of(&text).contains(&folder), "{text}");
    assert_eq!(installed(&home), ["codeumbrella"], "{text}");
    let kept = std::fs::read_to_string(home.join(".cargo/bin/codeumbrella"));
    assert_eq!(kept.expect("read the command"), "before\n", "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_keeps_no_half_copy() {
    let body = r#"case $last in */.cargo/*) echo half > "$last"; exit 1;; esac; /bin/cp "$@""#;
    keeps_the_command_from_before("half", "cp", body);
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_keeps_no_side_file_after_a_bad_move() {
    let body = r#"case $last in */bin/codeumbrella) exit 1;; esac; /bin/mv "$@""#;
    keeps_the_command_from_before("move", "mv", body);
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_names_the_folder_that_it_cannot_make() {
    let body = r#"case "$*" in *.cargo*) exit 1;; esac; /bin/mkdir "$@""#;
    let (text, ok, home, _dir) = run_install("mkdir", "good", &fake_tool("mkdir", body));
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let folder = home.join(".cargo/bin").display().to_string();
    assert!(cause_of(&text).contains(&folder), "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

/// A bad `tool` before the download gives a cause of its own.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn gives_a_cause_for_a_bad_tool(label: &str, tool: &str, body: &str) {
    let (text, ok, home, _dir) = run_install(label, "good", &fake_tool(tool, body));
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let cause = cause_of(&text);
    assert!(!cause.is_empty(), "{text}");
    assert!(
        !cause.contains("has no file of the built command"),
        "{text}"
    );
    assert!(!home.join(".cargo").exists(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_gives_a_cause_for_a_bad_rev_parse() {
    // The simulated `git` prints the commit and gives an error code.
    let body = r#"g=/usr/bin/git; case $1 in rev-parse) $g "$@"; exit 1;; esac; $g "$@""#;
    gives_a_cause_for_a_bad_tool("rev-parse", "git", body);
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_gives_a_cause_for_a_bad_mktemp() {
    gives_a_cause_for_a_bad_tool("mktemp", "mktemp", "exit 1");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_does_not_download_on_an_intel_mac() {
    let before = fake_tool("uname", "echo Darwin x86_64");
    let (text, ok, home, _dir) = run_install("intel", "good", &before);
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    assert!(cause_of(&text).contains("only for a Mac"), "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_builds_when_the_release_is_from_a_different_commit() {
    // A PR by hand: a new commit with no new version.
    let second = format!("git -C repo {WHO} commit -q --allow-empty -m second");
    let curl = fake_tool("curl", LOG_CURL);
    let before = format!("{second} && {curl}");
    let (text, ok, home, _dir) = run_install("other", "good", &before);
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let wanted = format!("the release v{FIXTURE_VERSION} is from a different commit");
    assert_eq!(cause_of(&text), wanted, "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
    // The tag check comes before the download.
    let log = home.with_file_name("bin").join("curl.log");
    assert!(!log.exists(), "a download before the tag check: {text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_reads_only_the_tag_of_the_version() {
    // The store has a branch and a tag with the version name. They are on
    // the commit of the folder. Only `refs/tags/v<version>` counts.
    let v = FIXTURE_VERSION;
    let second = format!("git -C repo {WHO} commit -q --allow-empty -m second");
    let branch = format!("git -C repo push -q ../store HEAD:refs/heads/v{v}");
    let other = format!("git -C store tag x/v{v} refs/heads/v{v}");
    let before = format!("{second} && {branch} && {other}");
    let (text, ok, home, _dir) = run_install("branch", "good", &before);
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let wanted = format!("the release v{v} is from a different commit");
    assert_eq!(cause_of(&text), wanted, "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_downloads_with_an_annotated_tag() {
    let remove = format!("git -C store tag -d v{FIXTURE_VERSION}");
    let annotate = format!("git -C store {WHO} tag -a -m t v{FIXTURE_VERSION} HEAD");
    let before = format!("{remove} && {annotate}");
    let (text, ok, home, _dir) = run_install("annotated", "good", &before);
    assert!(ok, "{text}");
    assert!(text.contains("Checksum: OK"), "{text}");
    assert!(home.join(".cargo/bin/codeumbrella").is_file(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_gives_a_cause_for_a_version_with_no_tag() {
    let before = format!("git -C store tag -d v{FIXTURE_VERSION}");
    let (text, ok, home, _dir) = run_install("no-tag", "good", &before);
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let wanted = format!("the GitHub project has no release v{FIXTURE_VERSION}");
    assert_eq!(cause_of(&text), wanted, "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_gives_a_cause_for_a_release_with_no_file() {
    let (text, ok, home, _dir) = run_install("no-file", "tag", "");
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let wanted = format!("the release v{FIXTURE_VERSION} has no file of the built command");
    assert_eq!(cause_of(&text), wanted, "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_gives_a_cause_when_git_cannot_read_the_tags() {
    let (text, ok, home, _dir) = run_install("no-store", "none", "");
    assert!(!ok, "{text}");
    let store = home.with_file_name("store");
    let wanted = format!("git cannot read the tags of file://{}", store.display());
    assert_eq!(cause_of(&text), wanted, "{text}");
    // The error output of git stays hidden.
    assert!(!text.contains("fatal"), "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_asks_ssh_for_no_passphrase() {
    // A git setting sends the store address to SSH. The simulated `ssh`
    // writes each word that it gets, and then gives an error.
    let send = "git -C repo config url.ssh://h/.insteadOf file://";
    let ssh = fake_tool("ssh", r#"printf "%s\n" "$@" >> "$0.log"; exit 1"#);
    let before = format!("{send} && {ssh}");
    let (text, ok, home, _dir) = run_install("ssh", "good", &before);
    assert!(!ok, "{text}");
    assert!(!text.contains("fatal"), "{text}");
    let store = home.with_file_name("store");
    let wanted = format!("git cannot read the tags of file://{}", store.display());
    assert_eq!(cause_of(&text), wanted, "{text}");
    let read = std::fs::read_to_string(home.with_file_name("bin").join("ssh.log"));
    let words = read.expect("git starts ssh");
    let batch = words.lines().any(|w| w.contains("BatchMode=yes"));
    assert!(batch, "ssh can ask for a passphrase: {words}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_refuses_a_version_that_is_not_three_numbers() {
    let line = format!(r#"version = "{FIXTURE_VERSION}/x""#);
    let edit = format!("printf '[package]\\n{line}\\n' > repo/Cargo.toml");
    let before = format!("{edit} && git -C repo {WHO} commit -qam bad");
    let (text, ok, home, _dir) = run_install("version", "good", &before);
    assert!(!ok, "{text}");
    assert!(!text.contains("Checksum: OK"), "{text}");
    let wanted = "Cargo.toml of this folder has no version of three numbers";
    assert_eq!(cause_of(&text), wanted, "{text}");
    assert!(!home.join(".cargo").exists(), "{text}");
}

#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn install_script_asks_git_for_the_tags_with_no_login() {
    // The simulated `git` writes the value of `GIT_TERMINAL_PROMPT` for
    // each `ls-remote`, and then runs the git of the computer.
    let log = r#"echo "p=$GIT_TERMINAL_PROMPT" >> "$0.log""#;
    let body = format!(r#"case "$*" in *ls-remote*) {log};; esac; /usr/bin/git "$@""#);
    let (text, ok, home, _dir) = run_install("prompt", "good", &fake_tool("git", &body));
    assert!(ok, "{text}");
    assert!(text.contains("Checksum: OK"), "{text}");
    let read = std::fs::read_to_string(home.with_file_name("bin").join("git.log"));
    let lines = read.expect("the script runs git ls-remote");
    assert!(!lines.is_empty(), "{text}");
    let off = lines.lines().all(|row| row == "p=0");
    assert!(off, "GIT_TERMINAL_PROMPT is not 0: {lines}");
}

/// The paths in `dir`, with no name that starts with a dot. A name with a
/// dot first is a file or a folder of a tool, such as `.claude`. Git does
/// not track it.
fn paths_with_no_dot(dir: &Path) -> Vec<PathBuf> {
    let list = std::fs::read_dir(dir).expect("read a folder");
    let mut found = Vec::new();
    for entry in list {
        let path = entry.expect("entry").path();
        let name = path.file_name().expect("a name").to_string_lossy();
        if !name.starts_with('.') {
            found.push(path);
        }
    }
    found
}

/// The area folders of the folder `tests` in `dir`. A plain file there is a
/// rules file, and no test reads the text of a document. The test
/// `test_layout.rs` refuses each other plain file.
fn area_folders(dir: &Path) -> Vec<PathBuf> {
    let mut found = paths_with_no_dot(dir);
    found.retain(|path| path.is_dir());
    found
}

/// The check of the test below, for the project folder `top`. It skips
/// each name in `tests` and in its area folders with a dot first.
fn no_file_names_the_version(top: &Path) {
    let toml = std::fs::read_to_string(top.join("Cargo.toml"));
    let toml = toml.expect("read Cargo.toml");
    let line = toml
        .lines()
        .find(|l| l.starts_with("version = "))
        .expect("Cargo.toml has a version line");
    let quoted = line.trim_start_matches("version = ");
    let dir = top.join("tests");
    let mut files = Vec::new();
    for area in area_folders(&dir) {
        // A crash input can be binary, so its folder does not count.
        if area.ends_with("fuzz_crashes") {
            continue;
        }
        files.extend(paths_with_no_dot(&area));
    }
    assert!(!files.is_empty(), "no test file in {}", dir.display());
    for path in files {
        let read = std::fs::read_to_string(&path);
        let msg = format!("read {}", path.display());
        let body = read.expect(&msg);
        assert!(
            !body.contains(quoted),
            "{} names the version {quoted}",
            path.display()
        );
    }
}

/// Lesson of run-1795113806: a test with the version of today in quote
/// marks breaks at the next version. So no test file names it.
#[test]
fn no_test_file_names_the_version_of_today() {
    no_file_names_the_version(&root());
}

/// A Claude worker can make an empty folder `tests/.claude/.cc-writes`.
/// The copy has `Cargo.toml`, each test file and that folder. It also has a
/// rules file in `tests`.
#[test]
fn the_version_check_skips_a_tool_folder_with_a_dot_in_a_copy() {
    let copy = common::temp_folder("version-dot");
    let cargo_toml = root().join("Cargo.toml");
    std::fs::copy(&cargo_toml, copy.join("Cargo.toml")).expect("copy Cargo.toml");
    for area in area_folders(&root().join("tests")) {
        let name = area.file_name().expect("a name");
        let made = copy.join("tests").join(name);
        std::fs::create_dir_all(&made).expect("make a folder");
        if area.ends_with("fuzz_crashes") {
            continue;
        }
        for file in paths_with_no_dot(&area) {
            let name = file.file_name().expect("a name");
            std::fs::copy(&file, made.join(name)).expect("copy a test file");
        }
    }
    let tool = copy.join("tests/.claude/.cc-writes");
    std::fs::create_dir_all(&tool).expect("make a folder");
    assert!(tool.is_dir(), "{}", tool.display());
    let rules = copy.join("tests/AGENTS.md");
    std::fs::write(&rules, "a rule\n").expect("write a rules file");
    no_file_names_the_version(copy.path());
}
