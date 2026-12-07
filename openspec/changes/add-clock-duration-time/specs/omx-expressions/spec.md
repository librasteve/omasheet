# omx-expressions

## ADDED Requirements

### Requirement: Casts between Clock, Duration and Time

`.Duration()` SHALL cast a `Time` to a `Duration`, and be an error where it has a part finer than a microsecond or is longer than a `Duration` holds. `.Time()` SHALL cast a `Duration` to a `Time` of seconds. `.Clock()` SHALL read text or a `Datetime` as a `Clock`.

#### Scenario: Time to Duration

- **GIVEN** `(90min).Duration()`
- **WHEN** it is evaluated
- **THEN** the result is the `Duration` `PT1H30M`

#### Scenario: Too fine

- **GIVEN** `(1ns).Duration()`
- **WHEN** it is evaluated
- **THEN** the result is an error that says a `Duration` is exact to the microsecond

#### Scenario: Duration to Time

- **GIVEN** `PT1H30M.Time()`
- **WHEN** it is evaluated
- **THEN** the result is `5400s`

### Requirement: Dates with a Duration or a Time

A `Date`, `Clock` or `Datetime` plus or minus a `Duration` SHALL be of the same type. Beside a `Time`, and a `Duration` beside a `Time`, it SHALL be an error whose help line says `.Duration()`. A quotient of two `Duration` values SHALL be a number.

#### Scenario: A date and a Time

- **GIVEN** `2025-01-31 + 3h`
- **WHEN** it is evaluated
- **THEN** the result is an error whose help says `(3h).Duration()`
