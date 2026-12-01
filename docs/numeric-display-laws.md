# The laws of type display

**Draft for review.** Describes the `type-spike` branch, not a release. Worked examples are in [type-spike.omx](../examples/showcase/type-spike.omx).

---

## The principle

A number with no format shows what is held, in the literal form of its type. Rounding and shortening happen only when asked for.

## Law 1: each type has a literal form

| Type | Literal | Examples |
|---|---|---|
| `Integer` | `1` | `0`, `-10000` |
| `Fraction` | `1/1` | `0/1`, `1/3`, `-10001/10000` |
| `Decimal` | `1.0` |  `0.0`, `-1.0001` |
| `Float` | `1e0` | `0e0`, `-9.999e-3`, `Inf`, `NaN` |
| `Scientific` | `1.0(00)e0` | `1.1000(82)e1`, `11.000 ± 0.082` |
| `Complex` | `1+0i` | `3e0+4e0i` |

## Law 2: nothing is lost

Data is stored either as the plaintext and formulae entered (`.omx`) or in Polars (`.parquet`) numeric values Integer (`i64`), Decimal (`decimal128`), Float (`f64`) and String (`string`) with other types implemented as `struct`s on these. The data is retained as entered or calculated at the full precision of the type[1][2].

## Law 3: the full value is shown

A base type is shown at its full precision, unless you apply rounding. Standard and custom formats may be applied to improve the presentation, but the underlying value is preserved. For example 1.234567 in a column declared `Decimal['.2f']` it is rounded to 2 decimal places for displayed as `1.23`.

## Law 4: each column may be typed

If a column is declared with a type (indicated by a `:`), it may only contain values that conform. Thie applies to literals entered into its cells, imported values or the results of a formula expression. Coercion functions such as `.Integer()`, `.Fraction()` and so on can be used.

## Law 5: use an undeclared column to mix types

Where no column type is declared the type of each cell is independent. Any cell's literal form or expression result will be shown at full precision in its own type form. The column type will be inferred as the narrowest type wide enough to contain all the row types.

## Law 6: the General format

Optionally, the `[General]` format may be set. It applies a consistent display pattern over all numeric types; quantities and durations included (and ignores other types). It works with both typed and untyped columns. It makes numbers more legible by avoiding long runs of hard-to-count zeroes: a long integer is shown in exponential notation. It avoids exponential notation for simple numbers with scale between 10e-9 and 10e9. It brings in a thousands group mark `,` (set in the `locale`) at `10,000`. It rounds decimal fractions to 3 places. A `Float` is rounded to 15 places to cut out _arithmetic noise_: e.g. `sin(pi)` is shown as `0·`. A cut mark `·` indicates when rounding is active and the full precision is shown in the bottom bar. The maximum column width for General format is 22 digits.[3][4][5]

| Case | Shown as |
|---|---|
| More than 3 places | `1.000·` |
| Below 1 | 3 significant digits, `0.00123·`; in full from six zeros after the point |
| Above `1e12` | e notation, `1.235e12·` |
| Below `1e-12` | e notation, `9e-13` |
| `Fraction`, denominator 10000 or less | mixed, `1 1/10000`; whole numbers plain |
| `Fraction`, larger denominator | as a decimal, `0.000100·` |

## Lemma: other types

Other types are provided for 

| Type | Literal | Examples |
|---|---|---|
| `Quantity` | `1m` | `2.3kg`, `6.67430(15)e-11m^3.kg^-1.s^-2` |
| `Duration` | `1s` | `2yr`, `+1:30:00`, `-00:00:01` | 
| `Date` | `2025-01-31` | `1999-12-31` |
| `Time` | `09:30` | `09:30:15.5`, `23:59:59` |
| `Datetime` | `2025-01-31T09:30` | `2025-07-01T12:00:00.123456` |

Dates and times are always ISO 8601. A zone is declared for a column, as in `Logged : Datetime("Europe/London")`: its cells are typed as the wall clock of that zone and shown with their offset. The offset is not typed. A `zone Europe/London` line before the first sheet sets the zone of the file.

