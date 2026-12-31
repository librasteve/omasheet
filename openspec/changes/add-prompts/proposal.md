# Proposal: Prompts

## Why

A file can keep its data, formulas, notes and report, but not what its author wants an LLM to build in it, so the request is lost with the chat that made it.

## What Changes

- **format** — ADDED: `=prompt[Sheet]` for a sheet and a bare `=prompt` for the whole file, written as a note is: a block ending `=end prompt`, or a one-liner.
- **lint** — ADDED: an error for a prompt on anything else, a second prompt for one sheet, or a block never closed. The sheet need not exist.
- **cli** — ADDED: `omasheet prompts file.omx [Sheet]` prints the file's prompts, then the sheets'.
- **app** — ADDED: a sheet's prompt is a card in the notes pane, under its note. MODIFIED: the `notes` button is lit for a prompt too.
- **engine** — MODIFIED: prompts follow renames and deletions as notes do.
- **skill** — ADDED: `omasheet run file.omx[, Sheet]`, a request to the assistant to apply the prompts.

Not in this change: an LLM inside Omasheet, a `run` command, prompts on a column, row or cell, editing the file's prompt outside the source view, and showing prompts in a report or export.

## Impact

`omasheet-omx/src/file.rs`, `check.rs`, `omasheet-engine/src/doc.rs`, `omasheet-md/src/code.rs`, `highlight.rs`, `omasheet-cli`, `omasheet-ui/src/file.rs`, `Main.qml`, `docs`, `skill/omasheet/SKILL.md`, `examples/prompts.omx`
