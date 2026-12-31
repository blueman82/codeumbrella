# Rules for `monitoring/`

This file adds to the root `AGENTS.md`.

These rules are not for `monitoring/hollis/`.

## The compose file

- Each line below `ports:` in `docker-compose.yml` starts with the address `127.0.0.1`.
- Each volume is read-only.
- Each image and the SQLite plugin have an exact version, not `latest`.
- Grafana has no anonymous access, and it reads the password from a file.
- Grafana sends no reports, and it looks for no updates.
- No service gets more power on the computer, such as `privileged` or the Docker socket.
- Prometheus keeps its admin API and its lifecycle API off.

## The dashboards

- Grafana has two data sources: the SQLite database and Prometheus.
- A Prometheus query uses only a metric that `scripts/metrics-exporter` writes.
- The dashboards show the text of a worker as plain text in a table.
- No panel shows the text of a hidden project.
- The dashboards have the role and the `max_tries` of each step. A change of a step in `graph.example.yaml` thus also changes the dashboard.

`tests/monitoring/dashboards.rs` tests these rules.
