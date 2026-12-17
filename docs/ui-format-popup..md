# Format popup examples

The list under "Format examples for <type>:" in `Set format…`, one section per column type, in the order shown. `general` leads wherever the type takes it.

`<u>` is the column's unit, and `<CUR>` its currency code.

## no type

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |

## Integer

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |
| `'d` | grouped in threes |
| `08d` | eight digits |

## Hex, Rgb

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |
| `x` | hex, no prefix |
| `#x` | hex with 0x |
| `#08x` | eight digits |
| `08X` | eight digits, capitals |

## Octal

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |
| `o` | octal, no prefix |
| `#o` | octal with a leading 0 |
| `03o` | three digits at least |

## Binary

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |
| `b` | binary, no prefix |
| `#b` | binary with 0b |
| `08b` | eight digits |

## Decimal, Float, Percent, Fraction

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |
| `'.2f` | grouped, two places |
| `.0f` | no places |
| `+.1f` | a sign, one place |
| `.3g` | three significant digits |
| `.3e` | e notation, three places |
| `; ppm` | see Scales |

## Complex

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |
| `.2f` | two places |
| `.0f` | no places |
| `.3g` | three significant digits |
| `.3e` | e notation |

## Scientific

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |
| `.2f` | (nn) style, 2 places |
| `.3e-3` | (nn) style, e notation |
| `±.3e-3` | ± with e notation |
| `~.2f` | value only, 2 places |

## Quantity, with a unit

| Format | Shows |
|--------|-------|
| `<u>; general` | natural, but inexact |
| `<u>; .2f` | unit in head, 2 places |
| `v<u>` | unit in each row |
| `v<u>; .3e` | same, e notation |
| `*<u>` | adjust prefix by row |

## Quantity, no unit

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |

## Angle

The Quantity lists above, with these after the first two lines.

| Format | Shows |
|--------|-------|
| `dms` | 45°30′30″ |
| `dms.1` | 45°30′30.0″ |

## Time

The Quantity lists above, with these after the first two lines.

| Format | Shows |
|--------|-------|
| `%H:%M:%S` | +01:30:00 |
| `%H:%M` | +01:30 |
| `%M:%S` | -90:00 |

## Currency

| Format | Shows |
|--------|-------|
| `<CUR>` | code in head, 2 places |
| `$<CUR>` | symbol in each row |
| `$<CUR>; '.0f` | grouped, no places |
| `$><CUR>` | symbol after |
| `<CUR>; .4f` | four places |
| `v<CUR>` | code in each row |
| `$c<CUR>` | in cents (or pence) |

## Date

| Format | Shows |
|--------|-------|
| `%d %b %Y` | 31 Jan 2025 |
| `%a %-d %b %Y` | Fri 31 Jan 2025 |
| `%A %d %B %Y` | Friday 31 January 2025 |
| `%Y-%m-%d` | 2025-01-31 |
| `%d/%m/%Y` | 31/01/2025 |
| `%x` | as the locale writes it |

## Clock

| Format | Shows |
|--------|-------|
| `%H:%M` | 17:05 |
| `%H:%M:%S` | 17:05:00 |
| `%-I:%M %p` | 5:05 PM |
| `%X` | as the locale writes it |

## Datetime

| Format | Shows |
|--------|-------|
| `%d %b %Y %H:%M` | 31 Jan 2025 17:05 |
| `%Y-%m-%d %H:%M:%S` | 2025-01-31 17:05:00 |
| `%d/%m/%Y %H:%M %Z` | 31/01/2025 17:05 BST |
| `%a %-d %b %H:%M` | Fri 31 Jan 17:05 |
| `%c` | as the locale writes it |

## Duration

| Format | Shows |
|--------|-------|
| `general` | natural, but inexact |
| `iso` | PT1H30M |

## Boolean

| Format | Shows |
|--------|-------|
| `10` | 1 and 0 |
| `xo` | x and o |
| `XO` | X and O |
| `✓✗` | a tick and a cross |

## String, Email, Url, Uuid

| Format | Shows |
|--------|-------|
| `clip` | cut at the edge |
| `wrap` | carried on to more lines |

## GPS

| Format | Shows |
|--------|-------|
| `dms` | 51°30′27″N 0°7′40″W |
| `dms.1` | 51°30′26.6″N 0°7′40.1″W |

## Color

| Format | Shows |
|--------|-------|
| `oklch` | oklch(62.8% 0.258 29) |
| `hex` | #ff0000, in sRGB |
| `fill` | the cell filled, no text |
