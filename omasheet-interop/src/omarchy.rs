// Copyright (c) 2026 Stephen Roe

//! Omarchy themes: the current theme's colors as a sheet, and a sheet's
//! colors as a new theme.
//!
//! A theme's colors are its `colors.toml`, one `role = "#rrggbb"` a line,
//! from which Omarchy generates every app's colors. A sheet of them has a
//! `Role` column and a `Color` column. A theme made from one is a new theme
//! of the user's, in `~/.config/omarchy/themes/<name>/`: its `colors.toml`
//! and the backgrounds of the theme in use, never a stock theme changed.

use std::path::{Path, PathBuf};
use std::process::Command;

use omasheet_engine::omx::types::S;
use omasheet_engine::{Options, Value};

/// The first line of a theme made here: only such a theme is replaced.
pub const MARK: &str = "# Made with omasheet";

/// The roles a `colors.toml` may give, as `omarchy-theme-color` reads them.
const ROLES: &[&str] = &[
    "accent",
    "selection",
    "muted",
    "splash_accent",
    "splash_foreground",
    "background",
    "dark_background",
    "darker_background",
    "lighter_background",
    "foreground",
    "dark_foreground",
    "light_foreground",
    "bright_foreground",
    "red",
    "yellow",
    "orange",
    "green",
    "cyan",
    "blue",
    "magenta",
    "purple",
    "brown",
    "bright_red",
    "bright_yellow",
    "bright_green",
    "bright_cyan",
    "bright_blue",
    "bright_magenta",
    "bright_purple",
    "cursor",
    "selection_background",
    "selection_foreground",
    "color0",
    "color1",
    "color2",
    "color3",
    "color4",
    "color5",
    "color6",
    "color7",
    "color8",
    "color9",
    "color10",
    "color11",
    "color12",
    "color13",
    "color14",
    "color15",
];

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Where Omarchy keeps the theme in use.
fn state() -> Option<PathBuf> {
    home().map(|h| h.join(".local/state/omarchy/current"))
}

/// Where the user's own themes are.
fn user_themes() -> Option<PathBuf> {
    home().map(|h| h.join(".config/omarchy/themes"))
}

/// Where the stock themes are.
fn stock_themes() -> PathBuf {
    std::env::var_os("OMARCHY_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/share/omarchy"))
        .join("themes")
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// Whether this is an Omarchy desktop with a theme in use.
pub fn available() -> bool {
    on_path("omarchy") && state().is_some_and(|s| s.join("theme/colors.toml").is_file())
}

/// Whether a color can be picked from the screen, with `hyprpicker`.
pub fn can_pick() -> bool {
    available() && on_path("hyprpicker")
}

/// The theme in use: its name, as `tokyo-night`, and its `colors.toml`.
pub fn current() -> Result<(String, String), String> {
    let state = state().ok_or("there is no home folder")?;
    let name = std::fs::read_to_string(state.join("theme.name"))
        .map_err(|_| "there is no Omarchy theme in use".to_string())?;
    let colors = std::fs::read_to_string(state.join("theme/colors.toml"))
        .map_err(|e| format!("the theme's colors.toml could not be read: {e}"))?;
    Ok((name.trim().to_string(), colors))
}

/// A name for the theme a sheet of the one in use makes: that theme's own
/// where it was made here, so that applying again replaces it, or a new one
/// beside it.
pub fn suggested_name() -> String {
    let Ok((name, toml)) = current() else {
        return "my-theme".into();
    };
    if toml.lines().next().is_some_and(|l| l.trim() == MARK) {
        name
    } else {
        format!("{name}-omasheet")
    }
}

/// A theme's colors, as `(role, #rrggbb)`, and notices of what was left out.
pub type Colors = (Vec<(String, String)>, Vec<String>);

/// The `key = "value"` lines of a `colors.toml`, in order.
pub fn entries(toml: &str) -> Vec<(String, String)> {
    toml.lines().filter_map(entry).collect()
}

fn entry(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.starts_with('#') || line.starts_with('[') {
        return None;
    }
    let (key, rest) = line.split_once('=')?;
    let key = key.trim();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let rest = rest.trim();
    let value = match rest.strip_prefix('"') {
        Some(quoted) => &quoted[..quoted.find('"')?],
        None => rest.split('#').next()?.trim(),
    };
    Some((key.to_string(), value.to_string()))
}

