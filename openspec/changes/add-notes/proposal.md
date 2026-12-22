# Proposal: Notes

> **Partly built**: the `=note` parser and `omasheet print --notes` (tasks 1 and 2). The rest is planned.

## Why

A sheet, a column, a row or a cell has nowhere to say what it is. A `//` comment above a sheet is its only description, and it is plain text that the app cannot show beside the sheet. Notes give each of them Markdown text that is shown in the app and in a report, and kept in the file.

## What Changes

- **format** — ADDED: `=note[Target]` to `=end note`, Markdown between. The target is `Sheet`, `Sheet.Column`, `Sheet[;row]` or `Sheet[Column;row]`; a bare `=note` belongs to the file. A one-liner has its text on the same line and no end: `=note[Orders.Qty] Units sold`. A note belongs to what it names, so blank lines may sit between it and its sheet. A sheet or view may hold notes alone, with no table.
- **format** — MODIFIED: `//` stays for one-line comments and for the description of an `fn` or `const`. A description of a `sheet` or a `view` is a note, `=note[Name]`. A `view` takes the same pattern as a sheet.
- **cli** — ADDED: `omasheet print --notes` prints the notes after the sheets.
- **lint** — ADDED: an unclosed note; a target that names no sheet, column, row or cell; a `//` block directly above a `sheet` or `view`, with `help: write =note[Name]`.
- **engine** — MODIFIED: a note moves with the sheet it names, and its row and column numbers follow rows and columns that are inserted, deleted or moved, as `[A; 2]` references do. A note whose target is deleted goes with it.
- **app** — ADDED: a notes pane at the far left or the top, mirroring the plot pane, opened and closed from a new icon in the bar, and kept. It lists the active sheet's notes, and each has a toggle between source (Markdown to edit) and preview (rendered, as a Jupyter Markdown cell). A sheet of notes alone shows the pane over the whole window and no grid.
- **app** — ADDED: a column, row or cell note is shown on hover, with a marker on its header or cell. A right click pins it as a popup beside, never over, the column, to edit it.
- **md / export** — ADDED: a report shows a sheet note as text; the others as title text or footnotes. An `.xlsx` export writes cell notes as comments; CSV and JSON leave notes out, and say so with a `note:` line.
- **migration** — every `//` block directly above a `sheet` or `view` in the examples, tests, `demo_data`, docs and skill becomes a `=note[Name]` block, and each `.expected` is regenerated and its diff read.

## Impact

`omasheet-omx/src/file.rs`, `check.rs`, `omasheet-engine/src/doc.rs`, `omasheet-cli/src/lib.rs`, `omasheet-md`, `omasheet-interop`, `omasheet-ui/src/file.rs`, `Main.qml`, `docs/format.md`, `skill/omasheet/SKILL.md`, `examples/`, `demo_data/`
