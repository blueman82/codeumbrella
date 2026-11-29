//! Tests of the copies in locked folders before the first run: the chat page,
//! `AGENTS.md` and the README. The tests read text. No Claude, no Codex.

use std::fs;
use std::path::PathBuf;

const SKILL: &str = "skills/codeumbrella/SKILL.md";

const BEFORE: &str = "Before the first command";

fn text(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    let read = fs::read_to_string(path);
    read.unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

/// The lines of the part with the title `## <title>`.
fn section(rel: &str, title: &str) -> String {
    let page = text(rel);
    let head = format!("## {title}");
    let mut found = Vec::new();
    let mut inside = false;
    for line in page.lines() {
        if line.starts_with("## ") {
            inside = line == head;
        } else if inside {
            found.push(line);
        }
    }
    assert!(!found.is_empty(), "{rel}: no part {title}");
    found.join("\n")
}

/// A text on one line, with one space between two words and no list marks.
fn flat(page: &str) -> String {
    let lines = page.lines().map(str::trim_start);
    let bare = lines.map(|l| l.strip_prefix("- ").unwrap_or(l));
    let joined = bare.collect::<Vec<_>>().join(" ");
    let words: Vec<&str> = joined.split_whitespace().collect();
    words.join(" ")
}

/// The part `title` of `rel` has each of these sentences.
fn has_all(rel: &str, title: &str, sentences: &[&str]) {
    let found = flat(&section(rel, title));
    for one in sentences {
        assert!(found.contains(one), "{rel}, {title}: {one}");
    }
}

/// Where the sentence starts in the part before the first command.
fn at(sentence: &str) -> usize {
    let part = flat(&section(SKILL, BEFORE));
    let found = part.find(sentence);
    found.unwrap_or_else(|| panic!("{SKILL}: {sentence}"))
}

#[test]
fn step_nine_is_only_for_the_first_run() {
    let part = section(SKILL, BEFORE);
    let nine = part.lines().find(|l| l.starts_with("9. "));
    let nine = nine.expect("no step 9");
    let only = "Do this step only before the first run of a project.";
    assert!(nine.contains(only), "{nine}");
    let first = "The first run of a project follows the error \"there are no runs in this folder\" of step 6.";
    has_all(SKILL, BEFORE, &[only, first]);
    assert!(at("8. Make sure") < at(only), "step 9 follows step 8");
}

/// A line without its list mark, and whether it had one.
fn unmarked(line: &str) -> (bool, &str) {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix("- ") {
        return (true, rest);
    }
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    match rest.strip_prefix(". ") {
        Some(item) if rest.len() < line.len() => (true, item),
        _ => (false, line),
    }
}

#[test]
fn each_block_of_step_nine_has_six_sentences_at_the_maximum() {
    let part = section(SKILL, BEFORE);
    let nine = part.lines().skip_while(|l| !l.starts_with("9. "));
    // One block is one paragraph or one list item.
    let mut blocks = vec![String::new()];
    for line in nine {
        let (item, rest) = unmarked(line);
        if item || rest.is_empty() {
            blocks.push(String::new());
        }
        let last = blocks.last_mut().expect("no block");
        last.push_str(rest);
        last.push(' ');
    }
    assert!(blocks.iter().any(|b| !b.is_empty()), "no step 9");
    for block in blocks {
        let ends = |w: &&str| w.ends_with('.') || w.ends_with(".\"");
        let count = block.split_whitespace().filter(ends).count();
        assert!(count <= 6, "{count} sentences: {block}");
    }
}

#[test]
fn the_chat_lists_the_tracked_files_of_the_locked_folders() {
    let sentences = [
        "List the tracked files of the locked folders with `git ls-files -s -- ':(icase).github' ':(icase).claude' ':(icase).codeumbrella'`.",
        "A tracked file is a file that git keeps.",
        "Then list each tracked file with `git ls-files -s`.",
        "A line with the mode `120000` is a symbolic link, so skip it.",
        "A symbolic link is a file that points to a different file.",
    ];
    has_all(SKILL, BEFORE, &sentences);
}

#[test]
fn the_chat_page_tells_what_a_copy_is() {
    let sentences = [
        "A locked file is a copy if a tracked file not in these folders has the same text.",
        "The two lists then show the same id for the two files.",
        "It is also a copy if `AGENTS.md` or `CLAUDE.md` names it as a mirror of such a file.",
        "An empty file is not a copy.",
        "Tell the person each copy and its source file.",
        "With no copy, make no offer.",
    ];
    has_all(SKILL, BEFORE, &sentences);
}

#[test]
fn a_file_that_runs_or_sets_permissions_gets_no_link() {
    let limits = [
        "Offer a link only for a copy in `.claude` with a name that ends in `.md`.",
        "A file that runs or sets permissions gets no link, also if its name ends in `.md`.",
        "Such a file has one of 7 words in the lines at its top. The words are `allowed-tools`, `tools`, `disallowed-tools`, `disallowedTools`, `hooks`, `mcpServers` and `permissionMode`.",
        "Such a file can also have a command that runs when the chat loads it.",
        "Look for these lines in the copy and in its source file.",
        "So `.claude/settings.json`, a hook script and each file in `.github` or `.codeumbrella` get no link.",
        "Tell the person each copy that gets no link, and the cause.",
        "Make no link for such a copy, also after a yes.",
        "Such a copy goes to the person.",
        "Offer a symbolic link to the source file only for the copies that can get a link.",
    ];
    has_all(SKILL, BEFORE, &limits);
    let yes = at("Make the links only after a yes of the person.");
    for one in limits {
        assert!(at(one) < yes, "after the yes: {one}");
    }
    let page = flat(&text(SKILL));
    let broad = "Offer to make each copy a symbolic link";
    assert!(!page.contains(broad), "{broad}");
}

#[test]
fn each_link_is_for_one_file_and_not_for_a_folder() {
    let sentences = [
        "Make each link for one file, not for a folder.",
        "With a folder link, a worker can add new files to the locked folder.",
    ];
    has_all(SKILL, BEFORE, &sentences);
    let yes = at("Make the links only after a yes of the person.");
    for one in sentences {
        assert!(at(one) < yes, "after the yes: {one}");
    }
}

#[test]
fn the_chat_tells_the_risk_before_the_yes() {
    let risk = [
        "Before the person answers, tell this risk.",
        "A worker can write the source file, because that file is not locked.",
        "With the link, that text becomes a file of the locked folder.",
        "A chat with no sandbox reads that file.",
        "A worker can also add a command or a permission to that text after the link.",
        "The chat can then run that command with no sandbox.",
        "The step `no_locked_files` does not see such a change.",
        "If the two texts differ, tell the person that the link removes the text of the copy.",
    ];
    has_all(SKILL, BEFORE, &risk);
    let yes = at("Make the links only after a yes of the person.");
    for one in risk {
        assert!(at(one) < yes, "after the yes: {one}");
    }
}

#[test]
fn the_chat_makes_the_links_only_after_a_yes_with_a_pr() {
    let sentences = [
        "Make the links only after a yes of the person.",
        "Make them by hand, one time, on a new branch, and open a PR.",
        "Each link has a relative path, so it works in each clone.",
        "Do not merge that PR. The person merges it.",
        "After you open the PR, go back to the branch from before.",
        "After the merge, run `git pull`, then start the run.",
        "Do not start the run before the merge, unless the person says to start without the links.",
        "After a no, change no file and go on.",
    ];
    has_all(SKILL, BEFORE, &sentences);
}

#[test]
fn other_files_in_locked_folders_go_to_the_person() {
    let sentences = [
        "Each other file of the locked list that the task changes goes to the person.",
        "For such a file, use the rule \"Work that is not in the run\".",
    ];
    has_all(SKILL, BEFORE, &sentences);
}

#[test]
fn the_top_of_the_chat_page_permits_the_links() {
    let page = flat(&text(SKILL));
    let hand = "You do only the work by hand in \"Work that is not in the run\". You also make the links of step 9 of \"Before the first command\".";
    assert!(page.contains(hand), "{hand}");
    let push = "For the links of step 9 of \"Before the first command\", you push their branch and open the PR.";
    let rules = section(SKILL, "Rules");
    let three = rules.lines().skip_while(|l| !l.starts_with("3. "));
    let three: Vec<&str> = three.take_while(|l| !l.starts_with("4. ")).collect();
    let three = flat(&three.join("\n"));
    assert!(three.contains(push), "rule 3: {three}");
}

#[test]
fn agents_md_tells_the_check_the_risk_and_the_cause() {
    let sentences = [
        "Before the first run of a project, the chat looks for copies of other files. It looks in `.github`, `.claude` and `.codeumbrella`.",
        "The chat offers a symbolic link only for a copy in `.claude` with a name that ends in `.md`.",
        "A file that runs or sets permissions gets no link, and goes to the person.",
        "The chat makes a link only after a yes, on a branch with a PR.",
        "Each link is for one file, because a folder link lets a worker add new locked files.",
        "With such a link, a worker writes text that a chat with no sandbox reads from a locked folder.",
        "A worker can add a command or a permission there, and `no_locked_files` does not see it.",
        "So a link makes the lock weaker for that one file.",
        "The factory makes no link itself, and no wall setting changes.",
        "The cause: in the project muninn, `.claude` skills were copies of `.codex` skills, and a run stopped.",
    ];
    has_all("AGENTS.md", "Safety rules", &sentences);
}

#[test]
fn the_push_rule_of_agents_md_names_the_push_of_the_chat() {
    let sentences = [
        "No worker can push, open a PR or merge.",
        "In a run, only four command steps can: `push`, `find_pr`, `open_pr` and `merge`. They use the set commands in the sheet.",
        "Before the first run, the chat can also push the branch of the links and open its PR.",
        "It does this only after a yes of the person.",
        "The chat does not merge that PR.",
    ];
    has_all("AGENTS.md", "Safety rules", &sentences);
    let rules = flat(&section("AGENTS.md", "Safety rules"));
    let gone = "Only the command steps `push`";
    assert!(!rules.contains(gone), "AGENTS.md: {gone}");
}

#[test]
fn the_chat_rules_of_the_readme_name_the_link_check() {
    let sentences = [
        "Before the first run of a project, the chat looks for copies of other files. It looks in `.github`, `.claude` and `.codeumbrella`.",
        "It offers a symbolic link only for some `.md` files in `.claude`. A symbolic link is a file that points to a different file.",
        "After your yes, it pushes a branch with the links and opens a PR.",
        "You merge that PR.",
    ];
    has_all("README.md", "The queue", &sentences);
    let part = flat(&section("README.md", "The queue"));
    let head = part.find("In a chat, these rules apply:");
    let head = head.expect("README.md: no list of chat rules");
    let check = part.find(sentences[0]).expect("README.md: no check");
    let last = part.find("Each other stop comes to you.");
    let last = last.expect("README.md: no last chat rule");
    assert!(
        head < check && check < last,
        "not in the list of chat rules"
    );
}

#[test]
fn the_structure_of_agents_md_names_this_test_file() {
    let part = section("AGENTS.md", "Structure");
    let row = |l: &str| l.starts_with("| `tests/locked_copies.rs` |");
    assert!(part.lines().any(row), "no row for tests/locked_copies.rs");
}