/// Which group of a theme a role is in, as `colors.toml` lays them out.
fn group(role: &str) -> &'static str {
    if role.ends_with("background") {
        "background"
    } else if role.ends_with("foreground") && !role.starts_with("splash") {
        "foreground"
    } else if role.starts_with("bright_") {
        "bright"
    } else if matches!(
        role,
        "red" | "yellow" | "orange" | "green" | "cyan" | "blue" | "magenta" | "purple" | "brown"
    ) {
        "normal"
    } else if role.starts_with("color") {
        "terminal"
    } else {
        "ui"
    }
}

/// A sheet called `name` of the colors of a theme, from its `colors.toml`:
/// a row for each role, its color, and a swatch of it.
pub fn sheet(name: &str, theme: &str, toml: &str) -> Result<String, String> {
    let rows: Vec<(String, &str, String)> = entries(toml)
        .into_iter()
        .filter(|(key, value)| key != "mode" && value.starts_with('#'))
        .map(|(key, value)| {
            let g = group(&key);
            (key, g, value.to_lowercase())
        })
        .collect();
    if rows.is_empty() {
        return Err(format!("the theme `{theme}` has no colors to read"));
    }
    let width = |head: &str, cells: &mut dyn Iterator<Item = usize>| {
        cells.chain([head.len()]).max().unwrap_or(0)
    };
    let wr = width("Role", &mut rows.iter().map(|r| r.0.len()));
    let wg = width("Group", &mut rows.iter().map(|r| r.1.len()));
    let wt = width("Tint", &mut rows.iter().map(|r| r.2.len()));
    let ws = "Swatch".len();
    let mut out = format!(
        "// The colors of the Omarchy theme `{theme}`, from its colors.toml.\n\
         // Change a Tint, then apply the sheet as a new theme.\n\
         =sheet {name}\n\nTint   : Color\nSwatch : Color[fill]\n\n"
    );
    let line =
        |a: &str, b: &str, c: &str, d: &str| format!("| {a:wr$} | {b:wg$} | {c:wt$} | {d:ws$} |\n");
    out.push_str(&line("Role", "Group", "Tint", "Swatch"));
    out.push_str(&line(
        &"-".repeat(wr),
        &"-".repeat(wg),
        &"-".repeat(wt),
        &"-".repeat(ws),
    ));
    for (role, g, tint) in &rows {
        out.push_str(&line(role, g, tint, "*"));
    }
    out.push_str("\nSwatch := Tint\n\n=end sheet\n");
    Ok(out)
}

/// The colors sheet `sheet` of a file gives, as `(role, #rrggbb)`: its
/// `Role` column and its `Tint` column, or its first `Color` column, as
/// they are calculated. Notices say what was left out.
pub fn colors_of(file_name: &str, text: &str, sheet: &str) -> Result<Colors, Vec<String>> {
    crate::with_file(file_name, text, Some(sheet), Options::default(), |file| {
        let t = file.sheets[0];
        let s = &file.program.sheets[t];
        let col = |name: &str| {
            s.cols
                .iter()
                .position(|c| c.name.eq_ignore_ascii_case(name))
        };
        let role = col("Role").ok_or(format!("`{sheet}` has no `Role` column"))?;
        let tint = col("Tint")
            .filter(|&c| s.cols[c].ty == S::Color)
            .or_else(|| s.cols.iter().position(|c| c.ty == S::Color))
            .ok_or(format!("`{sheet}` has no `Color` column"))?;
        let mut colors = Vec::new();
        let mut notices = Vec::new();
        for r in 0..s.nrows {
            let name = match file.engine.cell_shown(t, role, r) {
                Value::String(text, _) => text.trim().to_string(),
                Value::Null => continue,
                _ => {
                    notices.push(format!("row {} has no role", r + 1));
                    continue;
                }
            };
            if name.is_empty() {
                continue;
            }
            if !ROLES.contains(&name.as_str()) {
                notices.push(format!(
                    "`{name}` is not a role an Omarchy theme has, so it was left out"
                ));
                continue;
            }
            match file.engine.cell_shown(t, tint, r) {
                Value::Color(c) => {
                    let [r, g, b] = c.to_srgb();
                    colors.push((name, format!("#{r:02x}{g:02x}{b:02x}")));
                }
                _ => notices.push(format!("`{name}` has no color, so the theme's own is kept")),
            }
        }
        Ok((colors, notices))
    })
}

