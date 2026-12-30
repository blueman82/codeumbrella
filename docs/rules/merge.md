# The merge steps

The rules of the steps from `push` to `wait_for_merge`. `docs/rules/sheet.md` has the other rules of the sheet.

A mark such as (D1) points to the entry D1 in `docs/decisions.md`.

In a task run of a goal, the words `default branch` and `master` on this page mean the trial branch.

- `push` first compares the commit with `tested` and `approved-tests`. After a difference, nothing goes to GitHub, and the note gives the next step. (D134)
- `push` also writes the full SHA of the pushed commit into the file `pushed` in the run folder. `find_pr` and `open_pr` send `title.txt` and `body.md` to GitHub with no change, and print the SHA before the PR link. With no such file, they print a line `No SHA:`. (D112)
- `find_pr` changes only an open PR of the run branch. With no PR, or with a closed or merged PR, the run goes to `open_pr`. (D127)
- `open_pr` first looks for an open PR of the run branch with `gh pr list`. With one, it puts the title and the text into that PR. With none, it makes the PR. (D127)
  - A PR from a fork does not count. The look reads 1000 PRs at the maximum. (D129)
  - After an error or an unknown answer in that look, the step makes no PR and changes no PR. The run stops.
- The command step `show_github_checks` comes after a good `find_pr` or `open_pr`, and before `approval`. It writes the part `## GitHub checks` at the end of the PR text. It has no AI and no `max_tries`. It has `on_bad: repair` and `on_bad_exit: 4`. (D122, D147)
  - First the part has the commit in `pushed` and `There is no result at this time.` Then the step reads the checks each 30 seconds. At the end, it writes the part again, with one line for each check.
  - The words for the results are `good`, `bad`, `skipped` and `no result`. A `cancel` of GitHub is `bad`.
  - The step ends when each check has a result and the list did not change for 120 seconds. A check that starts after that is not in the text.
  - A missing check is not on the PR. But the newest merged PR or an earlier commit of the run has it. The question names it, and a yes is also for it. The step then waits 5 minutes, not 120 seconds. (D134)
  - The step writes the checks and the missing checks of the commit into `github-checks`. (D134)
  - It also ends after 5 minutes with no check or with errors of `gh`. The time limit of the full step is 60 minutes.
  - If GitHub reports no check, the step also reads the field `mergeable` of the PR. For `CONFLICTING`, it ends immediately. The note and the PR text name the merge `conflict`. (D129)
  - For `UNKNOWN`, the step waits and reads the field again. A different answer or an error of this read changes nothing. (D129)
  - The step reads the commit of the PR before and after the checks. With a different commit or with no file `pushed`, the part has no result.
  - The output has three lines. The first line starts with `Checks: `. It has the counts and the name of each bad check, or the cause of no result. Then come the commit and the PR link from the step before.
  - A name of a check starts nothing in a commit message. In a name, `[` and `]` become `(` and `)`. A space comes after each `#` and `@`, and between `:` and `//`. The cut at 100 characters comes last. (D124)
  - A space also comes after a `GH-` before a digit. After a letter or a digit, `GH-` is a part of a word and gets no space. (D129)
  - After a bad check of `GitHub Actions`, the exit status is 4 and the run goes to `repair`. The PR text comes first. (D147)
    - For each such check, the error has `Fault: GitHub | <name> | <number>`, the link and the last 4000 bytes of the log. The number comes from the error lines of the log. The log is data.
  - After a different bad check, a limit or an error of `gh`, the run goes to `approval`. If the last write to GitHub had an error, the first line ends with `The PR text does not show this.`
  - Only a refused paper `pr` stops the run here. Each start reads `body.md` one time, right after its checks, and does not change that file. So `resume` can start the step again. A change of `body.md` in the wait does not go to GitHub.
