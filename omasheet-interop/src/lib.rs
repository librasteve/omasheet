// Copyright (c) 2026 Stephen Roe

//! Omasheet at its edges: XLSX, CSV and JSON.
//!
//! An import turns a file into `.omx` source, which is then a file like any
//! other. An export writes the calculated sheets of a file. Neither is a way
//! to save a file: each says, as notices, what it could not carry across.

pub mod csv;
pub mod formula;
pub mod json;
pub mod parquet;
pub mod xlsx;

use omasheet_engine::omx::types::S;
use omasheet_engine::omx::{Program, Sources, compile};
use omasheet_engine::{Engine, Options, Value, base_of, table};

/// A file as `.omx` source, and what was changed or left behind on the way.
#[derive(Debug, Default)]
pub struct Imported {
    pub source: String,
    pub notices: Vec<String>,
}

/// One file an export wrote.
#[derive(Debug)]
pub struct Output {
    /// The sheet this file holds, when it holds one of several.
    pub sheet: Option<String>,
    pub bytes: Vec<u8>,
}

/// The files of an export, and what they do not hold exactly.
#[derive(Debug, Default)]
pub struct Exported {
    pub files: Vec<Output>,
    pub notices: Vec<String>,
}

/// One cell on its way into a file.
#[derive(Clone, Debug, PartialEq)]
pub enum Datum {
    Empty,
    /// Text that a cell reads as a value of this type: `19.99`, `2025-01-31`.
    Lit(String, S),
    Text(String),
    /// An OMX expression for the cell to work out.
    Formula(String),
}

impl Datum {
    /// What a cell reads `text` as: a number, a date, a time, `true` or
    /// `false`; anything else is text, and so is a quoted string or a
    /// formula, which stay as they are written.
    pub fn read(text: &str) -> Datum {
        use omasheet_engine::omx::ast::Lit;
        use omasheet_engine::omx::convert::{lit_type, parse_literal};
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Datum::Empty;
        }
        match parse_literal(trimmed) {
            Some(Lit::String(_)) | None => Datum::Text(text.to_string()),
            Some(lit) => Datum::Lit(trimmed.to_string(), lit_type(&lit)),
        }
    }

    fn label(&self) -> &str {
        match self {
            Datum::Empty | Datum::Formula(_) => "",
            Datum::Lit(s, _) | Datum::Text(s) => s,
        }
    }
}

/// A sheet on its way into a file: a name, a header row and rows of cells.
/// The names are as the file gives them, not yet identifiers.
#[derive(Debug, Default)]
pub struct Grid {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Datum>>,
    /// Keep every row, so that a row stays where a formula looks for it.
    pub fixed: bool,
    /// The zone a `Datetime` column declares, by column: `Datetime("Europe/London")`.
    /// Its cells are then the wall clock of that zone. Empty for a source
    /// with no zones.
    pub zones: Vec<Option<String>>,
    /// The type a column declares as its type line writes it, by column,
    /// where its cells do not say: `Mass[g]`, `Quantity`. Empty for a source
    /// with none.
    pub kinds: Vec<Option<String>>,
}

impl Grid {
    /// From rows of cells of which the first is the header.
    pub fn from_rows(name: &str, mut rows: Vec<Vec<Datum>>) -> Grid {
        let headers = if rows.is_empty() {
            Vec::new()
        } else {
            rows.remove(0)
                .iter()
                .map(|d| d.label().trim().to_string())
                .collect()
        };
        Grid {
            name: name.to_string(),
            headers,
            rows,
            fixed: false,
            zones: Vec::new(),
            kinds: Vec::new(),
        }
    }
}

const RESERVED: &[&str] = &[
    "if", "then", "else", "and", "or", "xor", "nand", "nor", "not", "in", "true", "false", "Inf",
    "NaN", "sheet", "const", "fn", "zone",
];

/// `raw` as an OMX identifier: the letters, digits and `_` of it, with a
/// capital after each gap. Empty if it has none of them.
pub fn identifier(raw: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            let c = if gap && !out.is_empty() {
                c.to_ascii_uppercase()
            } else {
                c
            };
            out.push(c);
            gap = false;
        } else {
            gap = true;
        }
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    if RESERVED.contains(&out.as_str()) {
        out.push('_');
    }
    out
}

