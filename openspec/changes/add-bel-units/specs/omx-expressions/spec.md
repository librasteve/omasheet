# omx-expressions

## ADDED Requirements

### Requirement: A ratio as a level and back

`x.dB()` and `x.Bel()` SHALL give the level of a ratio of powers, `10 log10` in decibels and `log10` in bels, and with `'amplitude'` of a ratio of amplitudes, twice as much. `L.ratio()` SHALL give the ratio of a level in bels or decibels, as a `Float`, with the same option. A ratio at or below zero, a quantity where a number is wanted, a value that is not a level and an option other than `'power'` or `'amplitude'` SHALL each be an error.

#### Scenario: Round trip

- **WHEN** `100.dB()`, `10.dB('amplitude')` and `20dB.ratio()` are evaluated
- **THEN** they are `20dB`, `20dB` and `100`
