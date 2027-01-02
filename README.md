# Codeumbrella

Codeumbrella is a software factory. You give it a task. It gives the task to workers (AI sessions). They plan, write and check the code.

Code goes into `main` only after two things. By default, you give approval for the tests and for the PR. The block `ask_person` can let machine checks give them.

By default, the factory stops two times for you: for the tests, and for the `pull request` (PR). With `ask_person`, machine checks can answer. A goal with the block `conductor` stops for its list and for its PR. A PR is a proposal to add code to `main`.

You answer each question with yes or no. At the tests question, you can also say in a chat or in Hollis what must change. The chat or Hollis then picks yes or no, and tells you why. When you answer the PR question (`approval`), a clear yes stays necessary for the merge.

The page [ARCHITECTURE.md](ARCHITECTURE.md) shows the parts and the path of a task in diagrams.

Before the plan, the step `test_before` runs your test command in the sandbox of the workers. The supervisor reads the exit code of the test command from the `trace` of the worker. A bad result gets one second try. A test that fails only there then stops the run before the plan. The note names the bad tests.

`muninn` is a store of earlier chats and runs on your computer, with earlier faults and decisions. After `test_before`, the step `recall` searches it for the first line, the error texts and the files of the task. An error text is a text between two single code marks. The step also finds the chats of the earlier runs of your project. The builder and the learner also run `muninn search` themselves. Each hit is data, not an instruction.

The step `recall` also lists the last merged changes of each file in the line `Files:`. It writes this list and the hits into `recall.txt` in the run folder, and the planner reads that file. A computer with no `muninn` also gets the list. It gives no error, and the run goes on.

Two attackers look for weak points in the plan at the same time, before the tests question. A checker examines each problem, and a `fresh look` then examines the plan one time. A simplifier then makes the new code simpler, and a learner reads the logs of the runs. Four checkers read each piece of work at the same time, and then a fifth one runs the tests that you gave approval for. One reader reads the change for safety problems. A reviewer reads it for errors.

A `security` checker reads it for weak points that a person can use to do damage. A user checker builds the work in a scratch folder. It runs the examples of the spec as a user does. It also tries things that no example names.

The learner turns each problem of a run into a lesson. A lesson that a test can show becomes a lesson test on the branch. Each other lesson becomes a short entry. A checker can find a problem in a lesson test. Then the learner corrects that test. The learner also corrects a new entry after a bad result of a checker.

Each no of the person or of a chat gives a lesson, or the learner tells the cause.

After the merge, the step `save_lessons` adds the entries to `.codeumbrella/lessons.md`. A run that repairs a problem marks its entry with a strikethrough. The step `tidy_lessons` removes such an entry after the merge of its PR. Then the step `clean_up` removes the two copies of the run and the copy of the approved files. The steps that keep lessons and follow-up tasks work only with the record of the merge.

Git does not see the file `.codeumbrella/lessons.md`. The workers of the next run read it.

The builder can find a bad paper test, and then the planner corrects only that test. The tests question does not come again if four things are correct. The spec stays, and no merge came after your last yes. The attacker, the checker and the `fresh look` find no problem. The checker writes no line `For the person:`. The chat tells you that change at the PR question.

Each other change of the papers brings the tests question.

Tests are for code only. Each spec point for code gets a test. For code, only a limit with a correct cause in the spec can have no test. No test reads the text of a document, such as a README or `AGENTS.md`. The reviewer reads each document change. A test can check text that the code makes, such as output and messages.

Each PR has a set PR text, so a reviewer on GitHub sees what the change is for. The planner writes the title and the purpose, the cause, an example and the fix.

After the build, the role `writer` adds the version line and the files of each area of the change. It also adds the checks with their results. Its step is `write_pr`. It runs again after each repair, so the text agrees with the change. The writer also corrects a sentence that the change shows as incorrect.

The writer keeps a checklist in the file `checklist.md`, which does not go to GitHub. Each item has `[x]`, or `[ ]` with a cause. The reviewer compares the PR text with the change. The manual steps for you are in the part `## For the person` of `spec.md`. At the PR stop, the chat shows you the title, each open item and each manual step.

The GitHub checks start only after the PR is there. The step `show_github_checks` waits for them, with a time limit. It writes the result and the link of each check at the end of the PR text. A bad check of `GitHub Actions` goes to `repair` with the end of its log, and you get no question. If not, you get the PR question, with the count of good and bad checks.

A goal is different: a bad check of its last PR stops the goal. These checks can also run on your computer, as the part `Run the checks before a merge on this computer` tells.

Steps with no AI look for work. After your yes for the tests, the step `mark` keeps the commit of that moment. It also records builder work that no check saw, in `new-work.bundle`. It does this only while the run folder has no such file. The step `copy_tests` then commits the paper tests and moves that mark.

After the simplifier, the step `work_was_done` looks for a new commit after the mark. A run can have no new commit and no work of a builder from before. Then the step compares the branch with the commit of your first yes. A change only in the paper tests is good, and the checkers look at it. With no changed file, the builder step `do_work` must do the work. Then `work_was_done` checks again, and the run stops after the third try.

Two runs can work at the same time. Before the PR question, the step `take_master` merges the newest master into the branch. While you look at the PR, master can change. After your yes, a merge with no `conflict` gets a reader and the GitHub checks, and no second question. A `conflict` of only the version number counts as none, because the version script repairs it. After a `conflict`, a problem or a change of the run branch on GitHub, you get the question again.

A step such as `repair` or `take_master` has 3 tries for the same fault. A new fault, or a new commit of master, starts the count again. After the third try of `repair`, the run makes one new plan, and you see the tests again. If the fault stays, the run stops with `Parked:`. Then the chat tells you.

With no line `auto_start`, the chat then starts the next task of the queue. With that line, no new task starts until you use `resume`, `requeue`, `stop` or `clean` for the run. Each yes at the PR question gives `same_master`, `join_master`, `take_master` and `fix_merge` 3 new tries.

A `conflict` means that git cannot merge two changes to one file. The merge then stays open, and the builder step `fix_merge` repairs it. For a `conflict` in `.github`, `.claude` or `.codeumbrella`, the run stops for you.

The merge can also make an approved test incorrect. The builder cannot change that test, so it gives a proof. The step `look_for_outdated_test` checks the proof and sends the run to the planner. You then see the merged commit, the test, its error and the new test. If the same test is bad again with the same commit, the run stops for you.

The merge can also add a part that the corrected tests use. So the attacker then looks at the tests on the new commit of the default branch. That commit has no code of the run. The line `Base commit:` at the tests question names that commit.

## Requirements: what the computer must have

