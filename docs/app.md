# The app and the command line

## The app

```sh
omasheet                # a new file
omasheet file.omx       # open a file, an XLSX Workbook, a CSV file or Parquet
```

`omasheet` with no command opens the app. Needs Qt 6 (`qt6-base`, `qt6-declarative`). The text is the file: every edit
rewrites the text, and saving writes exactly that.

- One tab per sheet, plus the constants. **+ Sheet**, **+ Row**, **+ Column** and
  **+ Constant** are at the foot; where the window is too narrow for them and the
  tabs together, they move to the right end of the tabs, which scroll.
- Two sheets can be shown [side by side](#two-sheets-side-by-side), each in
  a window of its own.
- The box at the top shows the source of the current cell; the grid shows
  the value.
- One drag selects across the cell's reference and the box at the top, and Ctrl+C copies what is selected.
- Under its name a column shows its type: muted if it comes from the
  cells, plain if it is declared, and after `:=` in a formula column.
  Right-click a column's header to **Set type…**, a list in a box beside the
  column's head, which is marked while the box is open; drag the box by its
  handle. The list starts on the type the column has now, or **Clear type**; a
  cell that does not fit a declared type is an error. Typing in the box
  narrows the list, Tab completes what is typed, Up and Down move along it,
  a click marks an entry, and **Apply**, Enter or a double click takes it
  and leaves the box open to try another; **Close**, Esc or a click
  elsewhere closes it. The types are filed under Numbers, Text, Dates and times and Other, each
  heading opening and closing its group, with a caret beside the search box for
  all of them. A quantity is just `Quantity` here: its kind comes from
  **Set unit…**. Undo and redo (Ctrl+Z, Ctrl+Y) work on what was applied while
  either box is still open, when nothing is typed in its search box.
- **Set unit…** is the same kind of box for the units, filed under SI Base, Data, Computing,
  Size, Mechanical, Electromagnetic, Thermodynamic, Radiation and Other, each heading opening and closing its group, with a caret beside the
  search box that closes every group or opens them all. It lists `kg`, `N`, `m^2`, or any unit typed,
  `mg` or `kN.m`. The box shows what the column has set, `Mass[mg]`, and ticks that unit, with an
  entry of its own at the top where the list has not got it. **Prefixes** opens a
  table of the prefix names and sizes (`k` kilo 10^3, `Ki` kibi 2^10, and the
  rest). It is there for every column: the column
  becomes a column of the kind of quantity the unit is of (`mg` makes it
  `Mass[mg]`), and a type it had before goes. The column's head shows it in full, `Mass[mg]`, and its cells are
  numbers; a `v` in its number format, `Mass[vmg]`, puts the unit in each cell too; the head still shows it. A plain `Quantity` column with a unit is shown as `Q[unit]` in its head, to keep it narrow; the file still says `Quantity`.
- The same menu has **Set format…** for a column of numbers, dates, times
  or quantities, which shows its cells in a format without changing them. Its
  box is the filter box's kind: a field holding the format in use, or an
  example where there is none, that is checked as you type, with what is wrong
  with it said under the field in red. **Apply** (or Enter) applies it and
  leaves the box open, and **Clear format** clears it. Under the field are the
  formats the column's type takes, `'.2f` for a `Decimal`, `.3g` for a `Float`,
  `.2f` for a `Complex` (both parts), `±.3e-3` for a `Scientific`, `%d %b %Y` for a `Date`, each with what it
  shows: a click puts one in the field, and so do Up and Down. **Formats**
  opens a legend of what each part of a format writes, for the column's type
  (the text is `omasheet-engine/resources/format_help.txt`). A `Scientific`
  shows `10.5(3)` by default, `±` in its format asks for `10.5 ± 0.3`, and `~`
  for the value alone `10.5`; see
  [Expressions](expressions.md#scientific-numbers).
- The boxes of **Set type…**, **Set unit…** and **Set format…** are kept
  as the filter box is: Down past the last entry goes on to **Apply**, then
  **Close**, Left and Right move between them and Up goes back to the list.
  Drag the handle at the top to move a box and the one at the bottom edge to
  stretch it down. Where a column has a unit set, **Set type…** ticks
  `Quantity`.
- The bar at the foot says what was done, and its text, like the error
  dialogs, can be selected and copied with Ctrl+C. Where a calculation
  would give an uncertain complex number, which Omasheet does not have, the
  value becomes a `Float` and the bar says `uncertain complex not supported`
  in amber while that cell is selected.
- Copying cells puts their values on the clipboard, so another program
  pastes the results; pasting into Omasheet again brings back the formulas.
  To copy a formula as text, select it in the box at the top.
- F3 shows the source of the whole file, to read or to edit. An edit is
  taken when the source is left, saved or closed, and undone as one step.
- The style bar, at the top right, has undo and redo and the style of the selection. On Omarchy it also has an eyedropper, after undo and redo, whose menu picks a color from the screen into the selected cells, loads the theme in use as a sheet, and applies a sheet as a new theme (see [the format](format.md)). The `⋯` button hides all but undo, redo and the eyedropper, and shows them again; in a window 1024 wide or less they are in a box under it instead. F6 moves the keyboard to the bar; Enter on `⋯` opens the box and goes on into it.
- F7, or the bars button in the footer, shows the plot pane beside the sheet: the plots the file declares ([Plots](format.md#plots)), one at a time, with a button for each. They are drawn in the theme's colors and again after each edit, and the pane's edge can be dragged, by the grip half way down or anywhere along it, to change its width. It is closed when a file is opened, and the bars are in the accent color where the sheet on view has a plot. While the pane is open, the columns the plot shows, its labels and its values, are tinted in the sheet, with an accent line over their heads. F7 steps round the plot areas: the plots (Left and Right choose one, Enter opens its settings, N makes a plot), then the settings, then both put away; Esc steps back the same way. The settings stand beside the plot, or under it: the two pictures of the window beside the `⋯` at the top of them choose which, the one in use lit, and the choice is kept. The edge between the plot and settings under it can be dragged.
- A web link in a cell shows how to open it when the pointer is on it: ⌘-click (Ctrl-click off the Mac) opens the page in a preview pane where the plot pane would be, one at a time. The pane has `Open in browser` and `✕`, and its edge drags as the plot pane's does. It needs Qt's web view (`qt6-webview`); without it the browser opens the page. Other links are opened by the system.
- `+ Plot`, in the footer, makes a plot: a name, a kind (`line`, `bar`, `pie`, `candle`, `scatter`, `area`, `stacked`, `step`, `histogram`, `box`, `heatmap`, `contour`, `waterfall`, `bubble`, `donut`, `hbar` or `hstacked`) and the data, a sheet or an expression that gives one, which is the sheet on view to begin with. The pane follows the sheet on view: it lists the plots whose `data` reads that sheet (its parent). The constants have no plots, and `+ Plot` is not offered there. The settings of the plot are in a pane of their own to the right of it (the gear at the top right of the plot pane puts it away, and the divider stays where it is): the `type` as tiles of pictures in a box that scrolls (a kind the data does not suit is dimmed, and says why in the bar below when the pointer is on it), the `data` expression, the columns as chips (one for the labels, `x`, and any number to tick for the values, `y`, where none ticked is all the others), the `title`, the `width` and `height`, `k` for a candle and `bins` for a histogram, and for a contour its Shaded or Lines, `levels` (`2..30`) and Background: Off, Outline or Detail, then Mono or Color and Muted or Sharp; a field takes its change when Enter is pressed or it is left. The `palette` is a tile of swatches, with a grip below to show more or fewer. Where the data has a `Color` column, a plot that can use one offers it under Color, above Palette, and a `Color` cell in a sheet has a swatch beside its value. A double click on a plot's tab renames it, and `Delete Plot`, at the foot of the settings, deletes it after asking. A click on a line or a bar lights up its row in the sheet, and on a heatmap its cell. On a contour plot the wheel zooms about the pointer, with its background, a drag moves it, and a double click shows it whole again; a slider and `Fit` at the top right zoom about the middle, and the view is not saved. A change that would make the file wrong is refused, with why. Each is one step to undo.
- The notes icon at the left of the top bar shows the notes pane, with the note of the sheet you are on. The three pictures at the top left of the pane put it at the left of the grid, above it or below it, the one in use lit; the choice is kept for every file and sheet, as for the plot settings, whether or not the sheet has a note. Drag its edge to change its size, and drag it right in to close it ([Notes](format.md#notes)). A note or prompt shows its Markdown rendered, and its words, its code and the advice under the prompt can be selected with the mouse and copied; the pencil in its head, or a double click, shows it as text to edit, and the eye, Ctrl-Enter, Esc or leaving the text keeps it. F8 or a click puts the keyboard in the pane, where Tab goes round its buttons and pencils. While the pane is open, a note about a column, row or cell has a dot in the top left corner of what it names, and shows rendered in a tip while the pointer is on it. `Note…` in the right-click menu pins a note for the selection, the sheet if all is selected, over the sheet until its cross is pressed; an empty note is one not made, and an emptied one takes the note out. The pane is closed when a file is opened.
- Under the sheet's note the pane has a card for the sheet's [prompt](format.md#prompts), edited the same way. The foot of the card says what to tell your LLM to apply the prompts, `omasheet run` and the file's name. A prompt for the whole file is edited in the source view (F3).
- In the notes pane each heading has a caret that folds what is under it, up to the next heading as high, and each fenced code block has one that shrinks it to its first line. The two buttons beside the three pictures close or open every heading, and every code block. Code is coloured by the language its fence names, and a long line is scrolled sideways rather than wrapped ([Notes](format.md#notes)).
- At the bottom right of the plot pane, `Save` writes the plot on view as an SVG file and `Open` opens it in whichever app your system uses for SVG, from a temporary copy beside the file, which is removed when the app quits. The pencil beside the gear shows the SVG's source and the eye shows the plot again.
- The `report` button in the footer shows the file's report in a pane at the far right, which can stand beside the plots ([Report](format.md#report)). It is the file's, so it stays as it is as you change sheets. Drag its left edge to set its width, all the way across if you like. The pencil at its top edits the Markdown and the eye shows it rendered again; `Save`, at the bottom right, asks for Markdown (with the values filled in), Web or PDF and writes it so, and `Open` shows it in the browser, from a temporary copy beside the file, `~budget.report.html` for `budget.omx`, which is removed when the app quits. The pane needs Qt's web view (`qt6-webview`); without it the browser shows the report.
- Selecting several cells shows their count, sum and average in the footer.
- Beside that box is the selection, written as a formula would write it:

  | Selected | Shown |
  |---|---|
  | One cell | `Sales[Revenue; 3]` |
  | Cells of one column | `Sales[Revenue; 3..5]` |
  | Cells of one row | `Sales[2..3; 3]` |
  | A block of cells | `Sales[2..3; 3..5]` |
  | A whole row, or rows | `Sales[; 3]`, `Sales[; 3..5]` |
  | A whole column, or columns | `Sales[Revenue]`, `Sales[2..3]` |
  | The whole sheet | `Sales` |

  Several columns are given by position, counting from 0.
- Cells that are copied stay highlighted through as many pastes and inserts
  as you like, until Esc or the next copy. Cells that are cut stay where
  they are, highlighted, until they are pasted.
- Numbers are shown as [Number display](number-display.md) describes: in full
  unless the column has a format. Where a value is shown rounded or cut, the
  bottom bar gives it in full, and pointing at any text cut off at the cell's
  edge shows it whole. Grouping and, in a formatted column, the decimal point
  follow your locale. The file does not: a number is typed as a file writes it,
  `12345.678`, or `12_345.678` to group it, and copying a cell copies it that
  way.
- Dates and times follow your locale; the file stays ISO.
- In a `Date` column (or a `Datetime` one, for the start of the day) a day and month alone, `2/3`, is read in your locale's order, day first in Britain and month first in the US. It takes the year of the nearest cell above in the column that has one, or this year if none has, and the file holds the whole date, `2026-03-02`. A day that month does not have, `31/4`, is left as typed.
- A file in another time zone is shown on your clocks.

The keyboard shortcuts are listed in [Keyboard shortcuts](keyboard.md), and Ctrl+/ shows them in the app (Cmd+/ on a Mac).

### Read-only views, and pasting a reference

The data columns of a `view` are its Parquet file's, and nothing is written back to it. Typing on one, Enter, Delete and a paste do nothing and say why in the status bar, before an editor opens. A cut from one is a copy. A formula column appended to a view, a decorator, is edited like any other.

A sheet that reads a big file shows the first 1,000 rows at once, with "Showing the first N rows — loading the rest…" at the foot of the grid while its Parquet copy is written. **Copy into the document**, on its tab's menu, copies its rows into the file as a sheet of your own to edit. It refuses a table with formula columns, which would be lost, and one too big to hold.

Ctrl+Shift+R, **Paste reference**, pastes a live link to the cells last copied or cut in the app, not their values (Ctrl+V and Ctrl+Shift+V still paste those):

- into data cells, a formula for each cell: `= Passengers[Fare; 3]`
- into a formula column, its formula, read row by row: `Passengers[Fare; *]` for a column, `Passengers[Fare; *+5]` where the rows copied start five below the rows pasted onto, and `Passengers[Fare; 3]` for one cell
- from the same sheet, without its name: `Fare`, `[Fare; 3]`

The status bar says what was written. A reference to a row of a view sorted in the grid is to the row it has in the file, not the row it is shown in; rows in a sorted order cannot be pasted into a formula column, since the order is not a shift. A reference to a row is to its place, as one written by hand is: if rows are inserted above it in a sheet of the file's own, it reads what is now there. What reaches the system clipboard is still the values as tab-separated text, so another program pastes those: a reference is for a paste into this app.

### Copying, cutting and pasting formulas

A copy and a cut treat a formula differently, as a spreadsheet's do, and a paste on another sheet is no different from one on the same sheet.

A **copy** keeps a formula's relative reads relative: `[A; *-1]` is the row above wherever it lands, and a column named alone, `A`, is that column of its row. A fixed read, a row by number or a sheet by name (`[A; 5]`, `Sales[A; 5]`), is left as it is. What it read inside the block you copied it reads at the copy: copy `A`, `B` and `C = A + B` together and the pasted `C` adds the pasted `A` and `B`, in the columns they landed in. A column given by number, `[0; *]`, is fixed and stays on the first column. What it read outside the block it reads from where it is pasted: copy `C` alone and the pasted one adds the `A` and `B` of the sheet it is on.

A **cut** is a move: every read keeps reading the same cell. Cut `C = A + B` and paste it three rows down and it becomes `= [A; *-3] + [B; *-3]`; on another sheet, `= Sales[A; *] + Sales[B; *]`. A cell inside the block moves with it. A range or a whole column counts as outside whatever you copy or cut.

**Paste transposed** puts the cells down turned about, so an offset has no meaning and cannot be kept. What a formula read inside the block it reads at the turned copy. What it read outside is fixed to the cell it read, as a reference: `= [A; 0]`, or `= Sales[A; 0]` from another sheet. The status bar says nothing about it.

A copy or a cut of cells on a filtered sheet takes the rows that are shown and leaves out those the filter hides; a cut clears only the cells it took, and what was taken is pasted as plain cells, since the rows are not a block the sheet holds.

Pasted into a formula column, a formula is the column's one formula. Paste values pastes what the cells showed, and Paste reference a link to them.

### Sorting and filtering

The circle at the right of a column's header opens its popup: **Sort
Ascending**, **Sort Descending**, and the column's filter. A filter is an
expression in which `*` is the cell, such as `* >= 3`; the rows it is not
true of are hidden. **Apply**, lit while the expression is valid and not
yet applied, applies it and leaves the popup open, to try another. Enter
does the same, and Enter again, with nothing left to apply, closes the
popup. **Close**, Esc or a click outside closes it and leaves the filter as
last applied. **Clear filter** removes it and leaves the popup open. The arrow
keys move between the sort entries, the box, Clear filter and the buttons
(Left and Right between the buttons); in the box they move the caret, and
leave it from the first line going up or the last going down. It is checked
as it is typed, before anything is read: the box turns red while it is
wrong, and holding the pointer over it says why. So the popup opens at once
on a view of millions of rows. The circle is solid while the column is
filtered, and filters on several columns all apply. F4 opens it for the column
the cursor is in, the first of the column settings it cycles through. **Operators** opens a legend of what a filter can say for the
column's type: the comparisons, `in`, the text and date functions, `and`, `or`
and `not`, each with an example (the text is
`omasheet-engine/resources/filter_help.txt`).

| Filter | Shows the rows where the cell |
|---|---|
| `* == 3`, `* != 'x'`, `* < 2025-01-01` | is, is not, or is before that |
| `0 < * <= 10` | is in the range: comparisons chain |
| `* in [1, 2]`, `*.is_in(['UK', 'US'])`, `* in 1..5` | is one of those |
| `*.starts_with('A')`, `*.starts_with('A'..'C')` | starts so, or with a letter A to C |
| `*.ends_with('son')`, `*.contains('an')` | ends so, or holds it, exactly as written |
| `*.matches('^A.*n$')` | matches the regular expression |
| `*.to_lowercase().contains('an')` | holds it, case aside |
| `*.len_chars() > 3` | is longer than three characters |
| `* == ''`, `*.is_null()`, `* != ''` | is empty, or is not |
| `*.is_nan()`, `*.is_finite()` | holds NaN, or a finite number |
| `*.year() == 2025`, `*.weekday() >= 6` | falls in 2025, or on a weekend |
| `*.is_duplicated()`, `*.is_first_distinct()` | is in the column more than once, or is the first of its value |
| `* > 10 and * != 15`, `not *.contains('x')` | both, or not |

A filter compares values, not what is shown, so `* == 3` finds a cell shown
as `3.00`. An empty cell fails every comparison: `* != 3` hides empty cells
too, and `* != 3 or * == ''` keeps them. A filter may call any function of its cell, your own included; most tests of text and dates, rounding and maths, conversions, your own functions of these, and a point's `lat()`, `lon()` and `alt()` against degrees or a length, are one
Polars pass over the column on a view, and the rest are worked out a row at a time. The [expressions](expressions.md#functions)
lists the functions.

A filter is a view and nothing more: the file, a save and an export still
hold every row. It is forgotten with the file.

### Seeing what a formula reads

Press F2 on a cell holding a formula, or type one, and each thing it reads is lit: the reference in the text, `[Revenue; *-1]`, `Sales.Cost`, or a column's name alone, is marked in a color, and the cell or column it names is outlined in the same color on the grid. Press on a lit cell and drag to move that reference: it keeps its shape, one cell or a range, and is rewritten in the formula where it stands, so the cells it left are no longer lit. Ctrl or Alt on the press adds another reference instead, as before. Clicking another cell with the caret inside a written reference replaces it. The colors go in the order the references are written, and follow the text as it is changed; they go when the edit ends, and nothing is written to the file. A column's formula, written in the box at the top, is lit too, for the row the cursor is in. A reference to another sheet is lit in the text, and that sheet's tab is marked in the same color.

### Moving columns

Setting a column's type, unit or format may ask about its cells. Cells with a unit of their own, as `300g`, can have it removed, becoming bare numbers in the column's unit (`0.3` in a column of kilograms); and where the unit changes, as from kg to g or to pence with `$p`, bare numbers can be converted so that they stand for what they did. Yes rewrites them, and one undo takes that back along with the change; No leaves the cells as written. A cell is converted only where it can be exactly: a number that cannot be is left with its unit, or given the one it had.

Click a column's header to select it, then drag the header to move it: a mark shows where it will land, and the drop is one step to undo. Held near either edge, the grid scrolls sideways to reach a column off screen. Select several columns first (drag along the headers, or Shift-click) and drag one of them to move them together. Dragging from a header that is not selected selects along the headers instead. The circle at the right of a header opens its popup instead, and does not drag. With the pointer over a header, the message bar gives the column's name and its type with the format in full, as `Net : Decimal[.2f]`.

⌘-click (Ctrl-click off the Mac) on row numbers or column headers picks rows or columns one by one, as in Excel: each is added to the selection, one already in it is taken out, and ⌘⇧-click runs the latest pick on to where it lands. Copy takes them together, in order, as one block, which pastes as rows or columns that run on; Clear and Delete act on all of them, in one step to undo. Cut, paste onto them, and the other edits are refused, since they would act on only some of them. A plain click, an arrow key or Esc goes back to one selection.

### Deleting rows and columns

Deleting rows or columns keeps formulas reading what they read. A row or column picked by its number moves with it: delete the second row and `[A; 2]` becomes `[A; 1]`. A range closes up on what is left, so `[A; 0..3]` becomes `[A; 0..2]`, whether the row that went was inside it or at an end of it. A formula that reads only what was deleted is shown as an error. A `*` offset in a formula column is left as written, since one formula serves every row: `[A; *-1]` still means the row before.

### A sheet to another file

Right-click a sheet's tab and choose **Copy sheet**; in the tab of a sheet in another file, or the same one, choose **Paste sheet**. The sheet goes on the clipboard as its own text, the `sheet` line, its column types, its rows and its formula lines, so it can also be pasted into a text editor, or from one. The pasted sheet is added after the one whose tab you used, as one step to undo, under its own name, or `Name_001`, `Name_002` and so on if a sheet, a constant or a function of that name is there already.

Only the sheet comes: a formula that uses a constant, a function or another sheet of the first file cannot be worked out in a file that lacks it. The footer then says so in amber, `Pasted; this file has no VatRate, Orders, which its formulas use`, and the cells that need them show `#ERROR` until you add them. A `view` sheet reads its data file from a path relative to the file it was in.

### Two sheets side by side

1. Open the file and go to the first sheet.
2. Right-click the tab of the second sheet and choose **Open in new window**.
   Or press Ctrl+Shift+N for a second window on the same sheet, and pick the
   other tab there.
3. On Omarchy the new window tiles beside the first. Elsewhere, place the two
   windows next to each other yourself.

Both windows show the same file, so an edit in one shows in the other at
once, and undo and save work from either. Each window has its own sheet,
cursor and text size. Cells cut or copied in one can be pasted in the other.

Closing one window leaves the file open in the other; the last one asks
about unsaved changes.

A new file (Ctrl+N), or another file opened (Ctrl+O), is a document of its
own, in a window of its own, in the same running app, and leaves the windows
you have as they are. Opening a file that is already open brings its window
forward rather than opening it twice. Quitting the app (Cmd+Q on a Mac)
closes every window, each asking about its own unsaved changes.

The app runs once to a user. On a Mac that is the system's doing; on Windows
and Linux a second launch, a double click on another `.omx` file, say, hands
its file to the app that is running and ends, and the file opens there in a
new window. A launch with no file brings the running app forward. Set
`OMASHEET_NEW_INSTANCE` to start a separate copy regardless.

### When another program changes the open file

The app looks at the file on disk once a second while its window is in use, and again before each save. If another program, or a sync from another machine, has changed it, the app asks:

- **Reload** shows the version on disk and drops the changes you made in the app.
- **Keep mine** keeps your version. If you were saving, it is written over the one on disk.
- **Save as…** saves your version under another name.

Escape writes nothing and keeps your version in the app; your next save writes it over the one on disk. If a save finds that the file has been moved or deleted, or cannot be read, the app says so and there is no reload, and a save after Escape asks again. The same question comes when you save on closing the window: Reload and Escape keep it open.

## The command line

```sh
omasheet print file.omx               # print the calculated file
omasheet eval '1/3 + 1/6'             # one expression
omasheet eval file.omx 'Sales.Revenue.sum()'
omasheet lint file.omx                # check without calculating
```

| Option | |
|---|---|
| `--locale` | show dates and times as this machine's locale writes them |
| `--now 2025-01-31T09:30` | fix what `today()` and `now()` give |
| `--zone Europe/London` | stand in for this machine's time zone |
| `--exact` | show a shortened value in full: `41.6666666666666667%`, not `41.67%` |

From the source tree, `omasheet` is `cargo run --`.

---

Copyright (c) 2026 Stephen Roe. MIT licence.
