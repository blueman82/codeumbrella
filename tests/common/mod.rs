//! Helpers that many test files share.

use codeumbrella::graph::Graph;
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Seek, Write};
use std::ops::{Deref, DerefMut};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

/// A wait of a test stops only after this time with no output or change. With
/// a sign that does not change, as in `finish`, it is the time in total.
pub const SILENCE: Duration = Duration::from_mins(2);

/// The environment value that names a different file for the record of the
/// folders that stay.
pub const RECORD_FILE: &str = "CU_RECORD_FILE";

/// The folder that all test targets of this work copy share. Cargo makes it.
const BUILD: &str = env!("CARGO_TARGET_TMPDIR");

/// The pause between two looks of a wait.
const TICK: Duration = Duration::from_millis(10);

/// The maximum count of folders that [`kept_problem`] shows.
const SHOWN: usize = 10;

/// The count of the temp folders that this `process` made.
static COUNT: AtomicU32 = AtomicU32::new(0);

/// The count of the loads of the default sheet in this `process`.
static SHEET_READS: AtomicU32 = AtomicU32::new(0);

/// The default sheet with the folder `roles`.
static SHEET: LazyLock<Graph> = LazyLock::new(|| {
    SHEET_READS.fetch_add(1, Ordering::SeqCst);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let sheet = Graph::load(&root.join("graph.example.yaml"), &root.join("roles"));
    sheet.expect("load the default sheet")
});

/// Lets one thread at a time write a new shared command.
static NEW_TOOL: Mutex<()> = Mutex::new(());

thread_local! {
    /// The folders that this thread made.
    static MADE: Made = const { Made(RefCell::new(Vec::new())) };
}

/// The folders that one thread made. At the end of the thread, the folders
/// that stay go into the record.
struct Made(RefCell<Vec<PathBuf>>);

impl Drop for Made {
    fn drop(&mut self) {
        let mut lines = String::new();
        for path in self.0.get_mut().iter().filter(|path| is_there(path)) {
            lines.push_str(&path.display().to_string());
            lines.push('\n');
        }
        if lines.is_empty() {
            return;
        }
        if let Err(e) = add_to_record(&lines) {
            // `eprintln!` can panic at the end of a thread.
            writeln!(io::stderr(), "cannot write the record: {e}").ok();
        }
    }
}

/// Adds lines to the record. A close of the file releases its lock.
fn add_to_record(lines: &str) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    let mut file = options.create(true).append(true).open(record_file())?;
    file.lock()?;
    file.write_all(lines.as_bytes())
}

/// Returns the path of the record of the folders that stay. All test targets
/// of this work copy write the same file.
pub fn record_file() -> PathBuf {
    let own = || Path::new(BUILD).join("cu-record");
    env::var_os(RECORD_FILE).map_or_else(own, PathBuf::from)
}

/// Takes the paths of `record` that are there on the disk, sorted and each
/// one time. The record is then empty. It removes no folder.
///
/// # Panics
///
/// Panics if the computer cannot read or change the record.
pub fn take_kept(record: &Path) -> Vec<String> {
    let mut file = match fs::OpenOptions::new().read(true).write(true).open(record) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => panic!("{}: {e}", record.display()),
    };
    // The lock stays until the file is empty, so no new line goes away.
    file.lock().expect("lock the record");
    let mut text = String::new();
    file.read_to_string(&mut text).expect("read the record");
    file.rewind().expect("go to the start of the record");
    file.set_len(0).expect("make the record empty");
    drop(file);
    let paths = text.lines().filter(|line| is_there(Path::new(line)));
    let mut kept: Vec<String> = paths.map(str::to_owned).collect();
    kept.sort();
    kept.dedup();
    kept
}

/// Tells if a path is there, also as a broken link.
fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The guard of one temp folder of a test.
///
/// It removes the folder and all that it holds at its end, also after a
/// panic of the test. It follows no link. A folder that stays gives a panic
/// with its path. After a panic of the test, it gives only a line.
#[must_use]
pub struct TempDir(PathBuf);

