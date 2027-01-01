# Monitoring

This folder holds a local monitoring stack for the factory. Prometheus keeps the metrics. Grafana shows them in one dashboard. The two run in Docker on this computer.

A run from before version 0.1.24 has no total.

## The files

- `docker-compose.yml` starts Prometheus and Grafana. Each published address is `127.0.0.1`.
- `prometheus.yml` tells Prometheus to read the metrics exporter each 15 seconds.
- `grafana/provisioning/` gives Grafana its two datasources and its dashboard folder.
- `grafana/dashboards/codeumbrella.json` is the dashboard. It has eight rows.
- `codeumbrella.metrics-exporter.plist` starts `scripts/metrics-exporter` and keeps it on.
- `codeumbrella.monitoring.plist` starts the stack and keeps it on.
- `hollis/` is Hollis, a page that shows the tasks of all projects and answers your questions. `codeumbrella.hollis.plist` keeps it on.

## 1. Make the password file

Do this step before the first start. Grafana reads its admin password from `~/.config/codeumbrella/grafana-password`. This file is not in the repository, so git cannot see it.

```sh
mkdir -p ~/.config/codeumbrella
touch ~/.config/codeumbrella/grafana-password
chmod 600 ~/.config/codeumbrella/grafana-password
```

Then write a strong password into the file with an editor. Give this password to nobody.

## 2. Get the images

```sh
cd monitoring
docker compose pull
```

## 3. Start the stack with launchd

The launchd files are the one start method.

1. Copy the two `.plist` files of this folder to `~/Library/LaunchAgents/`.
2. In each copy, replace `{home}` with the full path of your home folder.
3. In each copy, replace `{project}` with the full path of this repository.
4. In the exporter file, replace `{hide_text}` with the folder name of a project with hidden task text.
5. For each other hidden project, add one more pair of `--hide-text` and a folder name.
6. If you hide no project, remove the pair.
7. Give each file to `launchctl`:

```sh
launchctl load ~/Library/LaunchAgents/codeumbrella.metrics-exporter.plist
launchctl load ~/Library/LaunchAgents/codeumbrella.monitoring.plist
```

Each file has `KeepAlive`, so launchd starts its command again after a stop. The errors go into `~/Library/Logs/`.

Then open `http://127.0.0.1:3000`, and log in as `admin` with your password.

## 4. Check the stack

Grafana must refuse the default password. This command must give the status 401:

```sh
curl -u admin:admin http://127.0.0.1:3000/api/user
```

Add `-i` to the command to see the status line.

Check the signature of the Grafana plugin `frser-sqlite-datasource`:

1. In Grafana, open Administration, then Plugins and data, then Plugins.
2. Open the plugin SQLite.
3. The page must show a signature, for example `Community`.

The compose file does not let Grafana load a plugin with no signature. So an unsigned plugin does not start. The Grafana log then tells this:

```sh
docker compose logs grafana | grep -i signature
```

## Hollis

Hollis shows the tasks of all projects as holograms. It tells you the news aloud, and it answers your questions.

It also controls the factory on your word: it starts, stops and answers tasks.

On a Mac, `./install.sh` can set up Hollis and the charts for you. It does this in a terminal window of 60 columns and 24 lines or more.

- It puts its questions to you before all work. The default answer is no, and it keeps a no.
- A yes to Hollis also starts the history: the metrics exporter, with launchd. The history keeps the numbers and task texts of all runs.
- A yes to the charts starts Prometheus and Grafana. This needs Docker. You make the password file of step 1. With no file, the script tells you, and you then run `monitoring/hollis/switch charts`.
- It does not change a launchd file that is there. A part that is on gets no question.
- With a pipe, `NO_COLOR`, `TERM=dumb`, `CI` or a small window, you get no question. A part that you said yes to before can then start.

The history reads which projects hide their task text from `metrics.db` and from the Hollis launchd file. A new computer has none of the two. Then the history keeps the task text of each project. To hide one, see "Hidden task text".

