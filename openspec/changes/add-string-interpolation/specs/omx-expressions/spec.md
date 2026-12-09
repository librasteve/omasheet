# omx-expressions

## ADDED Requirements

### Requirement: Template strings

A string in backticks SHALL be a template: its text, and the value of each expression written between `{` and `}`, joined. An expression SHALL be read in the context of the formula it is in. A text value SHALL go in as it is, an empty value as no text, and any other value as `String()` writes it, exact and not rounded or put in a locale. `\{`, `\}`, `` \` ``, `\\`, `\n` and `\t` SHALL be the characters they name. A `{` that is not closed, a `}` with no `{` before it, an empty or wrong expression, and any other escape SHALL be errors at the place of the mistake. Where a part is a vector the result SHALL be a vector of text, a scalar beside it repeated. A single-quoted string SHALL read `{` and `}` as it does now.

#### Scenario: A value in text

- **GIVEN** the expression `` `hi I am {6 * 7}` ``
- **WHEN** it is evaluated
- **THEN** the result is `hi I am 42`

#### Scenario: Values are written exactly

- **GIVEN** `` `{5kg} {1/3} {<1.5,2.5>}` ``
- **WHEN** it is evaluated
- **THEN** the result is `5kg 1/3 1.5,2.5`

#### Scenario: A column

- **GIVEN** a column formula `` `{Qty} x {Name}` ``
- **WHEN** the sheet is calculated
- **THEN** each row has its own text

#### Scenario: A brace that is only text

- **GIVEN** `` `\{a\}` ``
- **WHEN** it is evaluated
- **THEN** the result is `{a}`

#### Scenario: A mistake

- **GIVEN** `` `a {1` ``
- **WHEN** it is checked
- **THEN** it is an error that the `{` is never closed, at its place

### Requirement: concat

`concat(a, b, …)` SHALL write its arguments as a template does and join them. It SHALL take one argument or more.

#### Scenario: Joined

- **GIVEN** `concat('a', 1, 'b')`
- **WHEN** it is evaluated
- **THEN** the result is `a1b`
