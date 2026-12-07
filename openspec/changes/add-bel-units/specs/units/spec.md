# units

## ADDED Requirements

### Requirement: Levels in bels and decibels

The unit `Bel` and its tenth `dB` SHALL be units of a dimension of their own, `Level`, whose kind is `Level` with `dB` as its preferred unit. Levels SHALL be added, subtracted, scaled by a number and converted to each other, and a level SHALL NOT be read as a plain number.

#### Scenario: Adding levels

- **WHEN** `3dB + 3dB` and `(5dB).to('Bel')` are evaluated
- **THEN** they are `6dB` and `0.5Bel`

## MODIFIED Requirements

### Requirement: Prefixes of the bit and the byte

The bit and the byte SHALL take the binary prefixes and the SI prefixes from kilo up, and no smaller, so that `dB` is the decibel and not a deci-byte.

#### Scenario: No milli-byte

- **WHEN** `5mB` is written
- **THEN** it is an error, and `5kB` is five thousand bytes
