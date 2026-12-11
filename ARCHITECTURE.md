# Architecture

This page shows the parts of codeumbrella and the path of a task. The rules are in `AGENTS.md`. Its table "Words" gives the meaning of each word in the pictures.

Each diagram is an image from the folder `docs/diagrams/`. The two text pictures show the same content. A worker reads the text pictures.

## The parts

![The parts of codeumbrella](docs/diagrams/parts.svg)

<details>
<summary>The parts as a text picture</summary>

```
YOU ── in a terminal, or through an AI in a chat
 │
 ▼
SUPERVISOR ── uses your GitHub key ──► GITHUB: push · PR · merge (merge only after your yes)
 │  reads the sheet · keeps the notebook, the log, a fingerprint of each paper
 │  compares and pushes the work from a CLEAN COPY that no worker can write to
 │  starts one worker at a time, or the workers of one fan at the same time
 │  one command for each run at a time (the lock)
 ▼
┌─ WORKERS: no internet · no read of your key folders · no write to the factory files ─────┐
│ planner   writes the PAPERS: plan + tests + PR. Claude: no shell. Codex: a sandbox.      │
│ attacker  in a sandbox · gets the plan + the tests ──►  finds weak points, scratch folder only │
│ builder   in a sandbox · gets the plan             ──►  writes code on the run branch    │
│ checker   in a sandbox · gets the plan + the tests ──►  compares the tests, runs them    │
│ safety    in a sandbox · gets the plan             ──►  reads the change, writes no file │
│ simplifier in a sandbox · gets the plan            ──►  makes the new code simpler       │
│ reviewer  in a sandbox · gets the plan             ──►  reads the change for errors      │
│ security  in a sandbox · gets the plan             ──►  reads the change, security       │
│ user      in a sandbox · gets the plan             ──►  runs the examples, scratch only  │
│ learner   in a sandbox · gets the plan             ──►  writes lessons, lesson tests     │
│ writer    in a sandbox · gets the plan + the PR    ──►  completes the PR text only       │
│ inspector reads only   · gets the stop note        ──►  finds the cause of a stop        │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

</details>

- The plan paper has the name `spec`.
- The PR paper has the name `pr`. It has the title of the PR in `title.txt` and the PR text in `body.md`.
- The planner writes the title and parts 1 to 5 of the PR text. The writer adds parts 6 to 8: the version line, the areas of the change, and the checklist.
- The builder, the reviewer and the simplifier read the language pages in `roles/languages/`. They read `general.md` and the page of each language in the change. The checker and the attacker read only the part `## Run the tests`.
- The builder, the checker, the simplifier and the user checker can connect to a server on the same computer. An example is a database.
- A worker can read the tests paper, but it cannot change it. The builder and the checker cannot write to the papers folder.
- The supervisor compares each paper with its fingerprint before each step.
- The workers write in a copy of the project in the `work` folder of the run. A run does not change the project folder or its branch.
- After status Done, the person gets the code with `git pull`. The run folder then has no `work` and no `clean` copy.
- A worker can write to the `.git` folder of its copy. Thus the supervisor gets the work into a clean copy before the push.
- A Claude worker uses only the settings of its role, not the settings of the project.

## The path of a task

![The path of a task](docs/diagrams/path.svg)

The path has six parts. Each part has its own diagram below.

<details>
<summary>The full path as a text picture</summary>