impl TempDir {
    /// Returns the path of the folder.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Deref for TempDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // A test can remove its folder itself, so an error is no fault.
        fs::remove_dir_all(&self.0).ok();
        if !is_there(&self.0) {
            return;
        }
        let line = format!("the folder stays: {}", self.0.display());
        // A second panic stops all tests of the `process`.
        assert!(thread::panicking(), "{line}");
        writeln!(io::stderr(), "{line}").ok();
    }
}

/// Makes a new empty folder in the temp folder of the computer.
///
/// The folder name is `cu-<name>-<process number>-<count>`. The path is
/// the full one, as the computer gives it.
///
/// # Panics
///
/// Panics if the computer cannot make the folder.
pub fn temp_folder(name: &str) -> TempDir {
    let count = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-{name}-{}-{count}", std::process::id());
    let dir = env::temp_dir().join(name);
    // An earlier test command can have a folder with this name.
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).expect("make a temp folder");
    let full = fs::canonicalize(&dir).expect("the full path of a temp folder");
    MADE.with(|made| made.0.borrow_mut().push(full.clone()));
    TempDir(full)
}

/// Gives a guard for a folder that a test made by itself.
///
/// The guard keeps `path` as the test gives it.
pub fn guard(path: PathBuf) -> TempDir {
    TempDir(path)
}

/// The record of a good merge of the commit in [`PUSHED`].
pub const RECORD: &str = "PR: https://github.com/o/r/pull/7
Commit: 1111111111111111111111111111111111111111
Branch: master
Merge commit: 2222222222222222222222222222222222222222
";

/// The text of the file `pushed` for [`RECORD`].
pub const PUSHED: &str = "1111111111111111111111111111111111111111\n";

/// Writes the files `pushed` and `merged` of a good merge into the run
/// folder `run`. It makes that folder if it is not there.
///
/// # Panics
///
/// Panics if the computer cannot write the files.
pub fn merge_record(run: &Path) {
    fs::create_dir_all(run).expect("make the run folder");
    fs::write(run.join("pushed"), PUSHED).expect("write pushed");
    fs::write(run.join("merged"), RECORD).expect("write merged");
}

/// The simulated `muninn` of [`simulated_muninn`]. A search gives a page
/// with no hit and no knowledge note. Each other command gives exit 2.
const NO_STORE: &str = r#"#!/bin/sh
[ "$1" = search ] || exit 2
echo '{"has_more": false, "hits": [], "knowledge": [], "tool_output_hits": []}'
"#;

/// Writes a simulated `muninn` into `folder`.
///
/// A test puts `folder` first on the `PATH`. Then the step `recall` of
/// the default sheet reads no store of the person.
///
/// # Panics
///
/// Panics if the computer cannot write the file.
pub fn simulated_muninn(folder: &Path) {
    put_tool(folder, "muninn", NO_STORE);
}

/// The simulated `ps` of [`simulated_ps`]. A live process and `-A` get the
/// real `ps`. A process that ended gets no text and exit 1, which the supervisor
/// reads as a process that ended. A sandbox refuses that read, so the
/// simulation keeps the tests the same in and out of a sandbox.
const NO_PROCESS: &str = r#"#!/bin/sh
for last in "$@"; do :; done
if test "$last" = "-A"; then exec /bin/ps "$@"; fi
if kill -0 "${last#-p}" 2>/dev/null; then exec /bin/ps "$@"; fi
exit 1
"#;

/// Writes a simulated `ps` into `folder`. A test puts `folder` first on the
/// `PATH` of the built command, as it does for [`simulated_muninn`]. A test
/// that wrote its own `ps` there keeps it, so a failing `ps` stays failing.
///
/// # Panics
///
/// Panics if the computer cannot write the file.
pub fn simulated_ps(folder: &Path) {
    if !folder.join("ps").exists() {
        put_tool(folder, "ps", NO_PROCESS);
    }
}