You can also use these commands:

- `monitoring/hollis/switch history` starts the history.
- `monitoring/hollis/switch charts` starts the charts.

- `monitoring/hollis/switch on` copies Hollis into `~/.local/share/codeumbrella/hollis/app`, starts it, and starts it at each login. It also gets the ears and the voice, about 1.5 GB. You can use Hollis without them. You then type to it, and the voice of the computer speaks.
- To open Hollis, go to `http://127.0.0.1:8851` in your usual browser. Make a bookmark of this address. After each start of Hollis, click `Open Hollis` on the page one time. No terminal is necessary. On your first visit, Hollis offers a tour. The question mark starts the tour again.
- To wake Hollis with your voice, click `Wake me with your voice` on his first screen and allow the microphone. Then say `Wake up, Hollis`. After his greeting, he listens for your answer. The words also open Hollis after he starts again. Then he greets you, and he listens after you click the microphone. To have this on in each browser from the start, make the empty file `~/.local/share/codeumbrella/hollis/wake-word`. It uses the ears, so `switch on` must get them first.
- To use Hollis on your phone, install Tailscale on the two devices, and sign in with the same account. Then click the button with the phone, near the question mark. It shows an address and a code. Open the address on the phone, and type the code one time. The address works only while the computer and Hollis are on.
- To have Hollis as an app on an iPhone, open the address in Safari. Tap `…`, `Share`, `More` and then `Add to Home Screen`. An earlier iPhone has the Share button at the bottom. The app has no bars of Safari. The first time, tap `Open with Face ID`, or use a new code. Only one of the two is in at a time, so use the app and not Safari.
- To get messages on the iPhone, open the app from the Home Screen. Tap the button with the phone, and tap `Send me messages`. Then tap `Send a test`. A message comes when a question waits for you or a task stops. A tap on it opens Hollis, and you answer there.
- A message goes through Apple, because an iPhone accepts it from no other sender. Apple sees that a message came and when, and the address of the phone. It gets no text and no name of a task. The phone gets the words from your computer, through Tailscale. A pause stops the messages. `Remove this phone` also removes the address.
- With an `order`, a message for a question comes when Hollis leaves it to you, or after 30 minutes.
- With two open pages of Hollis, only the page that you touched last hears you and speaks.
- After the code, the phone shows `Set up Face ID`. Do this at home. Then you can click `Pause the phone` on the computer. `Turn on with Face ID` on the phone ends the pause, also when you are away. The phone also accepts its passcode. If the browser of the phone erases its keys, `Open with Face ID` lets you in with no new code.
- A pause stops only the phone. Your tasks and an `order` go on. With no Face ID, there is no pause.
- The same button has `Remove this phone`. Use it immediately if the phone goes away. Then only a new code from the computer lets a phone in. A person with your open phone can do there all that you can do.
- Face ID cannot help if the computer is off or sleeps, or if nobody logged in after a restart. A new name of the computer in Tailscale also ends it: remove the phone, and use a new code. The Face ID key can also go to your other devices with the same Apple account.
- `monitoring/hollis/switch off` stops Hollis and removes the copy. Its data and its voice stay.

The next `./install.sh` also updates a Hollis that is on. If the new version does not start, the version from before starts again.

To try Hollis one time only, run `python3 monitoring/hollis/server.py`. Then go to `http://127.0.0.1:8851` and click `Open Hollis`.

The first screen: each stream of light is one task. By default, it stops at the ball for your two questions. The block `ask_person` can let machine checks answer them. The stream goes into the history after the merge. The buttons of a question are below the ball. Click on a stream or on its name to open the task.

Stopped tasks stay on this screen for 24 hours after they stop, with no maximum count. Active tasks get the streams first. The newest stopped tasks get the free streams, three at the maximum. The others are in a small list, and a click on a row opens the task.