## Lemma: Quantity units

A `Quantity` is a number and a unit, written with no space: `5kg`. The model follows the SI.

| Part | Rule | Examples |
|---|---|---|
| Unit | a symbol, perhaps with a prefix | `m`, `km`, `MiB` |
| Compound | `.` between terms, `^` and a whole exponent, no `/` | `9.81m.s^-2` |
| Dimension | what the unit measures; some have a named _kind_ | `Length`, `Mass`, `Energy` |
| `+` `-` | the same dimension, giving the unit of the left side | `5kg + 300g` is `5.3e0kg` |
| `*` `/` | units combine, and with no dimension left the result is a number | `5m * 3m` is `1.5e1m^2`, `6m / 2m` is `3e0` |
| Conversion | `x.to(unit)` | `(5km).to('mi')` |

Adding unlike dimensions, as in `5kg + 1m`, is an error. A column may be declared with a kind, `Load : Mass`, or with a unit, `Load : Mass[g]`: it reads a bare number in that unit, converts other units of the same dimension and shows the unit once, in its head. See [units.md](units.md) for the units available.

## Lemma: type representations

Type representations are built on a base type, but have their own literal form and display formats.

Representation | Base Type | Literal | Examples |
|---|---|---|---|
| `Percent` | `Decimal` | `50%` | `66.67%` |
| `Binary` | `Integer` | `0b101` | `0b1111_0000` |
| `Hex` | `Integer` | `0xff` | `0x1f` |
| `Octal` | `Integer` | `0o17` | `0o755` |
| `Url` | `String` | `https://example.com` | `mailto:name@example.com` |
| `Email` | `String` | `name@example.com` | `first.last@example.org` |
| `Uuid` | `String` | `7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f` | |
| `Angle` | `Quantity` | `45°` | `45°30′30″`, `-12°30′` |
| `Currency` | `Quantity` | `4.00USD` | `$4.00`, `0.001BTC` |

`Url`, `Email` and `Uuid` are never inferred: declare the column, or convert by name.

## Lemma: Decimal scales

The scale of a `Decimal` is the number of places it keeps. It holds up to 38 digits in all.

| Case | Scale |
|---|---|
| `Decimal[n]` column | `n` places, from 0 to 38 |
| Bare `Decimal` column | 16 places, leaving 22 digits before the point |
| Undeclared column | inferred from its cells |
| Literal of more than 18 places | held as an exact `Fraction`[6] |
| `+` `-` | exact, at the finer scale of the two sides |
| `*` `/` | to 16 places, or the finer scale of the two sides if more |
| Formula result in a `Decimal[n]` column | rounded to `n` places |

Rounding is to the nearest: `2.0/3` is `0.6666666666666667`. Where exact thirds, sevenths and so on matter, use a `Fraction`. A tie, exactly half way, is broken according to what is rounding:

