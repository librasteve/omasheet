# The file format

An `.omx` file is plain text: constants, functions, sheets and plots, in any order.
A line that starts with `//` is a comment. It is plain text to Markdown, where a `#` line would be a heading.

```omx
// Optional: the time zone of the file.
zone Europe/London

// A named value, and a function.
const TaxRate = 20%
fn WithTax(x) = x * (1 + TaxRate)

=sheet Sales

// Optional: the type of a column.
Revenue : Decimal

// A cell that starts with = is a formula.
| Month | Revenue | Cost         | Profit | Gross |
| ----- | ------- | ------------ | ------ | ----- |
| Jan   | 10000   | 6000         | *      | *     |
| Feb   | 12000   | = 7000 + 500 | *      | *     |

// A computed column: one formula, every row. The header row names it where
// it goes, and its cells are *.
Profit := Revenue - Cost
Gross  := WithTax(Revenue)

=end sheet
```

## Sheets

- `=sheet Name`, then a header row and data rows, written as a Markdown
  table, and a line `=end sheet` under it. `=sheet[Name]` is the same as `=sheet Name`, and the bare `sheet Name` of older files is an error. Every line that starts with `=` has a blank line over it and under it (a `//` comment directly over it stays with it), so that a Markdown reader shows the file as the text and tables it is, and the app writes it that way. A sheet, a view or a plot is written between its `=` line and its `=end` line; one that is only a head, `=sheet Top := Sales |> head(3)` or `=view Passengers := dataframe['titanic.parquet']`, is a line alone and has no end.
  The table has each line between outer pipes, `| a | b |`, cells separated by `|`,
  and a `| --- | --- |` line under the header row. A sheet is then a table
  wherever the file is shown as Markdown, a sheet of one column too.
- The outer pipes and the `---` line may be left out, as in older files:
  `a | b`. A header row that starts with `|` says the sheet has outer pipes.
  Without them, a `|` at the start or end of a row is an empty cell.
- The app writes every sheet it changes as a Markdown table, lined up.
- `Name := expression` after the rows is the formula of a computed column.
  The header row names the column, anywhere among the others, and each of
  its cells is `*`.