Merged tasks stay for 24 hours after their start at the maximum. They can go away sooner, when newer tasks use their positions. The memory of Hollis keeps each task.

The ball shows the factory. The ring with the marks has one mark for each run, and the newest one is in front. The height of a mark is the cost. A mark that is dim and broken is a stopped run, and a space is a new day. The panels show the sound of Hollis, the costs, the steps of a task at work, and how far each task is.

The other views have the same light. In a task, the steps are one stream around the ball. In a goal, streams connect the tasks. In the memory, each light is one task. White is work at this moment, orange waits for you, pink is a problem, and green is merged.

The files: click the button with the folder, or say "Show the files". You see the folders and files of each project, and you can only look.

A goal: click on it in the list of tasks. Its tasks go in their sequence into the ball. A complete task has the colour of its project, and green after the merge of the goal. The orange box tells what you must do. Click on a task to see its text.

- `Files` on a task or a step opens the plan of that task.
- The search looks at the names of files and tasks in one project. It does not look in `.git`, `target`, `node_modules`, `worktrees`, `work` and `clean`.
- A file such as `.env` or `server.pem` stays closed. It can hold a key or a password. `recall.txt` stays closed too, because it can hold text of a different project.
- In other files, a key or a password that Hollis knows shows as `(a secret)`. It is possible that a password in an unusual layout shows.
- Hollis follows no link. A project with hidden text and the folder `.git` do not show.
- A long file shows only its first 300,000 characters. A file that is no text does not show.
- The text does not go to the AI.

Files that you give to Hollis:

- Drop them on the page, paste them, or click `+`. On the phone, `+` opens Photos, the camera or Files. Five files can go with one question.
- Hollis can look at pictures, videos, PDF, Word, Excel, PowerPoint and text. For a different type, the card tells that Hollis cannot open it.
- The page makes smaller pictures from your pictures. They do not have the location of the photo.
- A video stays in your browser. Hollis gets 12 pictures from it at the most. The ears on your computer write its words, for a video of 10 minutes or less. They know only English.
- Nothing goes to Claude before you send. Hollis keeps no file on the disk. In Chrome, the Mac changes an iPhone photo into a JPEG. It removes the two files immediately.
- A file can have words that try to give Hollis a command. Thus a second AI with no tools looks at your files, and each card in that talk needs the button.
- Your next questions go to the same talk. Click `Forget the files` to end it. It also ends after 15 minutes with no use.
- A file with the name of a key file stays closed. In a text, a key or a password that Hollis knows shows as `(a secret)`. A picture and a PDF go out as they are.

The numbers: Hollis reads each question of the dashboard file of Grafana, and gets the same answers from `metrics.db`. Thus a new chart in Grafana also comes to Hollis. Grafana does not have to run. The metrics exporter must run. One number is different. `Questions for you now` does not include a question that a chat answers.

The queue panel tells if the factory starts the next task itself (the line `auto_start` of the sheet), and what holds these starts. Hollis reads this from `codeumbrella queue`.

A new task in the queue gets a name that starts with the time in UTC. It goes last. Say "first" for a task that must go first, or "last". The card shows its position. A chat or you can also add a task with `python3 -B monitoring/hollis/queue_names.py add <project> '<short name>' < task.txt`. The option `--first` puts it first.

How Hollis acts:

- With the line `auto_start` in the sheet, your voice is not sufficient for a new task in the queue. Its card has a button, because the factory can start the task itself.
- The AI of Hollis can only read in `.codeumbrella`, apart from `lessons.md`. `guard.py` refuses a change there, and it refuses the commands that start, stop or clean a run.
- Say or type what you want, for example `Say yes to the tests of the search box`. Hollis shows a card with the words that it heard and what it will do. Nothing starts before you say `do it` or press the button.
- A merge, a new task and an `order` need the press.
- At the tests question, you can say what must change with no yes or no. A small new point goes with a yes, and a correction goes with a no. The card shows the picked answer and the cause. At a merge, only a clear yes of you is a yes.
- For an answer that names you, Hollis writes your press into `pressed.jsonl` in the run folder. The factory accepts that record as the proof of your words. The record counts only for the question on the card. After you install a new version of the factory, start Hollis again. If Hollis cannot write it, Hollis sends nothing and tells you the cause.
- Say `Clean the search box` to remove the work files of one task that is complete or stopped. A stopped task cannot go on after that, unless the factory recorded the merge of its PR before it stopped. Then it can do its last steps. Its record stays.
- Say `Start a goal` and tell the goal. The card shows its text, because a goal becomes a group of tasks and can use a lot of money.
- Say `Turn the automatic start off`, or `on`. Off makes the file `.codeumbrella/auto-start.off`. On removes it and starts the next task if a position is free. These three cards need the press too.
- An `order` lets Hollis work while you are not there, for example `Keep the search box going until 07:00`. Hollis then answers the two questions of the tasks that you name. It says no with its corrections if a test is weak. It merges only with good checks, on GitHub or on this computer. If it is not sure, the question waits for you. It also waits if a checker wrote a line `For the person:`. It answers no question in a run of a goal.
- The box of the `order` shows each answer and has the button `End it`.
- An `order` does not touch the tasks of a different chat. Put their run ids into `~/.local/share/codeumbrella/hollis/others.txt`, one on each line. A time can come after a run id. A line can also be the path of a file with run ids.

The mark of a chat:

- A line of `others.txt` with a run id and a UTC time is a mark, for example `run-1798811559-3975 2027-01-01T14:00:00Z`. It tells that a chat answers the questions of that run.
- A line with no time, a bad time or a time after this moment is no mark. So is a line with other words, or a line in a file that `others.txt` names.
- Hollis finds the file in `$XDG_DATA_HOME/codeumbrella/hollis/`, or in `~/.local/share/codeumbrella/hollis/`. The Hollis that starts with the computer reads only the second folder.
- Hollis shows `A chat answers this` for such a question. It gives no large card, no voice and no signal to the phone. A task of a goal stays with you.
- The panel of the question has the buttons `Yes` and `No`, so you can answer at each time.
- After 60 minutes with no answer, the usual card comes back. The 60 minutes start at the question, or at the mark if the mark came after it. Only the earliest mark of a run counts.
- The mark is no answer. It starts and merges nothing.

What goes where:

- With the wake words on, the first screen listens while you can see it. It stops when you change the tab, start Hollis or click `Stop listening`. The sound opens the page and does nothing more, because a sound does not show who speaks. A different person in the room can thus open the page. After a start by voice, Hollis has no tools and each card needs the button, until you touch the page. He also opens no file, no earlier chat and no web page.
- Your voice stays on this computer. Whisper changes it into words here, and Kokoro speaks the answers here.
- Your words and the records of the tasks go to Claude, with your account. Hollis uses the model Opus for the answers and Haiku for the plain words. This uses your Claude limit. `--model sonnet` changes the model of the answers.
- The Claude that speaks with you has the tools and the permissions of your own Claude Code. It also reads texts of workers and web pages. A bad text can make it use a tool, and only your permission mode and your hooks can stop that.
- When one of them stops a tool, a window opens. A second AI tells what the command does, step by step, and if you can go back after it. Nothing runs before you push the button. After 2 minutes, the answer is no.
- Only your own words can make a card. The Claude that answers for you in an `order` has no tools.
- Only this computer can open the page, and only a browser with the key gets data. A worker or a different website gets none.
- A project that hides its task text in the exporter is hidden here too. `--hide-text <name>` hides one more project. With no `metrics.db`, only this option hides a project.
- Hollis uses no AI while no page is open. After 15 minutes with no use, it gives its memory back.

To change the page, edit `hollis/src/`. Then run `npm ci && npm run build` in `monitoring/hollis`. A test fails if `hollis.html` is older than its sources.

