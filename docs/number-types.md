# Choosing a number type

Omasheet has several kinds of number, and which one a value is decides how exact it is. This chapter is a map: what each is for, how they group, and what happens when they meet. What a column of each reads is in [the file format](format.md#types), how it is shown in [Number display](number-display.md), and how it calculates in [Expressions](expressions.md#numbers).

| Type | Group | Held as | Literal | Representations |
|---|---|---|---|---|
| `Integer` | ℤ | `i64` | `1` | `0xff`, `0o17`, `0b101` |
| `Fraction` | ℚ | numerator and denominator of any size | `1/7`, `2 3/4`; `<1/7>` in a formula | - |
| `Decimal` | ℚ | up to 38 digits at a [fixed scale](https://omasheet.org/type-laws/#lemma-decimal-scale) | `1.0` | `14.29%` |
| `Float` | ℝ | `f64` | `1e0` | - |
| `Scientific` | ℝ | two `f64`s | `1.01(01)e0`, `1 ± 0.01` | - |
| `Complex` | ℂ | two `f64`s | `3+4i` | - |

The group is the number system the type belongs to: ℤ the integers, ℚ the rationals, ℝ the reals and ℂ the complex numbers. A representation is the same kind of number written another way, with a type name of its own: `Hex`, `Rgb` (hex with six digits at least, `0x0000ff`, as CSS writes a color), `Octal`, `Binary` and `Percent`.

## Which to use

- **`Integer`** for counts, identifiers and anything whole. Written in hexadecimal, octal or binary it is still an `Integer`, shown the way it was written.
- **`Fraction`** when the answer has to be exact whatever it is: `1/3 + 1/6` is `1/2`, not `0.5000000000000001`. A mixed number such as `2 3/4` is the same value as `11/4`.
- **`Decimal`** for money and measurements written with a decimal point. `0.1 + 0.2 == 0.3` is true, because a `Decimal` is exact and a `Float` is not. A `Percent` is the same kind of number shown in hundredths.
- **`Float`** for what has a wide range, such as `1e-300` or `2 ** 0.5`. It trades exactness for range.
- **`Scientific`** for a measurement, where the uncertainty matters: `10 ± 0.1`. See [Constants and uncertainty](constants.md).
- **`Complex`** for `3+4i`, where an answer has a real and an imaginary part.

Other types are not numbers in this sense but sit beside them: `Quantity` and its kinds, a number with an SI unit (see [Units and dimensions](units.md)); `String`; `Boolean`; and the dates and times.

## When types meet

An operation gives the least number system that holds both of its operands, and the more [*infectious*](https://omasheet.org/type-laws/#notes) type wins. Reading the types in the table from the top, each is more infectious than the one above it:

```text
> 1 + 1/2
3/2
> 1.5 + 1/2
2.0
> 2 ** 0.5
1.4142135623730951e0
> 0xff + 1
256
```

| | `1` | `1/1` | `1.0` | `1e0` | `10.5(3)` | `3+4i` | text |
|---|---|---|---|---|---|---|---|
| `1` | `Integer` | `Fraction` | `Decimal` | `Float` | `Scientific` | `Complex` | any |
| `1/1` | `Fraction` | `Fraction` | `Decimal` | `Float` | `Scientific` | `Complex` | any |
| `1.0` | `Decimal` | `Decimal` | `Decimal` | `Float` | `Scientific` | `Complex` | any |
| `1e0` | `Float` | `Float` | `Float` | `Float` | `Scientific` | `Complex` | any |
| `10.5(3)` | `Scientific` | `Scientific` | `Scientific` | `Scientific` | `Scientific` | `Complex` | any |
| `3+4i` | `Complex` | `Complex` | `Complex` | `Complex` | `Complex` | `Complex` | any |
| text | any | any | any | any | any | any | `String` |

The same joins give an [undeclared column](https://omasheet.org/type-laws/#law-4-typed-columns-are-strict) its type from its cells.

- `Integer`, `Fraction` and `Decimal` are the exact types. Once a `Float`, a `Scientific` or a `Complex` is in the calculation, the answer is that type, however exact the rest was.
- A quotient of two `Integer`s is a `Fraction`, or an `Integer` where it divides exactly.
- A power with a whole exponent is exact, and one with any other, such as `2 ** 0.5`, is a `Float`, as are the trigonometric, exponential and logarithmic functions.
- A `Scientific` beside a `Complex` is a `Complex`, and the uncertainty is dropped: there are no uncertain complex numbers, and the app says `uncertain complex not supported`.
- A `Complex` has no order, so it cannot be compared with `<` or sorted, but `==` and `!=` compare both parts exactly.

Representations join like this: two values shown the same way keep it, so `Hex` + `Hex` is a `Hex`, and `Percent` + `Percent` a `Percent`. Any other mix gives the plain type, so `Hex` + `Binary` is an `Integer` and `Percent` + `Fraction` a `Decimal`.

## Converting

A conversion is a method named for the type you want: `x.Integer()`, `x.Decimal()`, `x.Fraction()`, `x.Float()`, `x.Complex()`, `x.Percent()`. `(1/8).Decimal()` is `0.125`. A typed column [does not convert for you](https://omasheet.org/type-laws/#law-4-typed-columns-are-strict), so this is how a result gets the type its column declares. A conversion that loses exactness, such as `x.Float()`, is the one place a value leaves the exact types on purpose, so it is the call to look for when a result is not as exact as it should be. [Expressions](expressions.md#converting) has the table.
