# Architecture

This page shows the parts of codeumbrella and the path of a task. The rules are in the root `AGENTS.md` and in the `AGENTS.md` files of the folders. The table "Words" of the root file gives the meaning of each word in the pictures.

Each diagram is an image from the folder `docs/diagrams/`. The tables and the notes below each diagram give the same facts as text.

## The parts

![The parts of codeumbrella](docs/diagrams/parts.svg)

| Worker | Where it works | What it gets | Its work |
|---|---|---|---|
| planner | Claude: no shell. Codex: a sandbox | the task | writes the papers: the plan, the tests and the PR |
| attacker | a sandbox | the plan and the tests | finds weak points, in a scratch folder only |
| verifier | a sandbox | the plan and the tests | checks each problem of an attack, in a scratch folder only |
| builder | a sandbox | the plan | writes code on the run branch |
| checker | a sandbox | the plan and the tests | compares the tests and runs them |
| safety | a sandbox | the plan | reads the change and writes no file |
| simplifier | a sandbox | the plan | makes the new code simpler |
| reviewer | a sandbox | the plan | reads the change for errors |
| `security` | a sandbox | the plan | reads the change for `security` problems |
| user | a sandbox | the plan | runs the examples, in a scratch folder only |
| learner | a sandbox | the plan | writes lessons and lesson tests |
| writer | a sandbox | the plan and the PR | completes the PR text only |
| inspector | reads only | the stop note | finds the cause of a stop |
| task planner | reads only | the goal | proposes the small tasks of a goal |

- The supervisor uses your GitHub key for the push, the PR and the merge. The merge comes only after a yes. By default, you give it, and the block `ask_person` can let machine checks give it.
- The supervisor reads the sheet. It keeps the notebook, the log and a fingerprint of each paper.
- It compares and pushes the work from a clean copy that no worker can write to.
- It starts one worker at a time, or the workers of one fan at the same time.
- One command works on a run at a time. This is the lock.
- A worker has no internet. It cannot read your key folders, and it cannot write to the factory files.
- The plan paper has the name `spec`.
- The PR paper has the name `pr`. It has the title of the PR in `title.txt` and the PR text in `body.md`. The file `checklist.md` is for the reviewer of the factory and the chat. It does not go to GitHub.
- The planner writes the title and parts 1 to 5 of the PR text. The writer adds parts 6 to 8: the version line, the areas of the change, and the checks. The writer also writes the checklist.
- The manual steps for you are only in the part `## For the person` of `spec.md`. The chat shows them at `approval`.
- The builder, the reviewer and the simplifier read the language pages in `roles/languages/`. They read `general.md` and the page of each language in the change. The checker and the attacker read only the part `## Run the tests`.
- The builder, the checker, the simplifier and the user checker can connect to a server on the same computer. An example is a database.
- A worker can read the tests paper, but it cannot change it. The builder and the checker cannot write to the papers folder.
- The supervisor compares each paper with its fingerprint before each step.
- The workers write in a copy of the project in the `work` folder of the run. A run changes the project folder only after a merge, and only forward on the default branch.
- After status Done of a task, the project folder has the code. If the note names `git pull`, the person runs it. A goal with the block `conductor` is different. The code of its tasks comes with its last PR. The run folder then has no `work` and no `clean` copy.
- A worker can write to the `.git` folder of its copy. Thus the supervisor gets the work into a clean copy before the push.
- A Claude worker uses only the settings of its role, not the settings of the project.

## The path of a goal

`codeumbrella goal "<goal>"` starts at the line `goal:` of the sheet. `copy_goal` clones the project. The worker `propose_tasks` only reads and proposes small tasks. 

The command step `sequence_tasks` checks the list and sets the sequence. The person answers `look_at_tasks`. After a yes, `queue_tasks` puts the tasks into the queue. With no block `conductor`, the path ends there, and each task then has its own run.