- A computed column may be written as a
  [sequence](expressions.md#sequences-with-), `Odd := 1, 3 ... Inf`, which
  fills it from the terms given.
- A computed column's formula that gives a whole vector or a range, and reads no row of its own, fills the column from the top: `Flag := 'Q' xx 6`, `N := 1..12`, `Copy := Sales.Revenue`. It is worked out once, not once a row, so `(1..6).roll() xx 6` is six rolls down the column. Shorter than the sheet, the rows after it are empty; longer is an error. One value is every row's, and a formula that reads its own row is one value a row, as before.
- A row followed by `xx N` after its last pipe is that row `N` times: `| * | * | xx 12` is twelve rows, so a sheet of computed columns says how long it is in one line. `N` is from 1 to 1,000,000, and the table needs its outer pipes. The row may hold text and numbers as well as `*`, but not a formula cell, which would be the same formula in each. The app writes a run of rows of `*` this way, and keeps a row written with `xx` together until one of its cells is changed, which splits it around that row.
- An empty cell is `Null`, and shown as nothing. Arithmetic with it gives
  `Null`, comparison with it is neither true nor false, and an aggregate
  passes over it rather than counting it as zero.

```omx
=sheet Sales

| Month | Revenue | Profit | Cost | Tax |
| ----- | ------- | ------ | ---- | --- |
| Jan   | 10000   | *      | 6000 | *   |
| Feb   | 12000   | *      | 7000 | *   |

Profit := Revenue - Cost
Tax    := Profit * 20%

=end sheet
```

`Profit` is the third column and `Tax` the fifth. A formula with no column
of its name in the header row is an error, and so is anything but `*` in a
cell of a computed column.

```omx
=sheet Loan

| Month | Opening | Interest | Payment | Closing |
| ----- | ------- | -------- | ------- | ------- |
| *     | *       | *        | *       | *       | xx 12

Month    := 'Jan', 'Feb' ... Inf
Opening  := [Closing; *-1] // 10000
Interest := Opening * 0.5%
Payment  := 300
Closing  := Opening + Interest - Payment

=end sheet
```

`xx 12` makes the sheet twelve rows long, one for each month.

### Styling

A sheet is styled in Markdown, written once for a whole column or row.

- The colons of the `---` line align a column: `:---` left, `:---:` centre,
  `---:` right. With none, numbers are set right and anything else left.
- A header cell written as Markdown styles its column: `**Qty**` is bold and
  `_Qty_` italic for the whole column, and `## Qty` is a heading of that level
  (`#` to `######`), which sets the header cell itself larger and, see below,
  declares a block of columns. They combine, `## **_Qty_**`.
- The leftmost cell of a row written the same way styles the whole row:
  `**Total**` makes every cell of the row bold, and `## Total` sets the
  leftmost cell larger and declares a block of rows.
- The markers are not part of the name or the value. `**Total**` is the
  label `Total`, so `Orders[; Item == 'Total']` still finds it, and the
  column is `Qty` to a formula. Bold and italic from a row and its
  column add up. A heading level is for the header cell and the leftmost cell
  alone, so the two never meet; the alignment is always the column's.
- Only a header cell and the leftmost cell of a row carry a style. Bare text
  anywhere else is Markdown for display, as before, and its value keeps its
  markers. To keep markers in a header or leftmost cell as they are, quote it:
  `"**Total**"`.
- The app shows the styles in the grid, and sets them with Ctrl+B, Ctrl+I,
  Ctrl+Alt+1 to 6 and Ctrl+Alt+L, E and R on whole columns or rows (alignment
  on any cells' columns), writing the markers for you. A rendered report
  sets each column's alignment, and bold and italic in its cells; a heading
  level is bold there, as a table has no headings.

```omx
=sheet Orders

| **Item**     | _Qty_ | ## Price | Net |
| :----------- | :---: | -------: | --- |
| Tea          | 3     | 4.50     | *   |
| ## **Total** | 11    | 20.75    | *   |

Net := Qty * Price

=end sheet
```

### Blocks

A heading level also declares a block, the same for rows and columns. A row whose leftmost cell has a level starts a block that runs down to just before the next row with the same level or a higher one (a smaller number), and a header cell with a level starts a block of columns the same way to the right. Lines under it with a deeper level are blocks inside it. A heading with nothing under it is only a heading.

```omx
=sheet Sales

| Region     | ## Y2025 | ### Q1 | ### Q2 | ## Y2026 |
| :--------- | -------: | -----: | -----: | -------: |
| ## EMEA    | 30       | 10     | 20     | 40       |
| ### UK     | 10       | 4      | 6      | 15       |
| ### France | 20       | 6      | 14     | 25       |
| ## APAC    | 5        | 2      | 3      | 8        |

=end sheet
```

- In the app a block shows a caret on its head, which folds the lines under it away. A row's caret stands in the row numbers and points down when the block is open and right when it is closed; a column's stands in its header and points right when open and down when closed. Both are stepped in by how many blocks they are inside, and Alt-click folds a block and the blocks inside it. The corner has a line of numbered buttons for the columns and another for the rows, each showing that dimension down to a depth on its own; 0 closes every block, 1 opens the top level, and the last number opens every block.
- The style bar reads, left to right, ↶ ↷ (undo and redo, style changes included), on Omarchy an eyedropper (pick a color, load the theme or apply a sheet as a theme: see Color below), then B, I, H (heading level), Σ (summary), alignment, width and wrap, which are stored in the file, then ❄, ⊘ and ✕, which are not. ✕ clears the selection's styles and column width after asking. B, I, H and Σ need whole rows or columns selected; on a block of cells they say so in the message bar.
- ❄ freezes the rows above and the columns to the left of the selected cell, so that they stay in view as the rest scrolls; pressed again it thaws them. With columns frozen, sideways scrolling rests with the left of a column against them, and goes on until the last column is there. Like hiding, it belongs to the view and is not kept in the file.
- The style bar's ⊘ menu hides the selected columns, or rows when whole rows are selected, and a double line marks where something is hidden. Each hide is a step: Show last undoes the latest, Show all brings everything back, and Hide again puts back what Show all took off. Hide empty hides in one step every row with nothing in it but its leftmost cell, and every column with nothing in it, which takes away the empty head column of a block; a closed block whose head is hidden shows its own summary in its place. Like folding, hiding is the view's alone and is not kept in the file. The ⇔ menu sets the selected columns' width, 4 to 160 characters, `full` to fill the window's width beside the row numbers, or auto to fit the cells, and that is kept in the file as the length of the column's `---` line: a rule wider or narrower than the cells need is a width, and one as wide as they need (as a tidy table has) is auto. A rule shorter than four characters is never a width. A width as wide as the cells is written with its rule touching the pipes, `|------------|`, which fills the spaces beside it too and so says two less: under cells of ten characters it is a width of 10, not auto. The ⇢ menu next to it sets what a long text does at its column's edge, ⇢ spill (the default), ⇥ clip or ↵ wrap, for the selected text columns, and writes it as the column's `String[clip]` or `String[wrap]`; a row with wrapped text is as tall as its longest one needs. A sheet read from a file, or of more than 3000 rows, does not wrap: its long text stays on one line. In an `.xlsx` export a wrapped column is a workbook's wrapped text. A column inside a block of columns with nothing in it is hidden by itself; a head and a summary column stay.
- Folding only hides. Hidden cells still calculate, and a formula over them includes them. Which blocks are folded is not kept in the file.
- A block of rows or columns is drawn in the app as a box: the outermost in a full line and the block inside it in a fainter, stepped-in one, and never more than two levels. A rendered page marks a block's edge with a slightly fatter gridline.
- A sheet with blocks is not sorted or filtered, and the controls for them are muted.
- A heading level sets only the header cell, or the leftmost cell, larger; the head row's other cells are ordinary data.

#### Summary rows and columns

A total goes at the foot of its block, in a summary row: a row whose leftmost cell starts with `^ `. A header cell that starts with `^ ` is a summary column, at the right end of its block. A summary line belongs to the block it is inside, so one block may be closed by several: a sum, a mean, a maximum.

```omx
=sheet Costs

| Place            | Net                   |
| ---------------- | --------------------- |
| ## EMEA          |                       |
| ### UK           |                       |
| London           | 10                    |
| Leeds            | 5                     |
| ^ ### UK sum     | = [Net; block].sum()  |
| ^ ### UK mean    | = [Net; block].mean() |
| ### France       |                       |
| Paris            | 7                     |
| ^ ### France sum | = [Net; block].sum()  |
| ^ ## EMEA sum    | = [Net; block].sum()  |

=end sheet
```

- A summary line is never a head and never ends a block, whatever level it has. Without a level it belongs to the innermost block around it. With one, `^ ## EMEA sum`, it belongs to the nearest block headed by that level, which is how `EMEA sum` closes EMEA and not France, where both end together. The level also sets the line larger, as a heading does. The marker comes first and combines with the others: `^ ## **Total**`.
- Folding a block hides everything under its head, its summary lines too, and the head shows the values of its first summary line, in italics, so a closed sheet reads as its totals. A summary line of a block around it stays in view. The app's style bar has a Σ button that marks the selected rows or columns as summary lines.
- `[Net; block]` in a summary row is the lines the block sums: those with no heading level and not themselves summary lines, so nothing is counted twice.

## Views: a sheet whose rows are in Parquet or CSV

A sheet may read its rows from a Parquet or CSV file instead of holding them:

```omx
=view Sales := dataframe['data/sales.parquet']

Month   : String
Revenue : Integer
Cost    : Integer

Profit := Revenue - Cost

=end view
```

`view` takes the place of `sheet` and closes the sheet before it. The
string names one Parquet or CSV file, read from beside the `.omx` file. No
row is written in the file, and the row count comes from the Parquet.

A CSV is named the same way, `dataframe['data/sales.csv']`, and is read
through a Parquet copy kept in the cache, so everything below holds for it
too. Its column types are not written in the file, so they are worked out
from its first 10,000 rows: a schema line must say what was found. A column
of plain numbers with a point, `1.5`, `2.25` and `4`, is `Decimal`, read
exactly, with as many places as the most any value has (up to 18); a column
of whole numbers is `Integer`. A column with an exponent (`1.5e3`), a `NaN`
or `Inf` is `Float`, and one with more than 18 places is `String`, which keeps every digit. Parquet carries its types, and
is read as they are, except that a `decimal` column holding a value of more than 18 places, or 20 digits before the point, is `String`, which keeps every digit. A Parquet column stored as `Float` (a price, say) can
be read as exact decimals all the same: give its schema line `Decimal`, as
in `Price : Decimal`, and it is converted as it is read.

A column whose name in the file is not a name a formula could write — one
with a space or a slash in it, which Parquet allows and omasheet does not —
is given a name here with a `from` clause:

```omx
SiblingsSpousesAboard : Integer from 'Siblings/Spouses Aboard'
```

The quoted name is the file's, used to find the column and to check it; the
name on the left is what formulas use. Form it from the file's own, dropping
whatever a name has no room for, rather than shortening it: `Siblings` would
say something this column does not. A column the file holds and no schema
line names is reported with such a name in the help. Nothing in the file is
renamed, and a sheet that holds its own rows has no use for a `from`, so one
there is reported.

The schema lines are the columns, in the order they are written, and they
say what the file is expected to hold: a column the file holds under another
type, or holds and the schema does not mention, is reported rather than
quietly taken from either side. A view with no schema lines at all takes
its columns from the file, which is how a source is read before its schema
has been written down.

Otherwise the sheet is a sheet: its columns are selected and indexed as any
other, a `:=` column over them calculates for every row, and an aggregate
reads the whole column. What it cannot do is hold an edited cell — there is
no text behind a cell whose row lives in Parquet — so the app shows such a
sheet without editing it, and says so if you try: the way to edit the data
is `omasheet import sales.parquet`, which makes an `.omx` holding the rows
itself.

`examples/analysis.omx` is a working one, over `examples/titanic.parquet`.

## Sheets calculated from an expression

`=sheet Name := expression` makes a sheet of another sheet and the stages
over it ([Sheets from sheets](expressions.md#sheets-from-sheets)):

```omx
=sheet Dearest  := Passengers |> sort(Fare, desc) |> select(Name, Fare) |> head(5)

=sheet ByClass  := Passengers |> group_by(Pclass) |> agg(Fare.mean(), Aboard := Name.len())

=sheet Against  := Sales |> join(Goals, Month, left)

=sheet Takings  := Sales |> group_by(Region) |> apply(Takings)
```

It has no rows in the text and no header row: its columns and its rows are
what the expression gives, worked out whenever the file is. A filtered,
sorted or selected sheet is a view of its source, each column the source's
own, with its name and its type. A grouped sheet has a row for each group,
its key columns first and an aggregate after them, and a joined sheet a row
for each pair of rows matched, the left sheet's columns and then the other's.

All of them are read-only, as a view is: nothing is ever written back to
the sheet they come from, and a cell of one cannot be edited. Its formula
is its text, so that is what is changed — in the app, by the box at the top.
A sort in the app's grid of a sheet made by a filter, a sort or a
selection is written into its formula, as a `|> sort(…)` at the end; a
grouped or joined sheet is sorted in the grid alone, as a view is, its
formula ending in a stage nothing can come after.

Exporting one writes its rows as values; importing them back gives a sheet
of those values, since nothing in a worksheet says how they were made.

## Sheets of formulas alone

A sheet written as `:=` lines with no table of its own has no cells to
write:

```omx
=sheet PerHead

Class       := Passengers[Pclass; *]
Fare        := Passengers[Fare; *].Decimal().round(2)
GroupSize   := Passengers[Family; *] + 1
FarePerHead := (Fare / GroupSize).round(2)

=end sheet
```

Its columns are those lines, in the order they are written, and there is no
header row and no `*` to write for a cell. Its length is the length of the
sheets its formulas pick a row of with `*`: `PerHead` has a row for every
row of `Passengers`, whether those rows are in the text or in a Parquet
file. Where several are read, the longest says how many rows there are, and
a row past the end of a shorter one is empty, as any row outside a sheet is.

An aggregate reads a whole column rather than a row, so a sheet of
aggregates is one row long:

```omx
=sheet Summary

Aboard   := Passengers.Survived.count()
Lived    := Passengers.Survived.sum()
MeanFare := Passengers.Fare.mean().round(2)

=end sheet
```

Otherwise the sheet is a sheet: its columns are selected and indexed as any
other, and an aggregate reads the whole column. What it cannot hold is a
written cell: there is no text behind one, and no row of its own to add or
delete, so the app refuses those, and a data column with them. Its formulas
are its text, so those are edited as any sheet's — typing into one of its
cells changes that column's formula, a column may be renamed, and another
`:=` column added after it.

Exporting one writes its rows like any other sheet's; importing them back
gives the header row and the `*` cells, since nothing in a worksheet says a
sheet's rows were derived.

## Types

`Integer`, `Hex`, `Rgb`, `Octal`, `Binary`, `Decimal`, `Fraction`, `Percent`,
`Float`, `String`, `Boolean`, `Date`, `Clock`, `Datetime`, `Duration`, `Url`,
`Email`, `Uuid`, `GPS`, `Color`, and `Quantity` or a kind of it, `Time` among them.
A column with no `Name : Type` line takes its type from its cells.
A `Name : Type` line makes the column strict: a cell written in it, an imported value and a formula's result must be of that type ([Law 4](https://omasheet.org/type-laws/#law-4-typed-columns-are-strict)). Nothing is converted for you: `1` is not a `Decimal`, which is written `1.0`, and a formula that gives another type needs the conversion written, `(Profit / Revenue).Percent()`. Setting a type in the app writes the line and leaves the cells as they are, so one that does not fit is an error to put right. A column with no type line takes the narrowest type that holds all its cells, each shown as its own contents give it ([Law 4](https://omasheet.org/type-laws/#law-4-typed-columns-are-strict)). The file keeps each cell as it was entered.
`Integer` was called `Int` before, and a column declared that way is still
read as one; `Integer` is what is written.

| Type | Written |
|---|---|
| `Integer` | `42`, `1_000_000` |
| `Hex` | `0xff`, `0xFF_FF` — an `Integer` shown in base 16 |
| `Rgb` | `0x0000ff`, `0xff` — a `Hex` shown with six digits at least, as CSS writes a color |
| `Octal` | `0o17` — an `Integer` shown in base 8 |
| `Binary` | `0b101` — an `Integer` shown in base 2 |
| `Decimal` | `19.99`, `1.0`, always with a point — exact to [eighteen places](https://omasheet.org/type-laws/#lemma-decimal-scale), with 20 digits before the point; more is a `Fraction`. A format says how many are shown, `Decimal[.2f]`, and changes only that |
| `Fraction` | `1/7`, `2 3/4`, `3/1` — the exact rational, of integers of any size. It is never rounded and never lowered. It takes a number format as a `Decimal` does, `Fraction[.3e]`, which shows its values as decimals |
| `Percent` | `20%`, `12.5%` — exact, shown as a percentage in full, as a `Decimal` is, unless it has a format: a `Decimal`'s, as `Percent[.1f]`, which shows `41.7%` for `41.667%`, or `general`, which shows two places and marks a cut, `41.67%·` |
| `Float` | `1.5e3`, `Inf`, `-Inf`, `NaN` — floating point |
| `Scientific` | `10.5(3)`, `10 ± 0.3` — a value with its measurement uncertainty, each a `Float`; one with no uncertainty is written `10.5(0)`. Its format, in brackets, is a number format as for a `Float`: with nothing before it the value is shown as `10.5(3)`, with `±` before it as `value ± uncertainty`, and with `~` before it as the value alone, at the places the uncertainty gives: `Length : Scientific[.4f]`, `Scientific[±.3e-3]`, `Scientific[~.2f]`. The conversion `s` lets the uncertainty lead: a value with one is shown by it, whatever the precision, and a value with none is shown to the precision as significant digits, in `g` form: `Scientific[.9g]` shows `1.0545718176e-34` as `1.05457182e-34` and `6.674 30(15)e-11` as it is |
| `Quantity` and its kinds | `5kg`, `300cm`, `9.81m.s^-2`, `10.5(3)e-3kg`, `20°C` — a number and an SI unit, written with no space; a `Scientific` magnitude, so it carries an uncertainty. The uncertainty is written in brackets, `90(1)°`, or after a `±`, `90° ± 1°`, `5kg ± 300g`, with the unit on either side or both. A column is declared `Quantity` for any dimension, or one of its kinds (`Length`, `Mass`, `Force`, `Energy`, `Pressure`, ...), which admits only a unit of that dimension: `Load : Mass`. `Angle` holds `rad`, `°` or `45°30′`, and a bare `Angle` is in degrees shown to three places in each row, `Angle[v°; .3f]`; `Angle[dms]` shows degrees, minutes and seconds, `45°30′30″`, and `Angle[dms.1]` a place of a second; `SolidAngle`, `AngularSpeed`, `LuminousFlux` and `Illuminance` hold `sr`, `rad.s^-1`, `lm` and `lx`. `Data`, `DataRate` and `DataDensity` hold `B`, `GiB`, `Mb`, `MiB.s^-1` or `Gbps`, and `Gb.m^-2`. `Tokens`, `TokenRate`, `Flops`, `FlopRate`, `Operations`, `OperationRate` and `Pixels` hold `tok`, `tok.s^-1`, `flop`, `FLOPS`, `op`, `OPS` or `IOPS`, and `px`. A cell in another unit of it is converted to the column's unit, which is the preferred unit of the kind (`kg` for `Mass`) or the one in brackets, `Load : Mass[g]`; a bare number is read in that unit. The column's head says its unit once, `Mass[kg]`, in full whatever the width it takes, and its cells are numbers: `5`, `0.3`, `7.50(20)e-3`. The flags of the unit, `*`, `^`, `v`, `_` and `$`, are written before it, `Mass[vg; .1f]`, `Currency[$EUR]`; the older form, with them after the `;`, is read too and written back as this. After a `;` a number format as a `Scientific` takes may follow: `Mass[mg; .1f]`. A `v` flag, `Mass[vg; .1f]`, puts the unit down in each row too, `5000.0g`; the head still says it, `Mass[g]`. A `*` before a metric unit, `Length[*m]`, shows each value with the prefix that gives it the shortest form, a power of a thousand, in each row: `1.5km`, `2mm`; the head holds no unit. It takes the unit without a prefix (`*g`, not `*kg`), and a bare `*` of a kind takes its preferred unit. The bit and the byte take the binary prefixes, powers of 1024, `Data[*B]`: `1536B` is `1.5KiB`. The unit may be left out before the `;`, `Quantity[; .10g]`, and each value is then shown in its own unit, as it has no one unit for a head, and `v` is an error there; with the conversion `g` and ten places, `Quantity[; .10g]`, a derived value with no uncertainty is shown in ten significant digits, as `1.054571818e-34J.s`, rather than as `0J.s·`. A `_` flag, `Quantity[; _.10g]`, sets the unit apart from its number by a space, `6.022e+23 mol^-1`; with a unit in the head it is written `v_`, `Mass[v_g; .1f]`; a number shown cut has its `·` after the unit. A unit is shown as the SI recommends, `m⋅s⁻¹` and `kg⋅m²`, in the head and in each row, and is read in that form as well as `m.s^-1`; a `^` flag, `Speed[^m.s^-1]`, shows it as it is written in a file instead. The flags are written in any order, before the width and places. A table printed or put in Markdown names the unit after the column, `Load [kg]`, and a value in a sentence keeps its unit. See *Units* in the expressions guide |
| `Complex` | `3+4i`, `-1.5-2i`, `2i` — a real and an imaginary part, each a `Float`; a real number is written with both, `3+0i`; a format of a number with places, `Complex[.2f]`, shows both parts by it, `3.00+4.00i` |
| `String` | `hi` or `"hi"`  (escape \|). Its format, in brackets, says what a cell wider than its column does: nothing said, the text spills over the empty cells to its right; `String[clip]` cuts it off at the column's edge; `String[wrap]` carries it on to more lines inside the column. `Url` and `Email` take them too |
| `Boolean` | `true`, `false`; a `Boolean` column also reads `1` and `0`, `x` and `o`, `X` and `O`. Its format, in brackets, is any two different characters, the symbol for true and then for false: `Boolean[10]`, `Boolean[xo]`, `Boolean[XO]`, `Boolean[✓✗]` (not a space, `]` or `%`), and the column reads its own two as well; with none it shows `true` and `false` |
| `Date` | `2025-01-31` |
| `Clock` | `09:30`, `09:30:15`, `09:30:15.5` — a time of day |
| `Datetime` | `2025-01-31T09:30`, `2025-01-31T09:30:15.123456` |
| `Duration` | `PT1H30M`, `P1DT6H`, `-PT30M` (ISO 8601 only) — the exact span between two moments, held to the microsecond, and shown as ISO 8601. It has no unit and takes no number format; a quantity of time is a `Time`, and `.Duration()` and `.Time()` cast between them |
| `Time` | `139s`, `90min`, `1.5h`, `250ns`, `10.5(3)s`, or `+11:30`, `-0:00:30.5`, `+128:04:15` (a sign, then hours, minutes and perhaps seconds) — a quantity of time, a kind of `Quantity` as `Length` is, held as a float with its uncertainty. Its head shows the unit, `Time[s]`, and the cells are numbers; `Time[h; .2f]` shows hours, and `Time[%H:%M:%S]` shows `+01:30:00` |
| `Url` | `https://example.com`, `mailto:name@example.com` |
| `Email` | `name@example.com` |
| `Uuid` | `7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f` |
| `GPS` | `-0.1278,51.5074`, and `<-0.1278,51.5074>` in a formula — a point on the Earth: longitude then latitude in decimal degrees on WGS84, as GeoParquet has them, each a `Float`, within 180 and 90. `GPS` is `GPS_PointXY`; `GPS_PointXYZ` adds an altitude in metres, `-0.1278,51.5074,35.2`, and `GPS_PointXYZM` an altitude and a measure, `-0.1278,51.5074,35.2,12.0`, the geometries of GeoArrow and GeoPolars, and a column holds one of them. A cell is read as one when its longitude and latitude have a decimal point (so `1,000` and `3,4` stay what they were), by how many parts it has; in a declared column a whole number is a part too, `0,51`, and a space after a comma is allowed and not kept. It is written back as the shortest text that reads as the same floats. It is a value of its own, not text: it has no arithmetic or order, and is equal to another when each part is. A Parquet file holds a column of points as GeoParquet does, with the file's `geo` metadata: `Point` and `Point Z` in the native encoding, the struct of floats that Polars and GeoArrow hold, and `Point ZM`, which GeoParquet 1.1 takes no other way, as Well-Known Binary. Both encodings are read from another tool. A timestamp, speed or heading is a column of its own, never part of the point. Its format, in brackets, is `dms`, which shows degrees, minutes and seconds, longitude first, `GPS[dms]`: `0°7′40″W 51°30′27″N`, and `dms.1` gives places of a second, `0°7′40.1″W 51°30′26.6″N`; an altitude follows as `35.2m` and a measure as `M12` |
| `Color` | `#ff8800`, `oklch(70% 0.15 30)`, `oklab()`, `lch()`, `lab()` (CIE, D50), `rgb()`, `hsl()` and `<red>`, as CSS Color Level 4 writes them, each with `/ alpha`. A named color is written in angle brackets, so `red` is not a literal. A column declared `Color` also reads a short hex, `#f80`; an undeclared column does not, so `#123` stays text. Text read as a color, by `Color(text)` or from a file of data, may be a bare name. A lightness out of range, a negative chroma or an alpha outside 0 to 1 is an error. A cell is shown as written, with a swatch in the app; `Color[oklch]` or `Color[hex]` shows it in one form, a color outside sRGB brought into it as CSS has it, and `Color[fill]` fills the cell with it in the app, with no text (elsewhere it is shown as written). No order; two are equal when they are the same color. Parquet, CSV, JSON and XLSX hold the text, and a view may declare a column of text `Color` |

A division by zero is `Inf`, `-Inf` or `NaN`, which are `Float`s. A column
left to its cells is as wide as they are, so one that holds such a value is a
`Float` column, and a Parquet export writes it as one, with every value kept.
A column declared `Decimal`, `Fraction` or `Percent` cannot hold one: its cell
is an error that says to declare the column `Float`, leave out its type, or
guard the division.

A `_` may stand anywhere among a number's digits, before or after the
point, to group them: `1_000_000`, `10_00_000`, `0.000_1`, `0xFF_FF`. It
may not stand in an exponent.

`Hex`, `Octal` and `Binary` hold what an `Integer` holds and show it in
their own base, after a lower-case `0x`, `0o` or `0b`; the prefix and the
hex digits are read in either case. A leading `0` alone is decimal: `017` is
17. A negative one is shown as its 64-bit two's complement, so `-255` in a
`Hex` column is shown `0xffffffffffffff01`, and is written in the file as
`-0xff`, which reads back as the same number. Each goes into arithmetic where an `Integer`
does, but a column of one takes only its own literal, and a formula converts
with `.Hex()` and the like. Arithmetic on two of one
base gives that base, but for `/`, and on any other mix gives an `Integer`:
`0xF0 + 0x0F` is `0xff` and `0xF0 + 1` is `241`. A format on the column
shows the number by its conversion instead: `Hex[08X]` shows 255 as
`000000FF`. The conversion is one of the column's own base: `x` or `X` for `Hex`, `o` for `Octal`, `b` or `B` for `Binary`, and any other is an error. `Hex(x)`, `Octal(x)` and `Binary(x)` convert as `Integer(x)`
does.

`Rgb` is `Hex` shown with six digits at least, `0x0000ff`, as CSS writes a
color: `<blue>.Rgb()` is `0x0000ff` where `<blue>.Hex()` is `0xff`. It has
no literal of its own: an `Rgb` column takes any hex cell, `0xff` or
`0x0000ff`, and shows it with six digits. `Rgb(x)` converts as `Hex(x)` does.

A `Clock` and a `Datetime` may carry a fraction of a second after the
seconds: `09:30:15.5`, `2025-01-31T09:30:15.123456`. The fraction always
goes with the seconds, since `09:30.5` would say which of minutes or seconds
it belonged to only by convention. A `Clock` is held in nanoseconds and takes
up to nine digits; a `Datetime` is held in microseconds and takes six, and a
seventh is reported rather than quietly dropped. What is shown is the digits
held and no more, so `09:30:15.5` comes back as it was written.
`millisecond`, `microsecond` and `nanosecond` give what is left after the
second.

A `Duration` is the exact span between two moments, held in microseconds as a Polars `Duration`. It is written and shown in ISO 8601 only: `P`, then weeks and days, then `T` and hours, minutes and seconds, each number before its letter. Only weeks, days, hours, minutes and seconds are taken; `P1Y` and `P1M` are refused, since a year and a month are not a fixed length. Only the seconds take a fraction, to six digits. A `Duration` has no unit, so `139s` is not one: it is a `Time`, and the cell says so. Scaling a `Duration` by a plain number, `PT1S / 3`, still gives whole microseconds. A Parquet file holds it as a Parquet duration. A name shaped as an ISO duration, such as `P1D`, is read as one.

A `Time` is a quantity of time: a number and a unit of time, `s`, `min`, `h`, `d`, `wk`, `yr` and every prefix of the second, `ms`, `μs`, `ns`, `ps`, `fs`, or a signed clock, `+hh:mm:ss.x`, where the sign is what makes it a time and not a time of day: `+11:30` is 11 hours 30 minutes and `-0:00:30.5` is minus half a minute and a half; the hours may pass 24, `+128:04:15`, but minutes and seconds are below 60. It is a kind of `Quantity` of the dimension of time, with the unit `s`, and is handled as a `Length` is: a bare `Time` column is `Time[s]`, with its head saying so and its cells numbers; `Time[h; .2f]` shows hours to two places; a bare number in a `Time[min]` column is read in minutes; and a value may have an uncertainty, `10.5(3)s`. `Time[%H:%M:%S]` shows `+34:05:30`. A format may have any of `%H`, `%M` and `%S`, each once, with any text between them: `%H:%M`, `%M:%S`, `%Hh %Mm`. The largest one it has is not capped, so `%M:%S` shows 90 minutes as `+90:00`, and the time is rounded to the smallest, so `%H:%M:%S` is whole seconds and `%H:%M` whole minutes. A fraction of a second is shown by `%.f` after `%S`, in as many digits as it needs and none for a whole second, or by `%.3f`, in three (one to six): `%H:%M:%S%.3f` shows `+00:00:30.500`. Such a format is for showing only, and a copy of a cell takes the whole `+hh:mm:ss`. A column left to its cells, one of them written as a clock, is shown as clocks. It is held as a float, so it has no limit but a float's, and it is calculated by the engine rather than Polars. `.Duration()` makes a `Duration` of a `Time` where it is exact to the microsecond and has no uncertainty, and `.Time()` makes a `Time` of seconds of a `Duration`; the two are not added or compared until one is cast.

A cell's written form says its type: `true`, `42`, `19.99`, `1/7`, `1.5e3`,
`20%`, `2025-01-31` and `09:30` read as a `Boolean`, an `Integer`, a
`Decimal`, a `Fraction`, a `Float`, a `Percent`, a `Date` and a `Clock`
wherever they stand. A `Name : Type` line is what holds the whole column to one
type, and gives it a format. The app shows a type
[muted](app.md#the-app) where it comes from the cells and plain where it is
declared.

Text written bare may hold Markdown: `a **slow** start`,
`see the [lease](lease.pdf)`. The app shows it as that, and so does a
[rendered document](interop.md#markdown). Text in quotes is as it is:
`"2 * 3 * 4"`. So is the text a formula makes, as it is written in single
quotes there (a cell's text is in double quotes and code's in single); a value read from a cell is Markdown or not as that cell is.
`omasheet print` shows every cell as it is written.

A `Url`, an `Email` and a `Uuid` are text read as something narrower. A
column of one keeps the text that was written and takes only text that reads
as one, so a cell that is not an address says so where it is. No cell carries
one of these by its written form, so a column is one only where the line says
it: text that came in from another file stays text until it is declared, or
read as one by name — `Contact.Email()`, which marks the cells that do not read
as one and leaves the rest of the file calculating.

What reads as one is kept plain. A `Url` needs a scheme and then the rest of
the address, so `https://example.com` and `mailto:name@example.com` are ones
and bare `example.com` is not. An `Email` needs one `@`, a name before it,
and a domain carrying a dot after it; nothing else about the name is read
into, so `a.b+tag@example.co.uk` is one. A `Uuid` is the thirty-six character
form, `7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f`, in either case. None of them
may hold a space. Only `.omx` keeps which one a column is: through CSV, an
XLSX Workbook, JSON or Parquet the text goes out and comes back as text.

A `GPS` point is a value of its own, not text. `p.lon()` and `p.lat()` give its parts as angles in degrees, so `p.lat() + 1°` and `sin(p.lat())` and `dms(p.lat(), 1)` work on them, `p.alt()` gives the altitude of a `GPS_PointXYZ` as a `Length` in metres and `p.measure()` the measure of a `GPS_PointXYZM` as a `Float`, `GPS(lon, lat)` makes one (with a third part an altitude, with a fourth a measure), and `<-0.1278,51.5074>` is one written out in a formula. `p.split()` gives the parts as a vector and `join('GPS', lon, lat)` makes one from them, as for the other types that list parts (see `split` and `join` in [the expressions](expressions.md)). A view makes a point from the columns of its file, `Pos : GPS_PointXYZ from Lon, Lat, Alt`, longitude first, and reads GeoParquet points as they are. `a.distance(b)` is the great-circle distance between two points as a `Length`, by the haversine on a sphere of radius 6371.0088 km, so a few tenths of a percent from the distance over the ellipsoid, and `a.bearing(b)` is the initial bearing from `a` to `b` as an `Angle` in degrees from north, 0 to 360. A point is read from text with `.GPS()`: `'-0.1,51.5'.GPS()`. A CSV, an XLSX workbook or JSON has it as the text it is written as; Parquet keeps it as a GeoParquet point.

A `Color` is a point in OKLab, which OKLCH writes as lightness, chroma and hue, and arithmetic works on those coordinates and the alpha: `a + b`, `a - b`, `-a`, `a * n`, `n * a`, `a / n`, `sum` and `mean`, so `0.3*a + 0.7*b` is a blend. Nothing is clipped until it is drawn, so `a - b` of two opaque colors has alpha 0. `oklch(l, c, h)` or `oklch(l, c, h, alpha)` makes one, `Color(text)` and `x.Color()` read one, `x.Rgb()` gives its sRGB as an `Rgb` number, `0xrrggbb`, without the alpha, `x.Hex()` the same as a plain `Hex`, `x.Integer()` the same number in decimal, and a whole number up to `0xffffff` gives the color back with `.Color()`, `.lightness()`, `.chroma()` and `.alpha()` are its parts as `Float`s and `.hue()` as an `Angle` in degrees, which `oklch` takes back, `a.mix(b, share)` mixes a share of `b` into `a`, and `a.distance(b)` is the difference, ΔE in OKLab.

On [Omarchy](https://omarchy.org/), the style bar has an eyedropper. **Pick color** picks one from anywhere on the screen, with `hyprpicker`, puts it on the clipboard and writes it into the cells selected. **Load theme** puts in, after the sheet shown, a sheet of the colors of the theme in use, a row for each role of its `colors.toml`: `Role`, `Group`, `Tint : Color` and a swatch. It is called `Theme`, or `Theme_001`, `Theme_002` and on, as a copied sheet is numbered. **Apply as theme** makes a new theme of the user's, in `~/.config/omarchy/themes/<name>/`, from the `Role` and `Tint` columns of the sheet shown, worked out, so a `Tint` may be a formula; the theme in use gives any role the sheet leaves out, and its backgrounds. A role Omarchy does not know is left out, and a changed `background` sets the theme's `mode`, dark or light. The new theme is put in use. A stock theme is never changed, and a theme of the user's is replaced only if omasheet made it: its `colors.toml` begins `# Made with omasheet`. The name offered is the theme in use where omasheet made it, so applying again replaces it, and `<theme>-omasheet` otherwise. To go back, `omarchy theme set` the theme you had. From the command line, `omasheet theme load` prints the sheet and `omasheet theme apply FILE --name NAME` applies it.

A few columns read more than their own literal. A column of a [kind of quantity](https://omasheet.org/type-laws/#lemma-quantity-units) reads a bare number in its unit, as a `Time` or a `Currency` column does, and a `Boolean` column reads the symbols described below. A column of numbers and text is of any type, and each cell is as it was written. What a file keeps of a cell is the text that was entered: a number as it was written, or the text of a formula.

How the number types relate, and what a mix of them gives, is in [Choosing a number type](number-types.md#when-types-meet).

In a cell, `1/7` and `22/7` are fractions, and so is `2 3/4` for `11/4`. Neither part need be the smaller: `11/3` and `5 7/3` are fine. In a formula `1/10` is a quotient of whole numbers, which is the same `Fraction`; one may also be written in angle brackets, `<1/10>`, `<-3/4>` or `<2 3/4>`. A space goes before an angle-bracket fraction that follows a `+`, since `+<` is a shift.

Without a format, a number is shown at full precision, in the literal form of its type: see [Number display](number-display.md). What is stored is never changed by how it is shown. A column format, below, or the `general` format replaces this for its column.

### The general format

`general` rounds numbers for reading; [Number display](number-display.md#general) says how. It is a format for an `Any` or numeric column, quantities and durations included, and the only format an undeclared column takes, written with no type:

```omx
Price : Decimal[general]
Mass  : Mass[g; general]
Total : [general]
```

It may be written short as `·`, the mark it puts after what it cuts: `Decimal[·]`, `Mass[g; ·]`, `[·]`. A column's head in the app shows it that way, `Decimal[·]`, where another format shows only as `[]`. Setting it in the app writes `general`.

A whole sheet may say it once, `=sheet Sales[general]`: every column of it that takes `general` and has no format of its own is shown by it, a quantity's unit kept, `Mass[g]` as `Mass[g; general]` would be. A column with a format of its own keeps it. The sheet menu's **Set format general** and **Clear format general** write and take away the `[general]`, and the **New sheet** box has a `Format[general]` box that writes it. A sheet of formulas or a dataframe takes no `[general]`.

### Column formats

An `Integer`, `Decimal` or `Float` column may say how its numbers are shown,
after its type in brackets, as a C `printf` conversion without its `%`:

```omx
Price : Decimal['.2f]
Id    : Integer[#x]
```

A column with a format shows each number by it rather than as above: `'.2f` shows `12345.678` as `12,345.68`, with as many digits as it
takes and none cut. A tie is shown to the even digit, as `printf` does: `0.125` under `.2f` is `0.12` and `0.375` is `0.38`, as `round` does for a `Decimal` (see Rounding in `docs/expressions.md`). The value is unchanged, and the file and the cell
editor still hold it in full. The point is your locale's, and `'` groups
the whole part by your locale's separator. The app, `omasheet print` and a
rendered document all show it so (a scale word after a `;`, as `Decimal[.1f; ppm]`, shows 0.000005 as `5.0ppm`; see `docs/expressions.md`): in a document, `{{ Sales.Price[0] }}`
and `{{ Sales.Price }}` are shown by the column's format, and
`{{ Sales.Price.sum() }}`, being worked out from it, is not. See
`examples/formats.omx`.

A formula may show a value in a format of its own with `.fmt()`, which gives text: `Price.fmt('.2f')` is `12345.68`, and over a column it gives a column of text, one for each value. The format is written as a column's is, in single quotes, and must suit the value's type: `'x'` of a `Decimal` is an error, where it is written if the type is known there. An empty cell gives an empty cell.

| Part | Means |
|---|---|
| `-` | on the left of the width |
| `+` | a sign on every number |
| space | a space where there is no sign |
| `0` | the width made up with zeros |
| `'` | the whole part grouped in threes |
| `#` | the point kept, and `0x`, `0` or `0b` before hex, octal or binary |
| a number | the width, at least |
| `.` and a number | places after the point; for `d`, `x`, `o`, `b` the fewest digits |

An `Integer` takes `d` or `i` (decimal), `x` or `X` (hex), `o` (octal) and
`b` or `B` (binary); a negative one in hex, octal or binary is shown as its
64-bit two's complement, as C shows it. A `Decimal` or `Float` takes `f`
(fixed places), `e` (e notation) and `g` (whichever is shorter), or the
same in capitals. A format that does not read, or that the column's type
does not take, is an error where it is written.

A `Boolean` column takes two characters (see `examples/booleans.omx`). It reads `1`, `0`, `x`, `o`, `X`, `O` and the format's own two as well as `true` and `false`, in a declared column only: a bare `1` elsewhere is an `Integer`. The value is unchanged, and the file keeps the cell as it was entered.

A `Date`, `Clock` or `Datetime` column may say how it is shown too, after
its type in brackets, as a C `strftime` format, `%` and all:

```omx
Due   : Date[%a %-d %b %Y]
Start : Clock[%-I:%M %p]
At    : Datetime[%d/%m/%Y %H:%M %Z]
```

`%a %-d %b %Y` shows `2025-01-31` as `Fri 31 Jan 2025`. As with numbers,
the value is unchanged: the file holds it in ISO form and the cell editor
in your locale's. Names of days and months, `%p`, and `%c`, `%x` and `%X`
are your locale's.

| Part | Means |
|---|---|
| `%Y` `%y` `%C` | the year, its last two digits, its century |
| `%m` `%b` `%B` | the month: `01`, `Jan`, `January` |
| `%d` `%e` `%j` | the day of the month, space-padded, of the year |
| `%a` `%A` `%u` `%w` | the day of the week: `Fri`, `Friday`, `5` from Monday, `5` from Sunday |
| `%G` `%g` `%V` `%U` `%W` | the ISO year and week, the week from Sunday, from Monday |
| `%H` `%I` `%k` `%l` `%p` `%P` | the hour of 24 and of 12, space-padded, `AM`, `am` |
| `%M` `%S` | the minute and second |
| `%f` `%3f` `%6f` `%9f` | the fraction of a second: every digit held, or that many |
| `%F` `%T` `%D` `%R` `%r` | `%Y-%m-%d`, `%H:%M:%S`, `%m/%d/%y`, `%H:%M`, `%I:%M:%S %p` |
| `%c` `%x` `%X` | the date and time, the date, the time, as your locale writes them |
| `%z` `%Z` `%s` | the offset, `+0100`, the zone, `BST`, and seconds since 1970 UTC |
| `%n` `%t` `%%` `%]` | a newline, a tab, `%` and `]` |

Between the `%` and its letter, `-` leaves a number unpadded (`%-d` is
`5`), `_` pads it with spaces, `0` with zeros, `^` puts a name in capitals,
and a number is the width, at least. A `Date` takes no time of day and a
`Clock` no day; `%c`, `%z`, `%Z` and `%s` are a `Datetime`'s alone, in the
file's zone. A format that does not read, or that the column's type does
not take, is an error where it is written.

See `examples/types.omx` for every type at work, and `examples/formats.omx`
and `examples/datetimes.omx` for formats.

Dates and times are always written this way in the file. The app shows and
accepts them in your locale's form.

## Constants, functions, zone

- `const Keys = [Region, Month]` names a list of columns, to use again where a
  function takes columns: `Sales |> group_by(Keys)`, and the same in `select`,
  `sort` and `join`. The names are looked up in the sheet it is used on, so
  one list serves every sheet that has those columns, and it can sit beside
  plain names, as `group_by(Keys, Quarter)`. It is only for taking columns:
  it is not a value, and a list of constants or numbers is still an ordinary
  list.
- `const Name = expression`
- `fn Name(a, b) = expression` — sees its parameters, constants and sheets,
  not the row it is called from. The comment above it is its description.
- `zone Area/City` before the first sheet says which time zone the file's
  date-times are in. Without it, they are in the zone of the machine.
- `consts [; .10g]` before the first sheet is the number format the
  constants' values are shown by, as `Set format…` on the Constants tab sets
  it. Each constant that can take the format uses it. Without the line the
  format is `; _.10g`, ten significant digits and a space before the unit;
  `consts []` shows them with no format.
- `Logged : Datetime("Europe/London")` declares the zone of one column. Its
  cells are the wall clock of that zone, so what is typed in is taken there,
  and each is shown with its offset, which follows the zone's daylight
  saving: `2025-03-01T09:30+00:00`, `2025-07-01T09:30+01:00`. Comparison and
  subtraction are on the instant. Only a column of cells declares a zone, not
  one read from a file, and a zone the system does not know is an error.

## Notes

A note is text that belongs to the file, a sheet, a column, a row or a cell. It is written between `=note` and `=end note`, each on a line of its own, and is Markdown:

```omx
=note[Orders]

Orders for a **small** shop.

=end note

=sheet Orders

=end sheet
```

- The brackets say what the note is about: `=note[Orders]` a sheet or a view, `=note[Orders.Qty]` a column, `=note[Orders[;3]]` a row, `=note[Orders[Qty;3]]` a cell. A bare `=note` belongs to the file, and as many may be written as wanted.
- A sheet, column, row or cell has one note. Two notes with the same brackets (spaces in them do not matter) are an error, `there is already a note about ...`: join them into one. The bare `=note` has no brackets and is not counted.
- A note with its text on the same line is a one-liner and takes no `=end note`: `=note Here is a note`, or `=note[Orders.Qty] Units sold`. Write a paragraph on one line and let the editor wrap it: a note's lines are not broken to a width, and a blank line starts a new paragraph.
- A note is tied to what it names, not to the line after it: blank lines may separate it from its sheet, and it goes where its sheet goes.
- A sheet may hold notes alone, with no table. A note may stand among a sheet's type lines and `:=` lines, above the column it is about.
- The description of a sheet, a view or a column is a note, written over it. What describes a `const` or a `plot` is a bare `=note`.
- A report shows a sheet's note above its table and the others under it; an `.xlsx` export writes them as cell notes (a sheet's on the first header cell, a row's on its first cell); CSV, JSON and Parquet hold values only, and say that notes were left out.
- A link `[text](#Target)` in a note goes to a place in the file, written as between the brackets of `=note[...]`: `#Orders`, `#Orders.Qty`, `#Orders[;3]`, `#Orders[Qty;3]`, with no spaces. In the app it shows the sheet and selects the target; a link in a cell does the same. A note's links follow renamed sheets and columns and inserted or deleted rows. `omasheet lint` warns of one to nothing in the file, and a report or an `.xlsx` export writes its text alone.
- A note does not calculate. `omasheet print --notes` prints them after the sheets.
- A note may keep fenced code, such as the script that fills its sheet; [`omasheet code`](cli.md#command-by-command) prints it back.
- `//` is kept for the description of an `fn`, the comment the function directory shows.

## Prompts

A prompt is what an LLM is asked to build, or build again: a sheet or the whole file. It is written as a note is, with `=prompt` and `=end prompt`:

```omx
=prompt[Planets]

The eight planets in order from the Sun, with mass, radius and a computed density.

=end prompt
```

- `=prompt[Sheet]` is for a sheet, one each, and a bare `=prompt` for the whole file, any number. There are none for a column, row or cell. A one-liner takes no `=end prompt`.
- A prompt may name a sheet that the file does not have yet.
- In the app a sheet's prompt is in the notes pane, under its note, and is edited there. The file's is edited in the source view (F3).
- Nothing is built by Omasheet itself, which has no LLM. [`omasheet prompts`](cli.md#command-by-command) prints the prompts, and the omasheet skill says how an assistant applies them: ask it to `omasheet run file.omx`, or `omasheet run file.omx, Planets`. [`examples/prompts.omx`](../examples/prompts.omx) is a small worked one.
- A prompt does not calculate and is not shown by a report or an export. In the app a sheet's prompt follows the sheet when it is renamed, and goes with it when it is deleted.

## Report

A file may hold one report: Markdown calculated against the file, from a line `=report` to a line `=end report`:

```omx
=report

# Fruit report

Sales came to {{ Fruit.Total.sum() }}.

{{ Fruit }}

{{ Trend }}

=end report
```

- `{{ expression }}` is replaced by its value, a sheet's name by its table and a plot's name by the plot, as in [a Markdown report](reports.md). It needs no `files:` front matter and no `omx` fences: the report reads the file it is in.
- A note is commentary about a sheet or a cell, shown as written; the report is output, and calculated.
- It is best kept at the end of the file; what the app adds to a file goes above it.
- It calculates nothing for the file, and `omasheet print` leaves it out. `omasheet render file.omx` renders it; an expression in it that is wrong is reported there, with its line.
- In the app the report button shows it in a pane at the far right, beside the plots if they are open, in the theme's colors, drawn again as the file changes. A pencil there edits its Markdown and an eye shows the page again. No script in it is run. `Save` there writes it as Markdown (the values filled in), a web page or a PDF.

## Plots

`=plot Name` declares a plot of a sheet, with its controls as `key: value` lines, and a line `=end plot` under them. A line that starts `//` is a comment.

```omx
=plot Trend

type: line
data: Readings |> select(Time, Value, Limit)
title: Value and limit

=end plot
```

| Control | Meaning |
|---|---|
| `type` | `line`, `bar`, `pie`, `candle`, `scatter`, `area`, `stacked`, `step`, `histogram`, `box`, `heatmap`, `waterfall`, `bubble`, `donut`, `hbar`, `hstacked` or `contour`. Required |
| `data` | An expression that gives a sheet: `Readings`, or `Readings \|> filter(Site == 'North') \|> select(Time, Value)`. On one line. Required. A plot takes fewer than 10,000 rows: reduce a longer sheet with `head`, `filter` or `group_by` |
| `x` | The column of labels. The first column of `data` if left out |
| `y` | The columns of values, `Revenue, Cost`. All the others if left out |
| `y2` | Columns drawn against an axis of their own, y′, `Total`: on the right of a line, step, scatter, bar or area plot, and along the top of an `hbar`, as x′. One column at least stays on the first axis. They are drawn whether or not `y` names them. Bars and areas stand on zero on both axes. `units`, `ticks`, `origin` and `logy` are for both axes, and a fit's equation is in the column's own scale, `y′ = …`, over its axis |
| `title` | A title above the plot |
| `width`, `height` | In pixels, 100 to 4000; 640 and 360 if left out |
| `bins` | For `histogram`: how many bins, 1 to 200. From the number of values if left out |
| `k` | For `candle`: how many standard deviations the body covers (1). The wick is twice as far |
| `labels` | `x`, `y` or `both` writes each value (or its `x`) at its mark, beyond its error bar |
| `ticks` | `x`, `y` or `both` draws that axis along the edge of the plot, with a tick mark at each label |
| `units` | `x`, `y` or `both` writes the unit of a column of quantities (or of durations, `s`) at that axis; `y` also puts it after the column's name in the legend |
| `origin` | `x`, `y` or `both` makes that axis reach zero, whatever the values are. Not on a log axis |
| `logx`, `logy` | `true` makes the axis logarithmic: `x` for a line, step, area, scatter or bubble plot with numbers in `x`, `y` for a line, step, scatter or bubble. A value not above zero is left out, and error bars are not drawn |
| `fit` | `none`, `polyline`, `straight`, `quadratic` or `bezier` (`true` is `straight`): `none` draws the points alone, and is what a plot has when `fit` is left out; `polyline` joins them in order by straight segments, the line of a line plot. The others draw a dashed curve through each series of a line, step, area, scatter or bubble plot: the least-squares line or parabola, with its equation, or a smooth curve through the points. An area is shaded up to the curve, which is drawn solid with its points over the data’s x. A step keeps its own shape whatever the fit. On log axes a line is a power law or an exponential |
| `palette` | The colors: `classic` (the default), `vivid`, `pastel`, `earth`, `cool`, `warm` or `mono`, eight each, the first the major one |
| `points` | `false` leaves out the points of a `line`, `area` or `scatter` plot, so that only its line, curve or area is drawn; they are shown when it is left out |
| `legend` | `true` or `false` shows or hides the legend. Left out, there is one where there are several columns of values |

- A plot has a name of its own: not that of a sheet, a constant or another plot. It may come before or after the sheet it reads.
- `data` gives a sheet: a sheet by name, or one piped through stages. A grouping or a join is the whole of a `=sheet Name :=` formula, so plot that sheet by name.
- A **line** has a line for each `y` column and a key if there is more than one; an empty cell breaks the line. A **bar** plot groups the columns' bars. A **pie** takes one `y` column of values that are not negative, and shows each slice's share.
- An **hbar** is a bar plot on its side, as a ranking is drawn: the labels down the left, in the order of the rows from the top, and the bars from zero to the right, so long names are read in full. `labels: y` writes each value at the end of its bar. Make it tall enough for its rows, about 22 pixels each. `x` and `y` mean what they do for a bar, and so do `labels`, `units` and `ticks`.
- A **candle** is for uncertainty. One `Scientific` column, `10.5(3)`, is drawn as a body of the value ± `k`σ and a wick of ± 2`k`σ, with a white tick at the value. Four columns are read as open, high, low and close.
- An **hstacked** plot is an hbar with the `y` columns of a row one after another in one bar, as **stacked** is for a bar: `labels: y` writes each value inside its part where there is room. Leave a column that totals the others out of `y`, or it is counted twice. No error bars are drawn.
- Line, scatter, bar and hbar plots draw an error bar for a value that has an uncertainty.
- Where every `x` is a number, a **line**, **step** or **area** is drawn at them, with a numeric axis, and a **scatter** or **bubble** plot needs them.
- A **scatter** is a point for each value of each `y` column. A **bubble** is a point for each row: its height is the first `y` column and its size the second.
- An **area** fills under its lines, a **step** holds each value until the next row, and **stacked** puts the columns' bars one on another.
- A **histogram** counts the values of each `y` column in bins that are the same for all of them, `bins` of them.
- A **box** is a box for each `y` column: the quartiles, a line at the median, whiskers to the furthest values within 1.5 times the range between the quartiles, and a circle for each beyond them.
- A **contour** plot is contour lines of a value at GPS points: `x` is a `GPS` column (the first one if left out), longitude across and latitude up, and `y` one column of numbers or quantities; with no `y`, the altitude of `GPS_PointXYZ` or `GPS_PointXYZM` points. The points are joined into triangles and the value taken as linear across each. `levels`, 2 to 30, is about how many lines there are (8); they fall on round numbers. `shade: false` draws the lines alone, with no filled bands. `shade: none` draws no contours at all, only the points over the background. `map` draws a background: `outline`, the coastlines from Natural Earth, carried in the app, or `detail`, OpenStreetMap's street map; then `color` or `mono`, and `muted` or `sharp`, as `map: detail mono muted` (`color` and `muted` if left out). The tiles of `detail` are fetched from `tile.openstreetmap.org` when the plot is drawn, so the area plotted is known to that server, and are kept in the cache. Data across the 180° meridian or past 85° of latitude is refused.
- A **heatmap** is a cell for each value, a row for each row of `data` (named by `x`) and a column for each `y` column, as dark as the value is large, with a scale.
- A **waterfall** takes one `y` column of changes, draws each from where the last ended, and ends with a bar for the total. A **donut** is a pie with a hole.
- Numbers, percentages, quantities (in the column's unit) and durations (in seconds) are plotted; a column of text or dates in `y` is an error. Dates and text in `x` are labels, in the order of the rows.
- `omasheet lint` reports a control that is not one, a `type` that is not a kind, a `data` that is not a sheet, and an `x` or `y` that is not a column of it. `omasheet print` does not list plots.
- A report draws a plot ([Reports](reports.md#plots)) and the app shows the file's plots in a pane beside the sheet.
- A version of omasheet from before plots stops at a `plot` line, as at any word it does not know.

---

Copyright (c) 2026 Stephen Roe. MIT licence.

`color: Column` names a `Color` column of the data, and each point, bar or slice of a `scatter`, `bubble`, `bar`, `hbar`, `pie` or `donut` takes its row's color. It needs one `y` column (a `bubble` its two); an empty cell takes the palette's color.
