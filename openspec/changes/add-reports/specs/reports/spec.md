## ADDED Requirements

### Requirement: One report kept in the file

A file SHALL hold at most one report, `=report` … `=end report`. Its lines SHALL NOT be read as sheets, constants or functions, and it SHALL NOT change what the file calculates.

#### Scenario: A second report, or a name
- **WHEN** a file has two `=report` blocks, or a name after `=report`
- **THEN** the file is in error

#### Scenario: Never closed
- **WHEN** a `=report` line has no `=end report`
- **THEN** the file is in error

### Requirement: Rendering the report

#### Scenario: Values, sheets and plots
- **WHEN** the report holds `{{ Sales.Revenue.sum() }}`, `{{ Sales }}` or `{{ Trend }}`
- **THEN** the rendering has the value, the table or the plot

#### Scenario: A mistake
- **WHEN** an expression in the report does not compile
- **THEN** the error names its line and column in the `.omx`

### Requirement: The report pane

#### Scenario: Changing sheet
- **WHEN** another sheet tab is chosen
- **THEN** the pane stays as it was, being written or read

#### Scenario: Beside the plots
- **WHEN** the plots are open and the report is opened
- **THEN** both are shown, the report at the far right, each resized by its own slider

#### Scenario: A change to the file
- **WHEN** a value the report reads is edited in the grid
- **THEN** the pane shows the new value, at the same scroll position

#### Scenario: Editing
- **WHEN** the pencil is pressed on a file with no report, Markdown typed and the eye pressed
- **THEN** the file holds a `=report` with that text and the pane shows it rendered

#### Scenario: Save
- **WHEN** `Save` is given a name ending `.md`, `.html` or `.pdf`
- **THEN** the file holds the report in that form, with its values and plots
