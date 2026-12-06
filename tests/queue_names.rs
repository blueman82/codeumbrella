//! Tests of the names that the step `queue_follow_ups` gives to the new
//! follow-up tasks in the queue. A long last name of the queue gives a
//! short new name. The tests use no AI and no network.

use codeumbrella::graph::Graph;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The run of the tests.
const ID: &str = "run-1795000000-0007";

/// The paper `follow_ups` of the run `ID`.
const PAPER: &str = ".codeumbrella/runs/run-1795000000-0007/papers/follow_ups";

/// The queue of the project.
const QUEUE: &str = ".codeumbrella/queue";

/// A follow-up task.
const TASK_A: &str = "Make the temp file safe.

Purpose: no user can guess its name.
";

/// A second follow-up task.
const TASK_B: &str = "Refuse a link in the paper.

Purpose: no file of the person goes into the queue.
";

/// The text of each task that waits in the queue.
const WAITS: &str = "a task that waits";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn default_sheet() -> Graph {
    let root = root();
    let path = root.join("graph.example.yaml");
    Graph::load(&path, &root.join("roles")).unwrap()
}

/// A new empty folder. The path is the full one: on a Mac,
/// `/private/var/...` and not `/var/...`.
fn folder() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-qnames-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
}

/// A folder with the tasks that wait in the queue, and with the files of
/// the paper `follow_ups` of the run `ID`.
fn place(queue: &[&str], paper: &[(&str, &str)]) -> PathBuf {
    let dir = folder();
    fs::create_dir_all(dir.join(PAPER)).unwrap();
    fs::create_dir_all(dir.join(QUEUE)).unwrap();
    for name in queue {
        fs::write(dir.join(QUEUE).join(name), WAITS).unwrap();
    }
    for (name, text) in paper {
        fs::write(dir.join(PAPER).join(name), text).unwrap();
    }
    dir
}

/// Runs the commands of `queue_follow_ups` in `dir`, as the supervisor
/// does. Each pair of `vars` goes into the environment. `false` means a
/// bad result.
fn queue_step(dir: &Path, vars: &[(&str, &str)]) -> bool {
    let graph = default_sheet();
    let step = graph.step("queue_follow_ups").unwrap();
    for words in &step.run {
        let words: Vec<String> = words.iter().map(|w| w.replace("{run}", ID)).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(dir);
        command.env_remove("LC_ALL").env_remove("LC_COLLATE");
        command.envs(vars.iter().copied());
        if !command.output().unwrap().status.success() {
            return false;
        }
    }
    true
}

/// The names of the entries of the queue, in byte sequence.
fn queue_names(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir.join(QUEUE)).unwrap() {
        let name = entry.unwrap().file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort();
    names
}

/// The names of the queue that are not in `before`, in byte sequence.
fn added(dir: &Path, before: &[String]) -> Vec<String> {
    let mut names = queue_names(dir);
    names.retain(|n| !before.contains(n));
    names
}

