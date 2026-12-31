# Rules for `roles/`

This file adds to the root `AGENTS.md`.

## The files of a role

- For each role: the rules page `<role>.md`, the Claude settings `<role>.claude.json` and the Codex settings `<role>.codex.txt`.
- In settings, `{project}` is the project folder and `{run}` is the run id. `{home}` is the home folder of the person.

## The language pages in `roles/languages/`

- Each page has 300 lines at the maximum and the parts `## Write the code like this` and `## A break`.
- Only `rust.md` also has the part `## Run the tests`.
- The builder, the reviewer and the simplifier read the pages, and `init` copies them.
- The checker and the attacker read only the part `## Run the tests`.

## `init`

From `roles/`, `init` copies only the files that the list in `src/main.rs` names.