With the block, the goal goes on. `open_trial` makes the trial branch `codeumbrella/<goal run id>`. `do_tasks` starts one run for each task, and the rule of the supervisor answers their questions. After a third correction of a plan, the rule gives no yes to the tests question, and you answer it. Then the goal tests the trial branch and opens one PR. Only your yes at `approve_goal` merges it.

## The path of a task

![The path of a task](docs/diagrams/path.svg)

The path has six parts. Each part has its own diagram below.

- The picture shows the default sheet, `graph.example.yaml`. A project can change its own sheet.
- The sheet sets the provider, the model and the `effort` of each worker.
- The notebook also keeps the total of the numbers of the workers. `status` shows it.
- A worker that runs again in a run gets the list of papers changed since its last run.

### Part 1: the plan

![Part 1: the plan](docs/diagrams/path-1-plan.svg)

- The step `test_before` comes after `copy` and before `plan`. It runs the `Test command:` in the sandbox, and the supervisor checks its exit code. A bad result gets one second try. Then a bad result stops the run for the person.
- The step `copy` writes each file of the base commit into `approved-rules`. The workers read their rules files and the named pages there. In a task run of a goal, these files come from the default branch.
- The command step `recall` comes after `test_before` and before `plan`. It writes `recall.txt` for the planner. That file has the merged changes of the task files and the hits of `muninn`.
- The plan step has 3 tries for the same fault. A new fault starts at 1 again, and so does each answer of yours. The steps `correct_words`, `repair`, `take_master`, `same_master` and `join_master` have the same rule.
- The line `history` of these steps gives the number of the try. After 200 dollars for the run or 20 starts of the step, each start uses a try.
- A bad build goes through `look_for_outdated_test` to `plan`. The planner corrects only the bad paper test. The attacker looks, and `build` runs again. The tests question comes again only if the `skip_if` line of `look_at_tests` is bad.
- A bad repair also goes to `plan`, on the same path. The pictures do not show the step `look_for_outdated_test`.
- The second and the third try of `repair` for the same fault use a stronger model. Then the run makes one new plan, and you see the tests again. If the same fault comes back three times more, the run stops with `Parked:`.
- Each of the first three attacks is a fan of two attackers that work at the same time. Only `attack_tests` builds and runs the tests. A bad result of one makes the attack bad.
- A bad result of the first three attacks goes to its check. An open problem goes to a step `correct_plan`, and then the attacker looks again. A bad result of the last attack goes to the person, with no correction. In a run of a goal, you answer the question then. In a run of a goal, a subsequent correction of the words starts that attack again. A usual run has no new attack by default. With `look_at_tests: false` in `ask_person`, it does as a goal.
- A plan gets 6 attacks at the maximum, with the new look. Then `ste_check_plan` checks the words, and the tests question comes. A run of a goal can start the last attacks again, 3 more times at the maximum. So can a run with `look_at_tests: false`. The rule of a goal gives no yes after a third correction.
- The attacker looks for a new test that is good with no new code. It uses the commit of the first yes for that. After a merge of a new default branch, it uses the commit in `default-commit.txt`. Its summary names the commit in a line `Base commit:`.
- The attacks and the corrections go in one line, with no path back. Thus the workers cannot go in a circle.
- The step `ste_check_plan` checks `spec.md` and each `.md` file of the paper `tests` with the command of the `ste` line. It has no AI. It also shows the lines `About the task:` of the first attack before the result. From the 30th ended run, it adds one line with the numbers of the checks and of the new attacker.
- A violation goes to the planner step `correct_words`. The planner corrects only the named sentences, and the check runs again. `correct_words` has 3 tries for the same violation.
- The optional step `required_checks` can come after `ste_check_plan` and before the tests question. It runs each required test with a good input and a bad input. An incorrect test goes back to `plan`. It has no AI and is off by default, so the pictures do not show it.
- After each of the first three attacks, a `verifier` checks its result. It also checks a bad result of the new attacker. The planner corrects only the open problems.
- After the last good attack, `fresh_attack` looks at the plan one time, with no earlier result. After its correction, `attack_plan_5` looks at that correction. After a bad `attack_plan_4`, no new look comes, and you see the bad result. The pictures show these steps in part 1.
- For a faster run, you can remove the checks and the new look. The comment of the sheet tells which lines then change.