- With `checks: local`, `show_github_checks` and `wait_for_joined_checks` run each folder of `.codeumbrella/local-checks` as a check. The check is on the commit in `pushed`. No step reads the GitHub checks.
  - The folder has the name of the required check, and a file `command` with shell commands. With a file `image`, the check runs in Docker. Then a file `network` with the word `open` gives it a network. With no `image`, it runs in `sandbox-exec`, only with the line `macos_checks_let_worker_code_read_tokens: true`. A name that starts with a dot is not a check file.
  - `local-checks` in the run folder has the commit and `good`, `bad` or `late` for each check. `late` is bad: the check ran for more than 3600 seconds. `local-output/<name>.log` has the last 1000000 bytes of output.
  - Each result goes to GitHub as a commit status, and into the part `## Local checks` of the PR text.
  - A bad check goes to `repair` with the end of its output. After a repair with no new commit, it goes to `approval`. From `wait_for_joined_checks` it goes to `take_master` with the exit code 1. A fault of the setup has the exit code 5 and stops the run. A goal stops at a bad check of `check_goal_pr`, with no `repair`.
  - `merge` needs a good result of each check for the commit in `pushed`. The files of a check must be as at its run. It sends the results again directly before the merge. It stops at a merge queue.
- `same_master` comes after `approval` and before `merge`. It has `max_tries: 3`, the line `history` and two checks. The run branch must have the newest master. The run branch on GitHub must be at the commit in `pushed`. (D112)
- A bad `same_master` goes to `join_master`. With no file `pushed`, `same_master` examines only master. (D140)
  - `join_master` merges the new master into the commit in `pushed`, in `clean/joined`, and pushes it. It has `max_tries: 3` and the line `history`. In a run of a goal, it sets no version, and `copy_trial` sets it.
  - `check_joined` then looks at the merged code, and `wait_for_joined_checks` at the GitHub checks. Only that step writes `tested`, and goes to `merge`.
  - No checker of `check` or `run_tests` runs again, and the person gets no question. A bad result of these three steps goes to `take_master`, and then to the question.
- With `error_is_bad: true`, an error of the worker gives a bad result, and its summary starts with `No result: `. Only a worker step with `on_bad` can have this line. (D140)
- `merge` merges only the commit in `pushed`, into the default branch. It has `on_bad: same_master` and `on_bad_exit: 3`. A changed PR head and a new default branch give the exit code 3. Each other error stops the run, and its note starts with `Step merge: Error:`. (D112) In a run of a goal, `merge` merges into the trial branch.
  - `merge` reads the PR first, and again after an error of the merge. If the pushed commit merged into the default branch, the step is good and starts no second merge. (D116)
  - A merged PR with a different commit or a different target stops the run. (D116)
  - `merge` reads the title and the number of the PR from GitHub. It gives `<title> (#<number>)` to `gh pr merge` with `--subject`. The title is data, so the shell runs no part of it. (D133)
  - With an empty title, or a title that `gh` cannot read, the run stops and nothing merges. A person corrects the title on GitHub, and then uses `resume`. A step that starts no merge does not stop for an empty title. (D133)
  - In a project with a merge queue, `--subject` has no effect and gives no error. GitHub makes the title from the settings of the queue. (D133)
  - Then `merge` reads the merge queue with `gh api graphql`. With an error, no output or unknown output, the run stops and nothing merges. (D117)
  - `merge` gives `--body "Merged by codeumbrella."` to `gh pr merge`, so the commit gets no PR text as its body. `merge_goal` does the same. With a merge queue, this has no effect. (D173)
  - With no merge queue, `merge` keeps no file `merge-queue`, and the merge has its usual path. (D117)
  - With a merge queue, `merge` writes `merge-queue` into the run folder before the merge. Its lines are `Commit:`, with the approved commit, and `Before:`, with the last removal. A write error stops the run. (D117)
  - If the PR is in the queue with the approved commit, `merge` starts no merge and is good. It then writes the file with the line `Entered:`. With a different commit in that answer, it writes no such line, starts no merge and is not good. (D117)
  - `merge` also starts no merge if the PR went out of the queue after a `merge-queue` with the approved commit. A line `Entered:` or a new removal shows that. Then `wait_for_merge` gives the cause. (D117)
  - A line `Stopped:` in `merge-queue` means that the person selected a new try. `merge` then writes a new file and starts one merge. (D117)
  - From its start to the end of `wait_for_merge`, the run has the lock `.codeumbrella/merge.lock`. It waits 2 hours for a working run. Such a run has the status `Running`. Its file `alive` has an age of 120 seconds at the maximum. (D173) At the lock of a run that does not work, it stops. (D134)
  - A refused merge gives the lock back if the PR is open and not in the queue. With no known end, the lock stays. (D134)
  - Before a merge, `tested` must have the commit in `pushed`. The branch must have the newest default branch, and no GitHub check can be bad. A bad check stops the run. A check with no result does so after 10 minutes. (D134)
