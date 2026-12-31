# Expressions (OMX)

See [OMX in brief](omx.md) for the grammar. Try any of these with `omasheet eval [file.omx] '<expression>'`.

## Numbers

Arithmetic is exact: `1/3 + 1/6` is `1/2`, `0.1 + 0.2` is `0.3`, and integers
do not overflow. `x.Float()` gives a floating-point `Float`. Which type an
operation gives is in [Choosing a number type](number-types.md#when-types-meet),
and how a result is shown in [Number display](number-display.md).

No exact number is a division by zero, so that gives a `Float`: `1/0` is `Inf`,
`-1/0` is `-Inf` and `0/0` is `NaN`. So does a function at the
edge of its domain: `ln(0)` is `-Inf`. Past the edge a real argument gives the principal
`Complex` (see Complex numbers): `sqrt(-1)` is `0+1i`. They are written as they are shown,
`Inf`, `-Inf` and `NaN`, in a formula or a cell; the text is in quotes,
`'Inf'` in a formula and `"Inf"` in a cell. A `NaN` is ordered greatest and equal to itself, so `NaN == NaN` is
true, a `NaN` sorts last, and the largest of a column holding one is the
`NaN`. That is a dataframe's rule rather than IEEE's, where a `NaN` equals
nothing at all: it is kept so that a column of floats gives the same answer
whichever works it out. To ask whether a value is one, `is_nan(x)`; an
empty cell is a missing value rather than a `NaN`, so `is_nan` of one is
empty and `is_null` is what answers for it.

A `Decimal` is a Polars `Decimal(38, 18)`: 38 digits, 18 of them after the
point, whatever its column ([Decimal scale](https://omasheet.org/type-laws/#lemma-decimal-scale)).
A sum is exact, and a product, a quotient or a mean is rounded once to
eighteen places, a tie to even. So `1.0/3 * 3` is `0.999999999999999999`, and
`2.0/7 + 3.0/7` is not `5/7`; for those, use a `Fraction`, which is what a
quotient of whole numbers is: `1/3 * 3` is `1`.

How many places a column shows is its format, `Decimal[.2f]`, and changes only
what is shown: the value keeps all of them. A cell written with more than
eighteen places is refused in a `Decimal` column. What does not fit a
`Decimal` is a `Fraction`: a result with more than 20 digits before the point,
or a decimal written with more than eighteen places, is the exact rational it
comes to, never an error. `10**100 * <1/10>**80` is `100000000000000000000`.
To round to cents, say so: `round(Price * Qty, 2)`.

### Rounding

Polars' defaults to round-to-nearest, ties-to-even for Float (binary) and Decimal types. Omasheet does that too, including for Fractions. This is what Rust uses for `f64` arithmetic and conversions, but the Rust `f64::round()` method is the exception: it rounds ties away from zero. Omasheet offers the `round_ties_away()` variation of the `round()` function if that's what you want.

A tie is a value exactly half way between two results, for example `0.125` to two places (and not `0.1250001`, which is simply nearer one of them). A tie goes to the even digit ("banker's rounding") for a `Decimal`, a `Percent`, a quotient, a product that has to fit eighteen places, a conversion to fewer places, a `Fraction` turned into a `Decimal`, and in what is displayed. So `0.125` to two places is `0.12` and `0.375` is `0.38`. The same holds when Polars calculates the column (see Calculated in Polars).

A number shown by a column's format, `'.2f`, or by `.fmt()`, is rounded the same way, which is what C's `printf` does. So `Decimal[.2f]` shows `0.125` as `0.12` and `0.375` as `0.38`, and `2.675` as `2.68`. A `Float` is shown from its binary value, which is rarely a tie: `2.675` as a `Float` is a little below it, and is shown as `2.67`, as `printf` shows it. Showing does not change the value, which the cell editor, the file and `--exact` hold in full.

`round(x)` and `round(x, n)` of a `Decimal` follow Polars: a tie goes to the even digit, so `round(2.5)` is `2.0`, `round(3.5)` is `4.0`, `round(0.125, 2)` is `0.12` and `round(2.785, 2)` is `2.78`. A `Float` does the same, `round(2.5e0)` is `2e0`, from its binary value, and so does a `Fraction`: `round(<5/2>)` is `2`.

`round_ties_away(x)` is the tie away from zero for every type: `round_ties_away(2.5)` is `3` and `round_ties_away(-2.5)` is `-3`.

To round a value, use `round(x, n)`: for a `Decimal` it ties the same way `.2f` shows, and it changes the value in the file, whatever the column shows. A shown total of shown prices can still differ by a cent from the sum of what was shown: sum the rounded values, `Price.round(2).sum()`, when the shown ones must add up.

A `Percent` is an decimal number shown as so many in a hundred: `20%` is `0.20`, rounded
at two decimal places (`20.25%`).

### Combining

A quotient of whole numbers is a `Fraction`, exact whether or not it would end
as a decimal, `7 / 4` is `7/4`; where it divides exactly it is an `Integer`,
`4/2` is `2`. A quotient with a decimal as argument to a division
operator produces a `Decimal`: `7.0 / 4` is `1.75`.

`x.Fraction()` is the fraction of the number `x` is: `3/2` for `1.5`, and for a
decimal quotient the fraction of what it was rounded to, so `(1.0/7).Fraction()`
is `142857142857142857/1000000000000000000`, where `1/7` is a seventh. A
fraction beside a whole number or another fraction is a fraction, worked out
exactly: `<1/7> * 7 == 1` is true. Beside a `Decimal` or a `Percent` it is a
`Decimal`, rounded to its places, so `<1/3> + 0.25` is `0.583333333333333333`.
Beside a `Float` it is a `Float`. A space goes before an angle-bracket fraction
that follows a `+`, since `+<` is a shift.

A column of fractions is the engine's: no dataframe has a dtype for a
rational, so it is not lowered (see [Down a column](#down-a-column)), and a
write to Parquet or a workbook puts it in as text or the nearest double.

Two percentages give a percentage: `20% + 5%` is `25%`, and so are their
sum, average, least and greatest. A percentage with any other number gives
the plain number: `100 * 20%` is `20`, `1 + 20%` is `1.2`, and `20% == 0.2`
is true. To show a result as a percentage, declare its column `Percent` or
write `x.Percent()`.

`a % b` is what is left over when `a` is divided by `b` in whole steps down,
so it has the sign of `b`, as a workbook's `MOD(a, b)` does: `7 % 3` is `1`,
`-7 % 3` is `2`, `7 % -3` is `-2` and `7.5 % 2` is `1.5`. It binds as `*`
and `/` do. A `%` straight after a number is a percentage (`20%`), so a
remainder is written with spaces round it. A number is divisible by another
when the remainder is zero: `x % 3 == 0`. Exact numbers stay exact, and
`x % 0` is `NaN`, as `0/0` is. A workbook export writes `MOD(a, b)`.

A quotient is taken where a whole number is wanted, `[1, 2, 3][4/2]`, and
reported there if it is not whole, `5/2`.

A power with a whole exponent is exact; with any other, `2 ** 0.5`, it is a
`Float`, as `sqrt(2)` is.

`+ - * / **`, `== != =~= < > <= >=`, `and or not`, `in`, and `a // b` (b when a
is empty). `if c then a else b`.

`c ?? a !! b` is the same as `if c then a else b`, written as Raku writes its conditional. It binds more loosely than `or`, so the condition is everything before `??`: `x > 0 and y > 0 ?? 'both' !! 'not both'`. Unlike Raku, where `and` and `or` are looser still, there is no need for brackets around a condition joined by them. It nests to the right, `a ?? 1 !! b ?? 2 !! 3`, and the `!!` is required.

Comparisons chain, as in Raku: `0 < x <= 10` is `0 < x and x <= 10`, and
`a < b < c < d` tests each pair in turn. `in` takes one side each.

`==` on two `Float` values is exact, so `sin(pi) == 0` is false. `a =~= b` is Raku's approximate equality: true when `a` and `b` differ by less than 1e-15 of the larger of them (or by less than 1e-15 where one is zero), so `sin(pi) =~= 0` and `pi * 1rad =~= 180°` are true. It takes numbers, `Complex` values and quantities (the right side is read in the unit of the left), ignores any uncertainty, and leaves `==` exact: it is the one comparison that has a tolerance.

A string in a formula is in single quotes: `Name // 'Unknown'`, with `\'`,
`\\`, `\n` and `\t` as its escapes. Double quotes are for text in a table
cell, `"2 * 3 * 4"`, so code and text are told apart at a glance; a formula
with a double-quoted string is an error that shows the single-quoted one.
Everything outside a table cell is code: a column's formula, a `const`, a
cell's `= …`, `dataframe['sales.parquet']`, `from 'Units/Boxes Sold'`, and
`{{ }}` and `omx` blocks in Markdown. In a number format, the `'` that
groups digits is escaped: `'%\'.2f'`.

An empty cell in a comparison or a sum gives an empty answer: anything done
with a missing value is missing. `and` and `or` are the exception, and they
read an empty cell as an unknown rather than as a gap: an unknown that
cannot change the answer does not decide it. So `false and` is false and
`true or` is true whatever is on the other side, empty cell included, while
`true and` and `false or` an empty cell are empty, as is `not` of one. This
is the rule a dataframe and SQL both use, and it is kept for the reason the
`NaN` ordering above is kept — so that a column gives the same answer
whichever works it out. Where the answer should be false rather than empty,
`a // false` says so.

### Bitwise

On whole numbers, written as Raku writes them: `a +& b`, `a +| b` and
`a +^ b` are and, or and xor of their bits, `+^a` is the complement, and
`a +< n` and `a +> n` shift `a` left and right by `n` bits. `and`, `or` and
`not` stay Boolean. `+&`, `+<` and `+>` bind as `*` does and `+|` and `+^`
as `+` does, so a flag test needs no brackets: `Mode +& 0o100 == 0o100`. A
`+` and its symbol are one operator only with nothing between them: `a + ^5`
is still a sum and a range.

The numbers are 64-bit two's complement. `+^0xff` is `0xffffffffffffff00`,
and `+>` fills with the sign, so `-16 +> 2` is `-4`. A shift of less than 0
or more than 63 bits is an error, and so is a `+<` that leaves 64 bits.
Two numbers of one base give that base and a mix an `Integer`:
`0xF0 +& 0x3C` is `0x30` and `0xF0 +& 60` is `48`; a shift keeps the base
of the number it shifts. Anything but a whole number is an error, `true +& 6`
included. In a table, a `+|` in a cell that starts with `=` stays in the
cell. An XLSX Workbook export writes the values of these formulas.

### Repeating and joining: `xx` and `++`

`a xx n` is `a`, `n` times over, as Raku writes it, and `a ++ b` is `a` and then `b`. Each side may be a value, a vector or a range, and a vector or a range is laid out value by value, so the result is one flat vector.

| Written | Gives |
|---|---|
| `'Q' xx 3` | `['Q', 'Q', 'Q']` |
| `[1, 2] xx 3` | `[1, 2, 1, 2, 1, 2]` |
| `(1..3) xx 2` | `[1, 2, 3, 1, 2, 3]` |
| `[1, 2] ++ 0 xx 2` | `[1, 2, 0, 0]` |
| `Sales.Month.head(2) ++ ('' xx 2)` | two months, then two empty texts |

`xx` binds more loosely than `+` and `++` more loosely than `xx`, and a range more loosely than both: `1 + 1 xx 3` is `[2, 2, 2]`, and `(1..3) xx 2` needs its brackets. The left of `xx` is worked out afresh each time, as in Raku, so `(1..6).roll() xx 4` is four rolls of a die rather than one roll four times. The count is a whole number, 0 or more; 0 gives an empty vector. `++` joins values that mix as a vector's do, so `[1] ++ 'a'` is an error.

A cell holds one value, so in a cell a vector made this way is aggregated, `(1 xx 3).sum()`. A computed column's formula is different: one that gives a whole vector or a range, and reads no row of its own, fills the column from the top, `Flag := 'Q' xx 6` (see the [format](format.md#sheets)). In a table, `xx N` after a row repeats the row.

## Converting

The name of a type converts to it, written `x.Integer()` or `Integer(x)`, with the brackets: `x.Integer` is an error. A
vector is converted value by value.

| Written | Gives |
|---|---|
| `x.Integer()` | a whole number: `19.99` gives `19`, `-19.99` gives `-19` |
| `x.Decimal()` | the same number as a decimal: `(1/8).Decimal()` is `0.125`, `(1/3).Decimal()` is `0.333333333333333333` |
| `x.Percent()` | the same number as a percentage: `0.4` gives `40%`, `5/12` gives `41.67%` |
| `x.Float()` | a floating-point number; of a `Complex`, its real part, where its imaginary part is zero, and otherwise an error |
| `x.Complex()`, `Complex(re, im)` | a complex number from a real one, or from two |
| `x.GPS()`, `GPS(lon, lat)` | a `GPS` point from text such as `'-0.1,51.5'`, or from a longitude and a latitude, as numbers or angles in degrees, and for the types of three and four parts an altitude in metres and a measure; see the `GPS` type in [the file format](format.md) |
| `x.split()`, `join('Type', parts…)` | the parts of a value as a vector, and a value made from them: a point (longitude, latitude, altitude, measure as it has them), a `Complex` (re, im), a `Datetime` (a `Date` and a `Clock`), a `Fraction` (numerator, denominator), a `Quantity` (value, uncertainty, unit) and a `Color` (lightness, chroma, alpha, hue); a `String` is split at a delimiter, `'a,b'.split(',')` giving `['a', 'b']`, and `join('String', ',', parts…)` is the inverse, giving one `String`: each part is a piece or a vector of pieces, so `join('String', ',', 'a,b'.split(','))` is `a,b` |
| `x.Color()`, `Color(text)`, `oklch(l, c, h)` | a `Color` from CSS text, or from its OKLCH parts; see the `Color` type in [the file format](format.md) |
| `x.String()` | any value as text, written the way a file writes it |
| `x.Boolean()` | `false` for zero, `true` for any other number |
| `x.Date()`, `x.Clock()` | that half of a `Datetime` |
| `x.Datetime()` | a `Date` at midnight |

Text is read the way a cell is: `'42'.Integer()` is `42`, `'20%'.Decimal()` is `0.2`,
`'2025-01-31'.Date()` is that date, and `'abc'.Integer()` is an error. `true.Integer()` is
`1`. To round rather than drop the fraction, use `round(x)`; `round(x, 2)`
rounds to two decimal places. For the nearest hundred, divide, round and
multiply back: `round(x / 100) * 100`.

Which type converts to which, `=` being the type itself:

| From ↓ / To → | Int | Hex/Rgb/Oct/Bin | Frac | Dec | Pct | Float | Sci | Cplx | Bool | Str | Date | Clock | Datetime | Duration | Time | Color |
|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| **Integer** | = | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |  |  |  | ✓ | ✓ | ✓ |
| **Hex/Rgb/Oct/Bin** | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |  |  |  | ✓ | ✓ | ✓³ |
| **Fraction** | ✓ | ✓ | = | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |  |  |  |  | ✓ |  |
| **Decimal** | ✓ | ✓ | ✓ | = | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |  |  |  | ✓ | ✓ |  |
| **Percent** | ✓ | ✓ | ✓ | ✓ | = | ✓ | ✓ | ✓ | ✓ | ✓ |  |  |  | ✓ | ✓ |  |
| **Float** | ✓ | ✓ | ✓ | ✓ | ✓ | = | ✓ | ✓ | ✓ | ✓ |  |  |  | ✓ | ✓ |  |
| **Scientific** |  |  |  |  |  | ✓ | = | ✓ |  | ✓ |  |  |  |  | ✓ |  |
| **Complex** | ✓¹ | ✓¹ | ✓¹ | ✓¹ | ✓¹ | ✓¹ |  | = | ✓ | ✓ |  |  |  |  |  |  |
| **Boolean** | ✓ | ✓ | ✓ | ✓ |  | ✓ | ✓ | ✓ | = | ✓ |  |  |  |  |  |  |
| **String** | ² | ² | ² | ² | ² | ² | ² | ² | ² | = | ² | ² | ² | ² | ² | ² |
| **Date** |  |  |  |  |  |  |  |  |  | ✓ | = |  | ✓ |  |  |  |
| **Clock** |  |  |  |  |  |  |  |  |  | ✓ |  | = |  |  |  |  |
| **Datetime** |  |  |  |  |  |  |  |  |  | ✓ | ✓ | ✓ | = |  |  |  |
| **Duration** |  |  |  |  |  |  |  |  |  | ✓ |  |  |  | = | ✓ |  |
| **Time** |  |  |  |  |  |  |  |  |  | ✓ |  |  |  | ✓ | = |  |
| **Color** | ✓ | ✓³ |  |  |  |  |  |  |  | ✓ |  |  |  |  |  | = |

¹ only if the imaginary part is zero · ² if the text reads as that type · ³ as `0xrrggbb`, no alpha; from `Color` it is `.Rgb()` or `.Hex()` only, not `.Octal()` or `.Binary()`

## Template strings

A string in backticks, `` `hi I am {Name}` ``, writes the value of an expression into its text where `{}` is. What is between the braces is any expression, in the context of the formula: in a column's formula a column is this row's value, and a template may hold another. A text goes in as it is, without quotes, and any other value as `String()` writes it, exact and the same wherever it is read: `` `{5kg} {1/3} {<1.5,2.5>}` `` is `5kg 1/3 1.5,2.5`. Nothing is rounded or put in a locale, so a format is asked for with `fmt`, `` `{Price.fmt('.2f')} each` ``. An empty value is no text, and an error in a part is an error in the cell. A part that is a column makes a column of text, and a scalar beside it is repeated.

`\{` and `\}` are braces that are only text, and `\`` a backtick, with `\\`, `\n` and `\t` as in a string in single quotes. A line break in a template, and the indent after it, is layout and not text, so a long one can be laid out over lines; `\n` is a newline that is text. A single-quoted string takes `{` as it is, so nothing already written changes. A template is the function `concat`, which takes its parts as arguments and writes them the same way: `concat('n=', 5)` is `n=5`. Because a quantity is written with its unit, a bare number of an angle is `(Where.lat() / 1°)`: `` `mlat={Where.lat() / 1°}` ``. Unlike other text a formula makes, a template's text is read as Markdown where it is shown, so it can build a link: `` `[map](https://www.openstreetmap.org/?mlat={Where.lat() / 1°}&mlon={Where.lon() / 1°})` ``.

## Scientific numbers

A measurement carries an uncertainty, a standard deviation. `10 ± 0.1` is `10`
with an uncertainty of `0.1`, and `10.5(3)` is the
concise form physics and chemistry tables use, where the digits in brackets
are the uncertainty in the last places shown: `10.5 ± 0.3`. An exponent after
the brackets scales both, so `7.297_352_5643(11)e-3` is the fine-structure
constant with its uncertainty. The digits in brackets are digits only, with no
space before them. `±` binds more tightly than any other operator, a power
included, so `10 ± 0.1 ** 2` is `(10 ± 0.1) ** 2` and `10 ± 0.1 * 2` is
`20 ± 0.2`; each side is a single plain number, name or bracketed
expression, and the uncertainty is not negative.

An uncertain value carries its uncertainty through `+ - * /`, `**` and the
math functions, to first order and treating the operands as independent: a
sum combines the absolute uncertainties, and a product or quotient the
relative ones, in quadrature. A number with no uncertainty has an uncertainty
of zero.

```
(10 ± 1) + (20 ± 2)        3.00(22)e1     the uncertainty is √5, not 3
(10 ± 0.1) * 2             2.000(20)e1
sin(0.5 ± 0.01)            4.794(88)e-1
ln(100 ± 1)                4.605(10)e0
(10 ± 1) - (10 ± 1)        0.0(14)e0      independent, even when they are the same cell
```

Operands are independent even when they are the same value: `x - x` is `0 ± √2σ`, not exactly `0`, and `x / x` is `1 ± √2σ/x`, because Omasheet does not track which measurements a value came from. A cell reference is read as another measurement of the same quantity. To cancel an identity, write it out before the uncertainty is added, as `0 ± 0` or `1`, or use the same value once, as `2 * x` rather than `x + x` (`2 * x` is `2σ`; `x + x` is `√2σ`).

`sum` and `mean` carry the uncertainty; `min` and `max` give the value they
chose with its own; `std`, `var` and the other spreads work on the values
alone. A comparison and a sort use the values. A first-order answer is poor
where the uncertainty is large beside the distance to the edge of a
function's domain, as `ln(0.1 ± 0.5)`.

Each side of `±` may be a column, so two columns make a measurement: with `Value` and `Sigma` columns, `Measure := Value ± Sigma` is a `Scientific` for each row. The same joins quantities, `Weighed := Weight ± Tolerance` with `5kg` and `100g` gives `5.00(10)e3g`, in the unit of the left side (`examples/types.omx`, the `Joined` sheet).

A column's format, in brackets after its type, is a number format as a `Float` takes (see [the file format](format.md)), with `±` before it for `value ± uncertainty`: `f` for a number of places, `e` for an exponent, `g` for whichever reads better, and the flags `+`, space, `0`, `-`, `'` and a width. `Length : Scientific[e-3]` puts every value of the column at one exponent, `Scientific[.4f]` gives them all four places, so that the brackets stand in line, `Scientific[±]` shows each as `11.000 ± 0.082`, and `Scientific[±.2e]` as `(1.21 ± 0.03)e-2`. What a format does
not name is worked out for each value from its own uncertainty. A value with
no uncertainty keeps every digit it has under a format, with `(0)` for an
uncertainty. `examples/uncertainty.omx` shows them side by side.

There are no uncertain complex numbers. A `Scientific` beside a `Complex`
becomes a `Float` and the calculation goes on with a `Complex`; the app
says `uncertain complex not supported` in amber in its bottom bar while the
cell is selected. A `Scientific` goes to a `Float` with `x.Float()`, which keeps
the value alone.

## Units

A number followed at once by an SI unit is a quantity: `5kg`, `300cm`,
`9.81m.s^-2`, `20°C`. The number is any number a `Scientific` is, so
`10.5(3)e-3kg` has its uncertainty, and `5kg ± 100g` is a quantity with one.
A unit of more than one term is joined with `.`, each term with an optional
`^` and a whole exponent: `kg.m^2.s^-2`. There is no space and no `/`; a
negative exponent is `m.s^-1`. Only metric units are written in a cell: the
symbols `g m s A K mol cd`, the named units `Hz N Pa J W C V F Ω S Wb T H Bq Gy
Sv kat` and `°C`, each with an SI prefix from `q` to `Q`, `kg`, `mm`, `μs`,
`GHz`, and the non-SI units the metric system uses: `l` (litre, also `L`), `t` (tonne), `kt` and `Mt` (kilo- and megatonne, as the tonne takes no prefix), `ct` (carat, 200 mg), `ha` (hectare), `are`, `barn`, `bar`, `atm`, `torr`, `eV`, `cal` (4.184 J), `Wh` (3600 J), `mhp` (the metric horsepower, 735.49875 W), `gsm` (a gram per square metre), `nit` (a candela per square metre, the kind `Luminance`), `Da` (dalton), `min`, `h`, `d`, `wk` and `yr` (the Julian year) for time, `au`, `ly`, `ld`, `pc`, `Å` and `nmi` for length, `kn` (knot), `gon`, `rev` and `rpm` (an angular speed) for angle, `rem`, `Ci` and `R` for radiation, `Jy` (jansky), `tog` and `sverdrup`. All but `t`, `kt`, `Mt`, `ha`, `are`, `ct`, `au`, `ld`, `Å`, `nmi`, `kn`, `atm`, `mhp`, `gsm`, `gon`, `rev`, `rpm`, `tog`, `sverdrup`, `min`, `h`, `d` and `wk` take prefixes: `ml`, `kWh`, `keV`, `kcal`, `kpc`, `Mly`, `Gyr`, `mbarn`, `mCi`, `mJy`. A symbol is case-sensitive, and `ºC`, `µ` and the ohm sign are read as `°C`, `μ` and `Ω`; `u` is read as the prefix `μ`, so `5um` is `5μm`. The imperial and US units are there too, and none of them takes a prefix: `in`, `ft`, `yd`, `mi`, `fur`, `ftm`, `chain`, `rod`, `thou`, `pica` and `point` for length, `oz`, `lb`, `st`, `cwt`, `ton`, `lton`, `gr`, `ozt`, `dwt` and `slug` for mass, `ac` (acre), `gal`, `qt`, `pt`, `cup`, `floz`, `tbsp`, `tsp`, `bbl` (the 42-gallon oil barrel), `impgal`, `imppint` and `cord` for volume, `mph`, `fps`, `lbf`, `ozf`, `psi`, `btu`, `therm`, `hp` (the mechanical horsepower) and the temperature scales `°F` and `°R`. Each is an exact multiple of an SI unit, `1ft` is `0.3048m` and `1gal` is the US gallon, 3.785411784 l, and `212°F` is `100°C`. The unit picker has a button for each sector, `Metric`, `Non-Metric`, `Currency` and `All`, and these units are in `Non-Metric`. A unit other than these is not a unit: `5xyz` is an error and `5 kg` is a number and a name. `PS` is a petasiemens, so the metric horsepower is `mhp`, and the barn is spelled out as `b` is the bit.

The product or quotient of two quantities takes the kind that has the dimension of the result: `Force * Length` is an `Energy`, `Length / Speed` a `Duration`. Where two kinds share a dimension the result is the fixed one of `Energy` (not `Torque`), `Frequency` (not `Radioactivity`), `Momentum` (not `Impulse`) and `SpecificEnergy` (not `Dose`), and `Area`; where no kind has the dimension it is a `Quantity`. Its unit is the one the operands give, but for one over a hertz alone, which is in seconds: `1 / 5Hz` is `2e-1s` and `1 / 5kHz` is `2e-4s`. A column that declares the other kind, `Torque[N.m]`, or another unit, `Energy[kWh]`, takes the result all the same, as any unit of the dimension fits.

A quantity to a whole power, `3m ** 2` or `2m ** 4`, has its unit to that power. A root is the power `1/2`, `1/3` or `1/4`: `9m^2 ** (1/2)` is `3m`, `8m^3 ** (1/3)` is `2m`, and `sqrt` is the square root. A root needs every exponent of the unit to divide by it, so `5m ** (1/2)` is an error, and a root beyond the fourth is too. The uncertainty goes through the power or root. Where the exponent is written out, the result is the kind of the new dimension: `Area ** (1/2)` is a `Length`, and a root of a kind the dimension does not divide is an error before any value is known.

An angle has the radian `rad`, the steradian `sr` (a radian squared) and the degree `°`, the minute `′` and the second `″` of arc, and the lumen `lm` and the lux `lx` that need it. Degrees, minutes and seconds are written together, `45°30′30″` or `-12°30′`, and `º`, `'` and `"` do for the marks; minutes and seconds are under 60 and only the last part may have a point. `45°` is a degree and `20°C` is Celsius. `sin`, `cos` and `tan` take an angle in any unit (a plain number is in radians), and `arcsin`, `arccos` and `arctan` give one back in `rad`, so `arcsin(0.5).to('°') =~= 30°` and `sin(arcsin(0.5)) =~= 0.5` is true; `degrees(x)` takes such an angle too, and gives the number of degrees. An `arcsin` of a number beyond -1 to 1 is a `Complex`, with no unit. `dms` writes an angle out: `45.5°.dms()` is `45°30′0″`, and `dms(x, 2)` keeps two places of seconds.

A level has the bel `Bel` and the decibel `dB`, a tenth of a bel, of the kind `Level`. A level is the logarithm of a ratio, so it is a dimension of its own: `3dB + 3dB` is `6dB`, `5dB * 2` is `10dB`, and a level is never a plain number. `B` is the byte, so the bel is spelled out and `dB` is a unit of its own; the byte takes the SI prefixes from `k` up, so there is no deci-byte to read it as. `x.dB()` and `x.Bel()` make a level from a ratio of powers, `10 log10`, or with `'amplitude'` from a ratio of amplitudes, a voltage or a pressure, `20 log10`: `100.dB()` is `20dB` and `10.dB('amplitude')` is `20dB`. `L.ratio()` and `L.ratio('amplitude')` go back: `20dB.ratio()` is `100`. A ratio at or below zero is an error. A level against a reference, `dBm` or `dBV`, is not a unit yet.

Data has two units, the bit `b` and the byte `B` (eight bits). Each takes the SI
prefixes, where `kB` is 1000 B, and the binary ones `Ki Mi Gi Ti Pi Ei Zi Yi Ri
Qi`, where `KiB` is 1024 B: `4GiB`, `100Mb`. A rate needs no unit of its own,
`MiB.s^-1` or `kb.s^-1`. A binary prefix and a dot on its own is a scale, as
`k.` is: `1Ki.` is 1024 and `1.5Mi.` is 1572864.

For computing there are `tok` (token), `flop` (floating point operation), `op` (any other operation), `px` (pixel) and `loc` (line of code), each counted apart, so that tokens are not added to flops. The rates have names too: `FLOPS` is `flop.s^-1`, `OPS` and `IOPS` are `op.s^-1`, and `bps` is `b.s^-1`; tokens a second are written `tok.s^-1`. All take the SI prefixes, `Mtok`, `PFLOPS`, `TOPS`, `Mpx`, and `bps` the binary ones too. Their kinds are `Tokens`, `TokenRate`, `Flops`, `FlopRate`, `Operations`, `OperationRate`, `Pixels`, `Lines` and `LineRate`. They combine with any other unit, as a price, `3USD.Mtok^-1`, or an efficiency, `flop.J^-1`.

Money does the role of a quantity too, as `Currency`, of its own dimension `$`, with the US dollar `USD` for its unit. Every currency in [currency-api](https://latest.currency-api.pages.dev/v1/currencies/usd.json), about 340 of them with the crypto ones (`BTC`, `ETH`), is a unit by its code, `5GBP`, and the signs `$ € £ ¥ ￥ ₹ ₩ ฿ ₽ ₺ ₪ ₱ ₴ ₫ ₦` and `A$ C$ HK$ NZ$ S$` are a code each, written after the number, `5€`, or before it, `€5.50`. `$-1` is still the term before in a sequence, so a negative amount is `-$5`. An amount is a `Decimal`, so `$0.1 + $0.2 == $0.3`. A sum converts the right side to the unit of the left by the rates in use, and money mixes with the other units, `1GiB / $5` is `0.2GiB.USD^-1`. The rates change about once a day: the program has a snapshot of its own, a copy of the last fetch is kept in its cache directory, `omasheet rates` says what date they are as of and `omasheet rates update` fetches the latest; the app does so itself while a file with money in it is open, and says `rates 2026-11-18 (today)` in its status bar, `(cached)` or `(bundled)` for rates of an earlier day. A column `Price : Currency[EUR]` shows and holds euros, reads a bare number in them, and shows two places, or more for a unit worth more, unless the format gives places, `Currency[EUR; .4f]`; `$` in the format puts each amount down by its sign, `Currency[$EUR]` is `€4.50`, and by its code where it has no sign, `3.00CHF`; `$>` puts it after the amount, `Currency[$>JPY; .0f]` is `144¥`, and `$>_` sets it apart by a space.

```
5kg + 300g           5.3e0kg        the right side is converted to the left's unit
300g + 5kg           5.3e3g
2m * 3m              6e0m^2         a product or a quotient combines the units
10m / 4s             2.5e0m.s^-1
2m ** 3              8e0m^3         a power takes a whole number
4GiB + 512MiB        4.5e0GiB       data takes the binary prefixes
10MB.s^-1 * 3s       3e1MB          a rate over a time is an amount
1KiB.to('B')         1.024e3B
sqrt(9m ** 2)        9e0m           a root, where the units allow it
6m / 3cm             2e2            no dimension is a plain number
5kg.to('g')          5e3g           to another unit of the dimension
sin(30°)             4.9999999999999994e-1   an angle in any unit
45°30′ == 45.5°      true           degrees, minutes and seconds
(pi * 1rad).to('°')  1.8e2°         pi in radians, back to degrees
pi/2 rad             1.5707963267948966e0rad   a unit after a constant multiplies the whole term before it
20°C - 10°C          1e1°C          an interval of two temperatures keeps the unit
5kg + 3m             an error: they measure Mass and Length
```

A sum, a difference and a comparison need the same dimension. The uncertainty
propagates as for a `Scientific`; two quantities are equal when they differ by
no more than their uncertainties together. `abs` and `sqrt` take a
quantity and the other math functions need a number with no unit. `sum`, `mean`,
`median`, `min` and `max` of a column of quantities give one, in the unit of
the first; `std` and `var` do not. `x.to('g')` and `to(x, 'g')` give a
quantity in another unit, and `x.Float()` gives the number of a quantity with no
dimension. `x.unit()` gives the unit as text, `5kg.unit()` is `kg`, and
`x.value()` gives the number in that unit without its uncertainty, as a
`Float`: `10.5(3)kg.value()` is `1.05e1`. It takes a plain number too: a
`Scientific` gives its base number, `10.5(3).value()` is `1.05e1`, and any other
is unchanged. `x.uncertainty()` gives the
uncertainty that `value()` leaves behind, as a `Float` in the same unit:
`10.5(3)kg.uncertainty()` is `3e-1`, and a number with none gives `0`. Together they take a quantity
apart, and `x.to('g').value()` is its number of grams.

A kind of quantity, such as `Length`, `Mass`, `Time` or `Energy`, is also a
function that gives a value of that kind, in a call or as a method. A number, or
text that reads as one, takes the kind's own unit, seconds for a `Time`, or
the unit given as a second argument: `Length(2.5)` is `2.5e0m`, `Length(2.5, 'km')`
is `2.5e0km` and `Length('5km')` is `5e0km`. A quantity of that kind is converted to
the unit given, `(5km).Length('mi')` is `3.1068559611866697e0mi`, and otherwise kept in its own
unit. One of another dimension is an error: `Mass(5km)`. `Quantity` has no unit of
its own, so `Quantity(2.5, 'kg')` needs one. `x.type()` gives the name of the
type of `x` as text: `5.type()` is `Integer`, `Length(3).type()` is `Length`, and
a quantity with no declared kind gives every kind its dimension has, so
`(5J).type()` is `Energy/Torque`.

A formula in a sheet may begin a reference with a `.` to mean that sheet, so
`.Revenue.sum()` is `Sales.Revenue.sum()` written in `Sales`.

A `.` after a unit continues it if what follows is a unit, so `5N.m` is a
newton metre, and ends it if it is a call or a name, so `5kg.abs()` and
`5m.Float()` are the methods.

A prefix and a `.` on their own is a scale, and reads as the number it stands
for: `1k.` is 1000, `1.5M.` is 1500000 and `5m.` is 0.005. A scale on an exact
number is exact, so `1.5k.` is the integer 1500. The dot makes it a prefix and
nothing else, which is why `m.` is milli while `5m` is five metres. Mind a
stray dot after `m` or `T`: `5m.` is 0.005, not five metres.

A few words are scales too, and need no dot, as none of them is a unit: `5ppm` reads as the number 0.000005, exact, with no dimension. They are listed in `vendor/siquant/resources/scales.yaml`, one line each: `ppm`, `ppb`, `ppq`, `permille`, `pcm` and `bp`; the short scale from `thousand` to `decillion` (a billion is 10^9) and the fractions `thousandth` to `decillionth`; `mn`, `bn` and `tn`; and `lakh` and `crore`. A column shows its numbers by a scale in its format, after a `;`, `Lead : Decimal[.1f; ppm]`, so 0.000005 is shown `5.0ppm`. The scale is only how it is shown: the cell holds the number, and a sum or a product is a plain number. A format with a scale needs places, so `d; ppm` is an error, and a `Percent` column does not take one.

A column may be of a quantity type, which is covered under the types in the
file format.

## Complex numbers

An imaginary number is written with an `i`, `4i`, and `3+4i` is the sum of
`3` and `4i`. `Inf\i` and `NaN\i` are an infinite and a not-a-number imaginary
part. A `Complex` is the most infectious number type, so any number beside
one gives a `Complex`:

```
(1+2i) * (3-1i)        5e0+5e0i
abs(3+4i)              5e0
sqrt(-4+0i)            0e0+2e0i
conj(3+4i)             3e0-4e0i
degrees(arg(2i))       9e1
(1+1i) ** 2            0e0+2e0i
```

`+ - * /` and `**` follow the rules of complex numbers; a whole exponent is
repeated multiplication, as in Raku. `re(z)` and `im(z)` are the parts,
`conj(z)` the conjugate and `arg(z)` the angle in radians. `abs sqrt exp ln
log10 log2 sin cos tan sinh cosh tanh arcsin arccos arctan arcsinh arccosh
arctanh sign` take a `Complex` and give the principal value (the branch cuts are
C99's, so `arcsin(2+0i)` is `1.5707963267948966+1.3169578969248166i`).
`round floor ceil radians degrees` do not. A real number has the same parts,
with no imaginary part: `im(7)` is `0`.

A real argument outside the function's real domain gives the principal
`Complex` too, not `NaN`: `sqrt(-4)` is `0e0+2e0i`, `ln(-1)` is
`0e0+3.141592653589793e0i`, and `(-2) ** 0.5` is `1.414…i` (with a real part
of rounding error). The
edge of the domain stays real (`ln(0)` is `-Inf`, `arctanh(1)` is `Inf`), and a
`NaN` stays `NaN`. Which a result is waits for the value: `sqrt(-4).type()` is
`Complex` and `sqrt(4).type()` is `Float`, as `arcsin(2).type()` is `Complex`
and `arcsin(0.5).type()` an `Angle`, and so for `ln`, `log10`, `log2`,
`arccos`, `arccosh`, `arctanh` and a power that is not whole. An undeclared
column holding one is `Complex`, a column declared `Float` rejects the cell
(`declared Float but this is Complex`), and `sqrt(-4).Float()` is an error. A `Scientific` stays real: `sqrt(-4 ± 0.4)` is
`NaN ± NaN`.

A `Complex` has no order: `1i < 2i` is an error. `=` and `!=` compare both
parts exactly. To get a real number out, use `re(z)` or `abs(z)`, or `z.Float()`,
which works only where the imaginary part is exactly zero, and is otherwise
an error: `im(z) = 0` is the test, and `z =~= w` allows for the noise of a
calculation.

## Names

| Written | Means |
|---|---|
| `Sales` | the sheet |
| `Sales.Revenue` | the column, as a vector |
| `Revenue` | inside the sheet: this row's value |
| `TaxRate` | a constant |

## Selecting with `[columns; rows]`

| Written | Means |
|---|---|
| `Sales[Revenue; 1]` | one cell; positions count from 0 |
| `Sales[Revenue; -1]` | the last row |
| `Sales[; 0..2]` | rows 0 to 2, every column; `0..^2` leaves out the end |
| `Sales[; 0^..2]` | rows 1 to 2: `^..` leaves out the start, `^..^` both ends |
| `Sales[; ^2]` | the first two rows: `^n` is `0..^n` |
| `Sales[Revenue]` | the whole column: a missing or empty slot is all of it |
| `Sales[; Revenue > 11000]` | the rows where it is true |
| `Sales[Revenue; *-1]` | the row before this one; `*` is this row |
| `Sales[Revenue; 0..*]` | from the top down to this row |
| `Sales[Revenue; *-1 by Region]` | the row before this one among the rows of this row's region |
| `[Revenue; block]` | the rows of a [block](format.md#blocks), if this row heads it or is a summary row (`^`) that closes it: those with no heading level of their own and not summary rows, up to the end of the block. Empty for any other row |

A heading row's total is the sum of the rows it heads, and a computed column
gives every row of the sheet its own, the leaves keeping their value:

```omx
Total := if [Net; block].count() > 0 then [Net; block].sum() else Net
```

`block` takes only the leaf rows, so a block inside another is not added twice,
and a row that heads nothing gives none. A summary row may read its own column this way, since it reads only the rows above it that it sums: `^ Total | = [Net; block].sum()`, one formula for every summary row.

Inside its own sheet the name can be dropped: `[Revenue; *-1]`. A row
outside the sheet is empty, so `[Revenue; *-1] // 0` starts a running value.

`by` counts a cursor offset within a partition: the rows whose key columns
hold what this row's do, in the sheet's order. A running total per region
is

```omx
Running := Revenue + ([Running; *-1 by Region] // 0)
```

and `by Region, Month` partitions by both. The rows with an empty key are a
partition of their own. Only an offset of the cursor, `*-1` or `*+2`, takes
`by`; a range does not.

## Sheets from sheets

A sheet goes through stages with `|>`, each giving a sheet:

```omx
Passengers |> filter(Survived == 1) |> sort(Age) |> select(Name, Age) |> head(5)
```

- `filter(condition)`: the rows the condition is true of
- `select(columns)`: those columns, in that order
- `head(n)` and `tail(n)`: the first or last `n` rows
- `sort(columns)`: the rows in the order of the columns, ascending, or
  descending with `desc` as the last word: `sort(Fare, desc)`. Ties keep the
  order they came in, and an empty cell sorts first ascending and last
  descending

`=sheet Name := …` makes a sheet of one (see [the format](format.md)). Two
more stages make rows of their own rather than keeping some of a sheet's,
so each is the whole of a sheet's formula, and what comes after it is
written over that sheet by name:

```omx
=sheet ByRegion := Sales |> group_by(Region) |> agg(Revenue.sum(), Orders := Item.len())

=sheet Best     := ByRegion |> sort(Revenue_sum, desc) |> head(1)
```

- `group_by(keys) |> agg(aggregates)`: a row for each value of the key
  columns, in the order of the keys, an empty key first. Its columns are
  the keys, then one for each aggregate, worked out over the rows of the
  group: in `agg` a column's name is that column over the group, so it
  needs an aggregate, `Revenue.sum()` and not `Revenue`. An aggregate of
  one column is named for it, `Revenue_sum`; `Name := …` names one, and
  an aggregate of anything else must be named
- `rollup(keys) |> agg(aggregates)`: `group_by` laid out as [blocks](format.md#blocks). For each group of the outer keys there is a head row, with its key and nothing else, then the groups inside it, then a summary row of the same aggregates over all of the group's rows; the groups of the last key are the rows between, so a single key is `group_by`. The head and summary rows carry a heading level for their key and `^`, so the sheet folds in the app and a closed head shows its summary. It is read-only, takes no `apply`, and has no grand total. In the app its key columns are shown as one, headed `Region › Country › City`, each row naming only its own level, stepped in; the columns are still there for formulas and export. See `examples/styles.omx`
- `group_by(keys) |> apply(Fn)`: calls the function `Fn` once on the rows of each group, as a sheet, in the order `agg` gives the groups. The function takes one argument, the group's rows, and what it gives sets what the group makes. A value (`fn Takings(rows) = (rows.Units * rows.Price).sum()`) makes one row, the keys and a column named for the function (`apply(Total := Takings)` names it). A column or a sheet of the group's own rows (`fn BestTwo(rows) = rows |> sort(Units, desc) |> head(2) |> select(Rep, Units)`) makes a row for each row it gives, the keys repeated, so the top rows of each group and a ranking within it are one function each. A sheet that is another's rows (a lookup in a second sheet by the group's key) is paired with the group in the same way a `join` pairs rows. A function that gives a column a key also names is an error, so `select` it away; a group it gives no rows for has none, and a group it fails on has no rows and says why. See `examples/groups.omx`
- `join(Other, keys)`: a row for every pair of rows of the two sheets whose
  key columns are equal, the left sheet's columns and then the other's.
  `join(Other, keys, left)` keeps a left row that matches nothing, its other
  columns empty. A key that matches twice gives two rows, an empty key
  matches nothing, and a name both sheets have takes `_right` on the other
  sheet's column. The rows come in the left sheet's order, then the other's

## Calculated in Polars

A formula column over a table big enough to be worth it is calculated by Polars, in one step over the whole column, when every part of the formula is one it can do. The answer is the one the engine would give a row at a time, to the digit; a formula with any part Polars cannot do is the engine's, whole. The type of each column a formula reads is the one the checker has for it, written in the schema or worked out from all of the column's cells, so a column with no declared type is no worse off.

What is calculated in Polars:

- whole numbers, floats and decimals: `+ - *` (a `Decimal` product is shown below), a quotient, rounded once to 18 places, and a small whole power;
- a percentage in the formula, `Revenue * 5%` or `Profit * TaxRate` with `const TaxRate = 20%`, and a `Percent` column, as the `Decimal` each is. The result is a percentage where both sides are, and the plain number for any other mix;
- a quantity, in a column that declares a named kind (`Length`, `Mass`, `Area`, ...) or in a file's own column of one: `+ - * /` with another quantity or a number. A sum converts its right side to the left's unit, a product or a quotient is in the product or quotient of the units, and the answer is held in the unit of the column it is written into, so `Area := Width * Height` is in `m^2` whichever units the lengths were written in;
- a `Scientific`, and a quantity with an uncertainty: `+ - * /` with a number or another, the uncertainty carried to first order as the engine does. It is worked out as `sqrt(a² + b²)` where the engine has `hypot`, so it may differ from the engine's in the last place.

A `Decimal` is one scale, 18, so a sum, a difference or a comparison of two is the plain column operation, with no cast to line them up. A product is two casts and a multiply:

```rust
// Price * Qty, both read as Decimal(38, 18)
let target = DataType::Decimal(38, 18);
col("Price").strict_cast(target.clone()) * col("Qty").strict_cast(target)
```

Polars multiplies in 256 bits and rounds the result once to 18 places, a tie to the even digit, which is what the engine does, so the two agree to the digit. A scale for each column would have meant widening a product to the sum of two scales, which holds less than 100 before it overflows 38 digits, and the large rows would have gone back to the engine. A row near the limit, about 9.9e19, is still the engine's.

A `group_by(keys) |> apply(Fn)` is calculated in Polars, for every group at once, in these cases:

- a function that gives a value: `fn Takings(rows) = (rows.Units * rows.Price).sum()`, an aggregate of a column or of an expression over the group's columns that Polars can do;
- a function that gives rows of the grouped sheet: `sort` (one), `head`, `tail`, a condition on one row at a time and `select`, as in `rows |> sort(Units, desc) |> head(2) |> select(Rep, Units)`. The condition comes before any `head` or `tail`;
- a function that gives rows of another sheet picked by equality with the group's key, `Targets[; Region == rows[Region; 0]] |> select(Target)`, as a join.

Any other function, a group's cell that is empty where the body reads it, or an operation that might not fit, is called a group at a time by the engine, with the same answer. A rank within each group is a `rank(... by Key)` column, not an `apply`.

What is always the engine's: a `Fraction`; a column of mixed types; a quantity in an offset unit (`°C`) or a scale (`k.`), or in a column with no declared kind; a quantity operation whose answer has no dimension, as `Width / Height` has; a sum of two dimensions, which is an error there; a divisor of nought, which is an error there; `%` and `**` of a `Scientific`; and a `Complex`. The answer is the same either way, and only the time differs.

## Down a column

A window function gives each row a value read from the rows around it. It
is a method on a column, and in a computed column it is worked out once for
the whole column and each row takes its own:

```omx
Balance := Amount.cum_sum(Date by Account)
```

| Written | Gives |
|---|---|
| `cum_sum() cum_min() cum_max() cum_prod()` | the running total, smallest, largest or product so far |
| `cum_count()` | how many values so far are not empty |
| `diff()`, `diff(2)` | the change from the row 1 (or `n`) back, empty where there is none |
| `pct_change()`, `pct_change(2)` | that change as a share of the row back, a Float |
| `rank()` | each value's place in order; see below |
| `forward_fill()`, `backward_fill()` | an empty cell takes the last value above it, or the next below |
| `rolling_sum(3)` and `rolling_mean rolling_min rolling_max rolling_std` | over the last `n` rows; empty until `n` rows are there, or where one of them is empty |

An empty cell stays empty in `cum_*` and is skipped by it, so the total goes
on. `rolling_std` is the standard deviation of a sample, and the mean of
whole numbers is a Decimal, as `mean` is.

Without anything more, the rows are taken in the order of the file, which
goes wrong without a word when a row was added out of date order. Name an
**order key**, a column of the same sheet, after the number if there is
one, and the rows go down it (rows with the same key keep the file's order),
each answer going back on the row it came from. `by` after it names the
**partition**: a window for each value of the columns, an empty key being a
partition of its own, as in [`[x; *-1 by Region]`](#selecting-with-columns-rows).

```omx
Balance := Amount.cum_sum(Date by Account)
Change  := Amount.diff(1, Date by Account)
Recent  := Amount.rolling_mean(3, Date)
```

`rank` takes words, not a key: how ties are numbered, `average` (the
default, a Float), `min`, `max`, `dense` or `ordinal`, and `desc` to rank
from the largest. `by` partitions it: `Score.rank(min, desc by Region)`.

`by` can stand alone, `Amount.cum_sum(by Account)` and `Score.rank(by
Region)`, for a partition in the order of the file.

Over a whole column, `Sales.Amount.cum_sum(Sales.Date)`, the answer is a
column. A calculation down a column is written to an XLSX Workbook as its
values.

**Speed.** Over whole numbers, floats and decimals a column of these is
calculated by Polars, in one step over the whole table, and the answer is the
one the engine would give. That is `cum_sum cum_min cum_max cum_count diff
rank forward_fill backward_fill`, with `pct_change`, `rolling_min` and
`rolling_max` for whole numbers and floats, `cum_prod` for floats and
`rolling_sum` for whole numbers; the temporal types and text have `cum_min`,
`cum_max`, `cum_count` and the fills. Anything else is the engine's, which
works every type but a row at a time: a Fraction, a number with units, a
rolling mean or deviation, a float rolling sum (Polars slides a window along
and the last digit differs), a rolling window or a ratio of decimals (Polars
has none), a column with a `NaN`, and a total that might pass the largest
whole number or the digits of a decimal. A table of 3.7 million rows takes a couple of seconds
for a running total by group, against more than a minute.

## Sequences with `...`

A computed column may be written as a sequence, `terms ... limit`. The terms
given start the column and the rest follow a rule.

| Written | Gives |
|---|---|
| `1, 3 ... Inf` | 1, 3, 5, 7, … — a constant difference |
| `1, 2, 4 ... Inf` | 1, 2, 4, 8, … — a constant ratio |
| `5 ... Inf` | 5, 6, 7, … — one term alone steps by one |
| `0, 1, $-1 + $-2 ... Inf` | 0, 1, 1, 2, 3, 5, … — a rule of its own |
| `1, 3 ... 9` | 1, 3, 5, 7, 9, then empty |
| `'A', 'B' ... Inf` | A, B, … Z, AA, AB, … |
| `'Monday', 'Tuesday' ... Inf` | the days of the week, round and round |
| `'Jan', 'Feb' ... Inf` | the months of the year |
| `'Jan-2026', 'Apr-2026' ... Inf` | quarters, carrying into the year |
| `'AY' ... 'BA'` | AY, AZ, BA, then empty |
| `'α' ... 'ω'` | the Greek letters, without the final `ς`; text that ends in a letter or sign beyond ASCII goes on by one place in Unicode's order, so `'♈' ... '♓'` is the twelve signs of the zodiac |
| `2025-01-01, 2025-01-08 ... Inf` | every seventh day |
| `2025-01-01, 2025-02-01 ... Inf` | the first of each month |
| `2025-01-31, 2025-02-28 ... Inf` | the last day of each month |

- `$-1` is the term before this one, `$-2` the one before that. The last
  term before `...` is the rule when it reads one, and another starting
  term when it does not.
- With no rule the step is taken from the terms: their difference, or their
  ratio where three or more share one. Two terms are read as a difference,
  so a constant ratio needs three.
- `Inf` fills the column. Any other limit stops the sequence there and
  leaves the rows after it empty; a sequence that would step over its limit
  stops before it.
- The days of the week and the months of the year are known by name,
  written in full or in three letters, in any case: they go round, so
  Sunday is followed by Monday and December by January. A month written
  with its year, `Jan-2026` or `January 2026`, carries into the year
  instead. Every term must be written the same way, so `'Mon', 'Tuesday'`
  is not one of these.
- Any other text counts up the way letters and digits do, carrying at `Z`
  and `9`, and only its last run of letters and digits moves: `job-A9` to
  `job-B0`. `succ(x)` is that step on its own, and on a number it adds one.
- Dates a fixed number of days apart step by days, and times and
  date-times by seconds. Dates on the same day of each month step by
  months instead, however many days that is, and the day they are counted
  from is the largest one given: `2025-01-31, 2025-02-28 ... Inf` goes on
  to the 31st of March, not back to its 28th. One date alone steps by a
  day.
- A sequence fills a column: it cannot change how many rows the sheet has,
  and `... Inf` has no meaning anywhere else.

## Durations

Next to a date, a plain number is days, and `n.day()`, `n.week()`, `n.month()`
and `n.year()` say which: `Placed + 1.month()`, `Due - 2.week()`. Only a plain
number takes a unit, so `Placed.month()` is still the month of a date.

Months and years keep the day of the month, or the last day of a month too
short for it: `2025-01-31 + 1.month()` is `2025-02-28`. That rounding does
not come back, so a sequence of month ends is better written with `month_end`,
which gives the last day of a date's month:
`month_end(2025-01-10), month_end($-1 + 1.month()) ... Inf`.

## Functions

Called as `sum(x)`, `x.sum()` or `x |> sum()`.

A function is always called with brackets, even with no argument: `x.sum()`, `5.5.Integer()`, `100.dB()`. A name after a `.` with no brackets is never a function. It is a column or field of a sheet or a row, `Sales.Revenue` and `.Revenue`, or, straight after a number and a unit, the next term of the unit, `9.81m.s^-2` and `5kg.min` (kilogram minutes), where `5kg.min()` is the call. Anything else, `5.5.Integer` or `[1, 2].sum`, is an error that says to write `()`. A level is `100dB`, with no dot, and `100.dB()` is the ratio 100 as a level.

- Vectors: `sum mean min max count len median product first last`, of one
  vector or several taken together, with single values among them:
  `sum([A; 0..3], [A; 7..9], 5)`. A block of cells counts every cell:
  `sum([0..2; 0..3])`. `count` counts what is not empty and `len` counts
  every cell, or a sheet's rows.
- Spread: `std(x)` and `var(x)`, of a sample; `std(x, 0)` and `var(x, 0)` of
  a whole population; `quantile(x, 0.9)`, the value that far through the
  values in order
- Down a column: `cum_sum cum_min cum_max cum_prod cum_count`, `diff`,
  `pct_change`, `rank`, `forward_fill`, `backward_fill` and
  `rolling_sum rolling_mean rolling_min rolling_max rolling_std`, as
  [below](#down-a-column)
- Sheets: `filter(condition)`, `select(columns)`, `head(n)`, `tail(n)`,
  `sort(columns)`, `group_by(keys) |> agg(aggregates)` and `join(Other,
  keys)`, as [above](#sheets-from-sheets); `shift(n)` — the value `n` rows
  back
- Booleans: `a xor b`, `a nand b` and `a nor b` are the gates `and` and `or`
  have no word for, written between two values. They are worked out in `and`, `or` and `not`, so an
  empty value is treated as there: `xor` and `nand` are empty if either is.
  `or` and `nor` bind loosest, then `xor`, then `and` and `nand`. `x.all()`, `x.any()` and
  `x.none()` say whether every, some or no value of a column is true; as
  `sum` and `count` do, they leave the empty ones out, so a column of three
  squares with one empty is `all` true if the other two are. Test
  `x.count() == 3` too where that matters
- Empty or not: `is_null(x)` and `is_not_null(x)`, of a value or of every
  cell of a column; `fill_null(x, 0)`, which is `x // 0`, and
  `is_in(x, [1, 2])`, which is `x in [1, 2]` — these two take one value, as
  the operators they stand for do
- A `NaN` or not: `is_nan(x)` and `is_not_nan(x)`. A `NaN` is a Float and an
  empty cell is a missing value, so they are different absences:
  `is_nan(0/0)` is true, `is_null(0/0)` is false, and `is_nan` of an empty
  cell is empty. `is_finite(x)` and `is_infinite(x)` likewise; an exact
  number is always finite
- Text: `starts_with('A')`, `ends_with('son')`, `contains('an')` — exactly
  as written — `matches('^A.*n$')`, a regular expression anywhere in the
  text, and `contains_any(['an', 'en'])`. `starts_with('A'..'C')` takes a
  range of first letters, which is `x >= 'A' and x < 'D'`. `len_chars()`
  counts characters, and `to_lowercase()` and `to_uppercase()` change case,
  so `Name.to_lowercase().starts_with('a')` ignores it. Each is empty of an
  empty cell
- Showing a value: `fmt('.2f')` gives a value, or each value of a column, as text in a format written as a column's is, `Price.fmt('.2f')`; see *Number formats* in the file format guide
- Chance, as Raku has it: `rand()` is a `Float` from 0 up to, not including, 1 (Raku's `rand`). `Name.roll()` is one value of a column at random, and `Name.roll(3)` a vector of three, each put back after it is taken, so it may come again, as a die rolls; `(1..6).roll()` is a die. `Name.pick()` is one at random and `Name.pick(3)` three that are all different, none coming twice and no more than the column holds, as a hand is dealt; `Name.pick(Name.len())` shuffles it. Each cell draws afresh, and what is drawn is kept until the file is calculated again. `--seed 7` on the command line seeds them, so that a run can be repeated. `rand()` is `RAND()` in an exported workbook; `roll` and `pick` have no formula there
- Among a column's values: `is_unique()`, `is_duplicated()`,
  `is_first_distinct()` and `is_last_distinct()`, of a column or a vector,
  or of this row's cell, `Name.is_duplicated()`, which is answered among the
  column's. An empty cell is a value of its own here
- Factorial: `n!`, or `factorial(n)`, the product of 1 to a whole number n, with `0!` 1; n is at most 1000. It binds tighter than `-` and `**`, so `-3!` is -6. `!=` is still not-equal, so compare with a space, `n! == 120`
- Maths: `abs round floor ceil sqrt exp ln log10 log2 sin cos tan arcsinh arccosh arctanh` and more, and the constants `pi tau e phi c gn planck hbar kB NA R qe G me au ly ld`, which a column, constant or sheet of the same name replaces
  `exp`, `ln`, `log10`, `log2` and the trigonometric functions cast their
  argument to a `Float` as `x.Float()` does, so `sin(true)` is `sin(1)`,
  and `ln('20')` is `ln(20)`; a date or a duration is an error. These take a `Complex`
  and stay `Complex`; a real argument past the domain gives one (`sqrt(-4)`)
- Complex: `re im conj arg sign`, with `abs` and every function above except `round floor ceil radians degrees` for a `Complex` too
- Counting up: `succ` — a number plus one, or the next text, `AZ` to `BA`
- Converting: `Integer Decimal Percent Float String Boolean Date Clock Datetime
  Duration Time`,
  each also written `cast(x, Integer)`
- Dates: `today() now() year month day weekday quarter week ordinal_day
  hour minute second millisecond microsecond nanosecond date clock
  is_leap_year`
- Durations: `total_days total_hours total_minutes total_seconds`, each an
  exact number: `PT1H30M.total_hours()` is `1.5`
- Months: `add_months(x, n)` — what `x + n.month()` is — `month_end(x)` and
  `month_start(x)`
- Time zones: `convert_time_zone('Asia/Tokyo') utc() local()
  base_utc_offset() time_zone()`
- Your own: `fn` in the file

The tests are those Polars has, under Polars' names, so a view's column is
tested by Polars in one pass rather than a row at a time.

The app lists them all under `fn()` (F1).

## Dates and times

There are three kinds of time. A `Clock` is a time of day, `09:30`. A `Duration` is the exact span between two moments, held to the microsecond and written in ISO 8601, `PT1H30M`. A `Time` is a quantity of time, as a `Length` is of distance: `90min`, `1.5h`, `250ns` or a signed clock `+01:30`, with a unit, an uncertainty if it has one, and no limit but a float's.

- A whole number is days next to a `Date`, seconds next to a `Clock` or
  `Datetime`: `2025-01-31 + 1` is `2025-02-01`.
- Two of a kind subtract to a `Duration`: `2025-03-01 - 2024-03-01` is
  `P365D`, and `09:00 - 10:30` is `-PT1H30M`.
- A `Duration` adds to and subtracts from a date or a clock, `09:00 + PT1H30M`
  is `10:30`; beside a `Date` only its whole days count. Two add up, and one
  is multiplied or divided by a number, `PT1H * 3` is `PT3H`. `sum`, `mean`
  and `median` of them are durations. Two durations over each other are a
  number, `PT1H / PT30M` is `2`. A product of two, a power, or a number over
  one is an error: it is a quantity, so take `.Time()` first.
- `.Duration()` casts a `Time` to a `Duration`, and `.Time()` a `Duration` to a
  `Time` of seconds: `(90min).Duration()` is `PT1H30M` and `PT1H30M.Time()` is
  `5400s`. `.Duration()` of a time finer than a microsecond, `(1ns).Duration()`,
  or with an uncertainty, is an error, a `Duration` being exact.
- A `Time` is not added to a date, a clock or a `Duration` until it is cast:
  `17:05:00 + (10s).Duration()` is `17:05:10`, and `17:05:00 + 10s` is an error
  whose help says so. A distance over a `Time` is a speed, `8610km / 11h`, and
  `(8610km / PT11H10M.Time()).to('m.s^-1')` is the same over a `Duration`. A
  `Time` converts, `x.to('h')`, and multiplies and divides as any quantity does.
- A `Time` may be written with a sign and a colon, `+01:30` or `-0:00:30.5`.
  After an operand a `+` or `-` is the operator, so `+01:30 + +00:30` is a
  `Time` of two hours. See `examples/units.omx`.
- `Date + Clock` is a `Datetime`.
- Across time zones, comparison and subtraction use the instant.

---

Copyright (c) 2026 Stephen Roe. MIT licence.
