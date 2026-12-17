# Controls

Never show this section.

Key to the sections (the ## headings below):

1. flags
2. width and .places
3. conversions [Integer]
4. conversions [Real]
5. uncertainty flags
6. unit flags
7. Time
8. Angle
9. Currency flags
10. Datetime
11. Date
12. Clock
13. Duration
14. Boolean
15. GPS
16. Color
17. String
18. Scale

Which sections each group shows:

| Group      | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 |
|------------|---|---|---|---|---|---|---|---|---|----|----|----|----|----|----|----|----|----|
| Integer    | 1 | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  |
| Real       | 1 | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 1  |
| Scientific | 1 | 1 | 0 | 1 | 1 | 0 | 0 | 0 | 0 | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  |
| Quantity   | 1 | 1 | 0 | 1 | 1 | 1 | 0 | 0 | 0 | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  |
| Time       | 1 | 1 | 0 | 1 | 1 | 1 | 1 | 0 | 0 | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  |
| Angle      | 1 | 1 | 0 | 1 | 1 | 1 | 0 | 1 | 0 | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  |
| Currency   | 1 | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 1 | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 0  |
| Datetime   | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1  | 1  | 1  | 1  | 0  | 0  | 0  | 0  | 0  |
| Boolean    | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0  | 0  | 0  | 0  | 1  | 0  | 0  | 0  | 0  |
| String     | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0  | 0  | 0  | 0  | 0  | 0  | 0  | 1  | 0  |
| GPS        | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0  | 0  | 0  | 0  | 0  | 1  | 0  | 0  | 0  |
| Color      | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0  | 0  | 0  | 0  | 0  | 0  | 1  | 0  | 0  |

Currency does the Quantity role - so you can say `20USD.l-1` for the price of whisky. Additionally a Currency participates in the exchange rate lookup process.

Show Number Group on any other type or no type.

Types by Group:

| Group      | Types                                      | Items                                                                              |
|------------|--------------------------------------------|------------------------------------------------------------------------------------|
| Integer    | Integer, Hex, Rgb, Octal, Binary           | flags, width and .places, conversions [Integer]                                    |
| Real       | Fraction, Decimal, Percent, Float, Complex | flags, width and .places, conversions [Real], Scale                                |
| Scientific | Scientific                                 | flags, width and .places, conversions [Real], uncertainty flags                    |
| Quantity   | every kind except Currency, Time and Angle | flags, width and .places, conversions [Real], uncertainty flags, unit flags        |
| Time       | Time                                       | flags, width and .places, conversions [Real], uncertainty flags, unit flags, Time  |
| Angle      | Angle                                      | flags, width and .places, conversions [Real], uncertainty flags, unit flags, Angle |
| Currency   | Currency                                   | flags, width and .places, conversions [Real], Currency flags                       |
| Datetime   | Datetime, Date, Clock, Duration            | Datetime, Date, Clock, Duration                                                    |
| Boolean    | Boolean                                    | Boolean                                                                            |
| String     | String, Email, Url, Uuid                   | String                                                                             |
| GPS        | GPS, GPS_PointXYZ, GPS_PointXYZM           | GPS                                                                                |
| Color      | Color                                      | Color                                                                              |

# Format

[flags][width][`.`places]conversion

## flags

| | | |
|-|-|-|
| `'` | grouped | `'.0f → 1,234` |
| `+` | show + | `+.1f → +2.5` |
| `␣` | space + | `" .1f" → " 2.5"` |
| `-` | align left | `-8.1f → "2.5     "` |
| `0` | zero fill | `08.2f → "00002.50"` |

## width and .places

| | | |
|-|-|-|
| `8` | width | `8.1f → "     2.5"` |
| `.2` | places | `.2f → 3.14` |

## conversions [Integer]

| | | |
|-|-|-|
| `d` | whole | `d → 42` |
| `b` | binary | `b → 101010` |
| `o` | octal | `o → 52` |
| `x X` | hex, lower or upper case | `x → 2a` |

## conversions [Real]

| | | |
|-|-|-|
| `f` | fixed | `.2f → 3.14` |
| `e` | exponent | `.3e → 3.142e0` |
| `e-3` | e fixed | `.0e-2 → 314e-2` |
| `g` | best of e & f | `.3g → 3.14` |

## uncertainty flags

| | | |
|-|-|-|
| `null` | brackets | `.2f → 10.50(30)` |
| `±` | value ± | `±.2f → 10.50 ± 0.30` |
| `~` | hide | `~.2f → 10.50` |

## unit flags

[flags]unit[`;`format]

| | | |
|-|-|-|
| `*` | best prefix | `*m → 1.5km, 2mm; *B → 1.5KiB` |
| `v` | each row | `vg; .1f → 10.5g` |
| `_` | with space | `v_g; .1f → 10.5 g` |
| `^` | plain (not m⋅s⁻¹) | `^m.s^-1` |

## Time

| | | |
|-|-|-|
| `%H:%M:%S` | signed +/-, no cap | `%H:%M:%S → +01:30:00` |

## Angle

| | | |
|-|-|-|
| `dms` | degrees, minutes and whole seconds | `dms → 51°30′26″` |
| `dms.1` | with places of a second, up to 9 | `dms.1 → 51°30′26.6″` |

## Currency flags

[flags]CUR[`;`format]

| | | |
|-|-|-|
| `$` | symbol before | `$EUR → €4.55` |
| `$>` | symbol after | `$>JPY; .0f → 144¥` |
| `$>_` | symbol after + space | `$>_JPY; .0f → 144 ¥` |

## Datetime

| | | |
|-|-|-|
| `%c` | locale date and clock time | `%c → 31/01/2025 17:05` |
| `Date␣Clock` | combine any | `%d %b %Y %H:%M → 31 Jan 2025 17:05` |

## Date

| | | |
|-|-|-|
| `%x` | locale date | `%x → 31/01/2025` |
| `%Y %y` | year: 2025 or 25 | `%Y → 2025` |
| `%m %b %B` | month: 01, Jan or January | `%b → Jan` |
| `%d %-d` | day: 05, or 5 with no padding | `%-d → 5` |
| `%a %A` | weekday: Fri or Friday | `%a → Fri` |
| `%j` | day of the year | `%j → 031` |

## Clock

| | | |
|-|-|-|
| `%X` | locale time | `%X → 17:05:00` |
| `%H %I` | hour: 24 hour or 12 hour | `%H → 17` |
| `%M %S` | minute and second | `%M → 05` |
| `%f %3f` | fraction of a second, or 3 digits of it | `%3f → 250` |
| `%p` | AM or PM | `%p → PM` |
| `%Z %z` | the zone: BST, or +0100 | `%Z → BST` |

## Duration

| | | |
|-|-|-|
| `iso` | an ISO 8601 duration | `iso → PT1H30M` |

## Boolean

A format is any two different characters: the symbol for true and then the one for false. A cell may be written as true or false, as 1 and 0, x and o, or as the column's own two symbols; the format only says how it is shown. Not a space, a ] or a %.

|  |  |  |
| --- | --- | --- |
| `10` | 1 for true, 0 for false | `10 → 1` |
| `xo` | x for true, o for false | `xo → x` |
| `XO` | X for true, O for false | `XO → X` |
| `✓✗` | any two characters you like | `✓✗ → ✓` |

## GPS

A point is shown as written, in decimal degrees, unless a format says otherwise. Longitude comes first, with E or W, then latitude, with N or S.

|  |  |  |
| --- | --- | --- |
| `dms` | degrees, minutes and whole seconds | `dms → 0°7′40″W 51°30′26″N` |
| `dms.1` | with places of a second, up to 9 | `dms.1 → 0°7′40.1″W 51°30′26.6″N` |

## Color

With no format a color is shown as it was written, and one a formula made in OKLCH.

|  |  |  |
| --- | --- | --- |
| `oklch` | lightness, chroma and hue | `oklch → oklch(62.796% 0.25768 29.234)` |
| `hex` | the sRGB of it, brought into gamut | `hex → #ff0000` |
| `fill` | the cell filled with it and no text, in the app | `fill → a red cell` |

## String

Text wider than its column spills over the empty cells to its right, unless a format says otherwise. The format only matters where the column has a width.

|  |  |  |
| --- | --- | --- |
| `clip` | cut off at the edge of the column | `clip → a long no` |
| `wrap` | carried on to more lines inside the column | `wrap → a long / note` |

## Scale

[`;`scale]

|  |  |  |
| --- | --- | --- |
| `;` | then a scale word: the number is shown as so many of it, and the word follows | `.1f; ppm → 5.0ppm` |