`python3 -B monitoring/hollis/check_records.py` compares the records of all your runs with what Hollis shows. It prints one line for each fault, with no text of a task. A step that is not on the page has its reason in that file.

`node monitoring/hollis/check_clicks.mjs` is the click robot. It opens Hollis with an invented factory in a hidden Chrome, on the sizes of a Mac and a phone. It clicks for 45 seconds and prints each fault, for example a click that does nothing or a text on a different text. It opens no task of yours.

`--seconds` sets the time. `--seed` does the clicks of an earlier run again. `--out` keeps a picture of each fault. `--look` makes one picture of each view.

`monitoring/codeumbrella.hollis-checks.plist` is the timer that starts these two checks each night at 04:00. No command installs it. Its first lines tell the two words that you replace. It waits until no test of the factory runs.

Each new fault becomes one task in the queue of the project, and it starts no run. Its name starts with the time in UTC, then `hollis-` and the words of the fault. It goes after each task that waits. The same fault gives no second task. The names of the known faults are in `~/.local/share/codeumbrella/hollis/known-faults.json`. To get a task for a fault again, remove its line there.

## Waits for the computer

A run waits while the computer is too busy, or while a different run tests. The row `Waits and stops` of the dashboard shows these waits:

- The panel `Load of the computer` shows the metric `codeumbrella_load`. It is the load of the last minute.
- The table `Time that each run waited for the computer` has one row for each run and cause. `pause_seconds` is the time of the waits. `at_maximum` counts the waits that ended at the maximum.

The metric `codeumbrella_runs_paused` counts the Running runs of each project that wait. The table `pauses` of `metrics.db` has one row for each wait. The table `waits` has only the questions for you.

## The row `Computer`

This row shows what the computer did during each step. The exporter writes one sample each minute.

- `Memory of the computer` shows the memory in use, the total memory and the swap in use. The memory in use is the number of the app `Activity Monitor`.
- `Processor use of each task` shows one line for each task at work. The value 2.0 is two full processor cores. The line `all of the computer` comes from the kernel. The line `no known task` is the use that no task line has. The page Hollis shows no line for all of the computer.
- `Each step and the computer` shows the newest steps next to the numbers of the computer. `own_cores` is the task of the step, and `other_cores` is all other tasks. `unknown_cores` is the use of no known task. `busiest_task` used the most. `tests_at_work` counts the test runs of all projects during the step.
- `Time of each test run` shows the 500 newest marked test commands of workers. A command in the background gives no row. Each run of the local checks gives a row too, with no wait for the test position. `other_tests` counts the test runs at work at the same time.
- `Compare days` shows one line for each day in UTC. It counts only test runs of 60 seconds or more. Its column `unknown_cores` is the use of no known task.

The exporter counts the processor time of each command of a task, also after that command ended. A task with no number in a sample counts as 0 in an average. Its use is then in `no known task`.

To find the cause of a slow step:

1. Find the step in `Each step and the computer`.
2. Compare `computer_cores` with the number of cores of the computer. Then compare `own_cores` with `other_cores` and `unknown_cores`.
3. Compare `memory_used` with the total memory, and look at the swap in the memory chart.
4. Look at `tests_at_work` and at `busiest_task`.
5. Compare the step with the same step on a different day.

These numbers give strong evidence of a cause, but not proof. They have these limits:

- Codex gives no times of its test runs.
- The tests that a chat starts give no row. So the count of the other tests is too low.
- The first sample after a start of the exporter can have no processor numbers.
- If a command ignores `SIGCHLD`, macOS adds the time of its ended child two times. That number is too high.
- After a sleep of the computer, the time of a step can be incorrect here.
- The two charts show only the last 24 hours.

The exporter cannot get some processor times with no right of an administrator. All this time is in `no known task`:

- a command that lives longer than its parent, for example a loop that a test did not stop
- an ended command, if its parent did not wait for its result
- a live command of a different user, until it ends
- work that a system service or Docker does for a task
- the first time of a command that starts while the exporter takes a sample, until the next sample
- the last seconds of a task, after its last sample. For a task of a goal, these seconds count for the goal.

