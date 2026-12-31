# Release notes and migration

Omasheet is early and changing. This chapter says where the release notes are, and lists the breaking changes a file written for an older version may need to follow.

## Release notes

Each release's notes are in `docs/releases/`:

| Notes | Covers |
|---|---|
| [0.1.17](releases/0.1.17.md) | prompts for AI, reports in the file, safer saving, plot and note improvements |
| [0.1.16](releases/0.1.16.md) | notes, `.omx` files as notebooks, the `=sheet` form, opening on a double click, zoom |
| [0.1.15](releases/0.1.15.md) | GPS points as GeoPolars has them, contour plots over maps, word scales and recut formats |
| [0.1.14](releases/0.1.14.md) | `Color` and a color picker with Omarchy themes, `Bel` and `dB`, `??`/`!!`, template strings, the `Clock`, `Duration` and `Time` split |
| [0.1.13](releases/0.1.13.md) | plots with curve fitting, imperial and other non-SI units, durations, the type laws |
| [0.1.8 to 0.1.12](releases/0.1.12.md) | five releases: units, `Decimal` scale and exact `Fraction`, windowed columns in Polars, `Boolean` formats and logic, built-in constants |
| [0.1.11](releases/0.1.11.md), [0.1.10](releases/0.1.10.md), [0.1.9](releases/0.1.9.md), [0.1.8](releases/0.1.8.md) | each release on its own |

The releases page on GitHub has the installers: <https://github.com/librasteve/omasheet/releases>. To update, run the install line again.

## Breaking changes

A file written for an older version may need the changes below. `omasheet lint file.omx` reports what no longer reads, with the line and usually a `help:` line that says what to write.

### In 0.1.16

- **A sheet, a view and a plot are written with a leading `=`.** `sheet Orders` becomes `=sheet Orders` (or `=sheet[Orders]`), and its lines are closed with `=end sheet`; a plot is `=plot Name` and `=end plot`, a view with lines under it `=view Name := dataframe['x.parquet']` and `=end view`. One that is only a head is a line alone and has no end: `=sheet Top := Sales |> head(3)`, `=view Passengers := dataframe['titanic.parquet']`. The old `sheet Name`, `view Name` and `plot Name` lines are no longer read: `omasheet lint` reports them as not a line of the file and lists what is. A plot no longer ends at a blank line, so a blank line may stand inside it.
- **A sheet, column, row or cell has one note.** Two `=note[Target]` with the same target are an error; bare `=note` lines may be any number.

### In 0.1.15

- **A `GPS` point is longitude then latitude**: `51.5074,-0.1278` becomes `-0.1278,51.5074`, and `GPS(lat, lon)` becomes `GPS(lon, lat)`. An old cell with both numbers within 90 is still read, as a different place, so check every point.
- **`round()` of a `Fraction` takes a tie to the even digit**, so `round(<5/2>)` is `2`. Use `round_ties_away()` for the other rule.
- **A `Percent` with no format is shown in full**, not to two places. Use `Percent[.2f]` or `Percent[general]`.
- **The `s` conversion of a format is gone**: use `g`.

### In 0.1.14

- **A cell written as a CSS color is a `Color`**, not text: `#ff8800` (six or eight digits), `rgb()`, `hsl()`, `lab()`, `lch()`, `oklab()`, `oklch()` and `<red>`. Quote one that is meant as text, `"#ff8800"`.
- **A comment line is `//`, not `#`.** A `#` line is a heading in Markdown, so an `.omx` read as Markdown showed its comments as headings. There is no compatibility form: change `# note` to `// note`.
- **`Decimal` has one scale**, eighteen places with twenty digits before the point. A product or a quotient is rounded once to eighteen places, a tie to even. A format only shows places, `Decimal[.2f]`; round a value with `round(x, 2)`. A cell that does not fit is refused in a `Decimal` column and is a `Fraction` in an undeclared one.
- **A time of day is a `Clock`, a quantity of time is a `Time`, and a `Duration` is only the exact span.** The type that was `Time`, `09:30`, is now `Clock`: change `At : Time` to `At : Clock`. A `Duration` is held to the microsecond and written in ISO 8601 only, `PT1H30M`, with no unit: `139s` and the signed clock `+01:30` are a `Time`, a kind of `Quantity` as a `Length` is, so a column that said `Duration[h; .2f]` or `Duration[%H:%M]` says `Time[h; .2f]` or `Time[%H:%M]`. `.Duration()` casts a `Time` to a `Duration`, and `.Time()` a `Duration` to a `Time`; a date or a `Duration` beside a `Time` is an error until it is cast. A time of day was read with `.Time()`; it is `.Clock()` now. There is no compatibility form.

### In 0.1.6

Numbers became the Polars dtypes, so exactness narrowed from rational to a 38-digit decimal: `Int` is 64-bit rather than arbitrary-precision, and a result that does not fit is reported. `Complex` was dropped and has since returned, as the most infectious number type, stored in Parquet as a struct of `re` and `im`. The type names follow Polars: `Bool` is `Boolean`, `Text` is `String`, `Num` is `Float`, and an empty cell is `Null`. Files written for 0.1.5 and earlier may need their schema lines renamed.

## Reading the notes

The notes for the next release list new features as well as breaking changes: results that have a kind (`Force * Length` is an `Energy`), powers and roots of quantities, new metric units, and the display of durations.
