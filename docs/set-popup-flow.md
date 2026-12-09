# Set popup flow (draft, for review)

How the four Set popups (filter, type, unit, format) open, move and hand over to each other. Items marked **CONFIRM** are current behaviour you may want to change.

## Flow

```mermaid
flowchart TD
    Type["Set type"]
    Unit["Set unit"]
    Format["Set format"]
    Done(["Done"])

    Type -->|"Next: type is Quantity"| Unit
    Type -->|"Next: any other type"| Format
    Unit -->|"Next"| Format
    Format -->|"Close"| Done

    Type -.->|"unit not available: popup closes"| Done
    Unit -.->|"format not available: popup closes"| Done

    Header["Click another column's header"] -->|"the single open popup reopens beside it"| Type
    Header --> Unit
    Header --> Format

    F4["F4 / Shift+F4"] -->|"cycles in this order"| Type
```

## The four popups

- **Filter** (Apply filter…, outside the type → unit → format flow): one column only. Not open while the sheet has blocks.
- **Type** (Set type…): declare the type of the selected columns.
- **Unit** (Set unit…): choose the unit of a quantity column.
- **Format** (Set format…): choose how the column's values are shown.

Order of the flow: type → unit → format. Filter stands apart from it.

## When each is available

A popup that is not available is greyed out in the column menu and skipped by F4, Next and header-click retargeting.

- **Filter**: exactly one column selected, no blocks, not the constants sheet.
- **Type**: always, for whole columns (not the constants sheet).
- **Unit**: only when every selected column is declared as a quantity type (Quantity, Mass, Length, …). Undeclared columns, and types such as Decimal or String, grey it out.
- **Format**: only when every selected column has a type (declared, or inferred from its cells; an undeclared column offers `general` only) **and** every selected column has a unit set. **CONFIRM:** as written this greys out Set format for ordinary Decimal, Date, Percent and String columns, which have no unit, so they cannot be formatted from the menu. The earlier rule was that only a bare Quantity with no unit yet waits for a unit. Choose which one is wanted.
- **Constants sheet**: only Format is offered, on the Value column, and it is exempt from the unit rule.

## The Next button

Type and Unit have a Next button, to the right of Close. Format has none, as it is the end of the flow.

- Type → Next goes to Unit if the type is Quantity, otherwise to Format.
- Unit → Next goes to Format.
- If a different entry is marked but not applied, Next applies it first. If the apply is refused (an error is shown), the popup stays and nothing moves on.
- The popup Next leads to opens beside the same column. If it is not available, the current popup just closes.
- Currency and Duration are entries of their own in the type list, so Type → Next for them goes to Format, not Unit.
- Left and Right arrow keys move between Apply, Close and Next.

## Clicking another column while a popup is open

- The caret of another column's header reopens the filter on that column.
- Anywhere else on another column's header selects that column and carries the open Set popup over to it, but only when exactly one popup is open. It reopens beside the new column if it is available for the new selection, otherwise it stays shut. With two or more open, the click just closes them.
- Shift-click (several columns) carries the single open popup over for the range, except Filter, which closes because it takes one column.
- Right-click on a header does not carry popups over.
- Clicking a cell, not a header, does not carry popups over. **CONFIRM.**

## F4 and Shift+F4

F4 steps through the available popups in the order filter, type, unit, format, closing the one open as the next opens; Shift+F4 goes the other way. With more than one popup open, F4 moves the focus between them and leaves them all open.

## Position and closing

- Each popup sits beside its column, overlapping its right edge by 1-2px and never covering it; where there is no room on the right it goes on the left, over the column.
- Escape closes a popup. Apply keeps it open; Close closes it.

## Open questions

1. Format needing a unit: all columns, or only quantity columns (see *When each is available*).
2. Should clicking a cell also carry the popups over to that cell's column?
3. Should Next on Type for a non-quantity type skip a Format that is not available, or close?
4. Should Format have a Previous / Back button?