/// The text of a file of the queue.
fn read(dir: &Path, name: &str) -> String {
    let path = dir.join(QUEUE).join(name);
    let found = fs::read_to_string(&path);
    found.unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A name of `len` bytes: `start`, then `x` characters, then `.txt`.
fn long_name(start: &str, len: usize) -> String {
    let fill = len - start.len() - 4;
    format!("{start}{}.txt", "x".repeat(fill))
}

/// Each name sorts after each name of `before`, by bytes.
fn assert_last(names: &[String], before: &[String]) {
    for name in names {
        for old in before {
            let later = name.as_bytes() > old.as_bytes();
            assert!(later, "{name} does not sort after {old}");
        }
    }
}

/// Each task that waited in the queue stays with its text.
fn assert_kept(dir: &Path, before: &[String]) {
    for name in before {
        assert_eq!(read(dir, name), WAITS, "{name}");
    }
}

/// Runs the step with one paper file `1-a.txt` and the queue `queue`.
/// Gives the new names of the queue.
fn one_new_name(queue: &[&str], vars: &[(&str, &str)]) -> Vec<String> {
    let dir = place(queue, &[("1-a.txt", TASK_A)]);
    let before = queue_names(&dir);
    assert!(queue_step(&dir, vars), "the step must be good");
    let new = added(&dir, &before);
    assert_eq!(new.len(), 1, "{new:?}");
    assert_last(&new, &before);
    assert_kept(&dir, &before);
    assert_eq!(read(&dir, &new[0]), TASK_A);
    new
}

#[test]
fn a_last_name_of_190_characters_gives_a_short_name() {
    let last = long_name("01-a~run-1794000000-0001-1-a", 190);
    let queue = ["00-first.txt", last.as_str()];
    let paper = [("1-a.txt", TASK_A), ("2-b.txt", TASK_B)];
    let dir = place(&queue, &paper);
    let before = queue_names(&dir);
    assert!(queue_step(&dir, &[]), "the step must be good");
    let new = added(&dir, &before);
    let want = [format!("~{ID}-1-a.txt"), format!("~{ID}-2-b.txt")];
    assert_eq!(new, want);
    assert_last(&new, &before);
    assert_kept(&dir, &before);
    // The new files keep the sequence of the paper.
    assert_eq!(read(&dir, &new[0]), TASK_A);
    assert_eq!(read(&dir, &new[1]), TASK_B);
}

#[test]
fn a_name_up_to_the_limit_keeps_the_full_last_name() {
    // 183 bytes - 4 + 1 + 19 + 1 = 200 bytes before the paper name.
    let last = long_name("01-a", 183);
    let new = one_new_name(&["00-first.txt", last.as_str()], &[]);
    let start = last.strip_suffix(".txt").unwrap();
    assert_eq!(new, [format!("{start}~{ID}-1-a.txt")]);
}

#[test]
fn one_byte_above_the_limit_gives_a_short_name() {
    // 184 bytes - 4 + 1 + 19 + 1 = 201 bytes before the paper name.
    let last = long_name("01-a", 184);
    let new = one_new_name(&["00-first.txt", last.as_str()], &[]);
    assert_eq!(new, [format!("~{ID}-1-a.txt")]);
}

#[test]
fn the_short_name_keeps_the_tildes_at_the_start_and_adds_one() {
    let last = long_name("~~b", 190);
    let queue = ["01-a.txt", "~z.txt", last.as_str()];
    let new = one_new_name(&queue, &[]);
    assert_eq!(new, [format!("~~~{ID}-1-a.txt")]);
}

#[test]
fn the_short_name_keeps_high_bytes_at_the_start() {
    let last = long_name("ü-", 190);
    let queue = ["01-a.txt", "~~~a.txt", last.as_str()];
    let new = one_new_name(&queue, &[]);
    assert_eq!(new, [format!("ü~{ID}-1-a.txt")]);
}

#[test]
fn a_follow_up_of_a_short_name_gets_a_name_again() {
    // The last name of the queue is a short name of an earlier run.
    let last = format!("~{ID}-1-a.txt");
    let new = one_new_name(&["01-a.txt", last.as_str()], &[]);
    assert_eq!(new, [format!("~{ID}-1-a~{ID}-1-a.txt")]);
}

#[test]
fn a_different_locale_gives_the_same_long_name_result() {
    let last = long_name("a", 190);
    let queue = ["B.txt", last.as_str()];
    let plain = one_new_name(&queue, &[]);
    let irish = one_new_name(&queue, &[("LANG", "en_IE.UTF-8")]);
    assert_eq!(plain, [format!("~{ID}-1-a.txt")]);
    assert_eq!(irish, plain);
}

#[test]
fn a_different_locale_gives_the_same_short_name_result() {
    let queue = ["B.txt", "a.txt"];
    let plain = one_new_name(&queue, &[]);
    let irish = one_new_name(&queue, &[("LANG", "en_IE.UTF-8")]);
    assert_eq!(plain, [format!("a~{ID}-1-a.txt")]);
    assert_eq!(irish, plain);
}

#[test]
fn a_short_name_above_the_limit_is_refused_with_no_change() {
    // The short name keeps 196 `~` characters and adds one more.
    let last = format!("{}.txt", "~".repeat(196));
    let dir = place(&["01-a.txt", last.as_str()], &[("1-a.txt", TASK_A)]);
    let before = queue_names(&dir);
    assert!(!queue_step(&dir, &[]), "the step must refuse");
    assert_eq!(queue_names(&dir), before);
    assert_kept(&dir, &before);
}

#[test]
fn the_fuzz_seed_stays_a_copy_of_the_sheet() {
    let root = root();
    let seed = root.join("fuzz/seeds/fuzz_sheet/graph.example.yaml");
    let sheet = root.join("graph.example.yaml");
    let same = fs::read(seed).unwrap() == fs::read(sheet).unwrap();
    assert!(same, "the fuzz seed is not a copy of the sheet");
}
