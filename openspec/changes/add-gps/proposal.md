# Proposal: GPS points

## Why

A point on the Earth is a common thing in a sheet, and until now it was text: `51.5074,-0.1278` could be stored, but not compared, shown as degrees, minutes and seconds, measured from another point or kept as numbers in a Parquet file. `GPS` is a type of its own, as `Complex` is, with an exact decimal for each part.

Its parts, `p.lat()` and `p.lon()`, are angles, and an angle in degrees was a `Float`, so `51.5074` came back as `5.15074e1` and `p.lat() == 51.5074°` was not reliable. An angle in degrees now holds a `Decimal`, as money does, so the parts of a point stay exact.

While checking a `Fraction` of 51 digits, `Googol[PlusOne; 1]` showed no cut mark and no exact value in the message bar. A large or small `Fraction` is now shown in e notation from its exact digits.

## What Changes

- **file-format**: ADDED. `GPS` is a declarable type. `51.5074,-0.1278` in a cell is a point where both parts have a decimal point, and in a column declared `GPS` a whole number is a part too. The column format is `GPS[dms]` or `GPS[dms.N]`.
- **omx-expressions**: ADDED. The literal `<lat,lon>`; `GPS(lat, lon)` and `x.GPS()`; `lat`, `lon`, `distance` and `bearing`. No arithmetic and no order.
- **parquet-interop**: MODIFIED. A `GPS` column is a struct of two `Decimal(38,18)` fields `lat` and `lon`, and such a struct is read back as `GPS`. XLSX, CSV and JSON have the text.
- **units**: MODIFIED. An angle in degrees with no uncertainty holds an exact `Decimal`: `+ - *`, `/` by a number and `==` are exact, and it is shown as a decimal, not an exponent. Any other unit, or an uncertainty, stays a `Float`.
- **numerics**: ADDED. A `Fraction` that does not fit in the display is shown in e notation from its exact digits, with the cut mark, and the message bar gives the exact value.

## Impact

- `omasheet-omx`: `S::GPS`, `Lit::Gps`, the lexer and parser for `<lat,lon>`, the checker, `colfmt.rs` for `dms`, `funcs.rs`, `rational.rs` (`Rat::significant`)
- `omasheet-engine`: `Value::Gps(Dec, Dec)`; `dtype.rs`, `lower.rs` (a struct column is the engine's), `eval.rs`, `doc.rs`; `quantity.rs` (`degrees`, `in_degrees`, the exact amount of a degree)
- `omasheet-interop`: `parquet.rs`, `xlsx.rs`, `xlsx/write.rs`
- `omasheet-ui`: `GPS` in the Other group of the type list
- `docs/format.md`, `docs/expressions.md`, `docs/reference.md`, `skill/omasheet/SKILL.md`, the format and filter help, `examples/gps.omx`, `examples/types.omx`

## Out of Scope

- Arithmetic on a point, or an order of points
- An ellipsoidal distance: `distance` is the haversine on a sphere of 6371.0088 km
- A bearing as an `Angle`: it is a plain number of degrees, 0 to 360
- An exact angle in radians or with an uncertainty
