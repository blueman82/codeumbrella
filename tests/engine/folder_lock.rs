//! Tests of `engine::FolderLock`, the lock on the open run folder. A copy
//! of the open folder must not keep the lock. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::FolderLock;
use std::fs::{File, TryLockError};
use std::path::Path;

fn open(dir: &Path) -> File {
    File::open(dir).expect("open the folder")
}

/// Tells if a new command can lock the folder. It unlocks the folder again.
fn is_free(dir: &Path) -> bool {
    let file = open(dir);
    match file.try_lock() {
        Ok(()) => {
            file.unlock().expect("unlock the folder");
            true
        }
        Err(TryLockError::WouldBlock) => false,
        Err(e) => panic!("{}: {e}", dir.display()),
    }
}

/// The copy has the same function as the copy in a child command that did
/// not start. That child can end after the command that has the lock.
#[test]
fn a_copy_of_the_open_folder_does_not_keep_the_lock() {
    let dir = common::temp_folder("folder-lock-copy");
    let file = open(&dir);
    let copy = file.try_clone().expect("copy the open folder");
    let lock = FolderLock::take(file).expect("get the lock");
    assert!(!is_free(&dir), "the folder has no lock");
    drop(lock);
    assert!(is_free(&dir), "the copy keeps the lock: {copy:?}");
}

/// The second round shows that a refused command does not unlock the
/// folder of the first command.
#[test]
fn a_second_lock_is_refused_until_the_first_one_ends() {
    let dir = common::temp_folder("folder-lock-second");
    let first = FolderLock::take(open(&dir)).expect("get the lock");
    for round in 1..=2 {
        let second = FolderLock::take(open(&dir));
        let refused = matches!(second, Err(TryLockError::WouldBlock));
        assert!(refused, "round {round}: {second:?}");
    }
    drop(first);
    let next = FolderLock::take(open(&dir));
    assert!(next.is_ok(), "the lock stays: {next:?}");
}
