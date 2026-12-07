# Tasks: Bel and decibel units

## 1. The units
- [x] 1.1 `Base::Level` in `dim.rs`, `Bel` (base, prefixable) and `dB` (a tenth of a bel) in `units.yaml`, the kind `Level` with `dB`
- [x] 1.2 `Prefixable::Data` for `b` and `B`: the binary prefixes and the SI ones from kilo up, so `dB` is not also a deci-byte
- [x] 1.3 `Bel` and `dB` in the Physical group of `menu.txt` and `unit-groups.txt`

## 2. The language
- [x] 2.1 `x.dB()`, `x.Bel()` with an optional `'power'` or `'amplitude'`
- [x] 2.2 `L.ratio()` with the same option
- [x] 2.3 A ratio at or below zero, a plain number wanted, a level wanted, an unknown option: each an error that says so

## 3. Tests, docs, example
- [x] 3.1 `tests/units.rs`: adding, converting, `dB`/`ratio` round trips, the errors, `5mB` refused
- [x] 3.2 `docs/expressions.md`, the skill, a `Levels` sheet and two rows in `examples/units.omx`
- [ ] 3.3 Reference levels, `dBm`, `dBW`, `dBV`, and the neper (a later change)
