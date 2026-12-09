# Omarchy themes and the color picker

## Why

An Omarchy theme is a palette, `colors.toml`, from which every app's colors are generated. A sheet of `Color` values is a natural place to read, compare and change one: the swatches show it, OKLCH arithmetic blends it, and a formula can derive one color from another. What was missing was a way to get a theme in, colors from the screen in, and a sheet back out as a theme.

## What

- On Omarchy only, the style bar has an eyedropper button, after undo and redo, so that a compact bar keeps it. Its menu has three actions:
  - **Pick color** picks a color from anywhere on the screen with `hyprpicker`. It goes on the clipboard and into each selected cell, as one step to undo; with no block of cells selected it is only on the clipboard. Esc gives the pick up.
  - **Load theme** puts in, after the sheet shown, a sheet of the colors of the theme in use, `Role | Group | Tint : Color | Swatch : Color[fill]`, a row for each role of its `colors.toml`, and shows it. It is called `Theme`, or `Theme_001`, `Theme_002` and on where that is taken, as a copied sheet is numbered.
  - **Apply as theme…** asks for a name and makes a new theme of the user's in `~/.config/omarchy/themes/<name>/` from the `Role` and `Tint` columns of the sheet shown, and puts it in use with `omarchy theme set`.
- A theme made is the theme in use with the sheet's colors in place of its own, each on its own line: a role the sheet leaves out keeps the theme's color, and one the theme lacks is added. The values are as calculated, so a `Tint` may be a formula; each is written `#rrggbb` in sRGB, gamut mapped, without alpha. A role Omarchy does not know is left out, with a notice. A changed `background` sets `mode` to `dark` or `light` by its lightness.
- The theme's first line is `# Made with omasheet`. A stock theme's name is refused, and so is a theme of the user's without that line, so nothing is ever overwritten that omasheet did not make. Applying again under the same name replaces it, and the name offered is the theme in use where omasheet made it, `<theme>-omasheet` otherwise.
- A new theme gets the backgrounds of the theme in use, copied once. Omarchy generates every app's config from `colors.toml`, so nothing else is copied.
- On the command line, `omasheet theme load [--sheet NAME] [-o FILE]` prints the sheet and `omasheet theme apply FILE --name NAME [--sheet NAME]` applies one.
- `Rgb`, a whole number shown in hex with six digits at least, `0x0000ff`, as CSS writes a color: `.Rgb()` gives a color's number that way, and `.Hex()` stays plain, `0xff` (see `add-color`).

## Out

Overlaying a stock theme under its own name, wallpapers of the theme's own, the theme's icon set, font and `neovim.lua` or `vscode.json` written by hand, and any of this off Omarchy.