```
plan (3 tries) ◄─────────────────────────────┬──────────┐
  ▼                                          │          │
attack_plan: the attacker looks for weak     │          │
points, 3 times at the maximum               │          │
  ├── a problem ──► correct_plan ──► attack  │          │
  │                 again, or after the      │          │
  ▼ none            third time: go on ──┐    │          │
ste_check_plan: words (no AI) ◄─────────┘    │          │
  ├── a violation ──► correct_words ──►      │          │
  │   ste_check_plan again (3 tries)         │          │
  ▼ good                                     │          │
YOU: tests? ── no ───────────────────────────┘          │ no
  ▼ yes                                                 │
mark: git keeps the commit of your yes (no AI)          │
  ▼                                                     │
copy_tests: copies the paper tests, commits (no AI)     │
  ▼                                                     │
build: a bad result goes to plan, as a no does          │
  ▼                                                     │
look_for_no: was there a no of yours? (no AI)           │
  ├── yes ──► check_no: is each point of the no done?   │
  │           no ──► build (check_no: 3 tries)          │
  ▼ none, or after a good check_no                      │
simplify: the simplifier makes the code simpler         │
  ▼                                                     │
work_was_done: builder work? no ──► do_work             │
  ▼ yes (or after do_work)                              │
take_master: merge the newest master (no AI)            │
  ├── a bad merge ──► fix_merge ──► take_master         │
  ▼ good (3 tries)                                      │
learn: the learner reads the logs, writes the lessons   │
  ▼                                                     │
look_for_stops: was there a stop in the run? (no AI)    │
  ├── yes ──► check_lessons: the inspector reads the    │
  │   new lessons. bad ──► correct_lessons ──► again    │
  ▼ none, or after a good check_lessons                 │
set_version: the script of your project sets the        │
version and commits it (no AI)                          │
  ▼                                                     │
write_pr: the writer completes the PR text              │
  ▼                                                     │
size_check: counts the size of AGENTS.md and of the     │
files of docs/rules/ (no AI)                            │
  ├── above a limit ──► repair, as below                │
  ▼ good                                                │
ste_check: checks the plain English of texts (no AI)    │
  ├── a violation ──► repair, as below                  │
  ▼ good                                                │
check: a FAN of 5 checkers at the same time             │
  ├──► check_tests    runs the approved tests           │
  ├──► check_safety   reads the change for problems     │
  ├──► check_review   reads the change for errors       │
  ├──► check_security reads the change for security     │
  └──► check_use      runs the examples as a user       │
  │                                                     │
  ├── one of them bad ──► repair (3 tries)              │
  │                   a bad repair goes to plan         │
  │   look_for_lesson: does the repair name a           │
  │   lesson test or a lesson entry? (no AI)            │
  │     ├── yes ──► correct_lesson ──► write_pr         │
  │     └── no ──► write_pr                             │
  ▼ all good                                            │
no change in a locked folder? (clean copy)              │
  ▼ yes                                                 │
push: sends the branch to GitHub (no AI)                │
  ▼                                                     │
follow_up: the learner writes a follow-up task for      │
each note of a checker that the run did not repair      │
  ▼                                                     │
check_follow_ups: the safety checker reads the tasks    │
  ├── bad ──► correct_follow_ups ──► check_follow_ups   │
  ▼ good           (correct_follow_ups: 3 tries)        │
find_pr: find the PR, give it the new text, or open one │
  ▼                                                     │
YOU: PR? ───────────────────────────────────────────────┘
  ▼ yes
same_master: the branch has the newest master? no ──►   │
  take_master, then the PR question again               │
  ▼ yes                                                 │
merge
  ▼
save_lessons: adds the lessons to your project (no AI)
  ▼
tidy_lessons: removes done entries with a merged PR (no AI)
  ▼
queue_follow_ups: puts the follow-up tasks into the queue (no AI)
  ▼
clean_up: removes the two copies work and clean (no AI)

The queue: the folder .codeumbrella/queue/ holds the tasks that wait.
After Done, `codeumbrella run --next` starts the first one and stops
at look_at_tests, as each run does.

At each step, four things STOP the run and tell you:
an error · a bad result with no path for it · a changed paper · a maximum
After such a stop, the inspector finds the cause. It can tell the
supervisor to do the stopped step again, 3 times at the maximum.
```

</details>

- The picture shows the default sheet, `graph.example.yaml`. A project can change its own sheet.
- The run keeps the tool of the run in its notebook. `answer` and `resume` use it.
- The notebook also keeps the total of the numbers of the workers. `status` shows it.
- A worker that runs again in a run gets the list of papers changed since its last run.