### Part 2: the build

![Part 2: the build](docs/diagrams/path-2-build.svg)

- The step `mark` writes the commit of your yes for the tests into a git name. It has no AI.
- Before that, `mark` writes `new-work.bundle` and `files.txt` for builder commits that no check saw, also after a bad build. It does this only while the run folder has no `new-work.bundle`.
- The step `copy_tests` copies the paper tests into the work copy and commits them. Then it moves that git name to its commit. It has no AI.
- `copy_tests` also writes the list `approved-tests`. It keeps an added line for a lesson test, and an added line from the default branch.
- The builder step `build` gets the text of your yes at `look_at_tests`. The builder step `fix_merge` gets the text of your yes at `approval`.
- The step `look_for_no` comes after `build`. After a no of the person, its result is bad, and the run goes to `check_no`. The log shows this as bad, but it is not an error.
- The step `check_no` is a reviewer that checks only the points of the no. One point `not found` sends the run back to `build`. After the third bad result, `build` works one more time, then the run stops.
- The step `work_was_done` comes right after `simplify`. With no commit of `build` or `simplify` after `copy_tests` and no `new-work.bundle`, it reads the base in `first-yes.txt`. A changed file against the base is good, also if the change is only in the paper tests. With no such file, git gives an error. The run then goes to `do_work` and back to this check. After the third try of `do_work` the run stops.
- After a no, `work_was_done` is good with no new commit if a builder of the run committed work before. With no such work, a changed file against the base is also good. The checks come next.
- A worker can write in `.git`, so `work_was_done` is not a wall against a worker that cheats. It finds a worker that did nothing by error.
- The step `simplify` and the three new checkers are for new runs. You can remove them for a faster run.

### Part 3: master, lessons, version

![Part 3: master, lessons, version](docs/diagrams/path-3-prepare.svg)

- The step `take_master` merges the newest master into the branch before `learn`. Two runs of a project can work at the same time.
- `take_master` also merges the branch of the run from GitHub, if it is there. Thus a new commit of a different person there gets all checks.
- The step `same_master` comes before `merge`. It sends the run to `join_master` if master or the run branch on GitHub changed. It has 3 tries for the same commit of master.
- The step `take_master` has 3 tries for the same commit of master. A merge with a `conflict` stays open for the builder step `fix_merge`, and then `take_master` runs again. A `conflict` in `.github`, `.claude` or `.codeumbrella` stops the run at the first try. The version script repairs a `conflict` of only the version number.
- Two texts of one entry of `CHANGELOG.md` also go to `fix_merge`. A correction is good only with `HEAD` on the run branch. The third such error stops the run.
- A merge can make an approved test incorrect. The builder then gives a line `Outdated test:` with a proof. The step `look_for_outdated_test` reads it after a bad `build`, `repair` or `fix_merge`. It has no AI.
- With an accepted proof, the run goes to `plan`, and the merge stays in the branch. You always see the new test at `look_at_tests`. Each other bad `fix_merge` goes to `fix_merge` again, with 3 tries.
- The same test can be bad again with the same commit of the default branch. Then the run stops for you.
- The step `learn` comes after `take_master`, and after each no it runs again. The step `repair` goes to `look_for_lesson` with no `learn`.
- The step `look_for_stops` comes after `learn` and before `set_version`. It has no AI. With no record of the inspector, the run goes on to `set_version`.
- After a stop in the run, the step `check_lessons` comes next. The inspector compares each new lesson with the causes in its record. A lesson that names a cause in the computer gives a bad result.
- A bad result goes to the learner step `correct_lessons`, which removes that lesson from the paper. Then the check runs again. Each of the two steps has 3 tries.
- The step `set_version` comes after `learn` and before `write_pr`. It runs the script `.codeumbrella/set-version` on the work copy. The script sets the version and commits it. No task text names a version. `work_was_done` also writes `files.txt`, the names of the files of the new commits. A run of a goal sets no version here, because `copy_trial` sets it.
- A task can have a line `Limit check:` with a command for its own limit. `set_version` then goes to the step `check_limit`. A checker runs the command in the sandbox there. The pictures do not show `check_limit`.
- A good `check_limit` goes to `write_pr`, and a bad one goes to `repair`. If a builder cannot keep the limit, the run stops at `look_for_outdated_test`, and the note gives the cause.

