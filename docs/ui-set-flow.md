# Set popup flow

How the three Set popups (type, unit, format) open, move and hand over to each other. There is also an Apply filter popup that is largely independent.

## Flow (Next)

```mermaid
flowchart TD
    Type["Set type..."]
    Unit["Set unit..."]
    Format["Set format..."]

    Type -.->|"Next[Quantity]"| Unit
    Type -.->|"Next[any other]"| Format
    Unit -->|"Next"| Format
```

## Flow (Header)

```mermaid
flowchart TD
    Type["Set type..."]
    Unit["Set unit..."]
    Format["Set format..."]

    Header --> Type
    Header -.->|"[type=Quantity]"| Unit
    Header -.->|"[type=any]"| Format
```

## Flow (F4)

```mermaid
flowchart TD
    Header
    Filter["Apply filter..."]
    Type["Set type..."]
    Unit["Set unit..."]
    Format["Set format..."]

    Header -->|"F4"| Filter
    Filter -->|"F4"| Type
    Type -.->|"F4[type=Quantity]"| Unit
    Type -.->|"F4[type=any]"| Format
    Unit -->|"F4"| Format
    Format -->|"F4"| Filter
```

## The three popups

- **Type** (Set type…): declare the type of the selected columns.
- **Unit** (Set unit…): choose the unit of a quantity column.
- **Format** (Set format…): choose how the column's values are shown.

Order of the flow: type → unit → format, as the Next diagram shows. Unit is only visited for a Quantity type; any other type goes straight to format.

Apply filter… is separate: it is not part of the Next flow, but F4 includes it (see below).

## When each is available

A popup that is not available is greyed out in the column menu and skipped by F4, Next and header-click retargeting.

- **Filter**: exactly one column selected, no blocks, not the constants sheet.
- **Type**: always, for whole columns (not the constants sheet).
- **Unit**: only when every selected column is declared as a quantity type (Quantity, Mass, Length, …). Undeclared columns, and types such as Decimal or String, grey it out.
- **Format**: always available for whole columns. A declared column is offered the formats of its type; an undeclared column is offered `general` only, whatever its cells hold (text included), because any other format needs a declared type. A cell later entered in a declared column that does not fit its type is refused, so a format never becomes invalid.
- **Constants sheet**: only Format is offered, on the Value column.

## The Next button

Each popup has Apply and then one more button: Type and Unit have Next, and Format, the end of the flow, has Close. Escape closes any of them.

The first Enter applies what is marked; a second Enter presses Next (or Close). With nothing to apply, one Enter does so. Tab visits Next or Close after Apply.

- Type → Next goes to Unit if the type is Quantity, otherwise to Format.
- Unit → Next goes to Format.
- If a different entry is marked but not applied, Next applies it first. If the apply is refused (an error is shown), the popup stays and nothing moves on.
- The popup Next leads to opens beside the same column. If it is not available, the current popup just closes.
- Currency and Duration are entries of their own in the type list, so Type → Next for them goes to Format, not Unit.
- Left and Right arrow keys move between Apply and Next or Close.

## Clicking another column while a popup is open

- The caret of another column's header reopens the filter on that column.
- Anywhere else on another column's header selects that column and carries the open popup over to it (the Header diagram), but only when exactly one popup is open. Type always reopens; Unit reopens if the new column's type is Quantity; Format reopens for any other type. A popup not available for the new selection stays shut. With two or more open, the click just closes them.
- Shift-click (a range of columns) and Ctrl-click (columns picked one by one) both carry the single open popup over to the whole selection, except Filter, which closes because it takes one column.
- Type, unit and format act on every selected column, picked one by one or in a range, and are undone in one step. The popups can also be opened (menu, F4) on a selection of several columns, picked either way.
- Right-click on a header does not carry popups over: it closes them.
- Clicking a cell, not a header, does not carry popups over.

## F4 and Shift+F4

F4 steps through the available popups in a loop, as the F4 diagram shows: filter → type → unit → format → back to filter, closing the one open as the next opens. Unit is visited only when the type is Quantity, and otherwise type goes straight to format. With none open, F4 starts at filter. Shift+F4 goes the other way round. With more than one popup open, F4 moves the focus between them and leaves them all open.

## Position and closing

- Each popup sits beside its column, overlapping its right edge by 1-2px and never covering it; where there is no room on the right it goes on the left, over the column.
- Escape closes a popup or help pane, the help pane first where both are open. A click outside every popup and help pane closes them all; a left click on a column header instead carries a single open popup over, as above. A click inside a popup but outside its help pane closes the help pane. Apply keeps it open; Close, where there is one, closes it.

## Decisions

- Format has no Previous / Back button.
