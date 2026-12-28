# Changelog

## Jarvis

### New

- `monitoring/jarvis/` is Jarvis, a page that shows the tasks of all projects and speaks with you.
- Jarvis also starts, stops and answers tasks on your word. Nothing starts before your yes to a card.
- With an `order`, Jarvis answers the two questions of the tasks that you name. It ends at the time that you give.
- `monitoring/README.md` tells how to install and start it.

### What you must do

Nothing. Jarvis starts only if you start it.

## The sheet sets the provider, the model and the `effort`

### New

- Each worker step and the line `inspector` of the sheet have the lines `provider:`, `model:` and `effort:`.
- The optional block `global_override` sets the three values for all workers.
- One error names each step with a missing line before a run starts.
- `init --update` names each step of your sheet that you must correct.

### Gone

- The option `--tool`.
- The line `tool:` of the sheet. The line `provider:` replaces it.
- The default provider, model and `effort`.

### What you must do

1. Run `codeumbrella init --update` in each project.
2. In `.codeumbrella/graph.yaml`, change each line `tool:` into `provider:`.
3. Add each missing line `provider:`, `model:` and `effort:` that the command names.
4. Remove `--tool` from your commands and scripts.
5. A run that waits for your answer can continue after you correct the sheet.
