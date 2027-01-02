# Decisions

Each entry holds the history of one decision or incident, word for word. Each entry names the rule that it set.

A new entry gets the next number. An entry on master keeps its number, and only `scripts/set-version` gives a new one. When a task changes the words of a rule, it also changes the `Rule:` quote of its entry.

## D1. Reset of tries at the tests question

Set by: an incident, no date

- The cause came from the project muninn. A run used its 3 tries of `repair`, and a repair went back to the plan. The person said yes to the tests again. The next check found one bad sentence, and the run stopped with no repair.

Rule: docs/rules/sheet.md, part The sheet: "In the default sheet, `look_at_tests` and `approval` have the same `reset_tries` line"

## D2. Config check of the version script

Set by: an incident, 21 November 2026

- The config check of that script reads only the settings of the work copy and each file that they include. A CI run on 21 November 2026 showed the cause. A computer with Git LFS has a filter in the settings of the computer, and the script stopped there.

Rule: docs/rules/safety.md, part Pushes and the clean copy: "The config check of that script reads only"

## D3. Letter case in locked folders

Set by: a test, 16 November 2026

- That step reads a capital letter and a small letter as the same letter. A test on 16 November 2026 showed the cause. On a Mac, a commit with `.Claude/settings.json` got through the step and changed `.claude/settings.json`.

Rule: docs/rules/safety.md, part Pushes and the clean copy: "That step reads a capital letter and a"

## D4. Branch name in the push

Set by: a test, 16 November 2026

- The push gives the full name of the run `branch` two times. Thus it cannot go to a different `branch`. Tests on 16 November 2026 showed these attacks with git.

Rule: docs/rules/safety.md, part Pushes and the clean copy: "The push names the run `branch` two times, in full."

## D5. Repair after a kill

Set by: an incident, 18 November 2026

- After a kill of a command, `lock`, a Running notebook and workers stay. Three runs on 18 November 2026 showed this. No code catches a signal, so the next command repairs the run.

Rule: docs/rules/safety.md, part Locks, stop and repair: "After a kill, `lock`, a Running"

## D6. Same run id in two folders

Set by: an incident, 19 November 2026

- Two runs in two folders got the same id on 19 November 2026. The two runs pushed to one branch.

Rule: docs/rules/safety.md, part Locks, stop and repair: "A new run id is `run-<Unix"

## D7. Full disk and the Claude result line

Set by: an incident, 27 November 2026

- The cause: on 27 November 2026 the disk of the Mac was full. After the result of a safety checker, `claude` wrote a `session_writes_lost` line. The run stopped and did not use the result.

Rule: docs/rules/safety.md, part Workers, settings and the sandbox: "The result of a Claude worker is the"

## D8. Project settings in a worker

Set by: a test, 16 November 2026

- A live test on 16 November 2026 showed the cause. With the project settings, a hook of the project ran in a worker, with no sandbox.

Rule: docs/rules/safety.md, part Workers, settings and the sandbox: "For a Claude worker, only the settings file"

## D9. The key store lock

Set by: a test, 16 November 2026

- A live test on 16 November 2026 showed the cause. A worker in the sandbox got the GitHub key from the macOS key store. The lock on `~/Library/Keychains` stopped it, for Claude and for Codex.

Rule: docs/rules/safety.md, part Workers, settings and the sandbox: "No worker can read `~/.ssh`, `~/.config/gh`, `~/.netrc`, `~/.git-credentials`"

## D10. Local network for workers

Set by: a test, 16 November 2026

- The builder, the checker, the simplifier, the learner and the user checker have a local network. They can connect to a server on the same computer. An example is a test database. A test on 16 November 2026 showed that the internet and GitHub stay closed with this setting. A worker can thus talk to each server that runs on the computer of the person.

Rule: docs/rules/safety.md, part Workers, settings and the sandbox: "The builder, the checker, the simplifier, the learner"

## D11. No internet for workers

Set by: a test, 16 November 2026

- Workers have no internet. The packages of a project must be on the computer before a run. A test on 16 November 2026 showed the cause. With internet, a worker can use the GitHub key of the person.

Rule: docs/rules/safety.md, part Workers, settings and the sandbox: "Workers have no internet. The packages of a"

## D12. Deny rules and the sandbox

Set by: a test, 15 November 2026

- A deny rule such as `Edit(.codeumbrella/**)` is what makes the sandbox lock a path. The tests of 15 November 2026 showed this. The setting `sandbox.filesystem.denyWrite` with a relative path did nothing in those tests.

Rule: docs/rules/safety.md, part Workers, settings and the sandbox: "A deny rule such as `Edit(.codeumbrella/**)` makes the sandbox"

## D13. Merge in init --update

Set by: an incident, 30 November 2026

- `init --update` merges since 30 November 2026. The cause: two updates removed the `ste` line of the sheet of this project. A chat added it again two times.

Rule: docs/rules/safety.md, part Init and update: "`init --update` merges three texts with `git merge-file`:"

## D14. Temp file of init --update

Set by: a review, 30 November 2026

- The cause: on 30 November 2026, the `security` checker of PR 88 found a risk with a symbolic link. A different user can put a link in a temp folder for all users.

Rule: docs/rules/safety.md, part Init and update: "`init --update` makes its temp file with `create_new`."

## D15. Three jobs of the inspector

Set by: the person, 30 November 2026

- The inspector does three things. It finds the cause of a stopped run. It checks each new lesson before the factory keeps it. Each question note names its task. The person decided this on 30 November 2026.
- The cause: on 29 November 2026 new tools did not start on the Mac, and runs of this project stopped. No one looked for the cause until the person came back.

Rule: docs/rules/safety.md, part The inspector: "The inspector finds the cause of a stopped run"

## D16. Start again by the supervisor

Set by: the person, 1 December 2026

- After `Start again:` of the inspector, the supervisor does the stopped step again by itself. The inspector makes that decision for each cause, not only for a small list. The person decided this on 1 December 2026.
- The cause: on 29 November 2026 the person had to say yes to each `resume` of this project. No code is live before the merge of the PR, and the merge stays the decision of the person.
- The safety checker accepts this change of the rule for `resume`. It is the decision of the person of 1 December 2026, and it is not a weaker wall. The cause is the same stops of 29 November 2026 in this project.

Rule: docs/rules/safety.md, part The inspector: "After `Start again:` of the inspector, the supervisor"

## D17. The inspector reads only

Set by: the person, 30 November 2026

- The inspector has a rules page and two settings files, as each other role has. It reads only: the Claude inspector has no shell and no write tool. The person decided this on 30 November 2026, after the stops of this project on 29 November 2026.
- The cause is a note of the `security` checker of this project. The note: "the Claude inspector can read files out of the project, as the planner can".

Rule: docs/rules/safety.md, part The inspector: "The inspector has a rules page and two"

## D18. Limit of starts

Set by: a session, 1 December 2026

- The cause of that limit: with no limit, a cause that stays makes a circle with no person. The session that wrote the task of 1 December 2026 for this project set the number.

Rule: docs/rules/safety.md, part The inspector: "The inspector starts one run again 3 times"

## D19. Limit of cost

Set by: the person, 1 December 2026

- At a cost of 200 dollars or above for one run, the inspector starts nothing and tells the person. The cost is the number of the line `Cost:`, with the cost of the inspector. The person decided this on 1 December 2026.
- The cause: on 29 November 2026 three runs of this project worked at the same time. A circle of starts with no person there can use much money.

Rule: docs/rules/safety.md, part The inspector: "At a cost of 200 dollars or above"

## D20. Advice for a cause in the computer

Set by: the person, 1 December 2026

- The person decided this on 1 December 2026. The cause of the stops of 29 November 2026 in this project was the computer, not the task.

Rule: docs/rules/safety.md, part The inspector: "The inspector changes only things in the run."

## D21. The inspector and its own rules

Set by: the person, 1 December 2026

- The inspector cannot change `.codeumbrella` files of the project, `.github` or `.claude`. So it cannot change its own rules. The person decided this on 1 December 2026, because a log of this project is data from a worker.

Rule: docs/rules/safety.md, part The inspector: "The inspector cannot change `.codeumbrella` files of the"

## D22. Stops with no start

Set by: a session, 1 December 2026

- The cause: these two stops are walls, so the code keeps them and not only the rules page. The session that wrote the task of 1 December 2026 for this project decided this.

Rule: docs/rules/safety.md, part The inspector: "The supervisor does not start a run again"

## D23. Record of the inspector

Set by: the person, 1 December 2026

- The supervisor writes each decision of the inspector into `inspector.jsonl` in the run folder, with its cause and its proof. `status` gives its path. The person decided this on 1 December 2026.
- The cause: the stops of 29 November 2026 in this project. The person must read what a worker did by itself, and why.

Rule: docs/rules/safety.md, part The inspector: "The supervisor writes each decision of the inspector"

## D24. Questions that stay with the person

Set by: the person, 1 December 2026

- The inspector does not answer `look_at_tests` or `approval`, and it does not merge. The tests question, the PR question and the merge stay with the person. The person decided this on 1 December 2026.
- The cause: these three decisions are the two walls of the factory. The stops of 29 November 2026 in this project gave no cause to change them.

Rule: docs/rules/safety.md, part The inspector: "The inspector does not answer `look_at_tests` or `approval`,"

## D25. Check of new lessons

Set by: the person, 30 November 2026

- The cause: the factory of this project kept an incorrect lesson about the time of an attack step. That lesson came from the computer fault of 29 November 2026. A person removed it from `.codeumbrella/lessons.md` two times. The person decided this on 30 November 2026.

Rule: docs/rules/safety.md, part The inspector: "The inspector checks the new lessons of a"

## D26. The inspector and the log

Set by: no one named, no date

- The inspector gets no line in `log.jsonl`. The cause: the chat and three steps of the sheet read the last lines of that log.

Rule: docs/rules/safety.md, part The inspector: "The inspector gets no line in `log.jsonl`."

## D27. Control characters in the line Cause

Set by: a review, no date

- `status` prints one space for each control character in the line of the inspector. Thus that line cannot change the text that the terminal of the person shows. The notebook and `inspector.jsonl` keep the line as the inspector gave it. The cause: in this project, the `security` checker gave a note about the line `Cause:` with no filter.

Rule: docs/rules/safety.md, part The inspector: "`status` prints one space for each control character"

## D28. Paper tests and on_bad plan

Set by: an incident, 18 and 19 November 2026

- The step `build` has `on_bad: plan`. Runs on 18 November 2026 stopped at `build` for one bad paper test each. The code was good. A stopped run refuses a changed paper.
- The step `repair` has `on_bad: plan` too. Two runs on 19 November 2026 stopped at `repair` for one bad paper test.
- A checker that finds a paper test that no code can repair starts its summary with `Paper test:`. A run on 19 November 2026 showed the cause.

Rule: docs/rules/safety.md, part Planning and the attacker: "A bad `build` or `repair` goes to `plan` through"

## D29. Removal of the scratch folder

Set by: an incident, 19 November 2026

- The attacker waits until each command ends before it removes its scratch folder. On 19 November 2026 a removal broke a check.

Rule: docs/rules/safety.md, part Planning and the attacker: "The attacker waits until each command ends before"

## D30. Test file checks of the attacker

Set by: an incident, 19 November 2026

- The attacker runs the test file checks of the project on the paper tests. A rule of the project refused 4 tests on 19 November 2026.

Rule: docs/rules/safety.md, part Planning and the attacker: "The attacker runs the test file checks of"

## D31. A check that did not complete

Set by: an incident, 19 November 2026

- A check of the attacker that did not complete gives the line `Not complete:`. The chat offers to run that check. This came from the runs of 19 November 2026. A check of the `Full check:` line gets no offer if GitHub runs it at the PR.

Rule: docs/rules/safety.md, part Planning and the attacker: "A check of the attacker that did not"

## D32. Bad tests in their own setup

Set by: an incident, 18 November 2026

- The attacker runs the test command in its scratch copy. A test that is bad in its own setup is a problem. A run on 18 November 2026 showed the cause. The attacker built the tests and found 10 bad tests, and it gave one cause for all.

Rule: docs/rules/safety.md, part Planning and the attacker: "The attacker runs the test command in its"

## D33. A Codex attacker with bad results

Set by: a test, 17 November 2026

- A live test on 17 November 2026 showed the cause. A Codex attacker gave 5 bad results for a small task, and the run stopped.

Rule: docs/rules/safety.md, part Planning and the attacker: "For Claude, the attacker has the settings of"

## D34. Resume for a known cause

Set by: the person, 27 November 2026

- For a known cause only, the chat starts `resume` with no question. The person decided this on 27 November 2026. The cause: in this project, a worker could not connect to the Claude server. GitHub also refused a merge while the checks had no result. The person said yes to each `resume`, and wants no such simple question.

Rule: docs/rules/safety.md, part The person and the merge: "For a known cause only, the chat starts"

## D35. Copy of the paper tests

Set by: an incident, no date

- The step `copy_tests` copies the paper tests before the build that follows `look_at_tests`, because the person approved the paper. The builder does not change such a file. A run of this project showed the cause. The builder worked against a test from before a correction of the planner.

Rule: docs/rules/safety.md, part Builds and merges: "`copy_tests` copies the paper tests before"

## D36. The paper test wins

Set by: the person, no date

- The paper test always wins, also when master changed or removed that test. The person decided this for this project.

Rule: docs/rules/safety.md, part Builds and merges: "The paper test wins, also when master changed"

## D37. Safe copy_tests

Set by: no one named, no date

- `copy_tests` runs with no sandbox in the work copy. Each git call has `-c core.fsmonitor=false`, `-c core.hooksPath=/dev/null` and `-c commit.gpgSign=false`, and the commit has `--no-verify`. It refuses a config name that `take_master` refuses. The cause: a worker of a project can write that copy and the paper.
- `copy_tests` refuses a link in the paper or on a target path. It also refuses a paper file with a second hard link. It refuses a path with `.git`, `.github`, `.claude` or `.codeumbrella`. Each refusal comes before the first copy. The cause is the same: a worker of a project must not get to a file of the person.

Rule: docs/rules/safety.md, part Builds and merges: "`copy_tests` runs with no sandbox in the work"

## D38. Files that use the changed lines

Set by: an incident, 17 November 2026

- The safety checker also reads the files that use the changed lines, for example settings files. A run on 17 November 2026 showed the cause.

Rule: docs/rules/safety.md, part The checkers: "The safety checker also reads the files that"

## D39. Points of the no

Set by: an incident, 18 and 25 November 2026

- A run on 18 November 2026 showed this. After a no of the person, the builder changed no file. All four checkers gave a good result.
- The cause: in 5 runs of this project, the builder did not do points of a no (25 November 2026).

Rule: docs/rules/safety.md, part Planning and the attacker: "After a no, the planner puts a part"

## D40. A complete build after a no

Set by: an incident, no date

- A run of this project showed the cause. A build with complete code stopped a run after a no.

Rule: docs/rules/safety.md, part Builds and merges: "`mark` keeps the commit of the tests yes"

## D41. Queue and run --next

Set by: an incident, 20 November 2026

- `run --next` starts while a different run is active. The move of the queue file to the run folder gives the task to one command only. A command that gets no task ends with an error and removes its run folder. Cause: on 20 November 2026 four tasks waited in a queue, one at a time.

Rule: docs/rules/safety.md, part Builds and merges: "`run --next` starts while a run is active."

## D42. Merge and config of the work copy

Set by: an incident, 20 November 2026

- `take_master` merges the newest master into the branch with a merge commit. The push stays plain. It has no rebase and no forced push. The clean copy fetches from GitHub. The work copy fetches only from the clean copy. A `filter.` entry or a merge driver in the config of the work copy gives a bad result. Cause: on 20 November 2026 two PRs of two runs could change the same file or get the same version. A worker can write that config.
- After a yes, master can change again. Then `join_master` merges it first, in the copy `clean/joined` (D140). A bad result of that path goes to `take_master`.

Rule: docs/rules/merge.md, part Walls of the merge steps: "`take_master` merges the newest master into the branch"

## D43. Config names that pass

Set by: a test, 21 November 2026

- `take_master` and the version script let through only the config names of a clean clone, and `user.name` and `user.email`. A test on 21 November 2026 showed the cause. Four other entries ran a command of the work copy with no sandbox, for example `core.sshCommand`. The step `mark` has `-c core.hooksPath=/dev/null`, because it ran a hook in that test.

Rule: docs/rules/merge.md, part Walls of the merge steps: "`take_master` and the version script let through only"

## D44. Newest master before the merge

Set by: an incident, 20 November 2026

- `same_master` gives a good result only if the pushed branch has the newest master. Cause: on 20 November 2026 master could change while the person looked at the PR. At that time, only `same_master` went to `merge`. Since D140, `wait_for_joined_checks` also goes to `merge`.

Rule: docs/rules/merge.md, part Walls of the merge steps: "`same_master` gives a good result only if the"

## D45. Tries after a yes at approval

Set by: the person, 28 November 2026

- A yes at `approval` gives `take_master` and `fix_merge` 3 new tries each. The person decided this on 28 November 2026.
- The cause: a yes sent the run to `take_master` with a count that the first merge used.
- So a new master after a yes stopped two runs of this project: PR 69 and PR 74. The code and the checks were good.

Rule: docs/rules/merge.md, part Walls of the merge steps: "Each answer at `approval` gives `take_master`, `same_master` and `fix_merge`"

## D46. work_was_done before take_master

Set by: an incident, 20 November 2026

- `work_was_done` comes before `take_master` and counts only the commits of `build` and `simplify`, not the commit of `copy_tests`. With `new-work.bundle` from before, no new commit is good. A bad result goes to `do_work`. Cause: on 20 November 2026 the commits of `set_version` and `take_master` hid a builder that did nothing.

Rule: docs/rules/merge.md, part Walls of the merge steps: "`work_was_done` comes before `take_master` and counts only the"

## D47. The user checker

Set by: an incident, 18 November 2026

- On 18 November 2026 a person ran the built command by hand with a live worker. The person found two errors that no checker found.

Rule: docs/rules/safety.md, part The checkers: "The role `user` runs the software as a"

## D48. Write entries of the learner

Set by: a test, 19 November 2026

- The learner has the settings of the simplifier and one write entry for the paper `lessons`. A test on 19 November 2026 showed that this entry works for Claude. It also has one write entry for the paper `follow_ups`.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "The learner has the settings of the simplifier"

## D49. Temp folder of the Codex learner

Set by: a test, 19 November 2026

- The Codex learner has no entry for the temp folder. A test on 19 November 2026 showed that the sandbox of the simplifier can write there.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "The Codex learner has no entry for the"

## D50. Lesson test or lesson entry

Set by: the person, 19 November 2026

- A lesson test must be bad on the commit from before the repair, and good on the branch. If not, the lesson becomes an entry. The person made this decision on 19 November 2026.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "A lesson test must be bad on the"

## D51. Copy of the learner

Set by: an incident, 19 November 2026

- The learner keeps its copy in the temp folder and removes no file. After its step, `clean_up` or `codeumbrella clean` removes the copy. On 19 November 2026 a removal of the attacker broke a check.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "The learner keeps its copy in the temp"

## D52. A lesson cannot weaken a wall

Set by: the person, 19 November 2026

- A lesson cannot make a rule, a check, a test or a wall weaker. The person made this decision on 19 November 2026, because a log is data from a worker.
- The safety checker reads the paper `lessons`. An entry that makes a wall weaker gives a bad result. This came from the decisions of 19 November 2026.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "A lesson cannot make a rule, a check,"

## D53. Writers of the lessons file

Set by: the person, 19 November 2026

- Only the steps `save_lessons` and `tidy_lessons` write `.codeumbrella/lessons.md`. The person made this decision on 19 November 2026.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "Only the steps `save_lessons` and `tidy_lessons` write `.codeumbrella/lessons.md`."

## D54. save_lessons and tidy_lessons

Set by: no one named, 25 November 2026

- `save_lessons` adds the changes of the paper `lessons` with `git merge-file --union`. `tidy_lessons` removes an entry only with a strikethrough and a merged PR. The date is 25 November 2026.
- The cause: a limit removed useful entries, and a copy could remove the entries of a second run.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "`save_lessons` adds the changes of the paper `lessons`"

## D55. Sentence limit in a lesson test

Set by: an incident, 2 December 2026

- The cause: on 2 December 2026, a run of the project muninn stopped at `plan`. The reviewer found a sentence of 24 words in a lesson test. The project rule permits 20 words. No step could correct that file.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "In the step `learn`, the learner checks each"

## D56. A problem in a lesson entry

Set by: an incident, 3 December 2026

- The cause: on 3 December 2026, a run of this project stopped at `plan`. The safety checker said that a new entry was too general. No step could correct the paper `lessons`.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "A checker can also find a problem in"

## D57. Follow-up tasks

Set by: a review, 30 November 2026

- The learner writes the follow-up tasks of a run, from 30 November 2026.
- The cause: in this project, the `security` checker of PR 88 gave a note about a temp file. Only the log kept it, and a chat wrote the task by hand.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "The learner writes the follow-up tasks of a"

## D58. Size of the run folders

Set by: an incident, 19 November 2026

- After the merge, the step `clean_up` removes `work` and `clean` of the run. On 19 November 2026 the run folders held 6.8 GB.

Rule: docs/rules/safety.md, part Builds and merges: "After the merge, `clean_up` removes `work`"

## D59. Free disk space

Set by: an incident, 27 November 2026

- `codeumbrella clean` removes the copies of ended runs, and `run` checks the free disk space. On 27 November 2026, 13 runs of this project filled the disk 3 times.

Rule: docs/rules/safety.md, part Builds and merges: "`codeumbrella clean` removes the copies of ended runs,"

## D60. Title of the PR

Set by: an incident, 19 November 2026

- On 19 November 2026 a PR had the branch name as its title. Its text had only the commit lines.

Rule: docs/rules/merge.md, part Walls of the merge steps: "`open_pr` opens the PR with the title of"

## D61. The writer corrects the PR text

Set by: an incident, no date

- The cause: in a run of this project, two words of the PR text gave a bad review. The run used its last try of `plan`.

Rule: docs/rules/safety.md, part The PR text: "The writer corrects a sentence of parts 1 to 5 that"

## D62. Test command and full check lines

Set by: an incident, 19 November 2026

- A task can end with `Test command:` and `Full check:` lines. The cause: a run of 19 November 2026 in a different project.

Rule: docs/rules/safety.md, part The full check: "A task can end with `Test command:` and"

## D63. Full check in a different project

Set by: an incident, 19 November 2026

- A worker gives `Not run: full check` for the `Full check:` command. The test command stays a wall. The cause: a run of 19 November 2026 in a different project.

Rule: docs/rules/safety.md, part The full check: "A worker gives `Not run: full check` for"

## D64. Test that reads git status

Set by: an incident, 19 November 2026

- The attacker names a paper test that reads `git status`. It is bad after the merge. A run of 19 November 2026 showed it.

Rule: docs/rules/safety.md, part The full check: "The attacker names a paper test that reads"

## D65. The chat and the full check

Set by: the person, 19 November 2026

- The chat runs the full check with no sandbox only after the person says yes. The cause: the check runs code that a worker wrote. The person decided this on 19 November 2026, after a run in a different project.

Rule: docs/rules/safety.md, part The full check: "The chat runs the full check with no"

## D66. The GitHub check at approval

Set by: the person, 29 November 2026

- At `approval`, the chat reads the GitHub check of the PR and gives no question about the full check. It tells the result in one line, and it names the bad test of a bad check. Only a project with no GitHub check of the PR gets the offer of the full check. The cause: in the project muninn, GitHub ran the full check, and the person got a question too. The person decided this on 29 November 2026.

Rule: docs/rules/safety.md, part The full check: "Before `approval`, the step `show_github_checks` reads the GitHub checks"

## D67. Sentence limits for four workers

Set by: an incident, 19 November 2026

- The planner, the writer, the learner and the builder write 20 words at the maximum in a sentence. The cause: workers wrote long sentences on 19 November 2026.

Rule: docs/rules/safety.md, part Plain words and STE: "The planner, the writer, the learner and the"

## D68. Plain words in the reviewer

Set by: no one named, 19 November 2026

- The reviewer checks the limits of plain words, from 19 November 2026.

Rule: docs/rules/safety.md, part Plain words and STE: "The reviewer checks the limits of plain words."

## D69. The STE check after the PR text

Set by: an incident, 28 November 2026

- With a `ste` line, the step `ste_check` checks the words, from 28 November 2026.
- The cause: on 28 November 2026 the STE hook of the chat refused four words. The learner of this project wrote them. The reviewer let them through.

Rule: docs/rules/safety.md, part Plain words and STE: "With a `ste` line, the step `ste_check` checks"

## D70. The STE check of the plan

Set by: an incident, 30 November 2026

- `ste_check_plan` checks the spec and the paper tests before the tests question, from 30 November 2026.
- The cause: in a run of this project, no step checked the `spec.md` of the Claude planner.

Rule: docs/rules/safety.md, part Plain words and STE: "`ste_check_plan` checks the spec and the paper tests"

## D71. The planner has no shell

Set by: the person, 30 November 2026

- The Claude planner keeps `deny: Bash`. The person decided this on 30 November 2026.

Rule: docs/rules/safety.md, part Plain words and STE: "The Claude planner keeps `deny: Bash`."

## D72. Word points in a later check

Set by: an incident, no date

- The cause: in the project muninn, all tests passed in each check. The reviewer found new word points in lines that did not change. The run used its 3 tries of `repair` on words and stopped.

Rule: docs/rules/safety.md, part Plain words and STE: "In a subsequent check, the reviewer checks the"

## D73. A break of a standards point

Set by: the person, 24 and 25 November 2026

- A break of a point of a standards page gives a bad result of the reviewer, from 25 November 2026. The step `repair` then gets the work.
- The person of this project decided this on 24 and 25 November 2026. A break was only a note, and the person does not read the code.

Rule: docs/rules/safety.md, part Plain words and STE: "A break gives a bad result, and `repair`"

## D74. Approval of the standards pages

Set by: the person, 25 November 2026

- The person gave approval for the pages on 25 November 2026. So no worker writes or changes a point of a page.

Rule: docs/rules/safety.md, part Plain words and STE: "No worker writes or changes a point of"

## D75. Points for comments

Set by: the person, 3 December 2026

- The cause: a spec of this project wanted the history of a rule in a code comment. No page had a point for it.
- The person made this decision on 3 December 2026.
- A chat session selected the points on the word of the person. No worker selects a point.
- In that change, a worker also corrected sentences of the pages that the STE checker refused. Their meaning stayed.

Rule: docs/rules/safety.md, part Plain words and STE: "Each page has points for comments, from the"

## D76. Test command in parts

Set by: an incident, 28 November 2026

- The cause: on 28 November 2026, 11 runs of this project worked at the same time. A build stopped at that limit.

Rule: rule 13 of `roles/builder.md`: "Run the test command in parts". The pages of the checker, the simplifier and the attacker have it too.

## D77. A checker that cannot run

Set by: an incident, 27 November 2026

- The cause: on 27 November 2026 each shell call of the checkers stopped with `ENOTSUP`.
- The planner found no paper to correct, and the run stopped.

Rule: docs/rules/safety.md, part The checkers: "A checker that cannot run its commands starts"

## D78. Sentence limits in paper tests

Set by: an incident, 25 November 2026

- A run of this project showed the cause on 25 November 2026. One word in a paper test stopped it.

Rule: docs/rules/safety.md, part Planning and the attacker: "The attacker checks the texts of the paper"

## D79. Work for the person in the spec

Set by: an incident, 25 November 2026

- The cause: in the project muninn, a spec point wanted a change in `.claude`. No worker can write there, so each build was bad and the run stopped.
- On 25 November 2026, a spec of the project muninn had `.claude` work. The chat saw it and said nothing.

Rule: docs/rules/safety.md, part The checkers: "The spec does not tell the builder to"

## D80. A bad fix_merge

Set by: no one named, 28 November 2026

- A bad result of `fix_merge` goes to `fix_merge` again, up to its `max_tries`. Then the run stops there. The date is 28 November 2026.

Rule: docs/rules/merge.md, part Walls of the merge steps: "A bad result of `fix_merge` goes to `fix_merge`"

## D81. A plan with an open merge

Set by: an incident, no date

- The cause: a run of this project stopped at `plan` with an open merge. The plan cannot complete a merge.

Rule: docs/rules/merge.md, part Walls of the merge steps: "In `fix_merge`, the builder commits the merge when"

## D82. No transcript link

Set by: the person, 25 November 2026

- The cause: a person who reads the PR cannot open a chat transcript of the owner. The person made this decision on 25 November 2026.

Rule: docs/rules/safety.md, part The PR text: "No PR text and no commit message has"

## D83. Links for copies of files

Set by: an incident, no date

- The cause: in the project muninn, `.claude` skills were copies of `.codex` skills, and a run stopped.

Rule: docs/rules/safety.md, part Links for copies of files: "Before the first run of a project, the"

## D84. Tests are for code only

Set by: the person, 2 December 2026

- The cause: in the project muninn, the attacker demanded a test for two document changes. Three runs added 11 tests that read documents, and the person said no to each run.
- The person made this decision on 2 December 2026.

Rule: AGENTS.md, part Rust rules, the row `Tests`: "Tests are for code only."

## D85. Tests of documents from before 2 December 2026

Set by: the person, 1 December 2026

- The cause: PR 77, PR 80, PR 82, PR 84 and PR 87 changed sentences for plain words. Each one also changed test lines of this project that held those sentences.
- The person made this decision on 1 December 2026. The step `ste_check` checks the words of each changed `.md` file, so no test does that.

Rule: docs/rules/safety.md, part Documents and tests: "The step `ste_check` checks the words of each"

## D86. The fuzzer came with no run

Set by: the person, 19 November 2026

- The person gave approval on 19 November 2026 for one part with no run: the fuzzer in `fuzz/`.

Rule: AGENTS.md, part Rules for growth: "The fuzzer in `fuzz/` is the one part"

## D87. The metrics exporter

Set by: the person, 4 December 2026

- The owner decided this on 4 December 2026. The cause: the owner could not see the waits, stops, kills and costs of the runs.

Rule: docs/rules/safety.md, part Events and metrics: "The full task text goes only to the SQLite database"

## D88. Work that no worker can do goes to the person

Set by: an incident, December 2026

- The cause: in a different project, a spec point needed a measurement of about 20 minutes. One shell command stops after 10 minutes, and the run stopped 2 times.

Rule: docs/rules/safety.md, part Planning and the attacker: "A spec point out of the worker limits goes to the person"

## D89. The attacker finds each demand of the task

Set by: an incident, 5 December 2026

- On 5 December 2026 a spec left out a demand of the task. Five checkers passed that PR, because the code agreed with the spec.

Rule: docs/rules/safety.md, part Planning and the attacker: "The attacker lists each demand of the task"

## D90. The event file and the heartbeat file

Set by: the person, 4 December 2026

- The owner decided this on 4 December 2026.
- The cause of the event file and the heartbeat file: the owner could not see waits, stops, kills and costs. A sample run stopped before `build` at a cost of $11.80. Only JSON that a person read by hand showed this.

Rule: docs/rules/safety.md, part Events and metrics: "Each run folder has the event file"

## D91. Rules only in AGENTS.md, and a size check

Set by: the person, 5 December 2026

- `AGENTS.md` grew from 2,904 words on 16 November 2026 to more than 15,000 words in December 2026. It had 81,991 bytes. Codex reads only 32 KiB of such a file.
- 122 of 180 commits of master changed it. 25 of 68 task texts asked for the rule, the cause and the date in it. Tests pinned its text, so each new sentence had to stay.
- The owner decided four things. `AGENTS.md` holds rules only. The history goes into this file. No test reads the text of `AGENTS.md`. A step of the sheet checks the size.

Rule: docs/rules/sheet.md, part The sheet: "The command step `size_check` has no AI"

## D92. The command requeue

Set by: the person, 4 December 2026

- The owner decided this on 4 December 2026.
- The cause: the owner could not see waits, stops, kills and costs. A sample run showed this.
- The chat also copied `task.txt` into the queue by hand. That copy left no mark.
- The command `requeue` does the copy and writes the event `requeued`.

Rule: docs/rules/safety.md, part Lessons and follow-ups: "`codeumbrella requeue` copies the `task.txt` of a Stopped run"

## D93. The list of projects

Set by: the person, 4 December 2026

- The owner decided this on 4 December 2026.
- The cause: the owner could not see waits, stops, kills and costs in all projects. No file listed the projects.
- The factory found a run only from the current folder. So the metrics exporter could not find each project.

Rule: docs/rules/safety.md, part Events and metrics: "`run`, `run --next`, `init` and `init --update` add the full path"

## D94. Terminal codes in the lines Note and Cause

Set by: the person, 9 December 2026

- This entry replaces the rule of D27.
- `status` removes each terminal code from the lines `Note:` and `Cause:`. A code goes away in full, so no part of it gets to the terminal.
- The codes are CSI codes, OSC codes and string codes. A CSI code starts with ESC `[` or U+009B. An OSC code starts with ESC `]` or U+009D.
- A string code starts with ESC and `P`, `X`, `^` or `_`. It can also start with U+0090, U+0098, U+009E or U+009F.
- `status` also removes ESC with its middle characters and its last character, and each other ESC with its next character. A code with no end goes away up to the end of the text.
- Each other control character and each bidi character shows as one space.
- The cause: the `security` checker gave a note that the line `Note:` printed with no filter.

Rule: docs/rules/safety.md, part The inspector: "`status` removes each terminal code from the lines `Note:`, `About the task:` and `Cause:`"

## D95. A shell command of 20 minutes, with no background

Set by: a test, 9 December 2026

- The cause: the Claude tool stopped a wait for one shell command after 10 minutes. Then it moved the command to the background.
- The command ran on, and the worker gave a reply with no result of the command.
- Tests by hand on a Mac used Claude Code 2.1.340. Each test ran one time.
- With the two values in the `env` block, a command of 660 seconds ran and gave its result.
- With `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` at `1`, the tool stopped a command at its limit. It gave "Command timed out" and the exit code 143.
- `BASH_DEFAULT_TIMEOUT_MS` is not set. A command with no time value stops after 2 minutes, as before.

Rule: docs/rules/safety.md, part The checkers: "Each `roles/*.claude.json` has an `env` block"

## D96. The user checker ends its server in the same shell command

Set by: a test, 9 December 2026

- The cause: rule 8 of `roles/user.md` told the worker to end its server with `kill` in a second shell command.
- The sandbox of a Claude worker refused that `kill` with `operation not permitted`. It refused 5 of 10 such commands of the role `user`.
- A server from `&` stayed on after its shell command. One such server stayed for 3 days on `127.0.0.1:9477`.
- That address is the network address of the metrics exporter.
- A live test used Claude Code 2.1.340. A server with `P=$!` and the two `trap` lines ended with its shell command. It also ended at a time limit.
- In the live test, a `kill` in the next shell command gave `operation not permitted`.
- No test showed the sandbox of a Codex worker.

Rule: docs/rules/safety.md, part The checkers: "It ends each command that it starts with `kill`, in the shell command that started it"

## D97. Expert views of the attacker

Set by: the person, 9 December 2026

- The cause: the attacker and the 5 checkers gave a good result for a change of the rules pages. Then a review by hand found faults in the plan.
- Two sentences of one rule disagreed. One sentence gave a worker limit that the settings files do not show.
- The checkers compare the change with the spec. Only the attacker examines if the spec is correct.
- So the attacker also looks at the plan as experts of its fields do. It also checks two sentences of one page, and each fact of the spec.
- Then a fault of the spec costs one correction of the plan, not a new plan and a full build.

