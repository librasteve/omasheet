# Number display

[The laws of type](https://omasheet.org/type-laws/) set the rules: a number with no format is shown in full, in the literal form of its type. This page gives the detail: what each type shows with no format, what `general` does, and what a typed column says to a literal it cannot hold.

## With no format

| Type | Shown | Examples |
|---|---|---|
| `Integer` | every digit | `1234567` |
| `Fraction` | numerator over denominator, a whole one over 1 | `7/3`, `2/1` |
| `Decimal` | every digit, always with a point; a format, `Decimal[.2f]`, shows that many places | `0.333333333333333333`, `2.0`, `1.50` in `Decimal[.2f]` |
| `Float` | the fewest digits that give the same value back, in e notation | `1.5e0`, `1.2246467991473532e-16`, `Inf`, `NaN` |
| `Scientific` | e notation, two digits of uncertainty in brackets | `1.050(30)e1` |
| `Complex` | each part as a `Float`; a format, `Complex[.2f]`, shows both parts by it | `3e0+4e0i`, `3.00+4.00i` in `Complex[.2f]` |
| `Quantity` | the number as a `Float` or `Scientific`, the unit as a file writes it | `5.3e0kg`, `9.81e0m.s^-2` |
| `Percent` | every digit, as a `Decimal`; a format, `Percent[.1f]`, shows that many places | `41.6666666666666667%`, `12.5%`, `41.7%` in `Percent[.1f]` |
| `Currency` | the currency's places | `33.33USD` |

- A column of quantities with a unit says it once, in its head, `I [kg]`, and its cells are numbers.
- The app groups the whole part of an `Integer` and a `Decimal` by your locale's separator from five digits, `12,345`. A file does not.
- Where a shown value is not the whole of it, the app gives it in full in the bottom bar, and `omasheet eval --exact` does on the command line.

## general

`general` rounds numbers for reading. It is set on a column as [the file format](format.md#the-general-format) describes, and the range it shows without e notation is given in [the `general` lemma](https://omasheet.org/type-laws/#lemma-the-general-format-option). An import declares its `Integer`, `Decimal` and `Float` columns with it, and it can be cleared afterwards.

| Value | Shown as |
|---|---|
| More than 3 places | cut to 3 and marked, `12.346·` |
| A larger whole part | fewer places, to keep 5 significant digits: `123.46·`, `1234.6·`, and none from five digits, `12,675·` |
| Below 1 | 3 significant digits, `0.000100·` and `0.000000000000123·`; a number with few digits is whole, `0.0000000000001` |
| Very large or very small | e notation from `1e13` up and below `1e-13`, `1.235e13·`, `9.99e-14` |
| `Fraction`, denominator 10000 or less | mixed, `2 3/4` |
| `Fraction`, larger denominator | as a decimal, `0.000100·` |
| `Float` | the noise removed first: `sin(pi)` is `0·` and `100e0 * 1.1e0` is `110` |
| `Complex` | each part as above, marked once: `0+1.414i·` |
| `Scientific` | the uncertainty sets the digits: `10.50(30)` |
| Quantity, duration, money | the number as above, the mark after the unit: `1.571rad·`, `3.333m⋅s⁻¹·` |
| `Percent` | two places, marked where cut: `41.67%·`, and `12.5%` as it is |
| Anything else | as with no format |

A tie goes to the even digit, so `2.0625` is `2.062·`. A whole part of five digits or more is grouped by your locale's separator.

## Literals a typed column cannot hold

A typed column takes only [its own type's literal](format.md#types). The error says what the cell is, and the help gives an example of what to write instead.

| Cell | Column | Error | Help |
|---|---|---|---|
| `1` | `Decimal` | `1` is an `Integer` literal, not a `Decimal` | write e.g. `1.0` |
| `1/7` | `Decimal` | `1/7` is a `Fraction` literal, not a `Decimal` | write e.g. `1.5` |
| `1.5e-3` | `Integer` | `1.5e-3` is a `Float` literal, not an `Integer` | write e.g. `42` |
| `0.0000000000000000001` | `Decimal` | has more places than `Decimal` keeps, which is 18 | use `Fraction` |
| `100000000000000000000.0` | `Decimal` | is too large for `Decimal`, which holds 20 digits before the point | use `Fraction` |
| `10000000000000000000` | `Integer` | is too large for `Integer`, which holds 64 bits: up to about 9.2e18 | use `Fraction` |

A formula of the wrong type is an error too: `column I is Decimal, but this formula gives a Fraction`, with the help `to convert the result, write (...).Decimal()`.

---

Copyright (c) 2026 Stephen Roe. MIT licence.