| Rounding | Tie goes | Example |
|---|---|---|
| `round(x, n)` | to the even digit (banker's rounding) | `round(0.125, 2)` is `0.12` |
| A number format, or `.fmt()` | to the even digit | `Decimal[.2f]` shows `0.125` as `0.12` |
| To the scale of a column or a result | away from zero | `0.25 * 0.5` in a `Decimal[2]` column is `0.13` |
| `General` | away from zero | `2.0625` shows `2.063·` |


## Lemma: Duration basis

A `Duration` is a `Quantity` of time, based on the second. It may be written with a unit (`139s`, `1.5h`), as ISO 8601 (`PT1H30M`) or as a signed clock (`+11:30`). The ISO and clock forms are held to the microsecond.

| Unit | Length |
|---|---|
| `min` | `60s` |
| `h` | `3600s` |
| `d` | `86400s` |
| `wk` | `7d` |
| `yr` | `365.25d` |

There is no unit for a calendar month. To step a date by the calendar, use `.day`, `.week`, `.month` or `.year`, as in `Placed + 1.month`.


## Lemma: Coercion functions

The name of a type converts to it, written `x.Integer`, `x.Integer()` or `Integer(x)`. A vector is converted value by value.

| Written | Gives | Example |
|---|---|---|
| `x.Integer` | a whole number, dropping any fraction | `1.5.Integer` is `1` |
| `x.Fraction` | an exact ratio | `1.5.Fraction` is `3/2` |
| `x.Decimal` | a decimal | `(1/4).Decimal` is `0.25` |
| `x.Percent` | a percentage | `0.25.Percent` is `25%` |
| `x.Float` | a floating-point number | `1.Float` is `1e0` |
| `x.Complex`, `Complex(re, im)` | a complex number | `Complex(1, 2)` is `1e0+2e0i` |
| `x.Hex`, `x.Octal`, `x.Binary` | a whole number in that base | `255.Hex` is `0xff` |
| `x.Boolean` | `false` for zero, otherwise `true` | `0.Boolean` is `false` |
| `x.String` | the value as text | `(1/2).String` is `1/2` |
| `x.Date`, `x.Time` | that half of a `Datetime` | |
| `x.Datetime` | a `Date` at midnight | |
| `Quantity(x, unit)`, `Length(x)`, ... | a quantity | `Quantity(2.5, 'km')` is `2.5e0km` |

Text is read the way a cell is: `'42'.Integer` is `42`, and `'abc'.Integer` is an error. To round rather than drop a fraction, use `round(x)`. A `Float` converted to a `Fraction` gives its exact binary value: `0.1e0.Fraction` is `3602879701896397/36028797018963968`.


### Notes:
[1] Strictly speaking, a `Float` literal is expressed in decimal scientific notation (e.g. `1e2`) and is converted to an IEEE 754 binary64 (`f64`) value before any operations are performed. When exported to Parquet, the value is stored as `f64`. Omasheet performs `Float` operations in accordance with IEEE 754 semantics, regardless of whether the value originates from a literal or binary data. It guarantees that every binary64 value can be converted to decimal notation and back without loss of precision, preserving its exact binary representation.

[2] Infectiousness: the numeric types form a hierarchy, **ℤ ⊂ ℚ ⊂ ℝ ⊂ ℂ**, and the less exact type is the more _infectious_: `Integer` < `Fraction` < `Decimal` < `Float` < `Scientific` < `Complex`. An operation on two types gives the more infectious of them, so `Integer` + `Decimal` is a `Decimal`, and `Decimal` * `Float` is a `Float`. There are two cautions: a quotient of two `Integer`s is a `Fraction` (or an `Integer` where it divides exactly), and a `Scientific` beside a `Complex` gives a `Complex` without its uncertainty.

[3] Many other formats are available, following the `printf` model used in many programming languages. Usually they may only be applied on typed columns. The cut mark `·` is used wherever rounding is in effect.

[4] The `General` format hides `Float` _arithmetic noise_, but has no affect on comparison operations since it is a display format. The `=~=` _approximately equals_ comparison operator can be used to ignore small differences with a tolerance of `1e-15`. 

[5] The `f64` scale limits are around `1e-308` to `1e308` so much smaller values like _electron mass_ of `9.109_383_7139(28)e-31kg` can be reliably used, but do not use `General` at this small scale.

[6] A `Decimal` has 38 digits to share between the two sides of the point. At 18 places, 20 digits remain before it, enough for any `Integer`. An undeclared column infers no finer scale, and a literal with more places is kept exactly as a `Fraction`.

---


## Where the current docs are

These describe the earlier rules (now `General`) and a 10-place `Decimal`, so they are out of date on this branch.

- [number-display.md](number-display.md): the default display table and number literal errors.
- [format.md](format.md): the `Decimal` row under "Types", and the e notation and cut rules that follow the `Fraction` text.
- [expressions.md](expressions.md): the "Numbers" section.
- [SKILL.md](../skill/omasheet/SKILL.md): the types table and display notes.
- [format_help.txt](../omasheet-engine/resources/format_help.txt): the app's format legend, which does not mention `General`.

The rules themselves are in [value.rs](../omasheet-engine/src/value.rs) (`format_value`, `format_general`).