### Part 1: the plan

![Part 1: the plan](docs/diagrams/path-1-plan.svg)

- The plan step has 3 tries for one run, and the first plan uses one. A no, a bad build or a bad repair uses one more. After the third try the run stops.
- A bad build goes to `plan`. The planner corrects only the bad paper test. The attacker looks, and `build` runs again. You see the tests again only if the `skip_if` line of `look_at_tests` is bad.
- A bad repair also goes to `plan`, on the same path. After the third try of `repair`, the run stops.
- A bad result of the attacker goes to a step `correct_plan`. The planner corrects the plan, and the attacker looks again.
- There are 3 attacks at the maximum for each plan. After the third correction, `ste_check_plan` checks the words. Then the person sees the tests.
- The six steps go in one line, with no path back. Thus the two workers cannot go in a circle.
- The step `ste_check_plan` checks `spec.md` and each `.md` file of the paper `tests` with the command of the `ste` line. It has no AI.
- A violation goes to the planner step `correct_words`. The planner corrects only the named sentences, and the check runs again. `correct_words` has 3 tries.
- You can remove the six attack steps for a faster run.

### Part 2: the build

![Part 2: the build](docs/diagrams/path-2-build.svg)

- The step `mark` writes the commit of your yes for the tests into a git name. It has no AI.
- Before that, `mark` writes `new-work.bundle` and `files.txt` for builder commits that no check saw, also after a bad build. It does this only while the run folder has no `new-work.bundle`.
- The step `copy_tests` copies the paper tests into the work copy and commits them. Then it moves that git name to its commit. It has no AI.
- The step `look_for_no` comes after `build`. After a no of the person, its result is bad, and the run goes to `check_no`. The log shows this as bad, but it is not an error.
- The step `check_no` is a reviewer that checks only the points of the no. One point `not found` sends the run back to `build`. After the third bad result, `build` works one more time, then the run stops.
- The step `work_was_done` comes right after `simplify`. With no commit of `build` or `simplify` after `copy_tests` and no `new-work.bundle`, git gives an error. The run then goes to `do_work` and back to this check. After the third try of `do_work` the run stops.
- After a no, `work_was_done` is good with no new commit if a builder of the run committed work before. The checks come next.
- A worker can write in `.git`, so `work_was_done` is not a wall against a worker that cheats. It finds a worker that did nothing by error.
- The step `simplify` and the three new checkers are for new runs. You can remove them for a faster run.

### Part 3: master, lessons, version

![Part 3: master, lessons, version](docs/diagrams/path-3-prepare.svg)

- The step `take_master` merges the newest master into the branch before `learn`. Two runs of a project can work at the same time. The step `same_master` before `merge` sends the run back to `take_master` if master changed.
- The step `learn` comes after `take_master`, and after each no it runs again. The step `repair` goes to `look_for_lesson` with no `learn`.
- The step `look_for_stops` comes after `learn` and before `set_version`. It has no AI. With no record of the inspector, the run goes on to `set_version`.
- After a stop in the run, the step `check_lessons` comes next. The inspector compares each new lesson with the causes in its record. A lesson that names a cause in the computer gives a bad result.
- A bad result goes to the learner step `correct_lessons`, which removes that lesson from the paper. Then the check runs again. Each of the two steps has 3 tries.
- The step `set_version` comes after `learn` and before `write_pr`. It runs the script `.codeumbrella/set-version` on the work copy. The script sets the version and commits it. No task text names a version. `work_was_done` also writes `files.txt`, the names of the files of the new commits.

### Part 4: the checks

![Part 4: the checks](docs/diagrams/path-4-check.svg)