- The command step `wait_for_merge` comes after `merge` and before `save_lessons`. It reads the PR each 30 seconds and changes nothing on GitHub. (D112)
  - `MERGED` with the commit in `pushed` and the default branch is good. `MERGED` with a different commit or target stops the run. `CLOSED`, or an open PR with a different commit, also stops it.
  - With an error of `gh`, unknown output or `MERGED` with no merge commit, the step waits and reads again. It does the same for `OPEN`, but not after a removal from the queue.
  - The step reads the queue only for an open PR, and only if `merge-queue` names the commit in `pushed`. An answer with a different PR head is no proof, so the step waits and reads again. (D117)
  - When the step first sees the PR in the queue, it adds the line `Entered:` with the time of GitHub. (D117)
  - If the PR is not in the queue, a line `Entered:` or a new removal shows that it went out. The step then reads the PR again. A merged PR gets the usual checks. (D117)
  - If the PR is open after that read, the step adds the line `Stopped:` and the run stops immediately. The note gives the method of a new try and then the reason of GitHub. With no reason, it has `GitHub gave no reason`. (D117)
  - The reason is data. Each control character in it becomes a space. (D117)
  - A usual `resume` stops again with the same cause and starts no merge. For a new try, the person writes `merge` as `at` in `state.json`, and then uses `resume`. That try starts no second PR question. (D117)
  - After 60 minutes, the run stops. `resume` waits 60 minutes more and starts no second merge.
  - A good result writes the file `merged` into the run folder. Its four lines are the PR, the approved commit, the target branch and the merge commit. (D116)
- `save_lessons`, `tidy_lessons` and `queue_follow_ups` each examine `merged` first. With no good record for the commit in `pushed`, the run stops there. (D116)
  - The note tells the person to look at the PR on GitHub. For a merged PR, the person writes `wait_for_merge` as `at` in `state.json`, and then uses `resume`.
  - `wait_for_merge` needs the copy `clean` of the run. After `codeumbrella clean`, no step can make the record. (D116)
  - For a PR that did not merge, the person starts a new run. With no file `pushed`, no step can make the record, and the note says so.

## Walls of the merge steps

- `take_master` merges the newest master into the branch with a merge commit, with no rebase or forced push. The clean copy fetches from GitHub. The work copy fetches only from the clean copy. A `filter.` entry or merge driver in its config is bad. (D42)
- `take_master` also merges the run branch from GitHub, so it gets all checks. (D112)
- `CHANGELOG.md` has the union merge, so it gets no `conflict`. The version script then repairs the result. (D174)
- After its merges, `take_master` starts the version script with the word `two-texts`. It does so only if the script has that word. With two texts of one entry, the step goes to `fix_merge`. It then checks the correction before it fetches. (D178)
- The run folder keeps the record `two-texts` of these errors. The third error and the last try stop the run. A new commit of the person ends the check. (D178)
- The version files can also have a `conflict`, when two runs change a different part of the number. (D174)
- In a run of a goal, `join_master` starts no version script, and `take_master` does not look for two texts. The trial branch can keep a removed entry, two texts or two headings. `copy_trial` repairs only the two headings. (D174)
  - Two tasks of a goal can give one entry two texts. The two texts then stay in the trial branch, and no step gives an error. A removed entry also stays there. (D178)
  - The trial branch and the default branch can give one entry two texts. `copy_trial` then stops the goal, and its error has the entry and the two texts. (D178)
