//! Helpers that many test files share.

use std::fs;
use std::ops::Deref;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The count of the temp folders that this `process` made.
static COUNT: AtomicU32 = AtomicU32::new(0);

/// The guard of one temp folder of a test.
///
/// It removes the folder and all that it holds at its end, also after a
/// panic of the test. It follows no link.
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
    let dir = std::env::temp_dir().join(name);
    // An earlier test command can have a folder with this name.
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).expect("make a temp folder");
    TempDir(fs::canonicalize(&dir).expect("the full path of a temp folder"))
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
    let file = folder.join("muninn");
    fs::write(&file, NO_STORE).expect("write muninn");
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&file, mode).expect("chmod");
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
    let file = folder.join("ps");
    if file.exists() {
        return;
    }
    fs::write(&file, NO_PROCESS).expect("write ps");
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&file, mode).expect("chmod");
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
