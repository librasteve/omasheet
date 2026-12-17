# Format popup examples

The list under "Format examples for <type>:" in `Set format…`, one section per column type, in the order shown. `general` leads wherever the type takes it.

`<u>` is the column's unit, and `<CUR>` its currency code.

## no type

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |

## Integer

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |
| `'d` | grouped in threes |
| `x` | hex |
| `#x` | hex with 0x |
| `#08x` | hex, eight digits |
| `o` | octal |
| `#o` | octal with a leading 0 |
| `b` | binary |
| `08b` | binary, eight digits |

## Hex, Rgb

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |
| `x` | hex, no prefix |
| `#x` | hex with 0x |
| `#08x` | hex, eight digits |
| `08X` | eight digits, capitals |

## Octal

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |
| `o` | octal, no prefix |
| `#o` | octal with a leading 0 |
| `03o` | three digits at least |

## Binary

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |
| `b` | binary, no prefix |
| `#b` | binary with 0b |
| `08b` | eight digits |

## Decimal, Float, Percent, Fraction

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |
| `'.2f` | grouped, two places |
| `.2f` | two places |
| `.0f` | no places |
| `+.1f` | a sign, one place |
| `.3g` | three significant digits |
| `.3e` | e notation, three places |

## Complex

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |

## Scientific

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |
| `.2f` | (nn) style, 2 places |
| `.3e-3` | (nn) style, e notation |
| `±.2f` | ± uncertainty, 2 places |
| `±.3e-3` | ± with e notation |
| `~.2f` | value only, 2 places |
| `~.3e-3` | value only, e notation |

## Quantity, with a unit

| Format | Shows |
|--------|-------|
| `<u>; general` | adjusts & rounds for legibility |
| `<u>` | the unit in the head |
| `*<u>` | the prefix that suits each |
| `<u>; .1f` | (nn) style, 1 place |
| `<u>; ±.1f` | ± uncertainty, 1 place |
| `<u>; ~.1f` | value only, 1 place |
| `<u>; ~.3e-3` | value only, e notation |
| `<u>; .10s` | 10 digits if exact |
| `<u>; v` | the unit in each row |
| `<u>; v.1f` | in each row, 1 place |
| `<u>; v_` | unit in row, spaced |

## Quantity, no unit

| Format | Shows |
|--------|-------|
| `general` | adjusts & rounds for legibility |
| `; .10s` | own unit, 10 digits |
| `; _.10s` | as above, a space |
| `; .3e` | e notation |
| `; ±.3e` | ± e notation |

## Angle

The Quantity lists above, with these after the first two lines.

| Format | Shows |
|--------|-------|
| `dms` | 45°30′30″ |
| `dms.1` | 45°30′30.0″ |

## Time

| Format | Shows |
|--------|-------|
| `<u>; general` | adjusts & rounds for legibility |
| `<u>` | the unit in the head |
| `*<u>` | the prefix that suits each |
| `%H:%M:%S` | +01:30:00, may pass 24h |
| `%H:%M` | +01:30 |
| `%M:%S` | +90:00 |

## Currency

| Format | Shows |
|--------|-------|
| `<CUR>; general` | adjusts & rounds for legibility |
| `<CUR>` | code in head, 2 places |
| `<CUR>; $` | the sign in each row |
| `<CUR>; $.0f` | the sign, no places |
| `<CUR>; $'.2f` | sign, grouped, 2 places |
| `<CUR>; $>` | sign after the number |
| `<CUR>; .4f` | four places |
| `<CUR>; v` | the code in each row |
| `<CUR>; .8f` | eight places, for a coin |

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
| `general` | adjusts & rounds for legibility |
| `iso` | PT1H30M |

## Boolean

| Format | Shows |
|--------|-------|
| `10` | 1 and 0 |
| `xo` | x and o |
| `XO` | X and O |
| `✓✗` | a tick and a cross |

## String, Email, Url

| Format | Shows |
|--------|-------|
| `clip` | cut at the edge |
| `wrap` | carried on to more lines |

## Uuid

No examples.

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