### Part 4: the checks

![Part 4: the checks](docs/diagrams/path-4-check.svg)

- A fan is a step that starts one or more worker steps at the same time. It waits for all of them.
- The fan `check` has the four readers. After its good result, the fan `run_tests` starts `check_tests`. So a change that a reader refuses uses no full test.
- After a bad result of `check` or `run_tests`, the run goes to `repair`. After the repair, the two fans work again.
- `check_tests` can say good after a bad exit code of its test command. Then it gets one second check, and no reader starts again.
- A checker can give no result, for example after a time limit. Then the run stops, and the other checkers keep their results. After the stop, a new start does only the checker with no result.
- The step `write_pr` comes after `set_version` or `check_limit`, and after each `repair`. Then the PR text agrees with the change before each check. A bad result of the writer stops the run.
- The step `size_check` comes after `write_pr` and before `ste_check`. Its command `check_headings` first looks in `title.txt` for words that stop the GitHub checks or close an issue. It then looks in `body.md` for a refused heading or an HTML comment out of code. Such a problem goes to `repair`, and then the writer corrects it. The step also counts the lines and the bytes of `AGENTS.md` and of each file of `docs/rules/`. A file that the run changed and that is above its limit goes to `repair`. A good result writes the commit into the file `tested`. The step also writes the record `compared-tests` about the approved tests, for `check_tests`.
- The step `ste_check` comes after `size_check` and before `check`. It runs the command of the `ste` line of the sheet. With no line, it checks no text. A bad result goes to `repair`.
- The reviewer compares the paper `pr` with the change. One `[x]` of `checklist.md` that the change does not show is a bad result. So is a sentence that the change shows as incorrect.
- `check_use` clones the run branch into a scratch folder in the temp folder. It builds the work there and runs the examples of the spec. Then it tries things that no example names.

| Checker step | Its work |
|---|---|
| `check_tests` | runs the approved tests and the command of the line `Limit check:` |
| `check_safety` | reads the change for problems |
| `check_review` | reads the change for errors |
| `check_security` | reads the change for `security` problems |
| `check_use` | runs the examples as a user, and tries things that no example names |

- The step `look_for_lesson` comes after `repair`. It has no AI. It looks for the words `Lesson test:` and `Lesson entry:` in the summary of the repair. With no such words, the run goes to `write_pr`.
- With these words, its result is bad, and the run goes to `correct_lesson`. The log shows this as bad, but it is not an error.
- The step `correct_lesson` is a learner that corrects each named lesson test. It also corrects or removes each named new entry of the paper `lessons`. It has 3 tries, and a bad result stops the run. Then `write_pr` and the checks run again.

### Part 5: the push and the PR

![Part 5: the push and the PR](docs/diagrams/path-5-push.svg)

