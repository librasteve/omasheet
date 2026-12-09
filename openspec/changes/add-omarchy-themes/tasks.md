# Tasks: Omarchy themes and the color picker

## 1. Themes
- [x] 1.1 `omasheet-interop::omarchy`: find the theme in use, read `colors.toml`, make a sheet of it, read a sheet's calculated colors, merge them into the theme's `colors.toml` line by line, and write and apply a new theme
- [x] 1.2 Refuse a stock theme's name and a user theme omasheet did not make; mark what it makes
- [x] 1.3 Copy the backgrounds of the theme in use into a new theme
- [x] 1.4 Tests: reading, a sheet that reads back, formula colors and unknown roles, merging and the mode, names

## 2. Command line
- [x] 2.1 `omasheet theme load` and `omasheet theme apply`

## 3. App
- [x] 3.1 The eyedropper button and its menu, shown only on Omarchy
- [x] 3.2 Pick color on a worker with `hyprpicker`, into the clipboard and the selected cells as one step
- [x] 3.3 Load theme as `Theme`, `Theme_001`, … after the sheet shown
- [x] 3.4 Apply as theme, with a name asked for, on a worker, its outcome in the message bar

## 4. Rgb
- [x] 4.1 The `Rgb` type and `.Rgb()`, `Rgb(x)`, an `Rgb` column taking any hex cell

## 5. Docs
- [x] 5.1 Docs: the format, the app, the command line and the number types