/// A name for `raw` that is an identifier and not one of `taken`, to which
/// it is added. `fallback` is used when `raw` has nothing to make a name of.
fn name_for(
    raw: &str,
    fallback: &str,
    taken: &mut Vec<String>,
    notices: &mut Vec<String>,
) -> String {
    let base = match identifier(raw) {
        empty if empty.is_empty() => fallback.to_string(),
        name => name,
    };
    let mut name = base.clone();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{base}_{n}");
        n += 1;
    }
    if raw.trim().is_empty() {
        notices.push(format!("a column with no name was named `{name}`"));
    } else if name != raw {
        notices.push(format!("`{raw}` was renamed `{name}`"));
    }
    taken.push(name.clone());
    name
}

/// The `view` lines that read the file at `path` where it is, as tables, ready
/// to paste into an `.omx` file (open-a-big-csv D146): one for a file that is
/// one table, and one for each sheet of a JSON object of lists or of a workbook,
/// which a source names as `file.json#Sheet`. A workbook with formulas is
/// read as tables only where each is one filled down a column and holds up
/// (D154), and is an error otherwise.
pub fn table_source(path: &std::path::Path) -> Result<String, String> {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let full = full.to_string_lossy().to_string();
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let json = extension == "json";
    let tables: Vec<(String, String)> = if matches!(extension.as_str(), "xlsx" | "xlsm") {
        let sheets = omasheet_engine::xlsxcopy::sheets(path)?;
        // A table is values only. A workbook with a formula in it is read as
        // tables only where every formula is one filled down a column, which
        // is written as a calculated column and held to what the workbook has
        // (D154); otherwise it is imported, which keeps them.
        for sheet in &sheets {
            if omasheet_engine::xlsxcopy::has_formulas(path, sheet)? {
                return xlsx::table::plan(path);
            }
        }
        sheets
            .into_iter()
            .map(|sheet| {
                let source = format!("{full}#{sheet}");
                (sheet, source)
            })
            .collect()
    } else if json {
        let book = omasheet_engine::jsoncopy::sheets(path)?;
        if book.bare {
            vec![(stem, full)]
        } else {
            book.sheets
                .into_iter()
                .map(|sheet| {
                    let source = format!("{full}#{sheet}");
                    (sheet, source)
                })
                .collect()
        }
    } else {
        vec![(stem, full)]
    };
    let (mut taken, mut notices) = (Vec::new(), Vec::new());
    let mut out = String::new();
    for (raw, source) in tables {
        let name = name_for(&raw, "Table", &mut taken, &mut notices);
        out.push_str(&format!(
            "view {name} := dataframe[{}]\n",
            omasheet_engine::omx::lexer::quoted(&source)
        ));
    }
    Ok(out)
}

