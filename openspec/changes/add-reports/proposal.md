# Proposal: Reports

## Why

A report about a file is a second Markdown file today, named to the file by its front matter and rendered on the command line. It drifts from the file it describes, and the app cannot show it.

## What Changes

- **format** — ADDED: `=report` … `=end report`, Markdown kept in the file and calculated against it: `{{ expression }}` is a value, a sheet's name a table, a plot's name the plot. A file has at most one, with no name.
- **cli** — ADDED: `omasheet render file.omx` renders it, as Markdown or with `--html`. A `.md` document renders as before.
- **app** — ADDED: a report pane at the far right with its own slider, open beside the plots if wanted. It is the file's, so it stays as it is while sheets are changed. A pencil and an eye edit its Markdown in place, as a note's. It is rendered again as the file changes, in the theme's colours, with errors shown in the pane, can be opened in a browser, and saved as PDF, HTML or Markdown with the values filled in.

Scripts in a report's HTML are not run in the app.

Not in this change: links from a report to the grid, rewriting its expressions on a rename, `omasheet lint` checking them (`omasheet render` does), and pages for diagrams and images.

## Impact

`omasheet-omx/src/file.rs`, `omasheet-md`, `omasheet-cli`, `omasheet-engine/src/doc.rs`, `omasheet-ui` (`file.rs`, `Main.qml`, `Preview.qml`), `docs/format.md`, `docs/cli.md`, `skill/omasheet/SKILL.md`
