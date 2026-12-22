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

/// True if this computer refuses `ps` for a process that has ended, as a
/// sandbox does. The supervisor reads such a process with `ps`, so a test
/// that gives it a dead number skips there. It prints one line.
#[allow(clippy::print_stderr)]
pub fn ps_refused() -> bool {
    let mut gone = std::process::Command::new("true")
        .spawn()
        .expect("start true");
    gone.wait().expect("wait for true");
    let pid = gone.id().to_string();
    let ps = std::process::Command::new("ps")
        .args(["-o", "stat=,lstart=", "-p", &pid])
        .output();
    // The supervisor reads exit 1 with no text as a process that ended.
    let refused = match ps {
        Ok(out) => {
            !(out.status.success() || (out.status.code() == Some(1) && out.stderr.is_empty()))
        }
        Err(_) => true,
    };
    if refused {
        eprintln!("skipped: ps cannot read a process that ended here");
    }
    refused
}