/// Text as a cell holds it: bare where a cell would read it back as the
/// same text, and otherwise in quotes. Bare text is Markdown, and what is
/// imported is not, so text that Markdown would read as markup is in quotes
/// too.
fn text_cell(text: &str) -> String {
    use omasheet_engine::omx::convert::{parse_literal, parse_literal_with};
    let bare = Datum::read(text) == Datum::Text(text.to_string())
        && parse_literal(text.trim()).is_none()
        // A cell of an `.omx` file reads a unit after a number, `12g` or
        // `45°30′30″`, so such text is quoted to stay text.
        && parse_literal_with(text.trim(), true).is_none()
        && text == text.trim()
        && omasheet_md::is_plain(text)
        && !text.starts_with(['=', '#', '*'])
        && !text.contains(['|', '"', '\n', '\r', '\t'])
        && !text.contains(":=")
        && !text.chars().all(|c| matches!(c, '-' | ':' | ' '))
        && !RESERVED[11..]
            .iter()
            .any(|k| text.strip_prefix(k).is_some_and(|r| r.starts_with(' ')));
    if bare {
        return text.to_string();
    }
    let mut out = String::from('"');
    for c in text.replace("\r\n", "\n").chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number, `text` read as a `from`, as a literal of the type `to`, which
/// is the only way a column declared so takes it: `1.5e3` in a `Float`
/// column, `3/1` in a `Fraction`, `3.0` in a `Decimal`. `text` itself where
/// it is one already, or there is no such literal.
pub(crate) fn literal_of(text: &str, from: S, to: S) -> String {
    use omasheet_engine::omx::ast::Lit;
    use omasheet_engine::omx::convert::{convert, parse_literal_with};
    let whole = |t: &str| t.bytes().all(|b| b.is_ascii_digit() || b == b'-' || b == b'_');
    let Some(lit) = parse_literal_with(text, true) else {
        return text.to_string();
    };
    match to {
        S::Float => {
            let f = match convert(&lit, S::Float) {
                Ok(Lit::Float(f)) if f.is_finite() => f,
                _ => return text.to_string(),
            };
            format!("{f:e}")
        }
        // A whole number of 38 digits has no room for a `.0`, and reads as
        // a `Decimal` as it is.
        // One of 38 digits has no room for a `.0`, and reads as a `Decimal`
        // as it is.
        S::Decimal(_) if whole(text) && text.trim_start_matches('-').len() < 38 => {
            format!("{text}.0")
        }
        S::Fraction if whole(text) => format!("{text}/1"),
        S::Fraction if matches!(from, S::Decimal(_) | S::Percent) => {
            match convert(&lit, S::Fraction) {
                Ok(Lit::Fraction(r)) => {
                    let said = r.to_string();
                    if said.contains('/') { said } else { format!("{said}/1") }
                }
                _ => text.to_string(),
            }
        }
        S::Complex if !matches!(lit, Lit::Complex(..)) => format!("{text}+0i"),
        // The uncertainty of zero goes before an exponent.
        S::Scientific if !matches!(lit, Lit::Scientific(..)) => match text.split_once(['e', 'E']) {
            Some((digits, exponent)) => format!("{digits}(0)e{exponent}"),
            None => format!("{text}(0)"),
        },
        _ => text.to_string(),
    }
}

/// The type a column is declared to have, from the types of its cells:
/// `None` to leave it to the file, which reads exact numbers and text for
/// itself. Also whether the cells are of types that do not go together,
/// such as numbers and text: such a column is not declared, and each cell
/// is what it reads as.
fn column_type(cells: &[&Datum]) -> (Option<S>, bool) {
    let mut seen: Vec<S> = Vec::new();
    for cell in cells {
        let ty = match cell {
            Datum::Empty => continue,
            // What a formula gives is for the file to say.
            Datum::Formula(_) => return (None, false),
            Datum::Lit(_, ty) => *ty,
            Datum::Text(_) => S::String,
        };
        if !seen.contains(&ty) {
            seen.push(ty);
        }
    }
    let exact = |s: &S| s.is_exact();
    match seen.as_slice() {
        [] | [S::String] => (None, false),
        // Exact numbers are read back from their cells, but a decimal of more
        // places than a column infers would be read back as a fraction, so
        // the places it keeps are said.
        // A fraction written `1/3` is a literal only in a column that says it
        // is one.
        all if all.iter().all(exact) && all.contains(&S::Fraction) => (Some(S::Fraction), false),
        // Whole numbers are an `Integer` column and decimals a `Decimal`
        // one, of as many places as the longest needs.
        [S::Int] => (Some(S::Int), false),
        all if all.iter().all(|s| matches!(s, S::Int | S::Decimal(_))) => {
            // The places the cells need, at least one, and no more than the
            // longest whole part leaves room for in 38 digits.
            let (mut places, mut whole) = (1, 0);
            for cell in cells {
                let Datum::Lit(text, _) = cell else { continue };
                let (before, after) = text.split_once('.').unwrap_or((text, ""));
                // A lone zero before the point takes none of the 38.
                let digits = before.trim_start_matches(['-', '0']);
                whole = whole.max(digits.bytes().filter(u8::is_ascii_digit).count());
                places = places.max(after.trim_end_matches('0').len());
            }
            let places = places.min(38usize.saturating_sub(whole)) as u8;
            (Some(S::Decimal(places)), false)
        }
        [one] if one.is_exact() => (Some(*one), false),
        // Exact numbers of other kinds together are left to the file, which
        // reads each cell as what it is.
        all if all.iter().all(exact) => (None, false),
        [one] => (Some(*one), false),
        all if all.iter().all(|s| exact(s) || *s == S::Float) => (Some(S::Float), false),
        _ => (None, true),
    }
}

/// The names a sheet and its columns are given.
#[derive(Clone, Debug)]
pub(crate) struct Names {
    pub sheet: String,
    pub columns: Vec<String>,
}

/// How many columns a grid has.
fn width(grid: &Grid) -> usize {
    grid.rows
        .iter()
        .map(Vec::len)
        .chain([grid.headers.len()])
        .max()
        .unwrap_or(0)
}

/// Identifiers for each grid and its columns, saying what was renamed.
pub(crate) fn names(grids: &[Grid], notices: &mut Vec<String>) -> Vec<Names> {
    let mut sheets = Vec::new();
    grids
        .iter()
        .enumerate()
        .map(|(g, grid)| {
            let sheet = name_for(&grid.name, &format!("Sheet{}", g + 1), &mut sheets, notices);
            let mut taken = Vec::new();
            let columns = (0..width(grid))
                .map(|c| {
                    let raw = grid.headers.get(c).map_or("", String::as_str);
                    name_for(raw, &format!("Column{}", c + 1), &mut taken, notices)
                })
                .collect();
            Names { sheet, columns }
        })
        .collect()
}

/// Where a formula was written: the bytes of the source it takes up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub grid: usize,
    pub column: usize,
    /// `None` for the formula of a whole column.
    pub row: Option<usize>,
    pub start: usize,
    pub end: usize,
}

