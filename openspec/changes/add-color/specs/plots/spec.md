# plots

## ADDED Requirements

### Requirement: Colour from a column

A plot SHALL take `color: Column`, naming a `Color` column of its data, for `scatter`, `bubble`, `bar`, `hbar`, `pie` and `donut`. Each mark takes its row's colour; the column is not a series, and an empty cell takes the palette's colour. A colour outside sRGB SHALL be drawn as the CSS Color 4 gamut mapping of it, written `#rrggbb`.

#### Scenario: Coloured points

- **GIVEN** a scatter plot with `color: Tint`
- **WHEN** it is drawn
- **THEN** each point is filled with that row's `Tint`

#### Scenario: Several series

- **GIVEN** a bar plot with two `y` columns and `color:`
- **WHEN** it is checked
- **THEN** it is an error: `color:` needs one `y` column
