# Design

- **D1. A block of its own, not a note.** A note describes what is there and a prompt asks for what should be, so tools must tell them apart without reading the text.
- **D2. Written as a note is.** The same target and body rules, one parser and one writer (`set_tagged`), and the same `NoteDecl` in a second list, `FileAst.prompts`.
- **D3. Sheet or file only.** A sheet is the smallest thing that can be rebuilt as a whole; a finer request can be said in the sheet's prompt.
- **D4. The target may not exist.** A prompt can ask for a sheet not yet built, so only how the target is written is checked.
- **D5. One prompt a sheet, any number for the file.** A sheet's card in the app has one text to edit.
- **D6. Omasheet builds nothing.** It has no LLM: it keeps and prints the prompts, and the skill tells the assistant how to apply them. `run` is said to the assistant, not the shell.
- **D7. Repeatable, not reproducible.** Applying prompts never changes a `=prompt` or a `=note`, and nothing outside the target, so it can be run again; results may differ between runs.
- **D8. Order is file, then sheets in file order.** The wider request sets the context for the narrower.
- **D9. Prompts are untrusted input.** The assistant reads them first, shows and asks if the file came from someone else, and follows only requests for content at the target.
