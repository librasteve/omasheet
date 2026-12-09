# numerics

## ADDED Requirements

### Requirement: Color

`Color` SHALL read the CSS Color Level 4 forms `oklch()`, `oklab()`, `lch()`, `lab()`, `rgb()`, `hsl()` `#rgb[a]` or `#rrggbb[aa]`, and a named color as `<name>`, never bare. It SHALL be canonical in OKLCH with an alpha and have no order. An undeclared column SHALL NOT take a three or four digit hex as a color.

#### Scenario: Inferred from a functional or hex form

- **GIVEN** an undeclared column of `#ff0000` and `oklch(70% 0.15 30)`
- **WHEN** the sheet is read
- **THEN** it is a `Color` column and each cell shows as written

#### Scenario: A named literal

- **GIVEN** an undeclared column holding `<red>`
- **WHEN** the sheet is read
- **THEN** it is a `Color` column showing `<red>`

#### Scenario: A bare name is not a literal

- **GIVEN** an undeclared column holding `red`
- **WHEN** the sheet is read
- **THEN** it is a `String` column

### Requirement: Color validation

A written or constructed color with a lightness outside its form's range, a negative chroma or an alpha outside 0 to 1 SHALL be an error. A hue SHALL be any number of degrees. What arithmetic gives is not checked, only clipped when drawn.

#### Scenario: Out of range

- **GIVEN** `oklch(1.2 0.1 30)`
- **WHEN** it is worked out
- **THEN** it is an error naming the lightness

### Requirement: Color in sRGB

The swatch, `Color[hex]` and plots SHALL show a color outside sRGB by the CSS Color 4 gamut mapping, leaving the value itself unchanged.

#### Scenario: Hex of a wide color

- **GIVEN** a `Color[hex]` column holding `oklch(70% 0.4 150)`
- **WHEN** it is shown
- **THEN** it is a `#rrggbb` inside sRGB, and `.chroma()` is still 0.4

### Requirement: Color and Hex

`.Rgb()` of a `Color` SHALL be its sRGB as an `Rgb`, `0xrrggbb` with all six digits, without alpha. `.Hex()` SHALL be the same number as a plain `Hex`, with no leading zeros, and `.Integer()` as an `Integer`. `.Color()` of a whole number from 0 to `0xffffff` SHALL be that color; another number is an error.

#### Scenario: There and back

- **GIVEN** `0xff8800`
- **WHEN** `.Color().Hex()` is worked out
- **THEN** it is `0xff8800`

#### Scenario: Six digits

- **GIVEN** `<blue>`
- **WHEN** `.Rgb()` and `.Hex()` are worked out
- **THEN** they are `0x0000ff` and `0xff`

### Requirement: Rgb

`Rgb` SHALL be a whole number shown in hex with six digits at least, as `Hex` is in every other way. It SHALL have no literal of its own: a column declared `Rgb` SHALL take any hex cell and show it with six digits, and a decimal cell there SHALL be an error that gives the hex to write.

#### Scenario: A short hex cell

- **GIVEN** a column `C : Rgb` holding `0xff`
- **WHEN** the sheet is shown
- **THEN** the cell shows `0x0000ff`

### Requirement: Color arithmetic

`+`, `-`, negation, `*` and `/` by a number, `sum` and `mean` SHALL work on the OKLab coordinates and alpha of a `Color`, with no clipping of what they give; a result is shown in OKLCH unless its column says otherwise. A product of two colors and a number added to one SHALL be errors.

#### Scenario: A blend

- **GIVEN** `a` is black and `b` is white
- **WHEN** `0.5*a + 0.5*b` is worked out
- **THEN** it is the grey of OKLab lightness 50%, with alpha 1

#### Scenario: A difference

- **GIVEN** two equal colors
- **WHEN** `a.distance(b)` is worked out
- **THEN** it is 0