/// Turns on the block `global_override` of the default sheet of the project
/// `dir`, so each worker uses `provider`.
///
/// # Panics
///
/// Panics if the sheet cannot be read or written, or has no such block.
pub fn override_provider(dir: &Path, provider: &str) {
    let path = dir.join(".codeumbrella/graph.yaml");
    let text = fs::read_to_string(&path).unwrap();
    let is_block = |l: &str| l.starts_with("global_override:");
    assert!(text.lines().any(is_block), "no block global_override");
    let values = format!("provider: {provider}, model: sonnet, effort: medium");
    let block = format!("global_override: {{enabled: true, {values}}}");
    let lines = text.lines().map(|l| if is_block(l) { &block } else { l });
    let text = lines.collect::<Vec<_>>().join("\n") + "\n";
    fs::write(&path, text).unwrap();
}

/// Returns a clone of the default sheet. Each test `process` loads the sheet
/// one time.
///
/// # Panics
///
/// Panics if the default sheet is not good.
pub fn default_sheet() -> Graph {
    SHEET.clone()
}

/// Returns the count of the loads of the default sheet in this `process`.
pub fn sheet_reads() -> u32 {
    SHEET_READS.load(Ordering::SeqCst)
}

/// Makes `folder/name` a link to a shared command with this text, and gives
/// the path of the link.
///
/// macOS examines each new command file at its first start, so all tests
/// share one file for each text. If a shared file has a different text, or the
/// function cannot read it, the function writes it again. The command gets the
/// paths of its test from the environment, or from the folder of `$0`. To
/// change the command later, remove the link first.
///
/// # Panics
///
/// Panics if the text has the path of the temp folder. Also panics if the
/// computer cannot write the file or the link.
pub fn put_tool(folder: &Path, name: &str, text: &str) -> PathBuf {
    // On macOS, `/bin/sh` starts a second shell. `dash` starts in half the
    // time, and these commands are simulations, not the code under test.
    let shared = Path::new(BUILD).join("tools");
    match text.strip_prefix("#!/bin/sh\n") {
        Some(body) if Path::new("/bin/dash").exists() => {
            let text = format!("#!/bin/dash\n{body}");
            tool_in(&shared, folder, name, &text)
        }
        _ => tool_in(&shared, folder, name, text),
    }
}

/// Does the work of [`put_tool`] with the shared files in `shared`.
/// It compares a shared file with `text` before it uses that file again.
///
/// # Panics
///
/// Panics as [`put_tool`] does.
pub fn tool_in(shared: &Path, folder: &Path, name: &str, text: &str) -> PathBuf {
    let temp = env::temp_dir();
    let full = fs::canonicalize(&temp).expect("the full path of the temp folder");
    for path in [temp, full] {
        let path = path.display().to_string();
        let path = path.trim_end_matches('/');
        assert!(!text.contains(path), "{name}: the text has the path {path}");
    }
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let file = shared.join(format!("{name}-{:016x}", hasher.finish()));
    let one = NEW_TOOL.lock().unwrap_or_else(PoisonError::into_inner);
    if !fs::read(&file).is_ok_and(|found| found == text.as_bytes()) {
        fs::create_dir_all(shared).expect("make the folder of the commands");
        let new = shared.join(format!("{name}-{}.new", std::process::id()));
        // A kill of an earlier test command can keep this file.
        fs::remove_file(&new).ok();
        fs::write(&new, text).expect("write a command");
        let mode = fs::Permissions::from_mode(0o555);
        fs::set_permissions(&new, mode).expect("chmod");
        fs::rename(&new, &file).expect("name a command");
    }
    drop(one);
    let link = folder.join(name);
    fs::remove_file(&link).ok();
    symlink(&file, &link).expect("make a link to a command");
    link
}

/// The time since the last change of a sign, such as the size of an output.
pub struct Quiet {
    limit: Duration,
    sign: u64,
    since: Instant,
}

impl Quiet {
    /// Starts the time at `now`.
    pub fn new(limit: Duration, sign: u64, now: Instant) -> Self {
        let since = now;
        Self { limit, sign, since }
    }

    /// Tells if the limit is over. A change of `sign` starts the time again.
    pub fn is_over(&mut self, sign: u64, now: Instant) -> bool {
        if sign != self.sign {
            self.sign = sign;
            self.since = now;
        }
        now.duration_since(self.since) >= self.limit
    }
}