/// Write sheets as `.omx` source.
pub fn write_omx(grids: Vec<Grid>, notices: &mut Vec<String>) -> String {
    let names = names(&grids, notices);
    write_named(&grids, &names, notices).0
}

/// The formula every row of a column has, when they all have the same one.
fn column_formula(rows: &[Vec<Datum>], c: usize) -> Option<&str> {
    let Some(Datum::Formula(first)) = rows.first().map(|row| &row[c]) else {
        return None;
    };
    let same = |row: &Vec<Datum>| matches!(&row[c], Datum::Formula(f) if f == first);
    (rows.len() > 1 && rows.iter().all(same)).then_some(first.as_str())
}

/// Write sheets as `.omx` source under the names given, and say where each
/// formula went.
pub(crate) fn write_named(
    grids: &[Grid],
    names: &[Names],
    notices: &mut Vec<String>,
) -> (String, Vec<Place>) {
    let mut out = String::new();
    let mut places = Vec::new();
    for (g, grid) in grids.iter().enumerate() {
        let sheet = &names[g].sheet;
        let columns = &names[g].columns;
        let width = width(grid);
        if width == 0 {
            continue;
        }
        let cell = |row: &'_ Vec<Datum>, c: usize| row.get(c).cloned().unwrap_or(Datum::Empty);
        let mut rows: Vec<Vec<Datum>> = grid
            .rows
            .iter()
            .map(|row| (0..width).map(|c| cell(row, c)).collect())
            .collect();
        // A line with nothing on it is not a row.
        if width == 1 && !grid.fixed {
            let before = rows.len();
            rows.retain(|row| row[0] != Datum::Empty);
            if rows.len() < before {
                notices.push(format!("`{sheet}`: empty rows were left out"));
            }
        }

        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("sheet {sheet}\n\n"));
        let kind = |c: usize| grid.kinds.get(c).and_then(|k| k.as_deref());
        // A column with a declared type has no need of one from its cells.
        let types: Vec<(Option<S>, bool)> = (0..width)
            .map(|c| match kind(c) {
                Some(_) => (None, false),
                None => column_type(&rows.iter().map(|row| &row[c]).collect::<Vec<_>>()),
            })
            .collect();
        let declared: Vec<(&str, String, Option<&str>)> = (0..width)
            .filter_map(|c| {
                let zone = grid.zones.get(c).and_then(|z| z.as_deref());
                let ty = match kind(c) {
                    Some(k) => k.to_string(),
                    None => types[c].0?.to_string(),
                };
                Some((columns[c].as_str(), ty, zone))
            })
            .collect();
        // What each declared column's numbers are written as.
        let spelled: Vec<Option<S>> = (0..width)
            .map(|c| match kind(c) {
                Some(k) => S::from_name(k),
                None => types[c].0,
            })
            .collect();
        let longest = declared
            .iter()
            .map(|(name, _, _)| name.len())
            .max()
            .unwrap_or(0);
        for (name, ty, zone) in &declared {
            match zone.filter(|_| *ty == S::Datetime.to_string()) {
                Some(zone) => out.push_str(&format!("{name:longest$} : {ty}(\"{zone}\")\n")),
                None => out.push_str(&format!(
                    "{name:longest$} : {}\n",
                    omasheet_engine::doc::general_type(ty)
                )),
            }
        }
        if !declared.is_empty() {
            out.push('\n');
        }
        for c in (0..width).filter(|c| types[*c].1) {
            notices.push(format!(
                "`{sheet}.{}` holds values of more than one type, and has no type of its own",
                columns[c]
            ));
        }

        let computed: Vec<Option<&str>> = (0..width).map(|c| column_formula(&rows, c)).collect();
        let mut lines: Vec<Vec<String>> = vec![columns.clone()];
        for row in &rows {
            lines.push(
                row.iter()
                    .enumerate()
                    .map(|(c, d)| match d {
                        _ if computed[c].is_some() => "*".to_string(),
                        Datum::Empty => String::new(),
                        Datum::Lit(text, from) => match spelled[c] {
                            Some(to) => literal_of(text, *from, to),
                            None => text.clone(),
                        },
                        Datum::Text(text) => text_cell(text),
                        Datum::Formula(f) => format!("= {f}"),
                    })
                    .collect(),
            );
        }
        let widths: Vec<usize> = (0..width)
            .map(|c| {
                lines
                    .iter()
                    .map(|l| l[c].chars().count())
                    .max()
                    .unwrap_or(0)
                    // At least as wide as the `---` that Markdown asks for.
                    .max(3)
            })
            .collect();
        // A Markdown table: each line between outer pipes, and a `---` line
        // under the header row.
        for (l, line) in lines.iter().enumerate() {
            let mut text = String::from("| ");
            for (c, cell) in line.iter().enumerate() {
                if c > 0 {
                    text.push_str(" | ");
                }
                if l > 0 && computed[c].is_none() && matches!(rows[l - 1][c], Datum::Formula(_)) {
                    places.push(Place {
                        grid: g,
                        column: c,
                        row: Some(l - 1),
                        start: out.len() + text.len(),
                        end: out.len() + text.len() + cell.len(),
                    });
                }
                text.push_str(cell);
                text.push_str(&" ".repeat(widths[c] - cell.chars().count()));
            }
            out.push_str(&text);
            out.push_str(" |\n");
            if l == 0 {
                let rule: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
                out.push_str(&format!("| {} |\n", rule.join(" | ")));
            }
        }
        let longest = (0..width)
            .filter(|c| computed[*c].is_some())
            .map(|c| columns[c].len())
            .max()
            .unwrap_or(0);
        for c in 0..width {
            let Some(formula) = computed[c] else { continue };
            if !places.iter().any(|p| p.grid == g && p.row.is_none()) {
                out.push('\n');
            }
            let line = format!("{:longest$} := {formula}\n", columns[c]);
            places.push(Place {
                grid: g,
                column: c,
                row: None,
                start: out.len(),
                end: out.len() + line.len(),
            });
            out.push_str(&line);
        }
    }
    (out, places)
}

