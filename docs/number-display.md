# Default number display

How numbers are shown in a column with no format.

| Rule | `Integer` | `Decimal` | `Float` | `Fraction` |
|---|---|---|---|---|
| Ordinary size | all digits: `1234567` | up to 3 places: `0.667·` | up to 3 places: `0.333·` | denominator ≤ 10000: `2 3/4`; otherwise as `Decimal` |
| Below 1 | n/a | 3 significant digits: `0.0000333·` | same as `Decimal` | `1/3`; otherwise as `Decimal` |
| Very small | n/a | below `1e-15`, e notation: `1e-17` | rounded to a fixed number of places first, so `2.5e-16` shows `0` | small denominator stays `n/d`; otherwise as `Decimal` |
| Large (≥ `1e15`) | e notation: `1e+30`, `1.235e+17·` | same | same: `1.235e+20·` | whole or large denominator: same; small denominator stays mixed: `3333333333333333 1/3` |
| Cut marker `·` | when digits are dropped | same | same | on decimal form only |
| Digit grouping (app) | 5+ digits: `12,345` | same, before the point | same | decimal form and whole numbers only, not `n/d` |
| Footer, when cut | full value | full value | full value | exact `n/d` |

- **Places:** below 1 with six or more zeros after the point, a number isn't cut and shows its digits: `0.0000000000025`.
- **`Decimal[n]`:** a declared scale shows `n` places (`.nf`) instead of these defaults.



## Number literal errors

What a number in a declared column says when the column's type cannot hold it.

| Cell | Error | Help |
|---|---|---|
| `1.5e-3` in `Integer` | `1.5e-3` is not an `Integer` | use `Decimal` or `Fraction` |
| `2.5e-16` in `Decimal` | `2.5e-16` has more places than `Decimal` keeps, which is 10 | use `Decimal[17]` or `Fraction` |
| `1e+30` in `Decimal` | `1e+30` is too large for `Decimal`, which holds 28 digits before the point | use `Fraction` |
| `1e+30` in `Integer` | `1e+30` is too large for `Integer`, which holds 64 bits: up to about 9.2e18 | use `Fraction` |

`Hex`, `Octal` and `Binary` give the same errors as `Integer`, with their own type name. A long plain integer past 64 bits gives the "too large" error too.
