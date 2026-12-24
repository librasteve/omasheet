# Proposal: Note links

## Why

A note can link to a web page or a file, but not to the sheet, column, row or cell it is talking about.

## What Changes

- **format** — ADDED: in a note, `[text](#Target)` links inside the file. The target is written as in `=note[...]`: `#Sheet`, `#Sheet.Column`, `#Sheet[;row]` or `#Sheet[Column;row]`, rows from 0, no spaces. The `#` keeps `lease.pdf` a file.
- **app** — ADDED: following such a link shows the sheet, selects the target and scrolls to it; one that is missing or filtered out says so in the status bar. MODIFIED: links in notes are opened as links in cells are, so a relative file link is found beside the file. Links in cells take `#Target` too.
- **lint** — ADDED: a warning, not an error, for a note link to nothing the file has.
- **engine** — MODIFIED: note links follow renamed sheets and columns and inserted or deleted rows, as note targets do. A link to something deleted is left, and warned of.
- **md / export** — ADDED: a report and an `.xlsx` note show an internal link as its text.

Not in this change: links to a `const` or a `plot`, a "back" key, and keeping links in cells through renames.

## Impact

`omasheet-omx/src/file.rs`, `check.rs`, `omasheet-engine`, `omasheet-md`, `omasheet-interop/src/xlsx.rs`, `Main.qml`, `docs/format.md`, `skill/omasheet/SKILL.md`