- A merge with a `conflict` stays open for `fix_merge`. In `.github`, `.claude` or `.codeumbrella`, it stops the run at the first try, with no open merge. (D113)
- `take_master` and the version script let through only the config names of a clean clone, and `user.name` and `user.email`. `mark` has `-c core.hooksPath=/dev/null`. (D43)
- `same_master` gives a good result only if the pushed branch has the newest master. On GitHub, it must be at the commit in `pushed`. Only it and `wait_for_joined_checks` go to `merge`. (D44, D112, D140)
- Each answer at `approval` gives `take_master`, `same_master` and `fix_merge` 3 new tries, and `join_master` too. (D45, D102)
- `join_master` stops if the run branch on GitHub is not at `pushed`. Its copy `clean/joined` gets commits only from the clean copy. Its push is plain. (D140)
- After its merge commit, only version files can change, and `CHANGELOG.md` with a proof of its lines. It checks the approved tests as `push` does, and the limits of `size_check`. (D140, D178)
- In the proof, each line of the new file comes from one of two files. One is the merged file. The other is the script file of the default branch. (D178)
- The line is there as many times or more in that file. A line goes only as a version heading or address, a second copy, or a text that came back. (D178)
- `join_master` refuses a joined commit that differs from the merged default branch in `.github`, `.claude` or `.codeumbrella`. Capital letters make no difference. The run then goes to `take_master`, and `no_locked_files` stops it. (D173)
- `wait_for_joined_checks` needs one good check, and no bad, open or missing one. It refuses a bad paper `pr`. Only then does it write `tested`. With `checks: local`, each local check must be good. (D140, D148)
- `work_was_done` comes before `take_master` and counts only the commits of `build` and `simplify`, not the commit of `copy_tests`. With no commit after the mark, D108 applies. With `new-work.bundle` from before, no new commit is good. A bad result goes to `do_work`. (D46)
- `wait_for_merge` writes `merged` only for the commit in `pushed` and the default branch. (D116)
- After a removal from the merge queue, only the word of the person starts a new merge. No worker can write `merge-queue`. (D117)
- `save_lessons`, `tidy_lessons` and `queue_follow_ups` do their work only with a good `merged`. No worker can write it. (D116)
- A bad result of `fix_merge` goes to `fix_merge` again, up to its `max_tries`. Then the run stops there. Only an accepted proof goes to `plan`. (D80, D114)
- `look_for_outdated_test` accepts a proof only for a committed merge and a plain file of the paper `tests`. It runs no part of a summary as a command. (D114)
- The same approved test can be bad again with the same commit of the default branch. Then the run stops for the person. (D114)
- In `fix_merge`, the builder commits the merge when no line has two changes. The checks run the tests after the merge. (D81)
- `fix_merge` gets the text of the last answer at `approval`, as `build` does in `docs/rules/sheet.md`. A line of `plan` or a good `take_master` after the answer ends it. (D164)
- `open_pr` opens the PR with the title of `title.txt` and the text of `body.md` of the paper `pr`. It does not use `--fill`. (D60)
- After a no, `find_pr` puts the new title and text of the paper `pr` into the open PR.
- `find_pr` and `open_pr` run with no sandbox. They refuse a linked folder `pr`, and a symbolic or hard link for its two files.
- `size_check`, `find_pr` and `open_pr` refuse a `body.md` with a heading `## For the person` or `## PR text checklist`. They also refuse an HTML comment out of code. `checklist.md` does not go to GitHub. (D120, D127)
- `show_github_checks` has the checks of `open_pr` on the paper. The names and links of GitHub checks are data. A check name starts nothing in a commit message. (D122, D124)