- A fan is a step that starts two or more worker steps at the same time. It waits for all of them.
- The step `write_pr` comes after `set_version` and after each `repair`. Then the PR text agrees with the change before each check. A bad result of the writer stops the run.
- The step `size_check` comes after `write_pr` and before `ste_check`. It counts the lines and the bytes of `AGENTS.md` and of each file of `docs/rules/`. A file that the run changed and that is above its limit goes to `repair`.
- The step `ste_check` comes after `size_check` and before `check`. It runs the command of the `ste` line of the sheet. With no line, it checks no text. A bad result goes to `repair`.
- The reviewer compares the paper `pr` with the change. One `[x]` of the checklist that the change does not show is a bad result.
- `check_use` clones the run branch into a scratch folder in the temp folder. It builds the work there and runs the examples of the spec.
- The step `look_for_lesson` comes after `repair`. It has no AI. It looks for the words `Lesson test:` and `Lesson entry:` in the summary of the repair. With no such words, the run goes to `write_pr`.
- With these words, its result is bad, and the run goes to `correct_lesson`. The log shows this as bad, but it is not an error.
- The step `correct_lesson` is a learner that corrects each named lesson test. It also corrects or removes each named new entry of the paper `lessons`. It has 3 tries, and a bad result stops the run. Then `write_pr` and the checks run again.

### Part 5: the push and the PR

![Part 5: the push and the PR](docs/diagrams/path-5-push.svg)

- `open_pr` opens the PR with the title and the text of the paper `pr`. After a no, `find_pr` puts the new title and text into the open PR.
- `find_pr` and `open_pr` refuse a paper `pr` with a link. Then only the files of the paper go to GitHub.
- The step `follow_up` comes after the checks and the push. The learner writes a task for each note of a checker that the run did not repair.
- The safety checker reads these tasks in the step `check_follow_ups`. A bad result goes to `correct_follow_ups`, which has 3 tries.
- After the merge, the step `queue_follow_ups` copies them into `.codeumbrella/queue/`.

### Part 6: your yes and the merge

![Part 6: your yes and the merge](docs/diagrams/path-6-merge.svg)

- The learner writes a lesson test on the run branch, or a short entry in the paper `lessons`.
- After the merge, the step `save_lessons` adds the changes of that paper to `.codeumbrella/lessons.md`. Git does not see that file.
- The learner removes no entry. It marks a done entry with a strikethrough and the run id of the repair.
- Then the step `tidy_lessons` removes a done entry only if its PR is merged. If `gh` gives an error, it removes nothing.
- Then the step `clean_up` removes the two copies `work` and `clean`. The notebook, the log and the papers stay.
- A run that stops before the merge keeps its copies until `codeumbrella clean` removes them. `resume` uses them.
- The queue is the folder `.codeumbrella/queue/`: one text file for each task that waits. `codeumbrella queue` shows each file name with its `Files:` and `Purpose:` lines. `codeumbrella run --next` starts the first file and moves it into the run as `task.txt`. The supervisor does not start a run by itself.
- For a faster run, remove four parts together. They are the step `learn`, `lessons` in `check_safety`, `lessons` in `check_review`, and `next: save_lessons` of `merge`. Then the run ends after `merge`, and the copies stay.
- For that faster run, remove also the steps `look_for_stops`, `check_lessons` and `correct_lessons`.

### The status of a run

![The status of a run](docs/diagrams/stops.svg)

- `resume` tries a stopped step again. The person must say yes first. This rule is not for a `known cause`. After a changed paper, a person must put the paper back first. The supervisor also does a stopped step again after `Start again:` of the inspector.
- The inspector is a worker that looks at each problem that stops a run. It reads the log and the files of the stopped step. It gives one line with the cause, the proof and the next step.
- After its line `Start again:`, the supervisor does the stopped step again, as `resume` does. The other lines are `For the person:` and `New task:`. Then the run stays Stopped.
- The inspector starts one run again 3 times at the maximum. At a cost of 200 dollars or above, it starts nothing. A stop at `no_locked_files` and a stop for a changed paper always go to the person.
- The supervisor writes each decision of the inspector into `inspector.jsonl` in the run folder. `status` shows the line of the inspector as `Cause:`, and the path of that file as `Record:`.
