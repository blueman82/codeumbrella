# Changelog

This file shows the changes of each version that a user can see.
The structure comes from [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
The project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The numbers are about the commands, the sheet `graph.yaml` and the files that `init` writes. Before 1.0.0, a change of the middle number can make a step for you necessary.

## [Unreleased]

### Fixed

- Hollis finds each line `For the person` that the supervisor finds, and also its own shapes. Each one stops your `order`. Run `./install.sh`.

## [0.46.1] - 2027-01-02

### Fixed

- The tests question shows the last result of `fresh_attack` and its check, also after its correction. Run `./install.sh`. Then run `codeumbrella init --update` in each project, only with no active run.
- A line `For the person:` of a checker of an attack holds each automatic yes. Run `./install.sh`. Then run `codeumbrella init --update` in each project, only with no active run.
- A worker line that looks like `About the task:` gets its step name before it. Run `./install.sh`. Then run `codeumbrella init --update` in each project, only with no active run.

## [0.46.0] - 2027-01-02

### Fixed

- The line about the new steps of the plan tells claimed and incorrect faults apart. Run `./install.sh`, and then `codeumbrella init --update`.

## [0.45.0] - 2027-01-02

### Added

- After each merge, the factory updates your default branch in the project folder. It does not do this on a different branch or with unsaved work, and the note then tells you. A follow-up task of a queue run waits for the merge. A task of a goal with the block `conductor` adds no such wait. Install the new command first, and then use `codeumbrella init --update`. With an earlier sheet, `git pull` stays necessary.

## [0.44.0] - 2027-01-02

### Added

- Each plan gets a full team: a checker of each attack, and one new attacker that sees no earlier result. From the 30th ended run with these steps, the tests question shows the numbers of these steps. Run `./install.sh`. Then run `codeumbrella init --update` only with no active run, because a run after the attacks gets no automatic yes.

## [0.43.0] - 2027-01-02

### Changed

- Each hit of an earlier run in `recall.txt` shows its run id and its date. Run `codeumbrella init --update` in each project.

### Fixed

- The step `recall` makes each search, also when the first hits have much text. Run `codeumbrella init --update` in each project.

## [0.42.2] - 2027-01-01

### Fixed

- The chat puts `The person gave this no.` before your no about a weaker rule, check or test. It does the same for a weaker wall, hold or automatic yes. The guide `README.md` also tells that you can say what must change at the tests question. Run `./install.sh` again.

## [0.42.1] - 2027-01-01

### Fixed

- The chat adds a random test of a stopped run only with its proof. Run `./install.sh`, and then `codeumbrella init --update` in each project.

## [0.42.0] - 2027-01-01

### Changed

- With `approval: false`, you get the PR question in more conditions. Examples are a changed submodule, a page that a rules file names and a target of a guarded link. A text that the words checker did not check is one more.
- The page of Hollis tells that `ask_person` can let machine checks answer. Start `./install.sh` again to get it.

### Fixed

- Hollis shows each answer with its own text after a skipped tests question.

## [0.41.0] - 2027-01-01

### Added

- At its start, a task also looks for earlier runs and error texts. It also lists the merged changes of its files. A run stops with `Merged before:` if the code does the work of its task. Run `codeumbrella init --update` to get this.

## [0.40.0] - 2027-01-01

### Changed

- At the tests question, you can say what must change in plain words. The chat and Hollis then pick yes or no, and tell you why. For a merge, your clear yes stays necessary. Run `./install.sh` again.

## [0.39.0] - 2027-01-01

### Added

- A test that fails and then is good, with no repair, gets a follow-up task. Run `codeumbrella init --update`.

## [0.38.0] - 2027-01-01

### Added

- The block `ask_person` of the sheet lets machine checks answer the tests question, the PR question or the two. By default you get each question. Machine checks do not find each fault. Update the command, then use `codeumbrella init --update`.

## [0.37.0] - 2027-01-01

### Added

- A command of yours, `.codeumbrella/find-keys`, can look for passwords and keys before each push. `README.md` has an example with `gitleaks`.

## [0.36.0] - 2027-01-01

### Added

- A chat can write a mark for a run that it answers. Hollis then shows `A chat answers this` and gives you no card or signal for it. You can answer at each time. Run `./install.sh` again before a chat writes a mark.

### Changed

- A chat has 60 minutes for its answer in Hollis, not 30. Then the question comes to you.

## [0.35.0] - 2027-01-01

### Changed

- Breaking: after `codeumbrella clean`, `resume` refuses a run with no record of a merge. To start the task again, use the step that `status` names. A run that you merged by hand can then no longer do its last steps.
- `codeumbrella clean` and `codeumbrella stop` also remove the rule files of a run, a full copy of the project files. A stopped run that merged keeps them.
- `codeumbrella stop` keeps the folders of a run that opens its PR at that time.

### Fixed

- After a removal that failed, `status` and `requeue` name a next step that works.
- `status` of a run or a goal after `clean` no longer offers `resume`. A run that merged keeps that offer.
- After `clean` of a goal, `queue`, `run --next` and the page `plan.md` no longer say that it starts its tasks.
- A `resume` or an `answer` no longer continues a run if its `stop` did not come to its end.

## [0.34.0] - 2027-01-01

### Added

- The monitoring shows the processor use of no known task. Start the metrics exporter again for this.
- Each run of the local checks gets a row with its time in the table of the test runs.

### Fixed

- The processor use of a task also counts the commands that ended. The total comes from the kernel. Start the metrics exporter again.

## [0.33.3] - 2027-01-01

### Security

- `codeumbrella init --update` keeps its temp files in `.codeumbrella`. So a Codex worker can no longer change them in the temp folder.

## [0.33.2] - 2027-01-01

### Fixed

- Breaking: `status` refuses a path as a run id, so it changes no file in a different folder. Give only the run id.
- A direction character in a file name of a worker cannot reorder an error.
- `status` shows each line `About the task:` of a question on its own line.

## [0.33.0] - 2027-01-01

### Changed

- Breaking: a message that proved an answer in one run is no proof in a different run of the project. Give the words again then.

## [0.32.3] - 2027-01-01

### Fixed

- Comments on earlier merged PRs can no longer hide the checks of the last merge. Run `codeumbrella init --update` for this step.
- The dashboard no longer shows "closed by clean" for a run that continued after `resume`.
- `scripts/test-cover` no longer counts a word after `--` as the name of a test target. Copy the new script to `.codeumbrella/test-cover`.

## [0.32.2] - 2027-01-01

### Fixed

- A link at `work` of a run, or in its `.git`, also stops the step `work_was_done`. So that step writes no file into a different folder. Run `codeumbrella init --update`.

## [0.32.1] - 2027-01-01

### Fixed

- The chat page puts the text of a task or a goal in single quotes. So the shell runs no code from it.
- The writer no longer takes the summary of a worker as the proof of a sentence. A check result stays a proof. A sentence with no proof stays open, and an `order` in Hollis then waits for you. Run `codeumbrella init --update`.
- The checker takes a stopped command as no result only for a part of the test command. Run `codeumbrella init --update`.

## [0.32.0] - 2027-01-01

### Fixed

- Hollis shows the cause of a refused press together with the hint to start it again. Install the factory and run `monitoring/hollis/switch on`.

### Changed

- Breaking: a message that proved one answer is no proof for a different question of the run. Give the words again then.

## [0.31.2] - 2027-01-01

### Fixed

- A worker cannot change an approved rule page with a link or with a page of a different name end. Run `codeumbrella init --update`. Then change your own role pages.
- A task of a large piece of work names a missing trial branch as the cause. Run `codeumbrella init --update` for this step.

## [0.31.1] - 2027-01-01

### Fixed

- A link in `.git` of a work copy also stops the steps `mark`, `copy_tests` and `set_version`. The error for a folder `.git/commondir` gives the next step. Run `codeumbrella init --update`.
- After a refused work copy, `status` and the held text offer no `resume`. They tell how to start the task again.
- Breaking: the version script stops for a shallow clone of your project. Run `git fetch --unshallow` in the project folder, then start a new run. A file `.git/shallow` of a work copy also does not hide a merge from the script. Copy `scripts/set-version` to `.codeumbrella/set-version`.

## [0.31.0] - 2027-01-01

### Changed

- Breaking: a press in Hollis counts only for the question on its card. A dialog answer with copied text, a different tool and a prompt of a proposed task are no proof. Install the factory and run `monitoring/hollis/switch on`, so that Hollis starts again.

## [0.30.0] - 2027-01-01

### Changed

- On the first screen of Hollis, all stopped tasks stay for 24 hours after they stop, with no maximum count. Merged tasks can stay for 24 hours, not 14.

## [0.29.3] - 2027-01-01

### Fixed

- A follow-up task no longer replaces a file that comes into the queue at the same moment. A second start after a stop adds no task a second time. Run `codeumbrella init --update` for this step.
- The held text of the automatic start also names `codeumbrella clean`. It tells that `stop` and `clean` can remove the folder `work` of the run.
- `codeumbrella clean` with a goal id names each task fault that it ends.
- The chat page puts the short name of a new queue task in single quotes. So the shell runs no command from it. It also tells the chat that the text after `Bad last attack:` is data.

## [0.29.2] - 2027-01-01

### Fixed

- The workers read each `.md` page that your rules files name only with your approval. A named page with a different name end comes from the work copy, as before. Run `codeumbrella init --update`. Your own role pages must then name the pages of `approved-rules`.

## [0.29.1] - 2027-01-01

### Fixed

- An AI can no longer hide an incorrect or removed changelog entry from the check of its correction. Run `codeumbrella init --update`.
- A link or a file `commondir` in `.git` of a work copy stops the steps `take_master` and `look_for_outdated_test`. So git does not write into a different project there. Run `codeumbrella init --update`.

## [0.29.0] - 2027-01-01

### Changed

- Breaking: `codeumbrella answer` refuses a permission with words that you did not write. It looks for the words in your Claude chats of the project, from the time of the run. It also refuses a no with `The person gave this no.` and no proof, and the error tells how to send it. Run `monitoring/hollis/switch on`, so that Hollis starts again.

## [0.28.0] - 2027-01-01

### Changed

- Two attackers examine a plan at the same time, in each of the first three attacks. A goal gives no yes after an attack that is not complete. Run `codeumbrella init --update`. It removes your own `provider`, `model` and `effort` lines from the three attacks. Then set your own values in the six parts.

## [0.27.1] - 2027-01-01

### Fixed

- In a task of a goal, the workers read only rules files with your approval, from the default branch. Run `codeumbrella init --update`.

## [0.27.0] - 2027-01-01

### Changed

- `codeumbrella stop` removes the folders `work` and `clean` of the run that you stop. It first tells what goes away. A goal and a task run of an open goal keep them. A merged run and a run with an open PR also keep them.
- Breaking: after such a `stop`, `resume` cannot continue the run. `status` tells how to start the task again.
- `status` offers `resume` only for a run that can continue.
- `codeumbrella clean` names each stopped run, its cause and its work before it removes its folders.
- The card of Hollis for a stop tells that the work files can go away.

## [0.26.3] - 2027-01-01

### Fixed

- The factory refuses a PR title that can close an issue or stop the GitHub checks. Examples are `fixes #5` and `[skip ci]`. Run `codeumbrella init --update` for this check.

## [0.26.2] - 2026-12-31

### Fixed

- `answer` and `resume` check the run id first. An id that is not a run id removes no file.
- An error about a file in a paper shows no control character of the file name.
- A goal refuses a task with a space or a tab before a key line, such as `Needs:`. After a refusal of `queue_tasks`, correct the file and run `resume`. Run `codeumbrella init --update`.

## [0.26.0] - 2026-12-31

### Changed

- Breaking: a permission in an answer needs a start. Use `The person gave this yes.` for a yes. Use `The person gave this no.` for a no. A task for a weaker hold or automatic yes needs your exact words and their date. Run `codeumbrella init --update` for the pages and `monitoring/hollis/switch on` for Hollis.

## [0.25.0] - 2026-12-31

### Changed

- `init --update` merges the sheet key by key. Your settings stay, and a report tells each change that it replaced or removed.
- `init --update` checks the new sheet before its first write. A bad sheet changes no file.
- Breaking: `init --update` refuses for a `Running` run, an unreadable notebook or a new run folder with no notebook. It also refuses for a run that waits at a step that the new sheet does not have.
- `init --update` changes no file if the new default changed a `{...}` map of yours that has more than one line. Write that map on one line.

## [0.24.0] - 2026-12-31

### Changed

- The checker notes of one run become one queue task with points. Run `codeumbrella init --update`.

### Fixed

- The factory does not give the task of a run again as a follow-up task. Run `codeumbrella init --update`.

## [0.23.0] - 2026-12-31

### Added

- The tests question shows the lines `About the task:` of the first attack. They tell if the work is there today, or if a smaller change is sufficient. Run `codeumbrella init --update` to get them.
- The page of the attacker has questions for more experts, such as reliability, `security` and logs. Run `codeumbrella init --update` to get them.

## [0.22.1] - 2026-12-31

### Fixed

- The factory refuses a follow-up task that weakens a hold or an automatic yes with no answer of the person. Run `codeumbrella init --update`.

## [0.22.0] - 2026-12-31

### Added

- Hollis has three new cards: clean one task, start a goal, and turn the automatic start on or off. Each one needs your press.
- Hollis can be an app on the Home Screen of an iPhone. The button with the phone tells how.
- That app can get a message when a question waits or a task stops. The signal goes through Apple, with no text.
- A phone shows the full ball of Hollis, with its glow. A slow phone gets the light ball.

### Changed

- The automatic start no longer holds a task for a path in `Files:` that a run at work has. `codeumbrella queue` and `status` show no line for it. If a task must wait for an earlier queue task, give it a line `Needs:`.

### Fixed

- On a phone, Hollis shows the text `All is quiet` in one line, not one word on each line.

## [0.21.0] - 2026-12-31

### Added

- The dashboard has a row `Computer`. It shows the memory, the processor use of each task and the 500 newest test runs of workers. A test command in the background does not show.

## [0.20.1] - 2026-12-31

### Fixed

- A point of a yes that names a follow-up task gets a task, or the learner names it. Run `codeumbrella init --update`.
- A change that makes an automatic yes, a hold or a wall weaker with no permission is a fault. Run `codeumbrella init --update`.
- The chat shows each line `For the person` of each check at the PR question. An `order` of Hollis then waits for you. Run `monitoring/hollis/switch on`.
- Each no at the tests or PR question gives a lesson, or the learner tells the cause. Run `codeumbrella init --update`.

## [0.20.0] - 2026-12-31

### Added

- The queue panel of Hollis shows the automatic start, what holds it, and which tasks wait for the same file.

### Security

- In Hollis, press the button for a new queue task if the sheet has `auto_start`. The factory can start that task itself.
- The AI of Hollis can only read in `.codeumbrella`, apart from `lessons.md`. It cannot run `clean` or `goal`.

### Fixed

- A test that Claude stops at its time limit gives no result, not a bad one. This needs `.codeumbrella/test-cover`. Install the new command and run `codeumbrella init --update`.

## [0.19.0] - 2026-12-31

### Added

- A fourth attack examines the last correction of a plan, and the tests question shows its result. In a goal, that question then goes to you. Run `codeumbrella init --update`.
- The planner names each error condition in the spec, and the attacker looks for a missing one. Run `codeumbrella init --update`.

## [0.18.1] - 2026-12-31

### Fixed

- After `codeumbrella clean`, a run with a fault no longer holds the automatic start. `clean` prints a line `Closed:` for each such run.
- No task starts automatically while `queue` or `status` repairs a dead run.
- An error of a queue read at an automatic start starts with `queue: `.
- An empty task file does not start, also with `run --next`. `codeumbrella queue` shows the cause.

## [0.18.0] - 2026-12-31

### Changed

- The name of a new queue task starts with the time in UTC, so a new task goes last. Names of today stay good. Run `codeumbrella init --update` and `monitoring/hollis/switch on`.
- In Hollis, you can say "first" or "last" for a new task, and the card shows its position.
- A chat adds a queue task with `python3 -B monitoring/hollis/queue_names.py add`.

## [0.17.1] - 2026-12-31

### Fixed

- An error of the list of goals does not stop the automatic start of the next queue task. `codeumbrella queue` shows the error.
- A fault that comes while the automatic start counts the runs holds that start.

## [0.17.0] - 2026-12-31

### Changed

- With `checks: local`, the local checks wait for the test position, as the full tests do. Install the new command before you add the line `one_at_a_time` to a command step. An earlier command refuses that sheet. Run `codeumbrella init --update`.
- The builder and the simplifier no longer run all tests when a change can break all targets. The step `run_tests` does the full test. Run `codeumbrella init --update`.

## [0.16.2] - 2026-12-31

### Fixed

- The builder hook refuses a test command with text before the mark, before the tests start. Run `codeumbrella init --update`. With Codex, trust the new hook.
- A repair corrects each location of a fault, and the reviewer names each one. Run `codeumbrella init --update`.
- A kept result of `test_before` needs the same factory version, sheet and role settings. Copy `scripts/test-kept` again.
- Each example of a spec runs in its own clone. Run `codeumbrella init --update`.
- A worker that runs all tests of a Rust project uses the parts from the start. Run `codeumbrella init --update`.

## [0.16.1] - 2026-12-31

### Fixed

- A line that `main` added to an approved test file stops no run at `check_tests`. Run `codeumbrella init --update`.
- A new commit on the default branch stops the wait of the step `merge` before it starts.
- The list of the merged PRs starts with the PR that changed last. But five other merged PRs that change subsequently can push out the last merge.

## [0.16.0] - 2026-12-31

### Added

- With the line `auto_start` in the sheet, the factory starts the next queue task itself. Install the new command before you add the line.
- The command `goal --next` starts the first goal of `.codeumbrella/goals/`. With `auto_start`, the next goal starts after a complete goal.
- With `auto_start`, `queue` and `status` tell about the starts and each task that waits.

## [0.15.3] - 2026-12-31

### Fixed

- A new number for a decision of the run after the yes brings no second PR question. Run `codeumbrella init --update`.

## [0.15.2] - 2026-12-31

### Fixed

- The version script changes only the version of the project in a `plugin.json`. Copy `scripts/set-version` again.
- The error of the version script shows each setting name with no change. Copy `scripts/set-version` again.
- After an error, the word `same-number` of the version script changes no file. Copy `scripts/set-version` again.

## [0.15.0] - 2026-12-31

### Changed

- The size limit of each file of `docs/rules/` is 61440 bytes, not 40960 bytes. Run `codeumbrella init --update`.
- The ball of Hollis has finer lines, and its middle has half of the light.
- A ring of the ball shows each run. The height is the cost, and a stopped run is dim and broken.
- The panels of the ball show the sound, the costs, the steps and how far each task is.

## [0.14.0] - 2026-12-31

### Added

- The line `Package age: 14 days` in `AGENTS.md` or `CLAUDE.md` refuses a package version that is too new. Run `codeumbrella init --update`.
- The line `Many inputs: <tool>` there sets tests with many different inputs. Run `codeumbrella init --update`.

### Changed

- The workers refuse a new mark that turns a check off, with no permission from you. Run `codeumbrella init --update`.
- The workers refuse very long lines that go below a limit for the count of lines. Run `codeumbrella init --update`.
- Hollis shows that the factory chat answers the two questions of its goals.
- The numbers of Hollis show the repairs after a merge.

### Fixed

- A click on a count of Hollis, for example `2 wait for the computer`, opens only the tasks of that count.
- Hollis also shows a stopped task when many tasks are active.
- A new task in Hollis has a stream that you can see.
- A click on the tip of a stream of Hollis opens its task.

## [0.13.0] - 2026-12-30

### Added

- The Grafana screen shows the repairs after a merge.
- A question that waits for 1 hour gives a message on your computer. Start the metrics exporter again.

## [0.12.2] - 2026-12-30

### Fixed

- A run with a different version number than `master` merges with no second PR question. Copy `scripts/set-version` again, and run `codeumbrella init --update`.

## [0.12.1] - 2026-12-30

### Fixed

- A leftover worker no longer blocks `status`, `stop`, `resume` or a goal with the run folder lock.

## [0.12.0] - 2026-12-30

### Changed

- The user checker also tries things that no example names, and records each result. Run `codeumbrella init --update`.
- The reviewer and the attacker give no word point for a comment. With a `ste` line, they also give none for a text that the line checks. Run `codeumbrella init --update`.

## [0.11.2] - 2026-12-30

### Fixed

- Two texts of one changelog entry go to the builder, not to you. Copy `scripts/set-version` again, and run `codeumbrella init --update`.
- A run no longer gets all checks again for a `CHANGELOG.md` that only the version script repaired. Run `codeumbrella init --update`.
- The version script no longer counts the last entry of one merge in the next merge. Copy `scripts/set-version` again.

## [0.11.1] - 2026-12-30

### Fixed

- A named pipe in a paper folder cannot stop the supervisor. The step or `answer` gives an error with the path.
- A leftover worker cannot block `status`, `stop` and `resume` with the file `lock`.
- A command tells the cause when it cannot remove the file `lock`.
- The log of a run says `A chat said` or `Hollis said` for their answers, not `The person said`. Run `codeumbrella init --update` in each project.
- A marked test command that ends with one `&` is no test run.

### Security

- The notebook of a goal keeps the SHA-256 sum of each task file. So a changed task after your yes stops its run.

## [0.11.0] - 2026-12-30

### Fixed

- On a phone, a long text that Hollis says does not hide the last line of a list.
- Unreadable built-in settings of the builder give a line about the maximum time limit. Before, the fault stayed hidden.

### Changed

- Hollis shows a question that the factory chat answers as "The chat answers this". It does not say that question aloud.
- After 30 minutes with no answer, such a question becomes a question for you.

### Added

- The builder gets one warning in the last third of the total time of its step. To get the new page of the builder, run `codeumbrella init --update`.

## [0.10.0] - 2026-12-30

### Changed

- The workers read `AGENTS.md` and `CLAUDE.md` of the approved base commit, not of the work of the run.
- The workers that plan, build and review also read these files of each folder that the change touches.
- Codex no longer reads `AGENTS.md` of the work copy by itself. So your own role pages must name the files of `approved-rules`.
- With no short project map, the planner tells you in its list of decisions.
- To get these changes of the default sheet and rules pages, run `codeumbrella init --update`.
- In Hollis, each bar of the numbers and each stream of a task moves at all times.
- In Hollis, the ring of a task, the cylinder of a step and the memory also move at all times.
- In Hollis, a label on the ring or the cylinder tells if the work is done or at work.

### Added

- Hollis can change a task that waits in the queue. A card shows the lines before and after the change.

### Fixed

- The bars and the cylinder of Hollis do not jump when new facts come or a step ends.
- The click robot of Hollis accepts a click on a step or a card that is open.
- In Hollis, each list of a project shows one task or more. Before, on a small screen it could show none.
- In Hollis, a list scrolls to its next part also if the page gets new data at that moment.

## [0.9.6] - 2026-12-30

### Fixed

- Two runs that each add a line to `CHANGELOG.md` merge with no `conflict`. Copy `scripts/set-version` to `.codeumbrella/set-version` again.
- Hollis waits for 2 seconds of silence before it answers. Before, a short pause stopped your words.
- One question by voice can have 90 seconds, not 30.

## [0.9.4] - 2026-12-30

### Fixed

- A run at the merge lock sees a dead run after two minutes, also with GNU `find`.

### Security

- The line `Joined code:` at the PR question has no character that changes the direction of the text.
- The step `join_master` refuses a joined commit that changes `.github`, `.claude` or `.codeumbrella`.
- The squash commit of a merge gets the body `Merged by codeumbrella.` and no PR text. A line such as `Closes #1` in the PR text can close that issue at the merge, as before. A merge queue ignores this body.
- To get these changes of the default sheet, run `codeumbrella init --update`.

## [0.9.3] - 2026-12-30

### Fixed

- The page of a goal shows `codeumbrella resume` of the goal only if the goal can continue.
- The page of a goal shows a started task as `at work`, also after a different command writes it.
- The page of a goal follows no link in a run folder.
- `status` shows the path of the page and the first run folder path in full. So a long path cuts less of the note.
- After a bad fetch and with long causes of tasks, the note of a goal gives the fetch error first.

## [0.9.2] - 2026-12-30

### Fixed

- After an error, `scripts/measure-rules` keeps the scratch folder if it cannot read the folder `runs` there. It prints the path.
- `scripts/measure-rules --compare` with the same name two times tells only one time about a last line that is not complete.
- `scripts/measure-rules` removes all files that it can from a scratch folder. Before, it stopped at the first error.

## [0.9.1] - 2026-12-30

### Fixed

- `scripts/set-version` prints a file name with a backslash with no change, also in its commit message.

### Security

- A setting for signatures and a commit at the position of `Cargo.toml` start no signature command in `scripts/set-version`. Copy `scripts/set-version` to `.codeumbrella/set-version` again.
- `scripts/set-version` also refuses a `.git` folder name with capital letters.

## [0.9.0] - 2026-12-30

### Added

- In Hollis, the view of a goal opens the page `plan.md` of that goal. Its links open the files of the tasks.

### Changed

- A build, a repair, a merge repair and a simplification run only the test targets that their change can break. `check_tests` runs all tests, as before. To get the new rules pages, run `codeumbrella init --update`.

### Fixed

- The click robot of Hollis closes each new window. Before, a new window stopped its clicks on the phone size.

## [0.8.0] - 2026-12-30

### Changed

- The four readers of a change check it first. The full tests run only after their good results, so a refused change uses no full test.

## [0.7.2] - 2026-12-30

### Fixed

- After a merge of master, a decision number no longer comes two times, and changelog lines go below their version. Copy `scripts/set-version` to `.codeumbrella/set-version` again.

## [0.7.0] - 2026-12-30

### Added

- Each goal has one page `plan.md` in its run folder. It shows what you must do, each task with its result, and the result of the goal. `codeumbrella status <goal run id>` and the question about the list give its path.

### Fixed

- On the phone, a list and the box for the cause of a no do not overlap.

## [0.6.0] - 2026-12-30

### Changed

- A timer can start the checks of Hollis each night. A new fault becomes one task in the queue. `monitoring/README.md` tells how to install it.
- In the box of a step, a click on a line opens that moment.
- Below the rings of a step, Hollis tells which step you look into and what a ring is.

### Fixed

- Hollis shows the merge as the last step of a task, in green. After your answer to a question, its panel also shows what came next.
- Hollis shows each command that stopped a task, for example a bad push or a bad merge. Before, a second try hid some of them.
- Hollis shows the plan, the tests, a task and a goal as formatted text, with headings, lists and tables. Before, you saw the marks of the text.
- No mark in a test can hide a part of the text below a question in Hollis.
- The name of a task is next to its light on the first screen.
- The name `codeumbrella` shows in each view of Hollis.
- The light of a task that waits for you moves slowly and gathers at the ball. Before, it did not move.
- The ball of Hollis stays in its position when you send a no.
- A click on a different part of the screen stops the tour of Hollis for that time.
- The next question does not move the ball of Hollis, and a long project name shows in full.

## [0.5.0] - 2026-12-29

### Changed

- The text of a yes gets to a worker. `build` gets it from `look_at_tests`. `fix_merge` gets it from `approval`. Run `codeumbrella init --update` in your project.

## [0.4.0] - 2026-12-29

### Changed

- The first screen of Hollis shows each task as a stream of light. It stops at the ball for your two questions, and goes into the history after the merge.
- A question for you is below the ball with its buttons, and the ball is orange. A list of tasks has no yes there. You answer it in a chat.
- The top of the screen shows how many tasks are at work, wait for you or stopped. Projects, problems, memory and numbers open there. The ball stays in its position when a list opens. On the phone, `All` opens them.
- On the phone, the names of your other tasks stay below a question. Swipe them to the side.
- The bottom shows each day of the factory: green merged, pink stopped. You can hide a stopped task on the first screen.
- The other views of Hollis have the same light. The steps of a task are one stream around the ball. In the memory, each light is one task.
- The panels of Hollis are dark, and their corner lines have the colour of the project.
- Orange is only for what waits for you, and green is only for merged work.

### Fixed

- Hollis continues to speak when you click a task, a name or a button. A click on the ball, a click next to the tasks, or Escape stops the voice.
- A task with no sign of life does not show `At work`, also in a goal.
- After a write error, `scripts/measure-rules` prints the path of the scratch project and the result.
- A last line that is not complete in a result file no longer stops `scripts/measure-rules`.
- `scripts/measure-rules` prints the path of a scratch folder that it cannot remove.

### Security

- The hidden check of `scripts/measure-rules` starts `/usr/bin/sandbox-exec`, not a file from `PATH`.

## [0.3.0] - 2026-12-29

### Added

- The last question of a goal and its PR list each manual step and each line `Not run:`.
- They also list each approved test of a task that changed after its merge. Run `./install.sh` and then `codeumbrella init --update` in each project.
- The question tells for how many tasks the manual steps or the changed tests are not known.

### Changed

- The PR text of a goal names each task with its merge commit and the tested commit. It tells only the tests and examples that ran.
- The PR text of a goal has no link to a chat with an AI.
- A goal stops if the work of a task is not in the trial branch.
- It also stops if the tests and the PR would use different commits.
- After a kill of only the command of a task, the goal starts that task again one time.

### Fixed

- Two commands can no longer work on one run when `ps` does not find the first one.
- The work copies use the git name and email of the project.

## [0.2.0] - 2026-12-29

### Added

- `scripts/measure-rules` runs three saved tasks and shows the result, the cost and the time. It compares them with an earlier result.

### Changed

- A click on a project that is at work opens its task or its goal. With two or more tasks at work, they show below its name. Click on one to open it.

## [0.1.162] - 2026-12-29

### Added

- Hollis has plain words for a goal and its tasks. `Complete, not merged` is a task that merges with its goal. `Tasks in the queue` is a goal that put its tasks in the queue.
- Hollis shows a goal as a picture: its tasks go in their sequence into the ball. Click on a task to see its text, its result, its cause and the task that it waits for. The phone shows a list.
- You can give Hollis pictures, videos and files. Drop them on the page, paste them, or click `+`. On the phone, `+` opens Photos, the camera or Files. An AI with no tools looks at them. Click `Forget the files` when you are done.

### Changed

- A click on a task in the queue opens its text. The folder `Queue` in `Files` shows the names of the tasks.
- A click on a project that is at work opens its task or its goal. With two or more tasks at work, the page shows only that project, as before.
- The version number shows the type of the change. A repair changes the last number. A new or changed thing changes the middle number. Copy `scripts/set-version` to `.codeumbrella/set-version` again.

### Fixed

- The lock screen also shows when Hollis refuses a large file.
- With all tasks of the queue open, the list of the tasks above it stays in view.
- A text with `@` and a path no longer puts that file into the talk with Hollis.
- Hollis no longer shows such a task or goal as work that goes on.
- Your own words are easy to read while Hollis answers. They are larger and brighter, on a dark background. The label at the mouse pointer stays away from them.
- Each file in `Files` uses the full width of the window, and a line of code stays one line. A very long line moves to the side.
- A file above 300 KB in `Files` has the button `Show more of this file`. Before, only its first part was there.
- The name of a project stays on one line in the list of the projects.

## [0.1.161] - 2026-12-29

### Added

- The sheet can have the block `conductor`. Then one yes for a goal starts the runs of its tasks, and the factory answers their questions.
- The tasks go into a trial branch. At the end, the factory tests the goal, does its examples and asks you one question.
- The default sheet has 12 new steps and a new type `runs`. With no block, nothing changes.
- Hollis, the exporter and Grafana know the new steps. A task of a goal has the status `Trial` until the goal merged.
- You can turn on Hollis from your phone when you are away. The phone uses Face ID or its passcode. Set it up one time at home, after the code.
- Hollis has the button `Files`. It shows the folders and files of your projects, and you can only look. A task and a step also have it, and there it opens the plan of that task. A JSON or JSONL file shows as parts that open. It works on the phone too.
- A file that can hold a key or a password stays closed. In other files, Hollis hides the keys and passwords that it finds.
- An earlier command refuses a sheet with the new type `runs`. Install this version before you update a project.

### Changed

- The button with the phone has `Pause the phone` and `Remove this phone`. Before, it had only `Turn off the phone`, and then you could not come back from away.
- A phone from before has no Face ID. Click `Get a new code`, type the code on the phone, and set up Face ID.
- A click on that button changes nothing if you have a phone. A new code comes only after a click on `Add a new phone` or `Get a new code`.

### Fixed

- While Hollis talks, the label `Start` of a step no longer covers the words.

## [0.1.160] - 2026-12-29

### Changed

- No change that a user can see: this file gets five missing entries.

## [0.1.159] - 2026-12-29

### Changed

- A checker command that names no test target no longer needs a good run after it. The good runs before and after it count together.
- With `--tests` or `--all-targets`, such a command stays bad, because `cargo` runs tests. A `--test` with no name also stays bad before a different word.
- Copy `scripts/test-cover` to `.codeumbrella/test-cover` again. The copy of before can accept a bad test run.

### Fixed

- A second start of the step `required_checks` after a kill no longer gets the exit code of the first start.

## [0.1.158] - 2026-12-29

### Fixed

- The step `recall` also finds hits for a task that you give directly, with `codeumbrella run "<task>"`. Before, it made no search for such a run.
- If the step makes no search, its result tells the cause.

## [0.1.157] - 2026-12-29

### Changed

- The sheet can have the block `busy`. A step then waits while the load of the computer is too high. With no block, no step waits for the load. With or without the block, the time of a step no longer includes its wait for the test position.
- The block has `max_load`, `max_wait_minutes` and the optional list `no_wait`. After the maximum, the step starts, and one line tells it.
- The values `max_load: 100, max_wait_minutes: 30` are for a computer with 12 cores. `sysctl -n hw.ncpu` gives the count of the cores.
- Each start of each step can wait for the full maximum. So a run has no maximum in total. Runs that waited can start together.
- `status`, Hollis and Grafana show a wait as a wait, not as work. Grafana also shows the load of the computer.
- An earlier version refuses the block `busy`. Install this version before the block goes into a sheet.

## [0.1.156] - 2026-12-29

### Added

- `codeumbrella goal "<goal>"` divides a large goal into small queue tasks. A worker that only reads proposes them, and a command step sets their sequence. You give one yes to the list before a task goes into the queue.
- The sheet has the line `goal:` and five steps for a goal. The role `task_planner` is new.
- An earlier command refuses a sheet with the line `goal:`. Install this version before you update a project.

## [0.1.155] - 2026-12-29

### Changed

- A run sees the end of a worker sooner. The supervisor looks for it after 10 milliseconds, and not only each 500 milliseconds. Each next pause is two times as long, up to 500 milliseconds.
- A worker that does work is not stopped by the clock. `--step-minutes` sets the limit with no new output. The limit in total is 3 times that.
- At a time limit, the commands of the worker end too.
- Only one `test_before` or `check_tests` works at a time on the computer. A different run waits, and `status` tells it. The wait does not count in the time limit.
- A second run on the same commit then uses the result of the first `test_before`.
- The user checker does no full test run.
- A checker command that names no test target does not make a test step bad. A good run of that full part must come after it.
- The builder, the planner and the plan attacker have rules about time. They stop test runs and measures that are not necessary for the work.
- The builder writes the run id into each copy of the project that it makes in the temp folder. Thus `codeumbrella clean` finds the copy.
- Copy `scripts/test-cover` to `.codeumbrella/test-cover` again. Without the new copy, a command that names no test target stays bad.

## [0.1.154] - 2026-12-28

### Added

- The sheet can have the line `checks: local`. The checks before a merge then run on this computer, and you do not wait for GitHub. With no line, the GitHub checks count as before. A bad local check goes to `repair`, as a bad check of `GitHub Actions` does.
- To use local checks, do the steps in the part `Run the checks before a merge on this computer` of `README.md`. First read its warning about macOS.

### Changed

- Hollis has the logo of codeumbrella. Orange, with the two lines of the "u", shows a task that waits for you.
- Hollis shows a problem in pink, with the sign × or with white ends. A merged task is always green.
- Hollis shows which queue tasks wait for an earlier task, and the cause. His card starts the first task that does not wait.
- Hollis shows the number of the try if the same fault comes back, and what the repair is for. A task with no more tries is `Parked`.
- Hollis shows the checks on this computer as a step with its time. Their result is above the Yes button of the PR question.

### Fixed

- When you look at an earlier time, the project list of Hollis tells which project waited for you. Before, it said `quiet`.
- With `checks: local`, an `order` of Hollis can merge a task. Before, Hollis looked for the results on GitHub only.

## [0.1.153] - 2026-12-28

### Added

- A step of the sheet can have the line `history`. Its commands give the number of the try and a text for the worker.
- A worker step can have the line `again_model`. It gives the model for each try after the first one.
- After three tries for the same fault, the run makes one new plan. If the fault stays, the run stops with `Parked:`.
- The planner can divide a task after such a fault. The other demands go into a follow-up task.
- A Claude builder gets the word reports for `.md` files while it works. This is for a sheet with a `ste` line.

### Changed

- A try of a step counts only for a fault that came before. A new fault or a checker with no result uses no try.
- A bad check of `GitHub Actions` goes to `repair` with the end of its log. No question comes before that. With no new commit, the PR question shows the bad check.
- After a stop with `Parked:`, the chat starts the next task of the queue.
- An earlier command refuses a sheet with the new lines. Install this version before you update a project.

## [0.1.152] - 2026-12-28

### Added

- A queue task can wait for an earlier queue task. The line `Needs: <queue file name>` in its file names that task.
- `codeumbrella queue` shows the cause for each held task in a line `Held:`.
- `queue` and `run --next` show the run that freed a task with a line `Needs:`.
- The cause tells you to use `resume` if a stopped run merged its PR.

### Changed

- `codeumbrella run --next` starts the first task that is not held. If each task is held, it gives an error.
- `run --next` shows each file that it skips, with the cause.
- Hollis gives no card for the next task of the queue if the first task has a line `Needs:`. Start it in a chat.

## [0.1.151] - 2026-12-28

### Added

- Hollis on your phone. The button with the phone on his page gives an address and a code. It uses Tailscale, a private network with only your own devices.
- For the phone, install Tailscale on the computer and on the phone. Sign in with the same account on the two.

### Changed

- GitHub does not run the tests. Run them on your computer before each merge. GitHub continues to build releases, and to look for bad packages each night.
- A checker must run each part of the test command in full. Runs in parts count, one for each test target. Copy `scripts/test-cover` to `.codeumbrella/test-cover`.
- A bad test command of the builder does not send a good repair to a new plan. An example is an incorrect target name.
- A good `test_before` counts for 24 hours. Copy `scripts/test-kept` to `.codeumbrella/test-kept`.
- A repair of only the PR text keeps the good results of the checkers that do not read it.
- The plan attacker runs only the new, changed and bad tests. The full test run comes after the build.
- Run `codeumbrella init --update` for the new sheet and rules pages.

### Fixed

- With two open pages of Hollis, only the page that you touched last hears you and speaks. Before, each page gave an answer.

### Security

- No other command can get the address of Hollis during an update or after an error. macOS holds it.

## [0.1.150] - 2026-12-28

### Added

- `./install.sh` on a Mac shows the ball of Hollis and each step, in a terminal. It puts two questions to you before the work: Hollis, and the Grafana charts.
- A yes to Hollis also starts the history of all runs, with the task texts. The default answer of each question is no.
- `monitoring/hollis/switch history` and `monitoring/hollis/switch charts` start these parts at a subsequent time.
- `./install.sh` puts two questions to you on a Mac: Hollis and the charts. With no yes, the two stay off. A yes keeps the task texts of all runs.

### Fixed

- Hollis says each answer one time, also when a hook sends the answer back to the AI.

### Security

- Hollis reads no file through a link in the queue. His card always shows the task that the factory starts.

## [0.1.149] - 2026-12-28

### Added

- `monitoring/hollis/` is Hollis, a page that shows the tasks of all projects and speaks with you.
- Hollis also starts, stops and answers tasks on your word. Nothing starts before your yes to a card.
- The first screen of Hollis shows each project: its tasks at work, its queue, and if your answer is necessary. A click shows only that project.
- Hollis shows the queue of each project and the AI model of each step.
- With an `order`, Hollis answers the two questions of the tasks that you name. It ends at the time that you give.
- Hollis can use the tools of Claude Code. When your guard or auto mode stops a tool, a window shows the command and tells what it does. Only your button is a yes.
- Hollis shows and tells each number of the Grafana dashboard. Click `The numbers`, or ask him.
- The words `Wake up, Hollis` open and start the page. They are off until you turn them on. The page listens only while it sleeps and you can see it.
- After an error or a restart of the computer, Hollis starts again and continues its `order`.
- `./install.sh` puts one question about Hollis to you on a Mac. With no yes, Hollis stays off.

### Fixed

- The dashboard table `Sleep time of each run` answers in much less than one second. Before, it read all sleep samples for each run.

### Security

- No worker can read the folders of the usual browsers on a Mac. A browser keeps the key of Hollis there.

## [0.1.148] - 2026-12-28

### Added

- The builder gets a warning when the same error comes three times in one try. An installed Codex can skip this warning.

### Changed

- A good result of the builder needs a good test run after its last edit. This applies to a task with a line `Test command:`. With no such run, the step is bad, and its summary starts with a line such as `No test run:`.

## [0.1.147] - 2026-12-28

### Added

- A worker step of the sheet can have the line `error_is_bad`. With it, an error of the worker goes to `on_bad`.

### Changed

- After a clean merge of master, the run merges with no second question.
- The question comes again after a `conflict`, a problem in the merged code, or no good GitHub check.

## [0.1.146] - 2026-12-28

### Changed

- The role pages of the builder, the checker, the learner and the reviewer agree with the limit rule. For code, only a limit with a correct cause in the spec can have no test.

## [0.1.145] - 2026-12-28

### Changed

- This version changes nothing that you see in the factory. It changes only the rules and the history of this project.

## [0.1.144] - 2026-12-28

### Fixed

- A command unlocks the folder of its run at its end. Before, the next command on the same run sometimes gave the error `another command works on this run`.

## [0.1.143] - 2026-12-28

### Changed

- A removed or changed line of an approved test stops the push. Only some added lines are good, for example a line for a lesson test.
- A run pushes and merges only the commit that the checks tested.
- Only one run of a project merges at a time. A second run waits for the first one.
- A merge stops at a bad GitHub check. It also stops at a missing check that the PR question did not show.

## [0.1.142] - 2026-12-27

### Changed

- The last item of the PR checklist gets `[x]` if the diff or the run log shows each sentence. Before, a test result kept it at `[ ]`.

## [0.1.141] - 2026-12-27

### Added

- Each worker step and the line `inspector` of the sheet have the lines `provider:`, `model:` and `effort:`.
- The optional block `global_override` sets the three values for all workers.
- One error names each step with a missing line before a run starts.
- `init --update` names each step of your sheet that you must correct.

### Changed

- Breaking: The line `provider:` of the sheet replaces the line `tool:`. In `.codeumbrella/graph.yaml`, change each line `tool:` into `provider:`. Add each missing line `provider:`, `model:` and `effort:` that the command names.
- A run that waits for your answer can continue after you correct the sheet.

### Removed

- Breaking: The option `--tool` is gone. Remove it from your commands and scripts.
- Breaking: The default provider, model and `effort` are gone. Add the lines `provider:`, `model:` and `effort:` to each worker step.

## [0.1.140] - 2026-12-27

### Added

- With a `ste` line, a Claude worker corrects the words of its paper while it writes. A Codex worker gets no such check.

## [0.1.139] - 2026-12-27

### Changed

- At the PR question, the chat shows each spec example with its result: `agrees`, `differs` or `Not run:`.
- Before a yes, each `Not run:` example needs a result, or a decision to accept it with no result.

## [0.1.138] - 2026-12-27

### Changed

- The planner lists uses and unclear points that change the result. For a change of behaviour or structure, it compares two designs.
- The attacker names the callers and dependency limits that it examined. Each measurable limit gets a test or a cause.

## [0.1.137] - 2026-12-26

### Changed

- The lines `Required check` come before the result of the attack, so the status text shows them.

### Fixed

- A marked test command that writes its output to one file in `$TMPDIR` no longer gives `Hidden exit code:`.
- The step `merge` gives the merge commit the title of the PR and its number.

## [0.1.136] - 2026-12-26

### Added

- You can give one worker role the socket of one local service, such as Docker. The access is off by default.
- To use it, add the socket path to the settings file of that role in `.codeumbrella/roles/`.

## [0.1.135] - 2026-12-26

### Removed

- Breaking: The code for Linux is no longer there. The factory is only for macOS. A clock change on Linux can hide a live command. Use a Mac, or stay at the version before.

## [0.1.134] - 2026-12-26

### Fixed

- A full disk or sudden stop no longer leaves an empty `lock` file that blocks the run.
- On Linux, a change of the computer clock no longer makes `status` show a live run as Stopped.
- The supervisor prints one line when it cannot write the record of a command.

## [0.1.133] - 2026-12-26

### Changed

- For a PR with a merge `conflict`, `show_github_checks` names the `conflict` and does not wait for checks.
- Breaking: A run from an earlier version with a linked sheet stops one time at `required_checks` or `mark`. Do what the text of the stop says.

### Fixed

- `required_checks` sees a change of a linked sheet. The PR text check finds more hidden HTML comments.
- `open_pr` finds its PR in a list of up to 1000 PRs. A check name such as `high-load` stays with no change.

## [0.1.132] - 2026-12-26

### Fixed

- After a sudden stop, the repair ends a live step command, such as `git push`, before a new start.
- `stop` and the repair no longer take a command of a different run for the command of this run.

## [0.1.131] - 2026-12-26

### Changed

- The PR text check refuses each HTML comment that is not in code.

### Fixed

- The steps `open_pr`, `queue_follow_ups` and `clean_up` can start again after a stop with no second PR or task.
- Two runs at the same time no longer remove the lessons of each other from `.codeumbrella/lessons.md`.

## [0.1.130] - 2026-12-26

### Added

- `codeumbrella queue` shows a run that has a task and did no step, in a line `Not started:`.

### Changed

- Breaking: `requeue` refuses a run that merged its PR. For a PR that did not merge, close it and use `requeue <run-id> --not-merged`.

### Fixed

- A sudden stop during `run --next` no longer loses the queue task.

## [0.1.129] - 2026-12-26

### Added

- An optional step `required_checks` runs each required test with a good and a bad input before the tests question.
- To use it, add check files and a runner in `.codeumbrella`. Then set `next: required_checks` in `ste_check_plan`.

## [0.1.128] - 2026-12-26

### Changed

- With no line `Checks:` at the PR question, the chat reads the GitHub checks itself.

### Fixed

- The PR text check refuses an HTML comment with no end. A GitHub check name can no longer close an issue or stop checks.
- `queue` and `run --next` errors print no terminal codes. The learner keeps a follow-up task until the change repairs it.

## [0.1.127] - 2026-12-26

### Fixed

- `queue` prints no terminal codes from a task file. `requeue` gives the path and cause of a lock error.
- A `BOM` at the start of `body.md` no longer hides a heading from the PR text check.

## [0.1.126] - 2026-12-26

### Added

- The new step `show_github_checks` waits for the GitHub checks before the PR question, for 60 minutes at the maximum.
- The PR text shows the result and link of each check. The PR question shows the counts of good and bad checks.

## [0.1.125] - 2026-12-25

### Fixed

- When one checker gives no result, the other checkers keep their results. `resume` starts only the checkers with no result.

## [0.1.124] - 2026-12-25

### Changed

- The PR text on GitHub tells only the change. The checklist stays in `checklist.md`, and the manual steps stay in `spec.md`.
- At the PR question, the chat shows the title, each open checklist item and each manual step.
- The writer corrects a sentence of the PR text that does not agree with the change.

## [0.1.123] - 2026-12-25

### Changed

- Breaking: A task with a line `Limit check:` and no line `Test command:` stops before the plan. Add the line `Test command:` to the task.

### Fixed

- A refused summary of a builder no longer counts as proof that an approved test is incorrect.

### Security

- Some steps that read the work copy with no sandbox can no longer start a git fetch.

## [0.1.122] - 2026-12-25

### Fixed

- An incorrect test command of a checker gives a second check of that checker only. It uses no try of `repair`.

## [0.1.121] - 2026-12-25

### Added

- At the PR question, the chat gives the commit that each check used, or says that it is not known.

### Fixed

- The run stops with the reason when GitHub removes the PR from the merge queue. Only your yes starts a new merge.

## [0.1.120] - 2026-12-25

### Changed

- `save_lessons`, `tidy_lessons` and `queue_follow_ups` work only with a record of the merge.

### Fixed

- After an error of a merge that GitHub did complete, `merge` starts no second merge.

## [0.1.119] - 2026-12-25

### Added

- A task can have a line `Limit check: <command>`. The new step `check_limit` runs it after each merge of the default branch.

### Changed

- Breaking: Without `jq` on your computer, the step `set_version` stops each run. Install `jq`.

### Fixed

- After a merge, the attacker checks the corrected tests on the new commit of the default branch.

## [0.1.118] - 2026-12-25

### Changed

- When a merge makes an approved test incorrect, the planner corrects it, and you see the new test.
- The run stops for you if the same test is bad again with the same commit.

## [0.1.117] - 2026-12-25

### Fixed

- A merge with a `conflict` stays open for the builder, so new `.github` files no longer stop the run.
- A `conflict` in `.github`, `.claude` or `.codeumbrella` stops the run at the first try.

## [0.1.116] - 2026-12-25

### Added

- The new step `wait_for_merge` waits until GitHub reports the merge. Only then the factory writes lessons and follow-up tasks.

### Security

- Only the commit of your yes can merge. A new commit gets all checks, and you get the PR question again.
- Breaking: A run from an earlier version that waits for its merge stops at `merge`, and nothing merges. Look at the checks of its PR, and then merge the PR on GitHub.

## [0.1.115] - 2026-12-25

### Changed

- No change that a user can see: the limit for supervisor code is 2400 lines.

## [0.1.114] - 2026-12-23

### Added

- You can run your own check before the PR. Add `.codeumbrella/supervisor-check` and set `next: supervisor_check` in `ste_check`.

### Changed

- The exit code of your test command sets the result of `test_before` and `check_tests`.
- `test_before` gets one second try.

### Fixed

- `stop` also ends the children of child commands. A long worker prompt no longer exceeds the command limit of the system.

## [0.1.113] - 2026-12-17

### Fixed

- A run no longer stops when the approved tests hold the full change and the builder has no commit.

## [0.1.112] - 2026-12-17

### Changed

- `codeumbrella stop <run-id>` also ends a run that waits at a question.

## [0.1.111] - 2026-12-16

### Changed

- Workers write no test that reads the text of a role page. The reviewer reads these changes.

## [0.1.110] - 2026-12-16

### Changed

- No change that a user can see: a test helper with no user is no longer there.

## [0.1.109] - 2026-12-12

### Added

- The new step `recall` searches `muninn`, the store of earlier chats, and the planner reads the hits.
- The builder and the learner also run `muninn search`. A computer with no `muninn` gives no error.

## [0.1.108] - 2026-12-12

### Changed

- The Rust language page tells workers the test target name of a folder in `tests/`.

## [0.1.107] - 2026-12-12

### Changed

- `ARCHITECTURE.md` shows the parts and the path of a task in 9 diagrams.

### Fixed

- `install.sh` and the tests remove their temporary folders.

## [0.1.106] - 2026-12-11

### Changed

- Each answer of yours, yes or no, gives the steps of the new cycle their tries again.

### Fixed

- A dead run with no `lock` file no longer shows Running with no end. The repair stops it.

## [0.1.105] - 2026-12-11

### Added

- The new step `test_before` runs your test command in the worker sandbox before the plan. A bad result stops the run.

### Changed

- The chat no longer runs your test command before it starts a run.

## [0.1.104] - 2026-12-11

### Changed

- No change that a user can see: the GitHub workflows and one test changed.

## [0.1.103] - 2026-12-11

### Changed

- `./install.sh` downloads the built command from the GitHub release of your commit. With no good file, it builds the command.

## [0.1.102] - 2026-12-11

### Fixed

- The supervisor prints one line when the computer clock is before 1970.

## [0.1.101] - 2026-12-11

### Fixed

- A second metrics exporter no longer removes the rows that the first one writes.

## [0.1.100] - 2026-12-11

### Fixed

- Grafana reads a complete copy of the metrics database, and its dashboard shows no plugin error.

## [0.1.99] - 2026-12-10

### Added

- A Claude role can connect to `api.anthropic.com` for a live Claude session. The access is off by default.
- To use it, set `"allowedDomains": ["api.anthropic.com"]` in `.codeumbrella/roles/<role>.claude.json`. Each other value stops the step.

## [0.1.98] - 2026-12-09

### Changed

- No change that a user can see: one function removes the heartbeat file `alive`.

## [0.1.97] - 2026-12-09

### Added

- The line `inspector` of the sheet accepts `model` and `effort`. The default sheet sets `sonnet` and `medium`.

## [0.1.96] - 2026-12-09

### Changed

- The attacker also looks at the plan as experts of its fields do, and checks each fact of the spec.

## [0.1.95] - 2026-12-09

### Fixed

- The user checker no longer leaves its server on after its work.

## [0.1.94] - 2026-12-09

### Security

- Breaking: The factory refuses a project path with characters that can change the Claude settings. Move the project to a folder with a different name.

## [0.1.93] - 2026-12-09

### Changed

- No change that a user can see: one test helper reads the run id differently.

## [0.1.92] - 2026-12-09

### Changed

- The Java standards page has plainer words in two positions.

## [0.1.91] - 2026-12-09

### Changed

- The JavaScript standards page has a sentence in the active voice.

## [0.1.90] - 2026-12-09

### Changed

- One shell command of a Claude worker can run for 20 minutes, with no background commands.

## [0.1.89] - 2026-12-09

### Fixed

- The line `Note:` of `codeumbrella status` shows no terminal codes or control characters.

### Security

- New versions of `serde` and `serde_json` remove two warnings of the package check.

## [0.1.88] - 2026-12-06

### Fixed

- The step `queue_follow_ups` uses a short queue file name when the full name is too long.

## [0.1.87] - 2026-12-06

### Added

- The folder `monitoring` has a local Prometheus and Grafana stack with dashboards. Its `README.md` tells how to start it.

### Security

- Workers cannot read the folders `~/.config/codeumbrella` and `~/.local/share/codeumbrella`.

## [0.1.86] - 2026-12-06

### Changed

- Breaking: The metric of bad log lines has the new name `codeumbrella_bad_lines`. Change your queries that use `codeumbrella_bad_lines_total`.

### Fixed

- The metrics exporter sends no incorrect `dead` or `hung` notice after a long stop. It keeps data after a read error.

## [0.1.85] - 2026-12-06

### Added

- Each line of `inspector.jsonl` also has the fields `wall`, `seconds`, `dollars` and `starts`.

## [0.1.84] - 2026-12-06

### Added

- `run` and `init` add your project to a list of projects in `~/.config/codeumbrella/projects`.

## [0.1.83] - 2026-12-06

### Added

- The command `codeumbrella requeue <run-id>` puts the task of a stopped queue run back into the queue.
- `events.jsonl` also records the events `started`, `closed` and `requeued`.

## [0.1.82] - 2026-12-06

### Changed

- No change that a user can see: the tests no longer depend on the free disk space.

## [0.1.81] - 2026-12-06

### Added

- The step `size_check` sends a changed `AGENTS.md` or `docs/rules/` file that is too long to `repair`.

## [0.1.80] - 2026-12-06

### Fixed

- A command with a closed output, for example `codeumbrella queue | head -2`, ends with no panic.

## [0.1.79] - 2026-12-05

### Changed

- Work that no worker can do goes to you, in the part `## For the person`, and not to repair.

## [0.1.78] - 2026-12-05

### Added

- The script `scripts/metrics-exporter` reads the runs of your projects into SQLite and serves a `/metrics` page.

## [0.1.77] - 2026-12-05

### Added

- Each run folder has `events.jsonl`, with one line for each event, and a heartbeat file `alive`.
- The option `codeumbrella resume <run-id> --by person|chat` records who continued the run.

## [0.1.76] - 2026-12-05

### Changed

- The attacker and the planner check that the spec covers each demand of the task, or names why not.

## [0.1.75] - 2026-12-05

### Changed

- No change that a user can see: one comment in a test file changed.

## [0.1.74] - 2026-12-03

### Security

- The Claude inspector can read only the files in the project folder.

## [0.1.73] - 2026-12-03

### Fixed

- The line `Cause:` of `codeumbrella status` shows a space for each control character.

## [0.1.72] - 2026-12-03

### Fixed

- A problem in a new lesson entry goes to the learner, and does not stop the run.

## [0.1.71] - 2026-12-03

### Fixed

- In `correct_lesson`, the learner also reads the bad line of `ste_check`.

## [0.1.70] - 2026-12-03

### Changed

- The standards pages of the languages have known rules for comments.

## [0.1.69] - 2026-12-03

### Added

- An inspector finds the cause of a stopped run and can start the step again. The line `inspector` of `graph.yaml` sets its limits.
- `codeumbrella status` shows the new lines `Cause:`, `Record:` and `Waiting:`.
- The steps `look_for_stops`, `check_lessons` and `correct_lessons` check the new lessons of a run.

### Changed

- A question note starts with the task and run id. With two or more questions, `status` shows the oldest.

## [0.1.68] - 2026-12-03

### Changed

- No change that a user can see: comments and names in one test file changed.

## [0.1.67] - 2026-12-03

### Fixed

- A problem in a lesson test goes to the learner step `correct_lesson`, not to the planner.

## [0.1.66] - 2026-12-03

### Changed

- Tests are for code only. Workers write no test that reads the text of a document. The reviewer reads each document change.

## [0.1.65] - 2026-12-01

### Changed

- No change that a user can see: the tests of the factory share one helper.

## [0.1.64] - 2026-12-01

### Changed

- The planner and the attacker let a test of a document look only for names, not full sentences.

## [0.1.63] - 2026-12-01

### Added

- A run writes follow-up tasks from the notes of its checkers. The chat shows them at the PR question.
- After the merge, the step `queue_follow_ups` puts them into the queue.

## [0.1.62] - 2026-12-01

### Security

- `codeumbrella init --update` follows no link when it makes its temp file. A file or link with that name gives an error.

## [0.1.61] - 2026-12-01

### Added

- Before the tests question, the step `ste_check_plan` checks `spec.md` and the paper tests for plain English. The planner corrects violations.

## [0.1.60] - 2026-11-30

### Changed

- Each yes at the PR question gives `take_master` and `fix_merge` 3 new tries.

## [0.1.59] - 2026-11-30

### Added

- The sheet line `reset_tries` sets step counts to 0 after your yes. A yes at `look_at_tests` gives `repair` new tries.

## [0.1.58] - 2026-11-30

### Changed

- `codeumbrella init --update` merges new defaults with your changes and keeps copies in `.codeumbrella/defaults`.
- The first update of an older project keeps each changed file as `.before`. Move your changes back by hand.

## [0.1.57] - 2026-11-30

### Changed

- No change that a user can see: the reviewer page has plainer words for its checks.

## [0.1.56] - 2026-11-30

### Changed

- After the first check, `check_review` applies the word rules only to the lines of the last repair.

## [0.1.55] - 2026-11-30

### Added

- The step `ste_check` checks the PR text, new lessons and changed `.md` files. It uses the `ste:` line of `graph.yaml`.

### Removed

- Breaking: Workers no longer check a list of refused words in `AGENTS.md`. For the new check, add your checker command as the `ste:` line in `graph.yaml`.

## [0.1.54] - 2026-11-29

### Changed

- At `approval`, the chat reads the GitHub check of the PR and tells you the result. It offers a full check only with no GitHub check.

## [0.1.53] - 2026-11-29

### Added

- Before the first run of a project, the chat finds copies of files in `.github`, `.claude` and `.codeumbrella`.
- For some `.md` copies in `.claude`, it offers a symbolic link and a PR. You merge that PR.

## [0.1.52] - 2026-11-29

### Added

- After your no, the steps `look_for_no` and `check_no` check each point of the no right after the build.

## [0.1.51] - 2026-11-29

### Changed

- Workers put no link to an AI chat transcript in a PR text or a commit message.

## [0.1.50] - 2026-11-29

### Changed

- The attacker checks the text of paper tests for plain English. It obeys the refused words in `AGENTS.md`.
- The documents and the chat page use shorter, plainer sentences.

## [0.1.49] - 2026-11-29

### Changed

- No change that a user can see: the supervisor has less duplicate code.

## [0.1.48] - 2026-11-29

### Changed

- For work that is not in the run, the chat queues what a worker can do. You get the other work.

## [0.1.47] - 2026-11-28

### Changed

- A bad `fix_merge` step runs `fix_merge` again, not the plan. The run stops after the third try.

## [0.1.46] - 2026-11-28

### Changed

- Work in `.github`, `.claude` or `.codeumbrella` goes to you, not to the builder.
- At the PR question, the chat shows you the part `For the person` of the PR text. You must do that work.

## [0.1.45] - 2026-11-28

### Added

- `codeumbrella clean [run-id]` removes the copies and marked temporary folders of ended runs.
- Breaking: `run` and `run --next` start no run below 10 GB of free disk space. Make space, or use `--min-free-gb` to change the limit.

## [0.1.44] - 2026-11-28

### Fixed

- Workers run a long test command in parts, so the time limit of the shell does not stop it.

## [0.1.43] - 2026-11-28

### Fixed

- A line that `claude` writes after its result does not remove a good result of a worker.

## [0.1.42] - 2026-11-28

### Fixed

- A checker that cannot run its commands says `No check:`. The run then goes to the checks again.

## [0.1.41] - 2026-11-28

### Added

- After a network stop, or a merge stop with no check result, the chat runs `resume`. It does this one time, without your yes.

## [0.1.40] - 2026-11-27

### Fixed

- The step `copy_tests` names a merge that did not complete, and `status` shows the error text first.

## [0.1.39] - 2026-11-27

### Fixed

- When the only problems are in the PR text, the writer corrects the named sentences. The plan does not start again.

## [0.1.38] - 2026-11-27

### Changed

- A break of a coding standard sends the work back to the builder.
- The builder also reads the standards pages, and there is a new general page.

## [0.1.37] - 2026-11-27

### Changed

- Lessons stay in `.codeumbrella/lessons.md` until a merged PR repairs them. The step `tidy_lessons` removes these done entries.

### Fixed

- `install.sh` puts the downloaded command into its folder in one step.

## [0.1.36] - 2026-11-26

### Added

- `codeumbrella queue` also shows the line `Purpose:` of each task.
- A step can have a `skip_if` line. A small test correction then causes no new tests question. Install `jq` for this.

### Changed

- The chat starts 3 queue tasks at the maximum, then shows you the tasks that wait.
- After a stop with no paper to correct, the chat can start that task again one time.

## [0.1.35] - 2026-11-26

### Changed

- The attacker runs the new tests on the code from before the build.

## [0.1.34] - 2026-11-26

### Fixed

- After a no, a run with complete code goes on to the checks and does not stop.

## [0.1.33] - 2026-11-25

### Added

- The step `copy_tests` commits your approved tests before each build.
- GitHub fuzzes this project on each PR and after code changes each night, and opens an issue for a crash.

## [0.1.32] - 2026-11-25

### Added

- `install.sh` can download the built macOS command, and each new version gets a GitHub release.
- A fuzzer tests the readers of the sheet and of worker replies. `scripts/fuzz-repair` starts a run for each crash.

### Fixed

- `install.sh` uses `TMPDIR` for its temporary folder.

### Security

- `take_master` and `scripts/set-version` refuse unusual git settings in the work copy. If you use this script, copy it again.

## [0.1.31] - 2026-11-21

### Added

- Two runs of a project can work at the same time. `run --next` starts while a different run is active.
- The step `take_master` merges the newest `master` before the PR. A new `master` can cause the PR question again.

### Fixed

- `scripts/set-version` does not stop for a git filter of your computer. If you use this script, copy it again.

## [0.1.30] - 2026-11-20

### Changed

- The planner, builder, writer and learner write short sentences.
- The reviewer checks them and the refused words that your `AGENTS.md` lists.

## [0.1.29] - 2026-11-20

### Added

- A task can have the lines `Test command:` and `Full check:` when the full check cannot run in the sandbox.
- At the PR question, the chat offers to run the full check without the sandbox.

## [0.1.28] - 2026-11-19

### Added

- A task queue in `.codeumbrella/queue/`, with `codeumbrella queue` and `codeumbrella run --next`.
- The step `set_version` runs `.codeumbrella/set-version`. Put your version commands in it, because the default does nothing.
- After a run is `Done`, the chat starts the next queue task.

## [0.1.27] - 2026-11-19

### Added

- Before a run, the chat looks for a linked git worktree, a run that is not complete and open PRs.

### Changed

- A run id ends with four digits. Thus two runs rarely get the same id.

## [0.1.26] - 2026-11-19

### Added

- Each PR gets a title, a set text and a checklist. The new role `writer` completes the text.
- The reviewer compares the PR text with the change.

## [0.1.25] - 2026-11-19

### Added

- After the merge, the step `clean_up` removes the copies `work` and `clean` of the run.

## [0.1.24] - 2026-11-19

### Added

- A run keeps the time and tokens of each worker, the cost of Claude workers, and the totals.

### Changed

- `status` shows one fact on each line.

## [0.1.23] - 2026-11-19

### Added

- A learner turns the problems of a run into lesson tests or entries in `.codeumbrella/lessons.md`. The next runs read them.

### Changed

- The chat gives no time estimate that no measurement shows.

## [0.1.22] - 2026-11-19

### Changed

- A bad repair goes back to the planner, not only a bad build.
- The chat tells you when the attacker did not complete a check, and offers to run it.

## [0.1.21] - 2026-11-19

### Added

- A fifth checker, `check_use`, runs the examples of the spec as a user does.
- At the PR question, the chat tells you each example that did not run.

## [0.1.20] - 2026-11-19

### Added

- The steps `mark` and `work_was_done` send the work to repair when the builder makes no commit.
- After a no, the spec starts with `Points of the no`. The reviewer checks each point in the change.

## [0.1.19] - 2026-11-19

### Fixed

- After a kill of its command, `status`, `answer` or `resume` repairs the run. Do not remove the file `lock` by hand.

## [0.1.18] - 2026-11-18

### Changed

- A bad test from the plan goes back to the planner at `build`, and you see the tests again.
- The attacker runs the planned tests.

## [0.1.17] - 2026-11-18

### Added

- `codeumbrella stop <run-id>` ends an active run.

## [0.1.16] - 2026-11-18

### Fixed

- The attacker removes only its scratch folder, by its full path.
- Four sentences of the language pages have their first meaning again.

## [0.1.15] - 2026-11-18

### Fixed

- The attacker removes its scratch folder after each attack.

## [0.1.14] - 2026-11-18

### Changed

- The attacker builds and checks the planned tests in a scratch folder before you see them.

## [0.1.13] - 2026-11-18

### Changed

- No change that a user can see: the documents and rules pages use plainer words.

## [0.1.12] - 2026-11-18

### Added

- Language pages for Python, Go, JavaScript, TypeScript, Java and Rust. The reviewer and the simplifier read them.

### Changed

- The reviewer does not run the code. A simplifier with a bad test puts its changes back and continues the run.

## [0.1.11] - 2026-11-18

### Added

- `codeumbrella status --wait <run-id>` waits until the run is not `Running`, and tells if its command is dead.

### Changed

- A stop for a changed paper does not print the `resume` line.

### Fixed

- Each run gets its own id.

## [0.1.10] - 2026-11-18

### Added

- The planner lists its decisions on unclear points, and the chat shows them to you. The attacker checks the list.

## [0.1.9] - 2026-11-18

### Added

- The default sheet has a simplifier step, a reviewer and a `security` checker.

### Changed

- Breaking: `--tool` goes only with `run`. Remove it from the other commands. The run keeps its tool, and a different `--tool` after that gives an error.
- The chat runs `resume` only after your yes.

## [0.1.8] - 2026-11-18

### Added

- A worker step in the sheet can set its own `tool`, `model` and `effort`.

## [0.1.7] - 2026-11-17

### Changed

- After a bad attack, the planner corrects the plan, up to three times. The attacker examines each correction.

## [0.1.6] - 2026-11-17

### Fixed

- The chat finds the `codeumbrella` command when its shell does not have `~/.cargo/bin` on its path.

## [0.1.5] - 2026-11-17

### Changed

- After a bad attack, the planner corrects the plan one time. Then you see the tests.

## [0.1.4] - 2026-11-17

### Added

- A new role, the attacker, looks for weak points in the plan before you see the tests.

## [0.1.3] - 2026-11-17

### Fixed

- The checker replaces a test file that changed or is not there with your approved test. The builder does not change these tests.
- The chat starts `run`, `answer` and `resume` so that they continue after its shell ends or times out.

## [0.1.2] - 2026-11-17

### Added

- The project has the MIT licence.

### Changed

- Workers write in a copy of the project in the run folder, not in your project folder.

## [0.1.1] - 2026-11-16

### Added

- The install script, `codeumbrella init`, `init --update`, plugins and the chat command `/codeumbrella` for Claude and Codex.
- Codex workers, a safety checker that works at the same time as the tests checker, and logs and `trace` files.

### Changed

- Breaking: Command steps, not a publisher worker, open the PR before approval. `answer` needs the step name, so add that name to your command. A no goes to the planner.

### Security

- Workers have closer sandbox limits and cannot read your key folders. A run stops if its work changes a locked folder.

## [0.1.0] - 2026-11-15

### Added

- `codeumbrella` runs a task with the steps of the sheet `graph.yaml`. Planner, builder, checker and publisher workers do the work.
- The commands `run`, `status`, `answer` and `resume` control a run. The run stops for your approval of the tests, and of the work before the PR.

[Unreleased]: https://github.com/blueman82/codeumbrella/compare/v0.46.1...master

[0.46.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.46.1

[0.46.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.46.0

[0.45.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.45.0

[0.44.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.44.0

[0.43.0]: https://github.com/blueman82/codeumbrella/commit/b64b97ed5d94d433173dbadb87e731eadf707339

[0.42.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.42.2

[0.42.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.42.1

[0.42.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.42.0

[0.41.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.41.0

[0.40.0]: https://github.com/blueman82/codeumbrella/commit/619b90013164a19623f33194f2d86b926d9d7d78

[0.39.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.39.0

[0.38.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.38.0

[0.37.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.37.0

[0.36.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.36.0

[0.35.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.35.0

[0.34.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.34.0

[0.33.3]: https://github.com/blueman82/codeumbrella/releases/tag/v0.33.3

[0.33.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.33.2

[0.33.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.33.0

[0.32.3]: https://github.com/blueman82/codeumbrella/releases/tag/v0.32.3

[0.32.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.32.2

[0.32.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.32.1

[0.32.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.32.0

[0.31.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.31.2

[0.31.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.31.1

[0.31.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.31.0

[0.30.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.30.0

[0.29.3]: https://github.com/blueman82/codeumbrella/releases/tag/v0.29.3

[0.29.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.29.2

[0.29.1]: https://github.com/blueman82/codeumbrella/commit/a480d0eae85cfe23e3bd02dc224e1d4ea1e6cbb1

[0.29.0]: https://github.com/blueman82/codeumbrella/commit/92687946686025b3a41c408dc4cbca5c6abff0d4

[0.28.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.28.0

[0.27.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.27.1

[0.27.0]: https://github.com/blueman82/codeumbrella/commit/807c833ae3c0c17ff687588a8126459373abb19d

[0.26.3]: https://github.com/blueman82/codeumbrella/releases/tag/v0.26.3

[0.26.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.26.2

[0.26.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.26.0

[0.25.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.25.0

[0.24.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.24.0

[0.23.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.23.0

[0.22.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.22.1

[0.22.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.22.0

[0.21.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.21.0

[0.20.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.20.1

[0.20.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.20.0

[0.19.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.19.0

[0.18.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.18.1

[0.18.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.18.0

[0.17.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.17.1

[0.17.0]: https://github.com/blueman82/codeumbrella/commit/943b8832a3455732a16b05610ad1a53578a65630

[0.16.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.16.2

[0.16.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.16.1

[0.16.0]: https://github.com/blueman82/codeumbrella/commit/1b40e05a4982889e429a6c2c6c66f6a3a89c8aa0

[0.15.3]: https://github.com/blueman82/codeumbrella/commit/90a2b450588196d3fe5346135b5a85c14ac011c0

[0.15.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.15.2

[0.15.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.15.0

[0.14.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.14.0

[0.13.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.13.0

[0.12.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.12.2

[0.12.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.12.1

[0.12.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.12.0

[0.11.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.11.2

[0.11.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.11.1

[0.11.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.11.0

[0.10.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.10.0

[0.9.6]: https://github.com/blueman82/codeumbrella/releases/tag/v0.9.6

[0.9.4]: https://github.com/blueman82/codeumbrella/releases/tag/v0.9.4

[0.9.3]: https://github.com/blueman82/codeumbrella/releases/tag/v0.9.3

[0.9.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.9.2

[0.9.1]: https://github.com/blueman82/codeumbrella/releases/tag/v0.9.1

[0.9.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.9.0

[0.8.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.8.0

[0.7.2]: https://github.com/blueman82/codeumbrella/releases/tag/v0.7.2

[0.7.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.7.0

[0.6.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.6.0

[0.5.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.5.0

[0.4.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.4.0

[0.3.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.3.0

[0.2.0]: https://github.com/blueman82/codeumbrella/releases/tag/v0.2.0

[0.1.162]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.162

[0.1.161]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.161

[0.1.160]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.160

[0.1.159]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.159

[0.1.158]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.158

[0.1.157]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.157

[0.1.156]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.156

[0.1.155]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.155

[0.1.154]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.154

[0.1.153]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.153

[0.1.152]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.152

[0.1.151]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.151

[0.1.150]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.150

[0.1.149]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.149

[0.1.148]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.148

[0.1.147]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.147

[0.1.146]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.146

[0.1.145]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.145

[0.1.144]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.144

[0.1.143]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.143

[0.1.142]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.142

[0.1.141]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.141

[0.1.140]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.140

[0.1.139]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.139

[0.1.138]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.138

[0.1.137]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.137

[0.1.136]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.136

[0.1.135]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.135

[0.1.134]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.134

[0.1.133]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.133

[0.1.132]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.132

[0.1.131]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.131

[0.1.130]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.130

[0.1.129]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.129

[0.1.128]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.128

[0.1.127]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.127

[0.1.126]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.126

[0.1.125]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.125

[0.1.124]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.124

[0.1.123]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.123

[0.1.122]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.122

[0.1.121]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.121

[0.1.120]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.120

[0.1.119]: https://github.com/blueman82/codeumbrella/commit/d1495e34e139853cdbca0f9ed1205dc9f4c92ef9

[0.1.118]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.118

[0.1.117]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.117

[0.1.116]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.116

[0.1.115]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.115

[0.1.114]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.114

[0.1.113]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.113

[0.1.112]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.112

[0.1.111]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.111

[0.1.110]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.110

[0.1.109]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.109

[0.1.108]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.108

[0.1.107]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.107

[0.1.106]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.106

[0.1.105]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.105

[0.1.104]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.104

[0.1.103]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.103

[0.1.102]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.102

[0.1.101]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.101

[0.1.100]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.100

[0.1.99]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.99

[0.1.98]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.98

[0.1.97]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.97

[0.1.96]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.96

[0.1.95]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.95

[0.1.94]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.94

[0.1.93]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.93

[0.1.92]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.92

[0.1.91]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.91

[0.1.90]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.90

[0.1.89]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.89

[0.1.88]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.88

[0.1.87]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.87

[0.1.86]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.86

[0.1.85]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.85

[0.1.84]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.84

[0.1.83]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.83

[0.1.82]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.82

[0.1.81]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.81

[0.1.80]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.80

[0.1.79]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.79

[0.1.78]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.78

[0.1.77]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.77

[0.1.76]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.76

[0.1.75]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.75

[0.1.74]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.74

[0.1.73]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.73

[0.1.72]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.72

[0.1.71]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.71

[0.1.70]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.70

[0.1.69]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.69

[0.1.68]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.68

[0.1.67]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.67

[0.1.66]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.66

[0.1.65]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.65

[0.1.64]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.64

[0.1.63]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.63

[0.1.62]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.62

[0.1.61]: https://github.com/blueman82/codeumbrella/commit/9093dbfece84c9ab2181f813404bb949211969ad

[0.1.60]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.60

[0.1.59]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.59

[0.1.58]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.58

[0.1.57]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.57

[0.1.56]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.56

[0.1.55]: https://github.com/blueman82/codeumbrella/commit/9a27dc865fdb930d85808f40eff6eeabf3f65a8e

[0.1.54]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.54

[0.1.53]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.53

[0.1.52]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.52

[0.1.51]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.51

[0.1.50]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.50

[0.1.49]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.49

[0.1.48]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.48

[0.1.47]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.47

[0.1.46]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.46

[0.1.45]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.45

[0.1.44]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.44

[0.1.43]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.43

[0.1.42]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.42

[0.1.41]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.41

[0.1.40]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.40

[0.1.39]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.39

[0.1.38]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.38

[0.1.37]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.37

[0.1.36]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.36

[0.1.35]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.35

[0.1.34]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.34

[0.1.33]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.33

[0.1.32]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.32

[0.1.31]: https://github.com/blueman82/codeumbrella/releases/tag/v0.1.31

[0.1.30]: https://github.com/blueman82/codeumbrella/commit/2293fd45113306f4d4c4fa0d33b6091ba5b306b0

[0.1.29]: https://github.com/blueman82/codeumbrella/commit/766c90a79900d29ce6379b7c97bb4e5c417ada32

[0.1.28]: https://github.com/blueman82/codeumbrella/commit/167321011571fed4e1ef72d8cf3a899f4aa64a1e

[0.1.27]: https://github.com/blueman82/codeumbrella/commit/f9df5345072917b59effb26f7d71570f96fbe1da

[0.1.26]: https://github.com/blueman82/codeumbrella/commit/ea1cd833e6d639f9c8efdf9599f1c6a513f96d21

[0.1.25]: https://github.com/blueman82/codeumbrella/commit/6129e37ecf72df87f98450f6035cf432180c2609

[0.1.24]: https://github.com/blueman82/codeumbrella/commit/7050819169a3fa901aa5e2bae5d0a197a93637d3

[0.1.23]: https://github.com/blueman82/codeumbrella/commit/02e3d874a828701e3b39aa7c285b082455448793

[0.1.22]: https://github.com/blueman82/codeumbrella/commit/a58425cdde161e42c373162edd0fdc3bd1810a87

[0.1.21]: https://github.com/blueman82/codeumbrella/commit/ea45105c033d5ae7f55a878edd0acf675ceb1b22

[0.1.20]: https://github.com/blueman82/codeumbrella/commit/43e5f03125b342d0d619cd1d7445f6f69acc686f

[0.1.19]: https://github.com/blueman82/codeumbrella/commit/b2b2e58c1a6654bc91fc0fb2eedf7efd53bbbf89

[0.1.18]: https://github.com/blueman82/codeumbrella/commit/10b5570cfae8ca28686a1b34fdbd091cd4fcfbd2

[0.1.17]: https://github.com/blueman82/codeumbrella/commit/18813c082f97055b71267d1deb164f89bc578a4c

[0.1.16]: https://github.com/blueman82/codeumbrella/commit/5e5a03d33e528e7606932a419ce0da3f6cce83e7

[0.1.15]: https://github.com/blueman82/codeumbrella/commit/07f0a606d5dfd710070de9209aa81276393633ea

[0.1.14]: https://github.com/blueman82/codeumbrella/commit/76454f64c6a365d127642c77053fc8abaea6fad0

[0.1.13]: https://github.com/blueman82/codeumbrella/commit/f64e726255e20202f28eb287d80f005abd403944

[0.1.12]: https://github.com/blueman82/codeumbrella/commit/bce45bc0e2b27a9aa08435d86818d1891f20337e

[0.1.11]: https://github.com/blueman82/codeumbrella/commit/c72df286a370bb8fe2aff500b704959565a926c2

[0.1.10]: https://github.com/blueman82/codeumbrella/commit/a5695226537e9778a7080f3fecd6471b81ed2b53

[0.1.9]: https://github.com/blueman82/codeumbrella/commit/7c226e3ad0de866f01687b042cfac95572f936ec

[0.1.8]: https://github.com/blueman82/codeumbrella/commit/b8b64e9f91039692f920b140d34f60aad3c4a92c

[0.1.7]: https://github.com/blueman82/codeumbrella/commit/c256ee95077b37f0ee6feaac2c1824bfdd6ddf2b

[0.1.6]: https://github.com/blueman82/codeumbrella/commit/ece40f8a1e6b1ef0b06cd8a19f5fd49b26aff5dd

[0.1.5]: https://github.com/blueman82/codeumbrella/commit/22fcea7785192025f570b06e77de078b905e2295

[0.1.4]: https://github.com/blueman82/codeumbrella/commit/4549fea4db439fc7cd4535cec97bb157ec37b348

[0.1.3]: https://github.com/blueman82/codeumbrella/commit/9b40f5c991375da69952650569d08c7f17d33c1f

[0.1.2]: https://github.com/blueman82/codeumbrella/commit/f0b1b154e97205f4d003578c9466b004d28df914

[0.1.1]: https://github.com/blueman82/codeumbrella/commit/628a8884f7d90ab0e7f3da0ccec22133c3572509

[0.1.0]: https://github.com/blueman82/codeumbrella/commit/bebfa5de54674c6a56173963a91c85dbf0cba40b
