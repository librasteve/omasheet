# Tasks: GPS points

## 1. The type
- [x] 1.1 `S::GPS` in `types.rs`; `Value::Gps(Dec, Dec)` with equality and no order
- [x] 1.2 Latitude within 90 and longitude within 180, else an error naming the part
- [x] 1.3 `dtype.rs`: `Struct{lat: Decimal(38,18), lon: Decimal(38,18)}`; `lower.rs` leaves such a column to the engine

## 2. The language
- [x] 2.1 The literal `<lat,lon>` in the lexer and parser
- [x] 2.2 `GPS(lat, lon)` from numbers or angles, `x.GPS()` from text
- [x] 2.3 `lat`, `lon` (exact angles in degrees), `distance` (haversine, a `Length`), `bearing`

## 3. The file
- [x] 3.1 `GPS` is a declarable type; a cell with two decimal-point numbers is inferred as `GPS`
- [x] 3.2 `GPS[dms]` and `GPS[dms.N]`, with the carry into the minute and degree
- [x] 3.3 Format and entry help text; `GPS` in the Other group of the type popup

## 4. Parquet and the other formats
- [x] 4.1 Parquet struct read and write; XLSX, CSV and JSON as text

## 5. Exact angles
- [x] 5.1 An angle in `°` with no uncertainty holds a `Decimal`; displayed as a decimal
- [x] 5.2 `tests/units.rs` expectations for the decimal display

## 6. Large fractions
- [x] 6.1 `Rat::significant` and e notation of a large or small `Fraction`, with the cut mark and the exact value in the message bar

## 7. Docs and examples
- [x] 7.1 `docs/format.md`, `docs/expressions.md`, `docs/reference.md`, the skill
- [x] 7.2 `examples/gps.omx`, a tiny number in `examples/types.omx`, `.expected` regenerated
