# units

## MODIFIED Requirements

### Requirement: Degrees hold a Decimal

An angle in degrees with no uncertainty SHALL hold an exact `Decimal`, as money does. `+`, `-`, `*`, `/` by a number and `==` of such angles SHALL be exact, and it SHALL be shown as a decimal, not in an exponent. An angle in any other unit, and an angle with an uncertainty, SHALL stay a `Float`, so a conversion to radians and back is not exact. `sin`, `cos`, `tan` and `dms` SHALL take one as any angle.

#### Scenario: Exact degrees

- **WHEN** `51.5074° + 1°` and `51.5074° == 51.5074°` are evaluated
- **THEN** they are `52.5074°` and `true`

#### Scenario: Shown as a decimal

- **WHEN** `20°` is displayed
- **THEN** it is `20°`, not `2e1°`
