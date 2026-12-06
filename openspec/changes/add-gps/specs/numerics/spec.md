# numerics

## ADDED Requirements

### Requirement: A large Fraction in e notation

A `Fraction` whose digits do not fit the display SHALL be shown, in the `general` format, in e notation from its exact significant digits, and the cut SHALL be marked with `·`. Where the display ends in `·` the message bar SHALL give the exact value.

#### Scenario: One past a power of ten

- **GIVEN** the `Fraction` 10^50 + 1
- **WHEN** it is shown in `general`
- **THEN** the display ends in `·`
- **AND** the message bar shows the exact value