/// A calculated file, for an export to read.
pub(crate) struct File<'a> {
    pub program: &'a Program,
    pub engine: &'a Engine<'a>,
    /// The sheets to export, by index.
    pub sheets: Vec<usize>,
}

impl File<'_> {
    pub fn name(&self, t: usize) -> &str {
        &self.program.sheets[t].name
    }

    /// `Sheet.Column`, for a notice.
    pub fn column(&self, t: usize, c: usize) -> String {
        let sheet = &self.program.sheets[t];
        format!("{}.{}", sheet.name, sheet.cols[c].name)
    }
}

/// The unit a column of quantities shows its values in, where its format
/// names one: `USD` for `Currency[USD]`, `kg` for `Mass`. A format with no
/// unit names none.
pub(crate) fn quantity_unit(col: &omasheet_engine::omx::check::Column) -> Option<siquant::Unit> {
    use omasheet_engine::omx::colfmt::Format;
    // A bare `Duration` is shown in the forms its cells are written in, and
    // is written as they are: only one that names a unit has numbers of it.
    let named = matches!(&col.format, Some(Format::Quantity(q)) if q.unit.is_some());
    if col.ty == omasheet_engine::omx::types::S::Duration && !named {
        return None;
    }
    match col.shown_format().as_deref() {
        Some(omasheet_engine::omx::colfmt::Format::Quantity(q)) => q.unit.clone(),
        _ => None,
    }
}