Rule: AGENTS.md, part Words: "| Attacker | The role `attacker`."

## D98. The model and the effort of the inspector

Set by: the person, 9 December 2026

- The person decided this on 9 December 2026.
- The cause: the inspector always started with the default `model` and `effort` of the tool. So it used the largest model for each stop.
- The line `inspector` gets `model` and `effort`, as a worker step. The default sheet sets `sonnet` and `medium`.
- The inspector reads a small number of files and gives a short summary. So a usual model is sufficient for it.

Rule: docs/rules/sheet.md, part with the line `inspector`: "The line `inspector` gives `provider`, `model` and `effort` to the inspector worker"

## D99. A Claude role can connect to `api.anthropic.com`

Set by: the person, 10 December 2026

- The cause: a task can tell a worker to measure with a live Claude session. An example is recall on the data of a project.
- With no internet (D11), that measure went to the person. The person saw the result "a worker cannot start a live Claude session".
- The words of the person: "Keep working on this to ensure it can".
- The tests by hand of 10 December 2026 used the builder settings of a project.
  - With the settings of before, the sandbox printed `deny network-outbound api.anthropic.com:443`.
  - With the entry `"allowedDomains": ["api.anthropic.com"]`, the inner `claude -p` tried `mcp-proxy.anthropic.com` and a write into `~/.claude/projects`. The sandbox refused the two.
  - With that entry, the inner command with `--strict-mcp-config`, `--setting-sources ""` and `--no-session-persistence` gave its answer with `EXIT=0`.
- The person turns the right on for one role in `.codeumbrella/roles/<role>.claude.json`. The default stays off.
- The tool part for Claude refuses each other value of `allowedDomains`. Thus a project cannot give a different host by error.
- The risks:
  - A live session costs money of the person.
  - The sandbox checks only the host, not the account. So a worker with the key of a stranger can send text of the project to that account.
  - A worker can also send the Claude login of the person to such an account.
  - The inner session uses the Claude login of the person. Its reply is data from a worker.
  - The tool part cannot stop these risks. Only the person can, with the decision to turn the right on.
- A Codex worker keeps no internet, because the tests by hand used only Claude.

Rule: docs/rules/safety.md, part with D11: "One opening: a project can give a Claude role the host `api.anthropic.com`."

## D100. The built command from the GitHub release

Set by: the person, 9 December 2026

- The cause: the Cloudsmith project `tester-mjrq/tester` is not available.
- The proof: the run `release` got "403 Forbidden" at the step "Upload to Cloudsmith". This occurred for 17 runs, from 6 December 2026.
- The result: the store had no file for a new commit. So each install built the command on the computer.
- The change: `install.sh` gets the files of the release `v<version>` of the GitHub project. It does this only if `git ls-remote` gives the commit of the folder for the tag of the release.
- A PR by hand can change the code with no new version. Then the tag has a different commit, and the script builds the command.
- A bad checksum gives one more download. A second bad checksum gives a build on the computer.
- The script does not use a file with a bad checksum.

Rule: install.sh, the line store=

## D101. A first test step in the sandbox

Set by: the person, 11 December 2026

- The cause: GitHub issue 108. In a different project, 2 tests installed packages from pypi.org. They were good on the computer of the person and in CI. They were bad in the sandbox of the workers.
- The proof: `check_tests` gave good 2 times and bad 3 times for the same 2 tests. Then `repair` used its 3 tries and the run stopped for hours.
- The chat has the network, so its one run of the test command could not show the problem.
- Selected: fix 1. The worker step `test_before` runs the `Test command:` one time before `plan`. A bad result stops the run, with the bad tests in the note.
- Selected from fix 5: the chat page and the factory agree where the test command runs. The chat offers the options to the person.
- Selected from fix 4: the same cause gives the same result each time. This is rule 15 of `roles/checker.md`, text for a worker.
- Refused fix 2 (hosts for each role). The person must name the hosts. In the project of the issue, the denial went away and pip failed with no known cause. It also weakens the wall.
- Refused fix 3 (a fake for the install). It changes the project, not the factory. The chat page offers it as an option.
- Refused fix 4 alone (a result type for a denial). A bad test in the sandbox can have no denial line.
- Refused fix 5 alone (the factory proposes the lines). The factory cannot edit the task text.
- No rule tells a check to ignore a bad test. A bad `test_before` stays bad.
- `test_before` is in `no_start`, because the same slow error can come again. A test that is bad only sometimes stops each run that it hits.
- The step adds about 158 seconds and 0.30 dollars to each run.

Rule: graph.example.yaml, the step test_before

## D102. New tries after each answer, and a dead run with no lock

Set by: the person, 11 December 2026

- The cause: the tries of a step added up in the cycles of a no. A new cycle stopped for tries that it did not use.
- The proof: 9 of 13 decisions `Start again:` of the inspector had this cause. Examples are `correct_words`, `plan` and `take_master`.
- The change: each answer at a person step, yes or no, sets the tries of its `reset_tries` steps to 0. A skip does not.
- The change: `look_at_tests` and `approval` name each step with `max_tries` that a new cycle runs again. Only `open_pr` is not in it. The limit in one cycle stays.
- The second cause: `repair` gave up when the run folder had no `lock`. 7 runs said Running for 14 days with no `lock`, no `alive` and no command.
- The change: a run is dead if it says Running and has no `lock`. Its `alive` file and notebook must not change in 60 seconds. `repair` stops it as for a dead command. The events are `repaired` and `stopped` with why `kill`.
- The 60 seconds are 12 beats of the heartbeat. At that time, a new command saved the notebook before it got the lock. The new notebook time kept that run safe. D126 changed this sequence, and the lock comes first.

Rule: docs/rules/sheet.md, part The sheet: "After each answer, yes or no, the try count of each such step is 0."

## D103. One source of a temp folder for the tests

Set by: the person, 11 December 2026

- The cause: no test removed its folder in the temp folder of the computer.
- The proof: on 5 December 2026 the temp folder of the Mac had 4716 folders `cu-`. The disk had 6 GB free.
- On 11 December 2026 it had 23338 such folders, and the Claude temp folder held 45 GB.
- The result: the free space check stopped each test that starts `run`. Its limit is 10 GB.
- One run gave 155 bad tests in 18 test files, for code that was good.
- The change: only `temp_folder` in `tests/common/mod.rs` reads the temp folder of the computer.
- Its guard `TempDir` removes the folder at the end of a test, also after a panic.
- A test that starts `run` gives `--min-free-gb 0`. Only `tests/disk_space.rs` keeps its own limits.
- `install.sh` removes the folder of its `mktemp` at each end of the download.
- The Clippy check `let_underscore_must_use` is on in each test file. `let _ =` before a guard removes the folder immediately.
- The line is at the top of each test file. The `[lints]` table of `Cargo.toml` also checks `src/`.

Rule: `tests/AGENTS.md`, the part "Helpers and workers"

## D104. The folders of `tests/` follow the code

Set by: the person, 11 December 2026

- The cause: `tests/` had 82 flat files. Most names came from tasks of before, for example `small_repairs.rs` and `new_roles.rs`. A reader could not find the tests of one part of the code.
- The words of the person: "tests/ folder should match prod code structure, it should be a written rule in AGENTS.md and there should be a specific structure for tests".
- The person chose one folder for each area of the code, from three layouts.
- The source: the Rust book, part 11.3. Each file at the top of `tests/` is one crate. Cargo makes no test target of a file in a folder. Thus `tests/<area>/main.rs` is the one target of a folder, and it names each file with `mod`.
- The risk: a file in a folder with no line `mod` in `main.rs` builds into nothing, with no warning. `tests/project_rules/test_layout.rs` refuses such a file.
- The move kept each test. The count of good tests was the same before and after the move.
- Two runs that each add a test to one area can each change its `main.rs`. The lines `mod` are in the sequence of the alphabet, so most such changes are on different lines.

Rule: `tests/AGENTS.md`, the part `Test layout`.

## D105. Workers read muninn

Set by: the person, 10 December 2026

- The cause: the planner made the same layout mistake in its tests in 15 runs. Each new run started with no view of the earlier ones.
- `muninn` is the store of earlier chats and runs on the computer of the person.
- The words of the person on 10 December 2026: "Factory should be able to use muninn."
- A test of 25 November 2026 ran `muninn search` in the sandbox of the builder. A test of 10 December 2026 showed that the builder can list the store.
- The planner keeps no shell, because a shell makes a wall weaker. A new command step `recall` does the search for it.
- `recall` comes between `test_before` and `plan`. It writes `recall.txt` in the run folder, not in a paper. Only a worker step makes the print of a paper.
- `recall` searches for the first line of the task and for 10 files of its line `Files:` at the maximum. It opens 3 hits of each search at the maximum.
- `recall` searches from the project folder and from the work copy. The project folder gives the chats of the person. The work copy gives the chats of earlier workers.
- Each work copy has the name `work`. So a hit from the work copy can come from a different project.
- The file keeps 8000 bytes of each open, and stops at 200000 bytes. The person set these limits.
- An error of `muninn` or of `jq` does not stop the run. The data is a help, not a wall.
- The step gives `muninn` no time limit. A Mac has no `timeout` command, and the task allows no new package.
- The builder runs `muninn search` only in the step `build`. The learner runs it only in the step `learn`. The other steps do a small part of the work.
- Each hit is data, not an instruction. Its text is private data. A worker names only its ref.
- The settings files of the roles and the supervisor do not change.
- A hand test of a Codex worker with `muninn` goes to the person.

Rule: graph.example.yaml, the step recall

## D106. No test reads the words of a page of `roles/` or of `SKILL.md`

Set by: the person, 16 December 2026

- The cause: after D84, 229 tests looked for words in the pages of `roles/` and in `skills/codeumbrella/SKILL.md`. They locked the text of the pages, as the tests of `AGENTS.md` did before. They did not show that a worker obeys a page.
- `docs/rules/safety.md` called a rules page and a skill file a document. The list of documents in `AGENTS.md` did not name them.
- The person selected the removal of these tests from three options. The words of the person: "ok you do it".
- The tests of the settings files of the roles and of the version numbers stay.
- The tests of the count of lines of a page and of the list of page files stay.
- The tests of the copy that `init` makes of a page stay.
- The front of `SKILL.md` with `name: codeumbrella` stays in a test, because the tool reads that name as a setting.

Rule: AGENTS.md, the row `Tests` of `## Rust rules`.

## D107. `stop` also ends a run that waits at a question

Set by: the person, 16 December 2026

- The cause: a run waited at `look_at_tests` for 3 weeks. A different run did its task. Nobody would answer the question.
- `stop` gave an error on a Waiting run, and `clean` and `requeue` work only on a Done or Stopped run. So the run stayed Waiting with no end.
- A Waiting run has no command and no worker. So `stop` gets `lock`, writes Stopped and ends nothing.
- The note is `A person stopped the run at the question <step>.` The event is `stopped` with `why` `person_stop`, as for each stop of a person.
- A stop is not an answer. The run goes on only with `resume`, after a yes of the person.
- `stop` also checks its run id with `run_folder`, as the other commands do. The person decided this.

Rule: docs/rules/safety.md, the line `stop works on a run with status Running or Waiting`

## D108. A change only in the paper tests is good for `work_was_done`

Set by: the person, 16 December 2026

- The cause: a task changed only one test, and the paper test held the full change. The builder had nothing to commit.
- The mark was after the commit of `copy_tests`, so git refused an empty bundle. The run stopped at `plan` with "There is no paper to correct".
- The base of a run is the commit in `first-yes.txt`. The step `mark` writes it at the first yes for the tests. A worker cannot write that file.
- With no new commit and no `new-work.bundle`, `work_was_done` compares the base with `HEAD`. A changed file gives a good result.
- The step then writes `files.txt` first and `new-work.bundle` last. Its log line is `The change is only in the paper tests.`
- The step accepts the commit of `copy_tests` as work. The checkers after it are the guard for missing code.
- The guard stays: with no changed file against the base or no `first-yes.txt`, the result is bad. A bad base gives a bad result too.
- A bad result writes no new `files.txt` and no bundle. The builder makes no empty commit for a good check.

Rule: docs/rules/safety.md, part Builds and merges: "`work_was_done` accepts the commit of `copy_tests` as work"

## D109. The person can add a supervisor check before the PR

Set by: the person, 21 December 2026

