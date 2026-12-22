# Tasks

- [x] 1. Parse `=note[Target]` blocks and one-liners into `FileAst.notes`; an unclosed note is an error
- [x] 2. `omasheet print --notes`
- [x] 3. `docs/format.md` and the skill
- [ ] 4. Lint the target of a note, and a `//` block above a `sheet` or `view`
- [ ] 5. A sheet of notes alone, with no table
- [ ] 6. The engine moves a note with its sheet, and follows rows and columns inserted, deleted or moved
- [ ] 7. Migrate the `//` blocks above a `sheet` or `view` to `=note[Name]` in examples, tests, `demo_data`, docs and skill; regenerate each `.expected` and read the diff
- [ ] 8. Reports: a sheet note as text, the others as title text or footnotes; `.xlsx` cell comments; a `note:` line for CSV and JSON
- [ ] 9. The notes pane, its icon, and the source/preview toggle
- [ ] 10. Hover for a column, row or cell note, a marker, and pinning by right click beside the column
- [ ] 11. Tests: a parser test for each target form and for a one-liner, notes kept through an edit, a deleted row or column, a gap before the sheet, and an example `.omx`
- [ ] 12. Look at the pane and the popups in the app, light and dark (by hand)