/// `colors.toml` with the colors given in place of its own, each line
/// where it was, and any role it did not have added at the end. A changed
/// background says whether the theme is dark or light.
pub fn merged(toml: &str, colors: &[(String, String)]) -> String {
    let given = |key: &str| {
        colors
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let mut out = format!("{MARK}\n");
    let mut seen = Vec::new();
    for line in toml.lines() {
        if line.trim() == MARK {
            continue;
        }
        match entry(line) {
            Some((key, old)) if key == "mode" => {
                let mode = given("background")
                    .and_then(|bg| omasheet_engine::omx::color::read(bg)?.ok())
                    .map(|c| if c.l < 0.5 { "dark" } else { "light" })
                    .unwrap_or(&old);
                out.push_str(&format!("mode = \"{mode}\"\n"));
            }
            Some((key, _)) if given(&key).is_some() => {
                out.push_str(&format!(
                    "{key} = \"{}\"\n",
                    given(&key).unwrap_or_default()
                ));
                seen.push(key);
            }
            _ => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    let mut added = false;
    for (key, value) in colors {
        if seen.contains(key) {
            continue;
        }
        if !added {
            out.push('\n');
            added = true;
        }
        out.push_str(&format!("{key} = \"{value}\"\n"));
        seen.push(key.clone());
    }
    out
}

/// A theme's name: lower case, digits and hyphens, as Omarchy writes them.
pub fn valid_name(name: &str) -> Result<String, String> {
    let name = name.trim().to_lowercase().replace([' ', '_'], "-");
    if name.is_empty()
        || name.starts_with('-')
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(format!(
            "`{name}` is not a theme name: use letters, digits and hyphens"
        ));
    }
    Ok(name)
}

/// Write the theme `name` with `toml` as its colors, in the user's themes,
/// with the backgrounds of the theme in use. It is a new theme: a stock
/// theme's name is refused, and so is a theme of the user's not made here.
pub fn write(name: &str, toml: &str) -> Result<PathBuf, String> {
    let name = valid_name(name)?;
    if stock_themes().join(&name).exists() {
        return Err(format!(
            "`{name}` is a theme Omarchy ships: give the new theme a name of its own"
        ));
    }
    let dir = user_themes().ok_or("there is no home folder")?.join(&name);
    let colors = dir.join("colors.toml");
    if dir.exists() {
        let ours = std::fs::read_to_string(&colors)
            .is_ok_and(|text| text.lines().next().is_some_and(|l| l.trim() == MARK));
        if !ours {
            return Err(format!(
                "there is already a theme `{name}` that omasheet did not make: choose another name"
            ));
        }
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::write(&colors, toml).map_err(|e| format!("{}: {e}", colors.display()))?;
    // The backgrounds of the theme in use, once: a theme with none would
    // have one drawn from its colors.
    let backgrounds = dir.join("backgrounds");
    if !backgrounds.exists()
        && let Some(from) = state().map(|s| s.join("theme/backgrounds"))
        && from.is_dir()
    {
        copy_dir(&from, &backgrounds)
            .map_err(|e| format!("the backgrounds could not be copied: {e}"))?;
    }
    Ok(dir)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        let target = to.join(entry.file_name());
        // A link is followed: the theme in use links to the stock files.
        if path.is_dir() {
            copy_dir(&path, &target)?;
        } else if path.is_file() {
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

/// Make theme `name` the one in use, with `omarchy theme set`.
pub fn set(name: &str) -> Result<(), String> {
    let out = Command::new("omarchy")
        .args(["theme", "set", name])
        .output()
        .map_err(|e| format!("omarchy could not be run: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let said = String::from_utf8_lossy(&out.stderr);
        let said = said.trim();
        Err(if said.is_empty() {
            format!("`omarchy theme set {name}` failed")
        } else {
            said.to_string()
        })
    }
}

/// Sheet `sheet` of a file as the new theme `name`, put in use: the theme
/// in use with the sheet's colors in place of its own. Notices say what
/// was left out.
pub fn apply(
    file_name: &str,
    text: &str,
    sheet: &str,
    name: &str,
) -> Result<Vec<String>, Vec<String>> {
    let (colors, notices) = colors_of(file_name, text, sheet)?;
    if colors.is_empty() {
        return Err(vec![format!("`{sheet}` has no colors for a theme")]);
    }
    let (_, toml) = current().map_err(|e| vec![e])?;
    let name = valid_name(name).map_err(|e| vec![e])?;
    write(&name, &merged(&toml, &colors)).map_err(|e| vec![e])?;
    set(&name).map_err(|e| vec![e])?;
    Ok(notices)
}

/// Pick a color from the screen with `hyprpicker`: `#rrggbb`, or `None`
/// where the pick was given up. It waits for the click.
pub fn pick() -> Result<Option<String>, String> {
    let out = Command::new("hyprpicker")
        // Not `--quiet`: hyprpicker prints the color as a log line, which
        // that would hold back. The color is found among what it prints.
        .args(["--format=hex", "--lowercase-hex", "--no-fancy"])
        .output()
        .map_err(|e| format!("hyprpicker could not be run: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .split_whitespace()
        .find(|w| {
            w.starts_with('#') && w.len() == 7 && w[1..].bytes().all(|b| b.is_ascii_hexdigit())
        })
        .map(str::to_lowercase))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = "mode = \"dark\"\n\naccent = \"#7aa2f7\"\nbackground = \"#1a1b26\"\n\nred = \"#F7768E\" # warm\n";

    #[test]
    fn reads_the_lines_of_a_theme() {
        assert_eq!(
            entries(TOML),
            vec![
                ("mode".into(), "dark".into()),
                ("accent".into(), "#7aa2f7".into()),
                ("background".into(), "#1a1b26".into()),
                ("red".into(), "#F7768E".into()),
            ]
        );
    }

    #[test]
    fn a_theme_is_a_sheet_that_reads_back() {
        let text = sheet("Theme", "tokyo-night", TOML).unwrap();
        assert!(
            text.contains("| red        | normal     | #f7768e | *      |"),
            "{text}"
        );
        assert!(!text.contains("mode"));
        let (colors, notices) = colors_of("t.omx", &text, "Theme").unwrap();
        assert!(notices.is_empty(), "{notices:?}");
        assert_eq!(colors[0], ("accent".to_string(), "#7aa2f7".to_string()));
        assert_eq!(colors.len(), 3);
    }

    #[test]
    fn a_formula_color_and_an_unknown_role() {
        let text = "=sheet T\n\nTint : Color\n\n| Role  | Tint    |\n| ----- | ------- |\n| red   | <red>   |\n| plum  | #8e4585 |\n| green | = <lime>.mix(<black>, 0.5) |\n\n=end sheet\n";
        match colors_of("t.omx", text, "T") {
            Ok((colors, notices)) => {
                assert_eq!(colors[0], ("red".to_string(), "#ff0000".to_string()));
                assert!(notices.iter().any(|n| n.contains("`plum`")), "{notices:?}");
                // A color worked out is written as the hex it comes to.
                assert_eq!(colors[1].0, "green");
                assert!(colors[1].1.starts_with('#') && colors[1].1.len() == 7);
            }
            Err(e) => panic!("{e:?}"),
        }
    }

    #[test]
    fn colors_go_where_they_were() {
        let colors = vec![
            ("red".to_string(), "#ff0000".to_string()),
            ("cursor".to_string(), "#ffffff".to_string()),
        ];
        let out = merged(TOML, &colors);
        assert!(out.starts_with(MARK));
        assert!(out.contains("red = \"#ff0000\"\n"));
        assert!(out.contains("accent = \"#7aa2f7\"\n"));
        assert!(out.ends_with("\ncursor = \"#ffffff\"\n"));
        assert!(out.contains("mode = \"dark\""));
        // A light background makes a light theme.
        let light = merged(TOML, &[("background".to_string(), "#fafafa".to_string())]);
        assert!(light.contains("mode = \"light\""), "{light}");
        // Made again, it is marked once.
        assert_eq!(merged(&out, &colors).matches(MARK).count(), 1);
    }

    #[test]
    fn a_name_is_as_omarchy_writes_it() {
        assert_eq!(valid_name("My Theme"), Ok("my-theme".into()));
        assert!(valid_name("../x").is_err());
        assert!(valid_name("").is_err());
    }
}