/// Things an export could not write exactly, each with the columns it
/// happened in, in the order they were met.
#[derive(Default)]
pub(crate) struct Losses(Vec<(&'static str, Vec<String>)>);

impl Losses {
    pub fn add(&mut self, what: &'static str, column: String) {
        let at = match self.0.iter().position(|(w, _)| *w == what) {
            Some(at) => at,
            None => {
                self.0.push((what, Vec::new()));
                self.0.len() - 1
            }
        };
        if !self.0[at].1.contains(&column) {
            self.0[at].1.push(column);
        }
    }

    pub fn notices(self) -> Vec<String> {
        self.0
            .into_iter()
            .map(|(what, columns)| format!("{what}: {}", columns.join(", ")))
            .collect()
    }
}

pub(crate) const FAILED: &str = "cells that could not be calculated were left empty";

/// Compile and calculate a file, and hand it to `write`. A file that does
/// not compile is not exported: the error is its diagnostics.
pub(crate) fn with_file<T>(
    name: &str,
    text: &str,
    sheet: Option<&str>,
    options: Options,
    write: impl FnOnce(&File) -> Result<T, String>,
) -> Result<T, Vec<String>> {
    let mut sources = Sources::new();
    let src = sources.add(name, text);
    let (mut program, mut diags) = compile(text, src);
    // A `view` holds its rows in a file of its own, which has to be read
    // before anything can be written out of it (D62).
    let mut tables = table::Tables::default();
    if diags.is_empty() {
        tables = table::read(&mut program, base_of(&options), &mut diags);
    }
    if !diags.is_empty() {
        return Err(diags.iter().map(|d| sources.render(d)).collect());
    }
    let tables = omasheet_engine::resolve_views(&mut program, &options, tables);
    let program = program;
    let engine = Engine::with_tables(&program, options, tables);
    let zone = engine.take_diags();
    if !zone.is_empty() {
        return Err(zone.iter().map(|d| sources.render(d)).collect());
    }
    engine.run();
    let sheets = match sheet {
        None => (0..program.sheets.len()).collect(),
        Some(wanted) => match program.sheets.iter().position(|t| t.name == wanted) {
            Some(t) => vec![t],
            None => {
                let names: Vec<&str> = program.sheets.iter().map(|t| t.name.as_str()).collect();
                return Err(vec![format!(
                    "omasheet: {name} has no sheet `{wanted}`; its sheets are {}\n",
                    names.join(", ")
                )]);
            }
        },
    };
    if sheets.is_empty() {
        return Err(vec![format!("omasheet: {name} has no sheets to export\n")]);
    }
    let file = File {
        program: &program,
        engine: &engine,
        sheets,
    };
    write(&file).map_err(|e| vec![format!("omasheet: {e}\n")])
}

/// Whether a value is one a cell can hold and an export can write.
pub(crate) fn is_failure(v: &Value) -> bool {
    matches!(
        v,
        Value::Error | Value::Vector(_) | Value::Sheet(_) | Value::Row(_) | Value::Range { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_identifiers() {
        assert_eq!(identifier("Unit Price"), "UnitPrice");
        assert_eq!(identifier("unit price (net)"), "unitPriceNet");
        assert_eq!(identifier("2024"), "_2024");
        assert_eq!(identifier("in"), "in_");
        assert_eq!(identifier("%"), "");
    }

    #[test]
    fn quotes_text_a_cell_would_read_otherwise() {
        assert_eq!(text_cell("Jan"), "Jan");
        assert_eq!(text_cell("N/A"), "N/A");
        assert_eq!(text_cell("42"), "\"42\"");
        // A time has two digits each side of the `:`; anything else is text.
        assert_eq!(Datum::read("9:30"), Datum::Text("9:30".to_string()));
        assert_eq!(text_cell("9:30"), "9:30");
        assert_eq!(text_cell("09:30"), "\"09:30\"");
        assert_eq!(text_cell("=SUM(A1:A3)"), "\"=SUM(A1:A3)\"");
        assert_eq!(text_cell("a|b"), "\"a|b\"");
        assert_eq!(text_cell(" padded"), "\" padded\"");
        assert_eq!(text_cell("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(text_cell("sheet Sales"), "\"sheet Sales\"");
        assert_eq!(text_cell("---"), "\"---\"");
        // What is imported is not Markdown: markup is kept as it is.
        assert_eq!(text_cell("so *very* good"), "\"so *very* good\"");
        assert_eq!(text_cell("[a](b.md)"), "\"[a](b.md)\"");
        assert_eq!(text_cell("a `b` c"), "\"a `b` c\"");
        assert_eq!(text_cell("<b>x</b>"), "\"<b>x</b>\"");
        assert_eq!(text_cell("AT&amp;T"), "\"AT&amp;T\"");
        assert_eq!(
            text_cell("snake_case, 2 * 3, Ada & Co"),
            "snake_case, 2 * 3, Ada & Co"
        );
    }
}