## Repairs after a merge

A repair is a follow-up task that the factory made after the merge of a run. It counts when a new run starts with it. The name of such a task has the id of the merged run between `.` and `.txt`. The row `Quality` of the dashboard shows the repairs:

- The panel `Repairs after a merge` shows the number of repairs.
- The table `Repairs of each merged run` has one row for each merged run with a repair.

The number of repairs is a minimum. These tasks do not count:

- A task that a person writes by hand, because it has no link to a merged run.
- A follow-up task that a person or a chat puts into a different task.
- A follow-up task that waits in the queue. It counts after its start.
- A task of the command `add`, and a goal task.
- The task with the other parts of a new plan (`other-parts`). The plan contains this work.

A task with two or more runs is one repair. But a follow-up task can go back to the queue after its run stopped. If a chat then gives it a new name, its next start counts as a second repair.

## Messages about a question

The metrics exporter sends a message on this computer when a question waits for your answer for 1 hour. The message names the project, the run and the step. Each question gives one message. The option `--no-notify` of the exporter stops it. A subsequent start without this option sends the message.

The exporter does not know the mark of a chat. Its hour starts at the question. With a late mark, Hollis can show `A chat answers this` when the message comes.

## Hidden task text

- `--hide-text <name>` hides the task text of the project with that folder name.
- Each start of the exporter must have the same `--hide-text` options. This includes a start with `--once`.
- A start without `--hide-text` writes the task text of that project into the database again.
- `--hide-text` also hides `summary`, `cause`, `proof` and `line`, but only in the panels. The database keeps these four fields.

## Prometheus on the host

Prometheus reads the exporter at `host.docker.internal:9477`. This name works on Docker Desktop and OrbStack. The exporter stays on `127.0.0.1`, so the network cannot reach it.

If Prometheus cannot read the exporter on your computer, run Prometheus on the host:

1. Install Prometheus, for example with `brew install prometheus`.
2. Copy `prometheus.yml`, and change the target to `127.0.0.1:9477`.
3. Start Prometheus with that file and `--web.listen-address=127.0.0.1:9090`.
4. Remove the service `prometheus` from `docker-compose.yml`.
5. Change the Prometheus URL in `grafana/provisioning/datasources/datasources.yml` to `http://host.docker.internal:9090`.
6. If Grafana cannot read this URL, run Grafana on the host too. Then use `http://127.0.0.1:9090`.

## The data of the stack

Each volume is read-only. So Prometheus and Grafana keep their data in their containers. A restart keeps that data. `docker compose down` removes the data of Prometheus and Grafana. Prometheus keeps its data for 30 days.

The samples of the computer and of each task also stay for 30 days in `metrics.db`. The test runs stay there with no time limit.

The exporter writes its data into the work file `metrics.db.work`, next to `metrics.db`. Grafana does not read the work file. After each pass, the exporter makes a complete copy of the work file. It gives the current `metrics.db` the second name `metrics.db.prev`. Then it puts the copy in the position of `metrics.db` with one rename. The lock file `metrics.db.lock` keeps two exporters apart for each `pass` and its copy.

The cause is Grafana in a Docker container. It can read the file in the middle of a write. A file lock of the computer does not stop that reader. Also, a container on Docker Desktop does not see the new size of a file that stays open. The second name lets a reader open the file of the pass before until the next rename.

## Limits

- The panel `Dollars of runs that did not merge` also counts the goals with the status `Listed`, because a goal has no merge.
- The deny rules of the roles name only the default folders `~/.config/codeumbrella` and `~/.local/share/codeumbrella`.
- If you set `XDG_CONFIG_HOME` or `XDG_DATA_HOME`, these rules give no wall for your folders.
- A worker on this computer can connect to `127.0.0.1`. So keep the password file private.
