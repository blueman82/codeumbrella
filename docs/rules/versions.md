# Versions and the changelog

The rules of the version number and of `CHANGELOG.md`. The project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The numbers are about the commands, the sheet `graph.yaml` and the files that `init` writes.

A mark such as (D1) points to the entry D1 in `docs/decisions.md`.

## Which number changes

- `scripts/set-version` adds 1 to the last number if `[Unreleased]` has no new line. (D161)
- It also adds 1 to the last number if only `Fixed` or `Security` have new lines. (D161)
- A new line in `Added`, `Changed`, `Deprecated` or `Removed` adds 1 to the middle number. The last number is then 0. A part with a different name does the same. (D161)
- A line with `Breaking:` in `Fixed` changes only the last number. (D161)
- Only the person changes the first number. After 1.0.0, the person sets it for a line with `Breaking:`. (D161)

## How the script finds the new lines

- The script takes the commit on `origin/master` that set the version of today. It counts each line of the full `CHANGELOG.md` there and in the work copy. A line is new only if the work copy has it more times. So a line that only moved is not new. (D161)
- The `git log` command of the script shows no signature, so `log.showSignature` starts no command. (D170)
- The script reads `Cargo.toml` of a commit only as a file. Each other object there stops the script. (D170)
- A repair after the step `set_version` does not start the script again. A repair can move an entry to a different part. The number then stays until the next merge of master. (D161)
- Two runs can have different types of change. The version files then have a `conflict` of only the number. `take_master` and `join_master` repair it with the word `same-number`. (D182)
- The word works on an open merge. In each version file with a `conflict`, the two sides get the number of `origin/master`. It makes no commit. (D182)
- In each `plugin.json`, the script changes only the value of the key `version` of the outer object. (D188)
- After an error of the word, no version file and no index entry has a change. The exit status is 1. (D188)
- An own script needs the text `same-number` for this. Without it, you can get the PR question again. (D182)
- With the word, it adds each file with no `conflict` left to the index, and it makes no commit. It must keep each other `conflict` unmerged. (D182)
- The proof of `join_master` does not find a `conflict` that the script resolves with the lines of master. (D182)
- The same `conflict` can come at a second start of `copy_trial`, after master got a different number. It stops the goal. The person then merges master into the trial branch. (D161)

## After a merge of master

- `scripts/set-version` gives a decision of the run a new number if a decision of master has its number. An entry is of the run if `origin/master` does not have its heading. (D167)
- The marks of that number change only in lines that the same file on `origin/master` does not have. Each line of a new entry of the run also counts. (D167)
- A file below `tests/` stays. The output names it. (D167)
- The output, errors and commit message show each file and setting name with no change, also a backslash. (D170, D188)
- A changed file in a `.git` folder stops the script. Capital letters in that folder name make no difference. (D170)
- Two entries of the run with one number stop the script. A person then gives one entry a different number. (D167)
- A decision number above 9999 in `docs/decisions.md` also stops the script, and so does a new number above 9999. (D167)
- A changelog entry of master goes below the version that master gives it. (D167)
- A new entry that the run had below `[Unreleased]` before the merge stays there. (D174)
- A corrected entry that the run had below a version stays there. (D167, D174)
- `[Unreleased]` and each version then have one heading and one address at the maximum. (D167)
- The versions and their addresses are in sequence, with `[Unreleased]` first and then the newest version. (D174)
- A part of a version has one heading, and a part with no entry gets none. (D174)
- An entry that one side changed or removed can come back in a merge. The script removes it again. (D174)
- The output and the commit message then have the line `set-version: removed again from CHANGELOG.md: <number>`. (D174)
- An entry that the merge gave two times is then there one time. (D174)
- The two sides can give one entry two different texts. The script then stops with an error and changes nothing. (D174)
- The error shows each earlier entry with the text of each side. (D178)
- In a run, `take_master` finds such an entry first. The builder step `fix_merge` then keeps one text with the facts of the two. (D178)
- The builder gets two corrections. The third error, or the last try of `take_master`, stops the run. (D178)
- The person decides if one side has no text for the entry, for example after a removal. The person corrects `CHANGELOG.md`, commits it and uses `codeumbrella resume`. (D178)
- After a merge by hand, the person starts `scripts/set-version` and looks at `CHANGELOG.md` before the push. (D174)
- `join_master` accepts a new decision number after a proof, so you get no second PR question. (D189)
- A decision of the run has a heading that master and the merge base do not have. It gets a new number only if a decision of master has its number. That new number is the next free number. A decision with a free number keeps it, and `join_master` refuses a change of that number. (D189, D217)
- A line of the run about the decision of master also gets the new number. The proof accepts this. (D167, D189)
- A mark below `tests/` keeps the earlier number. The PR text, the paper `lessons` and the follow-up tasks keep it too. (D189)
- The output of `join_master` ends with the new numbers, for example `New decision numbers: D2 -> D4.` (D189)
- `join_master` accepts the moved lines of master. (D167)
- With no line of master to move, `join_master` also accepts a `CHANGELOG.md` that the script repaired. Its lines must prove that the script added no text and removed no entry. (D178)

## The entries

- Each change that a user can see gets an entry below `[Unreleased]`. (D139)
- `scripts/set-version` moves each earlier entry there below its version and date. The builder does this work only if the script did not. A line that is not in `CHANGELOG.md` of the base commit stays in `[Unreleased]`. The base commit is the commit on `origin/master` that set the version of today. (D139, D161, D167)
- An entry uses only the parts of Keep a Changelog. (D160)
- A step for the person goes into the line of its change. (D160)
- A line about a change that stops something that worked before starts with `Breaking:`. It tells what the person must do. (D161)
- A command, an option or a line of the sheet can go away only after a line in `Deprecated`. That line is in an earlier version. (D161)
- Only a `security` fault makes a removal with no such line possible. (D161)
- The planner and the reviewer check the two rules about `Deprecated`. The script does not check them. (D161)
- A version that the person takes back stays in the file, with `[YANKED]` after its date. An example is `## [0.0.5] - 2014-12-13 [YANKED]`. (D161)

## The links

- Each version heading is a link, for example `## [0.1.161] - 2026-12-29`. The addresses are at the end of the file, with the newest first. (D161)
- A version with a tag `v<version>` in the work copy links to `https://github.com/blueman82/codeumbrella/releases/tag/v<version>`. (D161)
- Each other version links to `https://github.com/blueman82/codeumbrella/commit/<full commit id>`. It is the commit that set the version. (D161)
- `[Unreleased]` links to `https://github.com/blueman82/codeumbrella/compare/v<last version>...master`. With no tag, it has the commit id of the last version and not `v<last version>`. (D161)
- With a new version heading, add its address. Then give the address of `[Unreleased]` the new last version, with its tag or its commit id. (D161)
