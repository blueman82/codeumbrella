# Changelog

This file shows the changes of each version that a user can see.
The structure comes from [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
The project does not follow Semantic Versioning.

## Unreleased

### Added

- A step of the sheet can have the line `history`. Its commands give the number of the try and a text for the worker.
- A worker step can have the line `again_model`. It gives the model for each try after the first one.
- After three tries for the same fault, the run makes one new plan. If the fault stays, the run stops with `Parked:`.
- The planner can divide a task after such a fault. The other demands go into a follow-up task.
- A Claude builder gets the word reports for `.md` files while it works. This is for a sheet with a `ste` line.

### Changed

- A try of a step counts only for a fault that came before. A new fault or a checker with no result uses no try.
- A bad check of `GitHub Actions` goes to `repair` with the end of its log. No question comes before that.
- After a stop with `Parked:`, the chat starts the next task of the queue.

### What you must do

1. Run `./install.sh`.
2. Run `codeumbrella init --update` in each project. An installed command from before this version refuses a sheet with the new lines.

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
