## ADDED Requirements

### Requirement: A note

#### Scenario: A block
- **WHEN** a file has `=note[Orders]`, text, and `=end note`
- **THEN** the text is the note of the sheet or view `Orders`

#### Scenario: A one-liner
- **WHEN** a line is `=note[Orders.Qty] Units sold`
- **THEN** it is a note of the column `Qty` with that text, and takes no `=end note`

#### Scenario: A bare note
- **WHEN** a note has no brackets
- **THEN** it belongs to the file

#### Scenario: A gap
- **WHEN** blank lines lie between a note and the sheet it names
- **THEN** the note still belongs to that sheet

#### Scenario: Never closed
- **WHEN** a block note has no `=end note`
- **THEN** it is an error, with a help line that says to end it

### Requirement: Showing notes

#### Scenario: On the command line
- **WHEN** `omasheet print --notes file.omx` is run
- **THEN** the sheets are printed, then each note under its target

#### Scenario: The notes pane
- **WHEN** the notes icon is pressed
- **THEN** the pane opens, with the note of the sheet, at the far left, above or below the grid as its placement icons say, and again closes it; the dots of the notes on columns, rows and cells show only while it is open

#### Scenario: Source and preview
- **WHEN** the pencil or the eye of a note is pressed
- **THEN** it shows its Markdown to edit, or the Markdown rendered

#### Scenario: Hover and pin
- **WHEN** the pointer rests on a column, row or cell that has a note
- **THEN** the note is shown, and a right click pins it beside the column to edit

### Requirement: Notes follow their target

#### Scenario: A sheet moves
- **WHEN** a sheet is moved
- **THEN** the notes that name it move with it

#### Scenario: A row is deleted
- **WHEN** a row before a cell note's row is deleted
- **THEN** the note's row number is one less; a note of the deleted row goes with it

### Requirement: Descriptions

#### Scenario: A sheet or a view
- **WHEN** a sheet or a view has a description
- **THEN** it is written as a note, `=note[Name]`

#### Scenario: A function
- **WHEN** a `//` block lies above an `fn` or a `const`
- **THEN** it is that definition's description, as before