- Before the push, the step `push` compares the commit with the list `approved-tests` and with the file `tested`. After a difference, nothing goes to GitHub.
- Then `push` starts the command `.codeumbrella/find-keys` of the person, if it is there. It looks for passwords and keys in the commits of the run. After a key or a fault, nothing goes to GitHub and the run stops. `join_master` and `copy_trial` have the same look. The picture does not show it.
- After a good push, the step `push` writes the full SHA of the commit into the file `pushed`. A SHA is the name that git gives to a commit.
- `find_pr` and `open_pr` print that SHA before the PR link. So the PR question shows the commit that your yes is for.
- `open_pr` opens the PR with the title and the text of the paper `pr`. After a no, `find_pr` puts the new title and text into the open PR.
- If the run branch has an open PR, `open_pr` uses it and makes no second PR. An example is a PR from a try that got no answer from GitHub.
- `find_pr` and `open_pr` refuse a paper `pr` with a link. Then only the files of the paper go to GitHub. They also refuse the headings and the HTML comments that `size_check` refuses.
- Then the step `show_github_checks` waits for the GitHub checks of the PR. It has no AI. It writes the result and the link of each check into the PR text, in the part `## GitHub checks`.
- The step has its own time limits. A bad check of `GitHub Actions` goes to `repair`, with the end of its log. Then the writer and all checkers work again. The picture does not show this path.
- Each other bad check, and one with the result `cancel`, goes to the PR question. That question gives the count of good and bad checks and names each bad check.
- The question also names each missing check. The project or an earlier commit has such a check, but the PR does not. Your yes is also for these missing checks.
- With the line `checks: local` in the sheet, the step runs the checks of `.codeumbrella/local-checks` on this computer. It does not read the GitHub checks. It sends each result to GitHub as a commit status. The part of the PR text is then `## Local checks`.
- The picture does not show the step `show_github_checks`.
- Before the push, the step `no_locked_files` looks in the clean copy for a change in a locked folder.
- The step `follow_up` comes after the checks and the push. The learner writes all open checker notes into one task, with one point for each problem. A note that gives only the goal of its run gets no point. A `T` line of `check_use` is no source for a task. A test that failed and then was good, with no repair, also gets a point.
- The learner also writes a task for each point that a yes names as a follow-up task. A note or a point of a yes can weaken a hold or an automatic yes. With no permission of the person, it gets no task and no point. After a new plan, the spec can have a part `## For a follow-up task`. The learner writes all its lines into one task.
- The safety checker reads these tasks in the step `check_follow_ups`. A bad result goes to `correct_follow_ups`, which has 3 tries.
- After the merge, the step `queue_follow_ups` copies them into `.codeumbrella/queue/`.

### Part 6: your yes and the merge

![Part 6: your yes and the merge](docs/diagrams/path-6-merge.svg)

