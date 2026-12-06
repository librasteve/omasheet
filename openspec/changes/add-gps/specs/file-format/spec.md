# file-format

## ADDED Requirements

### Requirement: The GPS type

`GPS` SHALL be a declarable type name: a point on the Earth, its latitude then its longitude in decimal degrees, each an exact `Decimal`, the latitude within 90 and the longitude within 180. A cell SHALL be read as one when both parts have a decimal point, `51.5074,-0.1278`, so that `1,000` and `3,4` stay what they were. In a column declared `GPS` a whole number SHALL be a part too, `51,0`, and a space after the comma SHALL be allowed and not kept. A point SHALL be equal to another at the same place, and SHALL have no arithmetic and no order. In an undeclared column `GPS` SHALL be the type of such cells.

#### Scenario: A point is inferred

- **GIVEN** an undeclared column holding `51.5074,-0.1278`
- **WHEN** the file is read
- **THEN** its type is `GPS`

#### Scenario: Not a point

- **GIVEN** an undeclared column holding `1,000` and `3,4`
- **WHEN** the file is read
- **THEN** the cells are what they were, not `GPS`

#### Scenario: Out of range

- **GIVEN** a column declared `GPS` holding `91.0,0.0`
- **WHEN** the file is read
- **THEN** the cell is an error that the latitude is past 90

### Requirement: The GPS format

A `GPS` column's format, in brackets, SHALL be `dms`, which shows degrees, minutes and seconds with the hemisphere, `GPS[dms]`: `51°30′27″N 0°7′40″W`, and `dms.N` SHALL give N places of a second. Rounding SHALL carry into the minute and the degree.

#### Scenario: Degrees, minutes and seconds

- **GIVEN** the point `51.5074,-0.1278` in a column `GPS[dms.1]`
- **WHEN** it is shown
- **THEN** it is `51°30′26.6″N 0°7′40.1″W`