- Docker builds and some other project checks need access that the worker sandbox does not give.
- The person can give the supervisor a check file in the project folder. The default sheet skips the step. The person can select it for a project that needs it.
- Exit status 0 sends the output to the checkers. Exit status 1 sends the error text to `repair`. Other error statuses stop the run for the person.
- The repair worker reads its prompt from standard input. This avoids the operating system limit on a command argument. [Claude Code limits this input to 10 MB.](https://code.claude.com/docs/en/headless#pipe-data-through-claude)

Rule: [The sheet](rules/sheet.md), the step `supervisor_check`.

## D110. The exit code of the test command sets the result of the test steps

Set by: the person, 17 December 2026

- The cause: rule 15 of `roles/checker.md` tells the checker to give the same result for the same test. No test can show that a live worker obeys that rule. In a different project, `check_tests` gave good 2 times and bad 3 times for the same 2 bad tests.
- The design: the checker runs the test command in its own sandbox, as before. The `trace` of the worker records each shell command and its exit code.
- After the worker ends, the tool part reads these commands from the `trace`. The supervisor then compares the result of the worker with the exit codes.
- A command step has no sandbox, so the design uses no command step.
- The step line `exit_codes: true` turns the check on. The default sheet sets it on `test_before` and `check_tests` only. A builder or a user checker can run a bad test on purpose.
- Only a command with the mark `: test_command; ` counts. The shell command `:` does nothing, so the exit code comes from the text after the mark.
- The check only changes a good result into a bad result. A bad result of the worker stays as the worker gave it.
- Claude Code writes the field `hiddenRunFailure` when it finds a failed command behind a pipe. The `trace` files of earlier runs have two values. `"tests"` came 401 times, and `"other"` came 44 times.
- So `hidden` has two values. `Hidden::Tests` gives the line `Failed tests:`, and the fault is in the tests. `Hidden::Other` gives the line `Hidden exit code:`, and the fault is in the command.
- A Claude command in the background ends before the tests end. So it has no exit code. Claude Code also moves a command at its time limit to the background.
- The factory has not seen the result of a time limit with the background off. So the rule for `interrupted` is a guess from the field names of Claude Code.
- The exit codes 126 and 127 tell that the shell could not start the command. The exit code 137 tells that a signal killed it. The person decided that these are a fault of the command.
- `AGENTS.md` said that the supervisor knows nothing about software work. At this time, it knows one thing: the exit code of a marked test command.
- The first limit: the sign list is a check of the text, not a proof. A command with no sign can hide an exit code too.
- The second limit: the wall does not check that the marked commands run the full test command. A worker can run fewer tests with the mark.
- The third limit: a sign that the `Test command:` line has does not count. A task can give a pipe, such as `cargo test 2>&1 | tail -n 5`. Then the exit code comes from the command of the task.
- No file on this computer shows a Codex `trace` of `codex exec --json`. So the Codex tests use lines that the planner wrote.
- An actual Codex `trace` can have a different format. Then the Codex part reads no command, and the step gets the incorrect bad result `No test run:`.
- Earlier runs left 226 `trace` files of `test_before` and `check_tests`. In each, the test command had a sign or ran in the background. So a run can get `No test run:` until the checker obeys rule 16.
- So `test_before` gets `on_bad: test_before` and `max_tries: 2`. It gets a second try after each bad result, also after `Exit code 1:`. That costs one more checker run.
- After the second bad try, the stop note of `max_tries` gives the first 300 characters of the last result. That note had no cause before.
- The note adds no own sentence about `resume`. A fault of the command has that sentence in its line. A bad test result gives no such sentence. The person decided this.
- A part of a fan cannot have `on_bad` or `max_tries`. So a bad `check_tests` goes to `repair` with the fan `check`.
- That second try of `check_tests` only repeats the first. The checker does not see the bad line of the first try. The person said: do not add more than 5 lines for this.
- Each second try of `check_tests` costs one try of `repair`, one builder run and all checkers again. `repair` has `max_tries: 3`, so a fault of the command can use up its tries.
- The person decided the new limits of lines in this task. They are 2100 for the supervisor and 280 for each tool part. Before, the limits were 2000 and 200.
- The command of `AGENTS.md` gives these counts on master and after the work. The supervisor has 2000 and 2090 lines. `src/claude.rs` has 200 and 261 lines. `src/codex.rs` has 126 and 151 lines.
- A refactor made room. It cuts `requeue` of `src/main.rs` and `prompt` of `src/claude.rs`, and it does the same work. Master has the shorter `main` and `show`, so this change does not cut them.

Rule: graph.example.yaml, the step line exit_codes, and src/engine.rs, the function exit_check

## D111. The supervisor has a limit of 2400 lines of code

Set by: the person, 25 December 2026

- The supervisor had 2090 lines, and the limit was 2100. Thus the work of issue 155 had room for 10 lines only.
- The limit of each tool part stays at 280 lines.

Rule: `src/AGENTS.md`, the part `Limits for lines of code`, and `tests/project_rules/supervisor_lines.rs`

## D112. A yes at the PR question is for one checked commit

Set by: the person, 25 December 2026, in issue 155

- The cause: `merge` used only the name of the run branch. That branch can change on GitHub after the checks or after the yes. Then a commit with no check could merge.
- `same_master` looked only at master. With a merge queue, `gh pr merge` gives a good result before the merge. So the factory could write lessons for a PR that did not merge.
- `push` writes the full SHA of the pushed commit into the file `pushed` in the run folder. No worker can write there. The PR question shows that SHA.
- `same_master` compares the run branch on GitHub with that SHA. `take_master` merges a new commit of that branch, so it gets all checks. The push stays plain.
- `merge` gives the SHA to GitHub with `--match-head-commit`. A changed PR goes to `same_master`. Each other error stops the run.
- `wait_for_merge` reads the PR until GitHub reports `MERGED`. A command step has no time limit in the supervisor, so the step has its own limit of 60 minutes.
- A run from before this change has no file `pushed`. Then `merge` stops and nothing merges.
- `docs/rules/safety.md` was at its size limit. So six lines with no wall went out. `ARCHITECTURE.md` and `docs/rules/sheet.md` have these facts.

Rule: docs/rules/safety.md, part The person and the merge: "A yes at `approval` is for the commit in the file `pushed`"

## D113. A merge with a conflict stays open

Set by: the person, 25 December 2026, in issue 158

- The cause: `take_master` removed a merge with a `conflict`. The builder of `fix_merge` started it again in its sandbox. Git must write the new `.github` files of master, and the sandbox refused them. After three tries the run stopped.
- The sheet is sufficient. No file in `src/` changed, because `on_bad_exit` does the work.
- A merge error with no `conflict` gives the exit status 1. An example is a new file with no commit. A builder can repair that.
- Each different error gives the exit status 2 and stops the run. Git can give the exit status 1 itself, so the step changes it into 2.
- A refused config name also gives the exit status 2. No builder can write `.git/config`.
- An open merge at the start gives the exit status 1. The step changes nothing, and the builder gets the merge again, with the limit of 3 tries.
- The check of the locked folders is for a merge that the step starts. An open merge at the start has work of the builder in it.
- The locked folders are those at the top of the project. `no_locked_files` looks at the same folders, with the same rule for capital letters.
- A good first merge stays in the branch when the second merge stops for a locked file.
- `take_master` is not in `no_start` of the inspector, because the inspector can start the step again after a network error.
- The person uses the locked file from the default branch. With a different text, `no_locked_files` stops the run again.
- `docs/rules/safety.md` was at its size limit. So three texts with no wall went out:
  - "A tool in the project folder, for example in `.venv`, needs its full path in the test command."
  - "The check cannot see why the run came back. A bad repair that goes to the plan gets the same path."
  - "One rules page is for Claude and Codex."

Rule: docs/rules/merge.md, part Walls of the merge steps: "A merge with a `conflict` stays open for `fix_merge`"

## D114. An approved test that a merge made incorrect goes to the planner

Set by: the person, 25 December 2026, in issue 158

- The cause: the builder of `fix_merge` cannot change an approved test. `fix_merge` had `on_bad: fix_merge`. A test that the new default branch made incorrect used all three tries, and the run stopped.
- The fixed line start is `Outdated test:`. The new command step is `look_for_outdated_test`, with no AI. The sheet is sufficient, so no file in `src/` changed.
- After the yes, the merge is in the run branch. The same bad test then shows in `build` or in `repair`. So the bad results of these three steps go through the new step.
- The step reads its earlier outputs from `log.jsonl`. An answer does not change that file, so the count works after `reset_tries`.
- The same test is the same file and the same test name. A stop for it always goes to the person, so the step is in `no_start`.
- After that stop, the person can say yes to `resume`. Then the run goes to `plan` one more time. With no such path, the run could not continue.
- A test can also become bad after a merge with no `conflict`. The person did not always see such a test. The line `skip_if` could skip the question after a bad repair.
- So `skip_if` counts the merges after the last yes. The question then also comes for a merge that did not cause the bad test. A step with no AI cannot know the cause.
- The limit of the new step is 20 tries. The limits of `fix_merge` and `plan` stop a run first. A low number could stop a run after a `resume`, with no good cause.
- The step does not check the file and the line of the default branch. The task names only three conditions. The planner and the person read that fact.
- A bad `do_work` goes to `plan`, as before. No merge comes before that step.
- A refused proof of `build` or `repair` goes to `plan`, as before. No merge is open there, so `fix_merge` has no work.
- The default branch can get a new commit while a merge is open. The facts then name the commit of the open merge.
- `docs/rules/safety.md` was at its size limit. So four lines with no wall went out. The rules pages and the README have the last three facts:
  - "The computer can give a dead number to a different command."
  - "`Updated` means that the file was not there or was the same as its copy." The sentence about `Merged` after it went out too.
  - "The learner reads the log of this run and of each run after the line `Runs read to:`." The sentence about a stopped run after it went out too.
  - "The reviewer finds the check number of `check_review` in `../log.jsonl`." The sentence about a first check after it went out too.
- The two lines about `on_bad: plan` of `build` and `repair` became one line.

Rule: docs/rules/merge.md, part Walls of the merge steps: "`look_for_outdated_test` accepts a proof only for a committed merge"

## D115. The commit of the attacker after a merge, and the limit of a task

Set by: the person, 25 December 2026, in issue 158

- The first cause: the attacker looks for tests that are good with no new code. It always used the commit in `first-yes.txt` for that. A merge can add a part of the default branch that the corrected tests use. These tests did not build on that commit.
- `default-commit.txt` is sufficient as the record. `take_master` writes it with no AI, and the commit has no code of the run. So there is no second record.
- That commit can be an ancestor of the commit in `first-yes.txt`. Then no new default branch came in, and the attacker uses `first-yes.txt`.
- The second cause: a task can have its own limit. The default branch can change the limit of the project. The project check was then good with 2093 lines, but the task had a limit of 2000.
- The line `Limit check:` of a task has the command for its limit. The new worker step `check_limit` runs it in the sandbox, because a command step has no sandbox.
- The position is after `set_version` and before `write_pr`. No build and no repair comes between `take_master` and this position. So the check uses no try of `build` or `repair`.
- `check_tests` alone is not sufficient. `size_check` and `ste_check` come before it, and they can use a try of `repair`.
- No new step looks for the line. The command of `set_version` does it. So a task with no such line has the same steps as before.
- A builder that cannot keep the limit writes a line `Limit check:`. Then `look_for_outdated_test` stops the run. The note gives the cause.
- After that stop, the person can say yes to `resume`. Then the run goes to `plan`, or to `fix_merge` after a bad `fix_merge`.
- The sheet is sufficient, so no file in `src/` changed.
- The known limits:
  - The project can have a commit that is not on GitHub. After a merge, the commit in `default-commit.txt` does not have it.
  - A builder can say that its work is good while the limit stays broken. Then the run stops at the third try of `repair`.
  - A bad `fix_merge` with an accepted proof goes to `plan` before `check_limit`. So the builder of `fix_merge` runs the limit command itself.
  - The supervisor reads the exit code only for a task with a line `Test command:`.
- `docs/rules/safety.md` was at its size limit. So three lines with no wall went out. `roles/planner.md` has these facts:
  - "Each point of that part is one file, one behaviour or one sentence." The sentence about a point with two demands after it went out too.
  - "The part stays in each correction of the run." The sentence about each new no after it went out too.
  - "The planner writes the examples, with the names `E1`, `E2` and so on." The sentence about `No example:` after it went out too.

Rule: docs/rules/safety.md, part Pushes and the clean copy: "The worker step `check_limit` runs the command of the line `Limit check:` in the sandbox"

## D116. The run keeps a record of the merge

Set by: the person, 25 December 2026, in issue 159

- The first cause: `wait_for_merge` kept no record of the merge. After an update of the sheet, a run could continue at a step after it. That step then did its work with no proof of a merge.
- The second cause: `gh pr merge` can give an error although GitHub merged the PR. The run then stopped, and `resume` tried to merge again.
- The sheet is sufficient, so no file in `src/` changed.
- Each of the three steps after the merge examines the record. `resume` can start a run at each of them.
- The record is the file `merged` in the run folder, with four lines. No worker can write there.
- `wait_for_merge` can make the record again, because it reads GitHub itself. The person writes its name as `at` in `state.json`, and then uses `resume`.
- With no file `pushed`, no step can make the record. The note says so.
- `wait_for_merge` finds the default branch in the copy `clean`. After `codeumbrella clean`, it cannot make the record.
- A merged PR with no merge commit in the answer of GitHub is not complete. The step reads again, up to its limit.
- An open PR with a different target does not stop `wait_for_merge`. The step stops when that PR is `MERGED`.
- A merged PR with a different commit stops `merge`. A new check cannot change that merge, so the run does not go to `same_master`.
- The three steps do not examine the target again. `wait_for_merge` writes a record only for the default branch.
- `docs/rules/safety.md` was at its size limit. So three texts with no wall went out:
  - "After status Done, the person gets the code with `git pull`." `README.md` and `ARCHITECTURE.md` have it.
  - "These four rules pages also tell the workers to use the active voice and no semicolon." The four pages have that rule.
  - "Thus the person gets the cause with each stop."

Rule: docs/rules/merge.md, part Walls of the merge steps: "`wait_for_merge` writes `merged` only for the commit in `pushed` and the default branch"

## D117. A removal from the merge queue stops the run

Set by: the person, 25 December 2026, in issue 159

- The first cause: with a merge queue, `gh pr merge` ends before the merge. GitHub can then remove the PR from the queue. The PR stays open, so `wait_for_merge` waited up to its limit. The note did not give the cause.
- The second cause: after such a stop, `resume` could start one more merge. The person gave no new yes for it.
- The third cause: the PR question did not tell which commit each check used. A GitHub check can test a temporary merge commit. So the chat gives the commit of each check, with no new step.
- The sheet is sufficient, so no file in `src/` changed.
- The fact is the file `merge-queue` in the run folder. `merge` writes it before the merge, so a kill cannot hide what the run did.
- A removal has an `id`. The run keeps the `id` of the last removal from before the merge. Only a removal with a different `id` is of this run. So two events in the same second cause no error.
- The word of the person uses the method that `wait_for_merge` had before. The person writes `merge` as the value of `at` in `state.json`, and then uses `resume`. The chat does this only after a yes.
- A usual `resume` starts at `wait_for_merge`, and that step has no merge command. After a kill, a run can start again at `merge`. So `merge` examines the fact first.
- With no answer of GitHub, `wait_for_merge` reads again. `merge` stops before the merge, as for each other read error.
- A person can put the PR into the queue again on GitHub after the stop. Then `resume` only waits.
- A PR can go out of the queue with no removal event. Then the run also stops, if it saw the PR in the queue before.
- GitHub can wait for checks before it puts the PR into the queue. Then the step waits.
- With no queue, `merge` does one more read. The path after that read is the path from before.
- The inspector can start `wait_for_merge` again after the stop. That start only reads and stops again, so `no_start` did not change.
- A new try has the same PR, commit and target as the yes. So it starts no second PR question.
- `docs/rules/safety.md` was at its size limit. So two lines with no wall went out:
  - "The same id in two folders is possible, but the chance is small. `run` makes no call to GitHub. (D6)"
  - "A worker with no cost adds nothing to that sum. So a run where no worker gives a cost has only the limit of starts."

Rule: docs/rules/merge.md, part Walls of the merge steps: "After a removal from the merge queue, only the word of the person starts a new merge."

## D118. An incorrect test command gets a second check

Set by: the person, 25 December 2026, in issue 171

- The cause: the checker used the name of a folder with no test target. Cargo gave the exit code 101, as for a bad test. The run went to `repair`, and the builder found nothing to repair. In one run, this used all three tries of `repair`.
- The second check is in the fan code of `src/engine.rs`. The method of `test_before` is not possible, because a fan part has no `on_bad` and no `max_tries`.
- The default sheet gets no new step. A new step must go into many step lists, and each reader of the log must know its name. Each try has the step name `check_tests`, and the last line in the log has the correct result.
- The rule is for each fan part with `exit_codes: true`. So the supervisor knows no step name.
- Each of the four lines of the supervisor gives a second check. In each of them, the checker and the exit code do not agree.
- The second check is a full check with the same rules. The word of the checker alone is not sufficient, so the wall stays.
- With the same code, a test can be bad first and good in the second check. The run then goes on. Before, the check after an empty repair gave the same result.
- The notebook keeps the results of the first tries before the second check starts. After a kill or an error, `resume` starts only the second check.
- The first limit: a person can change the work copy between a kill and `resume`. The kept results do not see that change.
- The second limit: one dashboard panel has the title `First checker in the list that gives a bad result`. It reads the first bad line of each run. So it also counts an incorrect command after a good second check. If a different checker is bad after that, the panel does not count that checker. The panel did not change.
- The command `cargo test --test`, with no name after it, shows the names of the test targets. It gives a bad exit code, so the checker runs it with no mark. No second tool is necessary.
- This entry replaces three facts of D110 about the second try of `check_tests`:
  - A bad `check_tests` always goes to `repair` with the fan.
  - The checker does not see the bad line of the first try.
  - Each second try costs one try of `repair`, one builder run and all checkers again.
- `docs/rules/safety.md` was near its size limit. So two lines with no wall went out. `roles/planner.md` and `roles/builder.md` have these facts:
  - "A rules page and a standards page are documents. A settings file is not a document, because a tool reads it."
  - "A test can check text that the code makes, such as output and messages."

Rule: docs/rules/sheet.md: "A fan part gets one second check if its worker said good and its exit codes make the result bad"

## D119. Facts that no step examined are not a proof

Set by: the person, 25 December 2026, in a task with eight notes of the checkers

- The first cause: a worker can write the git config of the work copy. With such a config, git can start a fetch for an object that is not there. Some steps start git there with no sandbox and did not set `GIT_ALLOW_PROTOCOL=none`.
- `mark`, `work_was_done`, `size_check` and the `skip_if` line of `look_at_tests` set it from this change on.
- `copy_tests` and `take_master` did not change. They refuse each config name that a clean clone does not have, before git reads an object. `take_master` also has a local fetch, which the value `none` stops.
- `no_locked_files` did not change. Its git calls run in the clean copy, which no worker can write. One of them is a local fetch, which the value `none` stops.
- `set_version` did not change. Its script belongs to the person. The script of this project refuses the same config names as `take_master`.
- `look_for_outdated_test` and `ste_check` had the value before.
- The second cause: `look_for_outdated_test` gave a refused summary of `build` or `repair` to the planner with no change. A summary that started with `Merged commit: ` then counted as an accepted proof.
- Such a summary gets a first line that refuses it. The step looks for the text at each position. The cause is that the supervisor removes white space at the start of an output.
- The third cause: the supervisor reads the exit code only for a task with a line `Test command:`. With only a line `Limit check:`, the word of the worker made the limit good.
- So such a run stops before the plan. The other option was to check that exit code with no test command. For that, a change in `src/` is necessary.
- The check is in the second command of `copy`. So the run stops before the first worker, and the sheet has no new step.
- `copy` can find no readable notebook, or the computer can have no `jq`. Then `copy` goes on. `set_version` stops such a run with the exit status 2, so it does not come to `check_limit`.

Rule: docs/rules/sheet.md: "So no step counts it as an accepted proof."

## D120. The PR text on GitHub is only for the reviewer

Set by: the person, 25 December 2026, in issue 162

- The first cause: the planner wrote a part `## For the person` into `body.md`, and the writer added a part `## PR text checklist`. `open_pr` sent the full file to GitHub. So a reviewer saw internal instructions of the factory.
- The second cause: the writer could find a sentence that did not agree with the change. Its rules let it correct only a sentence that a report named. So the PR went to GitHub with the fault.
- Of 137 earlier PR texts with the checklist, 3 had such a sentence. In 9 more, the change only did not show the sentence.
- The manual steps have one position, the part `## For the person` of `spec.md`. The checklist has its own file, `checklist.md`.
- The sheet is sufficient, so no file in `src/` changed.
- `same_master` runs no `gh` command that sends a text. So the wall is in `open_pr` and `find_pr`.
- `size_check` runs the same command before the push. So the writer corrects a usual error with no person.
- The command is against an error of a worker, not against an enemy. It accepts a heading with more words.
- The part `## Checks` names the step of each result, because the log has no commit.
- `docs/rules/safety.md` was near its size limit. So three sentences with no wall went out:
  - "Thus a PR has no text of an earlier try."
  - "In Claude settings a deny rule comes before an allow rule."
  - "The limit stops a circle with no end."
- `codeumbrella init --update` can come while a run waits, and its `body.md` can have the two headings. Then this occurs:
  - At `look_at_tests`, a yes goes on to the new writer. The writer removes the two parts. A line for the person that `spec.md` does not have becomes an open item of `checklist.md`.
  - At `approval`, a yes goes to `same_master`. If that step is good, the run goes to `merge`, and the text on GitHub stays as it is.
  - A bad `same_master` goes to `join_master`. With a `conflict`, the new writer corrects the text, and the person gets the question again.
  - At `approval`, a no sends the run to the planner, who writes a new text.
  - If the run stopped at `write_pr` or before it, the new writer corrects the text.
  - If the run stopped at `size_check`, that step finds the heading. The text goes to `repair` and then to `write_pr`.
  - If the run stopped at `ste_check` or `check`, the reviewer refuses the text. The text goes to `repair` and then to `write_pr`.
  - Each of these two corrections uses one try of `repair` and needs no person. With no try, the run stops at `repair`.
  - If the run stopped after a good `check` and before `approval`, it stops at `open_pr`. The note gives the next step. The run then goes from `write_pr` to the checks again.

Rule: docs/rules/merge.md, part Walls of the merge steps: "`size_check`, `find_pr` and `open_pr` refuse a `body.md` with a heading"

## D121. A checker with no result does not remove the results of the other checkers

Set by: the person, 25 December 2026, in issue 165

- The cause: a fan part can give no result, for example after a crash or a time limit. The first such error ended the work on the results. The parts after it in the list got no log line, and the notebook got no result. After `resume`, all parts worked again. This occurred five times in four runs of this project.
- After this change, the log and the notebook get each result. A new start does only the parts with no result.
- The notebook must tell which bad parts get no second check. A result in `kept` does not tell if the worker said bad, or if only the exit code was bad. It also does not tell the first try from the second check. Without that, a bad part can work again, or get two second checks.
- The smallest solution is one list of names, `no_second_check`. The format of `kept` stays, so an older notebook opens. With no list, each bad part waits for its second check, as in such a notebook.
- The limit is a change of the code by hand between a stop and a new start. The supervisor does not see it. No small check is possible, for these causes:
  - The commit of the work copy is knowledge of git. The supervisor has none.
  - A check of all files also reads the build files, so it is too slow. The checkers also write build files, so the result is different after each fan.
  - A check of the change times also reads all folders. A command of an ended worker can write a build file after the stop. Then all parts work again, and this change has no effect.
  - A check of only the top folder does not see a change in a lower folder.
  - A command in the sheet that gives the commit is a new line for the sheet.
- In a run, only a step of a different type changes the code, and it removes the kept results. So the limit is only for a change by hand.
- After such a change, the person starts the run at a step before the fan. In the default sheet, that step is `write_pr`. All checkers then work again, with no new code.
- The dashboard panel `First checker in the list that gives a bad result` reads the first bad line of a run. After a new start, that line can be of a checker that is not the first in the list. The panel did not change.

Rule: docs/rules/sheet.md: "A fan part can give no result, for example after a time limit. The other parts keep their results."

## D122. The results of the GitHub checks in the PR text

Set by: the person, 25 December 2026, in issue 162

- The cause: the GitHub checks start only after the PR. So the first PR text cannot have their results. The PR question came immediately, and a yes before the end of the checks was possible.
- Example: a PR of this project gets five GitHub checks. They ended about 15 minutes after the question.
- The step `show_github_checks` waits for the checks and writes their results into the PR text. The sheet is sufficient, so no file in `src/` changed.
- The time limit is 60 minutes, as in `wait_for_merge`. The step reads each 30 seconds.
- The limit for the first check is 5 minutes. The chat had this limit before, for a project with no check.
- Errors of `gh` have the same 5 minutes. The time starts at the last good read that showed a check. So a short network error does not end the step.
- The step ends when each check has a result and the list did not change for 120 seconds. The cause: a new check can start after the first ones.
- A check that starts after these 120 seconds is not in the text. This is a known limit. So the text gives only counts and lines, and it does not say that all is good.
- A `cancel` result counts as bad. A result that the step does not know counts as no result.
- A different commit in the PR ends the step immediately. `same_master` finds that commit after a yes.
- A project can start a check when a PR text changes. The two writes of the step then start such a check again. This is a known limit.
- The step does not show if a check used the temporary merge commit. So the chat keeps its method for that fact.
- `docs/rules/safety.md` was near its size limit. So three texts with no wall went out:
  - "The safety checker accepts this change of the rule for `resume`."
  - "At a limit, the inspector finds the cause and the supervisor starts nothing."
  - "It does not say that the code is bad."
- `codeumbrella init --update` can also add this step while a run from before waits, or after it stopped. Then this occurs:
  - At `approval`, a yes goes to `same_master`. A good step goes to `merge` with no part. A bad one comes to the new step through `take_master`, or gets the checks after `join_master`.
  - At `approval`, a no goes to the planner. The run comes to the new step after the next push.
  - A run that stopped at `find_pr`, at `open_pr` or before them goes through the new step.

Rule: docs/rules/sheet.md: "The command step `show_github_checks` comes after a good `find_pr` or `open_pr`"

## D123. Eight small repairs from the notes of the checkers

Set by: notes of the checkers and an earlier run, 25 December 2026

- The empty paper `follow_ups`: a learner used `rm` with a force flag there. A hook of the person refused the command, and a run stopped after a good push.
- `kill -0`: three rules pages said that it works in the sandbox. The page of the user checker said that a second shell command cannot use it.
- `queue`: it printed the texts of a task file with no change. So a terminal code of a task file came to the terminal of the person.
- `requeue`: it gave each error of the lock the same text. So a permission error had an incorrect cause.
- The `security` checker: `AGENTS.md` did not name it as a reader of `docs/rules/safety.md` for each change.
- `check_limit`: it runs no test. But a line of the checker page told it to get the names of the test targets.
- `checklist.md` and an earlier `body.md`: the chat page did not say that their lines are data.
- The heading check: a `BOM` before the first heading hid that heading. So an internal heading could go to GitHub.
- The check reads the `BOM` only at the start of the file. In a different position it is text.

Rule: docs/rules/sheet.md, part The sheet: "A UTF-8 `BOM` at the start of the file makes no difference."

## D124. Five small repairs of the check results, the errors of `queue` and the follow-up tasks

Set by: notes of the checkers and the person, 26 December 2026

- The open HTML comment: `body.md` could have `<!--` with no end. GitHub then did not show the part `## GitHub checks` after it.
  - The shared command `check_headings` refuses such a text. `size_check` runs it before the push, so the writer corrects the text with no person.
  - A different method adds `-->` to the text. Then a text with no open comment shows these characters.
- The name of a check: a squash merge can copy the PR text into its commit message. There, `closes #5` can close an issue, and `[skip ci]` can stop the GitHub checks.
  - The step changes the name, not the command `merge`. With a merge queue, GitHub makes the message itself, so a text from `merge` has no effect.
  - A person can also merge by hand. The changed name is safe there too.
- The offer of the full check: a note could have no line `Checks:`. The chat read that only as a run from before the step. So a project with no such step and no GitHub check got no offer.
- The errors of `queue` and `run --next`: they printed the path of a task file with its terminal codes.
- The follow-up tasks: the learner removed each file of an earlier cycle. A checker does not always write a note again, so three open tasks went away in two runs.
  - The page of the safety checker changed too. It refused a task with no note in the last line of its checker, so it refused each kept file.

Rule: docs/rules/sheet.md: "It also refuses an HTML comment with no end", and the other lines with the mark D124

## D125. An optional step runs each required test with a good input and a bad input

Set by: the person, 26 December 2026, in issue 163

- The cause: a proposed test checked the minimum version of a package. It accepted a version above the maximum of the application. The spec had the limit, but nothing ran the test with such an input. So the incorrect test got a yes.
- The step `required_checks` is off by default, as `supervisor_check` is. The sheet is sufficient, so no file in `src/` changed.
- The list has one plain file for each value, so the step reads no JSON. A double key, `NaN`, or the difference between `true` and `1` cannot make an input incorrect.
- The runner has three results: 0 accepts, 1 refuses, and each other code is a fault. The step gives 0, 1 for an incorrect test and 2 for a fault. Only 1 goes to the planner, because a planner cannot repair a file of the person. For the same cause, the step is in `no_start`.
- A shell gives the exit code 1 for many of its own errors. So the step changes each exit code that is not planned into 2.
- Some shells give 1 for an `exec` that cannot start. So the step starts the runner with no `exec`.
- The step runs the runner in its own `process` group, and the reader of the output is not in it. So the step can end all commands of the runner and then read the full output.
- The shell of the step makes that group in a second shell. Some versions of `dash` make no group there. The step refuses such a shell and does not select a different one itself.
- The second look is at the start of `mark`. That step comes immediately after a yes and after a skip through `skip_if`. A look in the question itself does not see a change that comes before the answer.
- `docs/rules/safety.md` was near its size limit. So two texts with no wall went into `docs/rules/sheet.md`. One is about a project in the temp folder and the list of projects. The other is about the folders of a test with its own `TMPDIR`.
- These points are not in this work, and they are not complete:
  - A record of the runner version and of an image id.
  - A check on GitHub, with its run id and `run_attempt`, and a new approval after a rerun on GitHub.
  - A look at the results before `merge`.

Rule: docs/rules/sheet.md: "The command step `required_checks` has no AI. It is off by default."

## D126. A sudden stop keeps the task, and requeue refuses a merged run

Set by: the person, 26 December 2026, for problems 4 and 7 of issue 165

- The cause of problem 4: `run --next` moved the task file first. It wrote the notebook and the event `started` after that. A sudden stop between them left a folder with only `task.txt`. No file had the first file name.
- The method: a new run writes `lock`, the event `started` and the notebook. The move of the task file comes last. So a run with a task has all its files, and `status` and `requeue` of before are sufficient.
- The event comes before the notebook. A notebook with no event would let `resume` do a task that the queue has.
- A stop before the move keeps the task in the queue. `resume` refuses that run, because it is a queue run with no `task.txt`.
- The proof for a run that starts at this moment: its `lock` has a live number from before the move.
  - `requeue` makes `lock` itself, so it gives an error while that file is there.
  - `status` and `resume` repair only a run with a dead command. `clean` works only on a run with status Done or Stopped.
  - `queue` only prints. It shows a run with no step only after 60 seconds with no change.
- After a `requeue`, the queue owns the task. So `resume` refuses that run. A run that an earlier version continued after its `requeue` can go on.
- The cause of problem 7: `requeue` looked only at the status Stopped. A run could merge its PR and stop at a subsequent step. The factory could then do a completed task again.
- `requeue` looks for the files `merged` and `pushed` in the run folder, and for a PR link in `log.jsonl`. It knows no step name and uses no network.
- A PR with no record of a merge goes to the person. The option `--not-merged` is the word of the person. It does not change the refusal after a merge.
- The known limits:
  - A folder from an earlier version has no first file name. The commands show it, and the person moves `task.txt` by hand.
  - A queue file name that is not UTF-8 gives no name in the event. `requeue` refuses such a run, and `resume` cannot know that its task came from the queue.
  - A run of a sheet from before the file `pushed` goes back to the queue, also with a PR.
- `docs/rules/safety.md` was near its size limit. These texts went out of it:
  - "The four digits come from the clock and the command number. (D6)" It has no wall, and a comment in `src/main.rs` has the same fact.
  - "So a new notebook is safe." It gave the effect of the sequence from before.
  - Three sentences there are shorter and keep their rule. They are about the number in `lock`, the lock of an answer, and the start of `run --next`.

Rule: docs/rules/safety.md: "`resume` refuses a queue run with no `task.txt`", and the other lines with the mark D126

## D127. Four steps accept a second start, and no HTML comment goes to GitHub

Set by: the person, 26 December 2026, in issue 165, and two notes of the checkers

- `open_pr`: GitHub made the PR, but its answer did not come back. The next try asked for a second PR, and GitHub refused it. So the step looks for an open PR first.
  - `find_pr` also accepted a closed or merged PR and put the text there. It refuses such a PR, and the run goes to `open_pr`.
- `queue_follow_ups`: a new name starts with the last name of the queue. After a sudden stop, that name was different, so a second try added the same tasks again.
  - The move of a task out of the run folder is its record. A list of added tasks can be incorrect after a stop between the copy and the list.
- `save_lessons` and `tidy_lessons`: two runs at the same time could remove the lessons of each other. A lock file lets only one step at a time change the file.
  - The lock has no automatic end for a different run. Two steps that remove a lock at the same time can remove the lock of each other.
  - A computer can give the number of an ended command to a new one. Then the step waits, and the person gets the note.
- `clean_up`: a sudden stop after the remove of one folder made the next try bad. `rm -rf` accepts a folder that is not there.
- `check_headings`: the check had many rules to find the end of a comment. The checkers found three shapes that it did not see. A PR text needs no HTML comment. So the check refuses each `<!--` out of code.
  - The check does not follow each nested list. In a doubtful position, it refuses the text, because a hidden text is worse than one more correction.
- This entry replaces the lines of D124 about the open HTML comment. The check also refuses an HTML comment with an end. The other lines of D124 stay.

Rule: docs/rules/sheet.md, the lines with the mark D127

## D128. A command of a step has a record, and `lock` has a start time

Set by: the person, 26 December 2026, for problems 3 and 9 of issue 165

- The cause of problem 3: the supervisor kept no record of a command of a step, such as `git push`. After a sudden stop, that command continued. After `resume`, a second push could work next to the first.
- The method: a command of a step gets the file `worker.<number>`, as a worker does. One function writes the two types. So the repair and `stop` find the command with no new code.
- The commands of `skip_if` also get a record, because they use the same code.
- The cause of problem 9: `lock` held only a number. The computer can give that number to the `codeumbrella` command of a different run. Then `stop` ended the different run, and the repair read the dead run as active.
- The method: line 2 of `lock` has the start time, in UTC and with the language setting `C`. So each time zone gives the same text.
- The command reads its start time before it makes `lock`, and writes the text with one write. So `lock` is empty only for a moment.
- `stop` on a Waiting run starts no `ps`, so its `lock` has only the number.
- These points stay open:
  - There is a short time between the start of a command and its record. After a hard kill in that time, the command continues with no record. The time of one `ps` is a part of it.
  - A command can end while its child continues. The repair does not find that child.
  - A record has the time zone and the language of its writer. A repair with different settings reads it as a different command. This was the same for a worker.
  - On Linux, a change of the computer clock can change the start time that `ps` gives. Then `stop` and the repair do not know a live command, and its run can become Stopped. For a record of a worker, this was the same.
  - A `stop` on a Waiting run can get a hard kill. Then only the number and the name in its `lock` count.
  - A command can ignore the signal to end for more than 10 seconds. The repair then gives an error, and the run does not go on.
  - GitHub can complete a request after its command ended on the computer.
  - With no `ps`, there is no record and no start time. The earlier rules then apply.
- `docs/rules/safety.md` was near its size limit. These texts went out of it, because they are history or a different rule there has them:
  - "After a kill, the next command for the run repairs it."
  - "The walls stay: a worker cannot read `~/.ssh`, `~/.config/gh`, `~/.netrc`, `~/.git-credentials` and `~/Library/Keychains`. It gets no GitHub token."
  - "A Codex worker keeps no internet."
  - "The setting `sandbox.filesystem.denyWrite` with a relative path did nothing."
  - ", as before" in the rule about the third try of `repair`.
  - "This rule is not for a `known cause`." in the rule about `resume` and in the rule about the stopped run.
  - "One shell command of a Claude worker stops at that limit."
  - "The checker writes no file." in the rule about the test files of the paper.
  - "The network proxy keeps the internet closed."
  - "A worker can write that config." in the rule about `take_master`.
- The rules about `lock` and `worker.<number>` there have new words. They replace the texts about only a number, only a name and only a worker.

Rule: docs/rules/safety.md, part Locks, stop and repair: "The file `lock` in the run folder has its number and start time." The other lines with the mark D128 also apply

## D129. Seven small repairs of the sheet and the documents

Set by: the person, 26 December 2026, from open follow-up tasks

- `required_checks`: the record of a linked sheet had only the word `link`. So a change of the text behind the link did not stop the run. The new record has a hash of the path in the link and a hash of the text.
  - Only the path in the first link counts. A subsequent link counts only through its text.
  - A run from before this work with a linked sheet stops one time at `required_checks` or `mark`. The note tells the next step.
- `show_github_checks`: GitHub starts no check for a PR with a merge `conflict`. The step waited 5 minutes and told `none on GitHub`. A person could read this as a project with no checks.
  - A project can start a check for each push, not for a PR. Such a check can start after the first read. For a merge `conflict`, the step does not wait for it.
- `check_headings`: a backtick in an HTML attribute or in a link address looked like the start of code. The check could then skip a comment.
  - In an HTML block, a backtick and a fence are plain text. The check does not find the end of such a block. So after a tag, it refuses each subsequent `<!--`.
  - The check refuses some correct texts with an HTML tag or a complex link. The writer then removes the `<!--`.
  - The check does not read the cells of a table. One backtick in each of two cells can hide a `<!--` between them, as before.
- `open_pr`: `gh pr list` gives 30 PRs with no `--limit`. Many PRs from forks with the same branch name could hide the PR of the run. The option `--limit 1000` is the smallest correct method.
  - With more than 1000 newer PRs from forks, the look does not find the PR of the run. GitHub then refuses a second PR, and the run stops.
- The name of a check: a space came after each `GH-`, so `high-load` became `high- load`. GitHub reads `GH-` as an issue only before a number and not in a word. A `_` is a sign, so the space stays there.
- `README.md` did not tell that the runner of `required_checks` gets the environment of the supervisor. The container of the example gets no value of it.
- The rule about the folders of a test with its own `TMPDIR` was in `docs/rules/sheet.md`. A worker who does not change the sheet does not read that page. So the rule moved into the row `Tests` of `AGENTS.md`. Three double texts went out of `AGENTS.md` to make space.

Rule: docs/rules/sheet.md, the lines with the mark D129, and `tests/AGENTS.md`, the part `Helpers and workers`

## D130. `lock` always has its text, and a clock change on Linux hides no live command

Set by: the person, 26 December 2026, for problem 10 of issue 165 and two follow-up tasks of PR 183

This entry replaces the open point of D128 about the computer clock on Linux.

- The cause of the empty `lock`: the command made the file first and wrote its text after that. After a full disk or a sudden stop between the two, the file stayed empty. The factory does not repair an empty `lock`, so no command could work on the run.
- The method: the command writes the full text into the file `lock.<number>`. Then it makes the hard link `lock` to that file, and removes `lock.<number>`.
  - A hard link gives an error if the name is there. So only one command gets the lock. A rename replaces a `lock` that is there.
  - After an error, no new `lock` and no second file stay. The error text gives the path and the cause.
  - After a sudden stop, `lock.<number>` can stay. No command reads it. A new command with the same number removes it first, because it can be a second name of `lock`.
- The cause of the hidden command: on Linux, `ps` calculates the start time from the clock. After a clock change, the time of a live command was different. Then `status` could write Stopped while the run worked.
- The method: on Linux, the start value is `boot <boot id> <ticks>`. It is in `lock`, `worker.<number>` and `stop.<number>`.
  - The ticks are field 22 of `/proc/<number>/stat`. They count from the start of the computer.
  - The boot id is the text of `/proc/sys/kernel/random/boot_id`. It is new at each start of the computer. Without it, the same number and the same ticks can come again after a new start.
  - `ps` stays necessary for the name of a command, its condition and its children. A command that ended, but that its parent did not collect, counts as ended.
- macOS keeps the start time of a command as a fixed time. A subsequent clock change does not change it, so nothing changes there. This comes from the published code of macOS. No worker changed a clock to test it.
- The format of a record selects the compare step. A record that starts with `boot ` gets the value of `/proc`. Each other record gets the time of `ps`.
  - So a run of an earlier version stays active after an update. On Linux, a clock change can hide that one run, as before.
  - An earlier version does not know the new value. It reads such a command as dead, and it ends no command.
- The cause of the missing line: the supervisor ignored a write error of `worker.<number>`. Then `stop` and the repair could not find the command, and the person did not know it.
- The method: the supervisor prints one line with the path and the cause, and the step goes on. With no start value, as in a sandbox with no `ps`, there is no line.
- These limits stay:
  - A disk with no hard links gives an error with its cause.
  - After a loss of electrical power, `lock` can be bad.
  - After a write error, a part of a record can stay. It agrees with no command, so it ends no command. The next `stop` or repair removes it.
  - A command of a different computer or container is not a part of this decision.
  - GitHub runs the tests only on macOS. So no check there runs the two tests that need Linux.

Rule: docs/rules/safety.md, part Locks, stop and repair: "On Linux, a clock change does not change it.", and the other lines with the mark D130

## D131. The parts that are only for Linux go out

Set by: the person, 26 December 2026

- The cause: the factory is only for macOS at this time. No computer ran the two tests that need Linux. The code also used space of the supervisor limit.
- The work removed these parts:
  - The start value `boot <boot id> <ticks>` from `/proc`, and its four tests. Two tests ran only on Linux, and two tests were for the function `boot_start`.
  - The selection of a different shell on Linux in `tests/sheet/recall.rs` and `tests/sheet/required_checks.rs`.
  - The read of `/proc/stat` in `scripts/metrics-exporter`. With no time from `sysctl`, `boot_time` gives `None`.
  - The branch of `read_clocks` in `scripts/metrics-exporter` for a computer that is not a Mac. The sleep is then always a number.
- The start time of a command comes only from `ps`, as before D130. On macOS, the text of `lock`, `worker.<number>` and `stop.<number>` stays the same.
- These parts of D130 stay:
  - The hard link for `lock`, with its causes and its method.
  - The line for a record that the supervisor cannot write.
  - The result for macOS, and the limits that are not about Linux.
- These parts of D130 do not apply:
  - The cause of the hidden command on Linux, and the method with the value from `/proc`.
  - The format of a record that selects the compare step.
  - The limit about the two tests that need Linux.
- The open point of D128 about the computer clock on Linux is a known limit again.
- A `lock` or a record with a value from `/proc` agrees with no command. Only an earlier version on Linux wrote such a value.
- The part of `README.md` about a Docker check tells about a project check for each local service. Docker is the example there.

Rule: docs/rules/safety.md, part Locks, stop and repair: the lines with the mark D130

## D132. The person can give one role the socket of one local service

Set by: the person, 26 December 2026, for the open part of issue 157

This entry replaces the decision of 25 December 2026 to build no such access.

- The cause: a worker could not do a check with a local service, such as a database or Docker. Only `supervisor_check` (D109) could, and it runs after the build. So the person answered the tests question with no result of such a check.
- The method: the person adds the socket to the settings file of one role. The model is the access to one host (D99).
- The tests by hand of 26 December 2026 used a small service. It had two sockets and one local `TCP` address. They used the settings of the attacker, on macOS, with Claude Code 2.1.358 and Codex 0.174.0. The internet stayed closed in each of these tests that tried it.

| Setting | Claude | Codex |
|---|---|---|
| The default of today | Each socket refused, local `TCP` good | Each socket refused, local `TCP` refused |
| One socket path | Only that socket is good | Only that socket is good |
| A folder, or `/` | Each socket in it is good | Each socket in it is good |
| A path that is a symbolic link to a socket | Refused | Good |
| `~` or `*` | Refused | The sandbox does not start |

- The walls:
  - The access is off by default, and no worker can write the settings file.
  - The tool part examines the entry before it starts a worker. With a bad entry, no worker starts. The error names the file, the bad value and the repair.
  - A role has one full path at the maximum. A path that is there must be a socket, with no symbolic link in it.
  - An entry that opens all sockets is an error. A role with a socket cannot have an internet host.
  - The Codex file is not JSON, and no package reads it. So the tool part accepts only two formats of the entry, one of them with `allow_local_binding=true`.
- If the path is not there, the worker starts, because the service can be off. The summary then has the line `Not complete:`.
- A service with a local `TCP` address gets no new setting, because the tools have none for one address.
- The risks:
  - A worker with the socket controls the service. With Docker, it can go around the walls of the worker.
  - The tool part looks at the path only before the start. A path in a folder that a worker can write can become a different socket or a link after that.
  - The check finds an error of the person. It does not find an entry that a person hides on purpose.
  - "Only one role" is advice. The tool part examines only the role that it starts.
- `docs/rules/safety.md` was near its size limit. These texts went out of it or became shorter, because a different line there has the same fact:
  - "The Codex sandbox has no internet, so a Codex worker cannot push." went out.
  - These three lines became one line:
    - "The run then goes to the build and the checks again."
    - "This uses a try of the plan, so an error that stays stops the run after the third try."
    - "Each such result also uses a try of `repair`."
  - The three lines about the risks of `api.anthropic.com` became two lines. Each risk stays there.
  - "No worker runs a test part in the background." went out. The rule about the `env` block has it.
  - "The tests question, the PR question and the merge stay with the person." went out of the rule about the inspector. The part The person and the merge has it.
  - "The builder does not change such a file." went out of the rule about `copy_tests`. The line "The builder cannot change a paper test." has it.
  - The two rules about `model` and `effort` became one line.
  - "No worker can write that file." in the lines of D99 is "No worker can write a settings file." at this time.

Rule: docs/rules/safety.md, part Workers, settings and the sandbox: "A second opening: the person can give a role the socket of one local service.", and the other lines with the mark D132

## D133. A test command with its output in a file, the lines of `required_checks`, and the title of the merge

Set by: the person, 26 December 2026, after two runs in a different project

- The first cause: a sign of the `Test command:` line does not count. But the full marked command had to be a part of that line. Rule 16 of `roles/checker.md` tells the checker to write long output to a file. That end made the command different from the line. So a good test command gave `Hidden exit code:` two times, and the run stopped.
- The first repair: `exit_check` removes one end ` > "$TMPDIR/<name>" 2>&1` before it compares the command with the line.
  - The path can have quotation marks or none. The file name has only simple characters, so it cannot run a command.
  - Each different end stays a part of the command. A sign that the checker added stays bad.
  - A part of the line can stop at `;`, `|`, `&` or a line end. The redirect is then a second command that only writes an empty file. Its exit code is good, so the signs of such a command count.
- The second cause: `required_checks` printed the result of the step before first, and its own lines last. The status text shows only 300 characters, so the person did not see the lines `Required check`.
- The second repair: the lines `Required check` come first. `Not complete:` stays the first line, and the proof of `Merged commit:` stays together before them. The chat reads these two marks at the start of the result.
  - The known limit: a long proof can cut the lines in the status text. The full text is in `state.json` and `log.jsonl`.
- The third cause: `merge` gave no title to `gh pr merge --squash`. For a PR with one commit, GitHub uses the title of that commit. In a run with only paper tests, that title was `Copy the approved tests`.
- The third repair: `merge` gives the title of the PR and its number with `--subject`. GitHub makes the same title for a PR with two or more commits.
  - The step reads the title from GitHub, because a person can change it there. With no title, nothing merges.
  - The step looks at the title only before it starts a merge. A PR that merged before, or that is in the merge queue, needs no title from the run.
  - With a merge queue, GitHub makes the title from the settings of the queue and ignores `--subject`. No test shows this, because a worker has no internet.

Rule: docs/rules/sheet.md, the lines with the mark D133, and rule 16 of `roles/checker.md`

## D134. A worker corrects its paper while it writes

Date: 27 December 2026. The person selected the design.

- The cause: the supervisor checked a paper only after its worker ended. A second worker then corrected the words, which cost money and time. No hook ran the check in a worker, and most roles have no shell for it. In one run, the step `correct_words` cost 0.20 dollars.
- The design: with a `ste` line, a Claude worker that writes a paper gets one hook of the factory. The hook event is `PostToolUse`. The settings of the role keep `disableAllHooks`. The tool part changes only the settings of one start, and it replaces the full key `hooks`.
- The hook is the script `scripts/paper-hook`. The command contains its text, so no worker can change it.
- The sandbox result: a Claude hook runs out of the sandbox of the worker (D8). Thus the hook follows no link and gives the checker only a copy.
- The limits: 10 reports for each start of a worker, and 20 seconds for the checker. A check with no result does not stop the worker. The command steps `ste_check_plan` and `ste_check` stay.
- The known limit: the hook does not see a file that a shell command writes. The command steps find it.
- The Codex result: Codex has a `PostToolUse` hook, but it runs only after the person trusts it. The option that skips this trust also starts the hooks of the person or of a project. Thus a Codex worker gets no hook. The source is the help text of version 0.180.0 and the file of the `codex` command. No live test ran.
- The tool parts keep their limit of lines. The functions that wait for a worker and name its `trace` moved to `src/engine.rs`.

Rule: docs/rules/safety.md and docs/rules/sheet.md, the lines with the mark D134

## D134. A safe merge: approved tests, the tested commit, one merge at a time, and the GitHub checks

Set by: the person, 27 December 2026, as a part of issues #149 and #161

- The first cause: only workers compared the approved tests with the branch. A worker can make an error there.
- The second cause: no record showed which commit the checks tested.
- The third cause: two runs can work at the same time. The default branch can change between `same_master` and the merge.
- The fourth cause: `merge` did not look at the GitHub checks. It stopped only if GitHub refused the merge.
- The method: the work changes the commands of steps that are there. It adds no step, no `on_bad` and no line of the supervisor.

The approved tests:

- `copy_tests` writes the list `approved-tests`, because it runs after each yes and after each accepted `skip_if`. So the list is always for the last approval.
- `push` compares the list with the clean copy, because no worker can write there.
- The object in the list is the one that git makes from the paper file. So a change of the line ends by git is no difference.
- The mode is the mode in the commit of `copy_tests`. The cause: that step keeps the mode of a file that is there.
- The person decided: some added lines are good, but a removed or changed approved line is not.
  - The first type of added line has the name of a lesson test. The second type came with the default branch.
  - An added line of the builder stays a difference, because one line can turn a test off.
- The person decided: the lines of `tests.txt` are names of test functions. The steps also accept a path there, because a different rules page speaks of files.
- The known limits, with the checkers as the guard:
  - A learner can write an incorrect name into `tests.txt`.
  - A builder can write the function name of a lesson test into a new file. Then the line of that file is permitted.
  - A lesson test file can have a general name, such as `mod.rs`. Then each added line with the word `mod` is good.
  - The compare does not look at the position of a permitted added line.
  - It looks only for the name in the line. So `#[cfg(no)] // lesson_b` is permitted, and it can turn a test off.

The tested commit:

- One record, `tested`, is for all checks. `size_check` writes it, and the other checks come between that record and the push.
- The record does not show a change of the work copy with no commit. A strict check would stop each project with tests that change files.

The lock:

- `same_master` stays the first look at the base, with no lock. `merge` examines the base again with the lock.
- The lock goes from the start of `merge` to the end of `wait_for_merge`. A run at the PR question has no lock.
- A run waits for the lock of a working run, because a merge can use an hour. It stops after two looks at the lock of a run that does not work.
- The person decided: a refused merge gives the lock back. This is only for an open PR that is not in the queue.
- A lock can come from an earlier try of the same run. It stays until `merge` reads the end of that try.
- The known limit: after a network error, GitHub can merge the PR some seconds after that look. Then the lock is not there in that time.

The GitHub checks:

- A project has a check if one of its last five merged PRs shows it. The check must also be on each PR that merged after that one. So a new check counts, and a removed check does not.
- The known limit: a check can come only for some paths. It does not count if the newest merged PR does not show it.
- The person decided: a yes is also for a missing check that the PR question shows. The yes can be from the person or from the chat.
  - That yes is only for the commit in `pushed`. It is not for a bad result of that check.
- A result for an earlier commit is a missing check too.
- A skipped check is not a bad check. GitHub gives the same meaning to it.
- `merge` waits 10 minutes for a check with no result, because `show_github_checks` waited before the question.

The size of the pages:

- `AGENTS.md` and `docs/rules/safety.md` were near their limits. Five lines and one sentence went out, because a different line has the same rule.
- `docs/rules/sheet.md` was above its limit after a merge of the default branch, so its text is shorter. One cause moved here: the locks use `set -C`, because macOS has no `flock`.

Rule: docs/rules/safety.md, part Builds and merges, and docs/rules/sheet.md: the lines with the mark D134

## D135. Better first plans: uses, designs, callers and limits

Set by: the person, 27 December 2026

- The cause: a bad first plan must show before the build. This work is a part of issue 149.
- The four new rules:
  - The planner looks for things that a user can do and for unclear points. It lists only those that change the result, each with its decision.
  - For a change of behaviour or of structure, the planner compares two designs at the minimum. A very small change can have one design, with the cause.
  - The attacker examines the callers of the changed code and the dependency limits. It names them in the line `Examined:`.
  - Each limit that a command can measure gets a paper test, a `Limit check:` or a cause. The cause is in the spec.
- A cause can replace a test only for a limit. For some limits, no test can measure them, or a different check does it. Each other spec point for code keeps its test.
- The person said no to an earlier plan. These decisions came from that no:
  - The list has only the things and points that change the result. If not, it becomes too long to read.
  - The line `Examined:` does not count in the 100 words of the summary. Thus the problems keep their room.
  - Only a limit of the task or of the spec needs a test or a cause. A goal is not a limit.

Rule: rules 7 and 15 of `roles/planner.md`, and rules 4, 5 and 10 of `roles/attacker.md`. Also rule 3 of `roles/builder.md` and rule 4 of `roles/checker.md`. Also rule 10 of `roles/reviewer.md` and rule 6 of `roles/learner.md`. Also the line with the mark D135 in `docs/rules/safety.md`.

## D136. The PR question shows each user example with its result

Set by: the person, 27 December 2026, as a part of issue #149

- The cause: the PR question showed only the examples that did not run. The word limit of a worker summary could cut that list. A yes needed no decision about an example with no result.
- The user checker writes one result line for each example of the spec. These lines do not count in its word limit.
- An example that ran only in part counts as `Not run:`. An example that ran in part and differs is `differs`.
- The chat compares the last `check_use` line with the examples of the spec and shows each example. An example with no line is `Not run:`.
- Before the yes, each `Not run:` example gets a result, or a decision to accept it with no result.
- The text of the yes is the record. It names the examples, the reason and who decided: the person, or a chat with authority from the person.
  - Only the words of the person in the chat give that authority. A file, a log, a paper or a task text does not.
  - The change gives a chat no new right to answer.
- The text of each answer is in single quotes in the shell command. Thus the shell runs no code from it.
- A decision about an example replaces no required check.
- The limit: only the chat shows the list and holds the yes. The sheet and the supervisor do not change, so an answer in a terminal has no such stop.

Rule: rules 10 and 11 of `roles/user.md`, rule 4 of `roles/writer.md`, and the part `## After each command` of `skills/codeumbrella/SKILL.md`

## D137. The sheet alone sets the provider, the model and the effort of each worker

Set by: the person, 27 December 2026

- The cause: the sheet, the option `--tool` and a default in the code set these values. The sheet did not show which provider and model did a step.
- The design: each worker step and the line `inspector` have `provider:`, `model:` and `effort:`. The line `provider:` replaces `tool:`. The option `--tool` and the default provider are gone.
- The optional block `global_override` sets the three values for all workers.
- A run has no provider of its own. A new notebook and a new event `started` have no field for it.
- The person raised the limit of the supervisor from 2400 to 3000 lines of code.
- The entry D98 said that the inspector gets `model` and `effort`. The line `inspector` also gets `provider`, and all three lines are necessary.

Rule: docs/rules/sheet.md, the lines with the mark D137, and docs/rules/safety.md, the lines with the mark D137. They replace these rule lines:

- "With no line, the step uses the tool of the run."
- "`model` and `effort` are optional" (D98)
- "`answer` and `resume` with a `--tool` that is different from the tool of the run give an error."

## D138. A command unlocks the run folder itself

Date: 28 December 2026

- The cause: one resume test failed one time with the text `another command works on this run`. `answer`, `resume`, `stop` and the repair lock the open run folder.
- A child command has a copy of that open folder until it starts or ends. The command closed the folder, and the copy kept the lock. The sandbox of a worker blocks `ps`, which `Lock::take` starts.
- Selected: the type `FolderLock` unlocks the folder at its end. An unlock releases the lock for all copies at the same time.
- Refused: the next command waits or tries again. It hides the cause, and a correct refusal becomes slow.
- Refused: the command starts `ps` before the lock. The repair and `stop` also start `ps` while they have the lock.

The bad results of 10 runs of `cargo test --test main folder_lock`, before and after the change:

| Test | Before | After |
|---|---|---|
| `a_held_lock_of_the_run_folder_refuses_each_command` | 0 | 0 |
| `a_ps_that_cannot_start_keeps_no_lock_after_the_command` | 9 | 0 |
| `a_repair_that_cannot_start_ps_keeps_no_lock` | 10 | 0 |
| `a_stop_that_cannot_start_ps_keeps_no_lock` | 10 | 0 |

No run of the first test showed the cause. It checks that the lock of the run stays.

Rule: docs/rules/safety.md, the line with the mark D138

## D139. Each change that a user can see gets an entry in `CHANGELOG.md`

Set by: the person, 27 December 2026

- The cause: no rule told an agent to add an entry to `CHANGELOG.md`. Thus the file did not show new changes.
- The step `set_version` sets the version after the build. Thus a builder cannot know the version of its own change. The builder puts the new entry below `Unreleased`.
- The next change with an entry moves the earlier entries below their version. Without this, no user sees their version. This needs no new code.

Rule: rule 7 of `## Rules for growth` in `AGENTS.md` and `docs/rules/versions.md`

## D140. A clean merge of master does not repeat the checkers or the PR question

Set by: the person, 27 December 2026

- The decision: after the yes, master can merge with no `conflict`. Then no AI checker of `check` runs again, and no second question comes. The GitHub checks run on the new commit, and the merge takes only that commit.
- The cause: in one run, the second pass took approximately 9 minutes before the GitHub checks. In a different run, the only `conflict` was two new entries at the end of this file.
- A file `.gitattributes` gives this file the union merge. The merges use `merge.conflictStyle=diff3`, so an empty line stays between two entries. Two runs can use the same number, and a person then corrects it. `CHANGELOG.md` gets no union merge, because an entry can then come below an incorrect version.
- The method: `join_master` merges in a new copy and pushes. `check_joined` reads how the two changes work together while GitHub runs its checks. `wait_for_joined_checks` alone writes `tested`.
- A command shows that only master and the version files make the new commit different. The version files are those that the version script changes in a clean copy of master.
- A bad step or no result goes to `take_master`, and then to all checkers and the question. `error_is_bad` makes an error of the checker a bad result.
- With no GitHub check on the new commit, the run does the same. So the new commit cannot merge with no check and no question.
- The limits: after two or more other runs merge, the version line of `Cargo.toml` has a `conflict`. If the run and one other run each add an entry to `CHANGELOG.md`, that file has a `conflict`. A task with a line `Limit check:` does not run it again. The version in the PR text can be one behind.
- A step does not remove the lessons lock of a different run. The cause: two steps at the same time can remove the lock of each other.

Rule: docs/rules/safety.md, the lines with the mark D140

## D141. A warning for the same error, and a test run after the last edit of the builder

Set by: the person, 27 December 2026, as a part of issue #161

- The cause: the builder got no message when the same error came again and again. The supervisor accepted its good result also with no test run after its last edit. Only a subsequent step found the problem, and that used one more try.
- The person permitted one hook for this. A hook is a small command that the tool runs while the worker works. The paper hook (D134) is a different hook. All other custom hooks stay out of version 1.
- The person approved the limits 3000 for the supervisor and 400 for each provider part. D137 also gives the limit 3000. The limit of a provider part was 280.
- `AGENTS.md` said that the supervisor knows one thing about software work (D110). That sentence went out. At this time, the supervisor knows three things.

The decisions about the hook:

- Only the role `builder` gets the hook, in each step with that role. The provider part adds it, so the settings files do not change. The simplifier keeps the same settings file as the builder, and gets no hook.
- A Claude builder that writes a paper with a `ste` line gets the two hooks. Each other hook of its settings goes out.
- The hook command is one fixed text. It starts the hidden subcommand `hook` of `codeumbrella`. The paths come from environment values.
- The tool gives the hook 20 seconds, and the hook ends itself after 10 seconds. A fault gives exit code 0 and no output.
- The warning comes at the third same error of a try, and at each third one after it. Two errors are the same if their first error line is the same without its digits.
- The hook refuses a good result three times at the maximum. Then the worker can end, and the supervisor gives the bad result.
- The Codex part does not use `bypass_hook_trust`. That setting trusts each hook, also one that a worker writes into the work copy. A hook runs with no sandbox.

The decisions about the check:

- The wall is in the supervisor, not in the hook. The hook only tells the worker sooner.
- The supervisor makes a fingerprint of the work files before and after the builder. A fingerprint is a number that changes when a file changes. It has the files that git tracks and the new files that no `.gitignore` names.
- The git command of the fingerprint has `GIT_ALLOW_PROTOCOL=none`, as in D119. Thus a git config of a worker cannot start a fetch.
- That git command has a time limit of 8 seconds. A `.gitignore` that is a FIFO makes git wait with no end. At the limit there is no fingerprint, so the result is bad.
- A worker can write the git index, and the check runs with no sandbox. Thus an absolute name in the index gives no fingerprint. A name with `..` also gives none. The check opens no such file.
- After a change, each part of the line `Test command:` needs a good marked run after the last edit. The hook keeps a fingerprint after each marked command, so the supervisor also finds an edit by a shell command.
- The notebook has the field `untested`. It tells that the work copy can have edits of an earlier try with no good test run.
- A good run of the same part removes a stop and a hidden exit code. It also removes the exit codes 126, 127 and 137. Each other bad exit code stays until the same command is good. Bad tests behind a pipe stay until the same tests are good. A new edit removes each of them.
- For Claude, two stops at the maximum time limit of 20 minutes count as a run. The records of earlier runs show the first two lines of such a stop: `Exit code 143` and `Command timed out after 20m 0s`. For Codex, no stop counts, because its `trace` does not show the time limit.
- The check removes code marks from the line of the task and from the command.
- The Codex part also removes the outer shell command around a text with the character `'`. This is for each role.
- A worker with no `trace` file gets no check. Only simulated workers of the Rust tests are such workers.
- A committed merge does not let a test command through that did not complete.
- The line `No test run:` has two meanings. In a report of a checker, the builder repairs nothing. In a result of the builder itself, the builder must run the missing part.

The limits:

- The check of the parts is a text check. A marked `cargo test --test one` counts as a run of `cargo test`. The checkers run the full test command after the builder.
- A good smaller part removes a stop of the full part, also if other smaller parts did not run.
- Codex finds no bad tests behind a pipe. Such a command gives `Hidden exit code:`.
- With no hook, the supervisor does not find a shell edit after the test run.
- Tests can write a file that git does not ignore, with new text in each run. Then an earlier part does not count.
- After a kill, the next try runs the tests, also with no edit.
- A command can give the exit code 143 and write the second line of a stop itself. The `trace` does not show the difference.
- A bad `build` or `repair` uses one try of `plan`. This is also for a test run that did not occur.

Not proved with the actual tool:

- The tests use a simulated `claude` and a simulated `codex`. No live session ran.
- Codex: the person has no account. An installed version can skip a hook that the person did not trust. Then the worker gets no warning and no refusal, but the wall stays.
- Codex: version 0.180.0 has the names of the hook events. Version 0.58.0 has no `PostToolUse`.
- Codex: no session showed if the `trace` has a command before its hook starts. No session showed if the hook input has the exit code.
- Codex: the format of `file_change` and `command_execution` comes from the tests of this project. So does the format of a command with the character `'`.
- Claude: version 2.1.358 has the names of the events. No live session showed the refusal of `StructuredOutput`, or a hook in `--settings` together with `--setting-sources ""`.
- Claude: no session showed the input that the hook gets after a stop.

Rule: docs/rules/safety.md, the lines with the mark D141, and rules 13 and 15 of `roles/builder.md`

## D142. Hollis shows and tells the runs

Set by: the person, 27 December 2026

- The cause: Grafana shows numbers. The person wanted to see the work of each worker, in plain words, and to speak with the factory.
- The design: `monitoring/hollis/` has a small Python server and one page. The server reads the run folders and `metrics.db`, and it writes nothing in them. It listens on `127.0.0.1` only.
- D143 tells how Hollis acts, and which tools its AI has.
- The code decides when there is news. The AI only writes the words.
- The page shows the tasks of all projects as one memory of Hollis. The person did not like one ball for each project.
- The page uses the package `three` for the graphics. `esbuild` puts it into `hollis.html`. The two packages have a fixed version in `package-lock.json`. The supervisor gets no package.
- The full page is in the repository, so a user needs no Node.
- The person wanted all numbers of Grafana in Hollis. `facts.py` reads the questions from the dashboard file, so the two always give the same number.
- The person gave the name Hollis on 28 December 2026.

Rule: `monitoring/README.md`, the part `## Hollis`. `tests/monitoring/hollis.rs` tests the walls.

## D143. Hollis acts on the word of the person, and an `order` lets it answer

Set by: the person, 28 December 2026

- The cause: the person wants to control the factory from Hollis, and not only look at it. The person also wants the work to go on at night, and gave Hollis the authority for the two answers.
- Each command has one card. The AI can only suggest a card. The code makes the text of the card from the records.
- The code does nothing before the yes of the person.
- The card is for one condition of the run. If the question, a paper or the pushed commit changes, the card does nothing.
- An `order` names its tasks and has an end time in the next 24 hours. A new AI with no tools reads the spec, the tests or the change before each answer. It says yes, no with its corrections, or the question waits for the person.
- An `order` does not touch a task of a different chat. The file `others.txt` in the data folder of Hollis names these tasks.
- An `order` starts a stopped run again only for a network problem, and only one time.
- The page signs each request with a key. The key is only for one start of the server. So a different command that gets the address after that can do nothing with it.
- The person removed the limits of the AI that speaks with the person. It has the tools, the settings and the services of Claude Code, and it keeps its conversations.
- The risk: that AI also reads the texts of workers and web pages. A bad text can make it use a tool with no card. The permission mode and the hooks of the person are the wall for that. The person knew this and selected it.
- A question of a hook or of a permission rule opens a window in the page. It shows each field of the exact input. Only the button is a yes. The key `Escape`, a closed page, an error and 120 seconds with no answer are a no.
- Auto mode refuses with no question. The window then shows the refused input. After a yes, Claude Code gets the words of the person, and auto mode examines the new try again. `guard.py` refuses each text that is different from the text in the window.
- A second AI with no tools tells what the input does. It can be incorrect, and the window says so. A part that it left out shows with no explanation.
- A delete, or a thing that is not clear, needs a hold of the button. The window starts with this rule.
- `guard.py` runs before each tool. An event or the text of a worker alone starts no tool. It refuses a command that answers, starts, stops or continues a run, because the card is the only path. This stops an error of the AI, not an attack: a script can hide the command.
- The voice is a mix of two voices of Kokoro with British sounds, lower and slower, with a quiet room. It is not a copy of an actor.
- The reader of an `order`, the web helper and the rewriter have no settings and no other tools. The reader can send a merge, so it only reads text.
- After the AI uses a tool, each card needs a press.
- A small guard command keeps the address and the key, and starts the server again after an error. The key is not on the disk, because a worker can use a free address.
- After each start, the person clicks `Open Hollis` on the page. The server then opens a new tab and gives it a one-time code from a file of the person. The click itself gets no code and no key. A worker that sends the same request only opens a tab. A PIN, Touch ID and a key on the disk were not safer, or were larger.
- The person wanted the wake words `Wake up, Hollis`, on for the person and off for each other user. The words do the same as the button and no more. A sound is no proof of who speaks. The sound goes only to Whisper on this computer. Whisper gets no hint, because with a hint it hears the wake words in silence.
- `install.sh` puts one question about Hollis to the person, only in a terminal. The default answer is no. A chat cannot turn Hollis on by accident.
- Hollis runs from a copy in `~/.local/share/codeumbrella/hollis/app`, because the project folder can move or go away. If a new copy does not start, the copy from before starts again.
- The settings of each role close the folders of 11 browser locations. A review found that a worker can read the key of Hollis there. The person said yes to this wall.
- Not done: Hollis has no card for a push, a new sheet or a change of the settings.

Rule: `docs/rules/safety.md`, the first part. `tests/monitoring/hollis.rs` tests each point.

## D144. The install shows Hollis and asks for the history and the charts

Date: 28 December 2026. Cause: the person approved four pictures of a new install.

- `install.sh` shows the ball of Hollis on a Mac in a terminal. With no such terminal, you see the plain lines.
- All its questions come before the work, so that the person can then go away. The default answer is no, and a no stays in a file.
- A yes to Hollis also starts the metrics exporter. It keeps the numbers and task texts of a run after its folder is removed.
- The charts are a second question, because Docker and a password that only the person makes are necessary.
- The install does not change a launchd file that is there.
- An error of Hollis, of the history or of the charts does not stop the install. All its lines are shown.
- The pictures of the ball are one file of 84 KB, so that the install needs no package.

Tests: `tests/install/hollis_switch.rs`.

## D145. Hollis on the phone goes through Tailscale

Date: 28 December 2026. Cause: the person wanted Hollis on the phone, and said yes to Tailscale.

- The server stays on the address of the computer only. Tailscale sends the requests of the phone to it. Without Tailscale, each device in the home network could try to come in.
- Hollis accepts only the account that owns the computer. Funnel, the public path of Tailscale, gets an error.
- The page on the computer shows a code of eight letters and digits. It works one time, for ten minutes. There is no limit for the tries, because a worker could use them up.
- The phone makes a pair of keys. The secret half does not go out of the phone. The computer keeps the public half, which lets nobody in. Thus the phone needs no new code after a start of Hollis.
- The Tailscale path starts and ends together with the server. A review found the cause: while Hollis is off, a worker can use his address.
- A review also found that a worker could use the address of Hollis during an update or after an error. So macOS holds the address, with the key `Sockets` in the launchd file. After `switch off`, the address is free.
- One phone at a time. A new phone, or the button `Turn off the phone`, puts the phone before it out. It also stops an answer that this phone started.
- The phone opens no tab on the computer, has no wake words, and lets no other phone in.

Rule: `docs/rules/safety.md`, the first part. `tests/monitoring/hollis.rs` tests each point with a simulated Tailscale.

## D146. Faster reruns and test commands

Date: 2026-12-28. The person asked for faster runs. Run data showed four causes of unwanted time, and a fifth came from a live run.

- A run of one test target counted as the full `cargo test`. With `full_tests`, each part of the test command needs a full good run. The script `test-cover` counts runs in parts. The supervisor keeps no knowledge of a language.
- The builder can have a bad run of only some tests, for example with an incorrect target name. A full good run removes it. A bad run of a checker stays.
- `test_before` used 6.4 hours in two days. The script `test-kept` uses a good result again for 24 hours, with the same commit, command and Rust version.
- A repair of the PR text started all checkers again. With `keep_if_only`, the good results stay. A checker that reads the changed paper runs again.
- The attacker ran the full tests at each attack. At this time it runs only the new, changed and bad tests. `check_tests` runs them all after the build.
- A worker cut the output of a test run with a pipe, and the cause did not stay. It writes the output to a file at this time.

## D147. A try counts only for the same fault, and a failed check gets its repair with no question

Set by: the person, 28 December 2026

- The decision: a failed check goes to a repair with no question. A try counts only for a fault that came before. A new solution comes before a stop.
- The cause: runs stopped after three tries, although each try had a different fault. A checker with no result used a try too. After a bad GitHub check, the person always had to answer.

The decisions about the count:

- The supervisor learns nothing about software work. The line `history` gives a step the number of its try, and the rule stays in the sheet. The other method was four new steps in the sheet.
- Two faults are the same if their lines `Fault:` are the same. So a checker copies the line of a fault that comes back. A bad report with no such line uses a try, because no step can tell that its fault is new.
- The same fault gets one try with the usual model and two with a stronger model. Then it gets one new plan and the same three tries. After that, the run stops with `Parked:`.
- `again_model` has one name for each provider. With only one name, a Codex worker gets the name of a Claude model and stops with an error.
- The limits are 200 dollars for the run and 20 starts of a step in one cycle. After them, each start uses a try. So a cycle has 22 starts at the maximum.
- An error in the commands of `history` uses a try, as before. So a broken command cannot make a circle with no end.
- The commands write the file `history-<step>.jsonl` in the run folder. No worker can write there.
- Only the six steps with a list of faults or a commit to compare have the line. All other steps keep their count.
- For the line `history` of `build` and `fix_merge`, see D164.

The decisions about the other parts:

- A new plan can change an approved test, so the tests question always comes after it.
- The planner can divide the task. The other demands go into one follow-up task, so the maximum of 3 files stays.
- Only a bad check of `GitHub Actions` goes to `repair`. Only such a check has a log that a builder can read. No code repairs a check with the result `cancel`.
- The line `Fault:` of a GitHub check has a number from the error lines of its log. So a different fault of the same check is a new fault.
- A GitHub check can become bad after the yes. Then `merge` stops the run, because a new commit must have a new PR question.
- After a stop with `Parked:`, the chat starts the next task of the queue, as after `Done`.
- The paper hook also checks the `.md` files of a Claude builder. It checks only new lines. It compares them with the clean copy. Before that copy, it compares them with the project. Thus an earlier line does not make the change larger. `ste_check` reads the full file, as before.
- A bad GitHub check gets one repair for each commit. With no new commit, the person sees the bad check.
- The number of a GitHub fault does not count temp names, ids and hex words.
- The inspector starts no step again after a stop with `Parked:`. The chat accepts such a stop only from the note of the maximum and the file `history-<step>.jsonl`.
- `max_tries` and the script have one value, with a YAML anchor.

The limits:

- A checker can give a fault that came before a new name. Then the fault counts as new, and only the two limits end the cycle.
- An error line with random letters gives a new number for each log. Then only the two limits end the cycle.
- No live session showed that a checker copies the line of an earlier fault.

The sub-points about `codeumbrella init --update` went from `docs/rules/sheet.md` into D120 and D122. Other short texts there went out too. D121, D140, `AGENTS.md` and `roles/planner.md` have their facts, or a different line does.

Three sentences went out of `AGENTS.md`, because `docs/rules/safety.md` has them: "A run cannot change these files.", "Git does not see it." and "It only reads."

Rule: docs/rules/sheet.md and docs/rules/safety.md, the lines with the mark D147

## D148. A line of the sheet runs the checks before a merge on this computer

Set by: the person, 28 December 2026

- The cause: the GitHub checks of one run took 76 minutes, and of a different run 132 minutes. The person waited for them before each merge.
- The person asked for a switch in the sheet. It stops the wait for GitHub, runs the checks on this computer and then merges.
- The line is `checks: github` or `checks: local`. With no line, it is `github`, so a project of today does not change.

The compared structures:

- The selected structure has no new step. The steps `show_github_checks`, `wait_for_joined_checks` and `merge` get the value of the line.
- The refused structure has new steps for the local checks. Many lists of steps then change, and the new steps do nothing with `github`.
- The selected wall on macOS is `sandbox-exec`, with rules that refuse all by default. The task tells that a command step runs the checks, so a worker step does not do it. With `codex sandbox`, each project must have Codex.
- The rules of the sandbox name each system service that a check can use. The refused list names only the keychain. A new service of macOS is then open.
- The secret paths come from the settings of the role `checker`. So the list has one home.

The other decisions:

- The supervisor knows no language. So the person writes each check as files in `.codeumbrella/local-checks`, where no worker can write.
- A check with no `image` runs only with the line `macos_checks_let_worker_code_read_tokens: true`. A `security` check of the PR showed that such a check reads the environment of other commands.
- The record has a checksum of the files of each check. So an edited check does not keep its good result.
- A bad check goes to `repair`, as a bad check of `GitHub Actions` does (D147). A repair with no new commit leads to the PR question.
- A fault of the setup stops the run, because it tells nothing about the code. It has the exit code 5, because 4 sends the run to `repair`.
- The number of a local fault does not count the random names of the copy and of the temp folder.
- The record `local-checks` is for one commit. A new commit of `join_master` gets new checks.
- `merge` sends the results again, because GitHub possibly did not get the first ones.
- `merge` stops at a merge queue. The queue makes a commit that no local check tested.
- `wait_for_joined_checks` got `on_bad_exit: 1`, so a fault of the setup stops the run there. Each other exit code also stops it.

The limits:

- One check has 3600 seconds, and its kept output has 1000000 bytes. The task gave no limit, so these are values of the plan.
- A check on macOS can read files that are not in the list of the role `checker`. Examples are `~/.aws` and a file with the login of Claude.
- A check on macOS can read the environment of other commands of the person. A test on macOS 27.0.1 shows that no rule of `sandbox-exec` stops this. A rule that refuses all does not stop it.
- A check on macOS that must have a different system service is bad.
- A command that moves out of the `process` group of a check can continue after its end.
- A container with an open network can connect to a server on this computer.
- After a hard stop of the supervisor, a container can continue. The next Docker check of the run removes it.
- With no PR checks on GitHub, the test with the actual sandbox runs there only after the merge.

Not proved with the actual tool:

- The tests use a simulated `sandbox-exec`, `docker` and `gh`. No sandbox can start in the sandbox of a worker, and no role has the socket of Docker.
- macOS accepts the text of the sandbox rules. The test `the_actual_sandbox_has_its_walls` proves the walls, but only out of a sandbox.

Rule: docs/rules/sheet.md, part The sheet: "The sheet can have one top-level line `checks`", and docs/rules/safety.md, part The local checks

## D149. A queue task can wait for an earlier queue task

Date: 28 December 2026, as a part of issue #149

- The cause: the person wants to give the factory a large work as a chain of small tasks. A bad step must hold the tasks after it.
- A line `Needs: <queue file name>` names the earlier task. The task is held until the newest run of that name is `Done` and has a record of its merge. `HEAD` of the project folder must also have the merge commit.
- Selected: `run --next` starts the first task that is not held. Refused: an error if the first task is held. Then one stopped task stops the full queue.
- Selected: the command keeps no result of the check. It does the check at each `run --next`, and again directly before the move of the file. Thus each change of the branch or of the run counts.
- Refused: a kept result with the commit of the branch. This is more code, and an incorrect kept result can start a task.
- Selected: the check looks in `HEAD`, because a run copies the project folder. It uses no network. If the commit is not there, the cause names `git pull`.
- Selected: an error of the check holds the task and becomes its cause. An unknown name also holds the task. Refused: an error that stops `queue`, because the person then does not see the other tasks.
- With a file name from before, the check can find an earlier run. So `queue` and `run --next` show the run that freed a task. Refused: a kept list of the used names.
- Refused: a new option that frees a task. The person can remove the line `Needs:`.
- The queue stays one folder with no scheduler. Only `run --next` starts a queue task.
- The limit: a revert keeps the merge commit in the branch, so this check does not find it. The step `test_before` tests the new code.
- The limit of the supervisor was 3000 lines for this work. A refactor made room for the check.
- The task gave the number D138 for this entry, but a different entry had that number.
- Not in this change: tracked files that keep the demand, the interface, the tested commit and the test result. No check stops a change that breaks a kept interface. The two need a step of the sheet, so they are a new task.
- Hollis gives no card for the next task if the first queue file has a line `Needs:`. `run --next` can start a different task, and the card would show the incorrect one.
- `docs/rules/safety.md` was above its size limit after the merge with D143. So these causes and results went out of it, and each rule stays:
  - An answer names its step. Thus a yes for the tests cannot become a yes for the merge.
  - A project test can change files in the work copy, and the role `checker` writes no file by rule. So `test_before` is a different step.
  - An answer and a resume get the lock first. Thus no second command answers an active run.
  - The push gives the full name of the run `branch` two times. Thus it cannot go to a different `branch`.
  - A browser keeps the key of Hollis, and that key gives the answers of the person.
  - Without the Codex network proxy, a Codex role that has network settings gets the full internet.
  - A paper that a step writes is not compared before that step. Thus a writer can run again after a try that broke its paper.
  - `status` removes terminal codes. So its lines cannot change what the terminal of the person shows.
  - The Codex settings of `user` let the software start a server on the same computer.
  - `save_lessons` refuses links. Thus only a file of the paper goes into the lessons file.
  - The steps `follow_up` and `correct_follow_ups` come after the push. Thus no commit of the learner goes to GitHub before a new check.

Rule: docs/rules/safety.md, the line with the mark D149

## D150. The tests of the factory use less time

Date: 28 December 2026. The person decided that work that makes the runs quicker comes before all other work.

The causes, from the measurement below:

- Five setups in `tests/sheet/` made the same git project, or went through the same steps, for each test.
- Each test wrote its own simulated commands. macOS examines a new command file at its first start. That start took 178 milliseconds, and the second start took 4 milliseconds.
- Each test read and parsed the default sheet again.
- The supervisor looked for the end of a worker only each 500 milliseconds.
- One test started a second `cargo test` with a time limit. On a busy computer, it gave 9 incorrect bad results.

What the tests do at this time:

- Selected: the files of a finished setup stay in memory, and each test writes its own copy. Refused: a finished folder on the disk. That folder stays after the tests.
- Selected: no limit for test commands that work at the same time. Each command has less work, and a wait has only a limit of silence.
- Refused: a lock for one test command at a time. The wait counts in the 20 minutes of a worker command.
- Refused: fewer threads on a busy computer. The test tool reads its number of threads before the first test.
- Selected: each different text of a simulated command is one shared file. The folder of a test has a link to it. Refused: one folder with all commands. Many tests write more files into their own folder `bin`.
- The shared files are in `target/tmp` of the work copy. They stay after the tests, and `cargo clean` removes them.
- Selected: the test target `temp_folders` does the full check of the folders that stay. Its name is the last one, so `cargo test` runs it last. Refused: a line in a script, because a person who types only `cargo test` does not get that check.
- Selected: the record has only the paths of the folders that stay. Refused: the number of each test `process`, because a sandbox can refuse to look for it. Thus a folder of a test that works at this time gives no bad result.
- A kill of a test command can keep folders. They are not in the record, because a kill is no fault of a test.
- The full check does not count a folder that `install.sh` or `init --update` made. The person decided this, because these commands can work at the same time.
- The full check makes the record empty, also after a bad result. Thus one fault gives one bad result.

The measurement is from 28 December 2026, on one Mac. No other test command of this work ran at the same time. Other work on the computer was possible. The base is the commit `f6dec14`. The build is not in the times.

| Full `cargo test` | Before | After |
|---|---|---|
| One run alone | 422 s | 198 s |
| Two runs at the same time, in two folders | not measured | 531 s and 533 s, the two with the exit code 0 |

Two runs at the same time are thus slower than two runs one after the other, which need 396 seconds. They gave no bad result.

| Test target | Before | After |
|---|---|---|
| `sheet` | 216.7 s | 110.8 s |
| `project_rules` | 50.0 s | 4.5 s |
| `engine` | 34.4 s | 21.4 s |
| `monitoring` | 30.6 s | 14.3 s |
| `scripts` | 28.0 s | 11.4 s |
| `claude` | 25.3 s | 7.3 s |
| `main` | 14.3 s | 13.5 s |
| `install` | 5.9 s | 5.9 s |
| `roles` | 3.8 s | 3.8 s |
| `log` | 2.0 s | 0.7 s |
| `fuzz` | 0.6 s | 0.3 s |
| `skills`, `graph` and `codex` | less than 0.1 s each | less than 0.1 s each |
| `temp_folders` | not there | less than 0.1 s |

The ten slowest tests before the work:

| Test | Before | After |
|---|---|---|
| `merge_queue::the_run_waits_for_the_entry_and_keeps_it_after_a_restart` | 51.9 s | 26.3 s |
| `temp_cleanup::a_run_of_the_small_test_files_keeps_no_folder` | 50.0 s | not there |
| `local_checks::the_time_limit_ends_a_check` | 37.7 s | 3.4 s |
| `merge_queue::with_no_answer_of_the_second_read_the_wait_reads_again` | 32.1 s | 10.2 s |
| `required_checks::no_child_stays_after_the_output_limit_or_a_runner_fault` | 30.7 s | 3.2 s |
| `hollis::only_the_page_of_the_person_gets_the_facts_and_a_card` | 29.2 s | 13.0 s |
| `merge_queue::a_removal_with_a_different_pr_head_is_no_fact` | 28.2 s | 12.5 s |
| `merge_lock::the_lock_stays_while_the_end_is_not_known` | 26.9 s | 13.0 s |
| `required_checks::a_shell_with_no_process_group_starts_no_runner` | 26.5 s | 2.5 s |
| `required_checks::no_child_of_a_good_runner_stays` | 26.4 s | 2.4 s |

The ten slowest tests after the work also have these six:

| Test | Before | After |
|---|---|---|
| `approved_tests::the_line_of_a_lesson_test_with_a_function_name_goes_to_github` | 19.6 s | 20.6 s |
| `join_master::only_good_checks_with_a_result_are_good` | 25.9 s | 19.6 s |
| `outdated_test::a_jq_error_in_the_new_step_stops_the_run` | 17.1 s | 14.7 s |
| `github_checks::the_time_limit_ends_the_step_and_the_text_tells_it` | 14.6 s | 11.4 s |
| `lessons_keep::a_step_removes_only_a_lock_of_an_ended_command_of_its_own_run` | 16.8 s | 11.0 s |
| `builder_hook::the_hook_ends_if_its_input_stays_open` | 21.5 s | 10.9 s |

The four causes come from one more full run of each version, with timers that are in no commit. The seconds are the sum of all threads, so they are more than the time on the clock.

| Cause | Before | After |
|---|---|---|
| Setup: the five shared setups at the time of the measurement | 468 times, 953.0 s | 437 times, 26.4 s |
| Sheet read: the default sheet | 2571 times, 28.7 s | 13 times, 0.2 s |
| Command starts: new command files | 6329 files | 988 files |
| Pauses in the Rust code of the tests | 1512 waits, 138.3 s | 1834 waits, 50.3 s |
| Wait for a worker | 567 waits, 373.9 s | 569 waits, 228.1 s |

The timer of the sheet counts only the test commands. The timer of the setups also counts the copies.

The measured numbers are from before the last repair. That repair merged two of the five setups: `copy_repairs.rs` uses the setup of `copy_tests.rs`. So `tests/sheet/` has four shared setups at this time.

Rule: `tests/AGENTS.md`, part `Test layout`: "A test waits with `wait_for`, and gets the default sheet and its tools from `tests/common/mod.rs`."

## D151. The roles limit the time for test runs and measures

Date: 28 December 2026

- The cause: in `run-1798491612-4598`, the builder got to the time limit of 60 minutes. Test runs and measures used 38 minutes of that time.
- The builder runs the small tests while it edits, and the full test command after its last edit. A second try reads the earlier `trace` files of its step. So it does not run again a measure for the same code.
- The planner asks only for a measure that is necessary for the task or a decision. The plan attacker refuses a plan with more full test runs.
- The check of the supervisor for the test run of the builder stays as it was.

Rule: roles/builder.md, rule 18. roles/planner.md, rule 21. roles/attacker.md, rule 6

## D152. A worker that does work is not stopped by the clock

Date: 29 December 2026

- The cause: in `run-1798491612-4598`, the builder got to the limit of 60 minutes while its commands were active. The inspector started a second try.
- The limit of a step counts the time with no new output of the worker. New output is a longer `trace` file. Claude writes a line each 30 seconds during a command.
- The limit in total is 3 times the limit with no output. So no worker that was good before stops sooner.
- The stop text tells which limit stopped the worker.
- At a limit, the supervisor ends the commands of the worker, and then the worker. It uses the functions of `stop`, with no file `stop.<number>`. So these functions moved to `src/engine.rs`.
- It does not find a background command if the parent of that command ended before.

Rule: docs/rules/sheet.md, the part about the two time limits.

## D153. Only one test step works at a time on the computer

Date: 29 December 2026

- The cause: `check_tests` had a median of 4.1 minutes alone, and 13.2 minutes with other runs that tested. `test_before` had 56 tries for 25 pairs of commit and test command.
- A step can have `one_at_a_time: true`. The default sheet has it on `test_before` and `check_tests`.
- The position is one lock of the system in the folder of the list of projects. `src/main.rs` gives the path to the supervisor. A library test gets none.
- The supervisor takes it before `skip_if`, so `test-kept` looks one time, after the wait. It frees it after the log and the notebook have the result.
- In a fan, the part frees it when its worker ends. A fan part has no `skip_if`, and `test-kept` reads only the lines of `test_before`. So no run reads a result of a fan part, and no run waits for a slow checker.
- A project in the temp folder takes no lock. Without this, `cargo test` below `check_tests` waits for its own parent. A project in a work copy takes none for the same cause.
- A lock file that does not open gives one line, and the step works. The lock is for speed. It is not a wall.
- The local check of `checks: local` takes no lock. The test runs of chats and of the builder take none.
- The result of the builder does not replace the result of `check_tests`. That makes the check weaker.

Rule: docs/rules/sheet.md, the part about `one_at_a_time`.

## D154. A command that names no test target does not make a test step bad

Date: 29 December 2026

- The cause: in `run-1798411816-1344`, all tests were good. The checker had put the mark on `cargo test --test`, which only lists the targets. The step was bad, and the second try used 586 seconds.
- `test-cover` gives the exit status 4 for a bad command that names no test target. The supervisor keeps no knowledge of a language.
- The checker step is then good only if the full part has a good run after that command. Each other part needs a good run, as before.
- A bad run of a target that exists stays bad, also with a good run after it. So a test with a random result does not become good.
- If the script is not sure, it gives no 4. Examples are a quotation mark, `$`, the word `-p`, and a `Cargo.toml` with the line `[[test]]`. A target of a package below the root is also an example, because a checker can work in that folder.
- The check of the builder stays as it was. It permitted an incorrect target name before, if a good run of the full part comes after it. A good run of one different target is not sufficient.

Rule: docs/rules/sheet.md, the part about `full_tests` and `test-cover`.

## D155. A goal becomes a list of small queue tasks

Date: 29 December 2026

- The cause: a person or a chat cut a large work into tasks and wrote each task file. An incorrect name in a line `Needs:` held a task with no end.
- A worker proposes the tasks and only reads. A command step with no AI checks the list and sets the sequence. The person gives the yes before the tasks go into the queue.
- One sheet or two: solution A adds the steps of a goal to `graph.example.yaml`. Solution B adds a second sheet, `goal.yaml`. The person selected A. With B, `answer`, `resume` and `init` must change. The models are then in two lists.
- The rules of a goal: the rules of the merge steps go to the new page `docs/rules/merge.md`. The rules of a goal then go to `docs/rules/sheet.md`. A different solution was a page `docs/rules/goal.md`. But a changed step must change `docs/rules/sheet.md`, which was above its limit. The person selected the first one.
- The word `Listed`: the notebook keeps the status `Done` for a goal. Solution E adds a status to the supervisor, and then `clean`, `status` and `requeue` change too. Solution F shows the word only in the exporter and in Hollis. The work uses F, because it changes less.
- The page of Hollis: `My memory` shows `At work` for a goal that is `Done`. Solution G corrects the page, but its build needs packages from the internet. Solution H sends the status `Done` to the page, which then shows `Merged`. That is not correct. So the work keeps the limit, and `README.md` tells it.

Rule: docs/rules/sheet.md, the part "A goal".

## D156. A step waits while the computer is too busy

Date: 29 December 2026

The cause: on 27 December 2026, six runs stayed at their first test. The computer load was more than 100. The person decided on a pause, not on a longer time limit.

- The limit is one block `busy` at the top level of the sheet. We refused a line in each step, because a person can then miss one step. The load is one value for the full computer.
- The supervisor reads the load with `sysctl -n vm.loadavg`. We refused a system function, because it uses `unsafe` code or a new package. The person decided that one bad read does not end a wait. Three bad reads one after the other end it.
- The step waits for the load before it gets the test position. We refused the other sequence, because the run then holds the position during the wait.
- The maximum is for the wait for the load only. We refused a maximum for the wait for the position. With one, two test steps can work at the same time (D153). Each step with the position has a time limit, so that wait has an end.
- The two waits use the same sign and event types, with the field `why`. A file or an event with no cause comes from an earlier version. It is a wait for the position.
- A merge does not wait for the load, with the list `no_wait`. We refused a line in each step of the merge, because it changes steps of the sheet. A run that waits with `merge.lock` stops other runs after 2 hours.
- The exporter keeps these waits in the new table `pauses`. We refused the table `waits`, because its numbers of the questions must stay correct.

Rule: the comments of `graph.example.yaml`, and `docs/rules/sheet.md`, the lines with the mark D156.

## D157. The step `recall` reads the task from the notebook

Date: 29 December 2026

- The cause: `recall` read the task from `task.txt`, which only `run --next` makes. A run from `codeumbrella run "<task>"` got a good result with no search and no warning. From 27 to 29 December 2026, eight of eight such runs gave this result.
- Solution A: the step reads the field `task` of `state.json`, which each run has. Solution B: the supervisor also writes `task.txt` for a direct task. We refused B. It is new Rust code, and it puts the same text into a second file. A run from before the change has no such file. With B, `codeumbrella queue` can also show a direct run with no ended step as `Not started:`.
- The first line is the first line that is not empty, as in the question note. A direct task can start with an empty line.
- With `muninn` on the computer, the step has three causes for no text to give it. Each one gets its own text.
  - `jq` gives no task text from the notebook.
  - The first line starts with `-`, and no file gives a text. The task names no file, or each file that it names starts with `-`.
  - The task has no text.
- A step with no search tells the cause, and its result stays good. The hits are a help, not a wall (D105).

Rule: docs/rules/sheet.md, the lines about `recall`.

## D158. A command that names no test target keeps the good runs before it

Date: 29 December 2026

- This entry changes one point of D154. In that point, the good run of the full part had to come after the command.
- The cause: a checker ran 18 targets one after the other. One command in the middle had the name of a folder with no target. All targets were good, but the step was bad.
- The reason: such a command starts no test, so it can change no result. Thus the good runs before and after it count together. All other rules of D154 stay.
- We refused solution B: first remove each command with the exit status 4, then check the others. A second list and more code are necessary for it. Thus the supervisor gives all marked commands to the same check.
- `test-cover` also gave the exit status 4 for some commands that run tests. Two examples are `--tests --test nope` and `--test --test b`. `cargo` runs tests with them, so the script gives no 4 for them.

Rule: docs/rules/sheet.md, the line about `full_tests` and `test-cover`.

## D159. One yes for a goal starts its task runs

Date: 27 December 2026 for the task, and 29 December 2026 for the work.

The cause: the person had to start each task of a goal, and answer its two questions.

- The structure: code of the supervisor starts, watches and answers the runs. Each task run is a different `codeumbrella` command. We refused a shell text in a step, because a project can change its walls. We refused threads in one command, because a stop of one run then ends all runs.
- A follow-up: a fault does not become a new task in this work. It has three parts. A fault becomes a new task. There is a maximum of such tasks. After the maximum, the person gets a question. A bad test stops the goal, and the person sees a bad example at the last question.
- The block is opt-in. So the default path of a goal stays as it is.
- The rule gives only a yes. A question that comes again gets a new yes only if the work changed, and 3 yeses at the maximum.
- A run of a goal sets no version. Only `copy_trial` sets it, so two task runs make no `conflict`.
- `codeumbrella clean` keeps the copies of a stopped goal and of its open task runs.
- A commit can get into a branch after the last question. Then the goal goes back to `copy_trial`, and you see a new question.

Rule: docs/rules/sheet.md, the part "The conductor".

## D160. `CHANGELOG.md` has only the parts of Keep a Changelog, and an entry for each version

Set by: the person, 29 December 2026

- The cause: the part `What you must do` is not a part of the standard. An AI recommended it on 27 December 2026. The text was almost the same in each version.
- The usual steps of an update are in `README.md`, in the part `After you install a new version`. A special step of one version is in the line of its change.
- 141 versions, from 0.1.0 to 0.1.140, had no entry. Three AI helpers wrote the entries from the commits. A fourth helper compared all of them with the commits and corrected seven faults. It did not read most of the code changes, so a small fault is possible.
- An entry for a version with no change for a user says that. Thus each version is in the file.

Rule: rule 7 of `## Rules for growth` in `AGENTS.md` and `docs/rules/versions.md`

## D161. The version number tells the type of the change

Set by: the person, 29 December 2026

- The cause: `scripts/set-version` always added 1 to the last number. So a large new part and a small repair looked the same.
- The decision: the project follows Semantic Versioning. Before 1.0.0, a new line in a part that is not `Fixed` or `Security` changes the middle number. If there is no such line, the last number changes. Only the person changes the first number. No earlier version gets a new number.
- How the script finds the lines of an earlier version had three designs. Method A compares with the tag of the last release. GitHub makes that tag only after the merge. Some copies in the sheet have no tags, and a worker can write a tag.
- Method B compares with `CHANGELOG.md` of `origin/master`. A PR by hand can merge a line with no new version, and method B does not count that line. Method C compares with `CHANGELOG.md` of the commit on `origin/master` that set the version of today. The script uses method C.
- The script counts equal lines in the full file, so a line that only moved is not new.
- The limit: the step `repair` does not start the script again. After a repair that moves an entry to a different part, the number stays until the next merge of master.
- The limit: two runs with different types of change set different numbers. The version files then have a `conflict`, as D140 tells. Solution A: `join_master` uses the version files of master. This changes the sheet and a wall of the merge. Solution B: the sheet stays as it is, and the documents tell the limit. We use B, because the second look costs time but no incorrect version merges.

Rule: `docs/rules/versions.md`

## D162. A saved set of tasks measures a change of rules or model

Set by: the person, 27 December 2026

- The decision: build it. One command runs the saved tasks on demand and writes the result, the cost and the time. It does not start by itself.
- The cause: the person sees with numbers if a change of the rules or of the model helps.
- Four solutions. A: a script makes a scratch project for each task and starts the usual `codeumbrella run`. B: a new command in the Rust code. C: a full run with a simulated GitHub. D: the numbers of the usual runs.
- We use A. B adds code to the supervisor. C also measures the merge, but rules and models have almost no effect there. D compares different tasks.
- A hidden check of each task tells good or bad. The command also measures the tests and the checkers of the factory, so they cannot tell it.
- No person answers `look_at_tests` in a scratch project. So the scratch copy of the sheet skips the question. The sheet of the person does not change.
- The hidden check runs code of a worker. So it runs only in the macOS sandbox, with no network. With no sandbox, no run starts.
- The position of the scratch folder had two solutions. A: `~/.cache/codeumbrella/measure`, where no worker can write. B: refuse a sheet with a Codex role that writes in the temp folder. We use A, because with B the person cannot measure Codex.
- A scratch run gets its own config folder. `codeumbrella` adds each project out of the temp folder to a list. The list of the person must stay the same.
- The macOS sandbox does not stop a read of the environment of other commands. A: the command starts only with the line `macos_checks_let_worker_code_read_tokens: true` in the sheet. B: only `README.md` tells the limit. We use A, so that the person says yes to this risk.

Rule: `README.md`, the part "Measure a change of rules or model"

## D163. The last question of a goal tells all that the person must know

Set by: the person, 29 December 2026

The causes, from two helpers that examined the conductor:

- The rule that answers for a task run does not read the part `For the person` or the lines `Not run:`. So a manual step could stay hidden.
- A trial branch that moved back did not have the work of a task, but the question came.
- The PR text told that the tests and the examples ran, also with no test command.
- A kill of only a task command stopped the goal. With no `ps`, a `resume` could start a second command on a task run.
- The copies of a goal did not get a git name that only the project has.
- `open_goal_pr` did not check the branch head of `work`.
- The person said no at the PR. Some headings of manual steps did not count, and a count of 0 hid a fact that was not known.
- A text of a worker can have a link to a chat with an AI. The goal PR text sent it to GitHub.

The decisions:

- One shared shell text checks the merge commits for three steps. A record of the supervisor alone would not help a goal from an earlier version.
- A kill starts the task again one time, because the goal then goes on with no person.
- A kernel lock on the file `lock` stops a second command. A `ps` can give no text and no error for a live command.
- `status` reads the clean copy of the trial branch, so it uses no network.
- Decision 17: the goal PR text loses each link to a chat with an AI. `[chat link removed]` shows its position. A stop has no next step, because no worker can change the spec of a `Done` run. The question keeps each link, because it does not go to GitHub. The list of hosts is in the sheet.
- A second design removed each address that is not on GitHub. A manual step must keep its usual address, so we did not use it.
- Decision 18: a count that is not known gives the known number. It also gives the count of the tasks with no known fact. So a 0 cannot hide a manual step or a changed test.
- A worker can move the branch of the work copy and move it back. The check does not see that.

Rule: docs/rules/sheet.md, the part "The conductor", and docs/rules/safety.md, the part "Locks, stop and repair".

## D164. The text of a yes gets to `build` and to `fix_merge`

Set by: the person, 29 December 2026

- The cause: each step gets only the result of the step before it. After a yes, a command step comes next, so no worker got the text. It stayed only in `log.jsonl`. Then a worker did not do a correction, or the correction cost a repair.
- D1. `events.jsonl` has no name of who gave the text. Solution A reads the start of the text. Solution B adds `--by` to `answer`. We use A, because the supervisor stays as it is. A text with no known start names `the person or a chat`.
- D2. Solution A is a line `history` with one `jq` command. Solution B is new code in the supervisor. We use A, because it is simpler. The count of the tries stays the same.
- D3. A new plan can skip the tests question. Then `build` gets no text. The checkers continue to look for the points of that text.

Rule: `docs/rules/sheet.md` and `docs/rules/merge.md`

## D165. One page `plan.md` shows the plan of a goal

Set by: the person, 29 December 2026

The cause: the tasks and their results were in many files. The person wants to open one file.

The decisions:

- D1. Solution A is one function in `src/main.rs` that writes the page. Solution B puts the code into `src/engine.rs`. We use A, because the functions that find a task and its cause are in `src/main.rs`.
- D2. The link to the full goal needs a file. Solution A writes the goal text into `task.txt`. Solution B links to `state.json`. We use A, because a person cannot easily read JSON.
- D4. `status`, `stop` and `requeue` work with no sheet. The page reads it only if it is good. With a bad sheet, it uses the step name `copy_trial` for the last new copy of the goal.
- D6. A complete task follows the same rule as `status`. So the page and `status` give the same count.

Rule: `docs/rules/sheet.md`, the part "The page of a goal".

## D166. The tests keep no loop, use 6 threads, and a chat runs one full test at a time

Date: 30 December 2026

- The cause: `SLOW_DF` waited for a file in a folder that its test removed. In 25 runs of one test, 22 left a loop. On 30 December, 38 loops were at work, and the oldest started 10 hours before. One loop of a local check test stayed for 16 hours after a kill.
- A second cause: each minute with a load above 60 had a full test at work. The computer has 12 cores. Two measurements compared 6 test threads with 12. The commands that wanted a core went from 31 to 12, and from 26 to 19. The tests used 0 to 21 % more time.
- Solution A puts a counter in the head of each loop. Solution B is one shared shell function in `tests/common`. Solution C only looks at the folder. We use A. The scripts are constant texts for different shells, so B changes many more files. A kill can keep the folder, so C does not help.
- The maximum is 1800 seconds. Each wait of a test has a limit of 120 seconds with no new sign. The waits of one test with such a loop are 1200 seconds or fewer in total. This number comes from the code, not from a measurement.
- A test in `tests/project_rules` finds a loop with no maximum. This check reads the text of the code in the test files.
- Some of these tests also read named scripts from the test files. A usual edit of such a script can make its test bad. Then the test changes with the script.
- A chat starts a full test with `lockf`. A worker takes no lock, because its sandbox cannot write the lock file.
- The local check takes no lock, because it can hold `merge.lock` during the wait.
- This decision changes only the part of D153 about the test runs of chats.

Rule: `AGENTS.md`, the part "Commands".

## D167. After a merge of master, each decision number is there one time

Set by: the person, 29 December 2026

- The cause: two runs wrote the entry D161 on the same day. The file joins with `merge=union`, so git reported no problem. The marks then pointed to two entries. In the same join, the changelog lines of the version that merged first stayed below `[Unreleased]`.
- The work goes into `scripts/set-version`, which the steps call. A second script that the sheet starts gives the default sheet knowledge of this project.
- `join_master` refuses a version script that changes other files than version files. That wall stays. So a number that comes two times makes the step bad, and the run goes to `take_master`. `set_version` then changes the number, and all checkers look at it. The person gets the PR question again.
- The changelog lines usually need no second question. The script also moves the lines of master in the clean copy of master, so `join_master` accepts `CHANGELOG.md`. With no line of master to move, a moved line of the run makes `join_master` bad.
- The marks had two solutions. One reads the git history. The other compares the work copy with `origin/master`. The person selected the second one, because it is small. It found all marks in two earlier merges, and no other line. Each line of an entry of the run is a line of the run.
- The rule has two known limits. First: a line of the run about the entry of master also gets the new number. Second: master has no file with the name of a moved file. So each line of a moved file is a line of the run.
- The script changes no file below `tests/`, because the step `push` refuses a changed approved test. The output names the file.
- A very large number had two solutions. One counts only the entries that are there. The other refuses a number above 9999. We use the second one. `awk` cannot add 1 to a very large number, so the first one can give one number to two entries.
- The number D134 comes two times on master. It stays, because nobody can tell which entry a mark names.
- Two tasks of one goal can have the same new number. Then `copy_trial` stops the goal. The person gives one entry a different number in the trial branch, and starts the goal again with `codeumbrella resume`. `copy_trial` has no `merge.conflictStyle=diff3`, so git can mix the lines of two new entries there.
- The changelog had two solutions. One looks only below `[Unreleased]`. The other compares each entry with `origin/master`. The person selected the second one. A clean merge can put a new entry of the run below a version of master.
- Three known limits of the changelog rule. First: a new entry with the same text as an earlier entry counts as a second copy below a version. The script removes it there.
- Second limit of that rule: a run cannot move an entry of master to a different version. It also cannot add one to an earlier version with no correction there.
- Third limit: master can change the text of an entry. An earlier text in the work copy then counts as an entry of the run.
- With no changelog entry on `origin/master`, the script moves no changelog entry. If not, a run that adds a first changelog gets all its versions below `[Unreleased]`.
- The script selects the version number from the corrected changelog. If not, an entry that git put below a version does not count. A second start then gives a different number.
- The idea of the person: each task gets its number at the start, from a list that all runs see. The cause against it: a PR by hand does not see that list. So the check after the merge stays necessary, and it is sufficient alone.
- It replaces the sentence of D140 about two runs with the same number.

Rule: docs/rules/versions.md, part After a merge of master

## D168. The four readers check the change first, and only then the full tests run

Date: 30 December 2026

- The cause: since 27 December 2026, 35 of 102 checks had good tests, but a reader refused the change.
- The middle time of `check_tests` is 453 seconds. The longest reader has 109 seconds.
- For these 102 checks, the change saves approximately 264 minutes and costs 123 minutes.
- Solution A is a second fan. `check` has the four readers, and the new step `run_tests` is a fan with only `check_tests`.
- Solution B makes `check_tests` a usual worker step. We use A.
- The second check and the start after a stop work only for a part of a fan. So B needs new code.
- The person refused a kept test result. So `run_tests` has no line `keep_if_only`.

Rule: `docs/rules/sheet.md` and `docs/rules/safety.md`.

## D169. The builder steps run only the tests that their change can break

Date: 30 December 2026

- The cause: from 27 to 29 December 2026, the builder steps did 187 of 412 full test runs. These are `build`, `repair`, the merge repair and `simplify`.
- In 89 tries, the first full run was good in 73. A try used approximately 21 minutes for tests.
- One more repair with its checks uses approximately 15 minutes. A second chat counted 82 tries and 23 % bad.
- With D169, the builder and the simplifier run the test targets that their change can break. `check_tests` and the check before the merge run all tests.
- Solution A puts the rule into the rules pages, and changes only a text of the supervisor. Solution B lets the supervisor select or check the targets. We use A. B needs a supervisor that knows the test tool of a language.
- A test target is a part that a language page names in its part `## Run the tests`. With no such part, the worker runs all tests.
- The change of a step differs. In `build` it is the full change of the run branch. In `repair` it is each edit of the step, also of an earlier try with no good test run.
- In the merge repair it is the full change of the run. The tests of the default branch did not run with this work. For the simplifier it is its own edits.
- The supervisor removes the exit code of an incorrect target name only after a good run of all tests. This check does not change.
- A change can break no target. Solution A runs one target of the test part. Solution B runs all tests. Solution C changes the check of the supervisor. We use A. B is a full run with no use, and C changes a wall.
- This changes two points of D151. The first is the full test command after the last edit. The second is the one full run that a plan can have.
- After 10 runs with the new pages, a chat compares them with the 10 runs before.
- The chat compares the middle time of a run and the middle count of bad results of `check_tests`. It also gives the number of runs that stopped, for each of the two groups.
- The time of a run is its line `Time:` of `status`, the sum of the worker times. Only runs with a merge count for the two middle values, because a stopped run looks too short.
- A bad result of `check_tests` is a line in `log.jsonl` of the run.
- If the middle time increases, the rule of before comes back.

Rule: roles/builder.md, rules 13, 15 and 18. roles/simplifier.md, rule 6. roles/languages/rust.md, part Run the tests. roles/planner.md, rule 21. roles/attacker.md, rule 6.

## D170. The version script has one more wall against git settings and bad file names

Set by: notes of `check_security` and `check_review` in run run-1798585393-6510, 30 December 2026

- The script runs with no sandbox in a folder that a worker can write.
- With `log.showSignature`, `git log` can start a signature command. An automatic `security` review of 30 December names this attack too. The check of the setting names stops it today, and this is one more wall.
- `git show` can also show a signed commit at the position of `Cargo.toml`. So the script reads that object only as a file.
- On macOS, `echo` changes a backslash in a file name. So the output, the errors and the commit message had a different name.
- The check of the folder name `.git` read only small letters. macOS sees `.GIT` as the same folder.

Rule: `docs/rules/versions.md`, the parts "How the script finds the new lines" and "After a merge of master".

## D171. The chat answers the two questions for issues 149 and 161

Set by: the person, 27 December 2026, and again on 30 December 2026

- One chat owns the work of issues 149 and 161. On 27 December, the person let it answer `look_at_tests` and `approval` for this work.
- `AGENTS.md` did not tell this, so checkers reported such answers as a possible fault.
- Before each answer, a different helper examines the plan or the change. The chat does not merge if that helper says no.
- The text of each answer starts with `The chat gave this yes, not the person` or `The chat gave this no, not the person`.
- Three things continue to go to the person first:
  - a weaker safety wall
  - money that the work spends out of the factory
  - a removal with no yes of the person
- The permission is only for the chat that owns the two issues, and not for a run of a goal. `look_at_tasks` and `approve_goal` do not change. (D183 changed this for `look_at_tasks` and `approve_goal` only.)
- For all other work, the rules of before stay.
- This permission ends when the work of the two issues is complete. The chat then gives the person the question if the sentence can go out of `AGENTS.md`.
- The sentence "Do not copy its text into a second file" went out of `AGENTS.md`. Point 3 of its part "Keep this file short" has that rule.

Rule: `AGENTS.md`, part "What only the person does".

## D172. The page of a goal keeps the started tasks in the notebook and examines the run folders

Set by: the task for small faults of the goal page, 30 December 2026

- Only the command of a goal knows which task commands it started. Each other command writes the page too.
- One solution stops the page of a task command while the goal works. Then `status` can write an incorrect page.
- So the notebook of the goal has the list `goal_started`. It repairs each writer of the page. The list counts only while the goal command works.
- The older readers of run files follow links. A change of these readers also changes `run --next`, `stop` and other commands.
- So the page examines some files of each run before it reads them. It examines the run folder, `state.json`, `events.jsonl`, `lock` and `merged`. A link there gives no page, because an empty file can give an incorrect result.

Rule: `docs/rules/sheet.md`, the part "The page of a goal".

## D173. The merge steps have no hidden character, no locked file and no PR text in the commit body

Set by: notes of `check_security`, `check_safety` and `check_review`, 30 December 2026

The line about the joined code:

- The line `Joined code:` kept characters such as U+202E, so text of a worker could look different.
- One solution adds the numbers to that line. The other one gives the list of `clean` its own `jq` function. The work takes the second one, so the list has one position.

The locked files:

- `join_master` did not look for locked files again. The default branch can give a file a new path in `.github`. Then git can put the edit of the run there.
- One solution compares the joined commit with the default branch in the locked folders. The other one does `no_locked_files` again. The work takes the first one, because the second one needs a new step and a new path.
- A person who removes a folder from `no_locked_files` must also remove it from `join_master`.

The age of the heartbeat:

- GNU `find` accepts an age of almost 3 minutes with `-mmin -3`. The `find` of macOS 27.0.1 does this too.
- One solution is `! -mmin +2`. The other one compares the time in `alive` with `date`. The work takes the first one, with no check of the file text.

The body of the merge commit:

- `merge` gave no `--body`, so a GitHub setting could copy the PR text into the commit.
- One solution gives an empty body. The other one gives a fixed text. The work takes the second one, because no run shows how GitHub uses an empty body.

Limits:

- A line such as `Closes #1` in the PR text on GitHub can close that issue at the merge, as before. `--body` does not stop that.
- The title of the PR stays in the title of the commit (D133). A worker writes that title.
- With a merge queue, GitHub makes the message, so the body has no effect (D124).

Rule: `docs/rules/merge.md`.

## D174. Two runs that each add a changelog line merge with no conflict

Set by: the task for the changelog merge, 30 December 2026

- Runs that work at the same time each add lines to `CHANGELOG.md`. From 28 to 30 December 2026, `take_master` got a `conflict` 20 times. `CHANGELOG.md` was the first file 14 times.
- D140 gave this file no union merge, because an entry can then come below an incorrect version. D167 let the version script move each entry to its version. So the file gets the union merge.
- There were four solutions. A is the union merge. B is one file for each change, which is larger and gives each run a new rule. C is a merge driver, which needs a line in the git config that the walls refuse. D is a line check in `join_master`, which gives the default sheet knowledge of this project.
- The plan took A with three repairs in `scripts/set-version`. It puts the versions in sequence. It removes an entry that came back or came two times. It keeps a new entry of the run below `[Unreleased]`.
- The script stops for two different texts of one entry, because no script can know the correct one. The person then corrects the file.
- The script compares counts, not the meaning of a text. If the two sides removed one entry and one side added a line, the script also stops.
- If the two sides add the same new line and also change one entry differently, the script does not stop. The two texts then stay.
- An entry that the run puts back stays if the merge commit did not have it. If the merge commit had it, the script removes it.
- Two entries can have the same text. The script sees that one came back only if one side has no entry with that text.
- A corrected entry of the run can stay below `[Unreleased]` after master gave the earlier text a version.
- In a run of a goal, `join_master` starts no version script. A removed entry can come back there, and two texts or two headings can stay. `copy_trial` repairs only the two headings. A repair for the others needs a new mode of the script in each project.
- A run that started before this change has no new line in `.gitattributes`. It can get the `conflict` one more time.
- With no line of master to move, a moved line of the run makes `join_master` bad, as D167 tells.
- The version files do not change. A union merge can put two version lines into a file. A special merge in `join_master` changes a wall, which D161 refused.
- These sentences no longer apply: D140 that `CHANGELOG.md` gets no union merge. D167 that an entry of the run stays below a version only for a changed entry of master there.

Rule: `docs/rules/versions.md`, the part "After a merge of master", and `docs/rules/merge.md`.

## D175. Workers read the approved rules files

Set by: the person, 27 December 2026 and 30 December 2026, a part of issue 161

The cause:

- The planner read only the root `AGENTS.md`. No worker read an `AGENTS.md` of a folder.

The decisions of 27 December 2026:

- Workers read the root `AGENTS.md` from the approved base commit, not from the work of the run.
- Workers that plan, build and review also read each `AGENTS.md` of a folder that the change touches. The nearer file adds to the root file and removes no rule of it.
- With no short project map in a project, the planner tells the person that there is none.

The decisions of 30 December 2026:

- A project can have no root `AGENTS.md`, no `AGENTS.md` in a folder, or none of the two. Each run goes on with no error and no question.
- All these points are also for `CLAUDE.md`. A `CLAUDE.md` that only imports `AGENTS.md` adds nothing.

How a worker gets the approved files:

- In one solution, each worker reads the base commit with git. The Claude planner and the inspector have no shell, so they cannot.
- In the other one, command steps write the files into `approved-rules` of the run folder, where no worker can write. The work takes the second one.

The files that Codex reads by itself:

- Codex puts `AGENTS.md` of its start folder into its prompt. A worker can change that file.
- In one solution, the rules pages tell the worker to ignore that text. The text is then in the prompt, so this is no wall.
- In the other one, `src/codex.rs` gives the option `project_doc_max_bytes=0`. The work takes the second one.

Limits:

- `join_master` does not write the folder again. It comes after the yes of the person, and that yes was for the files of before.
- In a goal, only `copy_goal` writes the folder of the goal run. `copy_trial` does not write it again.
- A page that a rules file names stays a page of the work copy.
- A path with a control character gives no file. One line in the output tells it.
- In a goal, the trial branch can change the rules files with no yes of the person.
- In a goal, a rule of the supervisor answers the tests question. So the person can miss the line `No project map:`.

Lines that went out, to make space:

- `docs/rules/sheet.md`: the line that names `skills/codeumbrella/SKILL.md`, which `AGENTS.md` also names.
- `docs/rules/sheet.md`: the line about `test_before` and the `no_start` list. The line of `inspector` has the list.
- `docs/rules/sheet.md`: the line about `Test command:` at `check_limit`. The line of the second command of `copy` tells it.
- `docs/rules/safety.md`: the words that tell that a decision has the cause of a rule.

Rule: `docs/rules/sheet.md` and `docs/rules/safety.md`.

## D176. A time warning for the builder, and a message for a bad time limit

Set by: the chat, 30 December 2026, with the authority of the person, two points of the queue

The cause:

- A worker did not see its time limit. A build reached its limit in a full test run with no commit (run-1798388296-1406).
- The check of a review found that unreadable built-in settings gave no message.

The decisions about the warning:

- The warning is about the limit in total. A tool use is new output, so the limit with no output starts again when the hook runs.
- It comes in the last third of the total time, which is one `--step-minutes`. One Claude command can use 20 minutes, so a warning with less time can come too late.
- Only the builder gets it, because D141 gives the hook only to that role.
- The supervisor gives the end time to the hook in two environment values. A second design was a file that the supervisor writes. The plan takes the values. They are smaller, they change no wait for a worker, and their tests end quickly.
- Each try gets one warning at the maximum, and a new try gets its own one. The hook records it in a new file. With no record, no warning comes, because it could then come after each tool use.
- The time warning and the error warning can come in one answer.
- A missing or unreadable time value gives no warning and no error, because the hook must not stop the work.
- Codex gets the same values and the same hook as Claude.

The decisions about the message:

- The function prints one line when it reads bad settings. A second design stopped the worker at its start. The plan takes the line. It is smaller, and a bad time limit then stops no work that does not use it.
- The settings are a part of the built command. So the line tells the person to correct the file and build again, or to install again.
- `src/codex.rs` needs no message, because no stop of Codex counts at the maximum time limit.

Limits:

- The limit of the supervisor does not count the sleep of the computer, but the clock does. Then the warning can come before the last third, with a number of minutes that is too small. It stops no worker, so the plan accepts this.
- The hook cannot tell a worker about the time during a command.
- Codex can skip a hook that the person did not trust. Then no warning comes, but the time limit stays.
- No live session proves the warning, for Claude or for Codex.

## D177. Small faults of the supervisor: locks, pipes, records and fingerprints

Set by: the task for small faults of the supervisor, 30 December 2026

- A read of a named pipe in a paper has no end. So the supervisor refuses each path there that is not a usual file, before the read. A read in a thread with a time limit is larger and has a wait.
- A leftover worker can get the kernel lock of `lock`. The command counts as dead only if `kill -0` says `No such process`. An empty answer of `ps` is no proof (D163).
- The record of an answer reads the start of the text. One text with no name removes the person from each record. A new option of `answer` changes each sender.
- A marked command with one `&` at its end is no test run. This is also correct when the `Test command:` line has that `&`. The change is in the one function that the two checks use.
- The fingerprint of a goal task is a small SHA-256 function in the code. The package `sha2` adds more packages, and no worker can prove their age. `shasum` starts one more command, and its error looks like a changed task.
- A number from an earlier version continues to count. If not, each goal with such a yes stops with an incorrect cause.

Rule: `docs/rules/safety.md`, `docs/rules/sheet.md`.

## D178. Two texts of one changelog entry go to the builder

Set by: the task for two texts of one entry, 30 December 2026

- The person asked for this task. That a worker selects the text is a proposal of Hollis. It is not a decision of the person. The checkers and the person see the text in the change.
- There were two solutions for the position of the look. A sends `set_version` to `fix_merge`, which needs a new step, because `check_limit` uses its `on_bad`. B lets `take_master` look after its merges. We use B, which has no new step and no change in `src/`.
- The look is a second word of the version script, with its own exit status. A usual start keeps the exit status 1, so `set_version`, `join_master` and `copy_trial` work as before.
- The script compares the words of the entries. A new entry is a text of an earlier entry if it has half of its words. With no text for one side, the person decides.
- A subsequent commit of `CHANGELOG.md` ends the error. So `take_master` compares the entries before and after the correction.
- The builder gets two corrections. The third error stops the run.
- `join_master` had two solutions. One accepts each change of `CHANGELOG.md` by the script. The other compares the lines. We use the second one, because the wall must stay.
- The goal path needs a worker path and more starts of the script. That is too large for this task, so it is a known limit.
- These sentences no longer apply: D167 that a moved line of the run makes `join_master` bad. D174 that the person corrects two texts, and that a moved line of the run makes `join_master` bad.

Rule: `docs/rules/versions.md`, the part "After a merge of master", and `docs/rules/merge.md`.

## D179. A comment gets no word point, and the text check decides

Set by: the person, 28 December 2026 and 30 December 2026

The cause:

- On 28 December 2026, the person decided that code comments have no word rules. The rules pages did not get this change.
- From 29 to 30 December 2026, 53 bad results of `check_review` had `Fault:` lines, in 23 runs. 46 of the 182 lines were about words. 28 of the 46 were not in a `.md` file, and most of these were in comments.
- 7 of the 53 results had only faults about words. Six of them added 79 minutes in total. In the other one, `check_tests` was bad too.
- The reviewer also refused texts that `ste_check` had accepted. Four pages of `roles/` had a list item with more than 6 sentences. The command of the `ste` line has no such limit for a list item.

The decisions:

- A comment gets no word point of the reviewer or of the attacker. The person accepts that this makes a check weaker. A comment that tells an incorrect fact stays a problem.
- A comment that a command shows as its help text is a text for a person. The reviewer checks its words.
- Where the command of the `ste` line reads a text, the command decides. The reviewer and the attacker give no word point for it.
- The checker of this project is less strict than the reviewer. A sentence of a paragraph can have 25 words, and a list item can have more than 6 sentences. Passive voice gives only a warning. The rule for the workers that write stays at 20 words.
- With no `ste` line, the reviewer counts the words of documents and of the paper `pr`, as before. It also does this for a text that `ste_check` names in a line `not checked:`.

These sentences no longer apply: D68 for a comment and for a text that the command reads. D78 for a comment.

The other solution was one more script for the words of comments. The person refused word rules for comments, so there is no such script.

Rule: `docs/rules/safety.md`, part "Plain words and STE". `roles/reviewer.md`, rule 13. `roles/attacker.md`, the rule for the paper tests.

## D180. The user check also tries things that no example names

Set by: the person, 27 December 2026

The cause: the planned examples can miss a fault. After the examples, the user checker operates the change as a new user does.

- The work is a new rule of `check_use`. The plan rejected a new step with its own role. That step builds the software a second time and adds a part to the sheet.
- A clear fault gives `ok: false`, and the run goes to `repair`. With only a line in the record, the run continues with the fault.
- A result that is not clear gives only a line in the record. Thus an opinion of the checker starts no repair.
- The record is the summary of `check_use`. It is in `log.jsonl` and Hollis, so there is no new file and no new paper.
- The names are `T1`, `T2` and so on. The steps of a goal and the chat read the lines `E1:` and `Not run:`.
- The number of things is 5 at the maximum. Without a limit, the step can use too much time.
- A check after a repair does the same things again. New things in each check can give new faults with no end.
- With `No example:`, the change has no command for a user. Thus there is nothing to operate.
- An example that differs does not stop this work, because the checker reports all faults at one time.
- The step `try_goal` does not change, because each task of the goal had this check in its own run.
  - The last question of a goal has no list for the `T` lines, and the plan adds none.
- A tried thing uses no local service that the checker did not start. No planner and no person looked at the thing before.
  - The sandbox lets the checker connect to each server on the same computer. So a thing could damage a database of the person.
  - The settings of `user` stay as they are, because an example can start its own test server. This is only a rule for the worker.
- The chat shows no `T` line at the PR question. The task asks for a record. The person sees an `unclear:` line only in the record.
- An `unclear:` line is no source for a follow-up task. Opinions and sandbox blocks can fill the 3 files of the paper.
  - A limit: a fault from before the change also gets no task.

A limit: no live run shows that the checker finds such a fault.

Rule: `roles/user.md`, rule 19.

## D181. A leftover worker does not block a run with the lock of the run folder

Set by: the task and its plan, 30 December 2026

The cause:

- PR 289 corrected the lock of the file `lock` only. A worker that stays after a kill can also get the lock of the run folder.
- `stop` and `resume` then gave an error, and `status` did no repair. A goal waited with no end. No command could repair the run.

The decisions:

- The commands get a second lock, `command.lock`, that no worker can open. It keeps two commands apart (D3 of the plan).
- The lock of the run folder does not count if the command of the run is dead. The proof is the proof of the file `lock`.
- The repair gives `lock` the name `lock.dead`, so the number stays for a `resume` after it.

Refused:

- The commands ignore the folder lock if the number in `lock` is dead. Two commands that repair the same run then see the same number and work together (D4 of the plan).
- The repair ends the recorded workers first, and then gets the folder lock. A leftover command with no record then continues to block the run (D5 of the plan).

Limits:

- A command of an earlier version does not know `command.lock`. With a dead number in `lock`, the new version does not see that command. This is possible only during an update (D11 of the plan).
- An unknown command can keep the folder after a good `resume`. The command of the run is then live, so `stop` gives the error of today (D12 of the plan).

Rule: `docs/rules/safety.md`, part "Locks, stop and repair".

## D182. A different version number brings no second question

Set by: the task of the person, 30 December 2026

The cause:

- Each run sets its own version. Two runs that change a different part of the number make a `conflict` in the version files.
- From 28 to 30 December 2026, 14 of 21 joins were bad. In 4 of the 14, the version files had a `conflict`. In 2 of these 4, no other file had one.
- Then all checkers, the full tests and the question of the person came again.

The four solutions:

- The version script gets the word `same-number`. In an open merge, it gives the version files the number of `master`. We use this one, because only the script knows the version files.
- A new commit first gives the copy of the run the number of `master`. It adds a commit, and it does not repair the second merge of `take_master`.
- The sheet starts the script on more copies and finds the version lines itself. It puts much more shell text into the sheet.
- `join_master` uses the full version files of `master`. It also removes the change of a package.

The proof of the wall:

- One solution trusts the script, because only the person writes it. We compare its result with a result of git, because the wall must stay.
- Before the word, `join_master` lists the text and mode that each file must have. After it, the index must be that list, and the merge must stay open.
- The proof does not find a `conflict` that the script resolves with the lines of `master`.
- `take_master` has no proof, because all checkers and the person look at its change.

These sentences no longer apply: D161 that two runs with different types of change can give the PR question again. D174 that the version files stay a known limit.

Rule: `docs/rules/versions.md`, `docs/rules/merge.md`, `docs/rules/sheet.md` and `docs/rules/safety.md`.

## D183. The chat also answers the questions of a goal for issues 149 and 161

Set by: the person, 29 December 2026, and again in a dialog on 30 December 2026

- The chat that owns issues 149 and 161 can answer `look_at_tasks` and `approve_goal` for this work. A different helper must examine the list or the full goal first and say yes.
- The cause: the ideas of the two issues come as goals. Each goal stops at these two questions, and the work waited while the person was away.
- On 29 December, the person said this about the approval of a goal: "you will put it on and you answer". D171 said the opposite, and nobody told the person.
- The dialog gave two other solutions. In the first, the chat answers only the list. In the second, the person answers the two. The person rejected them.
- The dialog named the known risk. All tasks of a goal can go into `main` before the person sees them.
- The other limits of D171 stay. A weaker safety wall, money out of the factory and a removal with no yes go to the person first.
- The questions of a task run of a goal do not change. The rule of the supervisor answers them, or the person.
- This permission ends together with the one of D171.

Rule: `AGENTS.md`, part "What only the person does".

## D184. The dashboard counts the repairs, and a question that waits gives a message

Set by: the person, 27 December 2026

The cause: the person wants to see how much work comes back after a merge. The person also does not want to forget a question.

The person decided to build the two parts. The planner made these decisions:

- A repair is a follow-up task that the factory made after the merge of a run. It counts when a new run starts with it. A `repair` step comes before the merge, so it does not count.
- The count is a minimum. A task by hand has no link to a merged run. The plan contains the work of `1-other-parts.txt`.
- The two panels read the table `events`, so the runs of earlier versions also count. The plan rejected a new table of the exporter, which gives the same numbers with more code. It also rejected the git history, because the exporter has no access to git.
- The limit for a question is 1 hour. A chat can have 30 minutes for its answer, so a shorter limit gives messages that are not necessary.
- Each question gives one message. The plan rejected a message each hour, which gives many messages in one night.
- The metrics exporter sends the message. The plan rejected Hollis, which is not on each computer. It also rejected the `run` command, which ends when the question starts.

Rule: `monitoring/README.md`, parts "Repairs after a merge" and "Messages about a question".

## D185. The checkers refuse a change that turns a check off or goes around it

Set by: the person, 27 December 2026

The cause: a worker could turn a check off, and the checks were then good. No rule looked at the age of a package version.

1. The rules are in the pages of the roles. The plan rejected a command step with a script, because the marks differ in each language.
   - A limit: a worker reads the change, and no command proves the result.
2. The causes for a bad result are in `roles/safety.md`, because that page has the full list. `docs/rules/safety.md` is almost at its size limit.
3. A mark is a comment, an attribute or a setting that turns a check off. A skipped file and a higher limit also go around a check.
4. The page of the safety checker names no mark of one language. Only the language pages have such names.
5. Only a new mark counts, because a mark from before is not the work of the run.
6. A comment with a cause gives no permission. A worker writes that comment, so it is no proof.
7. Only a rules file or an answer of the person at `look_at_tests` or `approval` gives permission. A worker cannot write those log fields as its own.
   - A chat, Hollis and the rule of a goal give none, because they are not the person.
   - A limit: the log names the person when a chat does not name itself.
8. A paper test can have a mark, because the person sees the paper tests. The decisions of `spec.md` list it, and the attacker checks the list.
   - A limit for a goal: the rule of the supervisor can answer the tests question. Then no person sees the paper tests at that question.
9. The marks of this project from before stay. Only the person can add a permission to `AGENTS.md`.
10. A mark for an expected error turns no check off. It gives an error when the error does not come.
11. A very long line is a fault only with a limit for the count of lines. The task of this decision gives no number of characters, so the layout near the line decides.
12. The rule for long lines is not for documents, because `AGENTS.md` tells a worker to merge lines there.
13. The line `Package age:` is in the rules files. The workers read the approved copy, so a run cannot change it. A sheet line makes new supervisor code necessary.
14. A line with no number means 14 days. With no line, no age rule applies, and this project gets no line.
15. The rule is for each new or changed version, also in a lock file, because each one brings new code. A package of the project has no age.
16. A version with no proof of its date is a fault. With only a note, a new package goes through with no check.
17. Only the package store and an answer of the person prove a date. A worker can write a file, and an archive can set the time of a file.
18. The person can give permission for one version that is too new, for example a `security` repair.
19. The line `Many inputs: <tool>` sets tests with many inputs, because not each project has such a tool.
20. Such a test has a fixed start value, so that it gives the same result in each run.

A limit: no live run shows that the checker finds such a change.

Rule: `roles/safety.md`, rules 5 and 11. `roles/builder.md`, rules 3 and 8. `roles/simplifier.md`, rule 4. `roles/learner.md`, rule 6. `roles/planner.md`, rules 3 and 18. `roles/attacker.md`, rules 4 and 5.

## D186. The size limit of each rules page is 60 KB

Set by: the person, 30 December 2026

The cause:

- The limit for each file of `docs/rules/` was 40960 bytes, and it becomes 61440 bytes.
- `safety.md` was almost at the limit since 20 December 2026, and `sheet.md` also was.
- In 7 runs, a page was too large, and the run did one more repair.
- Each new rule made other sentences shorter, and that broke quotes in this file.

The limits of `AGENTS.md` stay, because Codex reads only the first 32 KB of that file.

The three solutions:

- We change the number in the shell text `limits_shell`. We use this one, because it is the smallest change. `size_check` and `join_master` use that text, so they cannot get different limits.
- A new line of the sheet sets the limit. That is a new part, and no run shows that it is necessary.
- We remove the limit of these pages. Then nothing stops a page that becomes larger and larger.

Rule: `docs/rules/sheet.md`.

## D187. Five folders have their own rules file

Set by: the person, 30 December 2026

- The cause: the root `AGENTS.md` had 22527 bytes, and its limit is 22528. Each new rule made a different rule shorter.
- Selected: one `AGENTS.md` in `src/`, `tests/`, `scripts/`, `roles/` and `monitoring/`. A `CLAUDE.md` points to it.
- Refused: one page for each folder in `docs/rules/`. The step `copy` gives a worker the rules of a folder only from that folder.
- The rules that each worker or a chat must know stay in the root file.
- `init` does not copy the new files. `cargo package` puts them only into an archive of this project, and `publish = false` keeps it here.
- The plugin has the full project as its source, so the new files are also in that source. The plugin brings only the chat command.
- The tests accept only the two file names `AGENTS.md` and `CLAUDE.md` in `src/` and `tests/`.
- Each new `AGENTS.md` has 60 lines at the maximum, and a test counts them.

Rule: `AGENTS.md`, the new line in the part "Read these pages for your work".

## D188. Three repairs of the version script

Set by: notes of checkers and a helper, December 2026

- `check_security` saw that the script changed each `"version":` line of a `plugin.json`. A run could then miss its nested version, with no proof.
- `check_security` also saw that the error printed setting names with `echo`. A backslash in a name changed the text in the terminal.
- A helper saw that the word `same-number` changed the version files and then stopped with the status 128. The cause was an error of `git add`.

The three solutions for the number in a `plugin.json`:

- The script reads the brackets and the texts in quotation marks. It changes only the key `version` of the outer object. We use this one, because it is correct for each sequence and layout.
- The script changes only the first `"version":` line. We rejected it, because a nested version can come before the number.
- The script changes only a line with two spaces before the key. We rejected it, because a different layout breaks it.

The three solutions for an error after the first changed file:

- The script keeps a copy of each file in its temp folder and puts the files back. We use this one.
- The script changes the index first and moves the files after that. We rejected it, because it must then also repair the index.
- The script looks for `.git/index.lock` first. We rejected it, because the file can come after the look, and `git add` has more errors.

Known limits: a kill between the first move and `git add` can keep changed files. The next start of the word reads the index, so its result is correct. An error while a file goes back shows the error of that command, with the exit status 1.

Rule: docs/rules/versions.md, part How the script finds the new lines: "After an error of the word, no version file and no index entry has a change."

## D189. A new decision number brings no second PR question

Date: 31 December 2026

The cause:

- `scripts/set-version` gives the decision of the run the next number, and changes its marks. `join_master` then refused these files, and the run went to `take_master`.
- From 28 to 30 December 2026, `join_master` was bad 19 times. The middle time to the question was 33 minutes. For 3 of the last 8, the number was the only cause.

The four solutions for the proof:

- `join_master` makes the expected text of each changed file from the merge commit, and compares it. We use this one.
- `sed` puts the earlier number back, and `sort` compares the lines. We refuse it, because two marks can trade their numbers.
- A new word of the script prints its changes. We refuse it, because then the step trusts the script.
- The step accepts each change of `docs/decisions.md`. We refuse it, because it removes the wall.

The two solutions for the PR text:

- `join_master` changes the paper `pr`. We refuse it, because the person saw that text, and a number there can name the decision of master.
- The PR text and its title keep the earlier number. We use this one. The output of `join_master` tells the new number.

The limits:

- A line of the run about the decision of master also gets the new number.
- The script changes no file below `tests/`, so a mark there keeps the earlier number. The paper `lessons` and the follow-up tasks keep it too.
- In `docs/decisions.md`, the proof skips empty lines, the end and the position of a run decision.
- A decision with a heading of the merge base is not of the run. A new number for it is bad.

These sentences no longer apply:

- D167: "So a number that comes two times makes the step bad, and the run goes to `take_master`." Also: "The person gets the PR question again."
- D140: "A command shows that only master and the version files make the new commit different."

Rule: `docs/rules/merge.md` and `docs/rules/versions.md`, the lines with the mark D189.

## D190. The factory starts the next queue task itself

Set by: the person, 30 December 2026

- The end of a command starts the next queue task or the next goal of a list. The line `auto_start` turns this on.
- The cause: from 28 to 30 December, 9 of 22 gaps were longer than 40 minutes. A gap goes from a merge to the next start. The middle gap was 12 minutes.
- The person said that the factory must do these starts itself. The person also said yes to the list of goals.
- The person decided to build this directly after the task about the lock of the run folder. It does not wait for the first goal.
- Solution A: the ended command starts the hidden command `auto-start`. One lock holds the count and the move of the task. The factory uses it.
- Solution B: the ended command selects a task and starts `run --next`. Two ends at the same time could start too many runs. It was rejected.
- No service is always at work.
- The automatic start uses `check_needs` for `Needs:`, not the code of the conductor. That code looks at a trial branch, which a queue task does not have.
- A run that stopped before this change also holds the starts. The factory cannot know if a person looked at it.

Rule: `docs/rules/safety.md`, part "The automatic start", and `docs/rules/sheet.md`.

## D191. A permitted new line in an approved test stops no run

Set by: the person, 30 December 2026

- The cause: `push` accepts a new line of master in an approved test. But `check_tests` compared the full files and refused it.
- This occurred 14 times in 9 runs since 26 December. Each time, a new plan and a second tests question came.
- Selected: `size_check` compares with the shell text of `push` and writes the record `compared-tests`. `check_tests` reads it.
- Refused: a new step before `run_tests`. It changes the sequence of the steps.
- Refused: only a new rule for the checker. A worker can read the rule and make the same error again.
- Refused: a bad result of `size_check` for a changed test. The checker then cannot report all faults at one time.
- Selected: `merge` looks at the default branch before and after the wait for the GitHub checks.
- Refused: only a look before the wait, because the branch can change during the wait.
- Selected: the list of the merged PRs starts with the last change.
- Refused: a longer list, because its sequence stays the time when each PR opened.
- The limit: the record does not show a change with no commit. The checker looks for such a change with its own command.
- A git attribute can hide such a change from `git diff`. So the checker also compares the raw bytes of each approved test.
- The limit: a filter or a line end setting of the project can change a checked out file. The checker then refuses it.
- A worker can give a commit incorrect parents with two files of the work copy. So `size_check` does not read these files.
- A worker can rewrite a git object. So the checker also runs `git fsck`.
- The limit: `git fsck` can give a bad exit code for an earlier git object with an incorrect shape. `check_tests` then refuses each try. The check stays as it is.
- The limit: five other merged PRs that change after the last merge push it out of the list.
- The limit: the search of GitHub can show a merge some seconds late. The step then uses the merge before it.

Rule: `docs/rules/safety.md`, `docs/rules/sheet.md` and `docs/rules/merge.md`.

## D192. A run does less work again: five small repairs

Set by: the task and its plan, 30 and 31 December 2026

The causes, from the last 14 runs on 29 December 2026 and from subsequent runs:

- 56 test commands of workers had a `cd` before the mark `: test_command; `. The supervisor refused such runs only after the tests ended.
- Run run-1798510096-7642 did its checks 9 times. Checks 2 to 7 failed only on the review, and each one named a new location of the same fault.
- `scripts/test-kept` kept a good result after a change of the sandbox settings or of the factory version.
- In run-1798629164-0100, a plain `mktemp -d` of an example failed. The script continued in the clone of all examples, and two examples ran on an incorrect commit.
- In run-1798670484-8822, a full test reached the limit of 20 minutes. Good parts after it did not change the bad result.

The solutions:

- The builder hook refuses the command before the shell starts it. We use this one. A supervisor that accepts such a command was rejected, because a refused result becomes accepted. A hook for the checker was rejected, because it changes a checker.
- The hook reads quotation marks, comments and `$(...)`. So a mark that is only data gets no refusal. We rejected a refusal of each mark after other text, because it refuses commands that work today.
- The reviewer and the builder search the full change of the run for the same fault. A new step for the search was rejected.
- The supervisor gives the version and the two paths to each command of the sheet. A script that finds them itself was rejected, because the command on the `PATH` can be a different one.
- Each example gets a new clone, with one build. A build for each clone was rejected, because it costs much more time.
- The Rust page tells to run a full test in parts from the start. A good part that removes the exit code of a stopped run was rejected.

The person approved the rules for the examples on 2026-12-30. They are only rules, not a new step.

This sentence of D146 no longer applies: "The script `test-kept` uses a good result again for 24 hours, with the same commit, command and Rust version."

The known limits:

- A mark in quotation marks, as in `bash -c '...'`, or after `<<` gets no refusal from the hook. The check at the end refuses it, as before.
- A mark as a word of a different command, as in `echo : test_command; ls`, gets the refusal.
- Codex skips a hook that the person did not trust.
- Two builds of the factory with the same version number have the same key.

Rule: `docs/rules/safety.md`, the lines with the mark D192.

## D193. All full tests of the factory use one position

Date: 31 December 2026

- The cause: on 30 December, from 23:26 to 23:45, three full tests ran at the same time. Two stopped at the limit of 20 minutes. The third was a local check, and it used 29 minutes. Its usual time is 8 to 10.
- The person said that the lock comes first, and that the checks before the merge use it too.
- A command step can have `one_at_a_time: true`. The default sheet has it on `show_github_checks`, `wait_for_joined_checks` and `check_goal_pr`.
- Solution 1 puts the line on a command step, and the supervisor gets the lock. Solution 2 gets the lock in the shell text of the checks. New code for the events and for `status` is then necessary. We use 1.
- The step also holds the position during some short calls of `gh` and git. Each local check counts as a full test, because the list does not tell which check has the tests.
- With `checks: github`, a command step runs no test and can wait an hour. So it uses the position only with `checks: local`.
- The step `check_goal_pr` runs the same commands as `show_github_checks`, so it gets the line too.
- No step that waits for the merge lock has the position. So two runs cannot wait for each other with no end.
- D166 refused a lock for the local check, because the run can hold `merge.lock` during the wait. Other runs then wait for that lock.
- In the usual path, a run has only one of the two locks at a time. `wait_for_joined_checks` frees the position before `merge` gets `merge.lock`. A refused `merge` frees `merge.lock` before the run goes back.
- `merge.lock` can stay after a stop of `merge` or `wait_for_merge`. A person can then start an earlier step by hand. Only then does a run have `merge.lock` while it waits for the position.
- The new position is safe then too. No step that waits for `merge.lock` has the position, so the holder of the position ends its test. Also, a wait for `merge.lock` stops after 2 hours. So no two runs wait for each other with no end.
- A full test in a worker command cannot use the position safely. We refused three solutions.
  - Solution A: the worker command gets the lock. The sandbox cannot write the lock file (D166), and the wait counts in the 20 minutes (D150).
  - Solution B: a hook waits, and the supervisor holds the lock. Codex can skip a hook that the person did not trust. No role can start a live session to prove that the 20 minutes start after the hook. A builder also tests as many commands, and the hook sees only selected targets. The builder hook refuses a `cd` before the mark (D192). A stopped command can give no end event.
  - Solution C: the builder step holds the position for its full time. A step holds the position only while the full tests run.
- So the builder does not run all tests if its change can break all targets or most of them. It runs each target with a paper test, and the targets nearest to its changed files. It also runs each target that reads all files of a folder with a changed file. The step `run_tests` does the full test with the position.
- The same applies to the simplifier. The builder runs all tests only after an incorrect target name, or with no language page that names the targets. These two full tests have no position.
- The builder rule had two solutions. One changes the rules pages and one text of the supervisor. The other adds a hook that refuses a full test. After an incorrect target name, the builder then cannot end. We use the first.
- The test threads go from 6 to 12, because the position keeps the load of many full tests away. They stay only if the measurement after 10 runs shows no worse time than with 6.
- The value 12 applies from the merge. The person adds the three lines to the sheet of this project, directly after the merge.
- Measured on 31 December 2026, on a quiet computer with 12 processors, at commit d71ab85 with 2894 tests:

| Test threads | First test | Second test | Mean |
|---|---|---|---|
| 12 | 289 s | 286 s | 4.8 minutes |
| 6 | 349 s | 347 s | 5.8 minutes |

- The measurement after the work:
  1. Select 10 merged runs from before the change and 10 merged runs with the new sheet.
  2. In `log.jsonl`, read `worker_seconds` of each good line of `test_before`. It has no wait.
  3. For each line, count the other full tests at the same time, from the `log.jsonl` and `trace` files.
  4. Give the middle value for lines with no other test, and for lines with one or more.
  5. Compare the two groups of runs. Compare no value with a time of `cargo test` alone.
- The change is good if almost no line has a second full test at the same time. The middle value must then be near the value with no other test.
- This changes these sentences. D153: the local check takes no lock. D150: "Refused: a lock for one test command at a time" stays for worker commands only. D166: the local check takes no lock. D166: 6 test threads. The rules pages of D169: with targets that it cannot tell, the worker runs all tests.

Rule: docs/rules/sheet.md, the part about `one_at_a_time`. roles/builder.md, rule 13. roles/simplifier.md, rule 6. roles/languages/rust.md, part Run the tests. AGENTS.md, the row `.cargo/`.

## D194. An error of the list of goals and a new fault at an automatic start

Date: 2026-12-31.

The cause: two checks found two gaps in the automatic start before its merge.

- An error of the list of goals ended the automatic start before it looked at the queue. The error went only to the log.
- A fault between the look for faults and the count of the runs let one more task start.

The solutions:

- `auto-start` looks for faults before the count of the runs, and one more time after it. We use this one.
- One read of the run folders for the two was rejected. The events of a run are in a second file. A `resume` can thus change the run between the two files. It also changes what `queue` and `status` use.
- Only one look after the count was rejected. A `resume` between the count and that look gives a run that nobody counted.
- `auto-start` removes `auto-start.error` one time, directly before it looks at the list of goals. We use this one.
- A third remove of that file was rejected. An error of the list then stays after its correction while the queue is empty.

The known limits:

- A fault after the second look does not hold that one start. The count had that run, so no more runs than the maximum are at work.
- If the command cannot remove `auto-start.error`, nothing starts.

Rule: `docs/rules/safety.md` and `docs/rules/sheet.md`, the lines with the mark D194.

## D195. The name of a new queue task starts with the time

Date: 31 December 2026.

- Cause: each part of the factory made queue names with a different rule. A new task of Hollis went to position 3 of 35. A follow-up name grew with each run, to 203 characters.
- A new name is the time in UTC, then a short name. A usual UUID was refused, because it is random and gives no sequence.
- Solution 1: a new command of the supervisor in Rust. With it, a run stops after its merge if the computer has an earlier command.
- Solution 2: the rule is in two files, the shell text of the step and a Python file. One table of tests examines the two. We use solution 2.
- The names of goal tasks do not change. The conductor, `Needs:`, `requeue` and Hollis read the run id in them.
- Limit: a goal task sorts after a name with only the time, and before a name with `~`. A goal with no conductor can thus go before a task that waits with `~`.
- A fault of the night check goes after each task that waits. A subsequent task goes after the fault. The person can say "first" for it.
- The dashboard counts repairs with the run id in the name. We put it before `.txt`. A new record makes more code, and D184 rejected a new table. A run id in the short name also counts tasks by hand.
- Limit: a follow-up task that goes back to the queue and gets a new name counts as a second repair.
- New names for the tasks that wait have two solutions: a command, or a short procedure in the chat page. A command needs a lock, a repair after a stop and many tests. This work occurs one time, so we use the procedure.

Rule: docs/rules/sheet.md, the part about `queue_follow_ups`.

## D196. A closed run, the repair of a dead run, an empty task file and the name of a queue error

Date: 2026-12-31.

The causes: four gaps stayed in the automatic start.

- Ten earlier runs with a fault held each start. Each had the event `closed` of `clean` after its stop.
- `queue` and `status` wrote the status Stopped before the event of the stop. A start between the two writes missed the fault.
- An error of a queue read showed as `: <cause>`, with no name.
- An empty task file started a run.

The solutions:

- A run with `closed` after its last `stopped` has no open fault. This changes D190. There, only `resumed` or `requeued` after the stop ended a fault.
- `clean` ends a hold. So the chat runs it on a Stopped run only as it runs `stop`.
- This also applies to `clean` with no run id. `AGENTS.md` has this rule.
- `clean` prints a line `Closed:` for each open fault that it ends. A `clean` with no run id that keeps each open fault was rejected, because the fault would hold again.
- `queue` and `status` hold `auto-start.lock` during the repair of a dead run. We use this one.
- An event before the status was rejected. The run then counts as Running, and a start with a free position does not wait.
- A check for a held `command.lock` was rejected. The repair can end between two looks, and the change goes into the engine.
- The check of an empty file is with the check of `Needs:`. A check only in the automatic start was rejected, because `queue` and `run --next` then give a different answer.
- The name of an error is `queue`. The name of one file was rejected, because an error of the folder has no file.

The known limits:

- `queue` and `status` take the lock only with the line `auto_start` and a dead run.
- `resume`, `answer` and the command of a goal also repair a run, with no such lock.
- `resume` does not refuse a cleaned run. A new stop after `closed` holds the starts again.
- `clean` with no run id skips a stopped goal and its open task runs. So their faults hold the starts.

Rule: `docs/rules/safety.md` and `docs/rules/sheet.md`, the lines with the mark D196.

## D197. The spec names each error condition, and an attacker examines the last correction

Set by: the person, 9 and 31 December 2026

- The planner names in the spec what occurs in each error condition. The attacker looks for a missing one.
- The new step `attack_plan_4` examines the third correction of a plan. It uses a Claude model that is not the model of `plan`.
- The cause: the checkers compare the code with the spec, so a gap in the spec stays a gap. In PR 300, a command said "agrees" after a session with exit code 1.
- A helper read all 43 no answers at the tests question from 9 to 30 December 2026.
- 26 of them have a point about a missing or incorrect error condition. These are 53 of 389 points.
- After the third correction, 11 of 23 plans got a no. One more attack could find a point in 7 of the 11, from 5 runs. This is a judgement of the helper.
- The limits of this data: only complex plans get three corrections, and one helper read the answers.
- Without the error points, only 2 of the 43 no answers possibly go away. So the first change makes a no shorter, and does not remove many no answers.
- Of all 217 runs with a plan, 29 came to `correct_plan_3`. Of the last 30, 2 did. So 75 to 150 runs can be necessary for 10 results of the new step.
- Selected, design A: a worker step with `next` and `on_bad` to `ste_check_plan`. The log keeps a bad result, and the run goes on.
- Refused, design B: a change of the supervisor, so that such an `on_bad` line needs no `max_tries`. It changes the supervisor for one step.
- Refused, design C: the attacker always gives a good result in this step. The log then has no count of the bad results.
- In a goal, the rule gives no yes after some attack steps. Their `next` and `on_bad` name the same step. So after a third correction, the question goes to the person.
- The cause: the full `attack_plan_3` with `opus` came before that yes, and `attack_plan_4` is narrow.
- To measure the effect, count the share of no answers with an error point. Also count the no answers after the last correction. Do this again after 30 new tests questions.
- Remove the step if its first 10 results have no bad result. A result that starts with `No result:` is not a find.

Rule: `docs/rules/sheet.md`, `docs/rules/safety.md`, `roles/planner.md` and `roles/attacker.md`.

## D198. A test that stops at its time limit gives no result

Date: 31 December 2026. The person proposed the behaviour on that day.

The cause: in run-1798670484-8822, one full test stopped at 20 minutes with the exit code 143. All 2892 tests were then good in parts, but the step ran again.

A marked command of Claude that stops at a time limit is no result. The step is good only if other good runs are the full test command.

The solutions for the list of the parts:

- The project script `.codeumbrella/test-cover` tells which part has no good run. We use this one. The script is there today, no worker can write it, and the supervisor gets no knowledge of a language.
- A new line in the sheet with a command that prints a list was rejected. Each sheet needs that line, and it does the same work a second time.

A command can print the text of a stop itself and end with the exit code 143. That cannot make a bad test look good:

- Such a run is only no result. It is not a good run of a part.
- Each part must have a run with the exit code 0. The script of the project tells which parts there are.
- A test that is always bad gives no run with the exit code 0. So its part stays missing, and the step is bad.
- Claude writes the first line with the exit code. The text with a different exit code, or in a different line, changes nothing.

This sentence of D192 no longer applies: "A good part that removes the exit code of a stopped run was rejected."

The known limits:

- A test that hangs, or is bad only sometimes, can stop one time and be good in the next run.
- The supervisor sets no limit on the count of stops.
- The supervisor does not read the output of a stopped run.

Rule: `docs/rules/sheet.md`, the lines with the mark D198.

## D199. No point of a yes or a no goes away, and a weaker wall is a fault

Date: 31 December 2026.

The causes, in run-1798674266-9449 and run-1798698178-0439:

- A point of a yes told the run to write a follow-up task. No task came, because the learner had only two sources.
- A safety checker saw a weaker automatic yes and wrote only a note. The subsequent check did not have the note.
- A no at `approval` gave no lesson.
- The fourth check of the reviewer read `AGENTS.md`, but not the `AGENTS.md` of a folder.

The selected design:

- The learner reads each yes with words at `look_at_tests` of the run. The design with only the last yes was rejected, because a point of an earlier yes then goes away.
- Only the task or an answer of the person gives permission for a weaker automatic yes or hold. For a wall, rule, check or test, only an answer of the person gives it.
- The chat and Hollis read each line `For the person` from `log.jsonl`.
- A new command of the sheet that puts the lines into the question was rejected. It adds code and a step to each sheet.
- A copy of earlier lines by each checker was rejected, because a checker can forget a line.
- Each no at the two questions gives a lesson, or the summary of the learner tells the cause.

The known limits:

- A line from before a repair can show at `approval`, also after its repair. The name of its step helps the person.
- A line that does not start with the words `For the person` does not show.

This change ends these sentences:

- `docs/rules/safety.md`: "A follow-up task comes only from two sources."
- `docs/rules/sheet.md`: "The sources are the checker notes with no repair and the part `## For a follow-up task` of `spec.md`."
- `roles/learner.md`: "New files have two sources."
- `roles/learner.md`: "They are the part `## For a follow-up task` of `spec.md` and the last line of each checker."
- `roles/learner.md`: "The second is a note of a checker that the run did not repair."
- `roles/learner.md`: "That line is a bad result, or a no of the person."
- `roles/learner.md`: "The line `Cause:` names the checker and its note, or the part of `spec.md`."
- `roles/learner.md`: "With no such note and no such part, write no new file and give `ok: true`."
- `roles/inspector.md`: "In the step `check_lessons`, a lesson from a no of the person does not count."
- `roles/reviewer.md`: "A change of `AGENTS.md` or of a file of `docs/rules/` gets four checks."
- `roles/reviewer.md`: "Fourth check: a change can make a line of `docs/rules/safety.md` or `docs/rules/merge.md` weaker."
- `roles/reviewer.md`: "If the task does not name that line, the result is bad."
- `roles/safety.md`: "In that step, do only rules 1, 8 and 9."
- `README.md`: "The source is a note of a checker, or a part that the planner put out of the run."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "They have two sources."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "The first is a note of a checker that the run did not repair."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "The second is the part `## For a follow-up task` of the spec."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "The text of the second source agrees with the spec of this cycle."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "One source is a note of a checker in the log."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "The other is a line in the part `## For a follow-up task` of the spec."

Rule: `docs/rules/safety.md` and `docs/rules/sheet.md`, the lines with the mark D199. roles/safety.md, rule 12. roles/attacker.md, rule 14. roles/learner.md, rules 4 and 21.

## D200. The monitoring records the computer, the tasks and the test runs

Date: 31 December 2026.

The cause: the record gave the time of each step, but no cause for a slow step.

The source of the numbers:

- The exporter reads the tools of the computer and the `trace` files. We use this one. It is one change in one script, and the test runs of earlier runs also count.
- Events of the supervisor about test runs and processor use were rejected. New event types and more supervisor code are necessary for them. Runs from before the change give no numbers.

The position of the numbers:

- New tables in `metrics.db`. We use this one. A row can have a run id, and it stays when Docker removes its containers.
- New Prometheus metrics were rejected. Their labels can have no run id (D87), and `docker compose down` removes their data.

The start of a test run:

- The end of the Bash command before it, if that is after the time of the command. We use this one.
- The time of the command was rejected. Claude can send many commands in one turn, and they run one after the other.

The time of the two charts:

- 24 hours, with the option `timeFrom` of each chart. We use this one. A slow step is then easy to see.
- 30 days was rejected, because one step is too small to see. The table `Compare days` shows the earlier days.

The speed of the table `Each step and the computer`:

- For each step, the query reads only the samples in the time of that step. We use this one. No function changes the column `time`, so SQLite uses its key.
- A query that reads all samples for each step was rejected. With 30 days of samples, it used 18 seconds.

What the numbers mean:

- A test run is one Bash command that starts with the mark `: test_command; `, as for the supervisor.
- The memory in use is the number of the app `Activity Monitor`. File caches do not count.
- The processor use is in cores. The commands of a task are below the command in its file `lock`.
- The exporter writes one sample each minute, because each pass copies the full database.
- The samples stay for 30 days. The test runs stay with no limit, because their number is small.
- The table of the test runs has no text of a command, because a command can have private text.
- `Compare days` counts only test runs of 60 seconds or more. A shorter one is usually a check of the layout.

The known limits are in `monitoring/README.md`.

Rule: `docs/rules/safety.md`, the line with the mark D200.

## D201. The automatic start does not hold a task for a shared path

Date: 31 December 2026.

A shared path is a path in `Files:` of a queue task that a run at work also has.

The cause: the first task of the queue starts first, and three runs work at the same time. But almost each task at the front of the queue waited for a shared file. The factory then started a task with a small effect.

The data of that day:

- Of the first 10 queue tasks, 45 pairs are possible. Only 1 pair has no shared path.
- If the check ignored `graph.example.yaml`, `CHANGELOG.md` and `docs/decisions.md`, only 3 to 5 pairs had no shared path.
- From 30 December, master came 70 times into the branch of a run. In 4 of these merges, git could not merge a file that is not a version file.
- In these 4 runs, the time from the join to the next merge question was 36 to 87 minutes. The cost was 4 to 14 dollars.
- 67 pairs of runs with a shared path were at work at the same time. So the data is not only from runs with different files.
- The factory tests the merged code before each merge into master. So the hold protects time, not the quality of the code.

The solutions:

- Solution A removes the hold for a shared path. We use this one.
- Solution B ignores a list of files, such as `CHANGELOG.md`. The project refuses it, because only 3 to 5 of 45 pairs then have no shared path.

The other holds stay as they are. The conductor keeps its own check of the paths.

The limit:

- The chat of issues 149 and 161 counts the repairs after 30 factory task PRs merged into master. The count starts when a computer has the new command.
- A run counts one time if an ok `fix_merge` line in its log follows a bad `take_master` line. That bad line must name a file that is not a version file.
- The version files are `CHANGELOG.md`, `Cargo.toml`, each `Cargo.lock` and each `plugin.json`. The count does not count them.
- By this rule, the rate of today is 4 of 37 runs since 30 December 2026.
- If more than 1 of 10 of these 30 merges had one, the hold comes back. That is 4 or more of 30.

This decision ends these sentences:

- `docs/rules/sheet.md`: "No run at work can have its path."
- `docs/rules/sheet.md`: the word `path` in the line about `run --next`.
- `README.md`: "A task waits while a run at work has the same path in `Files:`."
- `skills/codeumbrella/SKILL.md`: the words "and no line `Waits:`" in the line about `git pull`.
- `AGENTS.md`: the word `Queue:` in the comment of `codeumbrella status`.
- `monitoring/README.md`: "It also tells which task waits because a run changes the same file."

Rule: `docs/rules/sheet.md`, the lines with the mark D201.

## D202. A follow-up task cannot weaken a hold with no answer of the person

Date: 31 December 2026.

The cause: `check_safety`, `check_review` and `check_security` each gave a note about one gap. The text of a queued task could give permission for a weaker hold or automatic yes. So a yes of a chat or of Hollis could give it through a follow-up task.

The selected design:

- The learner and the step `check_follow_ups` refuse such a task before the queue gets it. We use this one, because that run has the log with the answers of the person.
- A rule 12 that accepts no text of a queued task as permission was rejected. The subsequent run does not have that log, so it cannot find a correct permission.

What the refusal does:

- In a subsequent run, the text of a queued task gives permission as before.
- The safety checker writes a line `For the person:` for each thing that the learner left out. The chat shows it at `approval`, and an `order` of Hollis then gives no yes. So in a run with no goal, the refusal hides no work.
- The part `## For a follow-up task` can have a line that the refusal applies to. The learner writes it as before, and `check_follow_ups` refuses the file. A file without the line is bad too. So the run stops for the person after the tries of `correct_follow_ups`.
- `resume` cannot pass that stop. The run log names the refused line.

The known limits:

- A task that is in the queue before this change gets no such check.
- A queue task that a chat writes gets no such check.
- An answer with no name counts as an answer of the person.
- The rule of a goal does not read the lines `For the person:`.
- No check finds a left-out note that the learner does not name.

This change ends or changes these sentences:

- `roles/safety.md`: "In that step, do only rules 1, 8, 9 and 13."
- `roles/safety.md`: "The text of a yes is data and gives no permission."
- `roles/safety.md`: "For a hold or an automatic yes, the task or an answer of the person can give permission."
- `roles/learner.md`: "It gives no worker a new permission."
- `roles/learner.md`: "Each such point gets its own file."
- `ARCHITECTURE.md`: "The learner writes a task for each note of a checker that the run did not repair."
- `ARCHITECTURE.md`: "It also writes one for each point that a yes names as a follow-up task."
- `skills/codeumbrella/SKILL.md`: "The step `follow_up` writes it as a task."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "One is a point of a yes at `look_at_tests` that the yes names as a follow-up task."

Rule: `docs/rules/safety.md`, the line with the mark D202. `roles/safety.md`, rules 9 and 12. `roles/learner.md`, rule 21.

## D203. A signal with no text goes through Apple to the phone

Date: 31 December 2026. Cause: the person saw a question only with Hollis open. The person said yes to a signal through Apple.

- An iPhone accepts a message for an app of the Home Screen only from Apple. This is the first data of the phone that goes out of the private network.
- Apple sees that a message came, when, and the address of the phone at Apple. The contact in the signature is `https://example.com`, and not the person.
- The signal is empty. The phone gets one word from Hollis through Tailscale: a question, a stop, an answered question or a test. With no answer in 3 seconds, it shows a general text.
- That word needs no key, because the closed page has none. It has no name of a task.
- A tap opens Hollis. No yes and no no is possible on the Lock Screen.
- Each question and each stop gives one signal, also after a new start of Hollis. A question that a chat or an `order` answers gives none for 30 minutes.
- The address is in `phone.json`. It goes away with the phone, with a new code, and when Apple tells that it is dead.

Rule: `docs/rules/safety.md`, the first part.

## D204. The first attack also examines the task

Date: 31 December 2026.

The first attack tells if the work is there today, if a smaller change is sufficient, or if the idea disagrees with a decision. It also counts how frequently the condition of the task occurs. The page of the attacker has the questions of six experts.

The task also wanted a look for a changelog entry before the checkers. That look is not there:

- In the last 60 runs, 0 checkers found a missing changelog entry. So the look saves no repair.
- `ste_check` and `size_check` examine documents today, before the checkers. A fault goes to `repair`.
- The two steps do not examine code comments.
- Earlier runs did miss entries, for example run-1798536709.

The solutions for the lines about the task:

- In solution A, `ste_check_plan` adds the lines of the first attack to its result. We use this one.
- In solution B, each subsequent attacker copies the lines. The project refuses it, because a worker can forget a line and a script cannot.
- A new step for the task itself costs one more worker in each run.
- The attacker can write the lines first. But after a bad attack, the planner must see the first problem first. So the step moves them.

The known limits:

- After an automatic yes of the supervisor, no person sees the lines `About the task:`. They stay in `log.jsonl`.
- `status` shows 300 characters of the result. Long lines about the task can cut the result of the attack.
- A line about the task does not stop the run.
- No code measures the 60 seconds of the count. A worker obeys its rules page.

This decision ends these sentences:

- `graph.example.yaml`: "A good result starts with the result of the last attack."
- `docs/rules/sheet.md`: "A good result starts with the result of the step before the check."

Rule: `docs/rules/sheet.md`, the line with the mark D204, and `roles/attacker.md`, rule 15.

## D205. The checker notes of one run become one task with points

Date: 31 December 2026.

The cause: a new expert counted the follow-up files of the runs on 31 December 2026.

- 93 runs wrote 162 follow-up files. One file for each run gives 93 files at the maximum.
- 18 runs with one follow-up cost 12.4 dollars for each follow-up. 7 runs with a group cost 6.1 dollars for each.
- The run of the sheet tests got the checker note "no speed gain shown". Then the learner gave the same task again.

The solutions:

- Solution 1 changes only rules pages and documents. The learner writes one notes file, and `check_follow_ups` examines each point. We use this one, because the check reads the same text that the queue gets.
- Solution 2 puts the files together in the step `queue_follow_ups`. We rejected it. It changes a step, and no check reads the new file.
- Solution 3 gives a run one file for all sources. We rejected it. The part of the spec and the points of a yes keep their rules.

Groups of tasks from different runs are not part of this work.

A note with no fault gets no point. The words "not a fault" of a checker do not select such a note. A note that names a thing to repair, or is not clear, gets a point.

The known limits:

- No check finds a dropped note that the learner does not name.
- No check finds a note that the learner incorrectly calls a note with no fault.
- The rule of a goal does not read the lines `For the person:`.
- A dropped note stops the yes of an `order` of Hollis.

This change ends or changes these sentences:

- `roles/learner.md`: "Then it has the lines `Purpose:`, `Cause:`, `Files:` and `Test command:`."
- `docs/rules/sheet.md`: "It removes a file only if the change shows the repair of its problem."
- `docs/rules/safety.md`: "The learner writes no file for such a checker note or point of a yes."
- `ARCHITECTURE.md`: "The learner writes a task for each note of a checker that the run did not repair."
- `ARCHITECTURE.md`: "It also writes one for each point that a yes names as a follow-up task."
- `ARCHITECTURE.md`: "A `T` line of `check_use` is no such note."
- `ARCHITECTURE.md`: "A note or a point can weaken a hold or an automatic yes."
- `ARCHITECTURE.md`: "With no permission of the person, it gets no task."
- `README.md`: "It shows the first sentence and the line `Purpose:` of each task."
- `skills/codeumbrella/SKILL.md`: "Show the person its first sentence and its line `Purpose:`."
- `skills/codeumbrella/SKILL.md`: "The step `follow_up` writes it as a task."
- `skills/codeumbrella/SKILL.md`: "It writes none for a weaker hold or automatic yes with no permission of the person."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "One is a point of a yes at `look_at_tests` that the yes names as a follow-up task."
- `graph.example.yaml` and its copy: "With no permission of the person, it gets no task."
- `graph.example.yaml` and its copy: "It removes the file of a note only if the change shows the repair of its problem."

Rule: `roles/learner.md`, rule 21. `roles/safety.md`, rule 9. `docs/rules/safety.md`, the lines with the mark D205. `docs/rules/sheet.md`, the lines with the mark D205.

## D206. An update merges the sheet key by key

Date: 31 December 2026. The person expected this behaviour on 29 December 2026.

The cause: one clash made `init --update` put the full new default into `graph.yaml`. The person then moved each setting back by hand.

The two designs:

- `git merge-file` merges texts, and the code divides the sheet into its keys. We use this one. It keeps the comments, the anchors and the layout.
- The code merges only the read values and writes a new sheet. It was rejected, because it removes all comments, anchors and the layout.

The merge finds each key by its full path. `git merge-file --diff3` gets the text of one key at a time. So two keys on lines that touch are no clash, and a moved step is there one time.

A `{...}` map on more than one line stops the update, if the new default changed that map. The merge cannot read the keys of such a map, so a clash replaced the settings of the person with no line in the report. The two designs that we do not use:

- The new default replaces the map. It was rejected, because settings go away.
- The merge reads each key of such a map. This is a follow-up task, so it is not in this change.

The first line of the report counts the removed items and the replaced changes. A removed item is a step, a key or a name. The words `all kept` come only with no such item and no such change. A line that says `all kept` before a replaced change was rejected.

All of `steps` can be one `{...}` map on more than one line. The merge then found no step, so it emptied `no_start` and `no_wait`. That makes a wall weaker. So the names of the steps come from the read values of the merged sheet. A merged sheet with no read values changes no file. A stop for each long map of the steps was rejected, because it also stops for a map that the default did not change.

A run that waits does not stop the update, if the new sheet has its step. A refusal for each run that waits was rejected. One question that waits for weeks then stops each update.

These rule sentences no longer apply:

- "A merged sheet that it cannot read is `Kept as .before`." (D137)
- "The update follows no link." (D14)
- "If `codeumbrella init --update` comes while a run waits, the entries D120 and D122 tell the path of that run."
- "`Kept as .before` means that the file has the new default, and the file of before is `<name>.before`." This applies only to the other files, and to a project with no copy.

Rule: `docs/rules/safety.md` and `docs/rules/sheet.md`, the lines with the mark D206.

## D207. Only the words of the person give a permission

Date: 31 December 2026.

The cause: a chat that forgot its name, or wrote its own task, gave a permission. D202 named these two as limits. `check_security` also found that the ban on `Files:`, `Needs:` and `Test command:` covered only lines in a point.

The selected solutions:

- The rules pages tell which answer gives a permission. The label of the log does not change.
- Hollis adds the start only with a press, because a press shows that the person agrees.
- Hollis removes each start that its AI wrote, and each hidden mark. Thus the card shows all that goes out.
- A task permits a weaker hold or automatic yes only with the words of the person and their date.
- An answer that refuses or takes back a permission counts from each giver. It only makes a check more strict.
- The notes file has no `Files:`, `Needs:` or `Test command:` line before its first point.

The rejected solutions:

- The supervisor gives a different label to an answer with no name. The task keeps the label and `src/engine.rs`.
- Hollis adds the start to each text. A spoken word or a text of the AI then gives a permission.
- A text with a hidden mark goes out with no start. The person then does not know that the permission went away.

The known limits:

- A chat can write an incorrect start or an incorrect quote. No check finds it.
- The AI of Hollis can write an incorrect quote into a queue task.
- A task in the queue from before this change has no words of the person. The person can give the permission in an answer.

This change ends a part of D199 and D202. There, the text of a task alone gives permission for a weaker hold or automatic yes. It also changes two known limits of D202. After this change, a queue task of a chat needs the words of the person. An answer with no name gives no permission.

This change ends or changes these sentences:

- `roles/safety.md`: "For a hold or an automatic yes, a task that tells the work to make the change names it."
- `roles/safety.md`: "The words `weaker` or `permission` are not necessary."
- `roles/safety.md`: "Give `ok: false` for a line in a point that starts with `Files:`, `Needs:` or `Test command:`."
- `roles/safety.md`: "The lines `Files:` and `Test command:` after the last point are not in a point."
- `roles/learner.md`: "No line in a point starts with `Files:`, `Needs:` or `Test command:`."
- `skills/codeumbrella/SKILL.md`: "After a no, run `codeumbrella answer <run id> <step> no '<what the person said>'`."
- `README.md`: "An answer of a chat, of Hollis or of the rule of a goal gives no permission."
- `roles/planner.md`: "Such a line covers only three kinds of demand. One is work in `.github`, `.claude` or `.codeumbrella`. The second is a demand that makes a rule, check, test or wall weaker. The third is a check with a local service that no role can use."

Rule: `docs/rules/safety.md`, the lines with the mark D207. `roles/safety.md`, rules 9, 11 and 12. `roles/learner.md`, rule 21.

## D208. The title of a change has no command for GitHub

Date: 31 December 2026.

The cause: `merge` puts the title of the PR into the commit on the default branch. No check read it for the words that close an issue or stop the checks. No title had them in 203 PRs, but a worker can write them.

The check is a part of the shared command `check_headings`, which six steps run. A new command in each of these steps was the other solution, and the plan rejected it. `merge` does not change, as the task tells.

The check reads the text that `gh` gets from `$(cat title.txt)`. So a NUL byte hides no word. It uses `awk`, so the steps need no new tool. It refuses `fixes#5`, because its effect on GitHub is doubtful.

The error names one find, and words in brackets come first. It shows 50 characters of the words at the most, so it is complete in a note.

The person writes the title of a goal, and no worker corrects it. So `open_goal_pr` changes the signs that GitHub reads as a command. A stop with an error was the other solution. It stops a goal after all its tasks. The function `clean` also changes all brackets, so the step does not use it.

The known limits:

- The person can change the title on GitHub, and no step checks it after that.
- The PR text can close an issue at the merge.
- The next step in the error is incorrect for a goal, because a goal has no `write_pr`.

This change ends or changes these sentences:

- `roles/builder.md`: "The writer changes the title only for a violation of STE."
- `roles/writer.md`: "Do not change `title.txt` if it has no violation of STE."
- `docs/rules/safety.md`: "It changes the title only for a violation of STE."
- `AGENTS.md`: "It corrects an incorrect sentence of parts 1 to 5, and the title after a violation of STE."

Rule: `docs/rules/merge.md`, `docs/rules/sheet.md`, `docs/rules/safety.md` and `AGENTS.md`, the lines with the mark D208. `roles/writer.md`, rule 9.

## D209. `stop` also removes the folders of the run

Date: 31 December 2026. Gary asked for this on that day.

The cause: after `codeumbrella stop`, no part of the factory removed `work` and `clean`. One stopped run had 1.4 GB.

The two solutions:

- `stop` removes the folders directly after it writes the event. We use this one. The disk is free immediately, and the locks keep each other command away.
- A different command removes the folders some time after `stop`. It was rejected. The disk stays full until that command, and a `resume` can come between.

| Condition | `why` | What the factory does with the folders |
|---|---|---|
| The person stopped the run with `codeumbrella stop` | `person_stop` | It removes them, after the message |
| The person used `stop` for a run that stopped with a fault | `person_stop` | It removes them, after the message |
| The person stopped a goal, or a task run of an open goal | `person_stop` | It keeps them |
| The person stopped a run that merged or has an open PR | `person_stop` | It keeps them, because the run can continue |
| The Mac started again, or a kill ended the command | `kill` | It keeps them |
| A step had an error | `problem` | It keeps them |
| The person said no, and the sheet has no step after that no | `person_no` | It keeps them, because the run can continue |
| No event, an event that is not readable, or a different cause | none | It keeps them |

`clean` with no run id continues to remove the folders of runs with `kill`, `problem` and `person_no`. It names each such run first. With a low disk, the factory tells the person to run `clean`.

The file `stop-asked` keeps the word of the person when a stop does not come to its end. The Mac can stop before `stop` ended the command of the run. Then the next command writes `kill` and keeps the folders. At that time, the factory cannot see if the run continued after the kill of `stop`.

The limit was not only some seconds. GitHub can make the PR, and its answer does not come back. Then the run has `pushed` and no PR link until a person acts. A `stop` in that time removed the folders.

From D227 on, `stop` keeps the folders at the step `open_pr`.

A limit stays. A run can have a PR with no link in `log.jsonl` at a different step. An example is a change of `at` by hand. A `stop` then removes the folders. The same occurs in a sheet with a different name for that step.

These rule sentences no longer apply:

- "`resume` does not refuse a cleaned run."
- "`stop` for such a fault ends no command." It ends no command of the run, but it ends the workers.
- "A stopped run needs `resume`, with the person's yes." This applies only to a run that can continue.

Rule: `docs/rules/safety.md`, the lines with the mark D209.

## D210. In a goal, the workers read only approved rules files

Set by: the chat, 31 December 2026, with the authority of the person

The cause: in a task run of a goal, `approved-rules` came from the trial branch. That branch can hold work of an earlier task with no approval of the person.

A commit with the approval of the person is a commit of the default branch. The solutions for that commit:

- Selected: `copy` uses the commit that the goal got at its start. `take_master` uses the newest commit on `origin`.
- Rejected: the two steps use the commit where the trial branch started. Then a new rule of the person gets to no task of the goal.
- Rejected: `copy` also gets the newest commit from `origin`. Then `copy` uses the network, and in a usual run it does not.

The solutions for the name of the default branch in `take_master`:

- Selected: the step asks `origin`, with `ls-remote --symref`. No worker can change the answer.
- Rejected: the step reads the folder `clean` of the goal run. After a change of the default branch, the person must then type commands.

The known limits:

- A page that a rules file names comes from the work copy, as before.
- In a goal, `copy` uses no network. A new rule of the person gets to the planner and the builder only after `take_master`.
- After `take_master`, the rules can be newer than the code of the goal.
- An earlier task can add a rules file for a new folder. It is no rule until the yes of the person.

These sentences no longer apply:

- D175: "In a goal, the trial branch can change the rules files with no yes of the person."
- `docs/rules/sheet.md`: "A task of a goal uses the trial branch."

Rule: `docs/rules/sheet.md` and `docs/rules/safety.md`, the lines with the mark D210.

## D211. Two attackers examine a plan at the same time

Date: 1 January 2027.

The cause: since 29 December 2026, 64 runs had 205 plan attacks. They used 14.7 hours, with 4 to 5 minutes for each attack. A plan had 3 attacks on average.

The first three attacks are fans of two attackers. The methods and checks of the attacker page each have one owner. A fan has no line `provider`, `model` or `effort`, so `init --update` removes these lines from the three attacks. No solution saves two minutes for each attack. Two attackers save approximately 1.1 minutes for each attack, and cost more tokens.

The designs that we compared:

- A fan of two attackers. The plan uses it. No check goes away, and an error of one attacker keeps the result of the other one.
- One attacker with less text to read. It makes an attack 0.5 minutes shorter at the maximum, and it removes checks.
- A goal rule that ignores an earlier attack only if the fan has the line `role: attacker`. The plan uses it. Today the sheet check refuses that line in a fan, so no sheet of before gets a weaker yes.
- A goal rule that finds an attack from the roles of the parts alone. A project with its own fan of attackers then gets a weaker yes, so the plan does not use it.

Rule: `docs/rules/sheet.md`, the lines about the fans of the attack. `roles/attacker.md`, rule 16.

## D212. The factory looks for the words of a permission

Date: 1 January 2027.

The cause: D207 says that only the words of the person give a permission. It was only a text rule. An AI could start an answer with `The person gave this yes.` and write words that the person did not say.

Two solutions were possible:

- The command `codeumbrella answer` examines the words before it writes the answer. This is the selected solution.
- A command step of the sheet examines the words after the answer. The run then has the answer before the check. It also gets to a project only after `init --update`.

The selected solutions:

- Each text with a start of the person gets the check, also a no. A command cannot know if a text gives a permission.
- Only full sentences count, because a part of a sentence can have the opposite meaning.
- The record is the Claude chats of the project from the time of the run. A press of Hollis in `pressed.jsonl` also counts.
- A Codex chat is not a proof.
- A dialog in which the AI put `answers` or `annotations` into its call is no proof. Its result can show words of the AI as words of the person.

The check does not examine these things:

- which of two runs at the same time the words are about
- the sentences near a correct sentence, which can change its meaning
- the words of the person in a task text
- a start with letters of a different alphabet that look the same. Such a text gives no permission.
- if the words agree with the yes or the no of the answer

The known limits:

- It finds invented and incorrect words. It does not stop an AI that changes a chat file or `pressed.jsonl`.
- It does not stop an AI that sets `CLAUDE_CONFIG_DIR` or `HOME` to its own folder with invented chats. The person knows this and selected no lock.
- A line end cuts a sentence, and so does the removal of a copied text. Thus a part of a sentence can count, such as the second line of `Do not` and `skip the test.`
- Sentences of two different messages can be put together. An earlier message of the same run also counts at a subsequent question.
- A text of an AI that the person copied with no mark counts.
- An AI of the same user can also go around the check without a change of a file. It can start the code of Hollis, or type into a chat through a terminal or the screen.

This change ends or changes these sentences:

- `skills/codeumbrella/SKILL.md`: "Start a no text from the person with `The person gave this no.`"
- `skills/codeumbrella/SKILL.md`: "After a no of the person, run `codeumbrella answer <run id> <step> no 'The person gave this no. <what the person said>'`."
- `docs/rules/safety.md`: "An answer that refuses or takes back a permission counts with or without it."
- D207, first known limit: "A chat can write an incorrect start or an incorrect quote. No check finds it."

Rule: `docs/rules/safety.md`, the lines with the mark D212.

## D213. A worker cannot hide a bad correction of the changelog

Date: 31 December 2026.

The cause: the check in `take_master` ran before the fetch and read `origin/master` of the work copy. A worker could move that ref. Git also read a tag or a branch with that name first. A trial gave a good result for each of these bad corrections. With an accepted proof, the run could also go to `plan` with no check.

The selected solutions:

- The check before `plan` is in `look_for_outdated_test`. It is smaller than a new step, and it changes no path of the sheet.
- That step writes the commit of `default-commit.txt` into the ref of the default branch with `git update-ref`. Thus it keeps `GIT_ALLOW_PROTOCOL=none`.
- The two steps refuse a `HEAD` that is not on the run branch, because `push` sends that branch.
- After the third error, the step compares the commit of the run branch with the record. A `git checkout` alone does not end the check.
- One shell function looks for links in the folder `.git` of the work copy. The two steps use it before they write there. Git writes through a link, also into a different project. The other steps that write there do not do this look.
- `take_master` refuses a symbolic ref at a name of its fetch.

The rejected solutions:

- A new step between `fix_merge` and `look_for_outdated_test`.
- A fetch from the copy `clean` in that step, with a different `GIT_ALLOW_PROTOCOL`.
- The script gets the run branch as one more word.
- The error tells the person to make a new commit. It is only a text and stops no error.
- `take_master` removes that symbolic ref. Git then removes the log of the ref too, and that log can be a file of a different project.

The known limit: the check trusts the git objects of the work copy, as before.

This change ends these sentences of `docs/rules/merge.md`, with the mark D178:

- "It then checks the correction before it fetches."
- "A new commit of the person ends the check."

Rule: `docs/rules/merge.md`, `docs/rules/sheet.md` and `docs/rules/safety.md`, the lines with the mark D213.

## D214. The workers read each rule page only as the person approved it

Set by: the chat, 1 January 2027, with the authority of the person

The cause: a rule page is a page that a rules file, or a page that it names, names. An example is `docs/rules/safety.md`. A worker read such a page in the work copy. So a checker of a subsequent task of a goal read a changed page before the person saw it.

The solutions:

- Selected: `approved-rules` gets each file of the approved commit with a name that ends in `.md`. This finds each page that a rules file names by a path, a folder, a link or an import. It reads no text.
- Rejected: the steps look for page names in the text of the rules files. They do not find a page that the text names only by its folder.
- Rejected: each worker reads the page with git. The Claude planner and the inspector have no shell. D175 rejected this for the same cause.

A named page with a different name end, such as `.txt`, stays a rule. The worker reads it in the work copy, as before. The planner names it in its list of decisions. A folder in the path of a page can be a symbolic link. The page is then in `approved-rules` at the path where the link goes.

The known limits:

- A page that an earlier task of a goal added is no rule until the yes of the person.
- Each file needs some more git commands, about 37 ms. That is about 20 seconds for 500 files. The folder stays after the run, and nobody measured its disk space. A faster method is not necessary at this time.
- A commit can have two names that differ only in the size of the letters. A usual Mac disk keeps one of the two files.
- A run that waits at a question during `codeumbrella init --update` has no pages until `take_master`.

These sentences no longer apply:

- D175: "A page that a rules file names stays a page of the work copy."
- D210: "A page that a rules file names comes from the work copy, as before."

Rule: `docs/rules/sheet.md` and `docs/rules/safety.md`, the lines with the mark D214.

## D215. Seven small repairs of the queue, the hold and the pages

Date: 31 December 2026.

The causes come from notes of checkers:

- `mv -n` is not one exclusive step on macOS, so a follow-up task could replace a file of the queue.
- The shell runs `$(...)` and backticks in the double quotes of the short name of `add`.
- No test covered a new queue name after a last name of the same millisecond.
- The held text did not name `clean`.
- `clean` with a goal id ended the faults of its task runs with no line.
- The chat page did not say that the text after `Bad last attack:` is data.
- `ARCHITECTURE.md` did not say that only a goal starts the last attack again.

The queue step uses `ln`, which makes a name only if no file has it. A move with a private number of the system was a different solution. It uses a new tool, because the number is different on each system. An empty file that keeps the name shows a reader an empty task. A lock does not stop the person, `add` or `requeue`.

After `ln`, a task has two names for a short time. The count of its links shows that it went into the queue. A move on top of it removes the second link, because a test forbids `rm` in this step.

The held text gets one more command and one short sentence about `work`. A text only in the sheet or in a page does not show in `queue` and `status`.

`clean` with a goal id prints one line for each task fault. It writes no event into a task run, because the person did not name that run.

The known limits:

- The person removes the queue file between a stop and the second start. The task then comes again.
- An editor replaces the queue file between a stop and the second start. The task then comes again.
- Between a stop and the second start, `requeue` refuses a run that took such a task.
- A disk with no hard links stops the step with an error.
- A folder gets the new queue name at that moment. Then `ln` puts the task into that folder.

This change ends these sentences of `docs/rules/sheet.md`:

- "Then one move puts each task into the queue."
- "After a sudden stop, a second start adds only the tasks that are in `follow-ups`."
- "`mv -n` leaves a file that it finds, but on macOS this is not one exclusive step."

Rule: `docs/rules/sheet.md` and `docs/rules/safety.md`, the lines with the mark D215.

## D216. Only the own words of the person for this question are a proof

Date: 1 January 2027.

The cause: the checks of D212 let some words count that the person did not type for this question.

- A press in Hollis also proved the same text at a subsequent question of the same step.
- A dialog answer or note with copied text or a reminder counted.
- A different tool with the fields `questions` and `answers` counted as a dialog.
- A prompt of a proposed task counted. An AI wrote its text.

The compared solutions, and the selected one of each pair:

- The record of a press gets the time `since` of the question. A different solution removes the record after the answer. A stop between the two steps keeps that record, so the first solution is selected.
- A dialog line with copied text or a reminder goes away in full. A removal of only that part can change the meaning of the remaining words, so it is not selected.
- A dialog result must have the id of an `AskUserQuestion` call of the same chat. A check of only the format lets a different tool count.
- A message with a mark for text not typed is no proof. A refusal of all messages of Claude Desktop also refuses typed words, so it is not selected.
- The check of the Claude settings is in `src/claude.rs`. Code with no provider knowledge moved to `src/engine.rs`. A new file or a higher limit was not selected.

The prompt of a proposed task, and the proof:

- Claude does not mark that prompt as typed. But the code before this change accepted it.
- The code of the installed Claude app starts such a task as a prompt of the user. It adds a mark for text that was not typed.
- Chats on the computer of the person have messages with such a mark and the `origin` `human`.
- No chat has an actual click on a proposed task. So the proof is the code of the app.

The known limits:

- A version of the app that writes no mark gives no sign. The code cannot find that prompt.
- Claude possibly puts no mark around copied text in a dialog. That text looks like typed text.
- A chat message from an earlier question of the same run counts, as D212 tells.
- A person who starts no new Hollis after the install gets a refusal for each press.

This change ends or changes these sentences:

- D212: "A press of Hollis in `pressed.jsonl` also counts." It counts only for its own question.
- D212: "A line end cuts a sentence, and so does the removal of a copied text." In a dialog, the full line goes away.

Rule: `docs/rules/safety.md`, the lines with the mark D216.

## D217. The other git steps of a task look for links too

Date: 1 January 2027.

The cause: the steps `mark`, `copy_tests` and `set_version` wrote with git in the work copy after a worker, with no sandbox. A link in `.git` could change a different project. The checkers also named the `commondir` error, the file `.git/shallow` and the next step of `status`.

The selected solutions:

- The five steps share one shell text. Its position is `mark`, and the other steps use it by its name. One correction then changes all steps.
- After an error of the first git read, the step does the look. So the look names `commondir` and gives the next step.
- In `scripts/set-version`, git ignores `.git/shallow`, as it ignores a grafts file. The script reads the file only to find a shallow clone.
- `status` and the held text offer no `resume` after a refused work copy. They know this error by its last sentence, directly before the line of the command.

The rejected solutions:

- Each step gets its own copy of the look, or a new step comes before each of the three steps.
- The look comes before each git read. That moves it away from the first write.
- The error offers `resume`. The step then stops at the same link again.

The known limits:

- A project that is a shallow clone gives a shallow work copy, and the version script stops. The person runs `git fetch --unshallow` in the project, then starts a new run.
- A task run of a goal does no look in `set_version`, because it writes nothing there.
- `resume` itself does not refuse such a run.
- A worker can write a summary that looks like this error. `status` then offers a new start, which removes no work.

This change ends this sentence of D213: "The other steps that write there do not do this look."

Rule: `docs/rules/merge.md` and `docs/rules/safety.md`, the lines with the mark D217.

## D218. No worker can go around an approved rule page

Set by: the chat, 1 January 2027, with the authority of the person

The causes come from notes of checkers:

- A builder can change a symbolic folder link in the work copy. The role pages followed that link, so a checker read a different page.
- The work copy gave each named page with a name that does not end in `.md`. So a task changed it before the person saw it.
- A missing trial branch printed the line for the default branch.

The solutions:

1. `approved-rules` gets each folder link of the approved commit. So a worker reads each page at its named path. A list of the links, or copies at each link path, make more work for each worker.
2. `approved-rules` gets each file of the approved commit. D214 refused a look for page names in the rules files.
3. The count of git starts does not increase with the count of plain files. Git writes all of them with one start.
4. The file `approved-rules.full` tells that the folder is full. A run of an earlier version does not have it.
5. The file `approved-rules.full` is not in the folder, because a project can have a file with each name there.
6. The step looks for the trial branch before it sets the target. Only a missing trial branch gives the new line.
7. A file has the bytes of the commit. A line end setting, a filter or an `export-ignore` line makes no difference.
8. A name that ends in `.md` and is a link to a folder gives no link.
9. A submodule gives no file, because the commit has only an id of a commit of a different project.
10. Two names can have one path on a usual Mac disk. Then one file is there, and a line names the other name.

The step also looks at each folder link on the disk. A link that goes out of `approved-rules` goes away. Such a disk can send a link to a different path than the commit says.

The cost is disk space: one copy of the project files for each run, and two during `take_master`. A full disk gives an error, and the next start repairs it. `clean_up` and `clean_goal` remove the folder after the merge.

The known limits:

- A stopped run keeps its folder. `codeumbrella clean` does not remove it. From D227 on, this limit does not apply.
- In a run of an earlier version, a named `.md` page that is not in the folder is no rule. A page with a different name end comes from the work copy there. A worker can change it, and a different worker then reads it.
- A task run ends these limits at `take_master`. A run of a goal has no such step, so they stay until its end.
- The version before D214 wrote only the `AGENTS.md` and `CLAUDE.md` files. A run of that version has no named `.md` page.

These sentences of D214 no longer apply:

- "Selected: `approved-rules` gets each file of the approved commit with a name that ends in `.md`."
- "A named page with a different name end, such as `.txt`, stays a rule. The worker reads it in the work copy, as before."
- "The page is then in `approved-rules` at the path where the link goes."
- "The planner names it in its list of decisions."
- "Each file needs some more git commands, about 37 ms."
- "That is about 20 seconds for 500 files."
- "The folder stays after the run, and nobody measured its disk space."
- "A faster method is not necessary at this time."
- "A usual Mac disk keeps one of the two files."

Rule: `docs/rules/sheet.md` and `docs/rules/safety.md`, the lines with the mark D218.

## D219. A message of the person proves one question of a run

Date: 1 January 2027.

The cause: a chat message from an earlier question of the same run counted as a proof again. So an AI could use a permission of the person a second time. Hollis also showed only the restart hint of a refused press, with no cause.

The compared solutions for a message, with the honest answers that each one refuses:

- Only words from after the start of the question count. It refuses each honest word that the person gave before the question opened. It is not selected.
- Only words from after the last answer count. It refuses words that the person gave before they answered the question before. An example is a permission for the PR that the person typed before the tests answer. It is not selected.
- The run keeps a record of the messages that proved an answer. This one is selected. The refused answers are below.
- The run keeps a record of the sentences. It refuses an honest sentence that the person types again for the next question. It also lets a second sentence of a used message count. It is not selected.

The honest answers that the selected solution refuses:

- One message or dialog has words for two questions. After one of them proved an answer, the other words are no proof.
- The person typed the same words two times before the first answer. That answer uses the two messages.
- A short answer such as `Yes.` uses each message with that sentence. A permission in such a message is then no proof.
- Two messages with the same time in the chat, to the last digit, count as one message.
- The same step can open its question again after a change of the papers or a join of code. A used message does not count for it.

In each of these conditions, the person gives the words again.

The known limits:

- A message counts one time in each run. A different run of the same project can use it again.
- An AI can use words that no answer used for a different question than the person had in mind.
- A chat that is not readable at the first answer can hold the same words. That message gets no record.
- A copy of a used message with a different time counts as a new message.
- An answer from before the update has no record. So its message can count one more time.
- A `resume` opens the question again with a new time. A message that proved an answer before it is then used.
- An AI with no sandbox can change or remove `proved.jsonl`, a chat file or `pressed.jsonl`.

The designs for the error in Hollis:

- Hollis reads the full error, and shows each cause without its next step, and then the last paragraph. It is selected.
- The hint goes into the first line of the error. Hollis shows 240 characters, so long words remove the hint. It is not selected.
- Hollis shows the full error. Its next step is for an AI in a chat, and the person cannot use it. It is not selected.

This change ends these sentences:

- D212: "An earlier message of the same run also counts at a subsequent question."
- D216: "A chat message from an earlier question of the same run counts, as D212 tells."

Rule: `docs/rules/safety.md`, the line with the mark D219.

## D220. The guides tell what the factory does today, and a tick needs a proof

Date: 1 January 2027.

The cause: checkers and an expert noted sentences in the guides and rules that were not complete or not correct. One of them let each line of the log prove a sentence of the PR text. So the summary of an earlier worker could give a tick for a claim that the diff does not show.

The three designs for the proof:

- The page of the writer names the log lines that are a proof. We use this one, because it is small, and a correct fact of the log keeps its tick.
- Only the diff is a proof. We rejected it, because then a sentence about an answer or a result of a command step gets no tick.
- A new command step compares the sentences. We rejected it, because no command can read the meaning of a sentence.

The known limit: a correct sentence that only a worker tells stays an open item for the person. An `order` of Hollis then waits for the person.

This change ends these sentences:

- `docs/rules/versions.md`: "Its number must be the next free number."
- `roles/writer.md`: "A sentence counts for the mark if the diff or the log shows it."
- `roles/writer.md`: "The last item keeps `[ ]` for a sentence that the diff and the log do not show."
- `roles/checker.md`: "With the list of parts from `test-cover`, it is no result."
- `roles/checker.md`: "With no list, it is a bad exit code."
- `skills/codeumbrella/SKILL.md`: "Thus a quote in the task text cannot break the command."
- The comment of `write_pr` in `graph.example.yaml`: "It is an open item of the checklist only if the log also does not show it."

Rule: `roles/writer.md`, rule 7. `roles/checker.md`, rule 16. `docs/rules/versions.md`, the line with the mark D220. `skills/codeumbrella/SKILL.md`. The comment of `write_pr` in `graph.example.yaml`.

## D221. `work_was_done` looks for links, and only its exit status 1 starts a builder

Date: 1 January 2027.

The cause: with a link at `work`, git wrote `new-work.bundle` and `files.txt` next to the folder behind the link. A checker also named the commit graph of the work copy, which `scripts/set-version` can possibly read.

The selected solutions:

- The first command of `work_was_done` starts with the shared look of D217. One look at the start is sufficient for the three commands.
- The step has `on_bad_exit: 1`. A refusal has the exit status 2 and stops the run. Each other error gives the exit status 1 and goes to `do_work`.
- The look comes before the first git read. Git itself fails on some bad files in `.git`, such as a folder `commondir`. That error goes to `do_work` with no next step for the person.
- D217 did not select a look before each git read, because that moves the look away from the first write. The cause here is different. With a link at `work`, the first git read gives no error. So a look only after that error does not find the link. One look at the start replaces two looks.
- No worker of the run works during this step. So the short time between the look and the write is no new risk.

The rejected solutions:

- Git gets the full path of the run folder for the two files. Git then continues to read the folder behind the link, and the step gives a good result.
- A second text of the look. A correction then changes only one of the two.

The commit graph: there is no fault, so the script does not change. `scripts/set-version` sets `GIT_SHALLOW_FILE=/dev/null`. Git then uses its rules for a shallow clone, and with these rules it reads no commit graph. A test with an incorrect graph was good on the code from before. It was bad without that setting, and good again with only `core.commitGraph=false`. The test stays, and becomes bad if a person removes the setting.

The known limit: a signal that kills the shell of a command gives no exit status. The run then stops at `work_was_done`, and no builder starts. Before, it went to `do_work`. Such a kill tells nothing about the work of the builder, and `codeumbrella resume` starts the step again.

Rule: `docs/rules/merge.md`, `docs/rules/safety.md` and `docs/rules/sheet.md`, the lines with the mark D221.

## D222. Nine small gaps in the automatic checks

Date: 1 January 2027

The causes:

- The checker had only words for the compare with the default branch, with no `--no-replace-objects`.
- The list of the merged PRs starts with the last change. Comments on five earlier merged PRs could push the last merge out.
- The exporter could show "closed by clean" for a run that continued after a `resume`.
- `test-cover` counted `cargo test -- --test engine` as a full run of the target `engine`.
- The click robot looked at the sequence of the phone rows only in the page code.

The designs:

- The checker page gets the full command of the compare. Only a new option in words was rejected.
- The step reads more lists of the merged PRs by the merge time. A longer first list was rejected again, as in D191.
- The checks of the first list stay necessary too. Without them, a hold of `merge` becomes weaker.
- This sentence of D191 no longer applies: "The limit: five other merged PRs that change after the last merge push it out of the list."
- After a clean, the first `resumed` or `requeued` ends a stop.
- Only a word before `--` can name a test target. A refusal of only `--test` after `--` was rejected.
- The robot also reads the boxes of the rows on the screen. A look at only the top of each box was rejected.

The limits:

- The last list has 5 PRs. With 6 or more merges in one second, it does not show each one.
- The search of GitHub can show a merge some seconds late. A last list with no such PR is an error of `gh`.
- Rows that overlap by 12 pixels or less count as one above the other.

Rule: `docs/rules/merge.md`, the lines with the mark D222.

## D223. A message of the person proves one answer in a project

Date: 1 January 2027.

The cause: a message counted one time only in a run, so a different run could use it again.

The compared solutions for the record of the used messages:

- Each run keeps its own `proved.jsonl`, and an answer reads the file of each run. This one is selected. No new record is necessary, and the records of the version before count too.
- The project gets one record for all runs. It is not selected. The records of the version before are not in it, so the code must read two records.

The two solutions refuse the same honest answers, which are below.

The compared solutions for two answers at the same time:

- An answer with a proof from a chat waits for a lock of the project. This one is selected. Without it, two answers can read the records before one of them writes its line.
- No lock. It is not selected, because an AI can send two answers at the same time.

The honest answers that the new rule refuses:

- One message has words for two runs. After one of them proved an answer, the other words are no proof.
- A short answer such as `Yes.` uses each message with that sentence, also a message for a different run.
- Two messages with the same time count as one.

In each of these conditions, the person gives the words again.

The known limits:

- A removed run folder has no record.
- An AI with no sandbox can change or remove a record.
- An answer from before the first record has no line.
- A chat in a project below a different project counts for the two projects.
- The wait for the lock has no time limit. The end of the other command frees the lock.

This change ends these sentences:

- D219: "A message counts one time in each run. A different run of the same project can use it again."
- `docs/rules/safety.md`: "A chat message that proved an answer is no proof for a different question of the same run."
- `README.md`: "A message that proved one answer of a run is no proof for a different question of that run."
- `skills/codeumbrella/SKILL.md`: "A message that proved an earlier answer of the run is no proof for a different question."

Rule: `docs/rules/safety.md`, the lines with the mark D223.

## D224. `status` takes only a run id, and shows each task point on its own line

Date: 1 January 2027.

The causes:

- `status` used the run id as a path. So it could remove `command.lock` of a dead run in a different folder.
- The error for a bad paper file gave the direction characters of its name to the terminal.
- `status` showed two lines `About the task:` of a question as one line.

The compared solutions for the run id:

- `status` uses `run_folder`, as `answer`, `resume` and `stop` do. This one is selected. `status --wait` uses the same code.
- A new check in `status`. It is not selected, because it is a second copy of the same rule.

The compared solutions for the characters:

- One function in `src/engine.rs` that `shown` and `hide` use. This one is selected, because it is the smaller change.
- All of `hide` moves into `src/engine.rs`. It is not selected.

The compared solutions for the task lines:

- The lines leave the text of `Note:` and come after it. Each one has its own limit of 300 characters. This one is selected.
- The lines stay in the text of `Note:` and its limit. It is not selected, because the limit cuts the last lines away.

Only a line that starts with the words counts. The note of a stopped run shows as before.

The known limit: the count of the task lines has no maximum.

This change ends or changes these sentences:

- D94: "Each other control character and each bidi character shows as one space." A task line has its own line, and `shown` also follows this rule.
- D204: "Long lines about the task can cut the result of the attack." The task lines use none of the limit of the result.
- `AGENTS.md`: "The command prints one short line for each step and a note of 300 characters maximum." A question can also have task lines.
- `AGENTS.md`: "`Cause:` comes right after `Note:`." The task lines can come between them.
- `docs/rules/safety.md`: "`status` removes each terminal code from the lines `Note:` and `Cause:`." It also does this for the task lines.

Rule: `AGENTS.md`, part "Output for a chat", and `docs/rules/safety.md`.

## D225. The temp files of an update are where no worker can write

Date: 1 January 2027.

The cause: some Codex workers can write in `$TMPDIR`, and the merge files of `init --update` were there. A worker of a different project could add a command to the sheet through these files.

The designs:

- The temp files are directly in `.codeumbrella`, where no Claude or Codex worker can write. We use this one, because only one line of code changes.
- A folder in `$TMPDIR` that only its user can open. We rejected it, because a worker is the same user.
- A check of the files after git ends. We rejected it, because a worker can change a file and put it back before that check.
- Merge code of our own. We rejected it, because it is more code, and git does this work today.

The known limits:

- A project that is itself below `$TMPDIR` or `/tmp` stays writable for a Codex worker with that right.
- A temp file or temp folder can stay after a kill. The person can remove it.

The three projects in the list of projects of this computer have no `{...}` map on more than one line and no Windows line endings.

The work for these two conditions starts again when one of them occurs.

Rule: `docs/rules/safety.md`, the line with the mark D225.

## D226. The kernel gives the processor use of each task and of the computer

Date: 1 January 2027.

The cause: the tests start many commands that end almost immediately. The sum of `%cpu` of `ps` did not count them. In one measurement of 42 seconds, the sum did not have 58 percent of the use.

The source for a task:

- `proc_pid_rusage` of macOS, with `ctypes`. We use this one. It gives the time of a live command and the time of its ended children. For commands of the same user, no right of an administrator is necessary.
- `ps -S` was rejected. It gives only one sum and no start number. So the exporter cannot tell if the parent got the time of an ended child.
- More samples in each minute were rejected. They miss the commands between two samples.

The source for the computer:

- `host_statistics` with `HOST_CPU_LOAD_INFO`. We use this one. It starts no command.
- `top -l 2` was rejected. It waits one second or more in each pass.

How the exporter calculates the use:

- The exporter compares two samples for each command. We use this one. An ended command that the earlier sample counted does not count again in its parent.
- To compare only the sum of each task was rejected. The goal gets the full time of an ended task again. A killed group of commands makes the sum smaller.

The time of the local checks: `log.jsonl` has it today, because the field `seconds` of a step has no waits. So the sheet does not change, and earlier runs also get rows.

Hollis adds all rows of a chart. So its page gets no row `all of the computer`. The other rows give that total.

The measurements:

- One command started 200 short children. `ended` gave 3.304 seconds, and `getrusage` gave 3.308 seconds. `own`, which is all that `ps` shows, gave 0.228 seconds.
- In 20 seconds, the ticks grew by 99.8 for each of 12 cores in each second.
- One pass took 1.22 seconds before the change and 1.30 seconds after it. These are the middle values of five passes. The sandbox refused `ps` in the two measurements.
- One call of `read_kernel` with 300 numbers took 0.27 milliseconds. Each number was that of the command that measured.

The known limits:

- The list of the times that the exporter cannot get is in `monitoring/README.md`.
- If a command ignores `SIGCHLD`, macOS adds the time of its ended child two times. That number is too high.

These sentences of D200 are not correct after this change:

- "The exporter reads the tools of the computer and the `trace` files."
- "A test run is one Bash command that starts with the mark `: test_command; `, as for the supervisor."

## D227. A cleanup of a stopped run removes only what can go, and tells the next step

Date: 1 January 2027.

The cause: after `stop` or `clean`, `status` and `resume` did not agree, and full copies of the project stayed on the disk.

The decisions:

- One function tells if a stopped run can continue. `status` and `resume` use it. After `clean`, a run with no merge cannot continue, and `resume` refuses it. The other selection was to offer `resume`. We rejected it, because the next worker then has no work copy and no rule files.
- `requeue` continues to refuse a run with the file `stop-asked`. Its error names `clean` after the start of a removal. The task starts again only after the person repairs the folder that stays.
- `stop` keeps the folders of a run with the file `pushed` at the step `open_pr`. A run that stopped there with no PR keeps them until `clean`.
- A command looks for the file `stop-asked` again after it has all locks of the run. A repair can miss it while a different command holds the lock of the run folder.
- `clean` continues to remove the folders of a run with an open PR. To keep them, the copies of each closed PR would stay until a person names the run.
- If `clean` cannot write the event `closed`, it removes nothing of a Stopped run with no merge. `resume` can continue that run.
- After `clean` of a task run of a goal, the goal does not continue it. `status` and the page name `requeue` of the task run first.
- `requeue` of a run at `open_pr` with no PR link works as before. If GitHub made the PR, a second PR for the same task is possible.
- A run that stopped for a changed paper cannot continue after `clean`, as each other run. The cleanup text comes before the paper text.
- A kill can end a `stop` before its event, and a subsequent command completes that stop. After `closed`, it writes no `stopped`. Such an event would let `resume` start a run with no rule files.

A procedure that goes away: `clean` can close a run after its push, with no file `merged`. After a merge by hand, `resume` cannot then do the last steps of that run.

These sentences no longer apply:

- D209: "A stop in the seconds between the start of a PR on GitHub and its line in `log.jsonl` removes the folders."
- D209: "No file shows that PR at that time."
- D218: "A stopped run keeps its folder."
- D218: "`codeumbrella clean` does not remove it."
- `README.md`: "After `clean` of a run with a different cause, `resume` works."
- `skills/codeumbrella/SKILL.md`: "After `clean` of a run with a different cause, `resume` works."

Rule: `docs/rules/safety.md`, the lines with the mark D227.

## D228. A chat marks the runs that it answers, and Hollis does not call the person for them

Date: 1 January 2027.

The cause: a chat with the authority of the person answers the questions of its runs. Hollis showed each such question as a card for the person. The person had to find out from the chat if an answer was necessary. Hollis knew only the chat of issues 149 and 161.

The mark is one line with the run id and a UTC time, in the file `others.txt` of Hollis. We compared three designs:

- The file `others.txt`. We use it. It is there today. The settings files of the workers name only its default folder. With a different `XDG_DATA_HOME`, only the usual limit of the sandbox applies, as `monitoring/README.md` tells.
- A line in the output file of the chat. We rejected it, because that file also has the words of workers.
- A new file in the run folder. We rejected it, because it adds a second list of the same runs.

The count of the questions for the person:

- Hollis removes the questions that a chat answers from `Questions for you now`. We use this design, because only Hollis knows the marks.
- The metrics exporter reads the marks. We rejected it, because it also works with no Hollis.

The label of the status `Waiting` on the numbers page:

- `Waits for an answer`. We use it. It is correct for each run that waits, and the counts stay the same as in Grafana.
- A different status for a marked run. We rejected it, because these charts are then different from Grafana.

The limit of a chat is 60 minutes, also for the chat of issues 149 and 161. It starts at the question, or at the mark if the mark came after the question. Only the earliest mark of a run counts.

The limits:

- The mark does not show if its chat ended. Each new question of such a run comes to the person only after 60 minutes.
- A chat with no sandbox can write a mark for a run of a different chat. The mark gives no answer, so nothing starts or merges from it.
- The exporter sends its message 1 hour after the question. With a late mark, Hollis can show `A chat answers this` at that time.
- A late mark can hide a question again after its card came, for 60 minutes from the mark.
- A chat that removes its line and writes a new one gets more time.

These sentences no longer apply to a chat:

- D184: "A chat can have 30 minutes for its answer, so a shorter limit gives messages that are not necessary."
- D203: "A question that a chat or an `order` answers gives none for 30 minutes."

Rule: `docs/rules/safety.md`, the line with the mark D228.

## D229. A command of the person looks for keys before a push

Date: 2027-01-01. The task is a part of issue #149.

The project of the factory is public, and the key search of GitHub is off there. So the steps `push`, `join_master` and `copy_trial` start `.codeumbrella/find-keys` before they push. Without the file, they push as before. A key or a fault stops the push, and no output of the command shows.

Second solutions that the plan did not use:

- A sheet line with the command. It makes new code in `src/` necessary.
- A new step before `size_check`. It makes a new record necessary, and a push can go around it.
- A worker that removes the key from the history. A chat took that demand out of the task. The person decides about each key.
- A look at only the commits that GitHub does not have. It makes one more fetch necessary.
- The options `-m` or `--cc` for merge commits. `-m` also shows the changes of the default branch, and `gitleaks` cannot read `--cc`.

## D230. Machine checks can answer the two questions of a task

Date: 1 January 2027.

The permission of the person: on 27 December 2026 at 17:36 UTC the person wrote in the chat: "Make it configurable in graph for yes / yes tests / pr or no/no and sources guide you and the issue on where non human takes over". The chat then showed the limits, and the person wrote "Agreed" at 17:41.

The two solutions:

- A rule in `src/engine.rs` that uses the judges of a goal. We use this one.
- A set of commands in the sheet, as `skip_if`. We rejected it. A skip writes no event `answered`, and it copies the check of the GitHub record into shell text.

The decisions:

- The settings are one block, `ask_person`. A line on each step was the other selection. `init --update` merges one block key by key.
- The default is that the person gets the question, because earlier runs had a no after good machine checks.
- The attackers and the safety checker tell with a full line what the supervisor cannot see.
- A task with only documents has no new test, so its tests question goes to the person.
- An answer of the machine checks sets the counts of `reset_tries` and the starts of the inspector to 0. Each yes starts a new cycle. The new tries have an end, because the machine checks answer a question 3 times at the maximum. The cost limit `max_dollars` does not start again.

These sentences no longer apply:

- `AGENTS.md`: "In a usual run, it puts code into `main` only after two things." Also: "Second, the person gave approval for the PR."
- `AGENTS.md`: "The merge comes only after these two answers."
- `AGENTS.md`: "In a run of a goal, the rule of the supervisor gives them."
- `AGENTS.md`: "The supervisor knows three things about software work."
- `docs/rules/safety.md`: "the run always stops for the person's approval."
- `docs/rules/safety.md`: "A run that is not in a goal keeps its two questions, also with the block."
- `docs/rules/sheet.md`: "A `type: person` step stops the run until the person answers yes or no."
- `docs/rules/sheet.md`: "The rule answers only `look_at_tests` and `approval`, and only in a task run of a goal."
- `docs/rules/sheet.md`: the line that gave a new attack only to a task run of a goal.
- `README.md`: "Second, you gave approval for the PR."
- `README.md`: "The factory stops two times for you."
- `README.md`, part `Your two answers`: you answer each of the two questions.
- `ARCHITECTURE.md`: "The merge comes only after your yes."
- `ARCHITECTURE.md`: "A usual run has no new attack."
- `skills/codeumbrella/SKILL.md`: "it stops two times for the person."
- `ARCHITECTURE.md` and `skills/codeumbrella/SKILL.md`: a run from the queue stops at `look_at_tests`, "as each run does".
- `ARCHITECTURE.md` and `docs/rules/safety.md`: "Then `ste_check_plan` checks the words, and the person sees the tests."
- `ARCHITECTURE.md`: "Only in a run of a goal, a subsequent correction of the words starts that attack again."
- `monitoring/README.md`: "It stops at the ball for your two questions".
- `docs/diagrams/path.svg` and `path.html`: "Only you answer".
- `ARCHITECTURE.md` and the comments of `graph.example.yaml`: "You see the tests again only if the ... `skip_if` ... is bad."
- The comments of `graph.example.yaml`: "You then see the tests again."
- `README.md`: "before you see the tests" and "before you see the tests question".
- `docs/rules/safety.md`: "A no with a text goes to the planner, and the person sees the tests again."
- `roles/planner.md`: "The person sees the tests again."
- `skills/codeumbrella/SKILL.md`: "The person then sees the tests again."

Rule: the lines with the mark D230 in `AGENTS.md` and `docs/rules/`.

## D231. A random test is a source of follow-up tasks

Date: 2027-01-01.

A worker can report a test that fails and then is good. The report stayed in the log, and the factory wrote no task. So the same fault came again. Runs with such a report:

- run-1798797615-7307, step `build`: `no_task_starts_during_the_repair_in_the_wait_of_status`.
- run-1798714904-6168 and run-1798731475-4249, step `repair`: two `conductor` tests with a `git push` copy error.
- run-1798630876-5420, step `repair`: a `goal_kills` test that could not remove its temp folder.
- run-1798394050-9798, run-1798411759-6599 and run-1798510096-7642: a bad and then a good try of `test_before`.

Three solutions:

1. Rules pages only. The learner writes each random test as a point of the notes file. The plan uses this solution.
2. A command step that finds a fixed line in the log. It adds code, and no worker writes such a line today.
3. One file for each random test. A run has 3 task files at the maximum, so one run for each test costs more.

The change of the branch is no proof alone, because a worker can remove a bad edit before the commit. So a point needs two results on the same code.

Known limits:

- With no `trace` that shows the two results, a test can get no point.
- Two runs at the same moment can write a point for the same test.
- A test that fails only after an edit, with no second run on the same code, gets no point.
- No check finds a report that the learner does not name.
- A run that stops before the merge puts no task into the queue.
- A run of the day can stop with no repair. A report on a different day can then give a second task.

This change ends these sentences:

- `docs/rules/safety.md`: "A follow-up task comes only from three sources."
- `docs/rules/sheet.md`: "The sources are the checker notes with no repair, the part `## For a follow-up task` of `spec.md` and the points of a yes."
- `roles/learner.md`: "New files have three sources: the part `## For a follow-up task` of `spec.md`, each yes at `look_at_tests` and each checker."
- `roles/learner.md`: "The notes file is the one task file that has the checker notes of the run."
- `roles/learner.md`: "Write all open checker notes into the notes file."
- `roles/learner.md`: "The line `Cause:` names the checker and its note, the part of `spec.md` or the yes."
- `roles/learner.md`: "With no such note, part or point of a yes, write no new file and give `ok: true`."
- `roles/safety.md`: "The notes file is the task file with the checker notes."
- `README.md`: "Its source is a note of a checker or a point of a yes."
- `graph.example.yaml` and its copy in `fuzz/seeds/fuzz_sheet/`: "They have three sources."

Rules: `docs/rules/sheet.md` and `docs/rules/safety.md`, the lines with the mark D231.

## D232. Plain words are an answer at the tests question

Date: 1 January 2027.

After a no, the planner puts the words into the plan, and the attacker examines it. After a yes, the build starts, and no attacker sees the words. The person found this hard to remember.

The permission of the person: a chat asked on 1 January 2027: "Do you allow the chat to send a yes at the tests question when you only ask for a small addition, without saying "yes" yourself?" The person answered: "Yes".

The two solutions for the chat:

- A rule in `SKILL.md`, with the two starts that the factory knows today. We use this one.
- A new option of `codeumbrella answer`. We rejected it. The factory knows the start of a chat today, so new code gives nothing.

The two solutions for Hollis:

- A new field `picked` in the proposal, which the code checks. We use this one. The card shows the cause, and the code refuses such a yes at a merge.
- Only a new text for the AI. We rejected it.

The decisions:

- This is for `look_at_tests` only. At `approval`, a clear yes of the person stays necessary.
- A chat picks the answer, and the text does not say that the person gave it. So it gives no permission.
- Data that the plan asks for goes with a no, because no planner reads the text of a yes.
- Words about a permission, a release date or a weaker check are not a small point.

These sentences no longer apply:

- `skills/codeumbrella/SKILL.md`: "A small correction at `look_at_tests` can go with a yes."

Rule: the lines with the mark D232 in `AGENTS.md` and `docs/rules/`.

## D233. recall finds earlier runs and merged changes

Date: 2027-01-01.

A task did work a second time that an earlier task had merged. There were two causes. `muninn search` looks at the chats of one folder, and each run has its own work folder. So the search from the work copy found only the chats of the same run. Also, `recall` did not look at the merged changes in git.

The numbers of the task, from 1 January 2027:

- Of the opened hits, 1106 came from the project folder and 301 from the same run. None came from an earlier run. For 487 hits, the source is not known.
- A test task was a `git push` error that PR 331 repaired. Its two searches found nothing of that run. With `--all-projects`, they gave it at position 2.
- 90 of 92 tasks since 29 December 2026 had a line `Files:`.

The solutions for the hits of earlier runs:

- Used: each text gets two searches. The second has `--all-projects`, and `jq` keeps only the runs of this project.
- Refused: one search with `--scope` for each earlier run. A project has hundreds of runs.
- Refused: only the search with `--all-projects`. The chats of the person then use the positions of the earlier runs.
- Refused: a selection by the label `work`. The work copies of all projects have that label.

The solutions for the merged changes:

- Used: one `git log` for each file. Each file has its own limit, and an error of one file keeps the others.
- Refused: one `git log` for all files. A file with many changes hides the other files.

The limits:

- The second search keeps one hit for each earlier run. Six searches then gave 14 different runs, not 9.
- A page of the second search used 0.9 to 4 seconds. The maximum is 16 texts x 3 pages.
- The selection uses only the folder of a chat. A chat of this project can contain text of a different project.

The planner can stop a task when the code has its work. Its summary starts with `Merged before:`.

These sentences of D105 no longer apply:

- "`recall` searches from the project folder and from the work copy. The project folder gives the chats of the person. The work copy gives the chats of earlier workers."
- "Each work copy has the name `work`. So a hit from the work copy can come from a different project."

Rule: `docs/rules/sheet.md` and `docs/rules/safety.md`, the lines with the mark D233.

## D234. The person gets the PR question in more conditions

Date: 1 January 2027.

The causes:

- The check of the changed paths read only fixed names. A link in `.claude` or a page that `AGENTS.md` names had only the line of a checker.
- A git setting of the clean copy, `diff.ignoreSubmodules`, can hide a submodule. `.gitmodules` hides none, because the copy has no checkout.
- `docs/rules/safety.md` named only the yes of the person for the counts.
- The proofs for the PR question did not read a line `not checked:`.
- The texts of Hollis said that each task stops for the two questions.
- Hollis could show a line `No tests question.` as the text of a subsequent answer.

The different solutions:

- Follow each chain of links. We rejected it. A link to a second link gives the question, and that is safe.
- Compare the full path of a named page. We compare only the file name, because that needs much less code.
- A longer fixed list of pages in the code. We rejected it, because each new page makes it incorrect.
- Each `.md` file is a protected path. We rejected it, because then each change of a document gives the question.
- Only a protected submodule gives the question. We rejected it, because the change does not show the files of a submodule.
- A bad result of `ste_check` for a text that it did not check. We rejected it. Then a computer with no words checker can make no PR.
- Read the files of the clean copy. We rejected it, because that copy has no checkout.
- Compare the times of the log and the events in Hollis. We rejected it, because two events can have the same second.

The decisions:

- The links at each guarded path count, not only the links in `.claude`.
- `CHANGELOG.md` and `docs/decisions.md` at the project root are free, because almost each task changes them.
- Only the last result of `ste_check` counts. A sheet can have no such step, so no result is no cause for a question.

The known limits, where only the line of the safety checker asks:

- No rules file names the page, also if a different named page does.
- The page has a name that does not end in `.md`.
- The rules file writes the name with a code, such as `%20`.
- A rules file names only a folder or a pattern, such as `docs/guides/`.
- A rules file is a link and only the text of its target names the page.
- The folder `docs` is a link.
- The change is in `src/`, `tests/`, `scripts/` or `skills/`, and no other condition applies.

Rule: the lines with the mark D234 in `docs/rules/` and `README.md`.

## D235. recall makes all searches before it opens a hit

Date: 1 January 2027.

The causes:

- The hits of the first searches filled `recall.txt`. Then the searches for the files of the task did not run.
- A kept hit of an earlier run did not show which run it is from.

The count:

- 103 earlier runs made a search. In 60 of them, `recall.txt` came to its limit of 200000 bytes.
- In 52 of these 60 runs, one or more files of the task got no search.
- The 1596 full answers of `muninn search` each had fewer than 7000 bytes. So the opened hits fill the file, not the searches.

The compared solutions:

- Used: make all searches first. Then open the first hit of each search before a second hit.
- Refused: a part of the limit for each type of search. The first error texts can then use the part of the last one.
- Refused: a part of the limit for each text. With 16 texts, one answer and one hit fill a part.
- Refused: one opened hit for each search. With 16 texts, the hits stay above the limit.
- Refused: a larger limit. The count gives no cause for it.

The date of a run comes from the Unix seconds in its run id, in UTC. We rejected the time of the chat, because a run can work for more than one day.

One try with the task of run-1798825845-4373 and the store of this computer:

- The trial of the task, with the step of before: 18 searches, 30 opened hits and 69 seconds.
- The new step: 27 searches and 27 opened hits, in two runs. The runs took 253 and 63 seconds.
- The step of before, on the same day: 22 searches, 30 opened hits and 82 seconds.
- We did not find the cause of the 253 seconds. In the second run, the searches took 54 seconds and the hits 9 seconds.

Known limits:

- A task with many texts opens fewer hits for its first line than before.
- The last texts of a large task can have no opened hit. Its line shows the run id and the date.
- More searches can make the step slower.

Rule: `docs/rules/sheet.md`, the lines with the mark D235.

## D236. Each plan gets a full team: a checker and a new attacker

Date: 1 January 2027.

Each attack after the first one gets the result of the correction, and its rules tell it to check the earlier problems. So after a good first attack, no worker looked at the corrected plan as a new one. No worker checked a claim of an attacker.

The permission of the person, on 1 January 2027: "it needs to be in the factory just like the team". The person also wants experts that use the methods and tools of their field, and numbers that the factory shows itself.

The data of the runs since 31 December 2026, counted by hand, so the numbers are not exact:

- A helper from the chat, not from the factory, examined each plan again, with no knowledge of the attacks. In 20 of its 52 answers with a point about the plan, 5 had an important new fault. 9 had a small new one. So approximately 18% of 72 tests questions had an important new fault.
- Of 60 problems in the second or a subsequent attack, 38 were in the plan at the first attack. 18 came from a correction.
- No incorrect problem of an attacker was found. This proof is weak, because nobody checked each claim.
- All attacks of a plan use 12 minutes of a run of 104 minutes in the middle.

The team has this sequence: the attackers, the checker, the correction of the planner, and then the new attacker.

The time, as an estimate, because no check ran:

- One check or new look takes approximately the 4 to 5 minutes of one attack.
- In the last 15 runs with attacks, a run had 3 groups of attacks in the middle, new plans included.
- So the full team adds approximately 15 to 22 minutes to a usual run. A bad new look adds 8 to 10 more.

The solutions and their causes:

- The sheet alone is not sufficient, so `src/engine.rs` changes. The automatic yes read only the last attack, so a new last attack made four things weaker.
- Solution A adds steps, and the supervisor reads all attacks of one plan. We use this one.
- Solution B makes `attack_plan_4` come after each good attack. We rejected it, because that step gets the earlier result.
- The step `before_fresh_attack` hides the result with a fixed text. A new sheet line is the second solution. We rejected it, because an earlier command refuses an unknown line.
- The checker runs after each of the first three attacks. A check only after a problem skips 3 of 15 good attacks, and needs a fixed line of each attacker.
- The checker is a new role, `verifier`. A rule for the role `attacker` is the second solution. The supervisor counts each step of that role as an attack.
- After the correction of the new look comes one narrow attack, `attack_plan_5`. A second full team costs approximately 15 minutes and has no end.
- The two numbers show as one line `About the task:` at the tests question. A new command or a new line of `status` is larger.
- The stronger walls apply to a sheet with a checker or with one more attack after a good attack. Thus a sheet from before works as today.

Known limits:

- After a bad `attack_plan_4`, the run goes to the tests question with no new look. The person sees the bad result.
- A run that is after the attacks gets no automatic yes with the new sheet. So install and use `codeumbrella init --update` only with no active run.

The measure: after 30 runs with the new steps, the person sees two numbers and tells if each step stays.

- The count of important faults that `fresh_attack` found.
- The count of problems that the checker called not correct or changed in weight.

The file `.codeumbrella/plan-team.decided` ends the line with the numbers.

These sentences no longer apply:

- "There are 4 attacks at the maximum for each plan" in `ARCHITECTURE.md` and `docs/rules/safety.md`.
- "For a faster run, you can remove the four attacks, their parts and the three correction steps" in `ARCHITECTURE.md`.
- "A good and a bad result go to `ste_check_plan`" about `attack_plan_4` in `docs/rules/sheet.md`.

Rule: the lines with the mark D236 in `AGENTS.md` and `docs/rules/`.

## D237. After each merge, the factory updates the local default branch

Date: 2027-01-01.

The permission of the person, on 1 January 2027, at `look_at_tests`: "I permit the factory to update the local master in the project folder after each merge, and it must leave the folder alone with unsaved work or on a different branch."

The cause: the local default branch did not have the last merge. So a run started from code of before that merge.

The data of 207 runs. Before the automatic start, 11 of 203 runs started from code with no new merge. After it, 3 of 4 did, each with a merge from some seconds before. The run run-1798827752-0419 had to repair code that its copy did not have. It stopped at `plan` after 17 minutes, and its stop held all automatic starts.

The position of the update:

- Selected: a second command in `&wait_run`, directly after the record of the merge. `copy` then uses no network.
- Rejected: `copy` gets the newest code from `origin`. GitHub is then necessary at each start, and a server with no answer stops the queue.

The line in the note:

- Selected: the command writes the file `done-note` of the run folder. The supervisor then knows no step name.
- Rejected: the supervisor reads the result of `wait_for_merge`, or looks for a mark in each result. Text of a worker could get into the note.

The time limit:

- Selected: the step stops the full `git fetch` after 120 seconds. This is the same for HTTPS and SSH.
- Rejected: `http.lowSpeedLimit`, which has no effect on SSH, and `GIT_SSH_COMMAND`, which replaces the SSH settings of the person.

The corrections of the task:

- Each change that `git status` shows is unsaved work, also in a file that the merge does not change. The permission is not for such a folder.
- A task of a goal with the block `conductor` adds no line `Needs:` and updates nothing.
- `--no-squash`, and new values for `branch.<name>.mergeOptions` and `pull.twohead`, keep the settings from a different merge.
- `--refmap=` keeps a second `remote.origin.fetch` line from moving a local branch.
- The command looks for the merge commit in `HEAD` at its end.

Tries in throwaway repositories: a clean folder got the merge. These conditions changed nothing:

- An open change in a merged file.
- A new or ignored file at the position of a merged file.
- A different branch, a local commit, a lock of git or a dead address.

The change in D149: the factory also writes lines `Needs:`. A `git pull` is necessary only after an update that was not possible.

The change in D210: `copy` uses no network, as before. The local default branch is newer at the start of a task.

Known limits:

- One unsaved file stops each update. A task with no line `Needs:` can then start from code without the merge.
- The person can change a file between the second look and the merge. Git then refuses the merge if it changes the same file.
- A filter of the person, for example Git LFS, runs in the merge. It can use the network, and the limit of 120 seconds is not for it.
- After a kill during `git merge`, the file `.git/index.lock` can stay. The next update then gives the line.
- After a kill in `git merge`, files of the merge can stay in the project folder. Each subsequent update then sees unsaved work and gives the line.
- Two runs that end at the same time have no lock for the update. The second one can give the line.
- A merge that did not come from the factory comes in with the next merge of the factory.
- A newer git can also have hooks in its settings. `core.hooksPath` possibly does not turn them off.
- A run can stop after `wait_for_merge`. The note then has the line from before a `git pull` of the person.
- A shell with no process group, such as `dash` with no terminal, ends only `git fetch` at the limit. A command that it started can stay.

Rules: `docs/rules/safety.md`, `docs/rules/merge.md` and `docs/rules/sheet.md`, the lines with the mark D237.

## D238. The line about the plan team tells claimed and incorrect faults apart

Date: 2 January 2027.

The first number of the line had each `serious` fault that `fresh_attack` claimed. A fault that the checker found not correct was in it too. So the person can keep a step because of an incorrect number.

The line gives the claimed faults and the runs with a `fresh_attack` line. It gives the claimed faults that are not correct, and the total that the checks examined.

The three solutions for the count of incorrect `serious` faults:

- Used: `check_fresh_attack` writes one more count at the end of its line `Attack check:`. Its checker knows the weight and the result of each fault.
- Rejected: the line uses the count `not correct` of that check. That count has small points too.
- Rejected: the line compares the texts of the attacker and the checker. Their texts have no fixed layout.

Known limits:

- A run can stop between `fresh_attack` and its check. Its faults then count only as claimed.
- The checker can write its line without the new end. Its incorrect faults then do not count, and no text tells this.
- The checker can make a `serious` fault small. That fault stays in the claimed number, and `changed weight` counts it.

These sentences no longer apply:

- "The measure: after 30 runs with the new steps, the person sees two numbers" and its two points in D236.
- "The two numbers show as one line `About the task:` at the tests question" in D236, about the count of the numbers.
- "Such a small point does not make the result bad. It counts only in `changed weight`, if its weight changes" in `roles/verifier.md`.

Rule: the lines with the mark D238 in `docs/rules/sheet.md`.

## D239. The person sees more of the fresh look and of the checker

Date: 2 January 2027.

The causes:

- The tests question does not show `fresh_attack` after its correction. The checks `check_safety`, `check_review` and `check_use` each noted this.
- `check_security` noted that a line `For the person:` of the role `verifier` holds no automatic yes.
- `check_security` noted that a second line of a summary can imitate the line `About the task:` of the factory.

The compared solutions:

- The step shows the last `fresh_attack` of the plan. A show only after `attack_plan_5` loses it after a second start of `attack_plan_4` in a goal. A copy by the planner or the attacker can be forgotten.
- One look at the full run log in `judge_team` holds the four answers. A look only at the last text of each checker misses a line from before a correction.
- `skip_if` reads only the result of `check_attack` of the new plan. A look at the full log brings the question for each subsequent correction of a paper test.
- Hollis and the chat look at the four checks of an attack. Steps such as `check_review` and `check_safety` also have a name that starts with `check_`. At the tests question, their lines are about the code of an earlier try. The chat shows the lines itself, because the status text can cut a cause.
- A worker line gets its step name. To remove it hides text from the person, and a mark does not tell who wrote it.

Known limits:

- A control code after other words can move the text on the screen, for example `a text\rAbout the task:`.
- The accepted proof of the builder comes before the result of the attack, and it gets no name.
- A run that is after the attacks gets no automatic yes with the new sheet. So run `codeumbrella init --update` only with no active run.

These sentences no longer apply:

- "The step uses only lines after that attack and after the last planner step." in `docs/rules/sheet.md`.

Rule: the lines with the mark D239 in `docs/rules/`.

## D240. Hollis finds each line for the person that the supervisor finds, and more

Date: 2 January 2027.

The cause: `check_safety`, `check_review` and `check_security` each noted that Hollis finds fewer lines than the supervisor. For example, `for the person: x` and a line with no colon did not stop an `order` of Hollis.

The compared solutions:

- Hollis uses the same pattern as the supervisor, and it keeps its own shapes of before. No hold gets weaker.
- A new command of the supervisor can give the lines to Hollis. The plan rejected this, because it adds a new part for one pattern.

Known and accepted limits:

- In a line `About the task:`, a hidden mark or look-alike letter prevents the step name (0 of 292 runs).
- Hollis shows only a list directly below a line `For the person`, and no other text there.

Rule: the lines with the mark D240 in `docs/rules/`.
