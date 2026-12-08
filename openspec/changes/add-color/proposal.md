# Add the Color type

## Why

A sheet often holds a colour per row, a team, a status or a measured colour, and a plot should be able to use it.

## What

- A type `Color` following CSS Color Level 4, canonical in OKLCH (held as its OKLab coordinates) with an alpha.
- A cell is written `oklch()`, `oklab()`, `lch()`, `lab()` (CIE, D50), `rgb()`, `hsl()`, `#rrggbb[aa]` or `<name>`. A bare name is not a literal. A column declared `Color` also reads `#rgb[a]`; an undeclared column does not. Text read as a colour (`Color(text)`, data files) may be a bare name.
- A lightness out of range, a negative chroma or an alpha outside 0–1 is an error; hue is any number of degrees.
- A cell keeps its written form; `Color[oklch]` or `Color[hex]` converts what is shown; `Color[fill]` fills the grid cell with no text.
- In code: `<red>`, `Color(text)`, `x.Color()`, `oklch(l, c, h[, alpha])`, `.lightness()`, `.chroma()`, `.hue()` (an `Angle`), `.alpha()`, `.mix(other, share)` and `.distance(other)`.
- `x.Hex()` is the sRGB as a `Hex` number `0xrrggbb`, without alpha, `.Integer()` the same number in decimal, and `.Color()` of a whole number up to `0xffffff` goes back.
- Arithmetic is on the OKLab coordinates and alpha as a vector: `a + b`, `a - b`, `-a`, `a * n`, `n * a`, `a / n`, `sum` and `mean`. Nothing is clipped until it is drawn. No `a * b`, no `a + n` and no order.
- Wherever sRGB is made, the swatch, `Color[hex]` and plots, a colour outside it is gamut mapped as CSS Color 4 has it.
- The app shows a swatch beside the value.
- A plot takes `color: Column`, a `Color` column that colours each point, bar or slice.
- Parquet, CSV, JSON and XLSX hold the text; Parquet notes the type, and a view may declare a text column `Color`.

## Out

Colouring cells or text from a column, colour scales from numbers, `color()` with wide-gamut spaces, and XLSX cell fills.
