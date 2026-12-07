# numerics

## ADDED Requirements

### Requirement: Clock

A time of day, `09:30` or `09:30:15.5`, SHALL be the type `Clock`, held as a Polars `Time`.

#### Scenario: A time of day

- **GIVEN** a column `Opens : Clock` and the cell `09:30`
- **WHEN** the sheet is read
- **THEN** the cell is a `Clock`

### Requirement: Duration

`Duration` SHALL be the Polars `Duration`, exact to the microsecond. It SHALL be written and shown in ISO 8601 only, `PT1H30M` or `P2D`, and be the difference of two `Date`, `Clock` or `Datetime` values. It SHALL not take a unit in a cell or in its head.

#### Scenario: A difference

- **GIVEN** `2025-02-01T09:30 - 2025-02-01T08:00`
- **WHEN** it is evaluated
- **THEN** the result is the `Duration` `PT1H30M`

#### Scenario: A unit is a Time

- **GIVEN** a column `D : Duration` and the cell `10s`
- **WHEN** the sheet is read
- **THEN** the cell is an error that says `10s` is a `Time` and `.Duration()` casts it
