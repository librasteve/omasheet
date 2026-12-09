## ADDED Requirements

### Requirement: theme load

`omasheet theme load` SHALL print a sheet, `Theme` unless `--sheet` names it, of the colors of the Omarchy theme in use, a row for each role of its `colors.toml`; with `-o FILE` it SHALL write it there. Off Omarchy it SHALL fail, saying so.

#### Scenario: The theme in use
- **GIVEN** Tokyo Night in use
- **WHEN** `omasheet theme load` is run
- **THEN** a sheet is printed with a row `accent | ui | #7aa2f7 | *`, and it passes `omasheet lint`

### Requirement: theme apply

`omasheet theme apply FILE --name NAME` SHALL make a new theme in `~/.config/omarchy/themes/NAME/` from the `Role` column and the `Tint` column, or the first `Color` column, of sheet `Theme` or the one `--sheet` names, as they are calculated, give it the backgrounds of the theme in use, and put it in use with `omarchy theme set`.

#### Scenario: Put in use
- **GIVEN** a sheet loaded with `omasheet theme load`
- **WHEN** it is applied with `--name tokyo-dusk`
- **THEN** `~/.config/omarchy/themes/tokyo-dusk/` holds its `colors.toml` and backgrounds, and it is the theme in use

### Requirement: A made theme's colors

A made theme's `colors.toml` SHALL be the theme in use with each role the sheet gives in place of its own, written `#rrggbb`, and a role the theme lacks added at the end. A role Omarchy does not have SHALL be left out with a notice. A changed background SHALL set `mode` by its lightness.

#### Scenario: A formula color
- **GIVEN** a sheet whose `red` row has the tint `= <tomato>`
- **WHEN** it is applied
- **THEN** the theme has `red = "#ff6347"`

#### Scenario: A light background
- **GIVEN** a dark theme in use and a sheet whose `background` is `#fafafa`
- **WHEN** it is applied
- **THEN** the theme has `mode = "light"`

### Requirement: Only omasheet's themes are replaced

A made theme's first line SHALL be `# Made with omasheet`. A stock theme's name SHALL be refused, and so SHALL a theme of the user's that does not begin with that line.

#### Scenario: A stock theme's name
- **WHEN** a sheet is applied with `--name tokyo-night`
- **THEN** it fails, asking for a name of its own, and nothing is written

#### Scenario: A theme omasheet did not make
- **GIVEN** a theme of the user's whose `colors.toml` does not begin `# Made with omasheet`
- **WHEN** a sheet is applied under its name
- **THEN** it fails and the theme is left as it was

#### Scenario: Applied again
- **GIVEN** a theme omasheet made
- **WHEN** a sheet is applied under its name
- **THEN** its colors are replaced and it is put in use
