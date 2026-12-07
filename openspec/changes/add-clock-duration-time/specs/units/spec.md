# units

## ADDED Requirements

### Requirement: Time

`Time` SHALL be a kind of `Quantity` of dimension `Time` and unit `s`, treated as `Length` is: a bare cell `10s`, `1ms`, `1ns`, `10.5(3)s` or a signed clock `+11:30`, the formats `%H`, `%M` and `%S`, a column `Time[ms]`, `Time(2.5)`, `Time(2.5, 'ms')`, `Time('5ms')` and `x.Time('h')`. It SHALL be held as a float with its uncertainty.

#### Scenario: Any unit of time

- **GIVEN** a column of `1s`, `1ms` and `1ns`
- **WHEN** the sheet is read
- **THEN** it is one `Time` column, each cell shown with its unit

#### Scenario: A declared unit

- **GIVEN** `Wait : Time[ms]` and the cell `1500`
- **WHEN** the sheet is read
- **THEN** the cell is `1500ms`
