# Proposal: Bel and decibel units

## Why

A level, in decibels, is how sound, signal gain, attenuation and noise are quoted, and until now `5dB` was not a unit: it was an error. A level is the logarithm of a ratio, so it is not a plain number with a factor, and it cannot be a dimensionless unit either, because a result with no dimension collapses to a plain number and `3dB` would lose its unit.

## What Changes

- **units**: ADDED. A base dimension `Level`, the unit `Bel`, and `dB` as a tenth of it, in the Physical group of the metric units. The kind `Level` has the preferred unit `dB`. Levels add and subtract, are scaled by a number, and convert to each other, `5dB.to('Bel')`.
- **units**: MODIFIED. The bit and the byte take the SI prefixes from kilo up and the binary ones, but no longer deci, centi, milli and below. `B` is the byte, so a deci-byte would read as the decibel; the registry refuses a symbol that two readings share. A new `data` kind of prefixable unit says so.
- **omx-expressions**: ADDED. `x.dB()` and `x.Bel()` make a level from a ratio of powers, `10 log10`, or with `'amplitude'` of amplitudes, `20 log10`. `L.ratio()` and `L.ratio('amplitude')` give the ratio back as a `Float`. A ratio at or below zero is an error.
- Not in this change: a level against a reference, `dBm`, `dBW`, `dBV`, `dB SPL`, and the neper.

## Impact

- `vendor/siquant`: `Base::Level` in `dim.rs`; `Prefixable::Data` in `registry.rs` and `parse.rs`; `Bel`, `dB`, the `data` prefixes in `units.yaml`; the `Level` kind; `menu.txt`
- `omasheet-omx`: `Func::Db`, `Func::Bel`, `Func::Ratio` in `ir.rs`, `check.rs`, `funcs.rs`
- `omasheet-engine`: `quantity::level` and `quantity::ratio`, and `eval.rs`
- `unit-groups.txt`, `docs/expressions.md`, `skill/omasheet/SKILL.md`, `examples/units.omx`
