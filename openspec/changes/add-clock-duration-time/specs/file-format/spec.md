# file-format

## ADDED Requirements

### Requirement: Time type names

A column type line SHALL name a time of day `Clock`, a span `Duration` and a measured quantity of time `Time`, and a cell SHALL be read as the type it is declared.

#### Scenario: A declared Clock

- **GIVEN** a type line `Opens : Clock` and the cell `09:30`
- **WHEN** the file is read
- **THEN** the cell is a `Clock`

#### Scenario: A declared Time

- **GIVEN** a type line `Wait : Time` and the cell `09:30`
- **WHEN** the file is read
- **THEN** the cell is an error, as `09:30` is a `Clock`
