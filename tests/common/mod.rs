//! Helpers that many test files share.

use std::fs;
use std::ops::Deref;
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

/// One line of `part` holds each name of a group, for each group.
pub fn lines_hold(part: &str, groups: &[&[&str]]) {
    for names in groups {
        let all = |l: &str| names.iter().all(|n| l.contains(n));
        assert!(part.lines().any(all), "no line with {names:?}");
    }
}