- Rust with `cargo`, to build the `codeumbrella` command. Check: `cargo --version`
- `git`, to keep the versions of the code. Check: `git --version`
- `gh`, the GitHub command, to open the PR. Check: `gh --version`
- `claude` (Claude Code) or `codex` (Codex). These start the workers. Check: `claude --version` or `codex --version`
- A GitHub project for your code, with the name `origin`. Check: `git remote get-url origin`
- `gh` signed in. Check: `gh auth status`
- `jq`, which the default sheet uses to read the log of a run. Without it, the tests question always comes. The step `look_for_no` is then bad, so `check_no` also runs in a first build. A bad build or a bad repair stops the run. Without `jq`, the step `set_version` also stops each run. Check: `jq --version`
- macOS.

## Install

The plugin brings only the chat command `/codeumbrella`. The `codeumbrella` command is a different part. Install it in step 1.

1. Install the command. In this folder, run one of these:
   - `./install.sh`. It also puts the chat command into `~/.claude` and `~/.codex`. The plugin is for a person who does not run `./install.sh`. On a Mac, it can also set up Hollis and the charts. It puts a question to you first: see [monitoring/README.md](monitoring/README.md#hollis).
   - `cargo install --path . --locked`
2. Install the plugin for the chat command.
   - Claude Code:
     ```
     /plugin marketplace add <path or GitHub name of this folder>
     /plugin install codeumbrella@codeumbrella
     ```
   - Codex:
     ```
     codex plugin marketplace add <path or GitHub name of this folder>
     ```
     Then open Codex, type `/plugins`, and install `codeumbrella`.

On a Mac with Apple hardware, `./install.sh` first tries to download the built command of your commit. The file comes from the public GitHub release of the version in `Cargo.toml`, if that release is from your commit. The script compares its checksum. With a bad checksum, it downloads the file one more time. With no good file, it builds the command on your computer with Rust. If a tool is not on the computer, the script tells you how to install it, and then it stops.

## A goal

A goal is a large task. `codeumbrella goal "<goal>"` divides it into small tasks. A worker that only reads proposes them, and the supervisor sets their sequence. Put a line `Test command: <command>` into the goal. Each task then gets it.

Each goal has one page, `.codeumbrella/runs/<goal run id>/plan.md`. The supervisor writes it, not an AI. Open it to read what you must do, each task with its result, and the result of the full goal. The question `look_at_tasks` and `codeumbrella status <goal run id>` give its path. The times on the page are in UTC, a time that is the same in all countries.

The run stops at the question `look_at_tasks`, which is its own question. It shows the number of tasks, the command lines and each task in sequence. The full text of each task is in `.codeumbrella/runs/<run-id>/papers/tasks/`. You can change these files before your answer.

Answer with `codeumbrella answer <run-id> look_at_tasks yes`, or `no "why"`. A yes puts the tasks into the queue. With no block `conductor` in the sheet, the goal starts none of them. A no gives your text to the worker, which writes a new list. With no line `auto_start`, then start the first task with `codeumbrella run --next`. With that line, the factory starts the first task, so do not type `run --next`.

A queue name starts with the run id of the goal, so the name tells the goal of a task. Earlier files of the queue can start before the tasks of a goal. A goal task starts after a name that starts with the time, and before a name that starts with `~`. So with no conductor, a goal task can start before a task that waits with `~`.

After three bad lists, the note shows the list and not the fault. Read the last line of `sequence_tasks` in `log.jsonl` of the run.

In Hollis, `My memory` shows `At work` for a goal that is `Done`.

### The conductor

With the block `conductor`, one yes for a goal does all its runs. Add this line to the top of `.codeumbrella/graph.yaml`:

```yaml
conductor: {max_runs: 2, after: queue_tasks, next: open_trial, again: copy_trial}
```

After your yes, the factory runs the tasks, `max_runs` at the same time, and you do not use `run --next`. Each task goes into the trial branch `codeumbrella/<goal run id>`, not into `main`. Then the factory tests the full goal, does each example and opens one PR.

The last question is `approve_goal`. Answer it with `codeumbrella answer <run-id> approve_goal yes`, or `no "why"`. Only your yes merges the goal.

Before your yes, read the full result of `show_goal`. It lists each step that you must do by hand. It also lists each test that did not run and each changed approved test. The PR text has the same lists.

A task run that stops or waits holds only the tasks that need it. `codeumbrella status <goal run id>` shows the cause and the next commands. For a stopped run, use `codeumbrella resume` or `codeumbrella requeue`.

After `clean` of that run, `resume` does not work, and `requeue` does. For a run that waits, use `codeumbrella answer`. Change no `state.json`. Then run `codeumbrella resume <goal run id>`.

## The queue

The folder `.codeumbrella/queue/` holds one text file for each task that waits. The file name sets the sequence, for example `01-clean-up.txt` before `02-pr-text.txt`. A line `Files: a.rs, b.rs` in a file names the files of the task. `codeumbrella queue` shows each file name with its `Files:` line, and its `Purpose:` line below.

`codeumbrella run --next` starts the first task that is not held and moves its file into the run. It shows each file that it skips, with the cause. It gives an error if the queue is empty or if each task is held.

A task can wait for an earlier queue task. Write a line `Needs:` with the file name of that task. For two earlier tasks, write two lines. For example, `02-pr-text.txt` can have this text:

```text
Write the new PR text.
Files: src/pr.rs
Needs: 01-clean-up.txt
```

This task is held until `01-clean-up.txt` is done with its merge. `codeumbrella queue` shows the cause in a line `Held:`. These are the causes:

- The earlier task is in the queue, or no task has that name.
- The newest run of the earlier task is not `Done`. A stopped run also holds the task. If its merge is done, `Held:` names the command `resume` for it.
- That run has no record of a merge.
- Your project folder does not have the merge commit. Run `git pull`.
- The command cannot do the check. The line `Held:` then shows the error.

A task of a goal is also held, and `Held:` names the goal. The goal starts it, or the goal cannot continue. To do it alone, give its file a new name.

A run can stop with `Merged before:` in its note, because the code possibly has the work of the task. Then do this:

- Read `spec.md` of the run, and compare it with the code.
- If the work is done, run `codeumbrella clean <run id>`. Then remove the line `Needs:` with its name from each task that waits.
- If the work is not done, add the corrected task to the queue with [`add`](monitoring/README.md), as each new task. Put its new name into each line `Needs:` that had the name from before. Then run `codeumbrella clean <run id>`.
- Do not use `requeue`, because it starts the same text again.
- Do not change the text of a task of a goal. You select if the goal stops.

A new task needs a new file name. The check uses the newest run that had that name, so a name that you use again can free a task by error. `codeumbrella queue` and `run --next` show the run that freed a task.

To free a task, correct the cause. If it can start without the earlier task, remove the line `Needs:` from its file. The command does the check again at each `run --next`, so a new change counts.

A sudden stop can end `run --next` before the first step. The task is then in the queue or in the run.
After 60 seconds, `codeumbrella queue` shows such a run with its task in a line `Not started:`. To put the task back:

1. Run `codeumbrella status <run-id>`. It repairs the run and shows `Stopped`.
2. Run `codeumbrella requeue <run-id>`. The task gets its first file name again.

You can use `codeumbrella resume <run-id>` as the second command. The run then does the task.
After a `requeue`, `resume` refuses the run, because the queue has its task.
A folder from an earlier version can have only `task.txt`. `status` then tells you to move that file by hand.

`requeue` looks for the PR of the run, with no network:

- It refuses a run that merged its PR, because the task is complete. `codeumbrella resume <run-id>` does the steps after the merge.
- It refuses a run that has a PR and no record of a merge. Look at the PR on GitHub.
- If that PR did not merge, close it. Then run `codeumbrella requeue <run-id> --not-merged`.
- A run that made no PR goes back to the queue.

In a chat, these rules apply:

- Before the first run of a project, the chat looks for copies of other files. It looks in `.github`, `.claude` and `.codeumbrella`. It offers a symbolic link only for some `.md` files in `.claude`. A symbolic link is a file that points to a different file. After your yes, it pushes a branch with the links and opens a PR. You merge that PR.
- After the run of a task is `Done`, the chat starts the next task. With the line `auto_start`, the factory does that, as [Automatic start](#automatic-start) tells. With no such line, the chat starts 3 tasks by itself at the maximum. Then it shows you each task that waits.
- The chat gives new names to the tasks that wait only after your yes, with no active run.
- A run can stop at a plan step with no paper to correct, after new commits. The chat then starts that task again, one time only. It writes the cause as a task for a queue, or gives it to you.
- For a known cause only, the chat starts `resume` with no question. A worker could not connect to its server, with `Can't reach the API server` or `ENOTFOUND`. If the note names two or more checkers, each of them must have that cause. Or the step `merge` got `the base branch policy prohibits the merge`. The merge cause counts only if a GitHub check had no result.
- The chat first waits until the server answers, or until the GitHub checks end. A bad check goes to you. A second stop of the same step with the same cause comes to you. The chat tells you each such `resume` in one line, at the next question.
- At the PR question, the chat shows you a problem in the merged code.
- At the PR question, the chat shows each follow-up task of the run. Its source is a note of a checker, a point of a yes or a random test. It can also be a part that the planner put out. It shows the first sentence and the line `Purpose:` of each task. It also shows the first sentence of each point. After the merge, the step `queue_follow_ups` puts these tasks into the queue.
- At a stopped run, the chat shows you the line `Cause:` of the inspector with the note. It also gives you the path of the record, from the line `Record:`.
- A line `Cause:` that starts with `New task:` means that the task text must change. The chat then offers no `resume`.
- At the PR question, the chat shows you each open item of the checklist and each manual step. With none of them, it tells you that in one line.
- At the PR question, the chat shows each example of the spec with its result. The result is `agrees`, `differs` or `Not run:` with the cause.
- Each `Not run:` example needs a result, or your decision to accept it with no result, before the yes. The record names who decided, and why.
- At the PR question, the chat tells you each lesson that the factory did not keep.
- At the PR question, the chat shows you each line `For the person` of each check of the run.
- At the tests question, the chat shows you each line `For the person` of the checks of the attacks. Such a line of a checker of an attack holds each automatic yes.
- At the PR question, the chat gives you the commit that each check used. With no proof, it says that the commit is not known.
- The chat writes a line `Limit check:` only when your task names a number as a limit.
- At the tests question, the chat shows you the line `Base commit:` of the attacker.
- From the 30th ended run with these steps, the tests question shows the numbers of these steps. After your decision, the file `.codeumbrella/plan-team.decided` ends that line.
- A run can stop because the code does not keep the limit of the task. Then you say yes to `resume`. Or you start a new run with a new task text.
- At each question, the chat tells you the task of the run. With two or more questions, `codeumbrella status` shows the oldest one first. The line `Waiting:` gives the count of the others.
- A chat with your authority to answer a run can write a mark for it. Hollis then shows `A chat answers this`. It shows the usual card again after 60 minutes.
- Each other stop comes to you.

The step `set_version` sets the version of the project before the PR text. A run of a goal sets no version there, because `copy_trial` sets it. It runs the script `.codeumbrella/set-version`. `init` writes a script that does nothing. Put your own version commands in it. A task text names no version.

### Automatic start

The factory can start the next task itself. Add this line to the top of `.codeumbrella/graph.yaml`, after you install the new command:

```yaml
auto_start: {max_runs: 2}
```

Then six commands start the next task at their end, while fewer than 2 runs are at work. They are `run`, `goal`, `answer`, `resume`, `stop` and `requeue`. A run that waits for you also counts. A path in `Files:` holds no task. If a task must wait for an earlier queue task, give it a line `Needs:`. `codeumbrella queue` shows each held task, and `codeumbrella status` shows `Starts:`.

- To stop the starts, make the file `.codeumbrella/auto-start.off`. The active runs go on. Remove the file to turn the starts on. To turn them off for good, remove the line.
- After a run stops with a fault, nothing starts. Use `codeumbrella resume`, `requeue` or `stop` for that run. `codeumbrella clean` also ends the hold.
- After a restart of the computer, type `codeumbrella queue`. It repairs the dead runs.
- After each merge into your default branch, the factory updates that branch in the project folder. It does not do this on a different branch, or with unsaved work.
- The note of the run then has a line about that folder. Run `git pull`. If `codeumbrella queue` shows a free position, then run `codeumbrella run --next`.
- A task with a line `Needs:` waits until your project folder has the merge. A run from the queue adds this line to its follow-up tasks. A task of a goal with the block `conductor` adds none.

You can also give a list of goals. Put one text file for each goal into `.codeumbrella/goals/`. The file name sets the sequence. Start the first one with `codeumbrella goal --next`. After a complete goal, the next goal starts by itself, and it waits for your yes to its tasks.

After a goal that stopped, or your no at `approve_goal`, no goal starts until you type `codeumbrella goal --next`. A goal is complete only with the block `conductor`.

## Free disk space

`codeumbrella run` and `run --next` give an error and start no run with less than 10 GB free.
The option `--min-free-gb <number>` sets a different limit, and 0 turns the check off.

The command `codeumbrella clean` removes the copies of each run with status `Done` or `Stopped`. It keeps those of a stopped goal and its open task runs.

It also removes the rule files of such a run: the folder `approved-rules`, a full copy of the project files. A merged run that is `Stopped` keeps them.
With the line `auto_start`, it also ends the hold of each run with a fault that it cleans. It prints a line `Closed:` for each such run. With a goal id, it also prints one for each task fault that it ends.
Before `clean` removes the copies of a stopped run, it names the run, its cause and its work.

`codeumbrella stop` also removes the copies and the rule files of the run that you stop. It first names each folder, and tells which work is only there. The run then cannot continue. `status` tells how to start the task again: with `requeue` for a task of the queue, else with its text in `state.json`.

`stop` keeps the copies of some runs. These are a goal, a task run of an open goal, a merged run and a run with an open PR. A run that opens its PR at that time also keeps them. Each other stop keeps the copies too. Examples are a kill, a restart of the computer, an error and your no.

After `clean`, a run cannot continue, also a goal. `resume` refuses it. A merged run can continue. `resume` also refuses a run that you stopped, if its folder `work` is gone.

If a folder stays, `clean` and `stop` name it in a line `Not cleaned:`. For a stopped run that cannot continue, `status` then names `codeumbrella clean <run-id>`. A task run of a goal with no folders cannot continue with `resume`. Use `codeumbrella requeue` for it, and then `resume` of the goal.

## Before a run

- Workers have no internet. Install the packages of your project first. You can give a Claude role the host `api.anthropic.com` for a live Claude session, as `docs/rules/safety.md` tells.
- Workers can connect to a server on your computer, for example a test database.
- Put the test command at the end of the task: `Test command: <command>`
- A tool in your project folder, for example in `.venv`, needs its full path in the test command.
- The workers run the test command in a sandbox, in a clone of your project. A git hook and a second sandbox do not work there.
- Your full check can be bad in the sandbox. Then end the task with `Test command: <command>` and `Full check: <command>`.
- A task can have its own limit, for example 2000 lines of code. Then add a line `Limit check: <command>`. The command gives a bad exit code if the code does not keep the limit.
- The step `check_limit` runs that command in the sandbox after each merge of the default branch. A broken limit goes to `repair`. If the builder cannot keep the limit, the run stops, and the note gives the cause.
- A new limit of your project does not change the limit of the task. A task with a line `Limit check:` must also have a line `Test command:`. Without it, the run stops before the plan, and the note gives the cause.
- The test command works in the sandbox. No worker runs the full check. Before the PR question, the step `show_github_checks` reads the GitHub checks of the PR. With no GitHub check, the chat offers to run the full check. GitHub starts no checks for a PR with a merge `conflict`. Then the note names the `conflict`, and the chat makes no such offer.
- With `checks: local`, the chat also makes no offer to run the full check.
- The workers write in a copy in the run folder. After a merge, the factory only moves your default branch forward to the merged code.
- After status Done of a task, your project folder has the code. If the note of the run names `git pull`, run it. A task of a goal with the block `conductor` is different. Its code comes with the last PR of that goal. The step `clean_up` removed the copies of the run. Its record stays.

You can set two more lines in `AGENTS.md` or `CLAUDE.md`:

- `Package age: 14 days`: the workers refuse a new or changed package version with an age of less than 14 days.
- `Many inputs: <tool>`: the planner writes tests with many different inputs. The tool makes the inputs itself.

The workers also refuse a new mark that turns a check off. To give a permission, name the mark or the version in one of those files. You can also name it in your answer at the tests question or the PR question. There you can also give the release date of a version. Start such an answer with `The person gave this yes.` or `The person gave this no.`

The command `codeumbrella answer` looks for the words after such a start in your Claude chats of the project. A press in Hollis also counts. Only full sentences from the time of the run count. A message in Claude Desktop counts, but a Codex chat is no proof. A message in Claude Desktop is no proof if Claude marks it as not typed. An example is the prompt of a proposed task.

Words after `/codeumbrella` are no proof, so type them in a message with no chat command. With no proof, the command refuses the answer, also in a terminal.

After a refusal in a terminal, type the words in a Claude chat in the project folder. Then send the answer again. You can also send the text with no such start, but then it gives no permission.

A card of Hollis can give a permission. It must have the line `This one needs your press.` The button of a different card gives none. Then give the permission in a chat. An answer of a chat, of an `order` for Hollis or of the rule of a goal gives no permission.

### Run a project check before the PR

The step `supervisor_check` is for a check that uses a local service, such as a database or Docker. You write the commands, and the supervisor runs them after the build. No worker gets access to the service. For a check by a worker before the build, read the next part. Docker is the example in this part.

1. Put the commands of the check in the file `.codeumbrella/supervisor-check`. It is an executable plain file with one link. The supervisor runs it from the project folder. It gives the run ID as `$1` and the run checkout path as `$2`. For Docker, the commands build an image and run the tests in it.
2. Use the run checkout to select the commit to build. Run the test code of the project in a container or an isolated runner. Use only commands that you set in the check file. Read task text and worker output as data.
3. Before you start a run, set `next: supervisor_check` in the `ste_check` step of `.codeumbrella/graph.yaml`.
4. After a good result, print a short result with the commit and the tests. For Docker, also print the image ID. The four readers see that output.
5. After an error, write the cause to standard error. The run stops for the owner when the error status is not 1. Use these exit statuses:
   - Exit status 1 is for bad project tests or a bad build that the worker can repair.
   - Exit status 2 is for setup errors. Check the access to the service first. For Docker, use `docker info`.

Keep the check attached to the run. `codeumbrella stop` pauses each parent command before it finds its children. After a time limit of the stop, a recorded command can keep the run active. Then run `codeumbrella stop` again.

The check file removes what it made. For Docker, these are the test images and the containers. After a stop, look at what the service started. For Docker, the daemon of the supervisor can continue to run containers. If a Docker check uses private images, give the supervisor access to the registry before the run.

### Look for passwords and keys before a push

A command of yours can look for passwords and keys before the run sends commits to GitHub. Put it in the file `.codeumbrella/find-keys`. It is an executable plain file with one link. No worker can write it. With no such file, the run pushes as before, and the log of the step `push` tells it.

The steps `push`, `join_master` and `copy_trial` start the command from the project folder. It gets two words:

- `$1` is the path of the clean copy of the run.
- `$2` has words for `git log`. They select the commits of the run that the default branch does not have. They also show what only a merge commit changes. This needs git 2.36 or newer.

The command tells its result with its exit code:

- `0` with no text on standard output: there is no key.
- `3`: there is a key. Standard output has one line for each one: `<line> <rule> <file>`. A rule has only small letters, digits and `-`.
- Each other code or output is a fault of the command.

After a key or a fault, nothing goes to GitHub. `push` and `copy_trial` stop the run, and `join_master` goes to `take_master`. For a key, the error shows the file, the line and the rule of each one. For a fault, it shows the cause, for example the exit code. The errors of `push` and `copy_trial` also show a next step. No error shows the output of the command.

- For an example value, such as a value of a test, add it to your accepted results. Then run `codeumbrella resume <run-id>`.
- For an actual key, make it invalid first. Then run `codeumbrella requeue <run-id>`. Add `--not-merged` if the run has a PR, and close that PR first. `requeue` works only for a run of the queue. For a different run, use `codeumbrella run` again.
- `copy_trial` is a step of a goal. After a key there, correct its source. Then run `codeumbrella resume <run-id>`, not `requeue`. Make an actual key invalid too.
- A run starts from a copy of your project folder. If a local commit there has the key, remove that commit before the new run.

This example uses `gitleaks` and `jq`. The option `--redact` hides the value:

```sh
#!/bin/sh
# After a git error, or a text of git in stderr, gitleaks can give the exit
# code 0 with no full scan. So git runs first, and such a text is a fault.
# $2 has no quotation marks, because it has more than one word.
# With colour codes in the output of git, gitleaks finds no key.
said=$(git -C "$1" log -p -U0 --no-color --src-prefix=a/ --dst-prefix=b/ $2 2>&1 > /dev/null) || exit 1
[ -z "$said" ] || exit 1
report=$(mktemp "${TMPDIR:-/tmp}/find-keys.XXXXXX") || exit 1
trap 'rm -f "$report"' EXIT
gitleaks git --no-banner --redact --ignore-gitleaks-allow \
  --gitleaks-ignore-path .codeumbrella/find-keys.accepted \
  --exit-code 3 --report-format json --report-path "$report" \
  --log-opts="--no-color --src-prefix=a/ --dst-prefix=b/ $2" "$1" > /dev/null 2>&1
code=$?
[ "$code" -eq 3 ] || exit "$code"
jq -r '.[] | "\(.StartLine) \(.RuleID) \(.File)"' "$report" || exit 1
exit 3
```

The accepted results of this example are in `.codeumbrella/find-keys.accepted`. Each line is `<file>:<rule>:<line>`, for example `tests/config.rs:generic-api-key:12`. Write the file name as the error shows it. A change above an accepted line moves it. Then write its new line number into the file.

`git log -p` shows no text of a binary file, so this example does not find a key in such a file. The same is correct for a file that `.gitattributes` marks with `-diff`.

### Run the checks before a merge on this computer

The time of the GitHub checks can be more than an hour. With one line in `.codeumbrella/graph.yaml`, the checks run on your computer, and you do not wait for GitHub:

```yaml
checks: local
```

With `checks: github` or no line, the run waits for the GitHub checks, as before.

For a check on macOS, a second line is also necessary:

```yaml
checks: local
macos_checks_let_worker_code_read_tokens: true
```

**Be careful:** a check runs code that a worker wrote. On macOS, that code can read the environment of your other commands, also a token there. It can connect to each server on your computer (`localhost`). A command that it starts with `setsid` can continue after the end of the check, in the sandbox. Without this line, a check with no file `image` stops the run. A check in a Docker container cannot read your commands.

You write the checks. Each check is a folder in `.codeumbrella/local-checks`. The name of the folder is the name of the required check on GitHub. No worker can write there.

| File | Contents |
|---|---|
| `command` | The shell commands of the check. The first bad command makes the check bad. |
| `image` | Optional. The name of a Docker image, in one line. With this file, the check runs on Linux in a container. |
| `network` | Optional, only with `image`. The word `open` gives the container a network. |

This example makes a check with the name `test`, which runs on macOS:

```sh
mkdir -p .codeumbrella/local-checks/test
echo 'cargo test --locked' > .codeumbrella/local-checks/test/command
```

This example makes a check with the name `packages`, which runs on Linux. Use an image that has the tools of the check, and also `sh` and `tar`:

```sh
mkdir -p .codeumbrella/local-checks/packages
echo 'cargo deny check' > .codeumbrella/local-checks/packages/command
echo 'my-tools:1' > .codeumbrella/local-checks/packages/image
echo 'open' > .codeumbrella/local-checks/packages/network
```

What occurs in a run:

- Each check gets a new clean copy of the commit that merges. The checks run one after the other.
- A check on macOS runs in a sandbox. It writes only into its copy and its temp folder. It has no internet, and it cannot read the secret paths of the role `checker`.
- A check on Linux gets only the copy. It gets no folder and no key of your computer.
- The PR question shows the results and their commit. The folder `local-output` in the run folder has the output of each check.
- A command step sends each result to GitHub as a commit status, with the name of the check. So the rule of your repository can stay.
- After a new commit of the default branch, the checks run again on the new commit.
- A bad check goes to `repair` with the end of its output, and you get no question. With no new commit from the repair, the PR question shows the bad check. A goal stops at a bad check of its last PR.
- A bad check stops the merge. A check that runs for more than 3600 seconds is bad.
- A fault of the setup stops the run, for example a stopped Docker or an image that Docker cannot get. Correct it, and then use `resume`.
- `merge` stops if the files of a check changed after its run.

To stop the wait on GitHub, remove the line `pull_request:` from the workflows of your PR checks. Do not turn off a workflow on GitHub: a workflow that is off also does no work at night.

Known limits:

- A check on macOS can read the arguments and the environment of your other commands, also a token there. The macOS sandbox has no rule against this. A check with a file `image` cannot. Keep no token in the environment while a run has a check on macOS.
- A check on macOS can connect to each server on your computer (`localhost`).
- A command that a check starts with `setsid` can continue after the end of the check. It stays in the sandbox.
- On macOS, the copy of the commit is in a folder of your project. So a tool such as Node can find the `node_modules` of the project. Then a check with a missing dependency can be good.
- A check on macOS can read files that are not in the list of the role `checker`. Examples are `~/.aws` and a file with the login of Claude. You can add a path to `sandbox.filesystem.denyRead` of `.codeumbrella/roles/checker.claude.json`.
- A check on macOS that must have a different system service is bad. An example is a test that uses the keychain.
- No sandbox can start in the macOS sandbox. So a test that starts one must skip itself in a local check.
- GitHub can show a check and a commit status with the same name. Then GitHub must have a good result from the two.
- A rule on GitHub can accept a required check only from the app `GitHub Actions`. Then a commit status does not count.
- With no PR checks, GitHub runs its checks only after the merge.
- After a change back to `github`, the first PR can show missing checks.
- With a merge queue on GitHub, `merge` stops.
- A container with an open network can connect to a server on your computer.
- After a hard stop of the supervisor, a container can continue. The next Docker check of the run removes it.

### Let one worker role use a local service

You can give one worker role access to one local service, such as a database or Docker. A role is a type of worker. The access is off by default. Docker is the example in this part.

**Be careful:** a worker with access to Docker controls Docker on that computer. It can use Docker to go around the walls of the worker. So give the access only to one role. Give it only for a task from a source that you trust.

There are two methods for a check with a service:

| Method | When to use it |
|---|---|
| This access | A worker does the check before the build. You see the result at the tests question. |
| `supervisor_check` | You write the commands, and they run after the build. No worker gets the access. |

To turn the access on:

1. Find the actual path of the socket. A socket is a file that a command uses to speak to a service. On a Mac, `/var/run/docker.sock` is a link, and the factory refuses a link. Start Docker, then run `realpath /var/run/docker.sock`.
2. Test that path in a terminal with a command that only reads: `DOCKER_HOST=unix://<path> docker version`.
3. Add the path to the settings file of one role. The attacker is the role that does checks before the build.
   - For Claude, add this entry to `sandbox.network` in `.codeumbrella/roles/attacker.claude.json`:

     ```json
     "allowUnixSockets": ["<path>"]
     ```

   - For Codex, add this entry after the first entry in `.codeumbrella/roles/attacker.codex.txt`. Write `, ` after it:

     ```text
     network={enabled=true, mode="limited", unix_sockets={"<path>"="allow"}}
     ```

   - A Codex role with a local network has a `network` entry. Replace that entry with this one:

     ```text
     network={enabled=true, mode="limited", allow_local_binding=true, unix_sockets={"<path>"="allow"}}
     ```

4. Give a small task that tells the attacker to run the command of step 2. The tests question shows the result.

To turn the access off, remove the entry. For a Codex role with a local network, put its `network` entry of before back.

A role can have one path, and no internet host. With a bad entry, no worker starts, and the run stops. The note names the file, the bad value and the repair. If the service is off, the worker starts. Its summary starts with `Not complete:` only if the task or the spec tells it to do the check.

Some services have no socket, only a local `TCP` address, such as `localhost:5432`. Claude and Codex have no setting for one such address. `allowLocalBinding` (Claude) and `allow_local_binding` (Codex) open each local address. The Claude roles with that setting have this access today, and the attacker is one of them. A Codex attacker does not have it.

### Run each required test with a good and a bad input

A test can accept an input that it must refuse. The optional step `required_checks` finds such a test before the tests question. It is off by default.

In this example, the application accepts package versions up to a maximum. Version 2.5 is good. Version 9.0 is above the maximum.

1. Write one folder for each check. The folder name is the name of the check. It has four plain files:

   ```sh
   check=.codeumbrella/required-checks/version
   mkdir -p "$check"
   echo 'tests/version.sh' > "$check/test"
   echo '2.5' > "$check/good"
   echo '9.0' > "$check/bad"
   echo 'above the maximum' > "$check/error"
   ```

   The file `test` has the path of the test in the paper `tests`. The file `error` has one line: the error that the bad input must give.

2. Write the runner `.codeumbrella/required-check-runner`. It runs one test with one input. This runner uses a Docker container with no network:

   ```sh
   #!/bin/sh
   # $1 run id, $2 test files, $3 test, $4 input, $5 empty scratch folder
   name="required-check-$1-$$"
   trap 'docker rm -f "$name" > /dev/null 2>&1' EXIT
   trap 'exit 2' TERM
   docker run --rm --name "$name" --network none \
     -v "$2:/tests:ro" -v "$4:/input:ro" -v "$5:/scratch" \
     alpine sh "/tests/$3" /input &
   wait "$!"
   code=$?
   case $code in
     0) exit 0 ;;   # The test accepts the input.
     1) exit 1 ;;   # The test refuses the input.
     *) echo "the test tool gave the exit code $code"; exit 2 ;;   # A fault.
   esac
   ```

   Then run `chmod +x .codeumbrella/required-check-runner`. Your test tool can use a different code for a refused input, for example 101. Then change `1)` to that code. The runner must give 1 only when the test refuses the input.

3. Before you start a run, set `next: required_checks` in the `ste_check_plan` step of `.codeumbrella/graph.yaml`.
4. Write the path of the test into the task text. Also write how the test gets its input. For example: "Write the test `tests/version.sh`. It gets the path of the input as `$1`." A test that is not in the paper stops the run.

The good input must give 0. The bad input must give 1, and the output must have the expected error. For an incorrect test, the plan goes back to the planner, and you get no question. With good results, the question `look_at_tests` shows one line for each check.

These lines start with `Required check` and come before the result of the attack. But a first line `Not complete:` stays first, and so does the proof after `Merged commit:`. The status text shows 300 characters of the result. A long proof or many checks can cut the lines. The full lines are in `state.json` and `log.jsonl` of the run folder.

The step has no sandbox of its own. The runner selects the sandbox, and it runs code that an AI wrote. So use a container or an isolated computer.

The runner gets the full environment of the supervisor: the values of the shell that started `codeumbrella`. These values can include your keys and tokens. A runner with no container also gives them to the test that an AI wrote. The container of the example gets none of these values.

Before you start `codeumbrella`, remove each key from that shell that the runner does not use. For example, use `unset MY_KEY`. Give no secret value to the container with `-e` or `--env-file`.

Each start of the runner has a limit of 600 seconds and 1000000 bytes of output. The two numbers are the last words of the step in `graph.yaml`. After each start, the step ends the `process` group of the runner: the runner and the commands that it started. At the time limit, the runner first gets the signal `TERM` and 10 seconds for its clean-up. A container is not in that group, so the runner must remove it.

A fault of the setup or a limit stops the run. The note names the check or the file. These stops have their own next step:

- The note says that a file changed after the first start. The list, the runner and the sheet must stay the same for the full run. Put the file of before back. Or accept the change: remove `required-checks/hashes` in the run folder. Then use `resume`.
- The step `mark` stops after your yes. A file, the paper `tests` or the result changed after the checks. Write `required_checks` as the value of `at` in `state.json`. To accept a changed file, also remove `hashes`. Then use `resume`. The checks and the question come again.
- The note has the words `process group`. The shell `sh` of your computer cannot end all commands of the runner. Some versions of `dash` have this fault. Write `bash` as the first word of the step `required_checks` in `graph.yaml`. Then use `resume`.

## First run

1. Go to your project folder. Commit your changes first.
2. Run `codeumbrella init`. It puts the factory files in `.codeumbrella/`. You can change them.
3. Give the task. Use one of these:
   - In a chat: `/codeumbrella <task>`
   - In a terminal: `codeumbrella run "<task>"`
4. When the run stops, answer yes or no:
   - In a chat, tell the chat your answer. At the tests question, you can also say what must change.
   - In a terminal, run `codeumbrella answer <run-id> <step> yes` or `codeumbrella answer <run-id> <step> no "why"`. The step is `look_at_tests`, `approval`, `look_at_tasks` or `approve_goal`.
   - A yes can have a text, for example `codeumbrella answer <run-id> look_at_tests yes 'The person gave this yes. Add a test for an empty input.'` The builder gets the text of the yes at `look_at_tests`. The start of the text also gives the name in the log, for example `A chat` after `The chat gave this yes`.
   - The words after `The person gave this yes.` must be in your Claude chats of the project, or come from a press in Hollis. If not, the command refuses the answer. A message that proved one answer of a run is no proof for a different question or run.
   - The text of a yes at `approval` gets to a worker only after a `conflict` with `main`. For a necessary correction there, say no.
   - The start of the text gives the name in the heading that the worker reads. An example is `The person gave this yes`.

To see where a run is, run `codeumbrella status`. To wait until it ends, run `codeumbrella status --wait <run-id>`.

The status shows one fact on each line: the run, the status, the note, the step of this moment and the total of the workers. The total has the lines `Workers:`, `Time:` and `Cost:`.

## After you install a new version

To install it, run `git pull` and then `./install.sh` in the codeumbrella folder. `CHANGELOG.md` tells if a version has a special step. The project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Then run `codeumbrella init --update` in your project. It keeps a copy of each default in `.codeumbrella/defaults`. The update merges your changes with the changes of the new default. It removes a default line that the new version does not have. A project from a version before has no copies, so its first update keeps each changed file as `.before`.

The update prints one line for each file that it changed. `Updated` means that you did not change the file. `Merged` means that the file has your changes and the new default. A role page or a settings file that the update cannot merge gets `Kept as .before`. The file then has the new default, and your file has `.before` at the end. The update does not touch your runs or the `.gitignore` of your project.

The sheet `graph.yaml` merges key by key, so one clash does not replace the full file. A clash means that you and the new default changed the same key. For a setting, your value wins.

The settings for the workers are `provider`, `model`, `effort` and `again_model`. The limits are `max_tries`, `max_starts`, `max_dollars`, `max_load` and `max_wait_minutes`. The other settings are `enabled` of `global_override`, the two keys of `ask_person`, `checks`, `macos_checks_let_worker_code_read_tokens` and `ste`.

For each other key, the new default wins. A key that the new default removed goes away. A step that only you added stays. `no_start` and `no_wait` get the names of the new default and the names that you added.

A `{...}` map on more than one line is different. If the new default changed such a map, the update changes no file. It names the map and its line. Write the key and its map on one line, and run the update again.

After the lines `Sheet change:`, the update prints a report. It tells your settings and each change of yours that it replaced or removed. Its first line counts these items. A step can have no path to it after the merge. The report names such a step if a path went to it in your sheet or in the new default. The last list names the steps and lines that differ from the default in a key that is not a setting.

If the update replaces or removes a change of yours, your previous sheet stays as `graph.yaml.before`. To go back, copy single values from `.before`, not the full file. After a write error, run the update again before you install a newer version.

The update first runs the full check on the new sheet. After a bad result, it changes no file and prints `Not changed:` and the cause. Give these lines to your chat. After the repair, run the update again.

A run with the status `Running` stops the update. So do a new run folder with no notebook and a notebook that is not readable. A run that waits at a step that the new sheet does not have also stops it. Each other run that waits goes on with the new sheet. A new check before its step does not run for that run. `codeumbrella status <run-id>` repairs a run with a dead command.

## Your two answers

| Stop | Yes | No, with your text |
|---|---|---|
| The tests | The builder starts. | The planner writes the tests again. |
| The PR | The supervisor merges. Then it adds the lessons to `.codeumbrella/lessons.md`, and removes done entries with a merged PR. Then it puts the follow-up tasks into the queue. Then `clean_up` removes the two copies of the run and the copy of the approved files. | The planner corrects the spec and the tests. You see the tests again. The same PR gets the new code, a new title and a new text. |

A point of your task can have two meanings. Then the planner makes a decision and lists it at the top of the spec. At the tests stop, the chat tells you each such decision. In a terminal, read the top of `.codeumbrella/runs/<run-id>/papers/spec/spec.md`.

The block `ask_person` at the top of `.codeumbrella/graph.yaml` tells who answers:

```yaml
ask_person: {look_at_tests: true, approval: true}
```

With `true`, you get the question. That is the default. With `false`, machine checks can answer it. So there are four combinations: you get the two questions, only the tests, only the PR or no question. A run uses the values from its start, and no worker can change them. With `approval: false`, a new run shows a line that starts with `Warning:`.

Machine checks do not find each fault. From 31 December 2026 to 1 January 2027, a chat answered after good machine checks. It said no to 10 of 65 tests questions and to 9 of 61 PR questions.

The machine checks answer only with each proof. If not, you get the question with the cause. You always get it for these:

- A change of a permission, a wall, a rules page or these two settings.
- A weaker check, test or hold.
- A change in `.github`, `.claude` or `.codeumbrella`.
- A change of a rules page. Also a change of a `.md` file if an `AGENTS.md`, `AGENTS.override.md` or `CLAUDE.md` names it. `CHANGELOG.md` and `docs/decisions.md` at the project root do not count. (D234)
- A change of the target of a simple link at such a path. A simple link has its target in the project, with no second link in that path or below it. (D234)
- Each other link at such a path, and each changed submodule. (D234)
- A text that the words checker did not check, with a line `not checked:`. (D234)
- A permanent step, such as a release to live users.

The folders `src/`, `tests/`, `scripts/` and `skills/` are no protected paths, if no other point of this list applies. So keep `approval: true` in the project of the factory itself. (D234)

After a no in a run, you get each question of that run. A goal keeps its questions as they are. The PR text names the machine checks that answered.

## Provider, model and effort

A provider is `claude` or `codex`. Each worker step and the line `inspector` of `graph.yaml` must have three lines:

```yaml
    provider: codex
    model: gpt-6.2-sol
    effort: medium
```

The code has no default. With a missing line, no run starts, and the error names each step and each line.

To use one provider, model and `effort` for all workers, set the block `global_override`:

```yaml
global_override: {enabled: true, provider: codex, model: gpt-6.2-sol, effort: medium}
```

With `enabled: true`, each of the three values is necessary. The lines of the steps stay necessary. With `enabled: false` or no block, each step uses its own lines.

## Measure a change of rules or model

`scripts/measure-rules` shows with numbers if a change of the rules or of the model helps. It runs three small tasks through the factory, with your sheet and your roles. Start it in the folder of your project, with its path in the codeumbrella folder:

```sh
/path/to/codeumbrella/scripts/measure-rules <name>
/path/to/codeumbrella/scripts/measure-rules --compare <earlier> <new>
```

First measure, then change the rules or the model. Then measure again with a new name, and look at the difference. The second command only compares two results. `Dollars` and `Minutes` leave out a task that is `stopped` in one of them. The first command also compares with your newest earlier result.

Each task gets one of three results. `good` is a run that is Done and passes a hidden check. `bad` is a run that is Done and fails that check. `stopped` is a run that is not Done. The result files are in `.codeumbrella/measures/` of your project.

Each start costs money and time, because each task is a full run. The command does not start by itself. The numbers change also between two starts with the same rules. A small difference in three tasks proves nothing. Measure with no other run active, because a busy computer changes the time.

A Mac is necessary, and there are these limits:

- A task run ends before GitHub. It does not measure the push, the PR or the merge.
- The scratch project gets no `lessons.md` of your project.
- `muninn` gives the scratch runs no hits. So a change of the `recall` rules shows no effect.
- A worker can read the tasks and their checks in `scripts/measure-tasks/`. The task text does not name that folder.

Your sheet must have the line `macos_checks_let_worker_code_read_tokens: true`. The hidden check runs code of a worker. On macOS, that code can read the environment of your other commands, also a token there. It has no network, but it can write a token into a scratch folder that stays.

The scratch folders of `bad` and `stopped` tasks stay in `~/.cache/codeumbrella/measure`. You can remove them.

After an error in a task, the command prints the result of the complete tasks. If the run of that task started, its scratch folder stays, and the command prints `Scratch project:` with its path. It does the same if it cannot read the folder `runs` of the scratch project. After a write error of the result file, the printed result also has that task. The file does not have it, so keep the output.

A full disk can keep a part of the last line in a result file. Such a line that is not complete does not count. The command names the file and the line. If the command cannot remove a scratch folder, it prints the path of that folder. It first removes all files there that it can.

## When a run stops

A worker stops after 30 minutes with no new output, or after 90 minutes in total. `--step-minutes <number>` changes the first limit, and the second one is 3 times that.

A hook warns the builder one time, in the last third of the total time. With the default, that is the last 30 minutes. The builder then starts no new work, commits and runs its tests. The warning comes only after a tool use, thus after a long command ends. No other role gets it, and it stops no worker.

Codex gets the same hook. It can skip a hook that you did not trust, and then no warning comes, but the time limit stays.

| Look here | What it has |
|---|---|
| `.codeumbrella/runs/<run-id>/log.jsonl` | One line for each step: time, result, seconds. A worker step also gets the numbers of its worker, for example `dollars`. |
| `.codeumbrella/runs/<run-id>/<step>.<number>.trace.jsonl` | All that one worker did. |
| `codeumbrella stop <run-id>` | Ends an active run: its command and its workers. It also ends a run that waits at a question. With `auto_start`, it also ends the hold of a run that stopped with a fault. The status becomes Stopped, and the copies of the run go away, as the part about `clean` tells. Run it with no sandbox, and only when you say stop. `stop` of a goal also ends its task runs. |
| `codeumbrella resume <run-id>` | Tries the stopped step again. A stopped run prints this line, but not after a changed paper, a refused work copy or a cleanup of its folders. Run it only after you say yes. This rule is not for a `known cause`. At a step with parallel checkers, it starts only the checkers with no result. A goal can start at the step of `again`. |
| The line `Cause:` of `codeumbrella status` | The line of the inspector: the cause of the stop, the proof and the next step. The inspector is a worker that only reads. |
| `.codeumbrella/runs/<run-id>/inspector.jsonl` | The record of the inspector. Each decision has one line with the time, the step, the cause, the proof and the result. The line `Record:` of the status gives its path. |

After a problem stops a run, the inspector looks for the cause. If a new try can be good, the supervisor does the stopped step again. The inspector starts one run again 3 times at the maximum. Your yes to a question gives it 3 new starts. At a cost of 200 dollars or above, it starts nothing. The line `inspector` of `graph.yaml` sets the two limits.

Your `stop`, your no and a changed paper get no new start. This is the same for a stop at `no_locked_files`, `test_before`, `supervisor_check`, `look_for_outdated_test`, `required_checks` or `do_tasks`. The inspector changes nothing on your computer. For a cause in the computer, it tells you what to look at.

Nine stops have their own cause:

| The note says | What you do |
|---|---|
| A paper is not as its writer left it | A worker changed a paper. Put the paper back, or start a new run. `resume` does not help. After `clean`, only a new run helps. |
| The step `no_locked_files` gave a bad result | The work changes `.github`, `.claude` or `.codeumbrella`. If the task must do that, remove the folder from that step in `graph.yaml`. |
| `Parked:` | The same fault stayed after all its tries, or the cost is at its limit. The file `history-<step>.jsonl` in the run folder has the proof. Change the task text and start a new run, or use `resume` for new tries. |
| The line `Cause:` starts with `New task:` | No try of the run can do the task as its text is. Change the task text and start a new run. |
| GitHub removed the PR from the merge queue with no merge | The note gives the reason of GitHub. A usual `resume` stops again. For a new try, write `merge` as the value of `at` in `state.json`, and then use `resume`. |
| `body.md` has the heading `## For the person` or `## PR text checklist` | That text does not go to GitHub. Write `write_pr` as the value of `at` in `state.json`, and then use `resume`. Do not correct `body.md` by hand. |
| `Step check: the fan part`, `Step check: the fan parts` or `Step run_tests: the fan part` | One or more checkers gave no result. The other checkers keep their results, and `resume` starts only the checkers with no result. If you changed the code by hand, first write `write_pr` as the value of `at` in `state.json`. Then `resume` starts all checkers again. |
| `Step attack_plan: the fan part`, or the same with `attack_plan_2` or `attack_plan_3` | An attacker gave no result. The other attacker keeps its result, and `resume` starts only each attacker with no result. |
| A different command works on this run | Wait until that command ends. After a kill, run `codeumbrella status <run-id>`. It repairs the run and shows Stopped. |

The factory does not work in a linked git worktree.

## Change the factory

| File in `.codeumbrella/` | What you change |
|---|---|
| `graph.yaml` | The steps and their sequence. Comments in the file tell each option. |
| `roles/<role>.md` | The rules of one worker. |
| `roles/languages/<language>.md` | The language pages for Python, Go, JavaScript, TypeScript, Java and Rust, and `general.md` for each language. The builder, the reviewer and the simplifier read them. The checker and the attacker read only the part `## Run the tests`. |
| `roles/<role>.claude.json`, `roles/<role>.codex.txt` | What one worker can do. |

The workers write short sentences for you: 20 words at the maximum. This rule is not for comments in code or in the sheet.

## The check of plain English

A project can also check its texts with a checker for ASD-STE100, a standard for plain English. Add one line at the top level of `.codeumbrella/graph.yaml`:

```yaml
ste: [python3, -B, <folder>/ste/ste_hook.py, --check]
```

The step `ste_check` then checks the PR text, the new lessons and each changed `.md` file. A violation in the PR text or in a `.md` file goes back to a worker. A violation in the new lessons gives only a note. Each worker also gets the command. The builder, the writer, the learner and a Codex planner can check their drafts with it.

The reviewer does not count the words of these texts again. So the limits of your checker decide, and they can be less strict than 20 words. With no `ste` line, or for a text in a line `not checked:`, the reviewer counts the words.

The `ste` line also starts a hook for each Claude worker that writes a paper. A hook is a command that runs after a step of the worker. It checks the paper after each write, and the worker corrects it. For the builder, it checks each `.md` file. A Codex worker does not get this hook.

Before the tests question, the step `ste_check_plan` checks `spec.md` and each `.md` file of the paper tests. A violation goes back to the planner, in the step `correct_words`. At the tests question, the chat tells you each line `not checked:` of that step.

The default sheet has no such setting. The word list of ASD has a copyright and is not on each computer. `codeumbrella init --update` keeps the line.

## What a worker can and cannot do

| Can | Cannot |
|---|---|
| Write code in the project, and commit | Push, open a PR, or merge |
| Run commands in a sandbox | Use the internet or GitHub |
| Connect to a server on your computer | Write to `.codeumbrella`, `.claude`, `.github` or the git settings |
| | Write to a folder that is not the project |
| | Read your key folders, for example `~/.ssh` and the macOS key store |
| | Use the settings or the hooks of the project (Claude workers) |

## Licence

The licence is MIT. The file `LICENSE` has the full text.
