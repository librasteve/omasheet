# Proposal: Clock, Duration and Time

## Why

Time is three things, and each has one name: a time of day, an exact span between two moments, and a measured quantity of time. A time of day is a `Clock`, a span is a `Duration`, and a measured quantity is a `Time`. A quantity of time is a quantity as a length is, with every unit from `fs` to `yr` and an uncertainty. A span is exact to the microsecond, as Polars holds one, so it can be added to a date.

## What Changes

- **numerics**: ADDED. `Clock`, a time of day, held as a Polars `Time`.
- **numerics**: ADDED. `Duration`, a span exact to the microsecond, held as a Polars `Duration`: the difference of two dates, clocks or datetimes, written in ISO 8601 only, `PT1H30M` or `P2D`.
- **units**: ADDED. `Time`, a kind of `Quantity` of dimension `Time` and unit `s`, treated as `Length` is; it is also written as a signed clock, `+11:30`, and shown as one by `%H:%M:%S`.
- **omx-expressions**: ADDED. `.Duration()`, `.Time()` and `.Clock()` cast between the three.
- **omx-expressions**: ADDED. A date, clock or datetime plus or minus a `Duration` is the same type; beside a `Time` quantity it is an error that says `.Duration()`.
- **file-format**: ADDED. The type names `Clock`, `Duration` and `Time`.

## Impact

- `siquant`: the quantity kind of dimension `Time` is named `Time` in `quantity_types.yaml`, with `units.yaml` and `menu.txt`
- `omasheet-omx`, `omasheet-engine`, `omasheet-ui`: the type of a time of day is `Clock`; `Duration` is the Polars type alone, with no unit, head or `duration_kinds`; `quantity.rs` has the two casts in place of `from_duration`, `as_duration` and `into_duration`
- `docs/*`, `skill/omasheet/SKILL.md`, `examples/*` and their `.expected` files, and the tests

## Out of Scope

- A `Duration` finer than a microsecond or longer than about 292,000 years
- Calendar months and years in a `Duration`
