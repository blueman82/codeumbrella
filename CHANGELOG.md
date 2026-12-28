# Changelog

This file shows the changes of each version that a user can see.
The structure comes from [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
The project does not follow Semantic Versioning.

## Unreleased

### Added

- A queue task can wait for an earlier queue task. The line `Needs: <queue file name>` in its file names that task.
- `codeumbrella queue` shows the cause for each held task in a line `Held:`.

### Changed

- `codeumbrella run --next` starts the first task that is not held. If each task is held, it gives an error.

### What you must do

1. Run `./install.sh`.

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