- The step `merge` merges only the commit in `pushed`. If the open PR has a different commit, the run goes to `same_master`. `join_master` then gives a bad result, and you get the PR question again. A merged PR with a different commit stops the run. Each other error also stops it.
- Only one run of a project merges at a time. The step `merge` takes the lock `.codeumbrella/merge.lock`, and `wait_for_merge` removes it when the end is known. The lock stays while GitHub can merge the PR.
- With the lock, `merge` examines the GitHub checks and the newest default branch. A bad check stops the run. So does a missing check that the question did not show. A new default branch sends the run to `same_master`.
- A bad `same_master` goes to `join_master`. It merges the new master into the commit in `pushed`, in a new copy. It looks for keys, and then it pushes it.
- Then `check_joined` reads how the two changes work together, while GitHub runs its checks. `wait_for_joined_checks` waits for them and writes `tested`. Then `merge` comes, with no question.
- With `checks: local`, `wait_for_joined_checks` runs the local checks on the new commit. `merge` then examines the local results. Each check must have a good result for the commit in `pushed`. It sends the results to GitHub again, directly before the merge.
- A `conflict`, a problem or no good check goes to `take_master`. Then all checkers work, and you get the PR question again. A `conflict` of only the version number does not go there, because the version script repairs it.
- The picture does not show the steps `join_master`, `check_joined` and `wait_for_joined_checks`.
- If GitHub merged that commit before, `merge` starts no second merge. An example is a network error after the merge.
- The step `wait_for_merge` comes after `merge`. It reads the PR until GitHub reports `MERGED` for that commit. A PR in a merge queue can stay open for some time.
- The step waits 60 minutes at the maximum. Then the run stops, and `resume` waits again with no second merge.
- GitHub can remove the PR from the merge queue with no merge. Then the run stops immediately, and the note gives the reason of GitHub. The file `merge-queue` in the run folder keeps what the run saw.
- After that stop, a usual `resume` stops again and starts no merge. For a new try, you write `merge` as the value of `at` in `state.json`, and then use `resume`. Your first yes stays.
- Then `wait_for_merge` writes the record of the merge, the file `merged` in the run folder. The steps `save_lessons`, `tidy_lessons` and `queue_follow_ups` read it. With no good record, each of them stops the run.
- After that record, the step updates the default branch in the project folder with `git merge --ff-only`. Unsaved work or a different branch stops the update, and the note of the run tells that.
- The picture does not show the step `wait_for_merge`.
- The learner writes a lesson test on the run branch, or a short entry in the paper `lessons`.
- After the merge, the step `save_lessons` adds the changes of that paper to `.codeumbrella/lessons.md`. Git does not see that file.
- The learner removes no entry. It marks a done entry with a strikethrough and the run id of the repair.
- Then the step `tidy_lessons` removes a done entry only if GitHub merged its PR. If `gh` gives an error, it removes nothing.
- Then the step `clean_up` removes the two copies `work` and `clean`, and `approved-rules`. The notebook, the log and the papers stay.
- A usual `codeumbrella stop` removes the copies of the run. Each other stop before the merge keeps them until `codeumbrella clean`. `resume` uses them, so it refuses a run after `clean`.
- The queue is the folder `.codeumbrella/queue/`: one text file for each task that waits. `codeumbrella queue` shows each file name with its `Files:` and `Purpose:` lines.
- A line `Needs:` in a queue file names an earlier queue task. The task is held until that task is done with its merge. `codeumbrella queue` shows the cause in a line `Held:`. `codeumbrella run --next` starts the first task that is not held and moves its file into the run as `task.txt`. With no line `auto_start` in the sheet, the supervisor does not start a queue task by itself. With that line, the end of a command starts the next one. With the block `conductor`, the yes to the list of a goal starts its runs.
- By default, a run from the queue stops at `look_at_tests` for you, as each run does. The block `ask_person` can let machine checks answer.
- For a faster run, remove four parts together. They are the step `learn`, `lessons` in `check_safety`, `lessons` in `check_review`, and `next: save_lessons` of `wait_for_merge`. Then the run ends after `wait_for_merge`, and the copies stay.
- For that faster run, remove also the steps `look_for_stops`, `check_lessons` and `correct_lessons`.

### The status of a run

![The status of a run](docs/diagrams/stops.svg)

- `resume` tries a stopped step again. The person must say yes first. This rule is not for a `known cause`. After a changed paper, a person must put the paper back first. The supervisor also does a stopped step again after `Start again:` of the inspector. A goal can start at the step of `again`.
- The inspector is a worker that looks at each problem that stops a run. It reads the log and the files of the stopped step. It gives one line with the cause, the proof and the next step.
- After its line `Start again:`, the supervisor does the stopped step again, as `resume` does. The other lines are `For the person:` and `New task:`. Then the run stays Stopped.
- The inspector starts one run again 3 times at the maximum. At a cost of 200 dollars or above, it starts nothing. A stop for a changed paper always goes to the person. So does a stop at `no_locked_files`, `test_before`, `supervisor_check`, `look_for_outdated_test`, `required_checks` or `do_tasks`.
- Four things stop a run at each step. They are an error, a bad result with no path, a changed paper, and a maximum.
- The supervisor writes each decision of the inspector into `inspector.jsonl` in the run folder. `status` shows the line of the inspector as `Cause:`, and the path of that file as `Record:`.
