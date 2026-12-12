# Formats

## general

With no format a number is shown in full, in the literal form of its type. general adjusts & rounds it for legibility instead, and marks · where it cuts. A column with no type takes only general.

|  |  |  |
| --- | --- | --- |
| `general` | rounded to 3 places, long numbers in e notation | `general → 0.333·` |
| `;` | on a quantity column, after the unit | `m; general → 12.346·` |

## Shape of a format

A format is flags, a width, .places and a conversion, in that order. Only the conversion is needed. `08.2f` is zero fill, width 8, 2 places, fixed: 00012.50.

## Flags

|  |  |  |
| --- | --- | --- |
| `'` | group the digits in threes | `'.0f → 1,234` |
| `+` | always show the sign | `+.1f → +2.5` |
| `(space)` | a space where a + would go | `" .1f" → " 2.5"` |
| `0` | fill the width with zeros | `08.2f → 00012.50` |
| `-` | align left in the width | `-8.1f → 2.5` |

The flags from here come before those above, in the order listed.

|  |  |  |
| --- | --- | --- |
| `±` | value ± uncertainty | `±.2f → 10.50 ± 0.30` |
| `~` | the value alone, with no uncertainty | `~.2f → 10.50` |

|  |  |  |
| --- | --- | --- |
| `v` | the unit in each row instead of the head | `m; v.1f → 10.5m` |
| `_` | a space before the unit in each row: after v or $ | `m; v_.1f → 10.5 m` |
| `^` | the unit as the parser reads it, m.s^-1, not m⋅s⁻¹ | `m.s^-1; v^.1f → 9.8m.s^-1` |

|  |  |  |
| --- | --- | --- |
| `$` | its sign before the number in each row, its code after where it has none | `EUR; $ → €4.55` |
| `$>` | as $, with the sign after the number | `JPY; $>.0f → 144¥` |
| `p c` | pence or cents; with $, in each row | `GBP; $p → 24.5p` |

|  |  |  |
| --- | --- | --- |
| `*` | goes before the unit, not here: each value with the prefix that suits it | `*m → 1.5km` |

## Width and places

|  |  |  |
| --- | --- | --- |
| `8` | at least 8 characters wide | `8.1f → "     2.5"` |
| `.2` | 2 places after the point | `.2f → 3.14` |

## Conversions

|  |  |  |
| --- | --- | --- |
| `d` | a whole number | `d → 42` |
| `f` | fixed places | `.2f → 3.14` |
| `e` | a mantissa and an exponent | `.3e → 3.142e0` |
| `g` | whichever of f and e reads better | `.3g → 3.14` |
| `x X` | hexadecimal, in lower or upper case | `x → ff` |
| `o` | octal | `o → 17` |
| `b` | binary | `b → 101` |

|  |  |  |
| --- | --- | --- |
| `f` | fixed places | `.2f → 10.50` |
| `e` | a mantissa and an exponent | `.3e → 1.050e1` |
| `e-3` | the same exponent for every cell, here 10^-3 | `.1e-3 → 10500.0e-3` |
| `g` | whichever of f and e reads better | `.3g → 10.5` |

## Scale

|  |  |  |
| --- | --- | --- |
| `;` | then a scale word: the number is shown as so many of it, and the word follows | `.1f; ppm → 5.0ppm` |

## Uncertainty

|  |  |  |
| --- | --- | --- |
| `(nothing)` | the value with its uncertainty in brackets | `.2f → 10.50(30)` |
| `±` | value ± uncertainty | `±.2f → 10.50 ± 0.30` |
| `~` | the value alone | `~.2f → 10.50` |

## Durations

A Duration is shown as ISO 8601.

|  |  |  |
| --- | --- | --- |
| `iso` | an ISO 8601 duration | `iso → PT1H30M` |

## Clock forms of a time

A Time may be shown as signed hours, minutes and seconds.

