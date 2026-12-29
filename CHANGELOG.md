# Changelog

This file shows the changes of each version that a user can see.
The structure comes from [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
The project does not follow Semantic Versioning.

## Unreleased

### Added

- Hollis has plain words for a goal and its tasks. `Complete, not merged` is a task that merges with its goal. `Tasks in the queue` is a goal that put its tasks in the queue.
- Hollis shows a goal as a picture: its tasks go in their sequence into the ball. Click on a task to see its text, its result, its cause and the task that it waits for. The phone shows a list.
- The sheet can have the block `conductor`. Then one yes for a goal starts the runs of its tasks, and the factory answers their questions.
- The tasks go into a trial branch. At the end, the factory tests the goal, does its examples and asks you one question.
- The default sheet has 12 new steps and a new type `runs`. With no block, nothing changes.
- Hollis, the exporter and Grafana know the new steps. A task of a goal has the status `Trial` until the goal merged.
- You can turn on Hollis from your phone when you are away. The phone uses Face ID or its passcode. Set it up one time at home, after the code.
- Hollis has the button `Files`. It shows the folders and files of your projects, and you can only look. A task and a step also have it, and there it opens the plan of that task. A JSON or JSONL file shows as parts that open. It works on the phone too.
- A file that can hold a key or a password stays closed. In other files, Hollis hides the keys and passwords that it finds.

### Changed

- The button with the phone has `Pause the phone` and `Remove this phone`. Before, it had only `Turn off the phone`, and then you could not come back from away.
- A click on that button changes nothing if you have a phone. A new code comes only after a click on `Add a new phone` or `Get a new code`.

### Fixed

- Hollis no longer shows such a task or goal as work that goes on.
- Your own words are easy to read while Hollis answers. They are larger and brighter, on a dark background. The label at the mouse pointer stays above them.
- The name of a project stays on one line in the list of the projects.
- While Hollis talks, the label `Start` of a step no longer covers the words.

### What you must do

1. Run `./install.sh` first. An earlier command refuses a sheet with the new type.
2. Then run `codeumbrella init --update` in each project.
3. A phone from before has no Face ID. Click `Get a new code`, type the code on the phone, and set up Face ID.

## 0.1.159 - 2026-12-29

### Changed

- A checker command that names no test target no longer needs a good run after it. The good runs before and after it count together.
- With `--tests` or `--all-targets`, such a command stays bad, because `cargo` runs tests. A `--test` with no name also stays bad before a different word.

### Fixed

- A second start of the step `required_checks` after a kill no longer gets the exit code of the first start.

### What you must do

1. Run `./install.sh`.
2. Then run `codeumbrella init --update` in each project.
3. Copy `scripts/test-cover` to `.codeumbrella/test-cover` again. The copy of before can accept a bad test run.

## 0.1.158 - 2026-12-29

### Fixed

- The step `recall` also finds hits for a task that you give directly, with `codeumbrella run "<task>"`. Before, it made no search for such a run.
- If the step makes no search, its result tells the cause.

### What you must do

1. Run `./install.sh`.
2. Then run `codeumbrella init --update` in each project.

## 0.1.157 - 2026-12-29

### Changed

- The sheet can have the block `busy`. A step then waits while the load of the computer is too high. With no block, no step waits for the load. With or without the block, the time of a step no longer includes its wait for the test position.
- The block has `max_load`, `max_wait_minutes` and the optional list `no_wait`. After the maximum, the step starts, and one line tells it.
- The values `max_load: 100, max_wait_minutes: 30` are for a computer with 12 cores. `sysctl -n hw.ncpu` gives the count of the cores.
- Each start of each step can wait for the full maximum. So a run has no maximum in total. Runs that waited can start together.
- `status`, Hollis and Grafana show a wait as a wait, not as work. Grafana also shows the load of the computer.

### What you must do

1. Run `./install.sh` before the block `busy` goes into a sheet. An earlier version refuses the block.

## 0.1.156 - 2026-12-29

### Added

- `codeumbrella goal "<goal>"` divides a large goal into small queue tasks. A worker that only reads proposes them, and a command step sets their sequence. You give one yes to the list before a task goes into the queue.
- The sheet has the line `goal:` and five steps for a goal. The role `task_planner` is new.

### What you must do

1. Run `./install.sh` first. An earlier command refuses a sheet with the line `goal:`.
2. Then run `codeumbrella init --update` in each project.

## 0.1.155 - 2026-12-29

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

### What you must do

1. Run `./install.sh`.
2. Run `codeumbrella init --update` in each project.
3. Copy `scripts/test-cover` to `.codeumbrella/test-cover` again. Without the new copy, a command that names no test target stays bad.

## 0.1.154 - 2026-12-28

### Added

- The sheet can have the line `checks: local`. The checks before a merge then run on this computer, and you do not wait for GitHub. With no line, the GitHub checks count as before. A bad local check goes to `repair`, as a bad check of `GitHub Actions` does.

### Changed

- Hollis has the logo of codeumbrella. Orange, with the two lines of the "u", shows a task that waits for you.
- Hollis shows a problem in pink, with the sign × or with white ends. A merged task is always green.
- Hollis shows which queue tasks wait for an earlier task, and the cause. His card starts the first task that does not wait.
- Hollis shows the number of the try if the same fault comes back, and what the repair is for. A task with no more tries is `Parked`.
- Hollis shows the checks on this computer as a step with its time. Their result is above the Yes button of the PR question.

### Fixed

- When you look at an earlier time, the project list of Hollis tells which project waited for you. Before, it said `quiet`.
- With `checks: local`, an `order` of Hollis can merge a task. Before, Hollis looked for the results on GitHub only.

### What you must do

1. Run `./install.sh`.
2. Run `codeumbrella init --update` in each project.
3. To use local checks, write your checks into `.codeumbrella/local-checks`. Then add the line `checks: local` to `.codeumbrella/graph.yaml`. For a check on macOS, also add the line `macos_checks_let_worker_code_read_tokens: true`. First read its warning. The part `Run the checks before a merge on this computer` of `README.md` shows how.

## 0.1.153 - 2026-12-28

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

### What you must do

1. Run `./install.sh`.
2. Run `codeumbrella init --update` in each project. An installed command from before this version refuses a sheet with the new lines.

## 0.1.152 - 2026-12-28

### Added

- A queue task can wait for an earlier queue task. The line `Needs: <queue file name>` in its file names that task.
- `codeumbrella queue` shows the cause for each held task in a line `Held:`.
- `queue` and `run --next` show the run that freed a task with a line `Needs:`.
- The cause tells you to use `resume` if a stopped run merged its PR.

### Changed

- `codeumbrella run --next` starts the first task that is not held. If each task is held, it gives an error.
- `run --next` shows each file that it skips, with the cause.
- Hollis gives no card for the next task of the queue if the first task has a line `Needs:`. Start it in a chat.

## 0.1.151 - 2026-12-28

### Added

- Hollis on your phone. The button with the phone on his page gives an address and a code. It uses Tailscale, a private network with only your own devices.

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

### What you must do

1. Only for the phone: install Tailscale on the computer and on the phone, and sign in with the same account. Then click the button with the phone.

## 0.1.150 - 2026-12-28

### Added

- `./install.sh` on a Mac shows the ball of Hollis and each step, in a terminal. It puts two questions to you before the work: Hollis, and the Grafana charts.
- A yes to Hollis also starts the history of all runs, with the task texts. The default answer of each question is no.
- `monitoring/hollis/switch history` and `monitoring/hollis/switch charts` start these parts at a subsequent time.

### Fixed

- Hollis says each answer one time, also when a hook sends the answer back to the AI.

### Security

- Hollis reads no file through a link in the queue. His card always shows the task that the factory starts.

### What you must do

1. Run `./install.sh` in a terminal. On a Mac, it puts two questions to you: Hollis and the charts. With no yes, the two stay off. A yes keeps the task texts of all runs.

## 0.1.149 - 2026-12-28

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

### Fixed

- The dashboard table `Sleep time of each run` answers in much less than one second. Before, it read all sleep samples for each run.

### Security

- No worker can read the folders of the usual browsers on a Mac. A browser keeps the key of Hollis there.

### What you must do

1. Run `./install.sh` in a terminal. On a Mac, it puts one question about Hollis to you. With no yes, Hollis stays off.
2. Run `codeumbrella init --update` in each project.

## 0.1.148 - 2026-12-28

### Added

- The builder gets a warning when the same error comes three times in one try. An installed Codex can skip this warning.

### Changed

- A good result of the builder needs a good test run after its last edit. This applies to a task with a line `Test command:`. With no such run, the step is bad, and its summary starts with a line such as `No test run:`.

### What you must do

1. Run `./install.sh`.
2. Run `codeumbrella init --update` in each project.

## 0.1.147 - 2026-12-28

### Added

- A worker step of the sheet can have the line `error_is_bad`. With it, an error of the worker goes to `on_bad`.

### Changed

- After a clean merge of master, the run merges with no second question.
- The question comes again after a `conflict`, a problem in the merged code, or no good GitHub check.

### What you must do

1. Run `./install.sh`.
2. Run `codeumbrella init --update` in each project.

## 0.1.146 - 2026-12-28

### Changed

- The role pages of the builder, the checker, the learner and the reviewer agree with the limit rule. For code, only a limit with a correct cause in the spec can have no test.

### What you must do

1. Run `./install.sh`.
2. Then run `codeumbrella init --update` in each project.

## 0.1.145 - 2026-12-28

### Changed

- This version changes nothing that you see in the factory. It changes only the rules and the history of this project.

## 0.1.144 - 2026-12-28

### Fixed

- A command unlocks the folder of its run at its end. Before, the next command on the same run sometimes gave the error `another command works on this run`.

### What you must do

1. Run `./install.sh`.

## 0.1.143 - 2026-12-28

### Changed

- A removed or changed line of an approved test stops the push. Only some added lines are good, for example a line for a lesson test.
- A run pushes and merges only the commit that the checks tested.
- Only one run of a project merges at a time. A second run waits for the first one.
- A merge stops at a bad GitHub check. It also stops at a missing check that the PR question did not show.

### What you must do

1. Run `./install.sh`.
2. Run `codeumbrella init --update` in each project.

## 0.1.142 - 2026-12-27

### Changed

- The last item of the PR checklist gets `[x]` if the diff or the run log shows each sentence. Before, a test result kept it at `[ ]`.

### What you must do

1. Run `./install.sh`.
2. Run `codeumbrella init --update` in each project.

## 0.1.141 - 2026-12-27

### Added

- Each worker step and the line `inspector` of the sheet have the lines `provider:`, `model:` and `effort:`.
- The optional block `global_override` sets the three values for all workers.
- One error names each step with a missing line before a run starts.
- `init --update` names each step of your sheet that you must correct.

### Changed

- The line `provider:` of the sheet replaces the line `tool:`.

### Removed

- The option `--tool`.
- The default provider, model and `effort`.

### What you must do

1. Run `codeumbrella init --update` in each project.
2. In `.codeumbrella/graph.yaml`, change each line `tool:` into `provider:`.
3. Add each missing line `provider:`, `model:` and `effort:` that the command names.
4. Remove `--tool` from your commands and scripts.
5. A run that waits for your answer can continue after you correct the sheet.
