## ADDED Requirements

### Requirement: Links inside the file

#### Scenario: A link to a cell
- **WHEN** a note has `[the total](#Orders[Qty;3])` and it is followed in the app
- **THEN** the sheet `Orders` is shown with that cell selected and in view

#### Scenario: A sheet, a column, a row
- **WHEN** the target is `#Orders`, `#Orders.Qty` or `#Orders[;3]`
- **THEN** the whole sheet, the column or the row is selected

#### Scenario: A broken link
- **WHEN** a note links to a sheet, column or row the file does not have
- **THEN** `omasheet lint` warns and succeeds, and following it in the app says so

#### Scenario: A rename
- **WHEN** a linked sheet or column is renamed, or a row is inserted or deleted before a linked row
- **THEN** the link is rewritten to name what it did

#### Scenario: A report
- **WHEN** a note with an internal link is rendered or exported to `.xlsx`
- **THEN** only the link's text is written