|  |  |  |
| --- | --- | --- |
| `%H:%M:%S` | signed hours, minutes and seconds; the hours pass 24 | `%H:%M:%S → +01:30:00` |

## Quantities

|  |  |  |
| --- | --- | --- |
| `unit` | the unit the column shows and holds, once, in its head | `Mass[g]` |
| `;` | then a number format | `g; ±.1f → 10.5 ± 0.3` |
| `v` | the unit in each row instead of the head | `g; v.1f → 10.5g` |
| `_` | with v, * or $, a space before the unit | `g; v_.1f → 10.5 g` |
| `^` | the unit as the parser reads it, m.s^-1, not m⋅s⁻¹ | `m.s^-1; ^` |

## Prefix

|  |  |  |
| --- | --- | --- |
| `*` | before a metric unit: each value with the prefix that suits it (binary for B and b), in each row | `*m → 1.5km, 2mm; *B → 1.5KiB` |

## Money

|  |  |  |
| --- | --- | --- |
| `$` | its sign before the number in each row, its code after where it has none | `EUR; $ → €4.55` |
| `$>` | its sign after the number; with _, a space between | `JPY; $>.0f → 144¥` |

## Date

|  |  |  |
| --- | --- | --- |
| `%Y %y` | year: 2025 or 25 | `%Y → 2025` |
| `%m %b %B` | month: 01, Jan or January | `%b → Jan` |
| `%d %-d` | day: 05, or 5 with no padding | `%-d → 5` |
| `%a %A` | weekday: Fri or Friday | `%a → Fri` |
| `%j` | day of the year | `%j → 031` |

## Time

|  |  |  |
| --- | --- | --- |
| `%H %I` | hour: 24 hour or 12 hour | `%H → 17` |
| `%M %S` | minute and second | `%M → 05` |
| `%f %3f` | fraction of a second, or 3 digits of it | `%3f → 250` |
| `%p` | AM or PM | `%p → PM` |
| `%Z %z` | the zone: BST, or +0100 | `%Z → BST` |

## As the locale writes it

|  |  |  |
| --- | --- | --- |
| `%x` | a date | `%x → 31/01/2025` |
| `%X` | a time | `%X → 17:05:00` |
| `%c` | a date and a time | `%c → 31/01/2025 17:05` |

## Symbols

A format is any two different characters: the symbol for true and then the one for false. A cell may be written as true or false, as 1 and 0, x and o, or as the column's own two symbols; the format only says how it is shown. Not a space, a ] or a %.

|  |  |  |
| --- | --- | --- |
| `10` | 1 for true, 0 for false | `10 → 1` |
| `xo` | x for true, o for false | `xo → x` |
| `XO` | X for true, O for false | `XO → X` |
| `✓✗` | any two characters you like | `✓✗ → ✓` |

## Degrees, minutes, seconds

A point is shown as written, in decimal degrees, unless a format says otherwise. Latitude comes first, with N or S, then longitude, with E or W.

|  |  |  |
| --- | --- | --- |
| `dms` | degrees, minutes and whole seconds | `dms → 51°30′26″N 0°7′40″W` |
| `dms.1` | with places of a second, up to 9 | `dms.1 → 51°30′26.6″N 0°7′40.1″W` |

## Long text

Text wider than its column spills over the empty cells to its right, unless a format says otherwise. The format only matters where the column has a width.

|  |  |  |
| --- | --- | --- |
| `clip` | cut off at the edge of the column | `clip → a long no` |
| `wrap` | carried on to more lines inside the column | `wrap → a long / note` |

## Color

With no format a color is shown as it was written, and one a formula made in OKLCH.

|  |  |  |
| --- | --- | --- |
| `oklch` | lightness, chroma and hue | `oklch → oklch(62.796% 0.25768 29.234)` |
| `hex` | the sRGB of it, brought into gamut | `hex → #ff0000` |
| `fill` | the cell filled with it and no text, in the app | `fill → a red cell` |