/// Waits until `ready` is true. A wait with a `sign` that changes has no
/// other limit.
///
/// # Panics
///
/// Panics with the text `what` after `limit` with no change of `sign`.
pub fn wait_for(
    limit: Duration,
    what: &str,
    sign: impl Fn() -> u64,
    mut ready: impl FnMut() -> bool,
) {
    let mut quiet = Quiet::new(limit, sign(), Instant::now());
    while !ready() {
        let over = quiet.is_over(sign(), Instant::now());
        assert!(
            !over,
            "no new sign for {limit:?}, and this did not come: {what}"
        );
        thread::sleep(TICK);
    }
}

/// Waits for the end of a child in its own group. After `limit` with no
/// change of `sign`, it stops the group and gives `None`.
fn status_of(child: &mut Child, sign: impl Fn() -> u64, limit: Duration) -> Option<ExitStatus> {
    let mut quiet = Quiet::new(limit, sign(), Instant::now());
    loop {
        let status = child.try_wait().expect("read the child");
        if status.is_some() {
            return status;
        }
        if quiet.is_over(sign(), Instant::now()) {
            stop_group(child);
            return None;
        }
        thread::sleep(TICK);
    }
}

/// Stops each `process` in the group of `child`. Then it waits for the
/// child. When the sandbox refuses each stop, it does not wait.
fn stop_group(child: &mut Child) {
    let mut kill = Command::new("kill");
    kill.args(["-KILL", &format!("-{}", child.id())]);
    let group = kill.stderr(Stdio::null()).status();
    if group.is_ok_and(|status| status.success()) || child.kill().is_ok() {
        child.wait().expect("wait for the child");
    }
}

/// The guard of one command in its own group.
///
/// At its end, it stops each command of that group and waits for its command,
/// also after a panic of the test. It sends no signal after the end of its
/// command, because the number can then be of a new command.
#[must_use]
pub struct Group(Child);

impl Deref for Group {
    type Target = Child;

    fn deref(&self) -> &Child {
        &self.0
    }
}

impl DerefMut for Group {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            stop_group(&mut self.0);
        }
    }
}

/// Starts a command in its own group.
///
/// # Panics
///
/// Panics if the computer cannot start the command.
pub fn start(command: &mut Command) -> Group {
    Group(command.process_group(0).spawn().expect("start a command"))
}

/// The size of a file. A file that is not there has the size 0.
fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |data| data.len())
}

/// Waits for the end of a child in its own group and tells if its result is
/// good. After `limit` with no new output in the file `output`, it stops the
/// group and gives `None`.
///
/// # Panics
///
/// Panics if the computer cannot read the child.
pub fn ended(child: &mut Child, output: &Path, limit: Duration) -> Option<bool> {
    let status = status_of(child, || size(output), limit);
    status.map(|status| status.success())
}

/// Waits for the end of a child and gives its output. After [`SILENCE`] in
/// total, it stops the child.
///
/// # Panics
///
/// Panics if the child has no end, or if the computer cannot read it.
pub fn finish(mut child: Child) -> Output {
    let status = status_of(&mut child, || 0, SILENCE);
    assert!(status.is_some(), "the command did not end in {SILENCE:?}");
    child.wait_with_output().expect("read the output")
}

/// Starts a command in its own group and gives its output. After `limit` with
/// no new output, it stops the group and gives `None`.
///
/// # Panics
///
/// Panics if the computer cannot start the command or read its output.
pub fn output_in(command: &mut Command, limit: Duration) -> Option<Output> {
    let dir = temp_folder("output");
    let files = ["out", "err"].map(|name| dir.join(name));
    let [out, err] = files
        .each_ref()
        .map(|path| fs::File::create(path).expect("make a file"));
    command.stdin(Stdio::null()).stdout(out).stderr(err);
    let mut child = command.process_group(0).spawn().expect("start a command");
    let sign = || files.iter().map(|path| size(path)).sum();
    let status = status_of(&mut child, sign, limit)?;
    let [stdout, stderr] = files.map(|path| fs::read(path).expect("read an output"));
    Some(Output {
        status,
        stdout,
        stderr,
    })
}

