# join-split

A standing specification, not a change: `split()` and `join()`, which take a value of a composite type into its parts and make one from them, for every type that lists parts. They are functions only, with no column action.

## Requirements

### Requirement: split() and join()

`x.split()` SHALL give the parts of `x` as a vector, in the order the type lists them, and `join('Type', parts…)` SHALL make a value of the named type from parts of the types it lists, so that `join(x.type(), x.split()…)` is `x`. A type's parts SHALL be those of its table in this spec; a type with none SHALL be an error to split or to join, before the file runs, as SHALL a count of parts the type does not have and a part of the wrong type. An empty part, or an empty value, SHALL give an empty result. A computed column takes one part with an index, `Pos.split()[0]`.

#### Scenario: Split

- **GIVEN** the `Complex` value `3+4i`
- **WHEN** `z.split()` is asked for
- **THEN** it is `[3.0, 4.0]`

#### Scenario: Join

- **GIVEN** the columns `Re` and `Im` of `Float`
- **WHEN** the computed column `Z := join('Complex', Re, Im)` is read
- **THEN** its cells are the `Complex` values of those parts

#### Scenario: The round trip

- **GIVEN** any value `x` of a type that lists parts
- **WHEN** it is split and joined again
- **THEN** the result is equal to `x`

#### Scenario: A type with no parts

- **GIVEN** the formula `Name.split()` over a column of `Boolean`
- **WHEN** the file is checked
- **THEN** it is an error that a `Boolean` has no parts

#### Scenario: The wrong count

- **GIVEN** the formula `join('Fraction', 1, 2, 3)`
- **WHEN** the file is checked
- **THEN** it is an error that a `Fraction` has two parts

### Requirement: The parts of each type

The parts SHALL be, in order:

| Type | Parts |
|---|---|
| `GPS_PointXY` | longitude, latitude: each a `Float`, in degrees |
| `GPS_PointXYZ` | longitude, latitude, altitude: each a `Float`, the altitude in metres |
| `GPS_PointXYZM` | longitude, latitude, altitude, measure: each a `Float` |
| `Complex` | re, im: each a `Float` |
| `Datetime` | a `Date`, a `Clock` |
| `Fraction` | numerator, denominator: each an `Integer`, the denominator positive, the pair in lowest terms |
| `Quantity` and its kinds | value, uncertainty: each a `Float`, in the quantity's unit; and the unit, a `String` |
| `Color` | lightness, chroma, alpha: each a `Float`; and the hue, an `Angle`, in OKLCH |
| `String` | the pieces of the text between the occurrences of a delimiter |

A `Fraction` that is a whole number SHALL split to the number and 1. A `Currency` is a `Quantity` for this, with the amount, a zero uncertainty and the currency as the unit.
`x.split(delimiter)` of a `String` SHALL take the delimiter, a `String` that is not empty, and `join('String', delimiter, pieces…)` SHALL give one `String`, the pieces written with it between them. A piece that is a vector SHALL give each of its values as a piece, the empty ones left out, so that `join('String', d, x.split(d))` is `x`. Every other type SHALL take no delimiter, and it SHALL be an error to give one.

#### Scenario: A point

- **GIVEN** the point `-0.1278,51.5074,35.2` of `GPS_PointXYZ`
- **WHEN** `p.split()` is asked for
- **THEN** it is `[-0.1278, 51.5074, 35.2]`

#### Scenario: A datetime

- **GIVEN** the `Datetime` `2025-01-31T09:30`
- **WHEN** `t.split()` is asked for
- **THEN** it is the `Date` `2025-01-31` and the `Clock` `09:30`

#### Scenario: A fraction

- **GIVEN** the `Fraction` `4/6`
- **WHEN** `f.split()` is asked for
- **THEN** it is `[2, 3]`

#### Scenario: A quantity

- **GIVEN** the `Quantity` `10.5(3)kg`
- **WHEN** `q.split()` is asked for
- **THEN** it is `[10.5, 0.3, 'kg']`

#### Scenario: A color

- **GIVEN** the `Color` `#ff0000`
- **WHEN** `c.split()` is asked for
- **THEN** it is its lightness, its chroma, its alpha and its hue as an `Angle`

#### Scenario: A string

- **GIVEN** the text `a,b,c`
- **WHEN** `s.split(',')` is asked for
- **THEN** it is `['a', 'b', 'c']`, and `join('String', ',', 'a', 'b', 'c')` is `a,b,c` again, as is `join('String', ',', 'a,b,c'.split(','))`

#### Scenario: A delimiter for another type

- **GIVEN** the formula `z.split(',')` of a `Complex`
- **WHEN** the file is checked
- **THEN** it is an error that only a `String` takes a delimiter
