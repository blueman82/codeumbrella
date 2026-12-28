# Monitoring

This folder holds a local monitoring stack for the factory. Prometheus keeps the metrics. Grafana shows them in one dashboard. The two run in Docker on this computer.

## The files

- `docker-compose.yml` starts Prometheus and Grafana. Each published address is `127.0.0.1`.
- `prometheus.yml` tells Prometheus to read the metrics exporter each 15 seconds.
- `grafana/provisioning/` gives Grafana its two datasources and its dashboard folder.
- `grafana/dashboards/codeumbrella.json` is the dashboard. It has seven rows.
- `codeumbrella.metrics-exporter.plist` starts `scripts/metrics-exporter` and keeps it on.
- `codeumbrella.monitoring.plist` starts the stack and keeps it on.
- `jarvis/` is Jarvis, a page that shows the tasks of all projects and answers your questions. `codeumbrella.jarvis.plist` keeps it on.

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

## Jarvis

Jarvis shows the tasks of all projects as holograms. It tells you the news aloud, and it answers your questions.

It also controls the factory on your word: it starts, stops and answers tasks.

On a Mac, `./install.sh` puts one question about Jarvis to you. With no yes, Jarvis stays off. You can also use these commands:

- `monitoring/jarvis/switch on` copies Jarvis into `~/.local/share/codeumbrella/jarvis/app`, starts it, and starts it at each login. It also gets the ears and the voice, about 1.5 GB. You can use Jarvis without them. You then type to it, and the voice of the computer speaks.
- To open Jarvis, go to `http://127.0.0.1:8851` in your usual browser. Make a bookmark of this address. After each start of Jarvis, click `Open Jarvis` on the page one time. No terminal is necessary. On your first visit, Jarvis offers a tour. The question mark starts the tour again.
- `monitoring/jarvis/switch off` stops Jarvis and removes the copy. Its data and its voice stay.

The next `./install.sh` also updates a Jarvis that is on. If the new version does not start, the version from before starts again.

To try Jarvis one time only, run `python3 monitoring/jarvis/server.py`. Then go to `http://127.0.0.1:8851` and click `Open Jarvis`.

How Jarvis acts:

- Say or type what you want, for example `Say yes to the tests of the search box`. Jarvis shows a card with the words that it heard and what it will do. Nothing starts before you say `do it` or press the button.
- A merge, a new task and an `order` need the press.
- An `order` lets Jarvis work while you are not there, for example `Keep the search box going until 07:00`. Jarvis then answers the two questions of the tasks that you name. It says no with its corrections if a test is weak. It merges only with good GitHub checks. If it is not sure, the question waits for you.
- The box of the `order` shows each answer and has the button `End it`.
- An `order` does not touch the tasks of a different chat. Put their run ids into `~/.local/share/codeumbrella/jarvis/others.txt`, one on each line. A line can also be the path of a file with run ids.

What goes where:

- Your voice stays on this computer. Whisper changes it into words here, and Kokoro speaks the answers here.
- Your words and the records of the tasks go to Claude, with your account. Jarvis uses the model Opus for the answers and Haiku for the plain words. This uses your Claude limit. `--model sonnet` changes the model of the answers.
- The Claude that speaks with you has the tools and the permissions of your own Claude Code. It also reads texts of workers and web pages. A bad text can make it use a tool, and only your permission mode and your hooks can stop that.
- When one of them stops a tool, a window opens. A second AI tells what the command does, step by step, and if you can go back after it. Nothing runs before you push the button. After 2 minutes, the answer is no.
- Only your own words can make a card. The Claude that answers for you in an `order` has no tools.
- Only this computer can open the page, and only a browser with the key gets data. A worker or a different website gets none.
- A project that hides its task text in the exporter is hidden here too. `--hide-text <name>` hides one more project. With no `metrics.db`, only this option hides a project.
- Jarvis uses no AI while no page is open. After 15 minutes with no use, it gives its memory back.

To change the page, edit `jarvis/src/`. Then run `npm ci && npm run build` in `monitoring/jarvis`. A test fails if `jarvis.html` is older than its sources.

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

The exporter writes its data into the work file `metrics.db.work`, next to `metrics.db`. Grafana does not read the work file. After each pass, the exporter makes a complete copy of the work file. It gives the current `metrics.db` the second name `metrics.db.prev`. Then it puts the copy in the position of `metrics.db` with one rename. The lock file `metrics.db.lock` keeps two exporters apart for each `pass` and its copy.

The cause is Grafana in a Docker container. It can read the file in the middle of a write. A file lock of the computer does not stop that reader. Also, a container on Docker Desktop does not see the new size of a file that stays open. The second name lets a reader open the file of the pass before until the next rename.

## Limits

- The deny rules of the roles name only the default folders `~/.config/codeumbrella` and `~/.local/share/codeumbrella`.
- If you set `XDG_CONFIG_HOME` or `XDG_DATA_HOME`, these rules give no wall for your folders.
- A worker on this computer can connect to `127.0.0.1`. So keep the password file private.