/// Does the work of [`output_in`] with the limit [`SILENCE`].
///
/// # Panics
///
/// Panics if the command has no end.
pub fn output(command: &mut Command) -> Output {
    let found = output_in(command, SILENCE);
    found.unwrap_or_else(|| panic!("no output for {SILENCE:?} of: {command:?}"))
}

/// The message for a child with a bad result, or `None` for a good one.
/// `good` is `None` after the limit of silence. `line` is the command.
pub fn child_problem(line: &str, good: Option<bool>, output: &str) -> Option<String> {
    let limit = SILENCE.as_secs();
    match good {
        Some(true) => None,
        Some(false) => Some(format!("a bad result of: {line}\n{output}")),
        None => Some(format!(
            "no output for {limit} seconds of: {line}\n{output}"
        )),
    }
}

/// The message for kept folders, or `None` with no kept folder. `line` is the
/// command.
pub fn kept_problem(line: &str, kept: &[String]) -> Option<String> {
    if kept.is_empty() {
        return None;
    }
    let count = kept.len();
    let shown: Vec<&str> = kept.iter().take(SHOWN).map(String::as_str).collect();
    let names = shown.join(", ");
    let head = format!("{count} folders stay after: {line}");
    Some(format!("{head}\nthe first: {names}"))
}

/// One entry of a folder in memory.
enum Entry {
    Folder(fs::Permissions),
    File(Vec<u8>, fs::Permissions),
    Link(PathBuf),
}

/// A folder in memory. Each test writes its own copy of a finished setup.
pub struct Kept {
    base: String,
    /// The path of each entry from the folder. A folder comes before its
    /// entries.
    entries: Vec<(PathBuf, Entry)>,
}

impl Kept {
    /// Reads the folder `base`.
    ///
    /// # Panics
    ///
    /// Panics if the computer cannot read the folder.
    pub fn read(base: &Path) -> Self {
        let mut entries = Vec::new();
        let mut todo = vec![base.to_path_buf()];
        while let Some(next) = todo.pop() {
            for entry in fs::read_dir(&next).expect("read a folder") {
                let path = entry.expect("read an entry").path();
                let data = fs::symlink_metadata(&path).expect("read an entry");
                let entry = if data.is_symlink() {
                    Entry::Link(fs::read_link(&path).expect("read a link"))
                } else if data.is_dir() {
                    todo.push(path.clone());
                    Entry::Folder(data.permissions())
                } else {
                    assert!(data.is_file(), "no plain file: {}", path.display());
                    let bytes = fs::read(&path).expect("read a file");
                    Entry::File(bytes, data.permissions())
                };
                let name = path.strip_prefix(base).expect("a path in the folder");
                entries.push((name.to_path_buf(), entry));
            }
        }
        let base = base.to_str().expect("a path in UTF-8").to_owned();
        Self { base, entries }
    }

    /// Writes a copy to the new path `base`. In a text and in a link, that
    /// path replaces the path of the first folder.
    ///
    /// # Panics
    ///
    /// Panics if the computer cannot write the copy.
    pub fn write(&self, base: &Path) {
        let own = base.to_str().expect("a path in UTF-8");
        fs::create_dir_all(base).expect("make a folder");
        for (name, entry) in &self.entries {
            let path = base.join(name);
            match entry {
                Entry::Folder(_) => fs::create_dir(&path).expect("make a folder"),
                Entry::File(bytes, mode) => {
                    match str::from_utf8(bytes) {
                        Ok(text) => fs::write(&path, text.replace(&self.base, own)),
                        Err(_) => fs::write(&path, bytes),
                    }
                    .expect("write a file");
                    fs::set_permissions(&path, mode.clone()).expect("chmod");
                }
                Entry::Link(to) => {
                    let to = to
                        .strip_prefix(&self.base)
                        .map_or(to.clone(), |t| base.join(t));
                    symlink(to, &path).expect("make a link");
                }
            }
        }
        // A folder with no right to write gets its mode after its files.
        for (name, entry) in self.entries.iter().rev() {
            if let Entry::Folder(mode) = entry {
                fs::set_permissions(base.join(name), mode.clone()).expect("chmod");
            }
        }
    }
}
