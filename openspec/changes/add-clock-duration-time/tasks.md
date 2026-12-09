# Tasks: Clock, Duration and Time

## 1. siquant
- [x] 1.1 The quantity kind of dimension `Time` is named `Time`, with its menu and docs
- [x] 1.2 `Time(2.5)`, `Time(2.5, 'ms')`, `Time('5ms')` and `x.Time('h')` work as the `Length` ones do

## 2. Clock
- [x] 2.1 `S::Clock` and `Value::Clock`, held as a Polars `Time`
- [x] 2.2 The type name, the declared type, the formats, the inference and the menus say `Clock`
- [x] 2.3 `Clock(x)` and `.Clock()` read text or a `Datetime`

## 3. Duration
- [x] 3.1 `S::Duration` is the Polars `Duration` alone: no unit in its head, no `Duration[ms]`; it is written and shown in ISO 8601 only
- [x] 3.2 Its literals are ISO 8601; `10s` and `+11:30` are a `Time`
- [x] 3.3 A difference of dates, clocks or datetimes is a `Duration`, and a sum with one keeps the type
- [x] 3.4 Its only format is `iso`; `%H`, `%M` and `%S` are a `Time`'s

## 4. The casts
- [x] 4.1 `.Duration()`: a `Time` to a `Duration`; an error, saying why, where finer than a microsecond or out of range
- [x] 4.2 `.Time()`: a `Duration` to a `Time` of seconds
- [x] 4.3 A date, clock or datetime beside a `Time` is an error whose help line says `.Duration()`

## 5. The inference
- [x] 5.1 An undeclared column of `10s`, `1ms`, `1ns` is a `Time` column, shown as `Length` is
- [x] 5.2 An undeclared column of `PT1H` is a `Duration` column, and of `+11:30` a `Time` column shown as clocks

## 6. Docs, examples and tests
- [x] 6.1 `docs/*` and `skill/omasheet/SKILL.md`: the three types and the casts
- [x] 6.2 `examples/*`, with every `.expected` regenerated
- [x] 6.3 A test for each requirement
