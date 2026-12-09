## ADDED Requirements

### Requirement: The eyedropper

On an Omarchy desktop with a theme in use, the style bar SHALL have an eyedropper button after undo and redo, whose menu has Pick color, Load theme and Apply as theme. Elsewhere it SHALL NOT be shown.

#### Scenario: Not on Omarchy
- **GIVEN** a desktop with no Omarchy theme in use
- **WHEN** the app is opened
- **THEN** the style bar has no eyedropper

### Requirement: Pick color

Pick color SHALL pick a color from the screen with `hyprpicker`, without holding up the window, and put it as `#rrggbb` on the clipboard and into each cell of a selected block, as one step to undo.

#### Scenario: Into the selected cells
- **GIVEN** a block of cells selected in a `Color` column
- **WHEN** a color is picked
- **THEN** each cell holds it, and one undo takes them all back

#### Scenario: Given up
- **WHEN** Esc is pressed while picking
- **THEN** nothing is changed

### Requirement: Load theme

Load theme SHALL put in, after the sheet shown, a sheet of the colors of the Omarchy theme in use, a row for each role of its `colors.toml` with its `Role`, `Group`, `Tint : Color` and `Swatch : Color[fill]`, and show it. It SHALL be called `Theme`, or else `Theme_001`, `Theme_002` and on, the first not taken.

#### Scenario: Loaded twice
- **GIVEN** a file with a sheet `Theme`
- **WHEN** Load theme is chosen
- **THEN** a sheet `Theme_001` is put in after the sheet shown

### Requirement: Apply as theme

Apply as theme SHALL ask for a name, then make the sheet shown a new Omarchy theme of the user's and put it in use, as `omasheet theme apply` does, without holding up the window, and say in the message bar how it went.

#### Scenario: A sheet with no Role column
- **GIVEN** a sheet with no `Role` column
- **WHEN** it is applied as a theme
- **THEN** the message bar says so and no theme is made
