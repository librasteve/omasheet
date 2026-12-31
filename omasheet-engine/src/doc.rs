// Copyright (c) 2026 Stephen Roe

//! An editable file for interactive front ends.
//!
//! The `.omx` text stays the single source of truth: every edit rewrites the
//! text and the file is then re-read and re-evaluated. A [`Snapshot`] is what
//! a grid shows: for each cell, the value to display and the source to edit.
//!
//! Unlike the command line, a document is evaluated even when it has errors,
//! so that one mistyped formula does not blank the rest of the grid; cells
//! that could not be calculated show as errors.

use crate::Options;
use crate::datefmt::Names;
use crate::eval::Engine;
use crate::table::Copying;
use crate::unitcells::{self, Meaning};
use crate::value::{Value, arith, delocalised, format_exact, format_styled};
use omasheet_omx::ast::{BinOp, Expr, ExprKind, Lit, UnOp};
use omasheet_omx::colfmt::{DurationStyle, Format, closing};
use omasheet_omx::date::{self, Style};
use omasheet_omx::file::{
    FileAst, NoteTarget, PLOT_KEYS, PLOT_KINDS, PlotDecl, SchemaLine, SheetDecl, ident_len,
    note_links, parse_file, split_cells,
};
use omasheet_omx::parser::parse_expr;
use omasheet_omx::style::{Block as Outline, Style as CellStyle, outline};
use omasheet_omx::types::Base;
use omasheet_omx::{ColKind, Diagnostic, S, Sources, Span, compile, text};
use std::cmp::Ordering;
use std::sync::Arc;

const UNDO_LIMIT: usize = 200;

/// A sheet whose rows are not its own text and are more than this many is
/// paged: its cells are formatted as the grid shows them rather than all at
/// once (D80). One the text holds is formatted whole, since the text it is
/// edited through is that size already.
pub const PAGED_ROWS: usize = 10_000;

/// How many rows of a paged sheet's selection [`Document::summary`] reads
/// at a time. Small in tests, so that a selection of the Titanic file
/// crosses blocks.
const SUMMARY_ROWS: usize = if cfg!(test) { 100 } else { 16_384 };

/// A fresh file: one small empty sheet to type into.
pub const BLANK: &str = "=sheet Sheet1\n\n| A   | B   | C   | D   | E   |\n| --- | --- | --- | --- | --- |\n|     |     |     |     |     |\n|     |     |     |     |     |\n|     |     |     |     |     |\n|     |     |     |     |     |\n|     |     |     |     |     |\n\n=end sheet\n";

#[derive(Debug, Default, Clone)]
pub struct Snapshot {
    pub sheets: Vec<SheetSnap>,
    pub consts: Vec<ConstSnap>,
    pub funcs: Vec<FuncSnap>,
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone)]
pub struct SheetSnap {
    pub name: String,
    pub columns: Vec<ColumnSnap>,
    /// Every row, formatted; empty for a paged sheet, whose rows are asked
    /// for with [`Document::rows`].
    pub rows: Vec<Vec<CellSnap>>,
    /// How many rows the sheet has, paged or not.
    pub nrows: usize,
    /// The style each row's leftmost cell says for the whole row, in the
    /// file's order; empty where the sheet has none.
    pub row_styles: Vec<CellStyle>,
    /// The blocks of rows and of columns that heading levels declare, which
    /// the grid folds. A sheet with any has no sort or filter.
    pub row_outline: Vec<Outline>,
    pub col_outline: Vec<Outline>,
    /// For each row, the head of the block it sums up, for a summary row.
    pub row_owner: Vec<Option<usize>>,
    pub col_owner: Vec<Option<usize>>,
    /// Its rows are formatted as they are asked for, not held here: a big
    /// sheet whose rows are a file's or another sheet's (D80).
    pub paged: bool,
    /// The Parquet file the rows are read from, for a `table`; `None` for a
    /// sheet that holds its own rows. A `view` is read-only: the file
    /// is never written back, so no edit of it is taken (D49).
    pub source: Option<String>,
    /// The sheet is written as `:=` lines alone, so it has no text behind a
    /// cell and no row of its own to change: it is shown and not edited,
    /// as a table is.
    pub derived: bool,
    /// The expression a sheet computed from one is written with, `Sales |>
    /// head(3)`, for the tab to mark it and say what it is. `None` for a
    /// sheet whose rows are its own or a file's (D90).
    pub view: Option<String>,
    /// The sheet is made by `group_by` and `agg`, or by `join`: rows of
    /// its own, and a formula a sort cannot be added to the end of, so it
    /// is sorted in the grid alone, as a table is.
    pub grouped: bool,
    /// How many key columns of a rollup are shown as the first: 0 for none.
    pub tree: usize,
    /// The rows are a file's first few, shown while the rest is copied: the
    /// sheet has more rows than it shows, as many as the file has.
    pub sampled: bool,
}

#[derive(Debug, Clone)]
pub struct ColumnSnap {
    pub name: String,
    /// The column type, or empty when it is not known.
    pub ty: String,
    /// The type is written in the file, as `Name : Type`, and its cells
    /// are held to it.
    pub declared: bool,
    /// The `:=` expression of a computed column; `None` for a data column.
    pub formula: Option<String>,
    /// How its values are shown, as its type line writes it: `'.2f`,
    /// `%d %b %Y`.
    pub format: Option<String>,
    /// The unit is shown once, in the head, as `Mass[kg]`, and the cells are
    /// numbers.
    pub lifted: bool,
    /// The unit a column of quantities is held and shown in: the one its
    /// format names, or the preferred unit of its type. Empty for any other
    /// column, and for a `Quantity` that has none.
    pub unit: String,
    /// The unit the cells of a `Quantity` column with no unit of its own are
    /// written in, the first one found: where `Set unit…` starts. Empty
    /// otherwise.
    pub inferred_unit: String,
    /// The alignment, bold, italic and heading level its header cell says
    /// for the whole column.
    pub style: CellStyle,
}

#[derive(Debug, Clone, Default)]
pub struct CellSnap {
    /// The calculated value.
    pub value: Value,
    /// The value as shown in the grid.
    pub display: String,
    /// The value in full, as a file writes it, when it is shown otherwise.
    pub exact: Option<String>,
    /// Whether it is shown with fewer digits than it has, which grouping
    /// them, or the locale's point, does not make it.
    pub shortened: bool,
    /// What the cell holds in the file: a literal, or `= expression`. For a
    /// computed column, the column's expression.
    pub source: String,
    pub numeric: bool,
    /// The unit a quantity is shown with, at the end of `display`, for the
    /// grid to set apart from its number; `None` where it shows none.
    pub unit: Option<String>,
    /// The currency sign a format puts before the number, `€` in `€4.50`, for
    /// the grid to set apart as a unit is; `None` where there is none.
    pub unit_lead: Option<String>,
    pub formula: bool,
    /// Why the cell could not be calculated, if it could not.
    pub error: Option<String>,
    /// What the calculation did to give a value it was not asked for: an
    /// uncertain value made a `Float` beside a `Complex`. The cell has its
    /// value, so this is not an error.
    pub warning: Option<String>,
}

/// What a block of cells adds up to.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// How many of the cells hold a value.
    pub count: usize,
    /// The sum and the mean of the numbers among them, as text; `None`
    /// if there are no numbers.
    pub numbers: Option<(String, String)>,
}

/// The cells of a selection as they are added up: how many hold a value,
/// the plain numbers among them and their sum, and the measures, quantities
/// or durations, of one kind.
struct Tally {
    count: usize,
    numbers: usize,
    sum: Value,
    measures: Measures,
}

/// The measures in a selection, added where they are of one kind: quantities
/// of one dimension (`5kg` and `300g`, or `$5` and `3EUR`, by the rates), or
/// durations. Quantities in one unit are added in it; in several, in the
/// preferred unit of their type, and where it has none, not at all. A
/// selection of two kinds, or of measures and plain numbers, has no sum.
enum Measures {
    None,
    /// The sum, how many, and whether more than one unit is among them.
    Quantities(siquant::Quantity, usize, bool),
    Durations(i128, usize),
    Mixed,
}

impl Tally {
    fn new() -> Tally {
        Tally {
            count: 0,
            numbers: 0,
            sum: Value::int(0.into()),
            measures: Measures::None,
        }
    }

    fn add(&mut self, value: &Value) -> Option<()> {
        if !matches!(value, Value::Null | Value::Error) {
            self.count += 1;
        }
        if value.is_numeric() {
            self.numbers += 1;
            self.sum = arith(BinOp::Add, &self.sum, value).ok()?;
        }
        self.measures = match (
            std::mem::replace(&mut self.measures, Measures::Mixed),
            value,
        ) {
            (m, v) if !matches!(v, Value::Quantity(_) | Value::Duration(_)) => {
                // A number beside measures is neither.
                if v.is_numeric() && !matches!(m, Measures::None) {
                    Measures::Mixed
                } else {
                    m
                }
            }
            (Measures::None, Value::Quantity(q)) => {
                Measures::Quantities(q.quantity().clone(), 1, false)
            }
            (Measures::None, Value::Duration(us)) => Measures::Durations(i128::from(*us), 1),
            (Measures::Quantities(sum, n, many), Value::Quantity(q)) => match sum.add(q) {
                Ok(next) => Measures::Quantities(next, n + 1, many || sum.unit() != q.unit()),
                Err(_) => Measures::Mixed,
            },
            (Measures::Durations(sum, n), Value::Duration(us)) => {
                Measures::Durations(sum + i128::from(*us), n + 1)
            }
            _ => Measures::Mixed,
        };
        Some(())
    }
}

/// A function the file defines.
#[derive(Debug, Clone)]
pub struct FuncSnap {
    pub name: String,
    /// How it is called, such as `Margin(revenue, cost)`.
    pub usage: String,
    /// The expression it stands for.
    pub source: String,
    /// The comment written above it.
    pub doc: String,
}

#[derive(Debug, Clone)]
pub struct ConstSnap {
    pub name: String,
    pub source: String,
    pub display: String,
    /// The value in full, when it is shown with fewer digits than it has.
    pub exact: Option<String>,
    pub error: Option<String>,
    /// A number, a quantity or the like: set right in the grid.
    pub numeric: bool,
    /// One every file has, such as `pi`: shown greyed, and replaced by a
    /// constant of the same name rather than edited.
    pub builtin: bool,
}

#[derive(Debug, Clone)]
pub struct Problem {
    pub line: usize,
    pub column: usize,
    pub message: String,
    /// The cell the problem is in, as (sheet, row, column), for going
    /// straight to it. `None` for a problem no cell claimed: one in the
    /// text around the sheets, or in a sheet that did not compile.
    pub cell: Option<(usize, usize, usize)>,
}

/// The grid's order of each sorted table, shared between the document and
/// the steps of its history, so that a step keeps an order without copying
/// it.
type Orders = std::collections::HashMap<String, Arc<Vec<usize>>>;

/// A state of the document to undo or redo to: its text, and the order the
/// grid shows each table's rows in, which a sort changes without the text.
struct Step {
    text: String,
    orders: Orders,
    /// The filters in force, as the app wrote them down: opaque here.
    filters: String,
}

/// A table's file the document could hold whole, and what that would take
/// (D157): the columns its sheet reads, and their size in memory as the
/// file's footer gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct ToHold {
    pub path: std::path::PathBuf,
    pub columns: Vec<String>,
    pub bytes: usize,
}

pub struct Document {
    text: String,
    /// The cells the last change of a column's type, unit or format leaves
    /// to be rewritten, if the user says so.
    offer: Option<UnitOffer>,
    snapshot: Snapshot,
    undo: Vec<Step>,
    redo: Vec<Step>,
    style: Style,
    /// What the locale calls the days and months, for a column's format.
    names: Names,
    /// Show date-times on the clocks of this machine.
    local: bool,
    /// The directory a `table`'s source is read relative to: the directory
    /// of the file, not the one the program was started in. `None` is the
    /// working directory. See [`Document::set_base`].
    base: Option<std::path::PathBuf>,
    /// The order a table's rows are shown in, by sheet name, where one has
    /// been sorted: the rows of its file, by number. A table's rows are not
    /// the text's, so this is a view of them -- it is not written or saved --
    /// and the grid, a copy and the summary of a selection all read the
    /// snapshot it orders. A sort is a step to undo, as an edit is.
    orders: Orders,
    /// The filters in force, as the app wrote them down, which are the
    /// grid's alone like a table's order: a change of them is a step to
    /// undo, and so is kept here, not read.
    filters: String,
    /// How the constants' values are shown, a number format as a column's:
    /// read from the file's `consts [..]` line, which the app writes.
    const_format: String,
    /// The tables' files held whole in memory, by path (D157). Kept across
    /// rebuilds, and dropped when the text no longer names the file or the
    /// file has changed. See [`Document::to_hold`] and [`Document::hold`].
    whole: crate::table::Store,
    /// Whether a table over a CSV with no copy yet waits for one or shows
    /// its sample meanwhile.
    copying: Copying,
    /// How many edits have been committed. See [`Document::edit_count`].
    edits: usize,
    /// The engine of the last rebuild, kept so that a paged sheet's cells
    /// can be calculated and formatted when they are shown (D80).
    engine: Option<Engine<'static>>,
    /// Why each computed column of each sheet failed, for a paged sheet's
    /// cells, which are made after the rebuild that knew.
    column_errors: Vec<Vec<Option<String>>>,
    /// More rows than this and a sheet the text does not hold is paged.
    /// [`PAGED_ROWS`], but for a test.
    paged_rows: usize,
    /// The columns of tables read whole, kept across rebuilds so that an
    /// edit does not read them from their files again (D150). See
    /// [`Document::column_cache`].
    columns: crate::table::ColumnCache,
}

impl Default for Document {
    fn default() -> Self {
        Document::from_text(BLANK)
    }
}

/// A sheet's expression without the `|> sort(…)` it ends in, if it ends in
/// one: a sort's arguments are names and a bare word, so its parentheses
/// hold no others.
fn without_last_sort(expr: &str) -> &str {
    let trimmed = expr.trim_end();
    let Some(body) = trimmed.strip_suffix(')') else {
        return trimmed;
    };
    let Some(open) = body.rfind('(') else {
        return trimmed;
    };
    let head = body[..open].trim_end();
    let Some(head) = head.strip_suffix("sort") else {
        return trimmed;
    };
    // `sort` itself, and not the end of a longer name such as `resort`.
    if head.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
        return trimmed;
    }
    match head.trim_end().strip_suffix("|>") {
        Some(rest) => rest.trim_end(),
        None => trimmed,
    }
}

/// The narrowest kind of text every cell of a column reads as. `None`
/// where they are not all text, not all one kind of it, or there are none.
///
/// This is the app's own reading, for what a column's type is shown as
/// where the file does not say. The checker is not told and the file is not
/// changed, so the column is still held to `String`: a column that gains an
/// odd value later is never in breach of a type it did not declare.
fn narrower_text_type(rows: &[Vec<CellSnap>], col: usize) -> Option<&'static str> {
    // One pass, and it gives up as soon as no kind is left: this is read
    // again for every column each time the file is rebuilt, which is once
    // per edit.
    let (mut url, mut email, mut uuid) = (true, true, true);
    let mut held_any = false;
    for row in rows {
        let held = match row.get(col).map(|cell| &cell.value) {
            Some(Value::String(held, _)) => held,
            // An empty cell says nothing either way.
            Some(Value::Null) => continue,
            _ => return None,
        };
        held_any = true;
        url = url && text::is_url(held);
        email = email && text::is_email(held);
        uuid = uuid && text::is_uuid(held);
        if !(url || email || uuid) {
            return None;
        }
    }
    if !held_any {
        return None;
    }
    // A `mailto:` address reads as both a web address and an email address,
    // so the web address is taken first.
    match (url, email, uuid) {
        (true, ..) => Some("Url"),
        (_, true, _) => Some("Email"),
        (.., true) => Some("Uuid"),
        _ => None,
    }
}

/// A value as a cell shows it where its column has no format.
fn shown_text(engine: &Engine, v: &Value) -> String {
    match v {
        Value::Sheet(_) => "<sheet>".to_string(),
        Value::Row(_) => "<row>".to_string(),
        other => engine.show(other, false),
    }
}

/// Why a sheet's data takes no edit, if it takes none: it is calculated
/// from an expression, or it is a `view` of a Parquet file (D49).
pub fn read_only_why(snap: &SheetSnap) -> Option<String> {
    if snap.view.is_some() {
        return Some(format!("`{}` is calculated: edit its formula", snap.name));
    }
    snap.source.as_ref()?;
    Some(format!("`{}` is read-only: import to edit", snap.name))
}

/// The format in a `consts [format]` line, `Some` if the line is one.
fn consts_line(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("consts")?;
    let rest = rest.strip_prefix([' ', '\t'])?.trim();
    let inner = rest.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.trim().to_string())
}

/// How the constants' values are shown, as the file's `consts [..]` line,
/// before the first sheet, says.
fn const_format_in(text: &str) -> String {
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("=sheet") || t.starts_with("=view") || t.starts_with("=plot") {
            break;
        }
        if let Some(f) = consts_line(line) {
            return f;
        }
    }
    DEFAULT_CONST_FORMAT.to_string()
}

/// How the constants' values are shown when the file does not say: ten
/// significant digits, the unit set apart by a space. `consts []` says none.
pub const DEFAULT_CONST_FORMAT: &str = "; _.10g";

/// What a number shown with fewer digits than it has is in full.
fn exact_text(v: &Value, quoted: bool, shown: &str, style: &Style) -> Option<String> {
    let full = match v {
        // Two's complement is the whole number, not one cut short.
        Value::Int(_, b) if *b != Base::Dec => return None,
        Value::Int(_, _)
        | Value::Decimal(_)
        | Value::Percent(_)
        | Value::Float(_)
        | Value::Scientific(..)
        | Value::Quantity(_)
        | Value::Complex(..)
        | Value::Vector(_) => format_exact(v, quoted, style),
        // A fraction is shown as itself, `2 3/4`, or as a decimal marked cut:
        // only a cut one has more to say, or a whole one, whose digits may be
        // grouped.
        Value::Fraction(r) if r.is_integer() || shown.ends_with('·') => {
            format_exact(v, quoted, style)
        }
        _ => return None,
    };
    (full != shown).then_some(full)
}

/// The format `text` makes for `value`, where it is of a type that takes
/// one: a quantity, a `Scientific` or a plain number.
fn const_format_of(value: &Value, text: &str) -> Option<Format> {
    if text.is_empty() {
        return None;
    }
    let ty = match value {
        Value::Quantity(_) => S::Quantity(omasheet_omx::types::QId::ANY),
        Value::Scientific(..) => S::Scientific,
        Value::Float(_) | Value::Decimal(_) | Value::Fraction(_) => S::Float,
        _ => return None,
    };
    Format::parse(text, ty).ok().filter(|f| f.takes(ty))
}

/// The unit a quantity is shown with, where `display` ends in it: the
/// column's, or the value's own. A number shown cut ends in a mark after it.
fn unit_shown(value: &Value, format: Option<&Format>, display: &str) -> Option<String> {
    if let Value::Duration(_) = value {
        return match format {
            Some(Format::Quantity(f)) => f.unit.as_ref().map(|u| u.to_string()),
            _ => None,
        }
        .filter(|u| display.ends_with(u.as_str()));
    }
    let Value::Quantity(q) = value else {
        return None;
    };
    let shown = display.strip_suffix(crate::value::MORE).unwrap_or(display);
    let column = match format {
        Some(Format::Quantity(f)) => f.unit.as_ref().map(|u| u.to_string()),
        _ => None,
    };
    // `*` picks the prefix for each value, so the unit it ends in, `km` or
    // `mm`, is neither the column's nor the value's: it is what follows the
    // number.
    if let Some(Format::Quantity(f)) = format
        && f.number.is_some_and(|n| n.prefixed)
        && let Some(at) = shown.rfind(|c: char| c.is_ascii_digit() || c == ')')
    {
        let unit = shown[at + 1..].trim_start();
        return (!unit.is_empty()).then(|| unit.to_string());
    }
    // The unit is shown as the SI writes it, `m⋅s⁻¹`, unless the format asks
    // for the notation the parser reads: the form that ends the display is it.
    // A column of pence or cents shows its unit as `p` or `¢`, `p⋅kWh⁻¹`.
    let sub = match format {
        Some(Format::Quantity(f)) => f.number.and_then(|n| n.sub),
        _ => None,
    };
    [column, Some(q.unit().to_string())]
        .into_iter()
        .flatten()
        .filter(|u| !u.is_empty())
        .flat_map(|u| {
            let small = sub.map(|s| omasheet_omx::colfmt::sub_unit_text(&u, s));
            [small, Some(omasheet_omx::colfmt::pretty_unit(&u)), Some(u)]
        })
        .flatten()
        .find(|u| {
            shown.strip_suffix(u.as_str()).is_some_and(|number| {
                number
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_digit() || c == ')' || c == ' ')
            })
        })
}

/// The currency sign a format puts before the number, `€` of `€4.50` and of
/// `-€2.00`: what comes before the first digit, where the format asks for a
/// sign in each row and not after it.
fn unit_lead(value: &Value, format: Option<&Format>, display: &str) -> Option<String> {
    let (Value::Quantity(_), Some(Format::Quantity(f))) = (value, format) else {
        return None;
    };
    let number = f.number?;
    if !number.sign || number.sign_after || number.sub.is_some() {
        return None;
    }
    let sign = display.trim_start_matches(['-', '+', ' ']);
    let end = sign.find(|c: char| c.is_ascii_digit())?;
    (end > 0).then(|| sign[..end].to_string())
}

/// A cell as the grid shows it: its value formatted as its column says.
fn cell_snap(
    engine: &Engine,
    style: &Style,
    format: Option<&Format>,
    value: Value,
    source: String,
    error: Option<String>,
    warning: Option<&str>,
) -> CellSnap {
    let failed = matches!(value, Value::Error);
    // A time worked out by a formula that writes a clock, in a column that
    // says nothing of how it is shown, is shown as one: `+01:00 + 30s` is
    // `+01:00:30`.
    let own = match (&value, format) {
        (Value::Quantity(q), None)
            if source.starts_with('=')
                && omasheet_omx::duration::writes_clock(&source)
                && crate::quantity::clock_micros(q).is_some() =>
        {
            Some(Format::Duration(DurationStyle::Clock))
        }
        _ => None,
    };
    let format = own.as_ref().or(format);
    // A column's format shows its numbers as it says, so one it rounds is
    // not one shown short.
    let display = match format {
        Some(_) => engine.show_in(&value, false, format),
        None => shown_text(engine, &value),
    };
    let full = match (&value, format) {
        // A pattern may leave part out, and `%M:%S` reads back as hours, so
        // what is copied is the whole clock.
        (Value::Quantity(q), Some(Format::Duration(_))) => {
            crate::quantity::clock_micros(q).map(omasheet_omx::duration::format_clock)
        }
        _ => exact_text(&value, false, &display, style),
    };
    let unit = unit_shown(&value, format, &display);
    let unit_lead = unit_lead(&value, format, &display);
    // `general` marks what it cuts, so that is shown in full too.
    let general = match format {
        Some(Format::General) => true,
        Some(Format::Quantity(f)) => f.number == Some(Default::default()),
        _ => false,
    };
    let cut = general && display.ends_with(crate::value::MORE);
    // Money is shown to the places it is spent in unless the format gives
    // its own, so an amount with more to it is shown short.
    let spent = match (&value, format) {
        (Value::Quantity(q), Some(Format::General)) => crate::quantity::finer_than_spent(q),
        (Value::Quantity(q), Some(Format::Quantity(f))) => {
            f.number
                .is_none_or(|n| n.places.is_none() && n.sub.is_none())
                && crate::quantity::finer_than_spent(q)
        }
        _ => false,
    };
    CellSnap {
        unit,
        unit_lead,
        shortened: (format.is_none() || cut || spent)
            && full
                .as_ref()
                .is_some_and(|f| *f != delocalised(&display, style)),
        exact: full,
        display,
        // A quantity or a duration is a number with a unit: the grid sets it right, as a
        // number, not left as text. A boolean is set right too, so that the
        // `1` and `0` of a `Boolean[10]` column line up as digits do.
        numeric: value.is_numeric()
            || matches!(
                value,
                Value::Quantity(_) | Value::Duration(_) | Value::Boolean(_)
            ),
        value,
        formula: source.starts_with('='),
        error: error.or_else(|| failed.then(|| "this cell could not be calculated".to_string())),
        warning: warning.map(str::to_string),
        source,
    }
}

fn contains(outer: Span, inner: Span) -> bool {
    inner.start >= outer.start && inner.start <= outer.end
}

/// A date or time typed the way `style` writes it (`31/1/2025`, `9:30 pm`),
/// as a file writes it, for a column of type `ty`. `None` if it is not one.
///
/// A day and a month alone, `2/3`, take `year` where there is one: the year
/// of the nearest cell above with a year in it, or else this year.
fn iso_entry(style: &Style, ty: &str, input: &str, year: Option<i64>) -> Option<String> {
    let text = input.trim();
    let date = || {
        style.parse_date(text).map(date::format).or_else(|| {
            let (month, day) = style.parse_day_month(text)?;
            let days = date::from_ymd(year?, month, day)?;
            Some(date::format(days))
        })
    };
    let time = || style.parse_time(text).map(date::format_time);
    let datetime = || style.parse_datetime(text).map(date::format_datetime);
    match ty {
        "Date" => date(),
        "Clock" => time(),
        // A date alone is the start of that day.
        "Datetime" => datetime().or_else(|| Some(format!("{}T00:00", date()?))),
        // With no type to go by, only what cannot be anything else: a date
        // needs its year in full.
        "" => {
            let full_year = text
                .split(|c: char| !c.is_ascii_digit())
                .any(|part| part.len() == 4);
            datetime().or_else(date).filter(|_| full_year).or_else(time)
        }
        _ => None,
    }
}

/// The year a cell of a date column holds, as a file writes it.
fn year_of(cell: &str) -> Option<i64> {
    let (year, rest) = cell.trim().split_at_checked(4)?;
    (year.bytes().all(|b| b.is_ascii_digit()) && rest.starts_with('-'))
        .then(|| year.parse().ok())?
}

/// What can be typed into a cell of a column of type `ty`, with an example
/// written the way `style` reads it. Empty when the type is not known.
pub fn entry_hint(style: &Style, ty: &str) -> String {
    // A day past the twelfth, so the order of day and month is plain.
    let day = date::from_ymd(2025, 1, 31).unwrap_or(0);
    let time = date::time_from(17, 5, 0).unwrap_or(0);
    let or_iso = if style.is_iso() { "" } else { " or ISO" };
    // The hints are in `resources/entry_hints.txt`, one line to a type.
    let hints = include_str!("../resources/entry_hints.txt");
    let find = |key: &str| {
        hints.lines().find_map(|line| {
            let (name, hint) = line.split_once('|')?;
            (!line.starts_with('#') && name.trim() == key).then(|| hint.trim().to_string())
        })
    };
    // A format is in brackets after the name, `Decimal[.2f]`, and is not
    // part of what is typed.
    let base = ty.split_once('[').map_or(ty, |(name, _)| name);
    let (key, unit) = match S::from_name(ty) {
        // Money has a hint of its own: it is written by a sign or a code.
        Some(S::Quantity(_)) if ty == "Currency" => ("Currency", String::new()),
        Some(S::Quantity(id)) => match omasheet_omx::units::preferred(id) {
            Some(unit) => ("Quantity kind", unit.to_string()),
            None => ("Quantity", String::new()),
        },
        _ => (base, String::new()),
    };
    let Some(hint) = find(key) else {
        return String::new();
    };
    hint.replace("{date_pattern}", &style.date_pattern())
        .replace(
            "{datetime}",
            &style.datetime(day as i64 * date::DAY_MICROS + time / date::NANOS_PER_MICRO),
        )
        .replace("{date}", &style.date(day))
        .replace("{time}", &style.time(time))
        .replace("{or_iso}", or_iso)
        .replace("{name}", ty)
        .replace("{unit}", &unit)
}

/// The legend of a help panel from a resource `text` of sections, for a column
/// of the given `family`: a line `#<TAB>Title` for each section that applies,
/// and under it a line `symbol<TAB>meaning<TAB>example` for each row, or
/// `:<TAB>note` for a note. A section starts `== Title | Families`.
fn legend(text: &str, families_of_column: &[&str], samples: (&str, &str)) -> String {
    let mut out = Vec::new();
    let mut shown = false;
    // Sections of one title, for different families, show under one heading.
    let mut last = "";
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // A heading is `== Title | Families`, the families being capitalised
        // words; a row that starts with the operator `==` is not one.
        let heading = line.strip_prefix("== ").and_then(|head| {
            let (title, families) = head.split_once(" | ")?;
            let named = |w: &str| w.chars().next().is_some_and(char::is_uppercase);
            (!families.is_empty() && families.split_whitespace().all(named))
                .then_some((title, families))
        });
        if let Some((title, families)) = heading {
            shown = families
                .split_whitespace()
                .any(|f| f == "Any" || families_of_column.contains(&f));
            if shown && title.trim() != last {
                last = title.trim();
                out.push(format!("#\t{last}"));
            }
        } else if shown {
            if let Some(note) = line.strip_prefix(": ") {
                out.push(format!(":\t{note}"));
            } else {
                let cells: Vec<&str> = line.splitn(3, " | ").collect();
                out.push(cells.join("\t"));
            }
        }
    }
    out.join("\n")
        .replace("{v}", samples.0)
        .replace("{w}", samples.1)
}

/// The group of formats a column of type `ty` is shown in the Formats panel:
/// one set of sections for each. Currency is a group of its own, not a kind
/// of Quantity, and so is Time.
pub fn format_group(ty: &str) -> &'static str {
    // Whole numbers, in whatever base, are a group of their own.
    if matches!(ty, "Integer" | "Hex" | "Rgb" | "Octal" | "Binary") {
        return "Integer";
    }
    match S::from_name(ty) {
        Some(S::Scientific) => "Scientific",
        Some(S::Quantity(_)) => match ty {
            "Currency" => "Currency",
            "Time" => "Time",
            "Angle" => "Angle",
            _ => "Quantity",
        },
        Some(S::Duration | S::Date | S::Clock | S::Datetime) => "Datetime",
        Some(S::Boolean) => "Boolean",
        Some(S::String | S::Email | S::Url | S::Uuid) => "String",
        Some(S::Gps | S::GpsZ | S::GpsZm) => "GPS",
        Some(S::Color) => "Color",
        // Any other, and no type at all, is read as a real number: the pane
        // is never empty.
        Some(_) | None => "Real",
    }
}

/// The legend of the Formats panel for a column of type `ty`, from
/// `resources/format_help.txt`, whose sections are each tagged with the
/// groups of `format_group` that show them.
pub fn format_help(ty: &str) -> String {
    let group = format_group(ty);
    let text = legend(
        include_str!("../resources/format_help.txt"),
        &[group],
        ("", ""),
    );
    // The sections that start open: the others of the group are closed. A
    // group not named here starts with all of them open.
    let open: &[&str] = match (group, ty) {
        ("Scientific", _) => &["uncertainty flags"],
        ("Quantity", _) => &["unit flags"],
        ("Time", _) => &["Time"],
        ("Angle", _) => &["Angle"],
        ("Currency", _) => &["Currency flags"],
        // Every type of date and time has all their sections, with those of
        // its own open.
        ("Datetime", "Date") => &["Datetime", "Date"],
        ("Datetime", "Clock") => &["Datetime", "Clock"],
        ("Datetime", "Duration") => &["Duration"],
        ("Datetime", _) => &["Datetime", "Date", "Clock"],
        _ => return text,
    };
    let lines = text.lines().map(|line| {
        if line.strip_prefix("#\t").is_some_and(|t| !open.contains(&t)) {
            format!("{line}\tclosed")
        } else {
            line.to_string()
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The legend of the Operators panel of the filter box for a column of type
/// `ty`, from `resources/filter_help.txt`: sections for every column and
/// those for its kind of values. An unknown or empty type gets the sections
/// for every column.
pub fn filter_help(ty: &str) -> String {
    let (families, samples): (&[&str], _) = match S::from_name(ty) {
        Some(S::String | S::Email | S::Url | S::Uuid) => (&["Text"], ("'a'", "'m'")),
        Some(S::Date) => (&["Date"], ("2025-01-01", "2025-12-31")),
        Some(S::Clock) => (&["Time"], ("08:00", "17:30")),
        Some(S::Datetime) => (&["Date", "Time"], ("2025-01-01T08:00", "2025-12-31T17:30")),
        Some(S::Duration) => (&["Span"], ("PT1H", "P1D")),
        Some(S::Boolean | S::Gps | S::GpsZ | S::GpsZm | S::Color) | None => (&[], ("1", "10")),
        Some(_) => (&["Number"], ("1", "10")),
    };
    legend(
        include_str!("../resources/filter_help.txt"),
        families,
        samples,
    )
}

/// A format for a column of type `ty` with each unit named in words written as
/// its symbol: `week` is `wk`, `kilometres.hour^-1; .0f` is `km.h^-1; .0f`.
/// Only the units of a quantity or a `Duration` format are read this way, and
/// a term that is a symbol already, or names no unit, is left as it is.
pub fn unit_words(ty: &str, format: &str) -> String {
    if !S::from_name(ty).is_some_and(|s| s.is_quantity() || s == S::Duration) {
        return format.to_string();
    }
    let (head, rest) = match format.find(';') {
        Some(at) => format.split_at(at),
        None => (format, ""),
    };
    let mut changed = false;
    // The flags of the unit come before it, `*m`, `$EUR`.
    let head = head.trim();
    let mut flags = omasheet_omx::colfmt::unit_flags_len(head);
    // `volt` is a word, not the flag `v` and `olt`.
    let first = head.split(['.', '^']).next().unwrap_or(head).trim();
    if head.starts_with('v') && unit_named(first).is_some() {
        flags = 0;
    }
    let (star, units) = head.split_at(flags);
    let terms: Vec<String> = units
        .split('.')
        .map(|term| {
            let (name, exp) = match term.find('^') {
                Some(at) => term.split_at(at),
                None => (term, ""),
            };
            match unit_named(name.trim()) {
                Some(symbol) => {
                    changed = true;
                    format!("{symbol}{exp}")
                }
                None => term.to_string(),
            }
        })
        .collect();
    if !changed {
        return format.to_string();
    }
    format!("{star}{}{rest}", terms.join("."))
}

/// The symbol of the unit `word` names, singular or plural, with a prefix's
/// name or without. `None` for a symbol, which needs no change.
fn unit_named(word: &str) -> Option<String> {
    let parses = |s: &str| siquant::Unit::parse(s, siquant::Scope::Live).is_ok();
    if word.is_empty() || parses(word) {
        return None;
    }
    let word = word
        .to_lowercase()
        .replace("meter", "metre")
        .replace("liter", "litre")
        .replace("feet", "foot");
    let reg = siquant::Registry::builtin();
    let named = |name: &str| {
        let name = match name {
            "celsius" => "degree celsius",
            "fahrenheit" => "degree fahrenheit",
            other => other,
        };
        reg.units()
            .find(|u| u.name.to_lowercase() == name)
            .map(|u| u.symbol.to_string())
    };
    [
        Some(word.as_str()),
        word.strip_suffix('s'),
        word.strip_suffix("es"),
    ]
    .into_iter()
    .flatten()
    .find_map(|w| {
        named(w).or_else(|| {
            reg.prefixes().find_map(|p| {
                let symbol = format!("{}{}", p.symbol, named(w.strip_prefix(p.name)?)?);
                parses(&symbol).then_some(symbol)
            })
        })
    })
}

/// Formats to offer a column of type `ty`, `(format, what it shows)`, for the
/// picker of `Set format…`. `unit` is the unit of a column of quantities, which
/// the formats of one are written after. Only those that read, and that the
/// type takes, are offered, so what is listed is what Apply will accept.
pub fn format_suggestions(ty: &str, unit: &str) -> Vec<(String, String)> {
    let general = (
        omasheet_omx::colfmt::GENERAL.to_string(),
        "natural, but inexact".to_string(),
    );
    let Some(s) = S::from_name(ty) else {
        return vec![general];
    };
    // `*` takes a metric unit without its prefix, `*g` for a column of `kg`.
    let bare = siquant::Registry::builtin()
        .prefixes()
        .filter_map(|p| unit.strip_prefix(p.symbol));
    let star = std::iter::once(unit)
        .chain(bare)
        .map(|u| format!("*{u}"))
        .find(|f| Format::parse(f, s).is_ok_and(|parsed| parsed.takes(s)));
    let mut list: Vec<(String, &str)> = match s {
        S::Hex | S::Rgb => vec![
            ("x".into(), "hex, no prefix"),
            ("#x".into(), "hex with 0x"),
            ("#08x".into(), "eight digits"),
            ("08X".into(), "eight digits, capitals"),
        ],
        S::Octal => vec![
            ("o".into(), "octal, no prefix"),
            ("#o".into(), "octal with a leading 0"),
            ("03o".into(), "three digits at least"),
        ],
        S::Binary => vec![
            ("b".into(), "binary, no prefix"),
            ("#b".into(), "binary with 0b"),
            ("08b".into(), "eight digits"),
        ],
        S::Int => vec![
            ("'d".into(), "grouped in threes"),
            ("08d".into(), "eight digits"),
        ],
        S::Decimal | S::Float | S::Percent | S::Fraction => vec![
            ("'.2f".into(), "grouped, two places"),
            (".3e".into(), "e notation, three places"),
            ("+.0f".into(), "a sign, no places"),
            (".3g".into(), "three significant digits"),
            ("; ppm".into(), "see Scales"),
        ],
        // Both parts are shown by the format.
        S::Complex => vec![
            (".2f".into(), "two places"),
            (".0f".into(), "no places"),
            (".3g".into(), "three significant digits"),
            (".3e".into(), "e notation"),
        ],
        S::Scientific => vec![
            (".2f".into(), "(nn) style, 2 places"),
            (".3e-3".into(), "(nn) style, e notation"),
            ("±.3e-3".into(), "± with e notation"),
            ("~.2f".into(), "value only, 2 places"),
        ],
        S::String | S::Email | S::Url | S::Uuid => vec![
            ("clip".into(), "cut at the edge"),
            ("wrap".into(), "carried on to more lines"),
        ],
        S::Boolean => vec![
            ("10".into(), "1 and 0"),
            ("xo".into(), "x and o"),
            ("XO".into(), "X and O"),
            ("✓✗".into(), "a tick and a cross"),
        ],
        S::Date => vec![
            ("%d %b %Y".into(), "31 Jan 2025"),
            ("%a %-d %b %Y".into(), "Fri 31 Jan 2025"),
            ("%A %d %B %Y".into(), "Friday 31 January 2025"),
            ("%Y-%m-%d".into(), "2025-01-31"),
            ("%d/%m/%Y".into(), "31/01/2025"),
            ("%x".into(), "as the locale writes it"),
        ],
        S::Clock => vec![
            ("%H:%M".into(), "17:05"),
            ("%H:%M:%S".into(), "17:05:00"),
            ("%-I:%M %p".into(), "5:05 PM"),
            ("%X".into(), "as the locale writes it"),
        ],
        S::Datetime => vec![
            ("%d %b %Y %H:%M".into(), "31 Jan 2025 17:05"),
            ("%Y-%m-%d %H:%M:%S".into(), "2025-01-31 17:05:00"),
            ("%d/%m/%Y %H:%M %Z".into(), "31/01/2025 17:05 BST"),
            ("%a %-d %b %H:%M".into(), "Fri 31 Jan 17:05"),
            ("%c".into(), "as the locale writes it"),
        ],
        S::Duration => vec![("iso".into(), "PT1H30M")],
        // Money: the places it is spent in by default, and a sign to show it by.
        S::Quantity(_) if siquant::Registry::builtin().rate(unit).is_some() => vec![
            (unit.to_string(), "code in head, 2 places"),
            (format!("${unit}"), "symbol in each row"),
            (format!("${unit}; '.0f"), "grouped, no places"),
            (format!("$>{unit}"), "symbol after"),
            (format!("{unit}; .4f"), "four places"),
            (format!("v{unit}"), "code in each row"),
            (format!("$c{unit}"), "in cents (or pence)"),
        ],
        S::Quantity(_) if !unit.is_empty() => vec![
            (format!("{unit}; .2f"), "unit in head, 2 places"),
            (format!("v{unit}"), "unit in each row"),
            (format!("v{unit}; .3e"), "same, e notation"),
        ],
        // No unit: each value is shown in its own, and only `general` is offered.
        S::Quantity(_) => Vec::new(),
        S::Color => vec![
            ("oklch".into(), "oklch(62.8% 0.258 29)"),
            ("hex".into(), "#ff0000, in sRGB"),
            ("fill".into(), "the cell filled, no text"),
        ],
        S::Gps | S::GpsZ | S::GpsZm => vec![
            ("dms".into(), "0°7′40″W 51°30′27″N"),
            ("dms.1".into(), "0°7′40.1″W 51°30′26.6″N"),
        ],
        _ => Vec::new(),
    };
    // Money takes no prefix; the other quantities have it after the plain unit.
    if let (S::Quantity(_), Some(star)) = (s, star)
        && siquant::Registry::builtin().rate(unit).is_none()
    {
        list.push((star, "adjust prefix by row"));
    }
    // An angle and a time have their own after the first two lines, `general`
    // and the first of the Quantity list.
    if let S::Quantity(id) = s {
        let own: Vec<(String, &str)> = if omasheet_omx::colfmt::is_angle(id) {
            vec![("dms".into(), "45°30′30″"), ("dms.1".into(), "45°30′30.0″")]
        } else if omasheet_omx::colfmt::is_time(id) {
            vec![
                ("%H:%M:%S".into(), "+01:30:00"),
                ("%H:%M".into(), "+01:30"),
                ("%M:%S".into(), "-90:00"),
            ]
        } else {
            Vec::new()
        };
        let at = list.len().min(1);
        list.splice(at..at, own);
    }
    let rest = list
        .into_iter()
        .filter(|(f, _)| Format::parse(f, s).is_ok_and(|parsed| parsed.takes(s)))
        .map(|(f, what)| (f, what.to_string()));
    // A column with a unit keeps it: `mm; general`, not `general`, which
    // would show it in the kind's own unit.
    let money = matches!(s, S::Quantity(_)) && siquant::Registry::builtin().rate(unit).is_some();
    let general = (takes_general(s) && !money).then(|| {
        let kept = format!("{unit}; {}", omasheet_omx::colfmt::GENERAL);
        if !unit.is_empty() && Format::parse(&kept, s).is_ok_and(|parsed| parsed.takes(s)) {
            (kept, "natural, but inexact".to_string())
        } else {
            general
        }
    });
    general.into_iter().chain(rest).collect()
}

/// A row or column picked by counting, as a formula writes it.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    /// `*`: the formula's own row or column.
    Here,
    /// `*+n` or `*-n`.
    Off(i64),
    /// A number; a negative one counts from the end.
    At(i64),
}

impl Pick {
    fn of(e: &Expr) -> Option<Pick> {
        let int = |e: &Expr| match &e.kind {
            ExprKind::Lit(Lit::Int(k, _)) => Some(*k),
            _ => None,
        };
        match &e.kind {
            ExprKind::Cursor => Some(Pick::Here),
            ExprKind::Binary(op @ (BinOp::Add | BinOp::Sub), l, r)
                if matches!(l.kind, ExprKind::Cursor) =>
            {
                let by = int(r)?;
                Some(Pick::Off(if *op == BinOp::Sub { -by } else { by }))
            }
            ExprKind::Unary(UnOp::Neg, a) => int(a).map(|k| Pick::At(-k)),
            _ => int(e).map(Pick::At),
        }
    }

    /// The position picked out of `n`, from a formula at `own`. It may be
    /// off either end.
    fn at(self, own: Option<usize>, n: usize) -> Option<i64> {
        Some(match self {
            Pick::Here => own? as i64,
            Pick::Off(d) => own? as i64 + d,
            Pick::At(k) if k < 0 => k + n as i64,
            Pick::At(k) => k,
        })
    }

    /// Position `to` of `n`, written the way this pick was, from a formula
    /// at `own`.
    fn write(self, to: i64, own: Option<usize>, n: usize) -> String {
        match self {
            Pick::At(k) if k < 0 && to < n as i64 => (to - n as i64).to_string(),
            Pick::At(_) => to.to_string(),
            Pick::Here | Pick::Off(_) => offset_text(to - own.unwrap_or(0) as i64),
        }
    }
}

/// `*`, `*+2` or `*-1`.
fn offset_text(by: i64) -> String {
    match by {
        0 => "*".to_string(),
        _ => format!("*{by:+}"),
    }
}

/// The two ends of a range, and whether it starts after the first and stops
/// short of the second.
fn range_ends(e: &Expr) -> Option<(&Expr, &Expr, bool, bool)> {
    match &e.kind {
        ExprKind::Binary(op, lo, hi) => {
            let (after, exclusive) = op.range_ends()?;
            Some((lo, hi, after, exclusive))
        }
        _ => None,
    }
}

/// How an index names its columns.
enum ColPart<'a> {
    /// Every column.
    All,
    /// The first slot of `[columns; rows]`.
    Slot(&'a Expr),
    /// A name after the index or before it: `T[0].Name`, `T.Name[0]`.
    Field(&'a str, Span),
}

/// One index into a sheet: `T[columns; rows]` and its other spellings.
struct Site<'a> {
    /// The sheet as written; `None` for an index with no sheet name.
    sheet: Option<&'a str>,
    row: Option<&'a Expr>,
    col: ColPart<'a>,
    /// Inside a slot of another index, where the current row is a row of
    /// that index and not the formula's own.
    nested: bool,
    /// The whole index as written.
    at: Span,
}

/// The sheet an index is into, if its base says so: `Some(None)` for an
/// index with no sheet name.
fn base_sheet(e: &Expr) -> Option<Option<&str>> {
    match &e.kind {
        ExprKind::Own => Some(None),
        ExprKind::Name(name) => Some(Some(name)),
        _ => None,
    }
}

/// Every index into a sheet in `e`, and every name that stands alone, which
/// in a cell may be a column of the cell's own row.
fn sites<'a>(e: &'a Expr, nested: bool, out: &mut Vec<Site<'a>>, names: &mut Vec<(&'a str, Span)>) {
    match &e.kind {
        ExprKind::Lit(_) | ExprKind::Cursor | ExprKind::Own => {}
        // A back-reference names no column: it is this one.
        ExprKind::Back(_) => {}
        ExprKind::Seq { seeds, rule, limit } => {
            for seed in seeds {
                sites(seed, nested, out, names);
            }
            if let Some(rule) = rule {
                sites(rule, nested, out, names);
            }
            sites(limit, nested, out, names);
        }
        ExprKind::Name(name) => {
            if !nested {
                names.push((name, e.span));
            }
        }
        ExprKind::Unary(_, a) | ExprKind::Named(_, _, a) | ExprKind::By(a, _) => {
            sites(a, nested, out, names)
        }
        ExprKind::Binary(_, a, b) => {
            sites(a, nested, out, names);
            sites(b, nested, out, names);
        }
        ExprKind::If(a, b, c) => {
            sites(a, nested, out, names);
            sites(b, nested, out, names);
            sites(c, nested, out, names);
        }
        ExprKind::VecLit(items) | ExprKind::Call(_, _, items) => {
            for item in items {
                sites(item, nested, out, names);
            }
        }
        ExprKind::Field(a, name, span) => match &a.kind {
            // `T[0].Name`
            ExprKind::Index(base, slots)
                if slots.len() == 2 && slots[0].is_none() && base_sheet(base).is_some() =>
            {
                out.push(Site {
                    sheet: base_sheet(base).flatten(),
                    row: slots[1].as_ref(),
                    col: ColPart::Field(name, *span),
                    nested,
                    at: e.span,
                });
                if let Some(slot) = &slots[1] {
                    sites(slot, true, out, names);
                }
            }
            // `T.Name`: a sheet and its column, not a name on its own.
            ExprKind::Name(_) => {}
            _ => sites(a, nested, out, names),
        },
        ExprKind::Index(base, slots) => {
            if let Some(sheet) = base_sheet(base) {
                out.push(Site {
                    sheet,
                    row: slots.get(1).and_then(Option::as_ref),
                    col: match slots.first() {
                        Some(Some(slot)) => ColPart::Slot(slot),
                        _ => ColPart::All,
                    },
                    nested,
                    at: e.span,
                });
            } else if let ExprKind::Field(inner, name, span) = &base.kind
                && let ExprKind::Name(sheet) = &inner.kind
                && slots.len() == 1
            {
                // `T.Name[0]`
                out.push(Site {
                    sheet: Some(sheet),
                    row: slots[0].as_ref(),
                    col: ColPart::Field(name, *span),
                    nested,
                    at: e.span,
                });
            } else {
                sites(base, nested, out, names);
            }
            for slot in slots.iter().flatten() {
                sites(slot, true, out, names);
            }
        }
    }
}

/// Every place in `e` that the name `name` stands: alone, or as what is
/// indexed or read from.
fn named(e: &Expr, name: &str, out: &mut Vec<Span>) {
    match &e.kind {
        ExprKind::Lit(_) | ExprKind::Cursor | ExprKind::Own | ExprKind::Back(_) => {}
        ExprKind::Seq { seeds, rule, limit } => {
            for seed in seeds {
                named(seed, name, out);
            }
            if let Some(rule) = rule {
                named(rule, name, out);
            }
            named(limit, name, out);
        }
        ExprKind::Name(n) => {
            if n == name {
                out.push(e.span);
            }
        }
        ExprKind::Unary(_, a) | ExprKind::Named(_, _, a) | ExprKind::By(a, _) => {
            named(a, name, out)
        }
        ExprKind::Binary(_, l, r) => {
            named(l, name, out);
            named(r, name, out);
        }
        ExprKind::If(c, a, b) => {
            named(c, name, out);
            named(a, name, out);
            named(b, name, out);
        }
        ExprKind::VecLit(items) | ExprKind::Call(_, _, items) => {
            for item in items {
                named(item, name, out);
            }
        }
        ExprKind::Index(base, slots) => {
            named(base, name, out);
            for slot in slots.iter().flatten() {
                named(slot, name, out);
            }
        }
        ExprKind::Field(base, _, _) => named(base, name, out),
    }
}

/// Where a formula is: its sheet, and its row and column if it is in a cell.
#[derive(Clone, Copy)]
struct Place {
    sheet: Option<usize>,
    cell: Option<(usize, usize)>,
}

/// Every formula of a file, with spans into the text of the file.
fn formulas(ast: &FileAst) -> Vec<(Place, Expr)> {
    let mut out = Vec::new();
    let nowhere = Place {
        sheet: None,
        cell: None,
    };
    for c in &ast.consts {
        out.extend(c.expr.clone().map(|e| (nowhere, e)));
    }
    for f in &ast.funcs {
        out.extend(f.expr.clone().map(|e| (nowhere, e)));
    }
    for p in &ast.plots {
        for c in &p.controls {
            out.extend(c.expr.clone().map(|e| (nowhere, e)));
        }
    }
    for (t, decl) in ast.sheets.iter().enumerate() {
        for (r, row) in decl.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if let Some(body) = cell.text.strip_prefix('=')
                    && let Ok(e) = parse_expr(body, 0, cell.span.start as usize + 1)
                {
                    let cell = Some((r, c));
                    out.push((
                        Place {
                            sheet: Some(t),
                            cell,
                        },
                        e,
                    ));
                }
            }
        }
        let place = Place {
            sheet: Some(t),
            cell: None,
        };
        for c in &decl.computed {
            out.extend(c.expr.clone().map(|e| (place, e)));
        }
    }
    out
}

/// Whether `site`, in a formula at `place`, is an index into sheet `t`; and
/// if so, whether a `*` in it is the formula's own cell.
fn into_sheet(site: &Site, place: Place, t: usize, name: &str) -> Option<bool> {
    let home = place.sheet == Some(t) && !site.nested;
    match site.sheet {
        Some(sheet) if sheet == name => Some(home && place.cell.is_some()),
        None if home => Some(place.cell.is_some()),
        _ => None,
    }
}

/// The names of the columns of a sheet, in order: those of the header row,
/// then any formula column it fails to name.
fn column_names(decl: &SheetDecl) -> Vec<&str> {
    let named = |name: &str| decl.header.iter().any(|h| h.0 == name);
    let header = decl.header.iter().map(|h| h.0.as_str());
    let rest = decl.computed.iter().map(|c| c.name.as_str());
    header.chain(rest.filter(|name| !named(name))).collect()
}

/// What a row holds for a formula column.
const FORMULA_CELL: &str = "*";

/// `(start, end, replacement)` in the text of a file.
type Edit = (usize, usize, String);

/// Note that `e` is to read `new`, unless it does already.
fn put(edits: &mut Vec<Edit>, text: &str, span: Span, new: String) {
    let (s, e) = (span.start as usize, span.end as usize);
    if text.get(s..e).is_some_and(|old| old != new) {
        edits.push((s, e, new));
    }
}

/// `text` with the links in its notes put through `map`. One to what is
/// gone is left as it is, for lint to warn of.
fn retarget_links(text: &str, map: &dyn Fn(&NoteTarget) -> Option<NoteTarget>) -> String {
    let ast = parse_file(text, 0, &mut Vec::new());
    let mut out = text.to_string();
    for note in ast.notes.iter().rev() {
        let (start, end) = (note.span.start as usize, note.span.end as usize);
        for link in note_links(&text[start..end]).into_iter().rev() {
            let at = start + link.target.start..start + link.target.end;
            let Some(old) = NoteTarget::parse(&text[at.clone()]) else {
                continue;
            };
            if let Some(new) = map(&old).filter(|new| *new != old) {
                out.replace_range(at, &new.text());
            }
        }
    }
    out
}

/// `text` with each note's target put through `map`: `Some` of another
/// target rewrites the note's opening line, `None` takes the note out.
fn retarget_notes(text: &str, map: &dyn Fn(&NoteTarget) -> Option<NoteTarget>) -> String {
    let text = &retarget_links(text, map);
    let ast = parse_file(text, 0, &mut Vec::new());
    let mut out = text.to_string();
    // The prompts follow their targets as the notes do, the last first.
    let mut tagged: Vec<_> = ast.notes.iter().chain(&ast.prompts).collect();
    tagged.sort_by_key(|n| n.span.start);
    for note in tagged.into_iter().rev() {
        let Some(old) = NoteTarget::parse(&note.target) else {
            continue;
        };
        let new = map(&old);
        if new.as_ref() == Some(&old) {
            continue;
        }
        let first = out[..note.span.start as usize]
            .rfind('\n')
            .map_or(0, |k| k + 1);
        match new {
            Some(new) => {
                let eol = out[first..].find('\n').map_or(out.len(), |k| first + k);
                let line = &out[first..eol];
                let Some(open) = line.find('[') else { continue };
                let mut depth = 0;
                let close = line[open..].char_indices().find_map(|(i, c)| {
                    match c {
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        _ => {}
                    }
                    (depth == 0).then_some(open + i)
                });
                if let Some(close) = close {
                    out.replace_range(first + open + 1..first + close, &new.text());
                }
            }
            None => {
                let end = note.span.end as usize;
                let mut end = out[end..].find('\n').map_or(out.len(), |k| end + k + 1);
                // A blank line that followed it goes too.
                if out[end..].starts_with('\n') {
                    end += 1;
                }
                out.replace_range(first..end, "");
            }
        }
    }
    out
}

/// `text` with `edits` made, and the sheets they fall in lined up again.
fn rewritten(text: &str, ast: &FileAst, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    edits.dedup_by_key(|e| e.0);
    let mut out = text.to_string();
    let mut touched: Vec<&str> = Vec::new();
    for (s, e, new) in &edits {
        let owner = ast.sheets.iter().rfind(|t| t.span.start as usize <= *s);
        if let Some(t) = owner.filter(|t| !touched.contains(&t.name.as_str())) {
            touched.push(&t.name);
        }
        out.replace_range(*s..*e, new);
    }
    for name in touched {
        let ast = parse_file(&out, 0, &mut Vec::new());
        if let Some(decl) = ast.sheets.iter().find(|t| t.name == name) {
            out = Grid::of(decl).write(decl, &out);
        }
    }
    out
}

/// Keep one slot on the rows or columns it picks while they are rearranged:
/// `place[k]` is where the k-th ends up, of `count` in all once any are
/// added, and `own` is where the formula is.
/// A single pick stays on its row or column; a range follows its two ends.
fn follow_slot(
    slot: &Expr,
    own: Option<usize>,
    place: &[usize],
    count: usize,
    text: &str,
    edits: &mut Vec<Edit>,
) {
    let n = place.len();
    let moved = |k: i64| usize::try_from(k).ok().and_then(|k| place.get(k)).copied();
    let new_own = own.and_then(|k| place.get(k)).copied();
    if let Some((lo, hi, after, exclusive)) = range_ends(slot) {
        let (Some(first), Some(last)) = (Pick::of(lo), Pick::of(hi)) else {
            return;
        };
        let (skip, past) = (i64::from(after), i64::from(exclusive));
        let ends = first
            .at(own, n)
            .map(|k| k + skip)
            .zip(last.at(own, n).map(|k| k - past));
        let Some((mut a, mut b)) = ends.filter(|(a, b)| a <= b) else {
            return;
        };
        // A range that loses an end to a deletion closes up on what is left.
        let gone = |k: i64| moved(k).is_some_and(|to| to >= count);
        while a < b && gone(a) {
            a += 1;
        }
        while b > a && gone(b) {
            b -= 1;
        }
        let (Some(a), Some(b)) = (moved(a), moved(b)) else {
            return;
        };
        let (a, b) = (a.min(b) as i64, a.max(b) as i64);
        let to = last.write(b + past, new_own, count);
        if matches!(first, Pick::At(_)) && a < skip {
            // Nothing comes before the first to start after: start on it.
            let op = if exclusive { "..^" } else { ".." };
            let from = first.write(a, new_own, count);
            put(edits, text, slot.span, format!("{from}{op}{to}"));
        } else {
            put(edits, text, lo.span, first.write(a - skip, new_own, count));
            put(edits, text, hi.span, to);
        }
    } else if let Some(pick) = Pick::of(slot).filter(|p| *p != Pick::Here)
        && let Some(to) = pick.at(own, n).and_then(moved)
    {
        put(
            edits,
            text,
            slot.span,
            pick.write(to as i64, new_own, count),
        );
    }
}

/// The edits that keep every row or column picked by counting on the row or
/// column it was, when those of sheet `t` are rearranged so that `place[k]`
/// is where the k-th ends up, of `count` in all. An offset in a formula column
/// is left alone:
/// one formula serves every row, so `*-1` goes on meaning the row before.
fn follow_move(
    ast: &FileAst,
    text: &str,
    t: usize,
    rows: bool,
    place: &[usize],
    count: usize,
) -> Vec<Edit> {
    let mut edits = Vec::new();
    let name = ast.sheets[t].name.as_str();
    for (at, expr) in formulas(ast) {
        let mut found = Vec::new();
        sites(&expr, false, &mut found, &mut Vec::new());
        for site in found {
            let Some(relative) = into_sheet(&site, at, t, name) else {
                continue;
            };
            let slot = match (rows, &site.col) {
                (true, _) => site.row,
                (false, ColPart::Slot(slot)) => Some(*slot),
                (false, _) => None,
            };
            let own = at
                .cell
                .filter(|_| relative)
                .map(|(r, c)| if rows { r } else { c });
            if let Some(slot) = slot {
                follow_slot(slot, own, place, count, text, &mut edits);
            }
        }
    }
    edits
}

/// A block of cells: its rows and its columns.
type Block = (std::ops::Range<usize>, std::ops::Range<usize>);

/// The column a site names, if it names one: its index, how it is written
/// (`None` for a name) and where.
fn one_column(
    site: &Site,
    own: Option<usize>,
    cols: &[&str],
) -> Option<(usize, Option<Pick>, Span)> {
    let named = |name: &str, span: Span| Some((cols.iter().position(|c| *c == name)?, None, span));
    match &site.col {
        ColPart::All => None,
        ColPart::Field(name, span) => named(name, *span),
        ColPart::Slot(slot) => match &slot.kind {
            ExprKind::Name(name) => named(name, slot.span),
            _ => {
                let pick = Pick::of(slot)?;
                let at = usize::try_from(pick.at(own, cols.len())?).ok()?;
                (at < cols.len()).then_some((at, Some(pick), slot.span))
            }
        },
    }
}

/// The one cell of a sheet that `site` reads, if it reads just one: its row
/// and column, each with how it is written and where.
#[allow(clippy::type_complexity)]
fn one_cell(
    site: &Site,
    own: Option<(usize, usize)>,
    nrows: usize,
    cols: &[&str],
) -> Option<((usize, Pick, Span), (usize, Option<Pick>, Span))> {
    let slot = site.row?;
    let pick = Pick::of(slot)?;
    let row = usize::try_from(pick.at(own.map(|o| o.0), nrows)?).ok()?;
    let col = one_column(site, own.map(|o| o.1), cols)?;
    Some(((row, pick, slot.span), col))
}

/// The edits that keep each formula reading a cell of `block`, cut from
/// sheet `t`, on that cell once it is `by` rows and columns away. Only a
/// reference to one cell follows it: a range or a whole column reads the
/// place, and so does a formula column.
fn follow_cut(ast: &FileAst, text: &str, t: usize, block: &Block, by: (i64, i64)) -> Vec<Edit> {
    follow_cells(ast, text, t, block, &|r, c| {
        (r as i64 + by.0, c as i64 + by.1)
    })
}

/// Where a cell of a block goes: its row and column once put down.
type Whither<'a> = &'a dyn Fn(usize, usize) -> (i64, i64);

/// As `follow_cut`, for a block whose cells each go where `map` says, as
/// when they are turned about.
fn follow_cells(ast: &FileAst, text: &str, t: usize, block: &Block, map: Whither) -> Vec<Edit> {
    let mut edits = Vec::new();
    let decl = &ast.sheets[t];
    let cols = column_names(decl);
    let nrows = decl.rows.len();
    let inside = |r: usize, c: usize| block.0.contains(&r) && block.1.contains(&c);
    for (at, expr) in formulas(ast) {
        let (mut found, mut names) = (Vec::new(), Vec::new());
        sites(&expr, false, &mut found, &mut names);
        for site in found {
            let Some(relative) = into_sheet(&site, at, t, &decl.name) else {
                continue;
            };
            let own = at.cell.filter(|_| relative);
            let Some(((r, row, row_span), (c, col, col_span))) = one_cell(&site, own, nrows, &cols)
            else {
                continue;
            };
            if !inside(r, c) {
                continue;
            }
            let (to_row, to_col) = map(r, c);
            if to_row != r as i64 {
                put(
                    &mut edits,
                    text,
                    row_span,
                    row.write(to_row, own.map(|o| o.0), nrows),
                );
            }
            if to_col != c as i64 {
                let new = match col {
                    Some(pick) => Some(pick.write(to_col, own.map(|o| o.1), cols.len())),
                    None => usize::try_from(to_col)
                        .ok()
                        .and_then(|c| cols.get(c))
                        .map(|name| name.to_string()),
                };
                if let Some(new) = new {
                    put(&mut edits, text, col_span, new);
                }
            }
        }
        // A column named on its own in a cell is that column of its row.
        let Some((r, _)) = at.cell.filter(|_| at.sheet == Some(t)) else {
            continue;
        };
        for (name, span) in names {
            let Some(c) = cols
                .iter()
                .position(|c| *c == name)
                .filter(|c| inside(r, *c))
            else {
                continue;
            };
            let (to_row, to_col) = map(r, c);
            if let Some(new) = usize::try_from(to_col).ok().and_then(|c| cols.get(c)) {
                let new = match to_row - r as i64 {
                    0 => new.to_string(),
                    rows => format!("[{new}; {}]", offset_text(rows)),
                };
                put(&mut edits, text, span, new);
            }
        }
    }
    edits
}

/// One slot of a formula that has moved `by` along its rows or columns: an
/// offset is counted again so that it is the row or column it was. A plain
/// `*` is the formula's own, wherever it is, and a range that ends on one
/// goes with the formula as it is.
fn shift_slot(slot: &Expr, by: i64, text: &str, edits: &mut Vec<Edit>) {
    let single = range_ends(slot).is_none();
    let shift = |e: &Expr, edits: &mut Vec<Edit>| match Pick::of(e) {
        Some(Pick::Off(d)) => put(edits, text, e.span, offset_text(d - by)),
        // A plain `*` read of a cell that is not moving: it is that row
        // still, and so is no longer the formula's own.
        Some(Pick::Here) if by != 0 && single => put(edits, text, e.span, offset_text(-by)),
        _ => {}
    };
    match range_ends(slot) {
        Some((lo, hi, ..)) => {
            let here = |e: &Expr| Pick::of(e) == Some(Pick::Here);
            if !here(lo) && !here(hi) {
                shift(lo, edits);
                shift(hi, edits);
            }
        }
        None => shift(slot, edits),
    }
}

/// Where cell (`r`, `c`) of `block` goes when it is put down turned about
/// with its first cell at `to`: its row is a column, and its column a row.
fn turn_at(block: &Block, to: (usize, usize), r: usize, c: usize) -> (i64, i64) {
    (
        (to.0 + c) as i64 - block.1.start as i64,
        (to.1 + r) as i64 - block.0.start as i64,
    )
}

/// What a formula cut or turned, and put down on a different cell, does with
/// a read of a cell outside its block (D221, D222).
#[derive(Clone, Copy)]
enum Outside {
    /// It goes on reading the same cell, counted again from the new place
    /// by this many rows and columns.
    Rebase((i64, i64)),
    /// It reads the same cell, as a reference to it: a row by number.
    Freeze,
}

/// A read of one cell fixed on the cell it read: its row as a number, and
/// its column by name where it counted from its own. A reference as the
/// paste of one writes it (D210), whichever cell it is put down in.
fn freeze_cell(
    edits: &mut Vec<Edit>,
    text: &str,
    (r, row, row_span): (usize, Pick, Span),
    (c, col, col_span): (usize, Option<Pick>, Span),
    cols: &[&str],
) {
    if !matches!(row, Pick::At(_)) {
        put(edits, text, row_span, r.to_string());
    }
    if let Some(pick) = col
        && !matches!(pick, Pick::At(_))
        && let Some(name) = cols.get(c)
    {
        put(edits, text, col_span, (*name).to_string());
    }
}

/// The source of a cell of `block` put down turned about, where `map` says:
/// what it reads in the block it still reads, at the cell's new place. A row
/// it reads by counting, or a column of its own row, is counted again from
/// there. What it reads of a range or a column is the place, as for a move.
fn turned_cell(
    cell: &str,
    from: (usize, usize),
    block: &Block,
    map: Whither,
    sheet: &str,
    nrows: usize,
    cols: &[&str],
) -> String {
    let Some(Ok(expr)) = cell.strip_prefix('=').map(|body| parse_expr(body, 0, 1)) else {
        return cell.to_string();
    };
    let (now_row, now_col) = map(from.0, from.1);
    let by = (now_row - from.0 as i64, now_col - from.1 as i64);
    let own = (usize::try_from(now_row).ok(), usize::try_from(now_col).ok());
    let inside = |r: usize, c: usize| block.0.contains(&r) && block.1.contains(&c);
    let (mut found, mut names) = (Vec::new(), Vec::new());
    sites(&expr, false, &mut found, &mut names);
    let mut edits = Vec::new();
    for site in found {
        if site.nested || site.sheet.is_some_and(|name| name != sheet) {
            continue;
        }
        let one = one_cell(&site, Some(from), nrows, cols);
        // What it reads outside the block it goes on reading, as a
        // reference to that cell: an offset means nothing once the cells
        // are turned about.
        if let Some((row, col)) = one
            && !inside(row.0, col.0)
        {
            freeze_cell(&mut edits, cell, row, col, cols);
            continue;
        }
        if let Some(((r, row, row_span), (c, col, col_span))) = one {
            let (to_row, to_col) = map(r, c);
            put(&mut edits, cell, row_span, row.write(to_row, own.0, nrows));
            match col {
                Some(pick) => put(
                    &mut edits,
                    cell,
                    col_span,
                    pick.write(to_col, own.1, cols.len()),
                ),
                None => {
                    if let Some(name) = usize::try_from(to_col).ok().and_then(|c| cols.get(c)) {
                        put(&mut edits, cell, col_span, name.to_string());
                    }
                }
            }
            continue;
        }
        if let Some(slot) = site.row {
            shift_slot(slot, by.0, cell, &mut edits);
        }
        if let ColPart::Slot(slot) = site.col {
            shift_slot(slot, by.1, cell, &mut edits);
        }
    }
    // A column named on its own is that column of the cell's own row: in
    // the block it is the cell it was, and outside it the row it was in.
    for (name, span) in names {
        let Some(c) = cols.iter().position(|c| *c == name) else {
            continue;
        };
        let (name, rows) = if inside(from.0, c) {
            let (to_row, to_col) = map(from.0, c);
            let Some(name) = usize::try_from(to_col).ok().and_then(|c| cols.get(c)) else {
                continue;
            };
            (*name, to_row - now_row)
        } else {
            put(&mut edits, cell, span, format!("[{name}; {}]", from.0));
            continue;
        };
        let new = match rows {
            0 => name.to_string(),
            rows => format!("[{name}; {}]", offset_text(rows)),
        };
        put(&mut edits, cell, span, new);
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = cell.to_string();
    for (s, e, new) in edits {
        out.replace_range(s..e, &new);
    }
    out
}

/// A formula copied from `sheet` and put down on a different sheet, with
/// what it read there made to say so, so that it reads what it read: an
/// index with no sheet name is into `sheet`, and a column of its own row,
/// named alone, is `sheet`'s column of that row (D214). `cols` are the
/// columns of `sheet`. Anything else is as it was.
pub fn qualified(cell: &str, sheet: &str, cols: &[String]) -> String {
    let Some(Ok(expr)) = cell.strip_prefix('=').map(|body| parse_expr(body, 0, 1)) else {
        return cell.to_string();
    };
    let (mut found, mut names) = (Vec::new(), Vec::new());
    sites(&expr, false, &mut found, &mut names);
    let mut edits: Vec<Edit> = Vec::new();
    for site in &found {
        if site.nested || site.sheet.is_some() {
            continue;
        }
        let start = site.at.start as usize;
        edits.push((start, start, sheet.to_string()));
    }
    for (name, span) in &names {
        if cols.iter().any(|c| c == name) {
            put(&mut edits, cell, *span, format!("{sheet}[{name}; *]"));
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = cell.to_string();
    for (s, e, new) in edits {
        out.replace_range(s..e, &new);
    }
    out
}

/// A block of cells copied from a sheet, as a formula in it needs to know
/// where it came from.
pub struct CopiedFrom {
    /// The sheet it was on.
    pub sheet: String,
    /// Every column of that sheet, in order.
    pub cols: Vec<String>,
    /// How many rows that sheet has.
    pub nrows: usize,
    /// The rows and the columns the block covered.
    pub rows: std::ops::Range<usize>,
    pub across: std::ops::Range<usize>,
}

/// A formula of a block copied from `src` and put down at `to` on a sheet
/// whose columns are `target`, from `from` where it was: on the same sheet
/// or on a different one. A relative read stays relative, and a fixed one is
/// left as it is (D219); the sheet pasted on is the one it reads (D220). A
/// column name read of the block's own cells is the column it landed in
/// (D226), where the row is the formula's own or counted from it.
pub fn copied_cell(
    cell: &str,
    from: (usize, usize),
    src: &CopiedFrom,
    to: (usize, usize),
    target: &[String],
) -> String {
    let Some(Ok(expr)) = cell.strip_prefix('=').map(|body| parse_expr(body, 0, 1)) else {
        return cell.to_string();
    };
    let cols: Vec<&str> = src.cols.iter().map(String::as_str).collect();
    let by = to.1 as i64 - from.1 as i64;
    let inside = |r: usize, c: usize| src.rows.contains(&r) && src.across.contains(&c);
    let landed = |c: usize| {
        usize::try_from(c as i64 + by)
            .ok()
            .and_then(|c| target.get(c))
            .cloned()
    };
    let (mut found, mut names) = (Vec::new(), Vec::new());
    sites(&expr, false, &mut found, &mut names);
    let mut edits: Vec<Edit> = Vec::new();
    for site in &found {
        if site.nested || site.sheet.is_some() {
            continue;
        }
        if let Some(((r, row, _), (c, None, col_span))) =
            one_cell(site, Some(from), src.nrows, &cols)
            && inside(r, c)
            && matches!(row, Pick::Here | Pick::Off(_))
            && let Some(name) = landed(c)
        {
            put(&mut edits, cell, col_span, name);
        }
    }
    for (name, span) in &names {
        if let Some(c) = cols.iter().position(|c| c == name)
            && inside(from.0, c)
            && let Some(name) = landed(c)
        {
            put(&mut edits, cell, *span, name);
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = cell.to_string();
    for (s, e, new) in edits {
        out.replace_range(s..e, &new);
    }
    out
}

/// A formula of a block copied from another sheet, put down at `to` on a
/// sheet whose columns are `target`, from `from` where it was. What it
/// read inside the block it still reads, at the copy: the cell it stood
/// for, in the sheet it is on now. What it read outside the block it still
/// reads where it was, on the sheet it came from, which is made to say so.
/// A range or a column reads the place, and so counts as outside (D214).
pub fn carried(
    cell: &str,
    from: (usize, usize),
    src: &CopiedFrom,
    to: (usize, usize),
    target: &[String],
    target_nrows: usize,
) -> String {
    let by = (to.0 as i64 - from.0 as i64, to.1 as i64 - from.1 as i64);
    let map = |r: usize, c: usize| (r as i64 + by.0, c as i64 + by.1);
    carried_by(
        cell,
        from,
        src,
        to,
        target,
        target_nrows,
        &map,
        Outside::Rebase(by),
    )
}

/// As `carried`, for a block put down turned about with its first cell at
/// `origin`: the cell at `from` is put down at `to`, and what it read
/// inside the block it reads where that went.
pub fn carried_turned(
    cell: &str,
    from: (usize, usize),
    src: &CopiedFrom,
    origin: (usize, usize),
    to: (usize, usize),
    target: &[String],
    target_nrows: usize,
) -> String {
    let block: Block = (src.rows.clone(), src.across.clone());
    let map = |r: usize, c: usize| turn_at(&block, origin, r, c);
    carried_by(
        cell,
        from,
        src,
        to,
        target,
        target_nrows,
        &map,
        Outside::Freeze,
    )
}

/// `carried`, with `map` saying where each cell of the block went, and
/// `outside` what becomes of a read of a cell outside it.
#[allow(clippy::too_many_arguments)]
fn carried_by(
    cell: &str,
    from: (usize, usize),
    src: &CopiedFrom,
    to: (usize, usize),
    target: &[String],
    target_nrows: usize,
    map: Whither,
    outside: Outside,
) -> String {
    let Some(Ok(expr)) = cell.strip_prefix('=').map(|body| parse_expr(body, 0, 1)) else {
        return cell.to_string();
    };
    let cols: Vec<&str> = src.cols.iter().map(String::as_str).collect();
    let inside = |r: usize, c: usize| src.rows.contains(&r) && src.across.contains(&c);
    let (mut found, mut names) = (Vec::new(), Vec::new());
    sites(&expr, false, &mut found, &mut names);
    let mut edits: Vec<Edit> = Vec::new();
    for site in &found {
        // One that names its sheet says what it reads, and one inside the
        // slot of another is read as that index reads it.
        if site.nested || site.sheet.is_some() {
            continue;
        }
        let one = one_cell(site, Some(from), src.nrows, &cols);
        if let Some(((r, row, row_span), (c, col, col_span))) = one
            && inside(r, c)
        {
            let (tr, tc) = map(r, c);
            let column = match col {
                Some(pick) => Some(pick.write(tc, Some(to.1), target.len())),
                None => usize::try_from(tc)
                    .ok()
                    .and_then(|c| target.get(c))
                    .cloned(),
            };
            if let Some(column) = column {
                put(
                    &mut edits,
                    cell,
                    row_span,
                    row.write(tr, Some(to.0), target_nrows),
                );
                put(&mut edits, cell, col_span, column);
                continue;
            }
        }
        match outside {
            Outside::Freeze => {
                if let Some((row, col)) = one {
                    freeze_cell(&mut edits, cell, row, col, &cols);
                }
            }
            Outside::Rebase(by) => {
                if let Some(slot) = site.row {
                    shift_slot(slot, by.0, cell, &mut edits);
                }
                if let ColPart::Slot(slot) = site.col {
                    shift_slot(slot, by.1, cell, &mut edits);
                }
            }
        }
        let start = site.at.start as usize;
        edits.push((start, start, src.sheet.clone()));
    }
    // A column named on its own is that column of the formula's own row: in
    // the block it is the cell it was, now in the column it landed in, and
    // outside it the row it was on, in the sheet it was on.
    for (name, span) in &names {
        let Some(c) = cols.iter().position(|c| c == name) else {
            continue;
        };
        let (land_row, land_col) = map(from.0, c);
        let landed = usize::try_from(land_col)
            .ok()
            .and_then(|c| target.get(c))
            .filter(|_| inside(from.0, c));
        let new = match landed {
            Some(name) => match land_row - to.0 as i64 {
                0 => name.clone(),
                rows => format!("[{name}; {}]", offset_text(rows)),
            },
            None if matches!(outside, Outside::Freeze) => {
                format!("{}[{name}; {}]", src.sheet, from.0)
            }
            None => format!(
                "{}[{name}; {}]",
                src.sheet,
                offset_text(from.0 as i64 - to.0 as i64)
            ),
        };
        put(&mut edits, cell, *span, new);
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = cell.to_string();
    for (s, e, new) in edits {
        out.replace_range(s..e, &new);
    }
    out
}

/// The source of a cell of `block`, cut from `from` in a sheet and put down
/// `by` rows and columns away. What its formula reads by an offset it still
/// reads: a move sideways counts the columns again, and a move up or down
/// the rows. A cell that was cut along with it is as far away as it was.
fn moved_cell(
    cell: &str,
    from: (usize, usize),
    block: &Block,
    by: (i64, i64),
    sheet: &str,
    nrows: usize,
    cols: &[&str],
) -> String {
    let Some(Ok(expr)) = cell.strip_prefix('=').map(|body| parse_expr(body, 0, 1)) else {
        return cell.to_string();
    };
    let (mut found, mut names) = (Vec::new(), Vec::new());
    sites(&expr, false, &mut found, &mut names);
    let mut edits = Vec::new();
    // A column named on its own is that column of the cell's own row: cut
    // with the block it is the cell it was, in the column it landed in, and
    // outside it the row it was in.
    for (name, span) in names {
        let Some(c) = cols.iter().position(|c| *c == name) else {
            continue;
        };
        if block.0.contains(&from.0) && block.1.contains(&c) {
            if let Some(new) = usize::try_from(c as i64 + by.1)
                .ok()
                .and_then(|c| cols.get(c))
            {
                put(&mut edits, cell, span, new.to_string());
            }
        } else if by.0 != 0 {
            put(
                &mut edits,
                cell,
                span,
                format!("[{name}; {}]", offset_text(-by.0)),
            );
        }
    }
    for site in found {
        if site.nested || site.sheet.is_some_and(|name| name != sheet) {
            continue;
        }
        let one = one_cell(&site, Some(from), nrows, cols);
        if let Some(((r, row, row_span), (c, col, col_span))) = one
            && block.0.contains(&r)
            && block.1.contains(&c)
        {
            // Cut together: an offset is right as it is, and a number or a
            // name follows the cell.
            if let Pick::At(_) = row {
                put(
                    &mut edits,
                    cell,
                    row_span,
                    row.write(r as i64 + by.0, None, nrows),
                );
            }
            let to = c as i64 + by.1;
            match col {
                Some(pick @ Pick::At(_)) => {
                    put(&mut edits, cell, col_span, pick.write(to, None, cols.len()));
                }
                None => {
                    if let Some(name) = usize::try_from(to).ok().and_then(|c| cols.get(c)) {
                        put(&mut edits, cell, col_span, name.to_string());
                    }
                }
                _ => {}
            }
            continue;
        }
        if let Some(slot) = site.row {
            shift_slot(slot, by.0, cell, &mut edits);
        }
        if let ColPart::Slot(slot) = site.col {
            shift_slot(slot, by.1, cell, &mut edits);
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = cell.to_string();
    for (s, e, new) in edits {
        out.replace_range(s..e, &new);
    }
    out
}

/// Make arbitrary input safe to store as one cell: a single line that does
/// not split into several cells.
fn clean_cell(input: &str) -> String {
    // A newline is kept: a cell may hold one, written as the `\n` escape the
    // lexer already reads. Every other control character becomes a space,
    // there being nothing in the file to write it as.
    let text: String = input
        .chars()
        .map(|c| match c {
            '\n' => '\n',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let text = text.trim();
    if text.is_empty() || (!text.contains('\n') && split_cells(text, 0, 0).len() == 1) {
        return text.to_string();
    }
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

/// A diagnostic as one line, its help after it.
fn said(d: &omasheet_omx::Diagnostic) -> String {
    match &d.help {
        Some(help) => format!("{} \u{2014} {help}", d.message),
        None => d.message.clone(),
    }
}

/// A name with any `_001` it was copied with taken off.
fn copy_base(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((base, n))
            if n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()) && !base.is_empty() =>
        {
            base
        }
        _ => name,
    }
}

/// The schema lines that name the file's own columns, `id : Integer`, each
/// `from` the file's name where that is not the identifier. `None` if a
/// column has no type or no usable name, or two take the same one.
/// A column's type as an import first declares it: an `Integer`, a `Decimal`
/// or a `Float` is shown in `general`, which can be cleared afterwards. Any
/// other type, and one that already says a format, is as it is.
pub fn general_type(ty: &str) -> String {
    match ty {
        "Integer" | "Decimal" | "Float" => format!("{ty}[general]"),
        _ => ty.to_string(),
    }
}

fn schema_lines(columns: &[ColumnSnap], naming: &dyn Fn(&str) -> String) -> Option<String> {
    let mut lines = String::new();
    let mut seen = std::collections::HashSet::new();
    for c in columns.iter().filter(|c| c.formula.is_none()) {
        let id = naming(&c.name);
        if c.ty.is_empty() || id.is_empty() || !seen.insert(id.clone()) {
            return None;
        }
        lines.push_str(&format!("{id} : {}", general_type(&c.ty)));
        if id != c.name {
            if c.name.contains('\'') {
                return None;
            }
            lines.push_str(&format!(" from '{}'", c.name));
        }
        lines.push('\n');
    }
    Some(lines)
}

/// A column's name as an identifier, as an import would name it: itself if
/// it is one, and otherwise its letters and digits with a capital after each
/// gap, which a `from` then ties to the file's name.
fn plain_identifier(raw: &str) -> String {
    if ident_len(raw) == raw.len() {
        return raw.to_string();
    }
    let mut id = String::new();
    let mut gap = false;
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            id.push(if gap && !id.is_empty() {
                c.to_ascii_uppercase()
            } else {
                c
            });
            gap = false;
        } else {
            gap = true;
        }
    }
    if id.starts_with(|c: char| c.is_ascii_digit()) {
        id.insert(0, '_');
    }
    id
}

/// Whether `value` can be written as plot control `key`: one line, and for
/// `type` a kind.
fn plot_control_ok(key: &str, value: &str) -> Result<(), String> {
    if !PLOT_KEYS.split(", ").any(|k| k == key) {
        return Err(format!("`{key}` is not a control of a plot"));
    }
    if value.is_empty() || value.contains('\n') {
        return Err(format!("`{key}` is one line"));
    }
    if omasheet_omx::file::PLOT_FLAGS.contains(&key) && value != "true" && value != "false" {
        return Err(format!("`{key}` is `true` or `false`"));
    }
    if key == "shade" && !["true", "false", "none"].contains(&value) {
        return Err("`shade` is `true`, `false` or `none`".to_string());
    }
    if key == "palette" && !omasheet_omx::file::PLOT_PALETTES.contains(&value) {
        return Err(format!(
            "`palette` is {}",
            omasheet_omx::file::PLOT_PALETTES.join(", ")
        ));
    }
    if key == "fit" && omasheet_omx::file::fit_kind(value).is_none() {
        return Err(format!("`fit` is {}", omasheet_omx::file::PLOT_FITS));
    }
    if omasheet_omx::file::PLOT_AXIS_FLAGS.contains(&key)
        && omasheet_omx::file::axis_flag(value).is_none()
    {
        return Err(format!("`{key}` is `x`, `y`, `both` or `false`"));
    }
    if key == "type" && !PLOT_KINDS.split(", ").any(|k| k == value) {
        return Err(format!(
            "`{value}` is not a kind of plot: the types are {PLOT_KINDS}"
        ));
    }
    Ok(())
}

fn valid_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || ident_len(name) != name.len() {
        return Err(format!(
            "`{name}` is not a valid name: use letters, digits and `_`, starting with a letter"
        ));
    }
    Ok(name)
}

/// Why a sheet with blocks is not sorted.
pub const BLOCKS_NO_SORT: &str =
    "a sheet with blocks, rows or columns under a heading, is not sorted or filtered";

/// The most problems a snapshot lists; a formula failing in every row of a
/// table of millions would otherwise list them all.
const MOST_PROBLEMS: usize = 200;

/// A leftmost cell written with its row's style: not an empty cell, or a
/// formula, which have no text to put markers round.
fn rewrap(cell: &str, style: CellStyle) -> String {
    if style.is_plain() || cell.is_empty() || cell == FORMULA_CELL || cell.starts_with('=') {
        cell.to_string()
    } else {
        style.wrap(cell)
    }
}

/// The header and rows of a sheet as text, plus where each row came from.
struct Grid {
    header: Vec<String>,
    /// Which columns of the header row are formula columns: their cells
    /// are `*`.
    formula: Vec<bool>,
    /// Each column's style: its alignment, and the markers of its header
    /// cell. A row's markers are kept in its leftmost cell's text, so that
    /// they go where the row goes.
    col_style: Vec<CellStyle>,
    /// `(original row index, cells)`; `None` for a new row.
    rows: Vec<(Option<usize>, Vec<String>)>,
}

impl Grid {
    fn of(t: &SheetDecl) -> Grid {
        let formula = |name: &String| t.computed.iter().any(|c| &c.name == name);
        Grid {
            header: t.header.iter().map(|(name, _)| name.clone()).collect(),
            formula: t.header.iter().map(|(name, _)| formula(name)).collect(),
            col_style: t.col_styles.clone(),
            rows: t
                .rows
                .iter()
                .enumerate()
                .map(|(i, row)| {
                    let mut cells: Vec<String> = row.iter().map(|c| c.text.clone()).collect();
                    if let (Some(first), Some(style)) = (cells.first_mut(), t.row_styles.get(i)) {
                        *first = rewrap(first, *style);
                    }
                    (Some(i), cells)
                })
                .collect(),
        }
    }

    fn blank_row(&self) -> Vec<String> {
        let blank = |formula: &bool| if *formula { FORMULA_CELL } else { "" };
        self.formula.iter().map(|f| blank(f).to_string()).collect()
    }

    /// Rewrite the sheet's lines in `text` as a Markdown table, aligned,
    /// touching nothing else: each line between outer pipes, `| a | b |`,
    /// and a `| --- |` line under the header row.
    fn write(&self, t: &SheetDecl, text: &str) -> String {
        // A sheet with no header row has no table in the text: there is
        // nothing to line up, and no line to write it over.
        if t.header.is_empty() {
            return text.to_string();
        }
        let n = self.header.len();
        let heads: Vec<String> = self
            .header
            .iter()
            .enumerate()
            .map(|(k, h)| self.col_style.get(k).copied().unwrap_or_default().wrap(h))
            .collect();
        // At least as wide as the `---` that Markdown asks for.
        let mut widths: Vec<usize> = heads.iter().map(|h| h.chars().count().max(3)).collect();
        for (_, row) in &self.rows {
            for (k, cell) in row.iter().enumerate().take(n) {
                widths[k] = widths[k].max(cell.chars().count());
            }
        }
        // A set width as wide as the cells would read as fitting them, so
        // its rule is written touching its pipes, `|------|`.
        let tight: Vec<bool> = widths
            .iter()
            .enumerate()
            .map(|(k, w)| {
                self.col_style
                    .get(k)
                    .is_some_and(|s| s.width >= 4 && s.width as usize == *w)
            })
            .collect();
        // A set width pads the cells out to it; a narrower one leaves the
        // rule shorter than they are.
        for (k, w) in widths.iter_mut().enumerate() {
            *w = (*w).max(self.col_style.get(k).map_or(0, |s| s.width as usize));
        }
        let line = |cells: &[String]| {
            let padded: Vec<String> = cells
                .iter()
                .enumerate()
                .map(|(k, c)| format!("{c:<width$}", width = widths[k]))
                .collect();
            format!("| {} |", padded.join(" | "))
        };
        let mut rule = String::from("|");
        for (k, w) in widths.iter().enumerate() {
            let mut style = self.col_style.get(k).copied().unwrap_or_default();
            if tight[k] {
                style.width = (*w + 2) as u16;
                rule.push_str(&style.rule(0));
            } else {
                rule.push(' ');
                rule.push_str(&format!("{:<width$}", style.rule(*w), width = *w));
                rule.push(' ');
            }
            rule.push('|');
        }

        // (start, end, replacement), applied from the end of the text back.
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        let range = |s: Span| (s.start as usize, s.end as usize);
        let (hs, he) = range(t.header_line);
        edits.push((hs, he, line(&heads)));
        let mut anchor = he;
        if let Some(sep) = t.separator_line {
            let (s, e) = range(sep);
            edits.push((s, e, rule));
            anchor = e;
        } else {
            edits.push((he, he, format!("\n{rule}")));
        }
        // A line written `| * | * | xx 12` stands for twelve rows, each
        // with the line's span: the lines are the distinct spans, in order.
        let mut lines: Vec<Span> = Vec::new();
        let mut line_of: Vec<usize> = Vec::with_capacity(t.row_lines.len());
        for span in &t.row_lines {
            if lines.last() != Some(span) {
                lines.push(*span);
            }
            line_of.push(lines.len() - 1);
        }
        // The rows to write, each a line: a run of rows alike is one line
        // with its count, where every cell is `*` or the rows came from one
        // `xx` line, so a cell changed in it splits it rather than writing
        // it out row by row. Each line of the text is written over once.
        let mut groups: Vec<(Option<usize>, &Vec<String>, usize)> = Vec::new();
        let mut used = vec![false; lines.len()];
        for (origin, cells) in &self.rows {
            let line = origin.and_then(|o| line_of.get(o).copied());
            let starry = !cells.is_empty() && cells.iter().all(|c| c == FORMULA_CELL);
            if let Some(last) = groups.last_mut()
                && last.1 == cells
                && (starry || (line.is_some() && last.0 == line))
            {
                last.2 += 1;
                continue;
            }
            let line = line.filter(|&l| !std::mem::replace(&mut used[l], true));
            groups.push((line, cells, 1));
        }
        let kept = used;
        let row_line = |cells: &[String], times: usize| {
            if times > 1 {
                format!("{} xx {times}", line(cells))
            } else {
                line(cells)
            }
        };
        for (i, span) in lines.iter().enumerate() {
            if !kept[i] {
                // Remove the line and its line ending.
                let (s, e) = range(*span);
                let end = if text[e..].starts_with("\r\n") {
                    e + 2
                } else if text[e..].starts_with('\n') {
                    e + 1
                } else {
                    e
                };
                edits.push((s, end, String::new()));
            }
        }
        // New rows go after the line of the row they follow.
        let mut pending = String::new();
        for (origin, cells, times) in &groups {
            match origin {
                Some(i) => {
                    if !pending.is_empty() {
                        edits.push((anchor, anchor, std::mem::take(&mut pending)));
                    }
                    let (s, e) = range(lines[*i]);
                    edits.push((s, e, row_line(cells, *times)));
                    anchor = e;
                }
                None => {
                    pending.push('\n');
                    pending.push_str(&row_line(cells, *times));
                }
            }
        }
        if !pending.is_empty() {
            edits.push((anchor, anchor, pending));
        }
        // Written once, front to back: replacing in the text edit by edit
        // would move the rest of it each time a line changed length. The
        // edits do not overlap, and those at one place go in the order made.
        let mut order: Vec<usize> = (0..edits.len()).collect();
        order.sort_by_key(|&k| (edits[k].0, k));
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for k in order {
            let (s, e, ref replacement) = edits[k];
            out.push_str(&text[at..s]);
            out.push_str(replacement);
            at = e;
        }
        out.push_str(&text[at..]);
        out
    }
}

/// `text` with the lines of every sheet aligned, as an edit in the grid
/// leaves them: each column as wide as its widest cell, the `|` of every
/// line in step. Text that does not parse is left as it is, and so is a
/// sheet with a row longer than its header row.
fn aligned(text: &str) -> String {
    let mut diags = Vec::new();
    let ast = parse_file(text, 0, &mut diags);
    if !diags.is_empty() {
        return text.to_string();
    }
    let mut sheets: Vec<&SheetDecl> = ast.sheets.iter().collect();
    // From the last back, so the lines of those before stay where they were.
    sheets.sort_by_key(|t| std::cmp::Reverse(t.header_line.start));
    let mut out = text.to_string();
    for t in sheets {
        if t.rows.iter().all(|row| row.len() <= t.header.len()) {
            out = Grid::of(t).write(t, &out);
        }
    }
    out
}

/// Cells to be rewritten after a column of quantities is declared or its
/// unit changes.
struct UnitOffer {
    /// The text it was worked out for: it lapses once that changes.
    text: String,
    sheet: usize,
    cells: Vec<(usize, usize, String)>,
    question: String,
}

/// `text` with the format of type line `l` set to `format`, or taken off.
fn reformatted(text: &str, l: &SchemaLine, format: Option<&Format>) -> String {
    let end = l.span.end as usize;
    let colon = end + text[end..].find(':').unwrap_or(0);
    let rest = &text[colon + 1..];
    let ty_at = colon + 1 + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
    let ty_end = ty_at + ident_len(&text[ty_at..]);
    let mut out = text.to_string();
    let old_end = match text[ty_end..].starts_with('[') {
        true => closing(&text[ty_end + 1..]).map_or(ty_end, |k| ty_end + k + 2),
        false => ty_end,
    };
    let new = format.map(|f| format!("[{f}]")).unwrap_or_default();
    out.replace_range(ty_end..old_end, &new);
    out
}

/// Where the type written at `at` ends: its name
/// and the brackets of a format, `Decimal[.4f]`.
fn type_run_end(text: &str, at: usize) -> usize {
    let mut end = at + ident_len(&text[at..]);
    if text[end..].starts_with('[')
        && let Some(close) = closing(&text[end + 1..])
    {
        end += close + 2;
    }
    end
}

/// A type as a type line writes it, with its format: `Decimal[.2f]`,
/// `Mass[g]` for a quantity.
fn type_text(ty: S, format: Option<&Format>) -> String {
    match format {
        Some(f) => format!("{ty}[{f}]"),
        None => ty.to_string(),
    }
}

/// What an undeclared column says to any format but `general`.
const ONLY_GENERAL: &str = "an undeclared column takes only general";

/// `text` with the line `name : [general]` written for an undeclared column,
/// where `format` is `general`, or taken away, where it is none.
fn general_set(text: &str, decl: &SheetDecl, name: &str, general: bool) -> String {
    let found = decl.general.iter().find(|g| g.0 == name);
    match (found, general) {
        (Some((_, span)), false) => {
            let at = span.start as usize;
            let start = text[..at].rfind('\n').map_or(0, |k| k + 1);
            let end = text[at..].find('\n').map_or(text.len(), |k| at + k + 1);
            let mut out = text.to_string();
            out.replace_range(start..end, "");
            // The last of the type lines takes its blank line with it.
            if out[start..].starts_with('\n') && out[..start].ends_with("\n\n") {
                out.remove(start);
            }
            out
        }
        (None, true) => {
            // Written where a type line would go, and its type then replaced.
            let typed = retyped(text, decl, name, Some(S::String));
            let ast = parse_file(&typed, 0, &mut Vec::new());
            let line = ast
                .sheets
                .iter()
                .find(|d| d.name == decl.name)
                .and_then(|d| d.schema.iter().find(|l| l.name == name));
            let Some(l) = line else {
                return text.to_string();
            };
            let end = l.span.end as usize;
            let Some(at) = typed[end..].find("String").map(|k| end + k) else {
                return text.to_string();
            };
            let mut out = typed.clone();
            out.replace_range(at..at + "String".len(), "[general]");
            out
        }
        _ => text.to_string(),
    }
}

/// Whether a column of type `ty` is offered `general`, which rounds numbers:
/// `Any` or a numeric type, quantities and durations included.
fn takes_general(ty: S) -> bool {
    ty.is_numeric() || ty.is_quantity() || ty == S::Duration
}

/// [`read_column_format`], except that an undeclared column takes `general`
/// whatever its cells are, text included: it is written as the format alone.
fn read_column_format_of(
    declared: bool,
    name: &str,
    ty: S,
    format: Option<&str>,
) -> Result<Option<Format>, String> {
    if !declared && format.is_some_and(omasheet_omx::colfmt::is_general) {
        return Ok(Some(Format::General));
    }
    read_column_format(name, ty, format)
}

/// `format` read for a column of type `ty`: `None` for no format; an error
/// says what the type takes where it does not read.
fn read_column_format(name: &str, ty: S, format: Option<&str>) -> Result<Option<Format>, String> {
    if format.is_some_and(omasheet_omx::colfmt::is_general) {
        return if takes_general(ty) {
            Ok(Some(Format::General))
        } else {
            Err(format!("{ty} does not take general"))
        };
    }
    // No format is no fault, whatever the type.
    let Some(text) = format else {
        return Ok(None);
    };
    let Some(takes) = Format::conversions_of(ty) else {
        return Err(if takes_general(ty) {
            format!("{name} takes only general")
        } else {
            format!("{name} takes no format")
        });
    };
    match Format::parse(text, ty) {
        Ok(f) if f.takes(ty) => Ok(Some(f)),
        // Why, in a few words.
        Err(e) => Err(e.message),
        Ok(_) => {
            let takes = takes.replace('`', "");
            Err(format!("{ty} takes {takes}"))
        }
    }
}

/// A type as the picker names it: `Decimal`, or `Mass[g]`, a quantity with
/// the unit its column holds. The unit the type holds anyway is no format
/// (`Mass[kg]` is `Mass`), and the second of the pair is `Some(None)` for
/// it, so that a unit set before goes. `Err` says what is wrong.
pub fn type_spec(spec: &str) -> Result<(S, Option<Option<Format>>), String> {
    let (name, unit) = match spec.split_once('[') {
        Some((name, rest)) => match rest.strip_suffix(']') {
            Some(unit) => (name, Some(unit)),
            None => return Err(format!("`{spec}` has no closing `]`")),
        },
        None => (spec, None),
    };
    let ty = S::from_name(name.trim()).ok_or_else(|| format!("`{name}` is not a type"))?;
    let Some(unit) = unit else {
        return Ok((ty, None));
    };
    let format = Format::parse(unit, ty).map_err(|e| e.message)?;
    if !format.takes(ty) {
        return Err(format!("{ty} takes no unit"));
    }
    // The type's own unit is written as the type alone.
    if let (S::Quantity(id), Format::Quantity(q)) = (ty, &format)
        && q.number.is_none()
        && omasheet_omx::units::preferred(id).as_ref() == q.unit.as_ref()
    {
        return Ok((ty, Some(None)));
    }
    Ok((ty, Some(Some(format))))
}

/// The column type that holds quantities in `unit`, written as the picker
/// writes one: the kind of quantity the unit is of, `Mass[g]`, or `Quantity`
/// with the unit where no kind is named for its dimension. Where several
/// kinds share the dimension, the one that holds the unit anyway
/// (`J` is `Energy`, `N.m` is `Torque`), else the inferred one.
pub fn unit_spec(unit: &str) -> Result<String, String> {
    let reg = siquant::Registry::builtin();
    let u = siquant::Unit::parse(unit.trim(), siquant::Scope::Live)
        .map_err(|e| format!("`{}` is not a unit: {e}", unit.trim()))?;
    let kinds = reg.quantity_types_for(u.dims());
    let kind = kinds
        .iter()
        .find(|k| k.preferred_unit().as_ref() == Some(&u))
        .cloned()
        .or_else(|| reg.infer_type(u.dims()));
    Ok(match kind {
        Some(k) => format!("{}[{u}]", k.name()),
        None => format!("Quantity[{u}]"),
    })
}

/// What is wrong with `spec` as a type, or `""`.
pub fn type_spec_problem(spec: &str) -> String {
    type_spec(spec).err().unwrap_or_default()
}

/// `text` with the type line of column `name` of a sheet set to `ty`, or
/// taken out. Type lines whose colons are in line stay so.
fn retyped(text: &str, decl: &SheetDecl, name: &str, ty: Option<S>) -> String {
    let line_start = |at: usize| text[..at].rfind('\n').map_or(0, |k| k + 1);
    // Where the colon of a type line is, and its type.
    let parts = |l: &SchemaLine| {
        let end = l.span.end as usize;
        let colon = end + text[end..].find(':').unwrap_or(0);
        let rest = &text[colon + 1..];
        let ty_at = colon + 1 + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
        let end = ty_at + ident_len(&text[ty_at..]);
        (colon, ty_at, end)
    };
    let existing = decl.schema.iter().find(|l| l.name == name);
    let mut out = text.to_string();

    // A `[general]` line takes the type before its format.
    if existing.is_none()
        && let Some(ty) = ty
        && let Some((_, span)) = decl.general.iter().find(|g| g.0 == name)
        && let Some(at) = text[span.end as usize..]
            .find('[')
            .map(|k| span.end as usize + k)
        && let Some(close) = closing(&text[at + 1..])
    {
        out.replace_range(at..at + close + 2, &type_text(ty, Some(&Format::General)));
        return out;
    }

    let Some(ty) = ty else {
        let Some(l) = existing else { return out };
        let start = line_start(l.span.start as usize);
        let end = text[start..]
            .find('\n')
            .map_or(text.len(), |k| start + k + 1);
        out.replace_range(start..end, "");
        // The last of them takes its blank line with it.
        let alone = decl.schema.len() == 1;
        if alone && out[start..].starts_with('\n') && out[..start].ends_with("\n\n") {
            out.remove(start);
        }
        return out;
    };
    if let Some(l) = existing {
        let (_, ty_at, mut ty_end) = parts(l);
        // A decimal's places share the brackets with its format, so a type
        // line that has or gets a decimal is written whole.
        if &text[ty_at..ty_at + ident_len(&text[ty_at..])] == "Decimal" || matches!(ty, S::Decimal)
        {
            let kept = l.format.as_ref().filter(|f| f.takes(ty));
            out.replace_range(ty_at..type_run_end(text, ty_at), &type_text(ty, kept));
            return out;
        }
        // A format the new type does not take goes with the old type.
        if l.format.as_ref().is_some_and(|f| !f.takes(ty))
            && text[ty_end..].starts_with('[')
            && let Some(close) = closing(&text[ty_end + 1..])
        {
            ty_end += close + 2;
        }
        out.replace_range(ty_at..ty_end, &ty.to_string());
        return out;
    }

    // How far each colon is from the start of its name.
    let offsets: Vec<usize> = decl
        .schema
        .iter()
        .map(|l| parts(l).0 - l.span.start as usize)
        .collect();
    let in_line = offsets.windows(2).all(|w| w[0] == w[1]);
    let mut offset = name.len() + 1;
    let mut edits: Vec<(usize, String)> = Vec::new();
    if in_line && let Some(&theirs) = offsets.first() {
        // A longer name moves the others out to it.
        for l in decl.schema.iter().filter(|_| offset > theirs) {
            edits.push((l.span.end as usize, " ".repeat(offset - theirs)));
        }
        offset = offset.max(theirs);
    }
    let line = format!(
        "{name:<width$} : {}\n",
        type_text(ty, None),
        width = offset - 1
    );
    // In the order of the header row; with no type lines yet, above it. A
    // `[general]` line is one of them, so that no blank line comes between.
    let place = |n: &str| decl.header.iter().position(|h| h.0 == n);
    let here = place(name).unwrap_or(usize::MAX);
    let mut lines: Vec<(&str, usize, usize)> = decl
        .schema
        .iter()
        .map(|l| (l.name.as_str(), l.span.start as usize, l.span.end as usize))
        .chain(
            decl.general
                .iter()
                .map(|(n, s)| (n.as_str(), s.start as usize, s.end as usize)),
        )
        .collect();
    lines.sort_by_key(|l| l.1);
    let next = lines
        .iter()
        .find(|l| place(l.0).unwrap_or(usize::MAX) > here);
    match (next, lines.last()) {
        (Some(l), _) => edits.push((line_start(l.1), line)),
        (None, Some(&(_, _, end))) => match text[end..].find('\n') {
            Some(k) => edits.push((end + k + 1, line)),
            None => edits.push((text.len(), format!("\n{}", line.trim_end()))),
        },
        (None, None) => edits.push((
            line_start(decl.header_line.start as usize),
            format!("{line}\n"),
        )),
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    for (at, insert) in edits {
        out.insert_str(at, &insert);
    }
    out
}

/// A filter worked out as far as the document has to: what is left is
/// Polars' to run, which a worker can, as none of it is the document's.
/// See [`Document::filter_job`].
pub struct FilterJob {
    rows: usize,
    /// The columns' masks answered here, a row at a time.
    masks: Vec<Vec<bool>>,
    /// The columns' filters lowered to Polars, each with its frame.
    plans: Vec<(polars::prelude::DataFrame, polars::prelude::Expr)>,
    /// The grid's order of the rows, where it has been sorted.
    order: Option<Arc<Vec<usize>>>,
}

impl FilterJob {
    /// How many rows the sheet has: what the work is over.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The rows shown, in the grid's order, or `None` where Polars fails on
    /// a filter, which [`Document::shown_rows`] then answers on its own.
    pub fn run(self) -> Option<Vec<usize>> {
        let n = self.rows;
        let mut keep = vec![true; n];
        let mut and = |mask: Vec<bool>| {
            for (k, m) in keep.iter_mut().zip(mask) {
                *k &= m;
            }
        };
        for mask in self.masks {
            and(mask);
        }
        for (frame, expr) in self.plans {
            and(crate::eval::run_filter_plan(frame, expr)?);
        }
        let order = self.order.as_deref();
        Some(
            (0..n)
                .filter(|&p| keep[order.map_or(p, |o| o[p])])
                .collect(),
        )
    }
}

/// A table's sort worked out as far as the document has to: the column in
/// the order shown, for a worker to put in order. See
/// [`Document::sort_job`] and [`Document::finish_sort`].
pub struct SortJob {
    sheet: usize,
    col: usize,
    desc: bool,
    shown: polars::prelude::Series,
    /// The grid's order when the job was made: the sort is of that, and is
    /// not applied over another.
    before: Option<Arc<Vec<usize>>>,
}

impl SortJob {
    /// The places of the rows as shown, in the order of the column: a
    /// stable `arg_sort`, as [`Document::sort_rows`] takes it.
    pub fn run(&self) -> Vec<usize> {
        self.shown
            .arg_sort(polars::prelude::SortOptions {
                descending: self.desc,
                nulls_last: self.desc,
                maintain_order: true,
                multithreaded: true,
                limit: None,
            })
            .into_no_null_iter()
            .map(|i| i as usize)
            .collect()
    }
}

/// How a column of a [`SummaryJob`] is added up.
enum Kind {
    Whole,
    Float,
    /// Counted, with no numbers.
    Counted,
}

/// A selection's summary worked out as far as the document has to: its
/// columns as Polars holds them, for a worker to add up. See
/// [`Document::summary_job`].
pub struct SummaryJob {
    rows: std::ops::Range<usize>,
    order: Option<Arc<Vec<usize>>>,
    columns: Vec<(polars::prelude::Column, Kind)>,
}

/// What a [`SummaryJob`] added up: how many values, how many of them
/// numbers, and their sum.
pub struct Added {
    count: usize,
    numbers: usize,
    sum: Sum,
}

enum Sum {
    Whole(i128),
    Float(f64),
}

impl Added {
    /// The sum as a value, or `None` past what a whole number holds.
    fn sum(&self) -> Option<Value> {
        Some(match self.sum {
            Sum::Whole(w) => Value::int(i64::try_from(w).ok()?),
            Sum::Float(f) => Value::Float(f),
        })
    }
}

impl SummaryJob {
    /// How many rows it covers: what the work is over.
    pub fn rows(&self) -> usize {
        self.rows.len()
    }

    /// Add it up. `None` where Polars will not give a column as expected.
    pub fn run(self) -> Option<Added> {
        use polars::prelude::{DataType, IdxCa, StaticArray};
        let rows = self.rows;
        let (mut count, mut numbers) = (0usize, 0usize);
        let mut ints = Vec::new();
        let mut floats = Vec::new();
        let mut kinds = Vec::new();
        for (column, kind) in self.columns {
            let column = match &self.order {
                Some(order) => {
                    let idx: Vec<_> = order[rows.clone()].iter().map(|&r| r as _).collect();
                    column.take(&IdxCa::from_vec("".into(), idx)).ok()?
                }
                None => column.slice(rows.start as i64, rows.len()),
            };
            let held = column.len() - column.null_count();
            match kind {
                Kind::Whole => {
                    ints.push(
                        column
                            .cast(&DataType::Int64)
                            .ok()?
                            .i64()
                            .ok()?
                            .rechunk()
                            .into_owned(),
                    );
                    kinds.push(false);
                    numbers += held;
                }
                Kind::Float => {
                    floats.push(
                        column
                            .cast(&DataType::Float64)
                            .ok()?
                            .f64()
                            .ok()?
                            .rechunk()
                            .into_owned(),
                    );
                    kinds.push(true);
                    numbers += held;
                }
                Kind::Counted => {}
            }
            count += held;
        }
        let ints: Vec<_> = ints
            .iter()
            .map(|ca| ca.downcast_iter().next())
            .collect::<Option<_>>()?;
        let floats: Vec<_> = floats
            .iter()
            .map(|ca| ca.downcast_iter().next())
            .collect::<Option<_>>()?;
        let mut sum = Sum::Whole(0);
        for r in 0..rows.len() {
            let (mut i, mut f) = (ints.iter(), floats.iter());
            for &float in &kinds {
                sum = if float {
                    match (f.next()?.get(r), &sum) {
                        (None, _) => continue,
                        (Some(v), Sum::Whole(w)) => Sum::Float(*w as f64 + v),
                        (Some(v), Sum::Float(s)) => Sum::Float(s + v),
                    }
                } else {
                    match (i.next()?.get(r), &sum) {
                        (None, _) => continue,
                        (Some(v), Sum::Whole(w)) => Sum::Whole(w + v as i128),
                        (Some(v), Sum::Float(s)) => Sum::Float(s + v as f64),
                    }
                };
            }
        }
        Some(Added {
            count,
            numbers,
            sum,
        })
    }
}

impl Document {
    /// A document that shows dates and times as the file writes them.
    pub fn from_text(text: &str) -> Document {
        Document::new(text, Style::ISO, Names::default(), false, Copying::Wait)
    }

    /// A document for a person to look at: dates and times are shown in
    /// `style`, and date-times on the clocks of this machine even when the
    /// file is in another time zone. See [`Document::set_style`].
    pub fn with_style(text: &str, style: Style) -> Document {
        Document::with_locale(text, style, Names::default())
    }

    /// As [`Document::with_style`], with dates shown by a column's format
    /// in the language of `names`.
    pub fn with_locale(text: &str, style: Style, names: Names) -> Document {
        Document::new(text, style, names, true, Copying::Wait)
    }

    /// As [`Document::with_locale`], for a screen that should never wait
    /// for a big CSV to be copied: a table over one shows the sample of its
    /// first rows until the copy is written (open-a-big-csv D153), which
    /// [`Document::to_convert`] says is wanted and
    /// [`Document::converted`] takes up once it is.
    pub fn on_screen(text: &str, style: Style, names: Names) -> Document {
        Document::new(text, style, names, true, Copying::Sample)
    }

    fn new(text: &str, style: Style, names: Names, local: bool, copying: Copying) -> Document {
        let mut doc = Document {
            text: text.to_string(),
            snapshot: Snapshot::default(),
            offer: None,
            undo: Vec::new(),
            redo: Vec::new(),
            style,
            names,
            local,
            base: None,
            orders: Default::default(),
            filters: String::new(),
            const_format: DEFAULT_CONST_FORMAT.to_string(),
            whole: Default::default(),
            edits: 0,
            engine: None,
            column_errors: Vec::new(),
            paged_rows: PAGED_ROWS,
            copying,
            columns: Default::default(),
        };
        doc.rebuild();
        doc
    }

    /// The directory a `table`'s source is read relative to, which the
    /// front end knows and the text does not: a document is re-read from
    /// its own text, and what a `table` names is beside the file.
    pub fn set_base(&mut self, dir: impl Into<std::path::PathBuf>) {
        self.base = Some(dir.into());
        self.rebuild();
    }

    /// Page a sheet of more than `rows` rows the text does not hold, in
    /// place of [`PAGED_ROWS`]: for a test to page a small file.
    #[doc(hidden)]
    pub fn set_paged_rows(&mut self, rows: usize) {
        self.paged_rows = rows;
        self.rebuild();
    }

    /// How dates and times are shown, and how they may be typed into a cell.
    /// The text of the file stays ISO whatever the style.
    /// What the file is calculated with, for a report of it.
    pub fn options(&self) -> Options {
        Options {
            base: self.base.clone(),
            style: self.style,
            names: self.names.clone(),
            ..Options::default()
        }
    }

    pub fn set_style(&mut self, style: Style) {
        self.style = style;
        self.rebuild();
    }

    /// Calculates the document again from its own text, with nothing edited:
    /// for when something the text depends on has changed, as exchange rates
    /// do.
    pub fn recalculate(&mut self) {
        self.rebuild();
    }

    pub fn style(&self) -> &Style {
        &self.style
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// The file's notes, in the order written: each one's target as it is
    /// written between the brackets, and its text.
    pub fn notes(&self) -> Vec<(String, String)> {
        self.ast()
            .notes
            .iter()
            .map(|n| (n.target.clone(), n.text.clone()))
            .collect()
    }

    /// The file's prompts, as `notes` gives its notes.
    pub fn prompts(&self) -> Vec<(String, String)> {
        self.ast()
            .prompts
            .iter()
            .map(|n| (n.target.clone(), n.text.clone()))
            .collect()
    }

    /// Give a sheet, or the file with an empty `target`, its prompt, or take
    /// it out where `text` is empty, written as `set_note` writes a note.
    pub fn set_prompt(&mut self, target: &str, text: &str) -> Result<(), String> {
        if !matches!(
            NoteTarget::parse(target),
            Some(NoteTarget::File | NoteTarget::Sheet(_))
        ) {
            return Err("a prompt is for a sheet or the file".into());
        }
        self.set_tagged("prompt", target, text)
    }

    /// Give what `target` (`Sales`, `Sales.Revenue`, `Sales[;3]`,
    /// `Sales[Revenue;3]`, or empty for the file) says: a note is made or
    /// changed, or taken out where `text` is empty. One line is written as a
    /// one-liner, more as a block. A new note goes just over its sheet.
    pub fn set_note(&mut self, target: &str, text: &str) -> Result<(), String> {
        self.set_tagged("note", target, text)
    }

    /// `set_note` and `set_prompt`, `tag` being `note` or `prompt`.
    fn set_tagged(&mut self, tag: &str, target: &str, text: &str) -> Result<(), String> {
        let Some(parsed) = NoteTarget::parse(target) else {
            return Err(format!("`{target}` is not what a note can be about"));
        };
        let text = text.trim_matches(['\n', '\r']);
        let end = format!("=end {tag}");
        if text.lines().any(|l| l.trim() == end) {
            return Err(format!("a {tag} cannot hold a line `{end}`"));
        }
        let ast = self.ast();
        let sheet = parsed.sheet().map(str::to_string);
        if let Some(name) = &sheet
            && !ast.sheets.iter().any(|t| &t.name == name)
        {
            return Err(format!("there is no sheet `{name}`"));
        }
        let key = parsed.text();
        let found = if tag == "note" {
            &ast.notes
        } else {
            &ast.prompts
        };
        let same: Vec<_> = found
            .iter()
            .filter(|n| NoteTarget::parse(&n.target).is_some_and(|t| t.text() == key))
            .collect();
        let written = if text.trim().is_empty() {
            String::new()
        } else if text.contains('\n') {
            format!("={tag}[{key}]\n\n{text}\n\n{end}\n")
        } else {
            format!("={tag}[{key}] {}\n", text.trim())
        };
        let written = if key.is_empty() {
            written.replacen(&format!("={tag}[]"), &format!("={tag}"), 1)
        } else {
            written
        };
        let mut out = self.text.clone();
        let line_start = |t: &str, at: usize| t[..at].rfind('\n').map_or(0, |k| k + 1);
        let line_after = |t: &str, at: usize| t[at..].find('\n').map_or(t.len(), |k| at + k + 1);
        // Every note of the target goes, the first one's place taking the new text.
        for (k, n) in same.iter().enumerate().rev() {
            let (a, b) = (
                line_start(&out, n.span.start as usize),
                line_after(&out, n.span.end as usize),
            );
            out.replace_range(a..b, if k == 0 { &written } else { "" });
        }
        if same.is_empty() && !written.is_empty() {
            let at = match ast.sheets.iter().find(|t| Some(&t.name) == sheet.as_ref()) {
                Some(decl) => line_start(&out, decl.span.start as usize),
                None => 0,
            };
            // Under the notes already over the sheet, and before the sheet,
            // with a blank line over it.
            let gap = if at > 0 && !out[..at].ends_with("\n\n") {
                "\n"
            } else {
                ""
            };
            out.insert_str(at, &format!("{gap}{written}\n"));
        }
        self.commit(out);
        Ok(())
    }

    /// The Markdown of the file's report, empty where it has none.
    pub fn report(&self) -> String {
        self.ast().report.map(|r| r.text).unwrap_or_default()
    }

    /// Replace the Markdown of the report, making one at the end of the file
    /// where there is none.
    pub fn set_report(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim_matches(['\n', '\r']);
        if text.lines().any(|l| l.trim() == "=end report") {
            return Err("a report cannot hold a line `=end report`".into());
        }
        let written = if text.trim().is_empty() {
            "\n".to_string()
        } else {
            format!("\n{text}\n\n")
        };
        let mut out = self.text.clone();
        match self.ast().report {
            Some(found) => out.replace_range(found.body, &written),
            None if text.trim().is_empty() => return Ok(()),
            None => {
                out = format!("{}\n\n=report\n{written}=end report\n", out.trim_end());
            }
        }
        self.commit(out);
        Ok(())
    }

    /// The names of the file's plots, in the order written.
    pub fn plots(&self) -> Vec<String> {
        self.engine
            .as_ref()
            .map(|e| e.program().plots.iter().map(|p| p.name.clone()).collect())
            .unwrap_or_default()
    }

    /// The name of the sheet each plot reads, in the order of `plots`: empty
    /// where `data` does not say.
    pub fn plot_parents(&self) -> Vec<String> {
        self.engine
            .as_ref()
            .map(|e| {
                let program = e.program();
                program
                    .plots
                    .iter()
                    .map(|p| {
                        p.sheet
                            .map_or_else(String::new, |s| program.sheets[s].name.clone())
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The SVG of the plot `name`, drawn `size` pixels wide and high, or why
    /// it cannot be. Its ink is `currentColor`.
    pub fn plot_svg(&self, name: &str, size: (u32, u32)) -> Result<String, String> {
        self.plot_svg_view(name, size, omasheet_plot::View::default())
    }

    /// As [`Doc::plot_svg`], of a contour plot zoomed and panned to `view`.
    pub fn plot_svg_view(
        &self,
        name: &str,
        size: (u32, u32),
        view: omasheet_plot::View,
    ) -> Result<String, String> {
        let engine = self.engine.as_ref().ok_or("the file has no calculation")?;
        let program = engine.program();
        let plot = crate::plot::find(program, name)
            .ok_or_else(|| format!("the file has no plot `{name}`"))?;
        crate::plot::draw_view(engine, program, plot, Some(size), view)
            .map(|(svg, _)| svg)
            .map_err(|diags| {
                diags
                    .iter()
                    .map(|d| d.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            })
    }

    /// The cell plot `name`, drawn `size` pixels wide and high, stands for at
    /// pixel (`x`, `y`): the name of its sheet, the row and the column.
    pub fn plot_cell_at(
        &self,
        name: &str,
        size: (u32, u32),
        x: f64,
        y: f64,
    ) -> Option<(String, usize, usize)> {
        self.plot_cell_at_view(name, size, omasheet_plot::View::default(), x, y)
    }

    /// As [`Doc::plot_cell_at`], of a plot zoomed and panned to `view`.
    pub fn plot_cell_at_view(
        &self,
        name: &str,
        size: (u32, u32),
        view: omasheet_plot::View,
        x: f64,
        y: f64,
    ) -> Option<(String, usize, usize)> {
        let engine = self.engine.as_ref()?;
        let program = engine.program();
        let plot = crate::plot::find(program, name)?;
        let (_, hits) = crate::plot::draw_view(engine, program, plot, Some(size), view).ok()?;
        let hit = hits
            .iter()
            .filter(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
            .min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)))?;
        Some((program.sheets[hit.sheet].name.clone(), hit.row, hit.col))
    }

    /// Each kind of plot, and why plot `name`'s data does not suit it: empty
    /// where it does.
    pub fn plot_fit(&self, name: &str) -> Vec<(String, String)> {
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };
        let program = engine.program();
        let Some(plot) = crate::plot::find(program, name) else {
            return Vec::new();
        };
        omasheet_plot::Kind::NAMES
            .split(", ")
            .map(|kind| {
                let why = match crate::plot::draw_as(engine, program, plot, kind, Some((160, 100)))
                {
                    Ok(_) => String::new(),
                    Err(diags) => diags.first().map(|d| d.message.clone()).unwrap_or_default(),
                };
                (kind.to_string(), why)
            })
            .collect()
    }

    /// What the document's cache of whole columns has done and holds.
    pub fn column_cache(&self) -> crate::table::CacheStats {
        self.columns.stats()
    }

    /// Replace the cache with one of a given budget, in bytes, which holds
    /// nothing: for a test, and for a caller that knows the memory better
    /// than a quarter of what the machine has.
    pub fn set_column_budget(&mut self, bytes: usize) {
        self.columns = crate::table::ColumnCache::with_budget(bytes);
        self.rebuild();
    }

    /// Every table's file that is paged and not yet held whole, with what
    /// holding it would take (D157). Whether to hold it is the caller's to
    /// decide, against the memory there is, and the reading is the caller's
    /// to do, off the thread that draws: [`crate::table::read_whole`] then
    /// [`Document::hold`].
    pub fn to_hold(&self) -> Vec<ToHold> {
        let Some(engine) = &self.engine else {
            return Vec::new();
        };
        let base = self.base.clone().unwrap_or_else(|| ".".into());
        let mut out: Vec<ToHold> = Vec::new();
        for (sheet, snap) in engine.program().sheets.iter().zip(&self.snapshot.sheets) {
            let Some(source) = &sheet.source else {
                continue;
            };
            let path = base.join(&source.path);
            // A CSV not yet copied is shown from its sample, which is small.
            if crate::table::is_converted(&path) && crate::table::copy_of(&path).is_none() {
                continue;
            }
            let path = self.file_of(&path);
            if !snap.paged || self.whole.contains_key(&path) || out.iter().any(|h| h.path == path) {
                continue;
            }
            // The columns the file is read for: the sheet's own, by the name
            // the file gives them.
            let columns: Vec<String> = sheet
                .cols
                .iter()
                .filter(|c| matches!(c.kind, ColKind::Frame))
                .map(|c| c.from.clone().unwrap_or_else(|| c.name.clone()))
                .collect();
            if let Ok(bytes) = crate::table::estimate(&path, &columns) {
                out.push(ToHold {
                    path,
                    columns,
                    bytes,
                });
            }
        }
        out
    }

    /// Hold the file at `path` whole, as a worker read it, and rebuild over
    /// it, so that its columns are given from memory. `false`, and nothing
    /// held, where the text no longer names the file, it has changed since
    /// it was read, or it is held already.
    pub fn hold(&mut self, path: std::path::PathBuf, whole: crate::table::Whole) -> bool {
        if self.whole.contains_key(&path)
            || crate::table::identity(&path).as_ref() != Some(&whole.identity)
            || !self.to_hold().iter().any(|h| h.path == path)
        {
            return false;
        }
        // The same columns kept as well would be the data twice.
        self.columns.evict_file(&path);
        self.whole.insert(path, whole);
        self.rebuild();
        true
    }

    /// The file a table's source at `path` is read from: itself, or for a
    /// CSV its copy, or its sample while there is none.
    fn file_of(&self, path: &std::path::Path) -> std::path::PathBuf {
        if !crate::table::is_converted(path) {
            return path.to_path_buf();
        }
        crate::table::copy_of(path).unwrap_or_else(|| path.to_path_buf())
    }

    /// The file a table names, for a file it is read from: a CSV, for its
    /// copy in the cache; any other file is itself. For what to call it.
    pub fn source_file(&self, read: &std::path::Path) -> std::path::PathBuf {
        let base = self.base.clone().unwrap_or_else(|| ".".into());
        self.engine
            .iter()
            .flat_map(|e| e.program().sheets.iter())
            .filter_map(|s| s.source.as_ref())
            .map(|source| base.join(&source.path))
            .find(|named| {
                crate::table::is_converted(named)
                    && crate::table::copy_of(named).as_deref() == Some(read)
            })
            .unwrap_or_else(|| read.to_path_buf())
    }

    /// The CSV files this document's tables read that have no copy yet, and
    /// are shown from their samples meanwhile: each for a worker to
    /// [`crate::table::convert`], and then [`Document::converted`].
    pub fn to_convert(&self) -> Vec<std::path::PathBuf> {
        let Some(engine) = &self.engine else {
            return Vec::new();
        };
        let base = self.base.clone().unwrap_or_else(|| ".".into());
        let mut out: Vec<std::path::PathBuf> = Vec::new();
        for sheet in &engine.program().sheets {
            let Some(source) = &sheet.source else {
                continue;
            };
            let path = base.join(&source.path);
            if crate::table::is_converted(&path)
                && crate::table::copy_of(&path).is_none()
                && !out.contains(&path)
            {
                out.push(path);
            }
        }
        out
    }

    /// A CSV's copy has been written: its tables are read from it now,
    /// whole, where they were shown from the sample. Whether anything
    /// changed.
    pub fn converted(&mut self, csv: &std::path::Path) -> bool {
        if crate::table::copy_of(csv).is_none() {
            return false;
        }
        self.rebuild();
        true
    }

    /// Whether the file at `path` is held whole.
    pub fn holds(&self, path: &std::path::Path) -> bool {
        self.whole.contains_key(path)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        let now = self.restore(previous);
        self.redo.push(now);
        self.rebuild();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let now = self.restore(next);
        self.undo.push(now);
        self.rebuild();
        true
    }

    /// Put the document back to `step`, giving the state it was in.
    fn restore(&mut self, step: Step) -> Step {
        Step {
            text: std::mem::replace(&mut self.text, step.text),
            orders: std::mem::replace(&mut self.orders, step.orders),
            filters: std::mem::replace(&mut self.filters, step.filters),
        }
    }

    /// Keep the state the document was in as the step an edit undoes to.
    fn push_step(&mut self, previous: Step) {
        self.undo.push(previous);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.edits += 1;
    }

    /// The filters in force, as the app last wrote them down.
    pub fn filters(&self) -> &str {
        &self.filters
    }

    /// Put the filters in force as `filters`, in one undoable step, as a
    /// sort of a table is. Whether they changed.
    /// How the constants' values are shown, as written: a quantity's number
    /// format such as `; .10g`, empty for none.
    pub fn const_format(&self) -> &str {
        &self.const_format
    }

    /// Whether `format` would read as the format of the constants' values:
    /// a quantity's, or as a `Scientific` or a number takes it.
    pub fn check_const_format(format: Option<&str>) -> Result<(), String> {
        let Some(text) = format else { return Ok(()) };
        let reads = |ty: S| Format::parse(text, ty).is_ok_and(|f| f.takes(ty));
        if [
            S::Quantity(omasheet_omx::types::QId::ANY),
            S::Scientific,
            S::Float,
        ]
        .into_iter()
        .any(reads)
        {
            return Ok(());
        }
        Format::parse(text, S::Quantity(omasheet_omx::types::QId::ANY))
            .map(|_| ())
            .map_err(|e| e.message)
    }

    /// Show the constants' values by `format`, where each can take it, and
    /// as they were with none. Kept in the file as a `consts [format]` line
    /// before the first sheet, in one undoable step.
    pub fn set_const_format(&mut self, format: Option<&str>) -> Result<(), String> {
        Self::check_const_format(format)?;
        let want = format.unwrap_or("").trim().to_string();
        if want == self.const_format {
            return Ok(());
        }
        let mut lines: Vec<&str> = self.text.split_inclusive('\n').collect();
        let line_at = lines.iter().position(|l| consts_line(l).is_some());
        // The line goes after the comments and notes that open the file.
        let mut in_note = false;
        let first = lines.iter().position(|l| {
            let t = l.trim();
            if in_note {
                in_note = !matches!(t, "=end note" | "=end prompt");
                return false;
            }
            if let Some(rest) = t
                .strip_prefix("=note")
                .or_else(|| t.strip_prefix("=prompt"))
            {
                let mut depth = 0;
                let mut tail = rest;
                for (i, ch) in rest.char_indices() {
                    match ch {
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 && ch == ']' {
                        tail = &rest[i + 1..];
                        break;
                    }
                }
                in_note = tail.trim().is_empty();
                return false;
            }
            !t.is_empty() && !t.starts_with("//")
        });
        let new = format!("consts [{want}]\n");
        // The default is the absence of the line; none is `consts []`.
        match (line_at, want == DEFAULT_CONST_FORMAT) {
            (Some(at), true) => {
                lines.remove(at);
                // The blank line that set it off goes with it.
                if lines.get(at).is_some_and(|l| l.trim().is_empty()) {
                    lines.remove(at);
                }
            }
            (Some(at), false) => lines[at] = &new,
            (None, true) => {}
            (None, false) => {
                let at = first.unwrap_or(lines.len());
                lines.insert(at, "\n");
                lines.insert(at, &new);
            }
        }
        let text: String = lines.concat();
        self.commit(text);
        Ok(())
    }

    pub fn set_filters(&mut self, filters: &str) -> bool {
        let same =
            |a: &str, b: &str| a == b || (a.is_empty() && b == "{}") || (a == "{}" && b.is_empty());
        if same(&self.filters, filters) {
            return false;
        }
        let previous = Step {
            text: self.text.clone(),
            orders: self.orders.clone(),
            filters: std::mem::replace(&mut self.filters, filters.to_string()),
        };
        self.push_step(previous);
        true
    }

    /// Take back the step [`Document::set_filters`] just made, where a filter
    /// failed: the filters go back as they were and there is nothing to undo.
    pub fn retract_filters(&mut self) -> bool {
        match self.undo.last() {
            Some(step) if step.text == self.text => {
                self.filters = self.undo.pop().map(|s| s.filters).unwrap_or_default();
                self.edits = self.edits.saturating_sub(1);
                true
            }
            _ => false,
        }
    }

    /// How many steps there are to undo: a mark for [`Document::join_since`].
    pub fn undo_mark(&self) -> usize {
        self.undo.len()
    }

    /// How many edits have been made, undo and redo not being edits. What
    /// tells an edit from a redo, which both leave one more step to undo.
    pub fn edit_count(&self) -> usize {
        self.edits
    }

    /// Make every step taken since `mark` one step, undone at once.
    pub fn join_since(&mut self, mark: usize) {
        if self.undo.len() > mark + 1 {
            self.undo.truncate(mark + 1);
        }
    }

    /// Replace the text as one undoable step. Returns whether it changed.
    /// `commit`, with the notes' targets put through `map` first, so that a
    /// note keeps pointing at what it was about.
    fn commit_following(
        &mut self,
        text: String,
        map: &dyn Fn(&NoteTarget) -> Option<NoteTarget>,
    ) -> bool {
        let text = retarget_notes(&text, map);
        self.commit(text)
    }

    fn commit(&mut self, text: String) -> bool {
        if text == self.text {
            return false;
        }
        let previous = Step {
            text: std::mem::replace(&mut self.text, text),
            orders: self.orders.clone(),
            filters: self.filters.clone(),
        };
        self.push_step(previous);
        self.rebuild();
        true
    }

    /// The text with the lines of every sheet aligned, as the source is
    /// shown to be edited by hand.
    pub fn aligned_text(&self) -> String {
        aligned(&self.text)
    }

    /// Replace the whole text, as written by hand, as one undoable step,
    /// with the lines of every sheet aligned. Returns whether it changed.
    pub fn set_text(&mut self, text: &str) -> bool {
        self.as_one(|doc| {
            doc.commit(aligned(text));
            doc.declare_view_columns();
        })
    }

    /// Write the schema lines of every `view` that has none, from the
    /// columns its file holds, so that formulas can name them. A file that
    /// cannot be read, or has a column with no type or no usable name,
    /// leaves its view as it was.
    pub fn declare_view_columns(&mut self) -> bool {
        let ast = self.ast();
        let mut text = self.text.clone();
        let mut done = false;
        // Last first, so that an insertion leaves the places before it be.
        for decl in ast.sheets.iter().rev() {
            let Some(source) = decl.source.as_ref() else {
                continue;
            };
            if !decl.schema.is_empty() {
                continue;
            }
            let Some(sheet) = self.snapshot.sheets.iter().find(|t| t.name == decl.name) else {
                continue;
            };
            let Some(lines) = schema_lines(&sheet.columns, &plain_identifier) else {
                continue;
            };
            if lines.is_empty() {
                continue;
            }
            let end = source.expr_span.end as usize;
            let end = text[end..].find('\n').map_or(text.len(), |k| end + k + 1);
            let head = if text[..end].ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            // A view on a line alone is closed, now it has lines of its own.
            let close = if decl.end_line.is_none() {
                "\n=end view\n"
            } else {
                ""
            };
            text.insert_str(end, &format!("{head}{lines}{close}"));
            done = true;
        }
        done && self.commit(text)
    }

    /// Make several edits as one undoable step. Returns whether they
    /// changed anything.
    pub fn as_one(&mut self, edits: impl FnOnce(&mut Self)) -> bool {
        let before = self.text.clone();
        let steps = self.undo.len();
        edits(self);
        let changed = self.text != before;
        // The first of the edits left the text as it was to be undone to.
        if self.undo.get(steps).map(|s| &s.text) == Some(&before) {
            self.undo.truncate(steps + usize::from(changed));
        }
        changed
    }

    fn ast(&self) -> FileAst {
        parse_file(&self.text, 0, &mut Vec::new())
    }

    /// The declaration of the snapshot's sheet `sheet`.
    fn sheet_decl<'a>(&self, ast: &'a FileAst, sheet: usize) -> Option<&'a SheetDecl> {
        let name = &self.snapshot.sheets.get(sheet)?.name;
        ast.sheets.iter().find(|t| &t.name == name)
    }

    /// Why sheet `sheet` takes no edit, if it takes none: its rows are a
    /// Parquet file's, and nothing is ever written back to that file (D49).
    /// `None` for a sheet that holds its own rows. Every edit of such a
    /// sheet is refused, and a front end can say so before one is tried.
    pub fn read_only(&self, sheet: usize) -> Option<String> {
        read_only_why(self.snapshot.sheets.get(sheet)?)
    }

    /// Why the cells of column `col` of sheet `sheet` take no edit, if they
    /// take none: a sheet calculated from an expression has no cell of its
    /// own, and the data columns of a `view` are its file's. A formula column
    /// appended to a view, a decorator, is the file's own text and is
    /// edited by its formula, as any other is.
    pub fn read_only_cell(&self, sheet: usize, col: usize) -> Option<String> {
        let snap = self.snapshot.sheets.get(sheet)?;
        let decorator = snap.source.is_some()
            && snap.view.is_none()
            && snap.columns.get(col).is_some_and(|c| c.formula.is_some());
        if decorator {
            None
        } else {
            self.read_only(sheet)
        }
    }

    /// Why sheet `sheet` has no cell to take an edit: a table's rows are in
    /// a file, and a sheet of `:=` lines alone has no rows of its own. Its
    /// formulas are its text, so those are edited as any other sheet's.
    fn no_cells(&self, sheet: usize) -> Option<String> {
        if let Some(why) = self.read_only(sheet) {
            return Some(why);
        }
        let snap = self.snapshot.sheets.get(sheet)?;
        snap.derived.then(|| {
            format!(
                "sheet `{}` has no rows of its own: every column is calculated",
                snap.name
            )
        })
    }

    /// `text` with the grid of sheet `sheet` changed.
    fn grid_edited(
        &self,
        text: &str,
        sheet: usize,
        change: impl FnOnce(&mut Grid),
    ) -> Option<String> {
        if self.no_cells(sheet).is_some() {
            return None;
        }
        let ast = parse_file(text, 0, &mut Vec::new());
        let decl = self.sheet_decl(&ast, sheet)?;
        let mut grid = Grid::of(decl);
        change(&mut grid);
        Some(grid.write(decl, text))
    }

    fn edit_grid(&mut self, sheet: usize, change: impl FnOnce(&mut Grid)) -> bool {
        match self.grid_edited(&self.text, sheet, change) {
            Some(text) => self.commit(text),
            None => false,
        }
    }

    /// Set cells of one sheet in a single undoable step. Cells are
    /// `(row, column, text)`; rows past the end are added. Cells in computed
    /// columns are skipped.
    pub fn set_cells(&mut self, sheet: usize, cells: &[(usize, usize, String)]) -> bool {
        match self.cells_set(&self.text, sheet, cells) {
            Some(text) => self.commit(text),
            None => false,
        }
    }

    /// `text` with cells of one sheet set, as `set_cells` sets them.
    fn cells_set(
        &self,
        text: &str,
        sheet: usize,
        cells: &[(usize, usize, String)],
    ) -> Option<String> {
        let style = self.style;
        let columns = self
            .snapshot
            .sheets
            .get(sheet)
            .map(|t| t.columns.as_slice());
        let types: Vec<String> = columns
            .map(|c| c.iter().map(|c| c.ty.clone()).collect())
            .unwrap_or_default();
        self.grid_edited(text, sheet, |grid| {
            for (row, col, text) in cells {
                if *col >= grid.header.len() || grid.formula[*col] {
                    continue;
                }
                while grid.rows.len() <= *row {
                    let blank = grid.blank_row();
                    grid.rows.push((None, blank));
                }
                let ty = types.get(*col).map_or("", String::as_str);
                // The file keeps the text as it was entered (D186): a column's
                // type shows it in its own format, and a type is never set
                // by what is typed into a cell (D191).
                // A day and a month alone take the year of the nearest cell
                // above that has one, or else this year.
                let year = matches!(ty, "Date" | "Datetime").then(|| {
                    grid.rows[..*row]
                        .iter()
                        .rev()
                        .find_map(|(_, r)| year_of(&r[*col]))
                        .unwrap_or_else(|| {
                            let now = crate::zone::utc_now().div_euclid(date::MICROS);
                            date::civil_from_days(now.div_euclid(86_400)).0
                        })
                });
                let entered = iso_entry(&style, ty, text, year).unwrap_or_else(|| clean_cell(text));
                // A row's markers stay on its leftmost cell unless the new
                // text brings its own.
                grid.rows[*row].1[*col] = if *col == 0 && CellStyle::strip(&entered).0.is_plain() {
                    rewrap(&entered, CellStyle::strip(&grid.rows[*row].1[0]).0)
                } else {
                    entered
                };
            }
        })
    }

    /// Put down `block`, the sources of cells cut from `from` in a sheet, at
    /// `to` in the same sheet, in one undoable step. Formulas go on reading
    /// what they read: those put down count their offsets again, and those
    /// that read a cell that was cut follow it to where it now is.
    pub fn paste_cut(
        &mut self,
        sheet: usize,
        from: (usize, usize),
        to: (usize, usize),
        block: &[Vec<String>],
    ) -> bool {
        let ast = self.ast();
        let Some(name) = self.snapshot.sheets.get(sheet).map(|t| t.name.clone()) else {
            return false;
        };
        let Some(t) = ast.sheets.iter().position(|t| t.name == name) else {
            return false;
        };
        let width = block.iter().map(Vec::len).max().unwrap_or(0);
        let cut: Block = (from.0..from.0 + block.len(), from.1..from.1 + width);
        let by = (to.0 as i64 - from.0 as i64, to.1 as i64 - from.1 as i64);
        let decl = &ast.sheets[t];
        let cols = column_names(decl);
        let mut cells = Vec::new();
        for (i, line) in block.iter().enumerate() {
            for (j, cell) in line.iter().enumerate() {
                let at = (from.0 + i, from.1 + j);
                let moved = moved_cell(cell, at, &cut, by, &name, decl.rows.len(), &cols);
                cells.push((to.0 + i, to.1 + j, moved));
            }
        }
        let edits = follow_cut(&ast, &self.text, t, &cut, by);
        let followed = rewritten(&self.text, &ast, edits);
        match self.cells_set(&followed, sheet, &cells) {
            Some(text) => self.commit(text),
            None => false,
        }
    }

    /// A block copied from `from` and put down turned about at `to`, as the
    /// rows of columns: each cell's formula still reads what it read, now at
    /// the place it has been put. Short rows are filled out.
    pub fn turn_block(
        &self,
        sheet: usize,
        from: (usize, usize),
        to: (usize, usize),
        block: &[Vec<String>],
    ) -> Vec<Vec<String>> {
        let ast = self.ast();
        self.turned(&ast, sheet, from, to, block).1
    }

    /// As `paste_cut`, but turned about: the cells are put down as the rows
    /// of columns, and a formula elsewhere that read one of them reads it
    /// where it has gone.
    pub fn paste_cut_turned(
        &mut self,
        sheet: usize,
        from: (usize, usize),
        to: (usize, usize),
        block: &[Vec<String>],
    ) -> bool {
        let ast = self.ast();
        let (Some(t), turned) = self.turned(&ast, sheet, from, to, block) else {
            return false;
        };
        let width = block.iter().map(Vec::len).max().unwrap_or(0);
        let cut: Block = (from.0..from.0 + block.len(), from.1..from.1 + width);
        let map = |r: usize, c: usize| turn_at(&cut, to, r, c);
        let edits = follow_cells(&ast, &self.text, t, &cut, &map);
        let followed = rewritten(&self.text, &ast, edits);
        let mut cells = Vec::new();
        for (j, line) in turned.iter().enumerate() {
            for (i, cell) in line.iter().enumerate() {
                cells.push((to.0 + j, to.1 + i, cell.clone()));
            }
        }
        match self.cells_set(&followed, sheet, &cells) {
            Some(text) => self.commit(text),
            None => false,
        }
    }

    /// The index of sheet `sheet` in `ast`, and a block turned about.
    fn turned(
        &self,
        ast: &FileAst,
        sheet: usize,
        from: (usize, usize),
        to: (usize, usize),
        block: &[Vec<String>],
    ) -> (Option<usize>, Vec<Vec<String>>) {
        let width = block.iter().map(Vec::len).max().unwrap_or(0);
        let name = self.snapshot.sheets.get(sheet).map(|t| t.name.clone());
        let t = name
            .as_ref()
            .and_then(|name| ast.sheets.iter().position(|t| &t.name == name));
        let cut: Block = (from.0..from.0 + block.len(), from.1..from.1 + width);
        let map = |r: usize, c: usize| turn_at(&cut, to, r, c);
        let turned = (0..width)
            .map(|j| {
                block
                    .iter()
                    .enumerate()
                    .map(|(i, line)| {
                        let cell = line.get(j).cloned().unwrap_or_default();
                        match (t, &name) {
                            (Some(t), Some(name)) => {
                                let decl = &ast.sheets[t];
                                let cols = column_names(decl);
                                turned_cell(
                                    &cell,
                                    (from.0 + i, from.1 + j),
                                    &cut,
                                    &map,
                                    name,
                                    decl.rows.len(),
                                    &cols,
                                )
                            }
                            _ => cell,
                        }
                    })
                    .collect()
            })
            .collect();
        (t, turned)
    }

    /// How many rows sheet `sheet` has, paged or not.
    /// Whether the sheet has blocks of rows or columns, which its headings
    /// declare. Its rows are not sorted or filtered while it has.
    pub fn has_blocks(&self, sheet: usize) -> bool {
        self.snapshot
            .sheets
            .get(sheet)
            .is_some_and(|t| !t.row_outline.is_empty() || !t.col_outline.is_empty())
    }

    /// The rows left showing when the blocks headed by `folded` are
    /// closed: every row but those inside a closed block. A head that is
    /// not the head of a block is no block to close.
    pub fn unfolded_rows(&self, sheet: usize, folded: &[usize]) -> Vec<usize> {
        self.unfolded_rows_without(sheet, folded, &[])
    }

    /// As [`Document::unfolded_rows`], where the reader has taken the rows in
    /// `away` out of the grid: a closed block whose head is one of them has
    /// no head to show its summary, so its own summary rows show instead.
    pub fn unfolded_rows_without(
        &self,
        sheet: usize,
        folded: &[usize],
        away: &[usize],
    ) -> Vec<usize> {
        let Some(t) = self.snapshot.sheets.get(sheet) else {
            return Vec::new();
        };
        let mut hidden = vec![false; t.nrows];
        for b in t.row_outline.iter().filter(|b| folded.contains(&b.head)) {
            // Only a summary row of a block around it stays; its own are
            // shown by its head.
            let headless = away.contains(&b.head);
            for (r, flag) in hidden.iter_mut().enumerate().take(b.end).skip(b.head + 1) {
                let owner = t.row_owner.get(r).copied().flatten();
                let keeps = owner.is_some_and(|o| o < b.head || (headless && o == b.head));
                if !keeps {
                    *flag = true;
                }
            }
        }
        (0..t.nrows).filter(|&r| !hidden[r]).collect()
    }

    pub fn row_count(&self, sheet: usize) -> usize {
        self.snapshot.sheets.get(sheet).map_or(0, |t| t.nrows)
    }

    /// `count` rows of sheet `sheet` from row `from`, as the grid shows
    /// them: out of the snapshot for a sheet it holds, and calculated and
    /// formatted now for a paged one (D80). Rows past the end are not there.
    pub fn rows(&self, sheet: usize, from: usize, count: usize) -> Vec<Vec<CellSnap>> {
        let Some(t) = self.snapshot.sheets.get(sheet) else {
            return Vec::new();
        };
        let end = from.saturating_add(count).min(t.nrows);
        if from >= end {
            return Vec::new();
        }
        if !t.paged {
            return t.rows[from..end].to_vec();
        }
        let Some(engine) = &self.engine else {
            return Vec::new();
        };
        let file_rows: Vec<usize> = (from..end).map(|r| self.file_row(sheet, r)).collect();
        // The columns' windows read side by side rather than one by one.
        engine.prefetch_rows(sheet, &file_rows);
        let program = engine.program();
        let mut columns: Vec<std::vec::IntoIter<Value>> = (0..t.columns.len())
            .map(|c| engine.rows_shown(sheet, c, &file_rows).into_iter())
            .collect();
        (from..end)
            .zip(&file_rows)
            .map(|(_, &file_row)| {
                t.columns
                    .iter()
                    .zip(&mut columns)
                    .enumerate()
                    .map(|(c, (column, values))| {
                        let value = values.next().unwrap_or(Value::Error);
                        let failed = matches!(value, Value::Error);
                        let source = column
                            .formula
                            .as_ref()
                            .map_or(String::new(), |f| format!("= {f}"));
                        let error = self
                            .column_errors
                            .get(sheet)
                            .and_then(|errors| errors.get(c).cloned().flatten())
                            .filter(|_| failed);
                        let shown = program.sheets[sheet].cols[c].shown_format();
                        let format = shown.as_deref();
                        let warning = engine.warning(sheet, c, file_row);
                        cell_snap(engine, &self.style, format, value, source, error, warning)
                    })
                    .collect()
            })
            .collect()
    }

    /// The row of the source that is shown at row `r` of sheet `sheet`:
    /// where a table has been sorted in the grid, the row it was before the
    /// sort, which is the row a formula reads (D215).
    pub fn source_row(&self, sheet: usize, r: usize) -> usize {
        if self.snapshot.sheets.get(sheet).is_none() {
            return r;
        }
        self.file_row(sheet, r)
    }

    /// The row of the file shown at row `r` of a paged sheet: where it has
    /// been sorted in the grid, the order says, and otherwise it is `r`.
    fn file_row(&self, sheet: usize, r: usize) -> usize {
        let t = &self.snapshot.sheets[sheet];
        match self.orders.get(&t.name) {
            Some(order) if order.len() == t.nrows => order.get(r).copied().unwrap_or(r),
            _ => r,
        }
    }

    /// Every value of column `col` of a paged sheet, in the order shown,
    /// with the text each is shown as: what a sort and a filter read where
    /// the snapshot holds no rows.
    fn paged_column(&self, sheet: usize, col: usize) -> Vec<(Value, String)> {
        let Some(engine) = &self.engine else {
            return Vec::new();
        };
        let n = self.row_count(sheet);
        let values = engine.column_shown(sheet, col).unwrap_or_else(|| {
            let all: Vec<usize> = (0..n).collect();
            engine.rows_shown(sheet, col, &all)
        });
        let column = engine.program().sheets[sheet].cols[col].shown_format();
        let format = column.as_deref();
        let shown = |v: &Value| match format {
            Some(_) => engine.show_in(v, false, format),
            None => shown_text(engine, v),
        };
        (0..n)
            .map(|r| {
                let v = values
                    .get(self.file_row(sheet, r))
                    .cloned()
                    .unwrap_or(Value::Error);
                let text = shown(&v);
                (v, text)
            })
            .collect()
    }

    /// The count, sum and average of the block of cells from `(top, left)`
    /// to `(bottom, right)`. Numbers add up exactly, as they do in a formula.
    pub fn summary(
        &self,
        sheet: usize,
        (top, left): (usize, usize),
        (bottom, right): (usize, usize),
    ) -> Option<Summary> {
        let t = self.snapshot.sheets.get(sheet)?;
        let mut tally = Tally::new();
        let mut add = |value: &Value| tally.add(value);
        let end = (bottom + 1).min(t.nrows);
        let cols = left..(right + 1).min(t.columns.len());
        if !t.paged {
            for row in t.rows.get(top..end).unwrap_or_default() {
                for cell in row.get(cols.clone()).unwrap_or_default() {
                    add(&cell.value)?;
                }
            }
        } else if let Some(fast) = self.summary_native(sheet, top..end, cols.clone()) {
            (tally.count, tally.numbers, tally.sum) = fast;
        } else if let Some(engine) = &self.engine {
            // A paged sheet's selection can be the whole of a big file, so
            // only the selected columns are read, as values and not as the
            // cells the grid draws, and a block of rows at a time, so that
            // what is held is one block however much is selected. Within a
            // block the values are added row by row, as a held sheet's are,
            // so the two add floats in the same order and agree exactly.
            if self.orders.contains_key(&t.name) && end > top {
                // Sorted, a block's rows are anywhere in the file, and each
                // block would read the span between them again. Asking for
                // the first row and the last reads each column whole, once,
                // and keeps it, so every block is answered from that.
                let ends = [0, t.nrows - 1];
                for c in cols.clone() {
                    engine.rows_shown(sheet, c, &ends);
                }
            }
            let mut from = top;
            while from < end {
                let to = (from + SUMMARY_ROWS).min(end);
                let file_rows: Vec<usize> = (from..to).map(|r| self.file_row(sheet, r)).collect();
                let columns: Vec<Vec<Value>> = cols
                    .clone()
                    .map(|c| engine.rows_shown(sheet, c, &file_rows))
                    .collect();
                for i in 0..file_rows.len() {
                    for column in &columns {
                        add(column.get(i).unwrap_or(&Value::Error))?;
                    }
                }
                from = to;
            }
        }
        self.glance(tally)
    }

    /// [`Document::summary`] of only the listed `rows` of the block, the ones
    /// a filter leaves showing, added one value at a time.
    pub fn summary_of_rows(
        &self,
        sheet: usize,
        rows: &[usize],
        (left, right): (usize, usize),
    ) -> Option<Summary> {
        let t = self.snapshot.sheets.get(sheet)?;
        let mut tally = Tally::new();
        let mut add = |value: &Value| tally.add(value);
        let cols = left..(right + 1).min(t.columns.len());
        let rows: Vec<usize> = rows.iter().copied().filter(|&r| r < t.nrows).collect();
        if !t.paged {
            for &r in &rows {
                for cell in t.rows.get(r)?.get(cols.clone()).unwrap_or_default() {
                    add(&cell.value)?;
                }
            }
        } else if let Some(engine) = &self.engine {
            for block in rows.chunks(SUMMARY_ROWS) {
                let file_rows: Vec<usize> =
                    block.iter().map(|&r| self.file_row(sheet, r)).collect();
                let columns: Vec<Vec<Value>> = cols
                    .clone()
                    .map(|c| engine.rows_shown(sheet, c, &file_rows))
                    .collect();
                for i in 0..file_rows.len() {
                    for column in &columns {
                        add(column.get(i).unwrap_or(&Value::Error))?;
                    }
                }
            }
        }
        self.glance(tally)
    }

    /// A [`Summary`] of a tally: the count, and the sum and mean of the
    /// numbers, or of the measures where they are all of one kind.
    fn glance(&self, tally: Tally) -> Option<Summary> {
        let Tally {
            count,
            numbers,
            sum,
            measures,
        } = tally;
        // To two places: it is a glance, not the figure.
        let show = |v: &Value| {
            let v = crate::value::round_digits(v, 2).unwrap_or_else(|_| v.clone());
            format_styled(&v, false, &self.style)
        };
        let numbers = match measures {
            // Plain numbers, as ever.
            Measures::None if numbers > 0 => {
                let mean = crate::eval::average(&sum, numbers as i64).ok()?;
                Some((show(&sum), show(&mean)))
            }
            Measures::Quantities(sum, n, many) => {
                // Units that differ are shown in the type's own: the metre
                // for lengths, where the first row's would be chance.
                let sum = if many {
                    let reg = siquant::Registry::builtin();
                    let unit = reg
                        .infer_type(sum.unit().dims())
                        .and_then(|t| t.preferred_unit());
                    match unit.map(|u| sum.convert(&u)) {
                        Some(Ok(sum)) => Some(sum),
                        _ => None,
                    }
                } else {
                    Some(sum)
                };
                sum.and_then(|sum| {
                    let places = omasheet_omx::colfmt::SciFormat {
                        conv: omasheet_omx::colfmt::SciConv::Fixed,
                        places: Some(2),
                        ..Default::default()
                    };
                    let format = omasheet_omx::colfmt::QuantityFormat {
                        unit: None,
                        number: Some(places),
                        scale: None,
                    };
                    let mean = siquant::Quantity::new(
                        sum.value() / n as f64,
                        sum.sigma() / n as f64,
                        sum.unit().clone(),
                    )
                    .ok()?;
                    let text =
                        |q: &siquant::Quantity| crate::quantity::show_in(q, &format, &self.style);
                    Some((text(&sum), text(&mean)))
                })
            }
            Measures::Durations(total, n) => {
                let mean = total / n as i128;
                let text = |us: i128| {
                    omasheet_omx::duration::format_seconds(i64::try_from(us).unwrap_or(i64::MAX))
                };
                Some((text(total), text(mean)))
            }
            _ => None,
        };
        Some(Summary { count, numbers })
    }

    /// [`Document::summary`] of a big selection of a paged sheet, added up
    /// over the Polars arrays: the count, how many numbers, and their sum.
    /// See [`SummaryJob`].
    fn summary_native(
        &self,
        sheet: usize,
        rows: std::ops::Range<usize>,
        cols: std::ops::Range<usize>,
    ) -> Option<(usize, usize, Value)> {
        let added = self.summary_job(sheet, rows, cols)?.run()?;
        Some((added.count, added.numbers, added.sum()?))
    }

    /// [`Document::summary`] of a big selection of a paged sheet, as a job
    /// for a worker to [`SummaryJob::run`] and [`Document::summary_from`] to
    /// say. The numbers are added in the order the one-by-one path adds
    /// them, row by row and across, and as `arith` adds them: whole numbers
    /// exactly until the first float, and from then on as floats, so the
    /// answer is the same. `None`, and the values are added one by one, for
    /// a small selection, which reads only what it covers, and for columns
    /// this does not read alike: exact numbers other than whole ones, and a
    /// column whose values are converted to the sheet's type.
    pub fn summary_job(
        &self,
        sheet: usize,
        rows: std::ops::Range<usize>,
        cols: std::ops::Range<usize>,
    ) -> Option<SummaryJob> {
        use polars::prelude::DataType;
        let t = self.snapshot.sheets.get(sheet)?;
        let rows = rows.start..rows.end.min(t.nrows);
        if !t.paged || rows.len() <= SUMMARY_ROWS {
            return None;
        }
        let engine = self.engine.as_ref()?;
        let order = self
            .orders
            .get(&t.name)
            .filter(|o| o.len() == t.nrows)
            .cloned();
        let mut columns = Vec::new();
        for c in cols.start..cols.end.min(t.columns.len()) {
            let column = engine.frame_values(sheet, c)?;
            let ty = engine.program().sheets[sheet].cols[c].ty;
            let kind = match (ty, column.dtype()) {
                (S::Int, d) if d.is_integer() && !matches!(d, DataType::UInt64) => Kind::Whole,
                (S::Float, DataType::Float32 | DataType::Float64) => Kind::Float,
                // Counted, with no numbers. A date-time is out of a sheet's
                // reach only millions of years away, so each held is a value.
                (S::String, DataType::String)
                | (S::Boolean, DataType::Boolean)
                | (S::Date, DataType::Date)
                | (S::Clock, DataType::Time)
                | (S::Datetime, DataType::Datetime(_, None)) => Kind::Counted,
                _ => return None,
            };
            columns.push((column, kind));
        }
        Some(SummaryJob {
            rows,
            order,
            columns,
        })
    }

    /// What a [`SummaryJob`] added up, as [`Document::summary`] says it.
    pub fn summary_from(&self, added: Added) -> Option<Summary> {
        let (count, numbers, sum) = (added.count, added.numbers, added.sum()?);
        let numbers = if numbers == 0 {
            None
        } else {
            let mean = crate::eval::average(&sum, numbers as i64).ok()?;
            // To two places: it is a glance, not the figure.
            let show = |v: &Value| {
                let v = crate::value::round_digits(v, 2).unwrap_or_else(|_| v.clone());
                format_styled(&v, false, &self.style)
            };
            Some((show(&sum), show(&mean)))
        };
        Some(Summary { count, numbers })
    }

    pub fn set_cell(&mut self, sheet: usize, row: usize, col: usize, text: &str) -> bool {
        // A sheet calculated from an expression has one formula, as a
        // calculated column does, and no cells of its own to take an edit:
        // whichever cell the cursor was in, the edit is of that formula.
        if self
            .snapshot
            .sheets
            .get(sheet)
            .is_some_and(|t| t.view.is_some())
        {
            return self.set_sheet_formula(sheet, text);
        }
        let is_computed = self
            .snapshot
            .sheets
            .get(sheet)
            .and_then(|t| t.columns.get(col))
            .is_some_and(|c| c.formula.is_some());
        if is_computed {
            return self.set_column_formula(sheet, col, text);
        }
        self.set_cells(sheet, &[(row, col, text.to_string())])
    }

    /// Declare the type of columns `cols` of a sheet as `ty`, the name of a
    /// type, or with `None` leave them to take their type from their cells.
    /// One undoable step. A cell that does not fit is left to be an error.
    pub fn set_column_types(&mut self, sheet: usize, cols: &[usize], ty: Option<&str>) -> bool {
        if self.no_cells(sheet).is_some() && !self.decorators_only(sheet, cols) {
            return false;
        }
        // `Mass[g]`: a type and the format, for a quantity its unit, that the
        // column is declared with in the one step.
        let (ty, format) = match ty.map(type_spec) {
            Some(Err(_)) => return false,
            Some(Ok((ty, format))) => (Some(ty), format),
            None => (None, None),
        };
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return false;
        };
        let names: Vec<String> = cols
            .iter()
            .filter_map(|&c| snap.columns.get(c))
            .map(|c| c.name.clone())
            .collect();
        let mut text = self.text.clone();
        for name in &names {
            let ast = parse_file(&text, 0, &mut Vec::new());
            let Some(decl) = self.sheet_decl(&ast, sheet) else {
                return false;
            };
            text = retyped(&text, decl, name, ty);
            if ty.is_some()
                && let Some(format) = &format
            {
                let ast = parse_file(&text, 0, &mut Vec::new());
                let Some(line) = self
                    .sheet_decl(&ast, sheet)
                    .and_then(|d| d.schema.iter().find(|l| &l.name == name))
                else {
                    return false;
                };
                text = reformatted(&text, line, format.as_ref());
            }
        }
        let before = self.text.clone();
        let changed = self.commit(text);
        self.offer_units(&before, sheet, &names);
        changed
    }

    /// Work out what to ask of the cells of columns `names`, whose sheet's
    /// text was `before`: see [`Document::unit_question`].
    fn offer_units(&mut self, before: &str, sheet: usize, names: &[String]) {
        self.offer = None;
        if before == self.text || self.no_cells(sheet).is_some() {
            return;
        }
        let (old, new) = (parse_file(before, 0, &mut Vec::new()), self.ast());
        let (Some(was), Some(is)) = (self.sheet_decl(&old, sheet), self.sheet_decl(&new, sheet))
        else {
            return;
        };
        let mut found = Vec::new();
        let mut units: Vec<String> = Vec::new();
        for name in names {
            let Some(col) = is.header.iter().position(|(n, _)| n == name) else {
                continue;
            };
            let Some(to) = Meaning::of(is, name) else {
                continue;
            };
            let from = Meaning::of(was, name);
            // Said no once, it is not asked again for a change of the look.
            if from.as_ref() == Some(&to) {
                continue;
            }
            let cells = unitcells::rewrites(is, col, from.as_ref(), &to);
            if cells.iter().any(|c| c.converts) && !units.contains(&to.said()) {
                units.push(to.said());
            }
            found.extend(cells);
        }
        let mut question = Vec::new();
        // Converted to the column's unit, to the base unit of its dimension
        // where that cannot be exact, and units taken off.
        for (converts, via) in [(true, false), (true, true), (false, false)] {
            let mut these = found
                .iter()
                .filter(|c| c.converts == converts && c.via.is_some() == via);
            let Some(first) = these.next() else {
                continue;
            };
            let n = 1 + these.count();
            let cells = if n == 1 { "cell" } else { "cells" };
            let what = if via {
                let mut bases: Vec<&str> = found.iter().filter_map(|c| c.via.as_deref()).collect();
                bases.dedup();
                format!(
                    "To show as {}, rewrite {n} {cells} to base units ({}), same actual value?",
                    units.join(", "),
                    bases.join(", ")
                )
            } else if converts {
                format!(
                    "Convert {n} {cells} to {}, same actual value?",
                    units.join(", ")
                )
            } else {
                format!("Remove units from {n} {cells}?")
            };
            let now = CellStyle::strip(&first.now).1;
            question.push(format!("{what}\n{}  \u{2192}  {now}", first.was));
        }
        if question.is_empty() {
            return;
        }
        self.offer = Some(UnitOffer {
            text: self.text.clone(),
            sheet,
            cells: found.into_iter().map(|c| (c.row, c.col, c.now)).collect(),
            question: question.join("\n\n"),
        });
    }

    /// What to ask, yes or no, of the cells the last change of a column's
    /// type, unit or format leaves behind: units to take off, and bare
    /// numbers to convert. `None` where there is nothing to ask.
    pub fn unit_question(&self) -> Option<&str> {
        let offer = self.offer.as_ref().filter(|o| o.text == self.text)?;
        Some(&offer.question)
    }

    /// Rewrite those cells. It is undone in one step with the change that
    /// led to it.
    pub fn rewrite_units(&mut self) -> bool {
        let Some(offer) = self.offer.take().filter(|o| o.text == self.text) else {
            return false;
        };
        let cells = offer.cells;
        let Some(text) = self.grid_edited(&self.text, offer.sheet, |grid| {
            for (row, col, now) in &cells {
                if let Some(slot) = grid.rows.get_mut(*row).and_then(|r| r.1.get_mut(*col)) {
                    slot.clone_from(now);
                }
            }
        }) else {
            return false;
        };
        let steps = self.undo.len();
        let changed = self.commit(text);
        self.undo.truncate(steps);
        changed
    }

    /// Show the values of columns `cols` of a sheet by `format`, `'.2f` or
    /// `%d %b %Y`, or with no `format` as before. A column whose type is
    /// taken from its cells is declared as it. Refused, changing nothing,
    /// where a format does not read or a column's type does not take it,
    /// with what to write instead.
    pub fn set_column_format(
        &mut self,
        sheet: usize,
        cols: &[usize],
        format: Option<&str>,
    ) -> Result<(), String> {
        let each: Vec<(usize, Option<&str>)> = cols.iter().map(|&c| (c, format)).collect();
        self.set_column_formats(sheet, &each)
    }

    /// Whether the sheet is declared `sheet Name[general]`: every column
    /// that takes `general` and has no format of its own is shown by it.
    pub fn sheet_general(&self, sheet: usize) -> bool {
        let ast = self.ast();
        self.sheet_decl(&ast, sheet)
            .is_some_and(|decl| decl.all_general.is_some())
    }

    /// With `on`, declare the sheet `sheet Name[general]`, which shows every
    /// column that takes it by `general` and has no format of its own; with
    /// `on` false, take that off again. Either way a column's own `general`,
    /// which the sheet's now says or no longer should, is taken off it,
    /// leaving every type and unit as it was. One step to undo.
    pub fn set_sheet_general(&mut self, sheet: usize, on: bool) -> Result<(), String> {
        let mark = self.undo_mark();
        if !on {
            self.edit_sheet_flag(sheet, false)?;
        }
        self.clear_columns_general(sheet)?;
        if on {
            self.edit_sheet_flag(sheet, true)?;
        }
        self.join_since(mark);
        Ok(())
    }

    /// Write or take away the `[general]` after a sheet's name.
    fn edit_sheet_flag(&mut self, sheet: usize, on: bool) -> Result<(), String> {
        let ast = self.ast();
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return Ok(());
        };
        let name_end = decl.span.end as usize;
        let mut text = self.text.clone();
        match (&decl.all_general, on) {
            (None, true) if decl.formula.is_none() && decl.source.is_none() => {
                text.insert_str(name_end, "[general]");
            }
            (Some(span), false) => text.replace_range(name_end..span.end as usize, ""),
            _ => return Ok(()),
        }
        self.commit(text);
        Ok(())
    }

    /// Take `general` off every column of a sheet that is shown by it of its
    /// own, keeping the unit a quantity's format names.
    fn clear_columns_general(&mut self, sheet: usize) -> Result<(), String> {
        let offered = self.general_offers(sheet);
        let each: Vec<(usize, Option<String>)> = offered
            .iter()
            .filter(|(_, now, _, _)| *now)
            .map(|(c, _, _, unit)| (*c, unit.clone()))
            .collect();
        if each.is_empty() {
            return Ok(());
        }
        let each: Vec<(usize, Option<&str>)> =
            each.iter().map(|(c, f)| (*c, f.as_deref())).collect();
        self.set_column_formats(sheet, &each)
    }

    /// For each column of a sheet that takes `general`: its index, whether
    /// it is shown by it now, the format that sets it, and the one that
    /// clears it. The unit before a quantity's `;` is kept in both.
    fn general_offers(&self, sheet: usize) -> Vec<(usize, bool, String, Option<String>)> {
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return Vec::new();
        };
        let general = omasheet_omx::colfmt::GENERAL;
        let takes = |c: usize, f: &str| self.check_column_format(sheet, &[c], Some(f)).is_ok();
        let mut found = Vec::new();
        for (c, column) in snap.columns.iter().enumerate() {
            let ty = type_spec(&column.ty).map_or(S::Any, |(ty, _)| ty);
            let format = column.format.as_deref().map(str::trim).unwrap_or("");
            // The unit a quantity's format names: what is before its `;`, or
            // all of it with none.
            let unit = ty
                .is_quantity()
                .then(|| format.split(';').next().unwrap_or("").trim())
                .filter(|u| !u.is_empty() && !omasheet_omx::colfmt::is_general(u));
            let now = omasheet_omx::colfmt::is_general(format)
                || format
                    .split_once(';')
                    .is_some_and(|(_, n)| omasheet_omx::colfmt::is_general(n));
            if now {
                found.push((c, true, format.to_string(), unit.map(str::to_string)));
                continue;
            }
            let set = unit
                .map(|u| format!("{u}; {general}"))
                .filter(|f| takes(c, f))
                .or_else(|| (takes_general(ty) && takes(c, general)).then(|| general.to_string()));
            if let Some(set) = set {
                found.push((c, false, set, unit.map(str::to_string)));
            }
        }
        found
    }

    /// Show each column `(index, format)` of a sheet by its own format, as
    /// [`Document::set_column_format`] does, in one step.
    pub fn set_column_formats(
        &mut self,
        sheet: usize,
        each: &[(usize, Option<&str>)],
    ) -> Result<(), String> {
        let cols: Vec<usize> = each.iter().map(|(c, _)| *c).collect();
        // How a column of a file is shown is the app's to say, where the
        // schema names it: the file is not touched.
        if let Some(why) = self.no_cells(sheet)
            && !self.decorators_only(sheet, &cols)
            && !self.declared_in_view(sheet, &cols)
        {
            return Err(why);
        }
        let snap = self.snapshot.sheets.get(sheet).ok_or_else(String::new)?;
        let mut columns = Vec::new();
        for (column, format) in each
            .iter()
            .filter_map(|&(c, f)| snap.columns.get(c).map(|col| (col, f)))
        {
            let ty = type_spec(&column.ty).map_or(S::Any, |(ty, _)| ty);
            let found = read_column_format_of(column.declared, &column.name, ty, format)?;
            if !column.declared && found.as_ref().is_some_and(|f| *f != Format::General) {
                return Err(ONLY_GENERAL.into());
            }
            columns.push((column.name.clone(), ty, found, column.declared));
        }
        let mut text = self.text.clone();
        for (name, ty, format, declared) in &columns {
            let ast = parse_file(&text, 0, &mut Vec::new());
            let decl = self.sheet_decl(&ast, sheet).ok_or_else(String::new)?;
            // An undeclared column stays so: its line is the format alone.
            if !declared {
                text = general_set(&text, decl, name, format.is_some());
                continue;
            }
            // Declared already, it is as it was; otherwise it is now.
            if !decl.schema.iter().any(|l| &l.name == name) {
                text = retyped(&text, decl, name, Some(*ty));
            }
            let ast = parse_file(&text, 0, &mut Vec::new());
            let decl = self.sheet_decl(&ast, sheet).ok_or_else(String::new)?;
            let line = decl.schema.iter().find(|l| &l.name == name);
            let line = line.ok_or_else(String::new)?;
            text = reformatted(&text, line, format.as_ref());
        }
        let before = self.text.clone();
        self.commit(text);
        let names: Vec<String> = columns.into_iter().map(|c| c.0).collect();
        self.offer_units(&before, sheet, &names);
        Ok(())
    }

    /// `Fix type`, in one step: each of columns `cols` is declared as the type
    /// it has, in the unit it has, and shown by `general` where the type
    /// takes it, `Length[mm; general]`. One with no one type is left as it is.
    pub fn set_columns_general(&mut self, sheet: usize, cols: &[usize]) -> Result<(), String> {
        if let Some(why) = self.no_cells(sheet)
            && !self.decorators_only(sheet, cols)
            && !self.declared_in_view(sheet, cols)
        {
            return Err(why);
        }
        let snap = self.snapshot.sheets.get(sheet).ok_or_else(String::new)?;
        let general = omasheet_omx::colfmt::GENERAL;
        let mut columns = Vec::new();
        for column in cols.iter().filter_map(|&c| snap.columns.get(c)) {
            let ty = type_spec(&column.ty).map_or(S::Any, |(ty, _)| ty);
            if ty == S::Any {
                continue;
            }
            if !takes_general(ty) {
                columns.push((column.name.clone(), ty, None));
                continue;
            }
            // The unit its format names, with its flags, or else the one it
            // is shown or written in.
            let named = column.format.as_deref().unwrap_or("");
            let named = named.split(';').next().unwrap_or("").trim();
            let unit = [named, &column.unit, &column.inferred_unit]
                .into_iter()
                .find(|u| !u.is_empty() && !omasheet_omx::colfmt::is_general(u))
                .filter(|_| ty.is_quantity());
            let format = unit.map_or_else(|| general.to_string(), |u| format!("{u}; {general}"));
            let format = read_column_format(&column.name, ty, Some(&format))?;
            columns.push((column.name.clone(), ty, Some(format)));
        }
        let mut text = self.text.clone();
        for (name, ty, format) in &columns {
            let ast = parse_file(&text, 0, &mut Vec::new());
            let decl = self.sheet_decl(&ast, sheet).ok_or_else(String::new)?;
            if !decl.schema.iter().any(|l| &l.name == name) {
                text = retyped(&text, decl, name, Some(*ty));
            }
            // A type that takes no `general` keeps the format it has.
            if let Some(format) = format {
                let ast = parse_file(&text, 0, &mut Vec::new());
                let decl = self.sheet_decl(&ast, sheet).ok_or_else(String::new)?;
                let line = decl.schema.iter().find(|l| &l.name == name);
                let line = line.ok_or_else(String::new)?;
                text = reformatted(&text, line, format.as_ref());
            }
        }
        let before = self.text.clone();
        self.commit(text);
        let names: Vec<String> = columns.into_iter().map(|c| c.0).collect();
        self.offer_units(&before, sheet, &names);
        Ok(())
    }

    /// Whether `format` would be taken by columns `cols` of a sheet, as
    /// `set_column_format` would take it, with nothing changed: `Ok` for one
    /// that reads (or none), and what to write instead for one that does not.
    pub fn check_column_format(
        &self,
        sheet: usize,
        cols: &[usize],
        format: Option<&str>,
    ) -> Result<(), String> {
        let snap = self.snapshot.sheets.get(sheet).ok_or_else(String::new)?;
        for column in cols.iter().filter_map(|&c| snap.columns.get(c)) {
            let ty = type_spec(&column.ty).map_or(S::Any, |(ty, _)| ty);
            let found = read_column_format_of(column.declared, &column.name, ty, format)?;
            if !column.declared && found.is_some_and(|f| f != Format::General) {
                return Err(ONLY_GENERAL.into());
            }
        }
        Ok(())
    }

    /// Set the style of a column: its alignment and the markers of its
    /// header cell, which style every cell below.
    pub fn set_column_style(&mut self, sheet: usize, col: usize, style: CellStyle) -> bool {
        self.edit_grid(sheet, |grid| {
            if let Some(slot) = grid.col_style.get_mut(col) {
                // A width is not part of the style the caller gives.
                *slot = CellStyle {
                    width: slot.width,
                    ..style
                };
            }
        })
    }

    /// Set the width, in characters, of `count` columns from `first`: the
    /// length of their `---` in the file. 0 fits them to their cells.
    pub fn set_columns_width(
        &mut self,
        sheet: usize,
        first: usize,
        count: usize,
        width: u16,
    ) -> bool {
        self.edit_grid(sheet, |grid| {
            for slot in grid.col_style.iter_mut().skip(first).take(count) {
                slot.width = width;
            }
        })
    }

    /// Set the style of rows: the markers of their leftmost cells. A row
    /// whose leftmost cell is empty or a formula has no text to carry it.
    /// The alignment is a column's and is not taken from `style`.
    pub fn set_row_style(
        &mut self,
        sheet: usize,
        first: usize,
        count: usize,
        style: CellStyle,
    ) -> bool {
        self.edit_grid(sheet, |grid| {
            let end = (first + count).min(grid.rows.len());
            for (_, row) in grid.rows.iter_mut().take(end).skip(first) {
                if let Some(cell) = row.first_mut() {
                    *cell = rewrap(CellStyle::strip(cell).1, style);
                }
            }
        })
    }

    /// Insert `count` empty rows before row `at`.
    pub fn insert_rows(&mut self, sheet: usize, at: usize, count: usize) -> bool {
        let name = self.snapshot.sheets.get(sheet).map(|t| t.name.clone());
        let text = self.grid_edited(&self.text, sheet, |grid| {
            let at = at.min(grid.rows.len());
            for _ in 0..count {
                let blank = grid.blank_row();
                grid.rows.insert(at, (None, blank));
            }
        });
        let Some(text) = text else { return false };
        let name = name.unwrap_or_default();
        self.commit_following(text, &|t| {
            Some(match t {
                NoteTarget::Row(s, r) if *s == name && *r >= at => {
                    NoteTarget::Row(s.clone(), r + count)
                }
                NoteTarget::Cell(s, c, r) if *s == name && *r >= at => {
                    NoteTarget::Cell(s.clone(), c.clone(), r + count)
                }
                other => other.clone(),
            })
        })
    }

    /// Delete rows. A row that a formula picks by counting is still the row
    /// it was; a formula that reads a deleted row is left to be shown as an
    /// error.
    pub fn delete_rows(&mut self, sheet: usize, first: usize, count: usize) -> bool {
        let ast = self.ast();
        let n = self.sheet_decl(&ast, sheet).map_or(0, |d| d.rows.len());
        let end = first.saturating_add(count).min(n);
        if first >= end {
            return false;
        }
        let count = end - first;
        // Those that stay close up; those that go are past the end.
        let place: Vec<usize> = (0..n)
            .map(|k| match k {
                k if k < first => k,
                k if k < end => n - count + (k - first),
                k => k - count,
            })
            .collect();
        let followed = self.followed_to(sheet, true, &place, n - count);
        let name = self.snapshot.sheets.get(sheet).map(|t| t.name.clone());
        let text = self.grid_edited(&followed, sheet, |grid| {
            grid.rows.drain(first..end.min(grid.rows.len()));
        });
        let name = name.unwrap_or_default();
        let moved = |s: &String, r: usize| -> Option<usize> {
            match (*s == name, r) {
                (false, r) => Some(r),
                (true, r) if r < first => Some(r),
                (true, r) if r < end => None,
                (true, r) => Some(r - count),
            }
        };
        match text {
            Some(text) => self.commit_following(text, &|t| match t {
                NoteTarget::Row(s, r) => moved(s, *r).map(|r| NoteTarget::Row(s.clone(), r)),
                NoteTarget::Cell(s, c, r) => {
                    moved(s, *r).map(|r| NoteTarget::Cell(s.clone(), c.clone(), r))
                }
                other => Some(other.clone()),
            }),
            None => false,
        }
    }

    /// Delete `count` columns starting at `first`, with their cells or
    /// formulas and their type lines, in one undoable step. A sheet keeps at
    /// least one column, a computed one as readily as a data one. A column
    /// that a formula picks by counting is still the column it was; a
    /// formula that reads a deleted column is left to be shown as an error.
    pub fn delete_columns(
        &mut self,
        sheet: usize,
        first: usize,
        count: usize,
    ) -> Result<(), String> {
        let frame = self.frame_sheet(sheet);
        if !frame && let Some(why) = self.no_cells(sheet) {
            return Err(why);
        }
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        let n = snap.columns.len();
        if count == 0 || first + count > n {
            return Err("there is no such column".into());
        }
        if count == n {
            return Err("a sheet keeps at least one column".into());
        }
        if frame
            && snap.columns[first..first + count]
                .iter()
                .any(|c| c.formula.is_none())
        {
            return Err(format!(
                "view `{}` is read-only: only its formula columns can be deleted",
                snap.name
            ));
        }
        let gone = first..first + count;
        let kept = |k: &usize| !gone.contains(k);
        let name = |k: usize| snap.columns[k].name.clone();
        let names: Vec<String> = gone.clone().map(name).collect();
        let order: Vec<String> = (0..n).filter(kept).map(name).collect();
        // Those that stay close up; those that go are past the end.
        let place: Vec<usize> = (0..n)
            .map(|k| match k {
                k if k < first => k,
                k if gone.contains(&k) => n - count + (k - first),
                k => k - count,
            })
            .collect();
        let mut text = self.followed_to(sheet, false, &place, n - count);

        let ast = parse_file(&text, 0, &mut Vec::new());
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return Err("there is no such sheet".into());
        };
        // Whole lines to take out: type lines, and `Name := expression`.
        let line = |s: usize, e: usize| {
            let start = text[..s].rfind('\n').map_or(0, |k| k + 1);
            let end = text[e..].find('\n').map_or(text.len(), |k| e + k + 1);
            (start, end)
        };
        let schema = decl.schema.iter().filter(|l| names.contains(&l.name));
        let formulas = decl.computed.iter().filter(|c| names.contains(&c.name));
        let general = decl.general.iter().filter(|g| names.contains(&g.0));
        let mut cuts: Vec<(usize, usize)> = schema
            .map(|l| line(l.span.start as usize, l.span.end as usize))
            .chain(general.map(|g| line(g.1.start as usize, g.1.end as usize)))
            .chain(formulas.map(|c| line(c.span.start as usize, c.expr_span.end as usize)))
            .collect();
        cuts.sort_unstable();
        for (s, e) in cuts.into_iter().rev() {
            text.replace_range(s..e, "");
        }
        let text = if frame {
            text
        } else {
            let Some(text) = self.arranged(&text, sheet, &order) else {
                return Err("there is no such sheet".into());
            };
            text
        };
        let sheet_name = snap.name.clone();
        self.commit_following(text, &|t| match t {
            NoteTarget::Column(s, c) | NoteTarget::Cell(s, c, _)
                if *s == sheet_name && names.contains(c) =>
            {
                None
            }
            other => Some(other.clone()),
        });
        Ok(())
    }

    /// `text` with the columns of sheet `sheet` in the order of `order`,
    /// their names; a column of the header row that is not among them is
    /// taken out. The header row names every column, and the cells of a
    /// formula column are `*`.
    fn arranged(&self, text: &str, sheet: usize, order: &[String]) -> Option<String> {
        let ast = parse_file(text, 0, &mut Vec::new());
        let decl = self.sheet_decl(&ast, sheet)?;
        let formula = |name: &String| decl.computed.iter().any(|c| &c.name == name);
        let column = |name: &String| decl.header.iter().position(|h| &h.0 == name);

        let mut grid = Grid::of(decl);
        let pick = |cells: &[String]| -> Vec<String> {
            let cell = |name: &String| match column(name) {
                Some(k) => cells.get(k).cloned().unwrap_or_default(),
                None => FORMULA_CELL.to_string(),
            };
            order.iter().map(cell).collect()
        };
        for (_, row) in &mut grid.rows {
            // The row's markers stay on whatever is leftmost now.
            let style = row
                .first()
                .map_or(CellStyle::default(), |c| CellStyle::strip(c).0);
            if let Some(first) = row.first_mut() {
                *first = CellStyle::strip(first).1.to_string();
            }
            *row = pick(row);
            if let Some(first) = row.first_mut() {
                *first = rewrap(first, style);
            }
        }
        grid.col_style = order
            .iter()
            .map(|n| {
                column(n)
                    .and_then(|k| grid.col_style.get(k).copied())
                    .unwrap_or_default()
            })
            .collect();
        grid.header = order.to_vec();
        grid.formula = order.iter().map(formula).collect();
        Some(grid.write(decl, text))
    }

    /// Add an empty data column at the end of the header row.
    pub fn add_column(&mut self, sheet: usize, name: &str) -> Result<(), String> {
        if let Some(why) = self.no_cells(sheet) {
            return Err(why);
        }
        let name = valid_name(name)?.to_string();
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        if snap.columns.iter().any(|c| c.name == name) {
            return Err(format!(
                "sheet `{}` already has a column `{name}`",
                snap.name
            ));
        }
        // A formula column that the header row fails to name moves along one.
        let n = snap.columns.len();
        let ast = self.ast();
        let named = self.sheet_decl(&ast, sheet).map_or(n, |d| d.header.len());
        let place: Vec<usize> = (0..n).map(|k| if k < named { k } else { k + 1 }).collect();
        let followed = self.followed_to(sheet, false, &place, n + 1);
        let text = self.grid_edited(&followed, sheet, |grid| {
            // A lone column written without outer pipes stored its empty
            // cells as `""`.
            if grid.header.len() == 1 {
                for (_, row) in &mut grid.rows {
                    if row[0] == "\"\"" {
                        row[0].clear();
                    }
                }
            }
            grid.header.push(name);
            grid.col_style.push(CellStyle::default());
            grid.formula.push(false);
            for (_, row) in &mut grid.rows {
                row.push(String::new());
            }
        });
        if let Some(text) = text {
            self.commit(text);
        }
        Ok(())
    }

    /// Rename a column, and every reference to it, in one undoable step.
    pub fn rename_column(&mut self, sheet: usize, col: usize, name: &str) -> Result<(), String> {
        // A decorator on a view is the file's own text, and is renamed as any
        // formula column is; the view's data columns are its file's.
        if let Some(why) = self.read_only_cell(sheet, col) {
            return Err(why);
        }
        let new = valid_name(name)?.to_string();
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        let Some(old) = snap.columns.get(col).map(|c| c.name.clone()) else {
            return Err("there is no such column".into());
        };
        if new == old {
            return Ok(());
        }
        if snap.columns.iter().any(|c| c.name == new) {
            return Err(format!(
                "sheet `{}` already has a column `{new}`",
                snap.name
            ));
        }
        // A built-in constant is no obstacle: a column may be named `G`, and
        // a formula that reads the constant is caught below.
        let taken = self
            .snapshot
            .consts
            .iter()
            .any(|c| !c.builtin && c.name == new)
            || self.snapshot.sheets.iter().any(|t| t.name == new);
        if taken {
            return Err(format!("`{new}` is already a constant or a sheet"));
        }
        let ast = self.ast();
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return Err("there is no such sheet".into());
        };

        // The declaration: the header cell or `Name :=`, and its type line.
        let header = decl.header.iter().filter(|h| h.0 == old).map(|h| h.1);
        let computed = decl.computed.iter().filter(|c| c.name == old);
        let schema = decl.schema.iter().filter(|l| l.name == old);
        let mut spans: Vec<Span> = header
            .chain(computed.map(|c| c.span))
            .chain(schema.map(|l| l.span))
            .chain(decl.general.iter().filter(|g| g.0 == old).map(|g| g.1))
            .collect();
        // Every place a formula names this column, as the checker resolved it.
        let (program, _) = compile(&self.text, 0);
        let column = program
            .sheets
            .iter()
            .position(|t| t.name == decl.name)
            .and_then(|t| {
                Some((
                    t,
                    program.sheets[t].cols.iter().position(|c| c.name == old)?,
                ))
            });
        let uses = |p: &omasheet_omx::Program| {
            let mut found: Vec<Span> = Vec::new();
            if let Some((t, c)) = column {
                let refs = p.col_refs.iter().filter(|r| (r.1, r.2) == (t, c));
                for r in refs {
                    if !found.contains(&r.0) {
                        found.push(r.0);
                    }
                }
            }
            found
        };
        let before = uses(&program);
        spans.extend(before.iter().copied());
        let mut starts: Vec<usize> = spans
            .iter()
            .map(|s| s.start as usize)
            .filter(|s| self.text[*s..].starts_with(&old))
            .collect();
        starts.sort_unstable();
        starts.dedup();
        if starts.is_empty() {
            return Err(format!("column `{old}` cannot be renamed"));
        }
        let mut text = self.text.clone();
        let mut touched: Vec<&str> = Vec::new();
        for &s in starts.iter().rev() {
            let owner = ast.sheets.iter().rfind(|t| t.span.start as usize <= s);
            if let Some(t) = owner.filter(|t| !touched.contains(&t.name.as_str())) {
                touched.push(&t.name);
            }
            text.replace_range(s..s + old.len(), &new);
        }
        // The new name must not be one that a formula already reads as
        // something else, or that formula would silently change meaning.
        if uses(&compile(&text, 0).0).len() != before.len() {
            return Err(format!(
                "renaming to `{new}` would change what a formula refers to"
            ));
        }
        // Line the changed sheets up again.
        // A width is what the file said before the rename: a column that
        // fitted its cells still does, and is not now read as set.
        let before_ast = self.ast();
        for name in touched {
            let ast = parse_file(&text, 0, &mut Vec::new());
            if let Some(decl) = ast.sheets.iter().find(|t| t.name == name) {
                let mut grid = Grid::of(decl);
                if let Some(old) = before_ast.sheets.iter().find(|t| t.name == name) {
                    for (slot, was) in grid.col_style.iter_mut().zip(&old.col_styles) {
                        slot.width = was.width;
                    }
                }
                text = grid.write(decl, &text);
            }
        }
        let sheet_name = self.snapshot.sheets[sheet].name.clone();
        self.commit_following(text, &|t| match t {
            NoteTarget::Column(s, c) if *s == sheet_name && *c == old => {
                Some(NoteTarget::Column(s.clone(), new.clone()))
            }
            NoteTarget::Cell(s, c, r) if *s == sheet_name && *c == old => {
                Some(NoteTarget::Cell(s.clone(), new.clone(), *r))
            }
            other => Some(other.clone()),
        });
        Ok(())
    }

    /// The text with every row or column of sheet `sheet` that a formula
    /// picks by counting still the one it was, once they are rearranged so
    /// that the k-th is `order[k]`.
    fn followed(&self, sheet: usize, rows: bool, order: &[usize]) -> String {
        let mut place = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            place[old] = new;
        }
        self.followed_to(sheet, rows, &place, order.len())
    }

    /// The same, for the k-th going to `place[k]` of `count` in all: more
    /// than there were, when some are being added.
    fn followed_to(&self, sheet: usize, rows: bool, place: &[usize], count: usize) -> String {
        let ast = self.ast();
        let name = self.snapshot.sheets.get(sheet).map(|t| t.name.as_str());
        let Some(t) = ast
            .sheets
            .iter()
            .position(|t| Some(t.name.as_str()) == name)
        else {
            return self.text.clone();
        };
        let edits = follow_move(&ast, &self.text, t, rows, place, count);
        rewritten(&self.text, &ast, edits)
    }

    /// Make the steps taken since there were `mark` to undo into one.
    fn squash(&mut self, mark: usize) {
        self.undo.truncate(mark + 1);
    }

    /// Add an empty data column as column `at`, in one undoable step.
    pub fn insert_column(&mut self, sheet: usize, at: usize, name: &str) -> Result<(), String> {
        if let Some(why) = self.no_cells(sheet) {
            return Err(why);
        }
        let mark = self.undo.len();
        let ast = self.ast();
        let named = self.sheet_decl(&ast, sheet).map(|d| d.header.len());
        self.add_column(sheet, name)?;
        // It was put at the end of the header row.
        let last = self.snapshot.sheets[sheet].columns.len() - 1;
        let from = named.unwrap_or(last).min(last);
        self.move_columns(sheet, from, 1, at.min(last))?;
        self.squash(mark);
        Ok(())
    }

    /// Add `Name := expression` as column `at`, in one undoable step.
    pub fn insert_computed(
        &mut self,
        sheet: usize,
        at: usize,
        name: &str,
        expr: &str,
    ) -> Result<(), String> {
        let mark = self.undo.len();
        self.add_computed(sheet, name, expr)?;
        let last = self.snapshot.sheets[sheet].columns.len() - 1;
        // A file's own columns keep the file's order, and a formula column
        // of a view stands where it is put, among them or after them.
        if self.no_cells(sheet).is_none() || self.frame_sheet(sheet) {
            self.move_columns(sheet, last, 1, at.min(last))?;
        }
        self.squash(mark);
        Ok(())
    }

    /// Move `count` rows starting at `first` so that the first of them
    /// becomes row `to`, in one undoable step. The rows keep their cells.
    /// A row that a formula picks by counting is still the row it was: a
    /// cell's `*-1` is counted again, and so is a number anywhere in the
    /// file. A formula column goes on reading the row before, in the new
    /// order.
    pub fn move_rows(
        &mut self,
        sheet: usize,
        first: usize,
        count: usize,
        to: usize,
    ) -> Result<(), String> {
        if let Some(why) = self.no_cells(sheet) {
            return Err(why);
        }
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        let n = snap.rows.len();
        if count == 0 || first + count > n || to + count > n {
            return Err("there is no such row".into());
        }
        if to == first {
            return Ok(());
        }
        let mut order: Vec<usize> = (0..n).collect();
        let block: Vec<usize> = order.drain(first..first + count).collect();
        order.splice(to..to, block);
        let followed = self.followed(sheet, true, &order);
        let text = self.grid_edited(&followed, sheet, |grid| {
            // Each line of the sheet keeps its place and takes the cells of
            // the row that now belongs there.
            let cells: Vec<Vec<String>> = grid.rows.iter().map(|(_, row)| row.clone()).collect();
            for (slot, &from) in grid.rows.iter_mut().zip(&order) {
                if let Some(row) = cells.get(from) {
                    slot.1 = row.clone();
                }
            }
        });
        if let Some(text) = text {
            self.commit(text);
        }
        Ok(())
    }

    /// Put the rows of a sheet in the order of column `col`, in one
    /// undoable step: the rows are rearranged in the text, as a sort in
    /// Excel rearranges them in the worksheet, and stay so once the sort is
    /// done with. The order is the `sort` stage's: ties keep the order they
    /// came in, and an empty cell is smallest, so first ascending and last
    /// descending (D95). A formula that picks a row by counting is
    /// followed, as it is by [`Document::move_rows`].
    pub fn sort_rows(&mut self, sheet: usize, col: usize, desc: bool) -> Result<(), String> {
        match self.snapshot.sheets.get(sheet) {
            Some(t) if t.grouped => return self.sort_table(sheet, col, desc),
            Some(t) if t.view.is_some() => return self.sort_view(sheet, col, desc),
            Some(t) if t.source.is_some() => return self.sort_table(sheet, col, desc),
            _ => {}
        }
        if let Some(why) = self.no_cells(sheet) {
            return Err(why);
        }
        if self.has_blocks(sheet) {
            return Err(BLOCKS_NO_SORT.into());
        }
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        if col >= snap.columns.len() {
            return Err("there is no such column".into());
        }
        let mut order: Vec<usize> = (0..snap.rows.len()).collect();
        order.sort_by(|&a, &b| {
            let o = crate::value::sort_order(&snap.rows[a][col].value, &snap.rows[b][col].value)
                .unwrap_or(Ordering::Equal);
            if desc { o.reverse() } else { o }
        });
        if order.iter().enumerate().all(|(k, &from)| k == from) {
            return Ok(());
        }
        let followed = self.followed(sheet, true, &order);
        let text = self.grid_edited(&followed, sheet, |grid| {
            let cells: Vec<Vec<String>> = grid.rows.iter().map(|(_, row)| row.clone()).collect();
            for (slot, &from) in grid.rows.iter_mut().zip(&order) {
                if let Some(row) = cells.get(from) {
                    slot.1 = row.clone();
                }
            }
        });
        if let Some(text) = text {
            self.commit(text);
        }
        Ok(())
    }

    /// The rows of sheet `sheet` a filter shows, in the grid's order: those
    /// each filtered column's expression is true of, `*` in it being the
    /// row's cell in that column (filter-by-expression D160). A filter is
    /// the grid's view of a sheet, so it changes nothing. A table's is
    /// answered by Polars over the column where it lowers (D162). The
    /// first expression that fails is the answer instead, as
    /// `Column: why`.
    pub fn shown_rows(
        &self,
        sheet: usize,
        filters: &[(String, String)],
    ) -> Result<Vec<usize>, String> {
        let job = self.filter_job(sheet, filters)?;
        match job.run() {
            Some(rows) => Ok(rows),
            None => self.shown_rows_here(sheet, filters),
        }
    }

    /// [`Document::shown_rows`] as a job, for a worker to
    /// [`FilterJob::run`]: each column's filter checked and lowered here,
    /// and answered here where it does not lower. The first that fails is
    /// the answer instead, as `Column: why`.
    pub fn filter_job(
        &self,
        sheet: usize,
        filters: &[(String, String)],
    ) -> Result<FilterJob, String> {
        let mut job = FilterJob {
            rows: 0,
            masks: Vec::new(),
            plans: Vec::new(),
            order: None,
        };
        let Some(t) = self.snapshot.sheets.get(sheet) else {
            return Ok(job);
        };
        job.rows = t.nrows;
        job.order = self
            .orders
            .get(&t.name)
            .filter(|o| o.len() == t.nrows)
            .cloned();
        let Some(engine) = self.engine.as_ref() else {
            return Ok(job);
        };
        for (name, text) in filters.iter().filter(|(_, text)| !text.trim().is_empty()) {
            let Some(c) = t.columns.iter().position(|c| &c.name == name) else {
                continue;
            };
            let node = omasheet_omx::check::compile_filter(engine.program(), sheet, c, text)
                .map_err(|d| format!("{name}: {}", said(&d[0])))?;
            match engine.filter_plan(sheet, &node) {
                Some(plan) => job.plans.push(plan),
                None => {
                    let mask = engine
                        .filter_mask(sheet, &node)
                        .map_err(|why| format!("{name}: {why}"))?;
                    if mask.len() != t.nrows {
                        return Err(format!("{name}: the filter did not cover the sheet's rows"));
                    }
                    job.masks.push(mask);
                }
            }
        }
        Ok(job)
    }

    /// [`Document::shown_rows`] answered here alone, each filter lowered
    /// where it can be and otherwise a row at a time.
    fn shown_rows_here(
        &self,
        sheet: usize,
        filters: &[(String, String)],
    ) -> Result<Vec<usize>, String> {
        let Some(t) = self.snapshot.sheets.get(sheet) else {
            return Ok(Vec::new());
        };
        let n = t.nrows;
        let Some(engine) = self.engine.as_ref() else {
            return Ok((0..n).collect());
        };
        let mut keep = vec![true; n];
        for (name, text) in filters.iter().filter(|(_, text)| !text.trim().is_empty()) {
            let Some(c) = t.columns.iter().position(|c| &c.name == name) else {
                continue;
            };
            let node = omasheet_omx::check::compile_filter(engine.program(), sheet, c, text)
                .map_err(|d| format!("{name}: {}", said(&d[0])))?;
            let mask = engine
                .filter_mask(sheet, &node)
                .map_err(|why| format!("{name}: {why}"))?;
            if mask.len() != n {
                return Err(format!("{name}: the filter did not cover the sheet's rows"));
            }
            for (k, m) in keep.iter_mut().zip(mask) {
                *k &= m;
            }
        }
        let order = self.orders.get(&t.name).filter(|o| o.len() == n);
        Ok((0..n)
            .filter(|&p| keep[order.map_or(p, |o| o[p])])
            .collect())
    }

    /// Whether `text` is a filter column `col` of sheet `sheet` takes:
    /// checked, and no row read (filter-by-expression D172). `Err` says
    /// what is wrong with it, as the popup shows it.
    pub fn check_filter(&self, sheet: usize, col: usize, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let Some(engine) = self.engine.as_ref() else {
            return Ok(());
        };
        omasheet_omx::check::compile_filter(engine.program(), sheet, col, text)
            .map(|_| ())
            .map_err(|d| said(&d[0]))
    }

    /// A sheet calculated from an expression is sorted by its expression:
    /// it comes to end in `|> sort(Column)`, or `|> sort(Column, desc)`, in
    /// place of a sort it ended in already. So the sort is written and
    /// saved, as a sheet of its own rows is by rearranging them.
    fn sort_view(&mut self, sheet: usize, col: usize, desc: bool) -> Result<(), String> {
        let Some(t) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        let (Some(view), Some(column)) = (t.view.clone(), t.columns.get(col)) else {
            return Err("there is no such column".into());
        };
        let name = column.name.clone();
        let base = without_last_sort(&view);
        let dir = if desc { ", desc" } else { "" };
        let expr = format!("{base} |> sort({name}{dir})");
        if expr == view {
            return Ok(());
        }
        if self.set_sheet_formula(sheet, &expr) {
            Ok(())
        } else {
            Err("the sheet cannot be sorted".into())
        }
    }

    /// A table is sorted in the grid alone: its rows are its file's, which
    /// is never written. The rows are put in order from the order they are
    /// shown in, so ties keep that order and two sorts compose.
    fn sort_table(&mut self, sheet: usize, col: usize, desc: bool) -> Result<(), String> {
        let Some(t) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        if col >= t.columns.len() {
            return Err("there is no such column".into());
        }
        let shown = self
            .order_by_polars(sheet, col, desc)
            .unwrap_or_else(|| self.order_by_values(sheet, col, desc));
        self.put_in_order(sheet, shown)
    }

    /// [`Document::sort_rows`] of a table, as a job for a worker to
    /// [`SortJob::run`] and then [`Document::finish_sort`]: the column, in
    /// the order shown. `None` where the sheet is not a table or Polars
    /// does not hold the column, and `sort_rows` sorts it here.
    pub fn sort_job(&self, sheet: usize, col: usize, desc: bool) -> Option<SortJob> {
        let t = self.snapshot.sheets.get(sheet)?;
        t.source.as_ref()?;
        let column = self.engine.as_ref()?.frame_column(sheet, col)?;
        let n = t.nrows;
        if column.len() != n {
            return None;
        }
        let series = column.as_materialized_series();
        let before = self.orders.get(&t.name).filter(|o| o.len() == n).cloned();
        let shown = match &before {
            Some(order) => {
                let idx: Vec<polars::prelude::IdxSize> = order
                    .iter()
                    .map(|&r| r as polars::prelude::IdxSize)
                    .collect();
                series.take_slice(&idx).ok()?
            }
            None => series.clone(),
        };
        Some(SortJob {
            sheet,
            col,
            desc,
            shown,
            before,
        })
    }

    /// Put a table in the order a [`SortJob`] found, `shown`: unless the
    /// table has changed since the job was made, and then it is sorted
    /// here, as [`Document::sort_rows`] would.
    pub fn finish_sort(&mut self, job: SortJob, shown: Vec<usize>) -> Result<(), String> {
        let current = self.snapshot.sheets.get(job.sheet).map(|t| {
            (
                t.nrows,
                self.orders
                    .get(&t.name)
                    .filter(|o| o.len() == t.nrows)
                    .cloned(),
            )
        });
        let unchanged = match current {
            Some((n, order)) => {
                n == shown.len()
                    && match (&order, &job.before) {
                        (None, None) => true,
                        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                        _ => false,
                    }
            }
            None => false,
        };
        if !unchanged {
            return self.sort_rows(job.sheet, job.col, job.desc);
        }
        self.put_in_order(job.sheet, shown)
    }

    /// Show a table's rows in the order `shown`, the places of the rows as
    /// they are shown now: one step to undo.
    fn put_in_order(&mut self, sheet: usize, shown: Vec<usize>) -> Result<(), String> {
        let t = &self.snapshot.sheets[sheet];
        let n = t.nrows;
        let before = self.orders.get(&t.name).filter(|o| o.len() == n);
        let order: Vec<usize> = match before {
            Some(before) => shown.iter().map(|&p| before[p]).collect(),
            None => shown.clone(),
        };
        // Already in this order: nothing to do, and no step to undo.
        if shown.iter().enumerate().all(|(k, &p)| k == p) {
            return Ok(());
        }
        let name = t.name.clone();
        let previous = Step {
            text: self.text.clone(),
            orders: self.orders.clone(),
            filters: self.filters.clone(),
        };
        self.push_step(previous);
        let rows = std::mem::take(&mut self.snapshot.sheets[sheet].rows);
        if !rows.is_empty() {
            let mut rows: Vec<Option<Vec<CellSnap>>> = rows.into_iter().map(Some).collect();
            self.snapshot.sheets[sheet].rows =
                shown.iter().filter_map(|&p| rows[p].take()).collect();
        }
        self.orders.insert(name, Arc::new(order));
        Ok(())
    }

    /// The rows of a table's sheet as shown, in the order column `col` puts
    /// them, by their place in what is shown now: a stable sort, so ties
    /// keep the order a sort before gave them. A Polars `arg_sort` of the
    /// column (D158), which orders as [`crate::value::sort_order`] does: an
    /// empty cell first ascending and last descending, a `NaN` greatest,
    /// text by its bytes. `None` where the column is not one Polars holds,
    /// for [`Document::order_by_values`] to sort.
    fn order_by_polars(&self, sheet: usize, col: usize, desc: bool) -> Option<Vec<usize>> {
        Some(self.sort_job(sheet, col, desc)?.run())
    }

    /// [`Document::order_by_polars`], a value at a time: for a column
    /// Polars does not hold, and the measure the other is held to.
    fn order_by_values(&self, sheet: usize, col: usize, desc: bool) -> Vec<usize> {
        let t = &self.snapshot.sheets[sheet];
        let paged: Vec<Value> = match t.paged {
            true => self
                .paged_column(sheet, col)
                .into_iter()
                .map(|(v, _)| v)
                .collect(),
            false => Vec::new(),
        };
        let value = |r: usize| match t.paged {
            true => &paged[r],
            false => &t.rows[r][col].value,
        };
        let mut shown: Vec<usize> = (0..t.nrows).collect();
        shown.sort_by(|&a, &b| {
            let o = crate::value::sort_order(value(a), value(b)).unwrap_or(Ordering::Equal);
            if desc { o.reverse() } else { o }
        });
        shown
    }

    /// Move `count` columns starting at `first` so that the first of them
    /// becomes column `to`, in one undoable step. Data columns and formula
    /// columns go anywhere among each other. A column that a formula picks
    /// by counting, from its own (`[*-1; *]`) or by number, is still the
    /// column it was.
    pub fn move_columns(
        &mut self,
        sheet: usize,
        first: usize,
        count: usize,
        to: usize,
    ) -> Result<(), String> {
        let frame = self.frame_sheet(sheet);
        if !frame && let Some(why) = self.no_cells(sheet) {
            return Err(why);
        }
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        let n = snap.columns.len();
        if count == 0 || first + count > n || to + count > n {
            return Err("there is no such column".into());
        }
        if to == first {
            return Ok(());
        }
        // A file's own columns stay in its order: only decorators move,
        // among them.
        if frame
            && snap.columns[first..first + count]
                .iter()
                .any(|c| c.formula.is_none())
        {
            return Err(format!(
                "view `{}` is read-only: only its formula columns can be moved",
                snap.name
            ));
        }
        let mut order: Vec<usize> = (0..n).collect();
        let block: Vec<usize> = order.drain(first..first + count).collect();
        order.splice(to..to, block);
        let names: Vec<String> = order
            .iter()
            .map(|&k| snap.columns[k].name.clone())
            .collect();

        let followed = self.followed(sheet, false, &order);
        let arranged = if frame {
            let moved: Vec<String> = names[to..to + count].to_vec();
            let after = names.get(to + count).cloned();
            let before = if to > 0 {
                Some(names[to - 1].clone())
            } else {
                None
            };
            self.decorators_moved(
                &followed,
                sheet,
                &moved,
                after.as_deref(),
                before.as_deref(),
            )
        } else {
            self.arranged(&followed, sheet, &names)
        };
        let Some(text) = arranged else {
            return Err("the columns cannot be moved".into());
        };
        self.commit(text);
        Ok(())
    }

    /// Whether `cols` are all decorators of a view of a file, the formula
    /// columns that are its own and take a type and a format as any does.
    fn decorators_only(&self, sheet: usize, cols: &[usize]) -> bool {
        self.frame_sheet(sheet)
            && self.snapshot.sheets.get(sheet).is_some_and(|t| {
                !cols.is_empty()
                    && cols
                        .iter()
                        .all(|&c| t.columns.get(c).is_some_and(|c| c.formula.is_some()))
            })
    }

    /// Whether `cols` are all columns of a view that its schema declares.
    fn declared_in_view(&self, sheet: usize, cols: &[usize]) -> bool {
        self.frame_sheet(sheet)
            && self.snapshot.sheets.get(sheet).is_some_and(|t| {
                !cols.is_empty()
                    && cols
                        .iter()
                        .all(|&c| t.columns.get(c).is_some_and(|c| c.declared))
            })
    }

    /// Whether sheet `sheet` is a view of a file, whose own columns are
    /// fixed and whose decorators are lines among its schema.
    fn frame_sheet(&self, sheet: usize) -> bool {
        self.snapshot
            .sheets
            .get(sheet)
            .is_some_and(|t| t.source.is_some() && t.view.is_none())
    }

    /// The lines of the columns of a view, as `(name, start, end)` whole
    /// lines of `text`: its schema lines and its `Name := expression` lines.
    fn column_lines(
        text: &str,
        decl: &omasheet_omx::file::SheetDecl,
    ) -> Vec<(String, usize, usize)> {
        let line = |s: usize, e: usize| {
            let start = text[..s].rfind('\n').map_or(0, |k| k + 1);
            let end = text[e..].find('\n').map_or(text.len(), |k| e + k + 1);
            (start, end)
        };
        let mut lines: Vec<(String, usize, usize)> = decl
            .schema
            .iter()
            .map(|l| {
                let (a, b) = line(l.span.start as usize, l.span.end as usize);
                (l.name.clone(), a, b)
            })
            .chain(decl.general.iter().map(|(name, span)| {
                let (a, b) = line(span.start as usize, span.end as usize);
                (name.clone(), a, b)
            }))
            .chain(decl.computed.iter().map(|c| {
                let (a, b) = line(c.span.start as usize, c.expr_span.end as usize);
                (c.name.clone(), a, b)
            }))
            .collect();
        lines.sort_by_key(|l| l.1);
        lines
    }

    /// `text` with the decorators `moved` taken out of their lines and put
    /// in again where they now stand: before the column `after`, or if it
    /// is none, after the column `before`.
    fn decorators_moved(
        &self,
        text: &str,
        sheet: usize,
        moved: &[String],
        after: Option<&str>,
        before: Option<&str>,
    ) -> Option<String> {
        let ast = parse_file(text, 0, &mut Vec::new());
        let decl = self.sheet_decl(&ast, sheet)?;
        let lines = Self::column_lines(text, decl);
        let mut taken = String::new();
        for name in moved {
            let (_, a, b) = lines.iter().find(|l| &l.0 == name)?;
            taken.push_str(&text[*a..*b]);
        }
        if !taken.ends_with('\n') {
            taken.push('\n');
        }
        let mut rest = text.to_string();
        let mut cuts: Vec<(usize, usize)> = moved
            .iter()
            .filter_map(|n| lines.iter().find(|l| &l.0 == n).map(|l| (l.1, l.2)))
            .collect();
        cuts.sort_unstable();
        for (a, b) in cuts.into_iter().rev() {
            rest.replace_range(a..b, "");
        }
        let ast = parse_file(&rest, 0, &mut Vec::new());
        let decl = self.sheet_decl(&ast, sheet)?;
        let lines = Self::column_lines(&rest, decl);
        let at = match (after, before) {
            (Some(n), _) => lines.iter().find(|l| l.0 == n)?.1,
            (None, Some(n)) => {
                let end = lines.iter().find(|l| l.0 == n)?.2;
                if end > 0 && !rest[..end].ends_with('\n') {
                    rest.insert(end, '\n');
                    end + 1
                } else {
                    end
                }
            }
            (None, None) => return None,
        };
        rest.insert_str(at, &taken);
        Some(rest)
    }

    /// Make column `col`, one of data, a formula column in the same place:
    /// its cells are given up for `expr`. It keeps its name, unless `name`
    /// is another. One step to undo, and nothing changed where it fails.
    pub fn set_column_as_formula(
        &mut self,
        sheet: usize,
        col: usize,
        name: &str,
        expr: &str,
    ) -> Result<(), String> {
        if let Some(why) = self.no_cells(sheet) {
            return Err(why);
        }
        let Some(snap) = self.snapshot.sheets.get(sheet) else {
            return Err("there is no such sheet".into());
        };
        let Some(column) = snap.columns.get(col) else {
            return Err("there is no such column".into());
        };
        if column.formula.is_some() {
            return Err("that column is already a formula".into());
        }
        let name = match name.trim() {
            "" => column.name.clone(),
            given => given.to_string(),
        };
        let n = snap.columns.len();
        let mut temp = String::from("Formula_");
        while snap.columns.iter().any(|c| c.name == temp) {
            temp.push('_');
        }
        let mark = self.undo.len();
        let done = (|| {
            // Alongside the data until it goes, so a sheet of one column
            // is never without one.
            self.add_computed(sheet, &temp, expr)?;
            self.delete_columns(sheet, col, 1)?;
            self.rename_column(sheet, n - 1, &name)?;
            self.move_columns(sheet, n - 1, 1, col)
        })();
        match done {
            Ok(()) => {
                self.squash(mark);
                Ok(())
            }
            Err(why) => {
                while self.undo.len() > mark {
                    self.undo();
                }
                self.redo.clear();
                Err(why)
            }
        }
    }

    /// Add `Name := expression` to a sheet, as its last column: the header
    /// row names it, with `*` for its cells.
    pub fn add_computed(&mut self, sheet: usize, name: &str, expr: &str) -> Result<(), String> {
        // A sheet calculated from an expression takes no column; a view of
        // a file takes a decorator, a line after its schema.
        let file = self
            .snapshot
            .sheets
            .get(sheet)
            .is_some_and(|t| t.source.is_some() && t.view.is_none());
        if !file && let Some(why) = self.read_only(sheet) {
            return Err(why);
        }
        let name = valid_name(name)?.to_string();
        let expr = expr.trim().trim_start_matches('=').trim();
        if expr.is_empty() {
            return Err("a computed column needs an expression".into());
        }
        if file {
            if self.snapshot.sheets[sheet]
                .columns
                .iter()
                .any(|c| c.name == name)
            {
                return Err(format!(
                    "sheet `{}` already has a column `{name}`",
                    self.snapshot.sheets[sheet].name
                ));
            }
            let ast = self.ast();
            let Some(decl) = self.sheet_decl(&ast, sheet) else {
                return Err("there is no such sheet".into());
            };
            let end = self.sheet_body_end(decl);
            let gap = if decl.computed.is_empty() { "\n" } else { "" };
            // A table that names no columns shows the file's own; one
            // formula line would stand for them all, so they are named first.
            let schema = if decl.schema.is_empty() {
                schema_lines(&self.snapshot.sheets[sheet].columns, &plain_identifier)
                    .ok_or("the file's columns need names to be written down first")?
            } else {
                String::new()
            };
            let gap = if schema.is_empty() { gap } else { "\n" };
            let mut text = self.text.clone();
            let line = format!(
                "{gap}{schema}{gap2}{name} := {}\n",
                expr.replace('\n', " "),
                gap2 = if schema.is_empty() { "" } else { "\n" }
            );
            // A head on a line alone is closed, now it has lines under it.
            let close = match (decl.end_line, decl.source.is_some()) {
                (Some(_), _) => "",
                (None, true) => "\n=end view\n",
                (None, false) => "\n=end sheet\n",
            };
            let line = format!("{line}{close}");
            // The last line of the sheet may lack its newline.
            if end > 0 && !text[..end].ends_with('\n') {
                text.insert(end, '\n');
                text.insert_str(end + 1, &line);
            } else {
                text.insert_str(end, &line);
            }
            self.commit(text);
            return Ok(());
        }
        let Some(n) = self.snapshot.sheets.get(sheet).map(|t| t.columns.len()) else {
            return Err("there is no such sheet".into());
        };
        // A column counted from the end is one further from it.
        let place: Vec<usize> = (0..n).collect();
        let followed = self.followed_to(sheet, false, &place, n + 1);
        let ast = parse_file(&followed, 0, &mut Vec::new());
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return Err("there is no such sheet".into());
        };
        if self.snapshot.sheets[sheet]
            .columns
            .iter()
            .any(|c| c.name == name)
        {
            return Err(format!(
                "sheet `{}` already has a column `{name}`",
                decl.name
            ));
        }
        let mut grid = Grid::of(decl);
        // A lone column written without outer pipes stored its empty
        // cells as `""`.
        if grid.header.len() == 1 {
            for (_, row) in &mut grid.rows {
                if row[0] == "\"\"" {
                    row[0].clear();
                }
            }
        }
        grid.header.push(name.clone());
        grid.col_style.push(CellStyle::default());
        grid.formula.push(true);
        for (_, row) in &mut grid.rows {
            row.push(FORMULA_CELL.to_string());
        }
        let mut text = grid.write(decl, &followed);

        let ast = parse_file(&text, 0, &mut Vec::new());
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return Err("there is no such sheet".into());
        };
        let rows_end = decl
            .row_lines
            .last()
            .or(decl.separator_line.as_ref())
            .map_or(decl.header_line.end, |s| s.end) as usize;
        let computed_end = decl.computed.iter().map(|c| c.expr_span.end as usize).max();
        let (at, gap) = match computed_end {
            Some(end) if end > rows_end => (end, "\n"),
            _ => (rows_end, "\n\n"),
        };
        text.insert_str(at, &format!("{gap}{name} := {}", expr.replace('\n', " ")));
        self.commit(text);
        Ok(())
    }

    /// Change the expression of a computed column.
    /// The expression a sheet is calculated from, changed in place. One
    /// undoable step, as a column's formula is (D90).
    pub fn set_sheet_formula(&mut self, sheet: usize, expr: &str) -> bool {
        // A formula may be written over several lines, the file reading a
        // line that is indented as a continuation of the one above. So a
        // newline is kept, and what follows it is indented to say so.
        let expr = expr.trim().trim_start_matches(":=").trim();
        let expr = expr
            .lines()
            .map(str::trim)
            .collect::<Vec<&str>>()
            .join("\n    ");
        if expr.is_empty() {
            return false;
        }
        // Only a sheet that has one: a table's rows come from its file, and
        // a sheet of its own rows has them in the text.
        if self
            .snapshot
            .sheets
            .get(sheet)
            .is_none_or(|t| t.view.is_none())
        {
            return false;
        }
        let ast = self.ast();
        let Some(span) = self
            .sheet_decl(&ast, sheet)
            .and_then(|decl| decl.formula.as_ref())
            .map(|f| f.expr_span)
        else {
            return false;
        };
        let mut text = self.text.clone();
        text.replace_range(span.start as usize..span.end as usize, &expr);
        self.commit(text)
    }

    pub fn set_column_formula(&mut self, sheet: usize, col: usize, expr: &str) -> bool {
        // A decorator on a view takes its formula; only a sheet calculated
        // from an expression has none of its own.
        if self.read_only_cell(sheet, col).is_some() {
            return false;
        }
        // Written over several lines, the file reads an indented line as a
        // continuation of the one above, so the line breaks are kept.
        let expr = expr.trim().trim_start_matches('=').trim();
        let expr = expr
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<&str>>()
            .join("\n    ");
        if expr.is_empty() {
            return false;
        }
        let ast = self.ast();
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return false;
        };
        let Some(name) = self.snapshot.sheets[sheet]
            .columns
            .get(col)
            .map(|c| &c.name)
        else {
            return false;
        };
        let Some(cd) = decl.computed.iter().find(|c| &c.name == name) else {
            return false;
        };
        let mut text = self.text.clone();
        text.replace_range(
            cd.expr_span.start as usize..cd.expr_span.end as usize,
            &expr,
        );
        self.commit(text)
    }

    pub fn set_const(&mut self, index: usize, expr: &str) -> bool {
        let expr = expr
            .trim()
            .trim_start_matches('=')
            .trim()
            .replace('\n', " ");
        let ast = self.ast();
        let Some(name) = self
            .snapshot
            .consts
            .get(index)
            .filter(|c| !c.builtin)
            .map(|c| &c.name)
        else {
            return false;
        };
        let Some(cd) = ast.consts.iter().find(|c| &c.name == name) else {
            return false;
        };
        if expr.is_empty() {
            return false;
        }
        let mut text = self.text.clone();
        text.replace_range(
            cd.expr_span.start as usize..cd.expr_span.end as usize,
            &expr,
        );
        self.commit(text)
    }

    pub fn add_const(&mut self, name: &str, expr: &str) -> Result<(), String> {
        let name = valid_name(name)?.to_string();
        let expr = expr.trim().trim_start_matches('=').trim();
        if expr.is_empty() {
            return Err("a constant needs an expression".into());
        }
        if self.name_taken(&name) {
            return Err(format!("the name `{name}` is already used"));
        }
        // Constants go first, before the first sheet.
        let ast = self.ast();
        let at = ast
            .sheets
            .first()
            .map(|t| {
                self.text[..t.span.start as usize]
                    .rfind('\n')
                    .map_or(0, |i| i + 1)
            })
            .unwrap_or_else(|| self.end_at());
        let mut text = self.text.clone();
        text.insert_str(
            at,
            &format!("const {name} = {}\n\n", expr.replace('\n', " ")),
        );
        self.commit(text);
        Ok(())
    }

    /// Take constant `index` out of the file: its line. A formula that
    /// reads it is left to be shown as an error.
    pub fn delete_const(&mut self, index: usize) -> Result<(), String> {
        let Some(name) = self
            .snapshot
            .consts
            .get(index)
            .filter(|c| !c.builtin)
            .map(|c| c.name.clone())
        else {
            return Err("there is no such constant".into());
        };
        self.remove_consts(|n| n == name);
        Ok(())
    }

    /// Take every constant out of the file.
    pub fn delete_all_consts(&mut self) -> bool {
        self.remove_consts(|_| true)
    }

    fn remove_consts(&mut self, gone: impl Fn(&str) -> bool) -> bool {
        let ast = self.ast();
        let spans: Vec<(usize, usize)> = ast
            .consts
            .iter()
            .filter(|c| gone(&c.name))
            .map(|c| self.line_span(c.span.start as usize, c.span.end as usize))
            .collect();
        self.remove_spans(spans)
    }

    /// The whole lines from the one holding `start` to the one holding `end`.
    fn line_span(&self, start: usize, end: usize) -> (usize, usize) {
        let first = self.line_start(start);
        let last = self.text[end..]
            .find('\n')
            .map_or(self.text.len(), |i| end + i + 1);
        (first, last)
    }

    /// Take the lines out of the file, and the blank lines left standing
    /// where they were, at the top of the file or under another blank line.
    fn remove_spans(&mut self, mut spans: Vec<(usize, usize)>) -> bool {
        spans.sort();
        let mut text = self.text.clone();
        for (start, end) in spans.into_iter().rev() {
            text.replace_range(start..end, "");
            let at = start;
            let blank_before = text[..at].is_empty() || text[..at].ends_with("\n\n");
            if blank_before {
                while let Some(rest) = text[at..].split_inclusive('\n').next() {
                    if !rest.trim().is_empty() {
                        break;
                    }
                    text.replace_range(at..at + rest.len(), "");
                }
            }
        }
        self.commit(text)
    }

    /// Put a function of the file's own in, before the first sheet. `head`
    /// is how it is called, `Margin(revenue, cost)`, with or without `fn`
    /// before it, and `expr` what it stands for.
    pub fn add_function(&mut self, head: &str, expr: &str) -> Result<(), String> {
        let head = head.trim();
        let head = head.strip_prefix("fn ").unwrap_or(head).trim_start();
        let name_len = ident_len(head);
        let name = &head[..name_len];
        let rest = head[name_len..].trim();
        let params = rest
            .strip_prefix('(')
            .and_then(|r| r.strip_suffix(')'))
            .ok_or("write it as Name(a, b): a name, then its parameters in brackets")?;
        let params: Vec<&str> = params
            .split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        let name = valid_name(name)?.to_string();
        if let Some(bad) = params.iter().find(|p| ident_len(p) != p.len()) {
            return Err(format!("`{bad}` is not a valid parameter name"));
        }
        let expr = expr.trim().trim_start_matches('=').trim();
        if expr.is_empty() {
            return Err("a function needs an expression".into());
        }
        let taken = self.snapshot.funcs.iter().any(|f| f.name == name)
            || omasheet_omx::funcs::FUNCTIONS
                .iter()
                .any(|f| f.name == name)
            || self.snapshot.consts.iter().any(|c| c.name == name)
            || self.snapshot.sheets.iter().any(|t| t.name == name);
        if taken {
            return Err(format!("the name `{name}` is already used"));
        }
        let at = self
            .ast()
            .sheets
            .first()
            .map(|t| {
                self.text[..t.span.start as usize]
                    .rfind('\n')
                    .map_or(0, |i| i + 1)
            })
            .unwrap_or_else(|| self.end_at());
        let mut text = self.text.clone();
        text.insert_str(
            at,
            &format!(
                "fn {name}({}) = {}\n\n",
                params.join(", "),
                expr.replace('\n', " ")
            ),
        );
        // What does not read as an expression is not put in.
        let ast = parse_file(&text, 0, &mut Vec::new());
        if !ast.funcs.iter().any(|f| f.name == name && f.expr.is_some()) {
            return Err("that is not an expression".into());
        }
        self.commit(text);
        Ok(())
    }

    /// Take the function `name` of the file out: its line and the comment
    /// above it. A formula that calls it is left to be shown as an error.
    pub fn delete_function(&mut self, name: &str) -> Result<(), String> {
        let ast = self.ast();
        let Some(f) = ast.funcs.iter().find(|f| f.name == name) else {
            return Err(format!("there is no function `{name}` in this file"));
        };
        let (mut start, end) = self.line_span(f.span.start as usize, f.span.end as usize);
        // The comment lines directly above are its description.
        while start > 0 {
            let before = &self.text[..start - 1];
            let line_at = before.rfind('\n').map_or(0, |i| i + 1);
            if !before[line_at..].trim_start().starts_with("//") {
                break;
            }
            start = line_at;
        }
        self.remove_spans(vec![(start, end)]);
        Ok(())
    }

    /// Append a new sheet with one empty row.
    pub fn add_sheet(&mut self, name: &str, formula: Option<&str>) -> Result<(), String> {
        self.insert_sheet(usize::MAX, name, formula)
    }

    /// Put a new sheet in before sheet `at`, or last if there is none
    /// there. It goes above the comment written over that sheet.
    pub fn insert_sheet(
        &mut self,
        at: usize,
        name: &str,
        formula: Option<&str>,
    ) -> Result<(), String> {
        let name = valid_name(name)?.to_string();
        // A sheet calculated from an expression has no grid of its own:
        // its rows are the view the expression gives (D90).
        let block = match formula.map(str::trim).filter(|f| !f.is_empty()) {
            Some(formula) => format!("=sheet {name} := {formula}\n"),
            None => format!(
                "=sheet {name}\n\n| A   | B   | C   | D   | E   |\n| --- | --- | --- | --- | --- |\n|     |     |     |     |     |\n|     |     |     |     |     |\n|     |     |     |     |     |\n\n=end sheet\n"
            ),
        };
        self.insert_block(at, &name, block)
    }

    /// Put in before sheet `at`, or last if there is none there, a sheet
    /// called `name` written out in full as `block`: its declaration, its
    /// schema, its grid and its formulas. It is refused if it does not
    /// read as a file would.
    pub fn insert_sheet_source(
        &mut self,
        at: usize,
        name: &str,
        block: &str,
    ) -> Result<(), String> {
        let name = valid_name(name)?.to_string();
        let mut sources = omasheet_omx::Sources::new();
        let src = sources.add("sheet", block);
        let (_, diags) = omasheet_omx::compile(block, src);
        if let Some(d) = diags.first() {
            return Err(sources.render(d));
        }
        self.insert_block(at, &name, format!("{}\n", block.trim_end()))
    }

    /// Put in before sheet `at` a view of the Parquet or CSV file at
    /// `path`. Its columns are written as schema lines, named by `naming`
    /// from the file's own, so that other sheets can refer to them: a
    /// view with none has no columns until it is read, and a formula
    /// naming one is refused.
    pub fn insert_view(
        &mut self,
        at: usize,
        name: &str,
        path: &str,
        naming: impl Fn(&str) -> String,
    ) -> Result<(), String> {
        let name = valid_name(name)?.to_string();
        let path = path.trim();
        if path.is_empty() {
            return Err("choose a file".into());
        }
        if path.contains('\'') || path.contains('\n') {
            return Err("the file name cannot hold a quote or a line break".into());
        }
        let block = format!("=view {name} := dataframe['{path}']\n");
        let mut result = Ok(());
        self.as_one(|doc| {
            result = doc.insert_block(at, &name, block.clone());
            if result.is_err() {
                return;
            }
            let Some(sheet) = doc.snapshot.sheets.iter().find(|t| t.name == name) else {
                return;
            };
            let Some(lines) = schema_lines(&sheet.columns, &naming) else {
                return;
            };
            if !lines.is_empty() {
                let text =
                    doc.text
                        .replacen(&block, &format!("{block}\n{lines}\n\n=end view\n"), 1);
                doc.commit(text);
            }
        });
        result
    }

    fn insert_block(&mut self, at: usize, name: &str, block: String) -> Result<(), String> {
        if self.name_taken(name) {
            return Err(format!("the name `{name}` is already used"));
        }
        let ast = self.ast();
        let text = match self.sheet_decl(&ast, at) {
            Some(decl) => {
                let start = self.line_start(decl.span.start as usize);
                let start = self.over_sheet(&self.text, start, &decl.name);
                format!("{}{block}\n{}", &self.text[..start], &self.text[start..])
            }
            None => {
                let end = self.end_at();
                let mut text = self.text[..end].trim_end().to_string();
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                let tail = &self.text[end..];
                let gap = if tail.is_empty() { "" } else { "\n" };
                format!("{text}{block}{gap}{tail}")
            }
        };
        self.commit(text);
        Ok(())
    }

    /// Where what is new at the end of the file goes: the end, or over the
    /// `=report` line, as the report is kept last.
    fn end_at(&self) -> usize {
        self.ast().report.map_or(self.text.len(), |r| {
            let head = self.text[..r.body.start].trim_end();
            head.rfind('\n').map_or(0, |i| i + 1)
        })
    }

    /// Whether a constant, a sheet or a plot has the name.
    fn name_taken(&self, name: &str) -> bool {
        self.snapshot.consts.iter().any(|c| c.name == name)
            || self.snapshot.sheets.iter().any(|t| t.name == name)
            || self.ast().plots.iter().any(|p| p.name == name)
    }

    /// Put a plot at the end of the file: its kind, one of
    /// `line, bar, pie, candle`, and the expression that gives its sheet.
    pub fn add_plot(&mut self, name: &str, kind: &str, data: &str) -> Result<(), String> {
        let name = valid_name(name)?.to_string();
        let (kind, data) = (kind.trim(), data.trim());
        plot_control_ok("type", kind)?;
        plot_control_ok("data", data)?;
        let block = format!("=plot {name}\n\ntype: {kind}\ndata: {data}\n\n=end plot\n");
        // A `data` that does not give a sheet is not kept.
        let before = compile(&self.text, 0).1.len();
        let candidate = format!("{}\n\n{block}", self.text.trim_end());
        let (_, after) = compile(&candidate, 0);
        if after.len() > before {
            return Err(after
                .first()
                .map_or_else(String::new, |d| d.message.clone()));
        }
        // A new plot starts with one column of values, the first of numbers
        // past its labels: more are added in its settings.
        let mut done = Ok(());
        self.as_one(|doc| {
            done = doc.insert_block(usize::MAX, &name, block);
            if done.is_err() {
                return;
            }
            let x = doc.plot_columns(&name).into_iter().next();
            let values: Vec<String> = doc
                .plot_numeric_columns(&name)
                .into_iter()
                .filter(|c| Some(c) != x.as_ref())
                .collect();
            if values.len() > 1 {
                let _ = doc.set_plot_control(&name, "y", Some(&values[0]));
            }
        });
        done
    }

    /// The lines of a plot: from the one with its name to the end of its
    /// last, and with the comment lines above it.
    fn plot_lines(&self, decl: &PlotDecl) -> (usize, usize) {
        let (mut start, end) =
            self.line_span(decl.span.start as usize, decl.end.min(self.text.len()));
        while start > 0 {
            let above = self.line_start(start - 1);
            if !self.text[above..start].starts_with("//") {
                break;
            }
            start = above;
        }
        (start, end)
    }

    /// The controls of plot `name`, as written: each key and its value.
    pub fn plot_controls(&self, name: &str) -> Option<Vec<(String, String)>> {
        let ast = self.ast();
        let decl = ast.plots.iter().find(|p| p.name == name)?;
        Some(
            decl.controls
                .iter()
                .map(|c| (c.key.clone(), c.value.clone()))
                .collect(),
        )
    }

    /// The columns of the sheet plot `name` is drawn from.
    pub fn plot_columns(&self, name: &str) -> Vec<String> {
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };
        let program = engine.program();
        crate::plot::find(program, name)
            .map(|p| crate::plot::columns(engine, program, p))
            .unwrap_or_default()
    }

    /// Which of those columns the plot shows.
    pub fn plot_drawn_columns(&self, name: &str) -> Vec<String> {
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };
        let program = engine.program();
        crate::plot::find(program, name)
            .map(|p| crate::plot::drawn_columns(engine, program, p))
            .unwrap_or_default()
    }

    /// Which of those columns hold numbers, for a plot's values.
    pub fn plot_numeric_columns(&self, name: &str) -> Vec<String> {
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };
        let program = engine.program();
        crate::plot::find(program, name)
            .map(|p| crate::plot::numeric_columns(engine, program, p))
            .unwrap_or_default()
    }

    /// Which of those columns hold colors, for a plot's marks.
    pub fn plot_color_columns(&self, name: &str) -> Vec<String> {
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };
        let program = engine.program();
        crate::plot::find(program, name)
            .map(|p| crate::plot::color_columns(engine, program, p))
            .unwrap_or_default()
    }

    /// The column of points whose altitudes a contour plot can take, or "".
    pub fn plot_altitude_column(&self, name: &str) -> String {
        let Some(engine) = self.engine.as_ref() else {
            return String::new();
        };
        let program = engine.program();
        crate::plot::find(program, name)
            .map(|p| crate::plot::altitude_column(engine, program, p))
            .unwrap_or_default()
    }

    /// Which of those columns hold GPS points, for a contour plot's `x`.
    pub fn plot_point_columns(&self, name: &str) -> Vec<String> {
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };
        let program = engine.program();
        crate::plot::find(program, name)
            .map(|p| crate::plot::point_columns(engine, program, p))
            .unwrap_or_default()
    }

    /// Which of those columns have a unit to show.
    pub fn plot_unit_columns(&self, name: &str) -> Vec<String> {
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };
        let program = engine.program();
        crate::plot::find(program, name)
            .map(|p| crate::plot::unit_columns(engine, program, p))
            .unwrap_or_default()
    }

    /// Whether the origin is in view of itself along `x` and `y` for plot `name`.
    pub fn plot_origin_in(&self, name: &str) -> (bool, bool) {
        let Some(engine) = self.engine.as_ref() else {
            return (false, false);
        };
        let program = engine.program();
        crate::plot::find(program, name)
            .map(|p| crate::plot::origin_in(engine, program, p))
            .unwrap_or_default()
    }

    /// Set control `key` of plot `name` to `value`, or take it out with
    /// `None` or an empty one. A value that makes the file worse is refused,
    /// with why.
    pub fn set_plot_control(
        &mut self,
        name: &str,
        key: &str,
        value: Option<&str>,
    ) -> Result<(), String> {
        let value = value.map(str::trim).filter(|v| !v.is_empty());
        if let Some(v) = value {
            plot_control_ok(key, v)?;
        } else if matches!(key, "type" | "data") {
            return Err(format!("a plot needs a `{key}`"));
        } else if !PLOT_KEYS.split(", ").any(|k| k == key) {
            return Err(format!("`{key}` is not a control of a plot"));
        }
        let ast = self.ast();
        let Some(decl) = ast.plots.iter().find(|p| p.name == name) else {
            return Err(format!("there is no plot `{name}`"));
        };
        let mut text = self.text.clone();
        match (decl.controls.iter().find(|c| c.key == key), value) {
            (Some(c), Some(v)) => {
                text.replace_range(c.value_span.start as usize..c.value_span.end as usize, v)
            }
            (Some(c), None) => {
                let (a, b) = self.line_span(c.key_span.start as usize, c.value_span.end as usize);
                text.replace_range(a..b, "");
            }
            (None, Some(v)) => {
                let last = decl
                    .controls
                    .last()
                    .map_or(decl.span.end as usize, |c| c.value_span.end as usize)
                    .max(decl.span.end as usize);
                let at = self.text[last..]
                    .find('\n')
                    .map_or(self.text.len(), |i| last + i + 1);
                let line = format!("{key}: {v}\n");
                if at == self.text.len() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.insert_str(at.min(text.len()), &line);
            }
            (None, None) => return Ok(()),
        }
        let before = compile(&self.text, 0).1.len();
        let (_, after) = compile(&text, 0);
        if after.len() > before {
            return Err(after
                .first()
                .map_or_else(|| "that is not a plot".to_string(), |d| d.message.clone()));
        }
        self.commit(text);
        Ok(())
    }

    /// Give plot `old` the name `new`.
    pub fn rename_plot(&mut self, old: &str, new: &str) -> Result<(), String> {
        let new = valid_name(new)?.to_string();
        if new == old {
            return Ok(());
        }
        let ast = self.ast();
        let Some(decl) = ast.plots.iter().find(|p| p.name == old) else {
            return Err(format!("there is no plot `{old}`"));
        };
        if self.name_taken(&new) {
            return Err(format!("the name `{new}` is already used"));
        }
        let mut text = self.text.clone();
        text.replace_range(decl.span.start as usize..decl.span.end as usize, &new);
        self.commit(text);
        Ok(())
    }

    /// Take plot `name` out of the file.
    pub fn delete_plot(&mut self, name: &str) -> Result<(), String> {
        let ast = self.ast();
        let Some(decl) = ast.plots.iter().find(|p| p.name == name) else {
            return Err(format!("there is no plot `{name}`"));
        };
        let (start, end) = self.plot_lines(decl);
        let mut text = self.text.clone();
        text.replace_range(start..end, "");
        // The blank lines left standing where it was, and none at the end.
        if text[..start].is_empty() || text[..start].ends_with("\n\n") {
            let blank = text[start..].len() - text[start..].trim_start_matches(['\n', '\r']).len();
            text.replace_range(start..start + blank, "");
        }
        if start >= text.len() {
            let kept = text.trim_end().len();
            text.truncate(kept);
            if !text.is_empty() {
                text.push('\n');
            }
        }
        self.commit(text);
        Ok(())
    }

    /// Where the line holding byte `at` starts.
    fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |k| k + 1)
    }

    /// The file a table sheet reads, as a path from where the document is
    /// kept; `None` for a sheet that is not a table over a file.
    pub fn table_file(&self, sheet: usize) -> Option<std::path::PathBuf> {
        let t = self.snapshot.sheets.get(sheet)?;
        if t.view.is_some() {
            return None;
        }
        let base = self.base.clone().unwrap_or_else(|| ".".into());
        Some(base.join(t.source.as_ref()?))
    }

    /// Put in place of table `sheet` the sheet `block`, as an import writes
    /// one, under the name the table had: its rows are then the document's
    /// own, to be edited. One undoable step. Refused for a table with a
    /// formula column, which an inline sheet would lose.
    pub fn copy_table_into_document(&mut self, sheet: usize, block: &str) -> Result<(), String> {
        if self.table_file(sheet).is_none() {
            return Err("only a table over a file can be copied into the document".into());
        }
        let ast = self.ast();
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return Err("there is no such sheet".into());
        };
        if !decl.computed.is_empty() {
            return Err(format!(
                "`{}` has formula columns, which would be lost: delete them first",
                decl.name
            ));
        }
        let (start, end) = self.sheet_lines(decl);
        let mut text = self.text.clone();
        text.replace_range(start..end, &format!("{}\n", block.trim_end()));
        self.commit(text);
        Ok(())
    }

    /// Give sheet `sheet` another name, in its own line and wherever a
    /// formula names it.
    pub fn rename_sheet(&mut self, sheet: usize, name: &str) -> Result<(), String> {
        let new = valid_name(name)?.to_string();
        let ast = self.ast();
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return Err("there is no such sheet".into());
        };
        let old = decl.name.clone();
        if new == old {
            return Ok(());
        }
        if self.name_taken(&new) {
            return Err(format!("the name `{new}` is already used"));
        }
        let mut spans = vec![decl.span];
        for (_, e) in formulas(&ast) {
            named(&e, &old, &mut spans);
        }
        let mut starts: Vec<usize> = spans
            .iter()
            .map(|s| s.start as usize)
            .filter(|s| self.text[*s..].starts_with(&old))
            .collect();
        starts.sort_unstable();
        starts.dedup();
        let mut text = self.text.clone();
        let mut touched: Vec<String> = Vec::new();
        for &s in starts.iter().rev() {
            let owner = ast.sheets.iter().rfind(|t| t.span.start as usize <= s);
            if let Some(t) = owner {
                let name = if t.name == old { &new } else { &t.name };
                if !touched.contains(name) {
                    touched.push(name.clone());
                }
            }
            text.replace_range(s..s + old.len(), &new);
        }
        // A formula must read what it read: a name that now means something
        // else, or nothing, is a rename not to make.
        // The notes follow the sheet, so they are not what is checked.
        let follow = |t: &NoteTarget| {
            let to = |s: &String| if *s == old { new.clone() } else { s.clone() };
            Some(match t {
                NoteTarget::File => NoteTarget::File,
                NoteTarget::Sheet(s) => NoteTarget::Sheet(to(s)),
                NoteTarget::Column(s, c) => NoteTarget::Column(to(s), c.clone()),
                NoteTarget::Row(s, r) => NoteTarget::Row(to(s), *r),
                NoteTarget::Cell(s, c, r) => NoteTarget::Cell(to(s), c.clone(), *r),
            })
        };
        if compile(&retarget_notes(&text, &follow), 0).1.len() != compile(&self.text, 0).1.len() {
            return Err(format!(
                "renaming to `{new}` would change what a formula refers to"
            ));
        }
        // Line the changed sheets up again.
        for name in touched {
            let ast = parse_file(&text, 0, &mut Vec::new());
            if let Some(decl) = ast.sheets.iter().find(|t| t.name == name) {
                text = Grid::of(decl).write(decl, &text);
            }
        }
        self.commit_following(text, &follow);
        Ok(())
    }

    /// Take sheet `sheet` out of the file: its line, its types, its rows
    /// and its formulas. A formula elsewhere that reads it is left to be
    /// shown as an error.
    pub fn delete_sheet(&mut self, sheet: usize) -> Result<(), String> {
        let ast = self.ast();
        let Some(decl) = self.sheet_decl(&ast, sheet) else {
            return Err("there is no such sheet".into());
        };
        let gone = decl.name.clone();
        let (start, mut end) = self.sheet_lines(decl);
        // The blank lines under it go with it.
        while let Some(rest) = self.text[end..].split_inclusive('\n').next() {
            if !rest.trim().is_empty() {
                break;
            }
            end += rest.len();
        }
        let mut text = format!("{}{}", &self.text[..start], &self.text[end..]);
        if end >= self.text.len() {
            text = text.trim_end().to_string();
            if !text.is_empty() {
                text.push('\n');
            }
        }
        // Its notes go with it.
        self.commit_following(text, &|t| match t.sheet() {
            Some(s) if s == gone => None,
            _ => Some(t.clone()),
        });
        Ok(())
    }

    /// Where a sheet's lines start, and end: its own line, its types, its
    /// rows and its formulas, up to the end of the last of them.
    fn sheet_lines(&self, decl: &SheetDecl) -> (usize, usize) {
        self.sheet_extent(decl, true)
    }

    /// Where a sheet's lines end, not counting its `=end sheet` line: where
    /// what is added to it goes.
    fn sheet_body_end(&self, decl: &SheetDecl) -> usize {
        self.sheet_extent(decl, false).1
    }

    fn sheet_extent(&self, decl: &SheetDecl, with_end: bool) -> (usize, usize) {
        let start = self.line_start(decl.span.start as usize);
        let ends = [decl.span, decl.header_line]
            .into_iter()
            .chain(decl.separator_line)
            .chain(decl.row_lines.iter().copied())
            .chain(decl.schema.iter().map(|l| l.span))
            .chain(decl.general.iter().map(|g| g.1))
            .chain(decl.computed.iter().map(|c| c.expr_span))
            .chain(decl.end_line.filter(|_| with_end));
        let last = ends.map(|s| s.end as usize).max().unwrap_or(start);
        let end = self.text[last..]
            .find('\n')
            .map_or(self.text.len(), |k| last + k + 1);
        (start, end)
    }

    /// Where what is written over the sheet `name` starts, from `start`, the
    /// start of its line: the `//` comment lines and the notes about it
    /// above it, with the blank lines between them. Blank lines above all
    /// of it stay where they are.
    fn over_sheet(&self, text: &str, start: usize, name: &str) -> usize {
        let ast = parse_file(text, 0, &mut Vec::new());
        let mut found = start;
        let mut probe = start;
        loop {
            // Skip the blank lines directly above.
            let mut gap = false;
            while probe > 0 {
                let above = text[..probe - 1].rfind('\n').map_or(0, |k| k + 1);
                if !text[above..probe].trim().is_empty() {
                    break;
                }
                probe = above;
                gap = true;
            }
            if probe == 0 {
                break;
            }
            let above = text[..probe - 1].rfind('\n').map_or(0, |k| k + 1);
            // A `//` line is the sheet's only when nothing lies between.
            if text[above..probe].trim().starts_with("//") && !gap {
                probe = above;
                found = above;
                continue;
            }
            // A note about the sheet: a one-liner, or the end of a block.
            let note = ast
                .notes
                .iter()
                .chain(&ast.prompts)
                .find(|n| (n.span.end as usize) > above && (n.span.end as usize) <= probe);
            match note {
                Some(n)
                    if NoteTarget::parse(&n.target).is_some_and(|t| t.sheet() == Some(name)) =>
                {
                    let first = text[..n.span.start as usize]
                        .rfind('\n')
                        .map_or(0, |k| k + 1);
                    probe = first;
                    found = first;
                }
                _ => break,
            }
        }
        found
    }

    /// Move sheet `from` to be sheet `to`, with the comment written over it.
    pub fn move_sheet(&mut self, from: usize, to: usize) -> Result<(), String> {
        let ast = self.ast();
        let Some(decl) = self.sheet_decl(&ast, from) else {
            return Err("there is no such sheet".into());
        };
        if from == to {
            return Ok(());
        }
        let (start, mut end) = self.sheet_lines(decl);
        let start = self.over_sheet(&self.text, start, &decl.name);
        let block = self.text[start..end].trim_end().to_string() + "\n";
        // The blank lines under it go with it.
        while let Some(rest) = self.text[end..].split_inclusive('\n').next() {
            if !rest.trim().is_empty() {
                break;
            }
            end += rest.len();
        }
        let rest = format!("{}{}", &self.text[..start], &self.text[end..]);
        let ast = parse_file(&rest, 0, &mut Vec::new());
        let text = match ast.sheets.get(to) {
            Some(next) => {
                let at = rest[..next.span.start as usize]
                    .rfind('\n')
                    .map_or(0, |k| k + 1);
                let at = self.over_sheet(&rest, at, &next.name);
                format!("{}{block}\n{}", &rest[..at], &rest[at..])
                    .trim_end()
                    .to_string()
                    + "\n"
            }
            None => {
                let mut text = rest.trim_end().to_string();
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text + &block
            }
        };
        self.commit(text);
        Ok(())
    }

    /// Put a copy of sheet `from` in just after it, under its name made free
    /// with `_001`, `_002`... The name it was given.
    pub fn duplicate_sheet(&mut self, from: usize) -> Result<String, String> {
        let ast = self.ast();
        let Some(source) = self.sheet_decl(&ast, from) else {
            return Err("there is no such sheet".into());
        };
        let taken = |name: &str| {
            self.snapshot.consts.iter().any(|c| c.name == name)
                || self.snapshot.sheets.iter().any(|t| t.name == name)
        };
        let base = copy_base(&source.name);
        let name = (1..)
            .map(|n| format!("{base}_{n:03}"))
            .find(|name| !taken(name))
            .unwrap_or_default();
        let (s0, s1) = self.sheet_lines(source);
        let mut block = self.text[s0..s1].to_string();
        let at = source.span.start as usize - s0;
        let Some(k) = block[at..].find(&source.name).map(|k| at + k) else {
            return Err("the sheet's name was not found".into());
        };
        block.replace_range(k..k + source.name.len(), &name);
        if !block.ends_with('\n') {
            block.push('\n');
        }
        let text = format!("{}\n{block}{}", &self.text[..s1], &self.text[s1..]);
        self.commit(text);
        Ok(name)
    }

    /// Make sheet `to` a copy of sheet `from`: its columns, types, rows and
    /// formulas, under `from`'s name made free with `_001`, `_002`...
    /// The name it was given.
    pub fn paste_sheet(&mut self, from: usize, to: usize) -> Result<String, String> {
        let ast = self.ast();
        let (Some(source), Some(target)) = (self.sheet_decl(&ast, from), self.sheet_decl(&ast, to))
        else {
            return Err("there is no such sheet".into());
        };
        if from == to {
            return Ok(source.name.clone());
        }
        let taken = |name: &str| {
            self.snapshot.consts.iter().any(|c| c.name == name)
                || self
                    .snapshot
                    .sheets
                    .iter()
                    .enumerate()
                    .any(|(k, t)| k != to && t.name == name)
        };
        let base = copy_base(&source.name);
        let name = (1..)
            .map(|n| format!("{base}_{n:03}"))
            .find(|name| !taken(name))
            .unwrap_or_default();
        let (s0, s1) = self.sheet_lines(source);
        let (t0, t1) = self.sheet_lines(target);
        // Its own line names it: the name after `sheet`.
        let mut block = self.text[s0..s1].to_string();
        let at = source.span.start as usize - s0;
        let named = block[at..].find(&source.name).map(|k| at + k);
        let Some(k) = named else {
            return Err("the sheet's name was not found".into());
        };
        block.replace_range(k..k + source.name.len(), &name);
        if !block.ends_with('\n') {
            block.push('\n');
        }
        let text = format!("{}{block}{}", &self.text[..t0], &self.text[t1..]);
        self.commit(text);
        Ok(name)
    }

    /// Sheet `from` as it is written, its whole block of text, to carry to
    /// another file: see [`Document::paste_sheet_block`].
    pub fn sheet_block(&self, from: usize) -> Result<String, String> {
        let ast = self.ast();
        let Some(decl) = self.sheet_decl(&ast, from) else {
            return Err("there is no such sheet".into());
        };
        let (s0, s1) = self.sheet_lines(decl);
        Ok(self.text[s0..s1].to_string())
    }

    /// Add the sheet written in `block`, as `sheet_block` of another file
    /// gives it, after sheet `after`, as one undoable step. It keeps its name
    /// unless a sheet, a constant or a function has it already, and is then
    /// `Name_001`, `Name_002`... Gives the name it has, and the names it uses
    /// that this file does not have, a constant or a sheet or a function
    /// (as `Orders` or `Gross()`), which its formulas cannot be worked out
    /// without.
    pub fn paste_sheet_block(
        &mut self,
        block: &str,
        after: usize,
    ) -> Result<(String, Vec<String>), String> {
        let mut diags = Vec::new();
        let pasted = parse_file(block, 0, &mut diags);
        let one = pasted.sheets.len() == 1 && pasted.consts.is_empty() && pasted.funcs.is_empty();
        if !one || block.trim_start().starts_with('|') {
            return Err("what is copied is not one sheet".into());
        }
        let decl = &pasted.sheets[0];
        let taken = |name: &str| {
            self.snapshot.consts.iter().any(|c| c.name == name)
                || self.snapshot.sheets.iter().any(|t| t.name == name)
                || self.snapshot.funcs.iter().any(|f| f.name == name)
        };
        let mut name = decl.name.clone();
        if taken(&name) {
            let base = copy_base(&decl.name).to_string();
            name = (1..)
                .map(|n| format!("{base}_{n:03}"))
                .find(|name| !taken(name))
                .unwrap_or_default();
        }
        let at = decl.span.start as usize;
        let Some(k) = block[at..].find(&decl.name).map(|k| at + k) else {
            return Err("the sheet's name was not found".into());
        };
        let mut block = block.to_string();
        block.replace_range(k..k + decl.name.len(), &name);
        if !block.ends_with('\n') {
            block.push('\n');
        }
        // After the sheet asked for, or at the end if the file has none.
        let ast = self.ast();
        let end = match self.sheet_decl(&ast, after) {
            Some(target) => self.sheet_lines(target).1,
            None => self.end_at(),
        };
        let lead = if self.text[..end].ends_with("\n\n") || end == 0 {
            ""
        } else if self.text[..end].ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        let text = format!("{}{lead}{block}{}", &self.text[..end], &self.text[end..]);
        // What the block names that this file does not have.
        let (from, to) = (end + lead.len(), end + lead.len() + block.len());
        let mut missing: Vec<String> = Vec::new();
        for d in compile(&text, 0).1 {
            let (start, stop) = (d.span.start as usize, d.span.end as usize);
            if start < from || stop > to {
                continue;
            }
            let said = ["unknown name `", "unknown function `"]
                .iter()
                .find_map(|lead| d.message.strip_prefix(lead).map(|rest| (lead, rest)));
            if let Some((lead, rest)) = said
                && let Some(word) = rest.strip_suffix('`')
            {
                let word = if lead.contains("function") {
                    format!("{word}()")
                } else {
                    word.to_string()
                };
                if !missing.contains(&word) {
                    missing.push(word);
                }
            }
        }
        self.commit(text);
        Ok((name, missing))
    }

    fn rebuild(&mut self) {
        self.const_format = const_format_in(&self.text);
        let mut sources = Sources::new();
        let src = sources.add("file", self.text.as_str());
        let (mut program, mut diags) = compile(&self.text, src);
        // Read whatever else is wrong: a mistake in one sheet is no reason
        // for a table beside it to lose its rows.
        let base = self.base.clone().unwrap_or_else(|| ".".into());
        let tables = crate::table::read_holding(
            &mut program,
            &base,
            &mut diags,
            &self.whole,
            self.copying,
            Some(&self.columns),
        );
        // A file the text no longer names, or one changed since it was read,
        // is not held any longer.
        let named: std::collections::HashSet<std::path::PathBuf> = program
            .sheets
            .iter()
            .filter_map(|s| s.source.as_ref())
            .map(|source| self.file_of(&base.join(&source.path)))
            .collect();
        self.whole.retain(|path, w| {
            named.contains(path) && crate::table::identity(path).as_ref() == Some(&w.identity)
        });
        // What is held whole is not also kept as columns: the cache's budget
        // gives way to it (D150, D157).
        self.columns
            .reserve(self.whole.values().map(|w| w.bytes).sum());
        // A view's row count is settled before the grid is built from it.
        let view_options = Options {
            base: self.base.clone(),
            style: self.style,
            local: self.local,
            ..Options::default()
        };
        let tables = crate::resolve_views(&mut program, &view_options, tables);
        // Kept after the rebuild, for a paged sheet's rows (D80).
        let engine = Engine::owning(
            program,
            Options {
                style: self.style,
                names: self.names.clone(),
                local: self.local,
                defer_rows: Some(self.paged_rows),
                ..Options::default()
            },
            tables,
        );
        engine.run();
        diags.extend(engine.take_diags());
        let program = engine.program();
        let ast = self.ast();

        // A cell that does not fit its column says so, and what the column
        // takes, written the way the user types it.
        for sheet in &program.sheets {
            let Some(decl) = ast.sheets.iter().find(|d| d.name == sheet.name) else {
                continue;
            };
            for (cell, col) in decl.rows.iter().flat_map(|row| row.iter().zip(&sheet.cols)) {
                let hint = entry_hint(&self.style, &col.ty.to_string());
                let misfits = diags
                    .iter_mut()
                    .filter(|d| d.span == cell.span && d.message.ends_with("` literal"));
                for d in misfits.filter(|_| !hint.is_empty()) {
                    d.message = format!(
                        "column `{}` is `{}` and cannot hold `{}`",
                        col.name, col.ty, cell.text
                    );
                    // The hint starts with the type, which is already said.
                    let takes = hint
                        .split_once([':', ','])
                        .map_or(hint.as_str(), |(_, rest)| rest);
                    d.help = Some(format!("expected {}", takes.trim()));
                }
            }
        }

        let message = |d: &Diagnostic| match &d.help {
            Some(help) => format!("{} ({help})", d.message),
            None => d.message.clone(),
        };
        let within = |span: Span| diags.iter().find(|d| contains(span, d.span)).map(message);
        let show = |v: &Value| shown_text(&engine, v);
        let exact =
            |v: &Value, quoted: bool, shown: &str| exact_text(v, quoted, shown, &self.style);
        let mut column_errors = Vec::new();

        let mut snapshot = Snapshot::default();
        // Where each problem is, for the problems list to go there. Only a
        // cell that holds one is kept, so this stays as short as the list.
        let mut located: Vec<(Span, usize, usize, usize)> = Vec::new();
        for (t, sheet) in program.sheets.iter().enumerate() {
            let decl = ast.sheets.iter().find(|d| d.name == sheet.name);
            let mut columns = Vec::new();
            let mut column_errors_here = Vec::new();
            let mut column_spans = Vec::new();
            for col in sheet.cols.iter() {
                let computed = decl
                    .filter(|_| matches!(col.kind, ColKind::Computed(_)))
                    .and_then(|d| d.computed.iter().find(|c| c.name == col.name));
                columns.push(ColumnSnap {
                    name: col.name.clone(),
                    ty: if col.ty == S::Any {
                        String::new()
                    } else {
                        col.ty.to_string()
                    },
                    declared: col.declared,
                    formula: computed.map(|c| {
                        self.text[c.expr_span.start as usize..c.expr_span.end as usize].to_string()
                    }),
                    format: col.format.as_ref().map(|f| f.to_string()),
                    lifted: col.head_unit().is_some(),
                    unit: match (col.ty, col.shown_format().as_deref()) {
                        (
                            S::Quantity(_),
                            Some(omasheet_omx::colfmt::Format::Quantity(
                                omasheet_omx::colfmt::QuantityFormat { unit: Some(u), .. },
                            )),
                        ) => u.to_string(),
                        _ => String::new(),
                    },
                    inferred_unit: match (col.ty, decl) {
                        (S::Quantity(_), Some(d)) => d
                            .header
                            .iter()
                            .position(|h| h.0 == col.name)
                            .and_then(|k| {
                                d.rows.iter().find_map(|cells| {
                                    let text = CellStyle::strip(&cells.get(k)?.text).1;
                                    let (_, _, unit) = crate::dtype::quantity_of_text(text)?;
                                    Some(unit.to_string())
                                })
                            })
                            .unwrap_or_default(),
                        _ => String::new(),
                    },
                    style: decl
                        .and_then(|d| {
                            let k = d.header.iter().position(|h| h.0 == col.name)?;
                            d.col_styles.get(k).copied()
                        })
                        .unwrap_or_default(),
                });
                column_spans.push(computed.map(|ce| ce.expr_span));
                column_errors_here.push(computed.and_then(|ce| within(ce.expr_span)));
            }
            // A big sheet the text does not hold is formatted a page at a
            // time, as the grid asks for it, and none of it here (D80).
            let paged = sheet.nrows > self.paged_rows && decl.is_none_or(|d| d.rows.is_empty());
            // Column-wise before row-wise (D75): a column the dataframe
            // holds is walked once here, where asking for it a cell at a
            // time would find its chunk once per row. A column it does not
            // hold is `None` and is read a cell at a time below, which for
            // one already calculated is quicker than collecting it first.
            let mut shown: Vec<Option<Vec<Value>>> = (0..sheet.cols.len())
                .map(|c| (!paged).then(|| engine.column_shown(t, c)).flatten())
                .collect();
            let nrows = if paged { 0 } else { sheet.nrows };
            let mut rows = Vec::with_capacity(nrows);
            for r in 0..nrows {
                let mut row = Vec::with_capacity(sheet.cols.len());
                for (c, column) in columns.iter().enumerate() {
                    // Taken rather than copied: the snapshot below keeps
                    // the value, and nothing reads this column again.
                    let value = match &mut shown[c] {
                        Some(values) => std::mem::take(&mut values[r]),
                        None => engine.cell_shown(t, c, r),
                    };
                    let failed = matches!(value, Value::Error);
                    let src_cell = decl
                        .filter(|d| c < d.header.len())
                        .and_then(|d| d.rows.get(r))
                        .and_then(|row| row.get(c));
                    let (source, error) = match (&column.formula, src_cell) {
                        (Some(formula), _) => {
                            // One formula is one span over every row, so
                            // the rows that failed are where a problem in
                            // it can be gone to, and row 0 would be a cell
                            // that is perfectly well.
                            if let Some(span) = column_spans[c].filter(|_| failed) {
                                located.push((span, t, r, c));
                            }
                            (
                                format!("= {formula}"),
                                failed.then(|| column_errors_here[c].clone()).flatten(),
                            )
                        }
                        (None, Some(cell)) => {
                            let error = within(cell.span);
                            if error.is_some() {
                                located.push((cell.span, t, r, c));
                            }
                            // A whole number in a column of a base is
                            // edited in that base, however it was written,
                            // `-0xff` for a negative one (D132).
                            let based = match &value {
                                Value::Int(n, b)
                                    if *b != Base::Dec
                                        && omasheet_omx::convert::parse_literal(&cell.text)
                                            .is_some() =>
                                {
                                    Some(b.write(*n))
                                }
                                _ => None,
                            };
                            (based.unwrap_or_else(|| cell.text.clone()), error)
                        }
                        (None, None) => (String::new(), None),
                    };
                    let shown = sheet.cols[c].shown_format();
                    let format = shown.as_deref();
                    row.push(cell_snap(
                        &engine,
                        &self.style,
                        format,
                        value,
                        source,
                        error,
                        engine.warning(t, c, r),
                    ));
                }
                rows.push(row);
            }
            // A rollup's key columns are shown as one, the first: each row
            // says only its own level's name, and the grid indents it. The
            // other key columns stay in the sheet, for formulas and export.
            let tree = match &sheet.group {
                Some(keys) if sheet.rollup && keys.len() > 1 && !paged => keys.len(),
                _ => 0,
            };
            if tree > 1 {
                let levels = engine.roll_styles(t);
                for (r, row) in rows.iter_mut().enumerate() {
                    let level = levels.get(r).map_or(0, |s| s.level as usize);
                    let own = (if level > 0 { level } else { tree }).min(tree) - 1;
                    if own > 0 && own < row.len() {
                        row[0] = row[own].clone();
                    }
                    // The summary of a block is marked with a sigma after its name.
                    if levels.get(r).is_some_and(|s| s.summary) {
                        row[0].display = format!("{} \u{3A3}", row[0].display);
                    }
                }
            }
            // A column of addresses says so in its header, where the file
            // leaves its type to the cells. It stays undeclared, so it is
            // shown muted and nothing holds its cells to it.
            for (c, column) in columns.iter_mut().enumerate() {
                if column.declared || column.formula.is_some() || column.ty != "String" {
                    continue;
                }
                if let Some(found) = narrower_text_type(&rows, c) {
                    column.ty = found.to_string();
                }
            }
            // A column left to its cells is as wide as they are: one that
            // holds `Inf`, `-Inf` or `NaN`, which a division by zero comes
            // to, is a `Float` whatever exact numbers are beside it.
            for (c, column) in columns.iter_mut().enumerate() {
                let exact = sheet.cols[c].ty.is_exact() && !sheet.cols[c].ty.is_int();
                if column.declared || !exact {
                    continue;
                }
                let infinite =
                    |cell: &CellSnap| matches!(cell.display.as_str(), "Inf" | "-Inf" | "NaN");
                if rows.iter().any(|row| infinite(&row[c])) {
                    column.ty = S::Float.to_string();
                }
            }
            // The same for a number column holding a `Complex`, as a function
            // of a real number past its domain gives (`sqrt(-4)`): the checker
            // cannot see the data, so the cells widen the column to `Complex`.
            for (c, column) in columns.iter_mut().enumerate() {
                let number = sheet.cols[c].ty.is_exact() || sheet.cols[c].ty == S::Float;
                if column.declared || !number {
                    continue;
                }
                if rows
                    .iter()
                    .any(|row| matches!(row[c].value, Value::Complex(..)))
                {
                    column.ty = S::Complex.to_string();
                }
            }
            // Where a function may leave its real domain the checker gives
            // the formula no type, so a computed column of nothing but floats
            // and complex numbers is named by them.
            for (c, column) in columns.iter_mut().enumerate() {
                if column.declared || column.formula.is_none() || sheet.cols[c].ty != S::Any {
                    continue;
                }
                let (mut float, mut complex, mut other) = (false, false, false);
                for row in &rows {
                    match row[c].value {
                        Value::Float(_) => float = true,
                        Value::Complex(..) => complex = true,
                        Value::Null | Value::Error => {}
                        _ => other = true,
                    }
                }
                if !other && (float || complex) {
                    let ty = if complex { S::Complex } else { S::Float };
                    column.ty = ty.to_string();
                }
            }
            // And for a number column holding a `Fraction`: a result too big
            // or too fine for a `Decimal` (`10**100`) is the exact rational
            // it comes to, whatever the formula was typed as, so the cells
            // make the column a `Fraction`. A cell written as a fraction is
            // not a result: beside a decimal it makes the column a decimal. A column that declares its type
            // refuses the value instead.
            for (c, column) in columns.iter_mut().enumerate() {
                let ty = sheet.cols[c].ty;
                if column.declared || !ty.is_exact() || ty == S::Fraction {
                    continue;
                }
                if rows
                    .iter()
                    .any(|row| row[c].formula && matches!(row[c].value, Value::Fraction(_)))
                {
                    column.ty = S::Fraction.to_string();
                }
            }
            // A table sorted in the grid is shown in that order, while its
            // file still has as many rows as the order numbers. A paged
            // sheet takes the order as its rows are asked for.
            let rows = match self.orders.get(&sheet.name) {
                Some(order)
                    if (sheet.source.is_some()
                        || sheet.group.is_some()
                        || sheet.join.is_some())
                        && order.len() == rows.len() =>
                {
                    let mut slots: Vec<Option<Vec<CellSnap>>> =
                        rows.into_iter().map(Some).collect();
                    order
                        .iter()
                        .filter_map(|&r| slots.get_mut(r)?.take())
                        .collect()
                }
                _ => rows,
            };
            column_errors.push(column_errors_here);
            let row_styles: Vec<CellStyle> = if sheet.rollup {
                engine.roll_styles(t)
            } else {
                decl.filter(|d| d.source.is_none() && d.formula.is_none())
                    .map(|d| d.row_styles.clone())
                    .unwrap_or_default()
            };
            let rows_out = outline(
                &row_styles.iter().map(|s| s.level).collect::<Vec<_>>(),
                &row_styles.iter().map(|s| s.summary).collect::<Vec<_>>(),
            );
            let (row_outline, row_owner) = (rows_out.blocks, rows_out.owner);
            let cols_out = outline(
                &columns.iter().map(|c| c.style.level).collect::<Vec<_>>(),
                &columns.iter().map(|c| c.style.summary).collect::<Vec<_>>(),
            );
            let (col_outline, col_owner) = (cols_out.blocks, cols_out.owner);
            snapshot.sheets.push(SheetSnap {
                name: sheet.name.clone(),
                columns,
                nrows: sheet.nrows,
                row_styles,
                row_outline,
                col_outline,
                row_owner,
                col_owner,
                paged,
                rows,
                source: sheet.source.as_ref().map(|s| s.path.clone()),
                derived: sheet.rows_from.is_some(),
                view: decl.and_then(|d| d.formula.as_ref()).map(|f| {
                    self.text[f.expr_span.start as usize..f.expr_span.end as usize]
                        .trim()
                        .to_string()
                }),
                grouped: sheet.group.is_some() || sheet.join.is_some(),
                tree,
                sampled: sheet.source.as_ref().is_some_and(|s| {
                    let path = self
                        .base
                        .clone()
                        .unwrap_or_else(|| ".".into())
                        .join(&s.path);
                    crate::table::is_converted(&path) && crate::table::copy_of(&path).is_none()
                }),
            });
        }
        for (i, c) in program.consts.iter().enumerate() {
            let decl = ast.consts.iter().find(|d| d.name == c.name);
            let value = engine.const_value(i).unwrap_or(Value::Error);
            let display = match &value {
                _ if c.columns.is_some() => {
                    format!(
                        "[{}]",
                        c.columns
                            .iter()
                            .flatten()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
                Value::Null => "empty".to_string(),
                Value::Vector(_) | Value::String(..) => engine.show(&value, true),
                other => match const_format_of(other, &self.const_format) {
                    Some(f) => engine.show_in(other, false, Some(&f)),
                    None => show(other),
                },
            };
            let formatted = const_format_of(&value, &self.const_format).is_some();
            snapshot.consts.push(ConstSnap {
                numeric: value.is_numeric()
                    || matches!(value, Value::Quantity(_) | Value::Duration(_)),
                name: c.name.clone(),
                source: decl.map_or(String::new(), |d| {
                    self.text[d.expr_span.start as usize..d.expr_span.end as usize].to_string()
                }),
                exact: exact(&value, true, &display)
                    .filter(|f| !formatted && *f != delocalised(&display, &self.style)),
                display,
                error: decl.and_then(|d| within(d.expr_span)),
                builtin: false,
            });
        }
        // The constants every file has, but for those the file defines.
        for (name, what) in omasheet_omx::PRELUDE {
            if program.consts.iter().any(|c| c.name == *name) {
                continue;
            }
            let Some(lit) = omasheet_omx::prelude(name) else {
                continue;
            };
            let value = Value::from_lit(&lit);
            // A bare number is shown to ten digits, as a quantity is.
            let shown = match value {
                Value::Float(_) => Format::parse(".10g", S::Float).ok(),
                _ => const_format_of(&value, &self.const_format),
            };
            let display = match shown {
                Some(f) => engine.show_in(&value, false, Some(&f)),
                None => show(&value),
            };
            snapshot.consts.push(ConstSnap {
                numeric: true,
                name: name.to_string(),
                source: what.to_string(),
                exact: None,
                display,
                error: None,
                builtin: true,
            });
        }
        for f in &program.funcs {
            snapshot.funcs.push(FuncSnap {
                name: f.name.clone(),
                usage: f.usage(),
                source: f.source.clone(),
                doc: f.doc.clone(),
            });
        }
        // A formula's span is one for every row it failed in, so each
        // problem takes a cell of its own: without that, every failure in
        // one column would be gone to at the same row.
        let mut taken = vec![false; located.len()];
        // A formula over a table fails in every row it fails in: millions of
        // problems would be written out and parsed by the app, and the first
        // few hundred say all there is to say.
        let shown = diags.len().min(MOST_PROBLEMS);
        snapshot.problems = diags
            .iter()
            .take(shown)
            .map(|d| {
                let (line, column) = sources.line_col(d.span.src, d.span.start);
                let at = located
                    .iter()
                    .enumerate()
                    .find(|(i, (span, ..))| !taken[*i] && contains(*span, d.span))
                    .map(|(i, _)| i);
                if let Some(i) = at {
                    taken[i] = true;
                }
                Problem {
                    line,
                    column,
                    message: message(d),
                    cell: at.map(|i| {
                        let (_, t, r, c) = located[i];
                        (t, r, c)
                    }),
                }
            })
            .collect();
        if diags.len() > shown {
            snapshot.problems.push(Problem {
                line: 0,
                column: 0,
                message: format!("and {} more like these", diags.len() - shown),
                cell: None,
            });
        }
        self.snapshot = snapshot;
        self.column_errors = column_errors;
        self.engine = Some(engine);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_data_column_becomes_a_formula() {
        let mut doc = Document::from_text(
            "=sheet S\n\n| A | B | C |\n| - | - | - |\n| 1 | 5 | 7 |\n| 2 | 6 | 8 |\n\n=end sheet\n",
        );
        let before = doc.text().to_string();
        let mark = doc.undo_mark();
        doc.set_column_as_formula(0, 1, "B", "= A * 10").unwrap();
        let names: Vec<_> = doc.snapshot().sheets[0]
            .columns
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(names, ["A", "B", "C"]);
        assert!(doc.snapshot().sheets[0].columns[1].formula.is_some());
        assert_eq!(doc.undo_mark(), mark + 1);
        assert!(doc.undo());
        assert_eq!(doc.text(), before);
        // A failure leaves it as it was.
        assert!(doc.set_column_as_formula(0, 5, "B", "A").is_err());
        assert_eq!(doc.text(), before);
        // A sheet of one column.
        let mut one = Document::from_text("=sheet S\n\n| A |\n| - |\n| 1 |\n\n=end sheet\n");
        one.set_column_as_formula(0, 0, "A", "= 3").unwrap();
    }

    use super::*;

    const SALES: &str = "// sales\nconst Rate = 20%\n\n=sheet Sales\n\n| Month | Revenue | Cost | Profit | Tax |\n| ----- | ------- | ---- | ------ | --- |\n| Jan   | 100     | 60   | *      | *   |\n| Feb   | 120     | 70   | *      | *   |\n\nProfit := Revenue - Cost\nTax := Profit * Rate\n\n=end sheet\n";

    fn col(doc: &Document, sheet: usize, col: usize) -> Vec<String> {
        doc.snapshot().sheets[sheet]
            .rows
            .iter()
            .map(|r| r[col].display.clone())
            .collect()
    }

    #[test]
    fn a_division_by_zero_makes_a_column_left_to_its_cells_a_float() {
        let doc = Document::from_text(
            "=sheet T\n\n| U | V |\n| - | - |\n| =1/0 | 1.5 |\n| 2.5 | 2 |\n\n=end sheet\n",
        );
        let columns = &doc.snapshot().sheets[0].columns;
        assert_eq!(columns[0].ty, "Float");
        assert_eq!(columns[1].ty, "Decimal");
        assert_eq!(col(&doc, 0, 0), ["Inf", "2.5"]);
        // A declared column keeps its type, and its cell is the error.
        let doc = Document::from_text(
            "=sheet T\n\nU : Decimal\n\n| U |\n| - |\n| =1/0 |\n\n=end sheet\n",
        );
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Decimal");
    }

    #[test]
    fn a_time_written_as_a_clock_is_shown_as_one() {
        let shown = |text: &str| col(&Document::from_text(text), 0, 0);
        // The clock form always carries its sign, zero too.
        assert_eq!(
            shown(
                "=sheet T\n\n| A |\n| - |\n| +17:04 |\n| -00:00:30 |\n| +00:00:00 |\n\n=end sheet\n"
            ),
            ["+17:04:00", "-00:00:30", "+00:00:00"]
        );
        assert_eq!(
            shown(
                "=sheet T\n\nA : Time[%H:%M:%S]\n\n| A |\n| - |\n| 1h |\n| -30s |\n\n=end sheet\n"
            ),
            ["+01:00:00", "-00:00:30"]
        );
        // A `Duration` is ISO, however it was worked out.
        assert_eq!(
            shown(
                "=sheet T\n\n| A |\n| - |\n| = PT1H + PT30S |\n| = 2025-03-01 - 2024-03-01 |\n| = 17:05:00 + PT10S |\n\n=end sheet\n"
            ),
            ["PT1H30S", "P365D", "17:05:10"]
        );
    }

    #[test]
    fn a_row_of_a_calculated_sheet_is_picked_by_number() {
        let doc = Document::from_text(
            "=sheet T\n\n| N | A |\n| - | - |\n| a | 1 |\n| b | 3 |\n\n=end sheet\n\n\
             =sheet S := T |> filter(A > 2)\n\n=sheet P\n\n| V |\n| - |\n| = S[N; 0] |\n\n=end sheet\n",
        );
        assert_eq!(col(&doc, 2, 0), ["b"]);
    }

    #[test]
    fn cells_are_offered_the_columns_unit() {
        let cells = |doc: &Document| col(doc, 0, 0);
        let src = "=sheet T\n\n| A |\n| - |\n| 2kg |\n| 300g |\n| 5 |\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        assert!(doc.set_column_types(0, &[0], Some("Mass")));
        let asked = doc.unit_question().expect("asked").to_string();
        assert!(asked.starts_with("Remove units from 1 cell?"), "{asked}");
        let shown = cells(&doc);
        assert!(doc.rewrite_units());
        assert!(doc.text().contains("| 0.3 "), "{}", doc.text());
        assert_eq!(cells(&doc), shown);
        // One step takes both back.
        assert!(doc.undo());
        assert_eq!(doc.text(), src);

        // A new unit: bare numbers are converted, so as to stay the same.
        let mut doc = Document::from_text(
            "=sheet T\n\nA : Mass\n\n| A |\n| - |\n| 2 |\n| 0.5 |\n\n=end sheet\n",
        );
        doc.set_column_format(0, &[0], Some("g")).unwrap();
        assert!(
            doc.unit_question()
                .unwrap()
                .starts_with("Convert 2 cells to g")
        );
        assert!(doc.rewrite_units());
        assert!(
            doc.text().contains("| 2000 |") && doc.text().contains("| 500 "),
            "{}",
            doc.text()
        );
        // Where that cannot be exact, the base unit of the dimension is written.
        doc.set_column_format(0, &[0], Some("lb")).unwrap();
        assert!(
            doc.unit_question().unwrap().starts_with(
                "To show as lb, rewrite 2 cells to base units (kg), same actual value?"
            )
        );
        assert!(doc.rewrite_units());
        assert!(doc.text().contains("| 2kg "), "{}", doc.text());
        // A change of the look alone asks nothing.
        doc.set_column_format(0, &[0], Some("lb; .2f")).unwrap();
        assert_eq!(doc.unit_question(), None);

        // Pence, and money of another kind, which is left.
        let mut doc = Document::from_text(
            "=sheet T\n\n| A |\n| - |\n| 0.245GBP.kWh^-1 |\n| 0.2EUR.kWh^-1 |\n\n=end sheet\n",
        );
        doc.set_column_types(0, &[0], Some("Quantity[GBP.kWh^-1; $p.1f]"));
        // A cell with its unit reads as it did in pence, so nothing is asked.
        assert_eq!(doc.unit_question(), None);
        assert!(doc.text().contains("| 0.245GBP.kWh^-1 |"), "{}", doc.text());
        assert!(doc.text().contains("| 0.2EUR.kWh^-1 |"), "{}", doc.text());
    }

    #[test]
    fn an_inferred_column_takes_a_format_once_declared() {
        for (cells, ty, format) in [
            ("+17:04", "Duration", "iso"),
            ("2025-01-31", "Date", "%d/%m/%Y"),
            ("0.5", "Decimal", ".3f"),
        ] {
            let mut doc = Document::from_text(&format!(
                "=sheet T\n\n| A |\n| - |\n| {cells} |\n\n=end sheet\n"
            ));
            assert!(!doc.snapshot().sheets[0].columns[0].declared);
            // Undeclared, only `general`.
            assert!(
                doc.check_column_format(0, &[0], Some(format)).is_err(),
                "{ty}"
            );
            assert!(doc.set_column_types(0, &[0], Some(ty)), "{ty}");
            assert_eq!(
                doc.check_column_format(0, &[0], Some(format)),
                Ok(()),
                "{ty}"
            );
            doc.set_column_format(0, &[0], Some(format)).unwrap();
            let column = &doc.snapshot().sheets[0].columns[0];
            assert!(column.declared, "{ty}: {}", doc.text());
            assert!(column.ty.starts_with(ty), "{ty}: {}", column.ty);
            // A decimal's places are in the brackets before its format.
            let text = doc.text();
            assert!(
                text.contains(&format!("[{format}]")) || text.contains(&format!("; {format}]")),
                "{text}"
            );
        }
    }

    #[test]
    fn a_percent_column_takes_a_format_as_a_decimal_does() {
        let mut doc = Document::from_text(
            "=sheet T\n\nA : Percent\n\n| A |\n| - |\n| 41.667% |\n| 5% |\n\n=end sheet\n",
        );
        assert_eq!(doc.check_column_format(0, &[0], Some(".1f")), Ok(()));
        // A whole-number conversion is not one a percentage takes.
        assert!(doc.check_column_format(0, &[0], Some("d")).is_err());
        doc.set_column_format(0, &[0], Some(".1f")).unwrap();
        assert!(doc.text().contains("A : Percent[.1f]"), "{}", doc.text());
        let rows = &doc.snapshot().sheets[0].rows;
        assert_eq!(
            (rows[0][0].display.as_str(), rows[1][0].display.as_str()),
            ("41.7%", "5.0%")
        );
    }

    #[test]
    fn a_calculated_sheet_shows_a_column_of_another_as_it_is_shown() {
        let doc = Document::from_text(concat!(
            "=sheet Sales\n\nPrice : Currency[USD; $.2f]\nUnits : Integer\n\n",
            "| Item | Price | Units |\n| - | - | - |\n| tea | 5 | 2 |\n| mug | 12.5 | 1 |\n\n=end sheet\n\n",
            "=sheet Top := Sales |> sort(Price, desc) |> head(1)\n",
            "=sheet Again := Top |> select(Item, Price)\n",
            "=sheet Both := Sales |> join(Sales, Item, left)\n",
        ));
        let cell = |t: usize, row: usize, col: usize| {
            doc.snapshot().sheets[t].rows[row][col].display.clone()
        };
        assert_eq!(cell(0, 1, 1), "$12.50");
        // Through a view, a view of a view, and both sides of a join.
        assert_eq!(cell(1, 0, 1), "$12.50");
        assert_eq!(cell(2, 0, 1), "$12.50");
        assert_eq!(cell(3, 1, 1), "$12.50");
        assert_eq!(cell(3, 1, 3), "$12.50");
    }

    #[test]
    fn a_column_of_money_has_the_type_currency() {
        let doc = Document::from_text(
            "=sheet T\n\n| A |\n| - |\n| $5 |\n| £3 |\n| 2EUR |\n\n=end sheet\n",
        );
        let column = &doc.snapshot().sheets[0].columns[0];
        assert_eq!(column.ty, "Currency");
        assert!(!column.declared);
    }

    #[test]
    fn a_duration_aligns_right_but_a_time_does_not() {
        let numeric = |text: &str| {
            Document::from_text(text).snapshot().sheets[0]
                .rows
                .iter()
                .map(|r| r[0].numeric)
                .collect::<Vec<_>>()
        };
        for cells in [
            "+17:04",
            "-00:00:30",
            "PT20S",
            "= PT10S + PT20S",
            "= 17:05:10 - 17:05:00",
            "= 2025-03-01 - 2024-03-01",
        ] {
            let text = format!("=sheet T\n\n| A |\n| - |\n| {cells} |\n\n=end sheet\n");
            assert_eq!(numeric(&text), [true], "{cells}");
        }
        for cells in [
            "17:05:00",
            "2025-01-31",
            "2025-01-31T09:30",
            "= 17:05:00 + PT10S",
        ] {
            let text = format!("=sheet T\n\n| A |\n| - |\n| {cells} |\n\n=end sheet\n");
            assert_eq!(numeric(&text), [false], "{cells}");
        }
    }

    #[test]
    fn a_value_written_as_a_fraction_makes_a_fraction_column() {
        let mut doc = Document::from_text("=sheet T\n\nA | B\n1 | \n2 | 1/2\n\n=end sheet\n");
        assert!(doc.set_cell(0, 0, 1, "1/3"));
        assert_eq!(doc.snapshot().sheets[0].columns[1].ty, "Fraction");
        assert_eq!(col(&doc, 0, 1), ["1/3", "1/2"]);
        // The column is inferred from its cell, not declared, and the cell
        // is kept as it was typed.
        assert!(!doc.text().contains("Fraction"), "{}", doc.text());
        assert!(doc.text().contains("1/3"), "{}", doc.text());
        // A decimal typed beside it makes the column a decimal one, a
        // fraction and a decimal being a decimal: exact only to its places. Each
        // cell is still shown as it was written.
        assert!(doc.set_cell(0, 1, 1, "0.25"));
        assert_eq!(doc.snapshot().sheets[0].columns[1].ty, "Decimal");
        assert_eq!(col(&doc, 0, 1), ["1/3", "0.25"]);
        // So does a whole number and a part, proper or not.
        let doc = Document::from_text("=sheet T\n\nA\n1 1/2\n5 7/3\n11/3\n\n=end sheet\n");
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Fraction");
        assert_eq!(col(&doc, 0, 0), ["3/2", "22/3", "11/3"]);
        // A decimal alone is a `Decimal`, as is a fraction in a declared one.
        let doc = Document::from_text("=sheet T\n\nA\n0.5\n0.25\n\n=end sheet\n");
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Decimal");
        let doc = Document::from_text("=sheet T\n\nA : Decimal\n\nA\n1/3\n\n=end sheet\n");
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Decimal");
        // The same for a percentage: the first cell gives the type that is
        // shown, a later one widens it, and the file declares nothing (D194).
        let mut doc = Document::from_text("=sheet T\n\nA\n\n=end sheet\n\n\n");
        assert!(doc.set_cell(0, 0, 0, "23%"));
        let column = &doc.snapshot().sheets[0].columns[0];
        assert!(!column.declared && column.ty == "Percent");
        assert!(doc.set_cell(0, 1, 0, "1/2"));
        // A percentage and a fraction together are decimals: a Decimal is
        // what a percentage beside a fraction becomes.
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Decimal");
        assert_eq!(col(&doc, 0, 0), ["23%", "1/2"]);
        assert!(!doc.text().contains("Fraction"), "{}", doc.text());
        // A fraction among text is text.
        let mut doc = Document::from_text("=sheet T\n\nA\nabc\n\n=end sheet\n\n");
        assert!(doc.set_cell(0, 1, 0, "1/3"));
        assert!(!doc.text().contains("Fraction"), "{}", doc.text());
    }

    #[test]
    fn a_number_too_big_for_a_decimal_makes_its_column_a_fraction() {
        // `10**100` is typed an `Integer` before it is worked out, and is the
        // exact fraction it comes to once it is: the column says so.
        let doc =
            Document::from_text("=sheet T\n\n| N |\n| - |\n| = 10**100 |\n| = 2 |\n\n=end sheet\n");
        let column = &doc.snapshot().sheets[0].columns[0];
        assert_eq!(column.ty, "Fraction");
        assert!(!column.declared);
        // Small enough, it stays what it was.
        let doc = Document::from_text("=sheet T\n\n| N |\n| - |\n| = 10**3 |\n\n=end sheet\n");
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Integer");
        // A column that declares a Decimal is not widened: it refuses.
        let doc = Document::from_text(
            "=sheet T\n\nN : Decimal\n\n| N |\n| - |\n| = 10**100 |\n\n=end sheet\n",
        );
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Decimal");
        assert!(!doc.snapshot().problems.is_empty());
    }

    #[test]
    fn a_decimal_column_takes_no_places_from_the_picker() {
        let mut doc = Document::from_text("=sheet T\n\n| N |\n| - |\n| 1.25 |\n\n=end sheet\n");
        assert!(!doc.set_column_types(0, &[0], Some("Decimal[6]")));
        assert!(doc.set_column_types(0, &[0], Some("Decimal")));
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Decimal");
        assert!(doc.set_column_types(0, &[0], Some("Fraction")));
        assert_eq!(doc.snapshot().sheets[0].columns[0].ty, "Fraction");
    }

    #[test]
    fn a_fraction_is_shown_whole_and_has_nothing_for_the_footer() {
        let doc = Document::from_text(
            "=sheet T\n\nN : Fraction\n\n| N |\n| - |\n| 1/10001 |\n| 1/2 |\n\n=end sheet\n",
        );
        let rows = &doc.snapshot().sheets[0].rows;
        assert_eq!(rows[0][0].display, "1/10001");
        assert_eq!(rows[0][0].exact, None);
        assert_eq!(rows[1][0].exact, None);
    }

    /// A sheet of `rows` empty computed cells in one column, filled by
    /// the sequence `seq`.
    fn seq(seq: &str, rows: usize) -> Vec<String> {
        let cells = "| * |\n".repeat(rows);
        let text = format!("=sheet S\n\n| N |\n| - |\n{cells}\nN := {seq}\n\n=end sheet\n");
        let doc = Document::from_text(&text);
        assert!(
            doc.snapshot().problems.is_empty(),
            "{seq}: {:?}",
            doc.snapshot().problems
        );
        col(&doc, 0, 0)
    }

    #[test]
    fn filters_are_steps_to_undo_and_redo() {
        let mut doc = Document::from_text(
            "=sheet S\n\nA : Integer\n\n| A |\n| - |\n| 1 |\n| 2 |\n\n=end sheet\n",
        );
        assert!(doc.set_filters("{\"S\":{\"A\":\"* > 1\"}}"));
        assert!(!doc.set_filters("{\"S\":{\"A\":\"* > 1\"}}"));
        assert!(doc.set_filters("{}"));
        assert!(doc.undo());
        assert_eq!(doc.filters(), "{\"S\":{\"A\":\"* > 1\"}}");
        assert!(doc.undo());
        assert_eq!(doc.filters(), "");
        assert!(doc.redo());
        assert_eq!(doc.filters(), "{\"S\":{\"A\":\"* > 1\"}}");
        // A filter that failed is taken back, leaving nothing to undo.
        assert!(doc.set_filters("{\"S\":{\"A\":\"nonsense\"}}"));
        assert!(doc.retract_filters());
        assert_eq!(doc.filters(), "{\"S\":{\"A\":\"* > 1\"}}");
    }

    #[test]
    fn a_sequence_takes_an_arithmetic_or_geometric_step_from_its_terms() {
        assert_eq!(seq("1, 3 ... Inf", 4), ["1", "3", "5", "7"]);
        assert_eq!(seq("1, 2, 4 ... Inf", 4), ["1", "2", "4", "8"]);
        // Two terms are a difference, so a constant ratio needs three.
        assert_eq!(seq("1, 1/3 ... Inf", 3), ["1", "1/3", "-1/3"]);
        assert_eq!(
            seq("1/2, 1/4, 1/8 ... Inf", 4),
            ["1/2", "1/4", "1/8", "1/16"]
        );
        // A ratio of thirds cannot be inferred: `1/3` is rounded at the
        // widest scale, and multiplying it out does not give `1/9` back,
        // so the terms read as neither arithmetic nor geometric. Ratios of
        // numbers that end, such as halves, are inferred as before.
        assert_eq!(
            seq("1, 0.5, 0.25 ... Inf", 4),
            ["1", "0.5", "0.25", "0.125"]
        );
        // One term alone steps by one.
        assert_eq!(seq("5 ... Inf", 3), ["5", "6", "7"]);
    }

    #[test]
    fn a_sequence_may_give_its_own_rule_through_back_references() {
        assert_eq!(
            seq("0, 1, $-1 + $-2 ... Inf", 7),
            ["0", "1", "1", "2", "3", "5", "8"]
        );
        assert_eq!(seq("1, $-1 * 3 ... Inf", 4), ["1", "3", "9", "27"]);
    }

    #[test]
    fn a_sequence_stops_at_its_limit_and_leaves_the_rest_empty() {
        assert_eq!(seq("1, 3 ... 9", 7), ["1", "3", "5", "7", "9", "", ""]);
        // One that steps over its limit stops before it.
        assert_eq!(seq("1, 3 ... 10", 7), ["1", "3", "5", "7", "9", "", ""]);
        assert_eq!(seq("20, 15 ... 0", 6), ["20", "15", "10", "5", "0", ""]);
    }

    #[test]
    fn a_sequence_of_text_counts_letters_and_digits_up() {
        assert_eq!(seq(r#"'A', 'B' ... Inf"#, 3), ["A", "B", "C"]);
        // It carries at the end of the alphabet, as a workbook's columns do.
        assert_eq!(seq(r#"'Y' ... Inf"#, 4), ["Y", "Z", "AA", "AB"]);
        assert_eq!(seq(r#"'AY' ... 'BA'"#, 4), ["AY", "AZ", "BA", ""]);
        // Only the last run of letters and digits moves.
        assert_eq!(seq(r#"'job-A9' ... Inf"#, 2), ["job-A9", "job-B0"]);
    }

    #[test]
    fn a_sequence_of_named_days_or_months_goes_round() {
        assert_eq!(
            seq(r#"'Monday', 'Tuesday' ... Inf"#, 3),
            ["Monday", "Tuesday", "Wednesday"]
        );
        // Sunday is followed by Monday, and December by January.
        assert_eq!(seq(r#"'Sat', 'Sun' ... Inf"#, 3), ["Sat", "Sun", "Mon"]);
        assert_eq!(seq(r#"'Nov', 'Dec' ... Inf"#, 3), ["Nov", "Dec", "Jan"]);
        assert_eq!(
            seq(r#"'January', 'March' ... Inf"#, 3),
            ["January", "March", "May"]
        );
        // A month with its year carries, and the way it is written is kept.
        assert_eq!(
            seq(r#"'Nov-2026', 'Dec-2026' ... Inf"#, 3),
            ["Nov-2026", "Dec-2026", "Jan-2027"]
        );
        assert_eq!(seq(r#"'mon', 'tue' ... Inf"#, 2), ["mon", "tue"]);
        assert_eq!(
            seq(r#"'Monday' ... 'Wednesday'"#, 4),
            ["Monday", "Tuesday", "Wednesday", ""]
        );
        // Text that is no such name still counts up letter by letter.
        assert_eq!(seq(r#"'AY' ... Inf"#, 3), ["AY", "AZ", "BA"]);
    }

    #[test]
    fn a_sequence_of_dates_or_times_steps_by_days_or_seconds() {
        assert_eq!(
            seq("2025-01-01, 2025-01-08 ... Inf", 3),
            ["2025-01-01", "2025-01-08", "2025-01-15"]
        );
        assert_eq!(seq("09:00, 09:30 ... Inf", 3), ["09:00", "09:30", "10:00"]);
        assert_eq!(
            seq("2025-01-30 ... 2025-02-01", 4),
            ["2025-01-30", "2025-01-31", "2025-02-01", ""]
        );
    }

    #[test]
    fn dates_a_month_apart_step_by_months_rather_than_days() {
        assert_eq!(
            seq("2025-01-01, 2025-02-01, 2025-03-01 ... Inf", 4),
            ["2025-01-01", "2025-02-01", "2025-03-01", "2025-04-01"]
        );
        // The day counted from is the largest given, so the end of a short
        // month goes on to the end of a long one rather than drifting back.
        assert_eq!(
            seq("2025-01-31, 2025-02-28 ... Inf", 4),
            ["2025-01-31", "2025-02-28", "2025-03-31", "2025-04-30"]
        );
        assert_eq!(
            seq("2024-11-30, 2024-12-31 ... Inf", 4),
            ["2024-11-30", "2024-12-31", "2025-01-31", "2025-02-28"]
        );
        // Quarters, where the days between them vary.
        assert_eq!(
            seq("2025-01-15, 2025-04-15 ... Inf", 3),
            ["2025-01-15", "2025-04-15", "2025-07-15"]
        );
        // Days still win where the day of the month does not line up.
        assert_eq!(
            seq("2025-01-01, 2025-01-08 ... Inf", 3),
            ["2025-01-01", "2025-01-08", "2025-01-15"]
        );
        // One date alone steps by a day, as every other sequence steps by one.
        assert_eq!(
            seq("2025-01-30 ... Inf", 3),
            ["2025-01-30", "2025-01-31", "2025-02-01"]
        );
    }

    #[test]
    fn a_date_takes_a_duration_in_months_weeks_or_years() {
        assert_eq!(
            seq("2025-01-15, $-1 + 1.month() ... Inf", 3),
            ["2025-01-15", "2025-02-15", "2025-03-15"]
        );
        // `month_end` holds a sequence on the end of each month from any start.
        assert_eq!(
            seq(
                "month_end(2025-01-10), month_end($-1 + 1.month()) ... Inf",
                4
            ),
            ["2025-01-31", "2025-02-28", "2025-03-31", "2025-04-30"]
        );
        assert_eq!(
            seq("2025-01-01, $-1 + 2.week() ... Inf", 3),
            ["2025-01-01", "2025-01-15", "2025-01-29"]
        );
        // A leap day a year on is clamped, and months before go back.
        assert_eq!(
            seq("2024-02-29, $-1 + 1.year() ... Inf", 2),
            ["2024-02-29", "2025-02-28"]
        );
        assert_eq!(
            seq("2025-03-31, $-1 - 1.month() ... Inf", 3),
            ["2025-03-31", "2025-02-28", "2025-01-28"]
        );
    }

    #[test]
    fn a_sequence_that_cannot_be_worked_out_is_reported() {
        let bad = |seq: &str| {
            let text =
                format!("=sheet S\n\n| N |\n| - |\n| * |\n| * |\n\nN := {seq}\n\n=end sheet\n");
            let doc = Document::from_text(&text);
            doc.snapshot()
                .problems
                .first()
                .map(|p| p.message.clone())
                .unwrap_or_default()
        };
        assert!(bad("1, 2, 5 ... Inf").contains("neither an arithmetic nor a geometric"));
        assert!(bad("2025-01-01, 2025-01-05, 2025-01-20 ... Inf").contains("evenly spaced"));
        assert!(bad("$-1 + 1 ... Inf").contains("term to start from"));
    }

    #[test]
    fn a_quantity_column_is_set_right() {
        let doc = Document::from_text(include_str!("../../examples/showcase/codata.omx"));
        let t = &doc.snapshot().sheets[0];
        assert_eq!(t.name, "CODATA2022");
        for (r, row) in t.rows.iter().enumerate() {
            assert!(row[2].numeric, "row {r}: {:?}", row[2].display);
        }
        let c = &t.columns[2];
        assert_eq!((c.ty.as_str(), c.declared), ("Quantity", true), "{c:?}");
        assert_eq!(c.unit, "", "{c:?}");
        // The pane can set the unit-less format on it and take it off.
        let mut doc = Document::from_text(
            "=sheet S\n\nV : Quantity\n\n| V |\n| --- |\n| 5kg |\n\n=end sheet\n",
        );
        assert_eq!(doc.set_column_format(0, &[0], Some("; .10g")), Ok(()));
        assert!(
            doc.text().contains("V : Quantity[; .10g]"),
            "{}",
            doc.text()
        );
        // A quantity shown cut says its whole value in the footer.
        let mut cut =
            Document::from_text("=sheet S\n\n| V |\n| --- |\n| = 1m / 3 |\n\n=end sheet\n");
        let cell = &cut.snapshot().sheets[0].rows[0][0];
        assert!(cell.exact.is_some(), "{cell:?}");
        let _ = &mut cut;
        assert_eq!(doc.set_column_format(0, &[0], None), Ok(()));
        assert!(doc.text().contains("V : Quantity\n"), "{}", doc.text());
    }

    #[test]
    fn snapshot_shows_values_and_sources() {
        let doc = Document::from_text(SALES);
        let t = &doc.snapshot().sheets[0];
        assert_eq!(t.name, "Sales");
        assert_eq!(t.columns.len(), 5);
        assert_eq!(t.columns[3].formula.as_deref(), Some("Revenue - Cost"));
        assert_eq!(col(&doc, 0, 3), ["40", "50"]);
        assert_eq!(t.rows[0][1].source, "100");
        assert_eq!(t.rows[0][3].source, "= Revenue - Cost");
        assert!(t.rows[0][1].numeric && !t.rows[0][0].numeric);
        assert_eq!(doc.snapshot().consts[0].display, "20%");
        assert!(doc.snapshot().problems.is_empty());
    }

    #[test]
    fn sorting_rearranges_the_rows_in_one_undoable_step() {
        let file = "=sheet T\n\nName | N\nb | 2\na | 3\nc |\nd | 2\n\n=end sheet\n";
        let mut doc = Document::from_text(file);
        // Ascending: the empty cell first, the tie in the order it came.
        doc.sort_rows(0, 1, false).expect("sorts");
        assert_eq!(col(&doc, 0, 0), ["c", "b", "d", "a"]);
        // The text itself is rearranged, so it stays so once saved.
        assert!(
            doc.text()
                .contains("| c    |     |\n| b    | 2   |\n| d    | 2   |\n| a    | 3   |")
        );
        doc.sort_rows(0, 1, true).expect("sorts");
        assert_eq!(col(&doc, 0, 0), ["a", "b", "d", "c"]);
        // Two steps, each undone on its own; an edit is counted, and an
        // undo or a redo is not.
        assert_eq!(doc.edit_count(), 2);
        assert!(doc.undo() && doc.undo());
        assert_eq!(doc.text(), file);
        assert!(doc.redo() && doc.undo());
        assert_eq!(doc.edit_count(), 2);
        // Sorting what is sorted adds no step.
        doc.sort_rows(0, 0, false).expect("sorts");
        let steps = doc.can_undo();
        doc.sort_rows(0, 0, false).expect("sorts");
        assert!(steps);
        assert!(doc.undo());
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_calculated_sheet_is_sorted_by_its_expression() {
        let file =
            "=sheet T\n\nName | N\nb | 2\na | 3\nc | 1\n\n=end sheet\n\n=sheet V := T |> head(3)\n";
        let mut doc = Document::from_text(file);
        doc.sort_rows(1, 1, true).expect("sorts");
        assert!(
            doc.text()
                .contains("=sheet V := T |> head(3) |> sort(N, desc)"),
            "{}",
            doc.text()
        );
        assert_eq!(col(&doc, 1, 0), ["a", "b", "c"]);
        // A second sort takes the place of the first rather than following it.
        doc.sort_rows(1, 0, false).expect("sorts");
        assert!(
            doc.text()
                .contains("=sheet V := T |> head(3) |> sort(Name)\n"),
            "{}",
            doc.text()
        );
        assert_eq!(col(&doc, 1, 0), ["a", "b", "c"]);
        // One step each, and the rows of `T` itself untouched.
        assert_eq!(col(&doc, 0, 0), ["b", "a", "c"]);
        assert!(doc.undo() && doc.undo());
        assert_eq!(doc.text(), file);
        assert_eq!(without_last_sort("T |> resort(N)"), "T |> resort(N)");
    }

    #[test]
    fn clearing_a_unit_leaves_a_quantity_with_none() {
        let text = "=sheet T\n\nW : Mass[g]\n\n| W |\n| - |\n| 5 |\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        // The type alone keeps the unit that is in its format; clearing it
        // takes the format as well.
        assert!(doc.set_column_types(0, &[0], Some("Quantity")));
        assert!(doc.text().contains("W : Quantity[g]"), "{}", doc.text());
        assert_eq!(doc.set_column_format(0, &[0], None), Ok(()));
        assert!(doc.text().contains("W : Quantity\n"), "{}", doc.text());
    }

    #[test]
    fn a_formula_column_takes_a_type_and_a_format_even_on_a_view() {
        let text = "=sheet T\n\nA | B\n1 | *\n2 | *\n\nB := A * 2\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert!(doc.set_column_types(0, &[1], Some("Decimal")));
        assert_eq!(doc.set_column_format(0, &[1], Some(".2f")), Ok(()));
        assert!(doc.text().contains("B : Decimal[.2f]"), "{}", doc.text());
        let v = "=view P := dataframe['titanic.parquet']\n\nFare : Float\n\nDouble := Fare * 2\n\n=end view\n";
        let mut doc = Document::from_text(v);
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        assert!(doc.set_column_types(0, &[1], Some("Float")));
        assert_eq!(doc.set_column_format(0, &[1], Some(".1f")), Ok(()));
        assert!(doc.text().contains("Double : Float[.1f]"), "{}", doc.text());
        // The file's own column takes a format, not a type.
        assert!(!doc.set_column_types(0, &[0], Some("Integer")));
        assert_eq!(doc.set_column_format(0, &[0], Some(".2f")), Ok(()));
        assert!(doc.text().contains("Fare   : Float[.2f]"), "{}", doc.text());
        assert_eq!(doc.set_column_format(0, &[0], None), Ok(()));
        assert!(doc.text().contains("Fare   : Float\n"), "{}", doc.text());
    }

    #[test]
    fn decorators_move_among_the_columns_of_a_view() {
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nName : String\nPclass : Integer\nFare : Float\n\nDouble := Fare * 2\n\n=end view\n";
        let mut doc = Document::from_text(text);
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        let names = |d: &Document| -> Vec<String> {
            d.snapshot().sheets[0]
                .columns
                .iter()
                .map(|c| c.name.clone())
                .collect()
        };
        assert_eq!(names(&doc), ["Name", "Pclass", "Fare", "Double"]);
        // Into the middle of the file's columns, and back to the end.
        assert_eq!(doc.move_columns(0, 3, 1, 1), Ok(()));
        assert_eq!(names(&doc), ["Name", "Double", "Pclass", "Fare"]);
        assert_eq!(doc.move_columns(0, 1, 1, 3), Ok(()));
        assert_eq!(names(&doc), ["Name", "Pclass", "Fare", "Double"]);
        // The file's own columns stay where they are.
        assert!(doc.move_columns(0, 0, 1, 2).is_err());
        // A new decorator goes where it is asked, first or in the middle.
        assert_eq!(doc.insert_computed(0, 2, "Mid", "Fare + 1"), Ok(()));
        assert_eq!(names(&doc), ["Name", "Pclass", "Mid", "Fare", "Double"]);
        assert_eq!(doc.insert_computed(0, 0, "Top", "Fare + 2"), Ok(()));
        assert_eq!(
            names(&doc),
            ["Top", "Name", "Pclass", "Mid", "Fare", "Double"]
        );
        // A decorator goes, a file's column does not.
        assert_eq!(doc.delete_columns(0, 3, 1), Ok(()));
        assert_eq!(names(&doc), ["Top", "Name", "Pclass", "Fare", "Double"]);
        assert!(doc.delete_columns(0, 1, 1).is_err());
        assert!(doc.undo());
        assert_eq!(
            names(&doc),
            ["Top", "Name", "Pclass", "Mid", "Fare", "Double"]
        );
    }

    #[test]
    fn a_decorator_on_a_view_can_be_renamed_and_the_data_cannot() {
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nName : String\nFare : Float\n\nDouble := Fare * 2\nTriple := Double + Fare\n\n=end view\n";
        let mut doc = Document::from_text(text);
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        assert!(doc.rename_column(0, 1, "Price").is_err());
        assert_eq!(doc.rename_column(0, 2, "Twice"), Ok(()));
        assert!(doc.text().contains("Twice := Fare * 2"), "{}", doc.text());
        assert!(
            doc.text().contains("Triple := Twice + Fare"),
            "{}",
            doc.text()
        );
    }

    #[test]
    fn a_decorator_on_a_view_takes_a_formula_and_the_data_does_not() {
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nName : String\nFare : Float\n\nDouble := Fare * 2\n\n=end view\n";
        let mut doc = Document::from_text(text);
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        let names: Vec<_> = doc.snapshot().sheets[0]
            .columns
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(names, ["Name", "Fare", "Double"]);
        // The file's columns take no edit, and say why; the decorator does.
        assert!(
            doc.read_only_cell(0, 0)
                .is_some_and(|w| w.contains("read-only"))
        );
        assert!(doc.read_only_cell(0, 1).is_some());
        assert_eq!(doc.read_only_cell(0, 2), None);
        assert!(!doc.set_cell(0, 0, 1, "7"));
        assert!(doc.set_column_formula(0, 2, "Fare * 3"));
        assert!(
            doc.text().contains("Double := Fare * 3\n"),
            "{}",
            doc.text()
        );
        // A sheet calculated from an expression has no cell of its own.
        let calc = format!("{text}\n\n=sheet Top := Passengers |> head(2)\n");
        let mut doc = Document::from_text(&calc);
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        assert!(doc.read_only_cell(1, 0).is_some());
    }

    #[test]
    fn the_source_row_of_a_sorted_view_is_the_file_row() {
        let table = "=view Passengers := dataframe['titanic.parquet']\n\nName : String\nFare : Float\n\n=end view\n";
        let mut doc = Document::from_text(table);
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        // Unsorted, the row shown is the row of the file.
        assert_eq!(doc.source_row(0, 0), 0);
        assert_eq!(doc.source_row(0, 7), 7);
        // Sorted in the grid, the top row shown is another row of the file.
        doc.sort_rows(0, 1, true).expect("sorts");
        assert_ne!(doc.source_row(0, 0), 0);
        let at = doc.source_row(0, 0);
        assert_eq!(doc.snapshot().sheets[0].rows[0][1].display, "5.123292e2");
        // A sheet that does not exist is left as it was.
        assert_eq!(doc.source_row(9, 4), 4);
        let _ = at;
    }

    #[test]
    fn a_formula_copied_to_another_sheet_is_made_to_read_where_it_read() {
        let cols: Vec<String> = ["A", "B"].iter().map(|c| c.to_string()).collect();
        let q = |cell: &str| qualified(cell, "T", &cols);
        // An index with no sheet name is into the sheet it came from.
        assert_eq!(q("= [A; *-1] * 2"), "= T[A; *-1] * 2");
        assert_eq!(q("=[B; 3]"), "=T[B; 3]");
        // A column named on its own is that column of the cell's own row.
        assert_eq!(q("= A + B"), "= T[A; *] + T[B; *]");
        // A name that is no column of the sheet is left, and so is a sheet
        // already named, and anything that is not a formula.
        assert_eq!(q("= A * Rate"), "= T[A; *] * Rate");
        assert_eq!(q("= U[A; 1] + [B; 2]"), "= U[A; 1] + T[B; 2]");
        assert_eq!(q("5"), "5");
        assert_eq!(q("= 1 +"), "= 1 +");
        // Formed again, it reads the same.
        assert_eq!(q(&q("= [A; 1] + B")), q("= [A; 1] + B"));
    }

    #[test]
    fn a_table_is_sorted_in_the_grid_alone() {
        let table = "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\nSiblings : Integer from 'Siblings/Spouses Aboard'\nParents : Integer from 'Parents/Children Aboard'\n\n=end view\n";
        let mut doc = Document::from_text(table);
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        doc.sort_rows(0, 5, true).expect("sorts");
        let rows = &doc.snapshot().sheets[0].rows;
        assert_eq!(rows.len(), 887);
        assert_eq!(rows[0][5].display, "5.123292e2");
        assert_eq!(rows[0][2].display, "Miss. Anna Ward");
        // Nothing is written, so there is nothing to save; but the sort is
        // a step, so there is something to undo.
        assert_eq!(doc.text(), table);
        assert!(doc.can_undo());
        // The order holds through a rebuild, and a second sort starts from
        // it: the ties at 512.3292 stay in the order the first one gave.
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        assert_eq!(
            doc.snapshot().sheets[0].rows[0][2].display,
            "Miss. Anna Ward"
        );
        doc.sort_rows(0, 1, false).expect("sorts");
        let rows = &doc.snapshot().sheets[0].rows;
        assert_eq!(rows[0][1].display, "1");
        assert_eq!(rows[0][2].display, "Miss. Anna Ward");
    }

    #[test]
    fn a_table_sort_is_a_step_to_undo_and_redo() {
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\nSiblings : Integer from 'Siblings/Spouses Aboard'\nParents : Integer from 'Parents/Children Aboard'\n\n=end view\n\n=sheet Notes\n\nA\n1\n\n=end sheet\n";
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
        // Held whole, and paged as a big table is.
        for paged in [false, true] {
            let mut doc = Document::from_text(text);
            doc.set_base(base);
            if paged {
                doc.set_paged_rows(100);
            }
            assert_eq!(doc.snapshot().sheets[0].paged, paged);
            let names = |doc: &Document| -> Vec<String> {
                doc.rows(0, 0, 3)
                    .into_iter()
                    .map(|r| r[2].display.clone())
                    .collect()
            };
            let unsorted = names(&doc);
            let edits = doc.edit_count();

            doc.sort_rows(0, 5, true).expect("sorts");
            let by_fare = names(&doc);
            assert_ne!(by_fare, unsorted, "paged {paged}");
            assert_eq!(doc.edit_count(), edits + 1);
            // The same sort again changes nothing and is no step.
            doc.sort_rows(0, 5, true).expect("sorts");
            assert_eq!(doc.undo_mark(), 1);

            assert!(doc.undo());
            assert_eq!(names(&doc), unsorted, "undone, paged {paged}");
            assert!(!doc.can_undo());
            assert!(doc.redo());
            assert_eq!(names(&doc), by_fare, "redone, paged {paged}");

            // A sort, an edit of the text, and a second sort, undone one at
            // a time: each takes back its own step and only that.
            assert!(doc.set_cell(1, 0, 0, "2"));
            let edited = doc.text().to_string();
            assert_ne!(edited, text);
            doc.sort_rows(0, 2, false).expect("sorts");
            let by_name = names(&doc);
            assert_ne!(by_name, by_fare);
            assert_eq!(doc.text(), edited, "a sort writes nothing");
            assert!(doc.undo());
            assert_eq!(names(&doc), by_fare);
            assert_eq!(doc.text(), edited);
            assert!(doc.undo());
            assert_eq!(names(&doc), by_fare, "the edit's undo keeps the order");
            assert_eq!(doc.text(), text);
            assert!(doc.undo());
            assert_eq!(names(&doc), unsorted);
            // And forward again, through all three.
            assert!(doc.redo() && doc.redo() && doc.redo());
            assert_eq!(names(&doc), by_name);
            assert_eq!(doc.text(), edited);
        }
    }

    #[test]
    fn a_filter_holds_through_a_sort() {
        let file = "=sheet T\n\nName : Text\nN : Decimal[.2f]\n\n| Name | N |\n| --- | --- |\n| Coffee | -0.04 |\n| Cake | 0.0 |\n| Tea | 2.25 |\n\n=end sheet\n";
        let mut doc = Document::from_text(file);
        let f = vec![("N".to_string(), "* > 1".to_string())];
        assert_eq!(doc.shown_rows(0, &f), Ok(vec![2]));
        doc.sort_rows(0, 1, true).unwrap();
        assert_eq!(doc.shown_rows(0, &f), Ok(vec![0]));
        doc.sort_rows(0, 1, false).unwrap();
        assert_eq!(doc.shown_rows(0, &f), Ok(vec![2]));
    }

    #[test]
    fn a_filter_shows_the_rows_its_expressions_are_true_of() {
        let file = "=sheet T\n\nName | N\nb | 2\na | 10\nc |\nd | 2\n\n=end sheet\n";
        let doc = Document::from_text(file);
        let shown = |filters: &[(&str, &str)]| {
            let filters: Vec<(String, String)> = filters
                .iter()
                .map(|(n, e)| (n.to_string(), e.to_string()))
                .collect();
            doc.shown_rows(0, &filters)
        };
        assert_eq!(shown(&[]), Ok(vec![0, 1, 2, 3]));
        assert_eq!(shown(&[("N", "* == 2")]), Ok(vec![0, 3]));
        // An empty cell fails every comparison (D165), and is asked for.
        assert_eq!(shown(&[("N", "* != 2")]), Ok(vec![1]));
        assert_eq!(shown(&[("N", "* != 2 or * == ''")]), Ok(vec![1, 2]));
        assert_eq!(shown(&[("N", "* != 2 or *.is_null()")]), Ok(vec![1, 2]));
        assert_eq!(shown(&[("N", "0 < * <= 5")]), Ok(vec![0, 3]));
        assert_eq!(shown(&[("N", "N > 5")]), Ok(vec![1]));
        // Any function, the file's own included.
        assert_eq!(shown(&[("N", "sqrt(*) > 3")]), Ok(vec![1]));
        assert_eq!(shown(&[("N", "floor(* / 3) == 3")]), Ok(vec![1]));
        assert_eq!(shown(&[("N", "abs(* - 10) < 5")]), Ok(vec![1]));
        assert_eq!(
            shown(&[("Name", "*.starts_with('a'..'b')")]),
            Ok(vec![0, 1])
        );
        assert_eq!(shown(&[("N", "*.is_first_distinct()")]), Ok(vec![0, 1, 2]));
        // Each column's filter, all at once.
        assert_eq!(
            shown(&[("N", "* == 2 or * > 5"), ("Name", "* != 'b'")]),
            Ok(vec![1, 3])
        );
        // A column the sheet has not got, and an empty expression, hide nothing.
        assert_eq!(
            shown(&[("Gone", "* == 1"), ("N", "  ")]),
            Ok(vec![0, 1, 2, 3])
        );
        // What is wrong is said, by column, before a row is read.
        let wrong = shown(&[("N", "* == 'x'")]).unwrap_err();
        assert!(wrong.starts_with("N: "), "{wrong}");
        assert!(shown(&[("N", "* >")]).unwrap_err().starts_with("N: "));
        let other = shown(&[("N", "Name == 'b'")]).unwrap_err();
        assert!(other.contains("its own column"), "{other}");
        assert!(
            shown(&[("N", "* + 1")])
                .unwrap_err()
                .contains("true or false")
        );
        // And checked alone, as the popup does with each key.
        assert_eq!(doc.check_filter(0, 1, "0 < * <= 5"), Ok(()));
        assert_eq!(
            doc.check_filter(0, 1, "*.year() == 2025").map_err(|_| ()),
            Err(())
        );
        assert!(
            doc.check_filter(0, 0, "*.matches('(')")
                .unwrap_err()
                .contains("regex")
        );
    }

    #[test]
    fn a_paged_table_shows_what_a_held_one_does() {
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\nSiblings : Integer from 'Siblings/Spouses Aboard'\nParents : Integer from 'Parents/Children Aboard'\n\nTwice := Fare * 2\n\n=end view\n\n=sheet Firsts := Passengers |> filter(Pclass == 1)\n";
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
        let mut held = Document::from_text(text);
        held.set_base(base);
        let mut paged = Document::from_text(text);
        paged.set_base(base);
        paged.set_paged_rows(100);
        let shown = |doc: &Document,
                     sheet: usize,
                     from: usize,
                     count: usize|
         -> Vec<Vec<(String, String, Option<String>)>> {
            doc.rows(sheet, from, count)
                .into_iter()
                .map(|row| {
                    row.into_iter()
                        .map(|c| (c.display, c.source, c.error))
                        .collect()
                })
                .collect()
        };
        for sheet in 0..2 {
            let (h, p) = (
                &held.snapshot().sheets[sheet],
                &paged.snapshot().sheets[sheet],
            );
            assert!(!h.paged && p.paged, "sheet {sheet}");
            assert!(p.rows.is_empty(), "a paged sheet holds no rows");
            assert_eq!(h.nrows, p.nrows);
            assert_eq!(paged.row_count(sheet), h.rows.len());
            let n = h.nrows;
            // The start, a block across the middle, and past the end.
            for (from, count) in [(0, 30), (n / 2 - 7, 30), (n - 5, 30), (n, 5)] {
                assert_eq!(
                    shown(&paged, sheet, from, count),
                    shown(&held, sheet, from, count),
                    "{sheet} {from}"
                );
            }
            assert_eq!(
                paged.summary(sheet, (3, 0), (90, 8)),
                held.summary(sheet, (3, 0), (90, 8))
            );
        }
        let hide = vec![("Sex".to_string(), "* != 'male'".to_string())];
        assert_eq!(paged.shown_rows(0, &hide), held.shown_rows(0, &hide));
        // Sorted in the grid, by a column of the file and by a formula.
        for col in [5, 8] {
            held.sort_rows(0, col, true).unwrap();
            paged.sort_rows(0, col, true).unwrap();
            assert_eq!(
                shown(&paged, 0, 0, 40),
                shown(&held, 0, 0, 40),
                "sorted by {col}"
            );
            assert_eq!(
                shown(&paged, 0, 850, 40),
                shown(&held, 0, 850, 40),
                "sorted by {col}"
            );
            assert_eq!(paged.shown_rows(0, &hide), held.shown_rows(0, &hide));
        }
    }

    #[test]
    fn a_paged_summary_answers_as_a_held_one_reading_only_what_is_selected() {
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\nSiblings : Integer from 'Siblings/Spouses Aboard'\nParents : Integer from 'Parents/Children Aboard'\n\nTwice := Fare * 2\n\n=end view\n\n=sheet Firsts := Passengers |> filter(Pclass == 1)\n";
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
        let mut held = Document::from_text(text);
        held.set_base(base);
        let mut paged = Document::from_text(text);
        paged.set_base(base);
        paged.set_paged_rows(100);

        // One column of a fresh document is the only column read for it.
        let before = paged.engine.as_ref().unwrap().reads();
        let n = held.snapshot().sheets[0].nrows;
        assert_eq!(
            paged.summary(0, (0, 5), (n - 1, 5)),
            held.summary(0, (0, 5), (n - 1, 5))
        );
        let read: Vec<_> = paged.engine.as_ref().unwrap().reads()[before.len()..].to_vec();
        assert!(
            read.iter().all(|&rc| rc == (0, 5)),
            "a summary of Fare read {read:?}"
        );

        let blocks = |doc: &Document, sheet: usize| {
            let n = doc.snapshot().sheets[sheet].nrows;
            [
                ((0, 0), (n - 1, 8)),       // everything, across many blocks
                ((150, 4), (640, 6)),       // starts and ends inside a block
                ((99, 5), (100, 5)),        // either side of a block's edge
                ((n - 3, 0), (n + 50, 20)), // past the last row and column
                ((n, 0), (n + 5, 8)),       // no rows at all
            ]
        };
        for sheet in 0..2 {
            for (from, to) in blocks(&held, sheet) {
                let got = paged.summary(sheet, from, to);
                assert_eq!(got, held.summary(sheet, from, to), "{sheet} {from:?}");
                assert!(got.is_some());
            }
        }
        // Sorted in the grid, by a column of the file and by a formula: the
        // same rows in a new order, so the same count and the same sum.
        for col in [5, 8] {
            held.sort_rows(0, col, false).unwrap();
            paged.sort_rows(0, col, false).unwrap();
            for (from, to) in blocks(&held, 0) {
                assert_eq!(
                    paged.summary(0, from, to),
                    held.summary(0, from, to),
                    "sorted by {col}, {from:?}"
                );
            }
        }
    }

    #[test]
    fn a_column_read_whole_is_kept_across_an_edit() {
        // A copy of its own, since the file is changed below.
        let dir = std::env::temp_dir().join(format!("omasheet-kept-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("titanic.parquet");
        std::fs::copy(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/titanic.parquet"),
            &file,
        )
        .unwrap();
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\n\nTwice := Fare * 2\n\n=end view\n";
        let mut doc = Document::from_text(text);
        doc.set_base(&dir);
        doc.set_paged_rows(100);
        // A fresh cache over the paged document: the first build above was
        // of a table small enough to calculate whole.
        doc.set_column_budget(1 << 30);
        // Opening reads no column whole: the formula column is calculated
        // for the rows shown, so what it reads of the file is a window.
        assert_eq!(doc.column_cache().misses, 0, "nothing wants a whole column");

        // A sort reads the column it sorts by, whole, and keeps it.
        doc.sort_rows(0, 5, false).unwrap();
        let opened = doc.column_cache();
        assert!(opened.misses > 0, "a sort reads a column from the file");
        assert_eq!(opened.entries, opened.misses, "and keeps each of them");
        assert!(opened.bytes > 0);

        // An edit rebuilds the engine, which starts with none of its
        // columns. What it needs of the file's, it takes from the cache.
        assert!(doc.set_text(&format!("{text}Thrice := Fare * 3\n")));
        doc.sort_rows(0, 5, true).unwrap();
        let edited = doc.column_cache();
        assert_eq!(edited.misses, opened.misses, "nothing read again");
        assert!(edited.hits > opened.hits, "the column came from the cache");
        assert!(doc.set_text(text));
        doc.sort_rows(0, 5, false).unwrap();
        assert_eq!(doc.column_cache().misses, opened.misses);

        // The file changed under it: the kept column is not the file's.
        let changed = std::fs::read(&file).unwrap();
        std::fs::write(&file, &changed).unwrap();
        let bumped = std::fs::File::options().write(true).open(&file).unwrap();
        bumped
            .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
            .unwrap();
        assert!(doc.set_text(&format!("{text}Again := Fare * 4\n")));
        doc.sort_rows(0, 5, true).unwrap();
        assert!(
            doc.column_cache().misses > opened.misses,
            "a file changed since is read again"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_table_held_whole_is_not_also_kept_as_columns_and_the_cache_gives_way() {
        let dir = std::env::temp_dir().join(format!("omasheet-share-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("titanic.parquet");
        std::fs::copy(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/titanic.parquet"),
            &file,
        )
        .unwrap();
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\n\nTwice := Fare * 2\n\n=end view\n";
        let mut doc = Document::from_text(text);
        doc.set_base(&dir);
        doc.set_paged_rows(100);
        doc.set_column_budget(10_000_000);
        doc.sort_rows(0, 5, false).unwrap();
        let kept = doc.column_cache();
        assert!(kept.entries > 0 && kept.bytes > 0, "{kept:?}");
        assert_eq!(kept.budget, 10_000_000);

        let want = doc.to_hold().remove(0);
        let whole = crate::table::read_whole(&want.path, &want.columns).unwrap();
        let held_bytes = whole.bytes;
        assert!(held_bytes > 0);
        assert!(doc.hold(want.path.clone(), whole));
        let after = doc.column_cache();
        assert_eq!(after.entries, 0, "its columns are the table's now");
        assert_eq!(after.bytes, 0);
        assert_eq!(after.budget, 10_000_000 - held_bytes, "the budget gave way");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_scroll_reads_the_file_once_for_many_frames() {
        use polars::prelude::*;
        let dir = std::env::temp_dir().join(format!("omasheet-ahead-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rows = 40_000usize;
        let mut frame = df!["N" => (0..rows as i64).collect::<Vec<i64>>()].unwrap();
        let mut file = std::fs::File::create(dir.join("n.parquet")).unwrap();
        ParquetWriter::new(&mut file)
            .with_row_group_size(Some(1_000))
            .finish(&mut frame)
            .unwrap();
        let mut doc = Document::from_text("=view T := dataframe['n.parquet']\n");
        doc.set_base(&dir);
        doc.set_paged_rows(100);
        let read = |doc: &Document| doc.engine.as_ref().unwrap().rows_read();
        let first_cell = |doc: &Document, from: usize| doc.rows(0, from, 40)[0][0].display.clone();
        let before = read(&doc);

        // The first screen reads a window around it, not the 40 rows alone.
        assert_eq!(first_cell(&doc, 0), "0");
        let first = read(&doc) - before;
        assert!(first > 40 && first < rows, "{first} rows read");

        // A scroll of three rows at a time, a thousand steps, stays in it.
        for step in 0..1_000 {
            let from = step * 3;
            assert_eq!(first_cell(&doc, from), from.to_string());
        }
        assert_eq!(read(&doc) - before, first, "nothing read again");

        // A jump out of the window reads one more, and what it shows is
        // right at the very end as well.
        assert_eq!(first_cell(&doc, 20_000), "20000");
        let jumped = read(&doc) - before;
        assert!(jumped > first);
        assert_eq!(first_cell(&doc, rows - 40), (rows - 40).to_string());
        let last = doc.rows(0, rows - 40, 40);
        assert_eq!(last.last().unwrap()[0].display, (rows - 1).to_string());
        // Back in a window already read, nothing more is read.
        let settled = read(&doc);
        assert_eq!(first_cell(&doc, rows - 100), (rows - 100).to_string());
        assert_eq!(read(&doc), settled);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_jump_reads_every_columns_window_and_shows_the_right_rows() {
        use polars::prelude::*;
        let dir = std::env::temp_dir().join(format!("omasheet-side-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rows = 40_000usize;
        // Six columns, a cell of which says which row and column it is.
        let columns: Vec<Column> = (0..6)
            .map(|j| {
                Column::new(
                    format!("C{j}").into(),
                    (0..rows as i64).map(|r| r * 10 + j).collect::<Vec<i64>>(),
                )
            })
            .collect();
        let mut frame = DataFrame::new_infer_height(columns).unwrap();
        let mut file = std::fs::File::create(dir.join("six.parquet")).unwrap();
        ParquetWriter::new(&mut file)
            .with_row_group_size(Some(1_000))
            .finish(&mut frame)
            .unwrap();
        let mut doc = Document::from_text("=view T := dataframe['six.parquet']\n");
        doc.set_base(&dir);
        doc.set_paged_rows(100);
        let read = |doc: &Document| doc.engine.as_ref().unwrap().rows_read();
        let shown = |doc: &Document, from: usize| -> Vec<Vec<String>> {
            doc.rows(0, from, 40)
                .iter()
                .map(|row| row.iter().map(|c| c.display.clone()).collect())
                .collect()
        };
        let expect = |from: usize| -> Vec<Vec<String>> {
            (from..from + 40)
                .map(|r| (0..6).map(|j| (r * 10 + j).to_string()).collect())
                .collect()
        };
        let before = read(&doc);

        // A jump to the middle: all six columns' windows, read at once, and
        // every cell is the cell of that row and column.
        assert_eq!(shown(&doc, 20_000), expect(20_000));
        let window = 40 + 2 * 8_192;
        assert_eq!(read(&doc) - before, 6 * window);

        // Scrolling on from there reads nothing, and a jump to the ends is
        // as right as the middle was.
        assert_eq!(shown(&doc, 20_003), expect(20_003));
        assert_eq!(read(&doc) - before, 6 * window);
        assert_eq!(shown(&doc, 0), expect(0));
        assert_eq!(shown(&doc, rows - 40), expect(rows - 40));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_aggregate_over_many_row_groups_is_the_one_over_a_single_group_and_holds_no_column() {
        use polars::prelude::*;
        let dir = std::env::temp_dir().join(format!("omasheet-stream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rows = 30_000usize;
        // Order-sensitive floats with gaps and a NaN, whole numbers with
        // gaps, and dates, the same in both files.
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let floats: Vec<Option<f64>> = (0..rows)
            .map(|i| match i {
                _ if i % 11 == 0 => None,
                12_345 => Some(f64::NAN),
                _ => {
                    let m = (next() % 1_000_000) as f64 / 7.0;
                    let e = 10f64.powi((next() % 17) as i32 - 6);
                    Some(if next() % 2 == 0 { m * e } else { -m * e })
                }
            })
            .collect();
        let ints: Vec<Option<i64>> = (0..rows)
            .map(|i| (i % 7 != 0).then(|| (next() % 2_000_000) as i64 - 1_000_000))
            .collect();
        let days: Vec<Option<i32>> = (0..rows)
            .map(|i| (i % 13 != 0).then(|| 18_000 + (next() % 3_000) as i32))
            .collect();
        // Money in cents, as a decimal column; a column with nothing in it;
        // and one of nothing but NaNs.
        let cents: Vec<Option<f64>> = ints.iter().map(|v| v.map(|n| n as f64 / 100.0)).collect();
        let empty: Vec<Option<f64>> = vec![None; rows];
        let nans: Vec<Option<f64>> = vec![Some(f64::NAN); rows];
        let write = |name: &str, group: usize| {
            let mut frame = df![
                "I" => &ints,
                "F" => &floats,
                "D" => &days,
                "M" => &cents,
                "E" => &empty,
                "Z" => &nans,
            ]
            .unwrap();
            frame = frame
                .lazy()
                .with_columns([
                    col("D").cast(DataType::Date),
                    col("M").cast(DataType::Decimal(18, 2)),
                ])
                .collect()
                .unwrap();
            let mut file = std::fs::File::create(dir.join(name)).unwrap();
            ParquetWriter::new(&mut file)
                .with_row_group_size(Some(group))
                .finish(&mut frame)
                .unwrap();
        };
        write("many.parquet", 1_000);
        write("one.parquet", rows);
        let text = |file: &str| {
            format!(
                "=view T := dataframe['{file}']\n\nI : Integer\nF : Float\nD : Date\nM : Decimal\nE : Float\nZ : Float\n\n=end view\n\n\
                 const SumI = T.I.sum()\nconst MeanI = T.I.mean()\nconst MinI = T.I.min()\n\
                 const MaxI = T.I.max()\nconst CountI = T.I.count()\nconst LenI = T.I.len()\n\
                 const SumF = T.F.sum()\nconst MeanF = T.F.mean()\nconst MinF = T.F.min()\n\
                 const MaxF = T.F.max()\nconst CountF = T.F.count()\n\
                 const MinD = T.D.min()\nconst MaxD = T.D.max()\nconst CountD = T.D.count()\n\
                 const SumM = T.M.sum()\nconst MeanM = T.M.mean()\nconst MinM = T.M.min()\n\
                 const MaxM = T.M.max()\nconst CountM = T.M.count()\n\
                 const SumE = T.E.sum()\nconst MeanE = T.E.mean()\nconst MinE = T.E.min()\n\
                 const MaxE = T.E.max()\nconst CountE = T.E.count()\n\
                 const SumZ = T.Z.sum()\nconst MeanZ = T.Z.mean()\nconst MinZ = T.Z.min()\n\
                 const MaxZ = T.Z.max()\nconst CountZ = T.Z.count()\n"
            )
        };
        let run = |file: &str| {
            let mut doc = Document::from_text(&text(file));
            doc.set_base(&dir);
            doc.set_paged_rows(100);
            doc.set_column_budget(1 << 30);
            assert!(
                doc.snapshot().problems.is_empty(),
                "{:?}",
                doc.snapshot().problems
            );
            let shown: Vec<String> = doc
                .snapshot()
                .consts
                .iter()
                .filter(|c| !c.builtin)
                .map(|c| c.display.clone())
                .collect();
            (shown, doc.column_cache())
        };
        let (many, many_cache) = run("many.parquet");
        let (one, one_cache) = run("one.parquet");
        assert_eq!(many.len(), 29);
        assert_eq!(many, one, "streamed and whole answers differ");
        // Streamed, the cache is not asked for the column at all; the file of
        // one row group is read whole, through it.
        // The exceptions are the answers a column with nothing to sum, or
        // nothing but NaNs to take the least of, leaves to the walk: of the
        // 29 over six columns, up to five are read whole, all of them over
        // the empty column or the column of NaNs.
        assert!(
            many_cache.misses <= 5 && many_cache.misses < one_cache.misses,
            "streamed: {many_cache:?}, single group: {one_cache:?}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_formula_column_over_a_big_table_is_calculated_for_the_rows_shown() {
        use polars::prelude::*;
        let dir = std::env::temp_dir().join(format!("omasheet-defer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rows = 40_000usize;
        let mut frame = df!["N" => (0..rows as i64).collect::<Vec<i64>>()].unwrap();
        let mut file = std::fs::File::create(dir.join("n.parquet")).unwrap();
        ParquetWriter::new(&mut file)
            .with_row_group_size(Some(1_000))
            .finish(&mut frame)
            .unwrap();
        let text = "=view T := dataframe['n.parquet']\n\nN : Integer\n\nTwice := N * 2\nThrice := Twice + N\n\n=end view\n";
        let mut doc = Document::from_text(text);
        doc.set_base(&dir);
        doc.set_paged_rows(100);
        // The paged document now, so nothing below is the first build's.
        doc.set_column_budget(1 << 30);
        let reads = |doc: &Document| doc.engine.as_ref().unwrap().rows_read();
        let cells = |doc: &Document, from: usize| -> Vec<Vec<String>> {
            doc.rows(0, from, 40)
                .iter()
                .map(|row| row.iter().map(|c| c.display.clone()).collect())
                .collect()
        };
        let expect = |from: usize| -> Vec<Vec<String>> {
            (from..from + 40)
                .map(|r| vec![r.to_string(), (r * 2).to_string(), (r * 3).to_string()])
                .collect()
        };

        // Nothing was read of the file for the formula columns when the
        // engine ran, and nothing of them calculated: the whole of each
        // would be 40,000 values, and the aggregate over Thrice below, which
        // wants all of it, is the one thing that reads it.
        let opened = reads(&doc);
        assert!(opened < rows, "{opened} values read opening");
        let held_whole = |doc: &Document, c: usize| doc.engine.as_ref().unwrap().holds_whole(0, c);
        assert!(!held_whole(&doc, 1), "Twice is not calculated whole");
        assert!(!held_whole(&doc, 2), "Thrice is not calculated whole");

        // The rows shown are right, a column of formulas over a column of
        // formulas over the file's, at the start, in the middle and at the
        // end, and a scroll on from each reads nothing more.
        for from in [0, 20_000, rows - 40] {
            assert_eq!(cells(&doc, from), expect(from), "from {from}");
        }
        let shown = reads(&doc);
        assert!(shown < rows * 3, "windows, not columns: {shown} read");
        assert_eq!(cells(&doc, rows - 43), expect(rows - 43));
        assert_eq!(reads(&doc), shown, "inside a window already read");
        assert!(!held_whole(&doc, 1) && !held_whole(&doc, 2));

        // An aggregate wants the whole of the column, so it is calculated
        // then, and is the sum of every row of it.
        let total: usize = (0..rows).map(|r| r * 3).sum();
        assert!(doc.set_text(&format!("{text}\nconst Total = T.Thrice.sum()\n")));
        let shown_total = doc.snapshot().consts[0].display.clone();
        assert_eq!(shown_total, total.to_string());
        assert!(held_whole(&doc, 2), "calculated whole when asked for");
        // And what is shown is the same after it was.
        assert_eq!(cells(&doc, 20_000), expect(20_000));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_table_held_whole_answers_as_one_read_from_its_file() {
        // A copy of its own, since the file is changed below.
        let dir = std::env::temp_dir().join(format!("omasheet-hold-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("titanic.parquet");
        std::fs::copy(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/titanic.parquet"),
            &file,
        )
        .unwrap();
        let text = "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\nSiblings : Integer from 'Siblings/Spouses Aboard'\nParents : Integer from 'Parents/Children Aboard'\n\nTwice := Fare * 2\n\n=end view\n";
        let open = || {
            let mut doc = Document::from_text(text);
            doc.set_base(&dir);
            doc.set_paged_rows(100);
            doc
        };
        let (on_disk, mut held) = (open(), open());

        // What there is to hold: the file's eight columns, by the names the
        // file gives them, and not the formula.
        let wanted = held.to_hold();
        assert_eq!(wanted.len(), 1);
        let want = &wanted[0];
        assert_eq!(want.path, file);
        assert_eq!(want.columns.len(), 8);
        assert!(
            want.columns
                .contains(&"Siblings/Spouses Aboard".to_string())
        );
        let whole = crate::table::read_whole(&want.path, &want.columns).unwrap();
        // The estimate errs high, and not by much more than the text costs.
        let size = whole.frame.estimated_size();
        assert!(want.bytes >= size, "estimate {} < {size}", want.bytes);
        assert!(want.bytes < size * 3, "estimate {} vs {size}", want.bytes);

        assert!(held.hold(want.path.clone(), whole.clone()));
        assert!(held.holds(&file));
        assert!(held.to_hold().is_empty(), "nothing more to hold");
        assert!(!held.hold(want.path.clone(), whole.clone()), "held once");
        let n = on_disk.snapshot().sheets[0].nrows;
        let shown = |doc: &Document, from, count| -> Vec<Vec<String>> {
            doc.rows(0, from, count)
                .into_iter()
                .map(|row| row.into_iter().map(|c| c.display).collect())
                .collect()
        };
        for (from, count) in [(0, 30), (n / 2, 30), (n - 5, 30)] {
            assert_eq!(shown(&held, from, count), shown(&on_disk, from, count));
        }
        assert_eq!(
            held.summary(0, (0, 0), (n - 1, 8)),
            on_disk.summary(0, (0, 0), (n - 1, 8))
        );
        let filter = vec![(
            on_disk.snapshot().sheets[0].columns[5].name.clone(),
            "*.is_first_distinct()".to_string(),
        )];
        assert_eq!(held.shown_rows(0, &filter), on_disk.shown_rows(0, &filter));
        // Rows not asked for yet come from memory: with the file taken away
        // they are still there, until a rebuild lets the file go.
        let expected = shown(&on_disk, n / 4, 30);
        let away = dir.join("away.parquet");
        let not_held = open();
        std::fs::rename(&file, &away).unwrap();
        assert_eq!(shown(&held, n / 4, 30), expected);
        assert_ne!(shown(&not_held, n / 4, 30), expected, "the file is gone");
        std::fs::rename(&away, &file).unwrap();

        // The file changed on disk: what was held is not given out again,
        // and a frame read before the change is not taken.
        let mut bytes = std::fs::read(&file).unwrap();
        bytes.extend_from_slice(b"\0");
        std::fs::write(dir.join("other.parquet"), &bytes).unwrap();
        std::fs::rename(dir.join("other.parquet"), &file).unwrap();
        held.set_paged_rows(100);
        assert!(!held.holds(&file), "a changed file is let go");
        assert!(!held.hold(want.path.clone(), whole));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A directory holding `edge.parquet`: 300 rows of the values that
    /// order and show awkwardly, NaN, both infinities, -0.0 beside 0.0,
    /// nulls, empty and accented text, dates, date-times, booleans and
    /// decimals, with ties of each.
    fn edge_file(name: &str) -> std::path::PathBuf {
        use polars::prelude::*;
        // A file of the values that order awkwardly: NaN, both infinities,
        // -0.0 beside 0.0, nulls, empty and accented text, and ties of each.
        let dir = std::env::temp_dir().join(format!("omasheet-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = 300;
        let floats = [
            1.5,
            f64::NAN,
            -0.0,
            0.0,
            2.0,
            f64::NEG_INFINITY,
            f64::INFINITY,
            -3.25,
        ];
        let texts = ["b", "", "B", "é", "a", "ab", "a", "Z"];
        let f: Vec<Option<f64>> = (0..n)
            .map(|i| (i % 9 != 4).then(|| floats[i % floats.len()]))
            .collect();
        let int: Vec<Option<i64>> = (0..n)
            .map(|i| (i % 11 != 0).then_some(((i * 7) % 13) as i64 - 6))
            .collect();
        let text: Vec<Option<&str>> = (0..n)
            .map(|i| (i % 10 != 3).then(|| texts[i % texts.len()]))
            .collect();
        let day: Vec<Option<i32>> = (0..n)
            .map(|i| (i % 12 != 5).then_some(((i * 37) % 50) as i32 + 19_000))
            .collect();
        let at: Vec<Option<i64>> = (0..n)
            .map(|i| (i % 13 != 6).then_some(((i * 53) % 40) as i64 * 3_600_000_000))
            .collect();
        let yes: Vec<Option<bool>> = (0..n).map(|i| (i % 7 != 2).then_some(i % 3 == 0)).collect();
        let mut frame = DataFrame::new_infer_height(vec![
            Column::new("F".into(), f),
            Column::new("I".into(), int),
            Column::new("S".into(), text),
            Column::new("D".into(), day).cast(&DataType::Date).unwrap(),
            Column::new("T".into(), at)
                .cast(&DataType::Datetime(TimeUnit::Microseconds, None))
                .unwrap(),
            Column::new("B".into(), yes),
            Column::new(
                "M".into(),
                (0..n).map(|i| (i % 17) as f64 / 4.0).collect::<Vec<_>>(),
            )
            .cast(&DataType::Decimal(10, 2))
            .unwrap(),
        ])
        .unwrap();
        ParquetWriter::new(std::fs::File::create(dir.join("edge.parquet")).unwrap())
            .finish(&mut frame)
            .unwrap();
        dir
    }

    #[test]
    fn a_table_sorts_by_polars_in_the_order_it_sorts_by_values() {
        let dir = edge_file("sort");
        let titanic = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
        let cases = [
            (
                "=view T := dataframe['edge.parquet']\n",
                dir.to_str().unwrap(),
            ),
            (
                "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\nSiblings : Integer from 'Siblings/Spouses Aboard'\nParents : Integer from 'Parents/Children Aboard'\n\nTwice := Fare * 2\n\n=end view\n",
                titanic,
            ),
        ];
        for (text, base) in cases {
            for paged in [false, true] {
                let mut doc = Document::from_text(text);
                doc.set_base(base);
                if paged {
                    doc.set_paged_rows(100);
                }
                assert_eq!(doc.snapshot().sheets[0].paged, paged);
                let cols = doc.snapshot().sheets[0].columns.len();
                assert!(cols >= 7, "{text}");
                // From the file's order, and again after a sort by the second
                // column, which a later sort's ties keep.
                for first in [None, Some(1)] {
                    if let Some(c) = first {
                        doc.sort_rows(0, c, true).unwrap();
                    }
                    for col in 0..cols {
                        for desc in [false, true] {
                            let polars = doc.order_by_polars(0, col, desc);
                            let name = &doc.snapshot().sheets[0].columns[col].name;
                            assert!(polars.is_some(), "{name} is held by Polars");
                            assert_eq!(
                                polars.unwrap(),
                                doc.order_by_values(0, col, desc),
                                "{name} desc {desc} paged {paged} after {first:?}"
                            );
                        }
                    }
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_filter_takes_any_function_of_its_cell() {
        let d = Document::from_text(
            "fn Big(x) = x > 2\n\n=sheet T\n\n| N | G |\n| --- | --- |\n| 1 | 51.5,-0.1 |\n| 3 | 151,-33 |\n\n=end sheet\n",
        );
        for (column, filter, rows) in [
            ("N", "*.sqrt() > 1", vec![1]),
            ("N", "Big(*)", vec![1]),
            ("N", "*.rank() == 1", vec![0]),
            ("G", "*.lat() < -1°", vec![1]),
            ("G", "*.lon() > 100°", vec![1]),
        ] {
            let shown = d.shown_rows(0, &[(column.into(), filter.into())]);
            assert_eq!(shown, Ok(rows), "{filter}");
        }
    }

    #[test]
    fn a_paged_filter_shows_what_a_held_one_does() {
        let dir = edge_file("filter");
        let titanic = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
        let cases = [
            (
                "=view T := dataframe['edge.parquet']\n",
                dir.to_str().unwrap(),
            ),
            (
                "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\nSiblings : Integer from 'Siblings/Spouses Aboard'\nParents : Integer from 'Parents/Children Aboard'\n\nTwice := Fare * 2\n\n=end view\n",
                titanic,
            ),
        ];
        for (text, base) in cases {
            let mut held = Document::from_text(text);
            held.set_base(base);
            let mut paged = Document::from_text(text);
            paged.set_base(base);
            paged.set_paged_rows(100);
            assert!(paged.snapshot().sheets[0].paged && !held.snapshot().sheets[0].paged);
            for sorted in [false, true] {
                if sorted {
                    held.sort_rows(0, 1, true).unwrap();
                    paged.sort_rows(0, 1, true).unwrap();
                }
                let columns = held.snapshot().sheets[0].columns.clone();
                for column in &columns {
                    let mut tests = vec![
                        "*.is_null()",
                        "not *.is_null()",
                        "*.is_duplicated()",
                        "*.is_first_distinct()",
                    ];
                    match column.ty.as_str() {
                        "Integer" | "Int" | "Decimal" => {
                            tests.extend(["* > 1", "0 < * <= 2", "* in [0, 1]", "* != 1"])
                        }
                        "Float" => tests.extend(["* > 1.5", "0.5 < * <= 30.5", "*.is_finite()"]),
                        "String" => tests.extend([
                            "*.starts_with('A')",
                            "*.starts_with('A'..'M')",
                            "*.contains('a')",
                            "*.to_lowercase().ends_with('e')",
                            "*.len_chars() > 3",
                            "* in ['male', 'b']",
                        ]),
                        _ => {}
                    }
                    for test in tests {
                        let filter = vec![(column.name.clone(), test.to_string())];
                        let want = held.shown_rows(0, &filter);
                        assert!(want.is_ok(), "{} {test}: {want:?}", column.name);
                        assert_eq!(
                            paged.shown_rows(0, &filter),
                            want,
                            "{} {test} sorted {sorted}",
                            column.name
                        );
                    }
                }
                // Two columns filtered at once.
                let two = vec![
                    (columns[0].name.clone(), "not *.is_null()".to_string()),
                    (columns[2].name.clone(), "*.is_first_distinct()".to_string()),
                ];
                assert_eq!(paged.shown_rows(0, &two), held.shown_rows(0, &two));
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_filter_reads_nanoseconds_and_milliseconds_as_a_sheet_does() {
        use polars::prelude::*;
        let dir = std::env::temp_dir().join(format!("omasheet-units-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // One nanosecond before 1970 is 1969-12-31 floored, not 1970-01-01
        // truncated; then a day in March 2019, and an empty cell.
        let ns = [Some(-1i64), Some(1_552_608_000_000_000_123), None];
        let ms = [Some(-1i64), Some(1_552_608_000_000), None];
        let mut frame = DataFrame::new_infer_height(vec![
            Column::new("N".into(), ns)
                .cast(&DataType::Datetime(TimeUnit::Nanoseconds, None))
                .unwrap(),
            Column::new("M".into(), ms)
                .cast(&DataType::Datetime(TimeUnit::Milliseconds, None))
                .unwrap(),
        ])
        .unwrap();
        ParquetWriter::new(std::fs::File::create(dir.join("units.parquet")).unwrap())
            .finish(&mut frame)
            .unwrap();
        for paged in [false, true] {
            let mut doc = Document::from_text("=view T := dataframe['units.parquet']\n");
            doc.set_base(dir.to_str().unwrap());
            if paged {
                doc.set_paged_rows(1);
            }
            for c in ["N", "M"] {
                let shown = |e: &str| doc.shown_rows(0, &[(c.to_string(), e.to_string())]);
                assert_eq!(shown("*.day() == 31"), Ok(vec![0]), "{c} paged {paged}");
                assert_eq!(shown("*.year() == 2019"), Ok(vec![1]), "{c} paged {paged}");
                assert_eq!(shown("* >= 2019-03-15T00:00"), Ok(vec![1]), "{c}");
                assert_eq!(shown("* < 1970-01-01T00:00"), Ok(vec![0]), "{c}");
                assert_eq!(shown("*.is_null()"), Ok(vec![2]), "{c}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Where the copies of the tests that read a CSV or JSON file go: one
    /// place for the whole run, set once, since the environment is the
    /// process's and the tests run side by side.
    fn test_cache() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let dir = std::env::temp_dir().join(format!("omasheet-copies-{}", std::process::id()));
            // SAFETY: before any test reads a source that is copied, and
            // only once.
            unsafe { std::env::set_var("OMASHEET_CACHE", dir) };
        });
    }

    #[test]
    fn a_plot_is_added_over_a_csv_view_that_declares_no_columns() {
        let dir = std::env::temp_dir().join(format!("omasheet-csvp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        test_cache();
        let mut csv = String::from("id,amount\n");
        // Big enough to be read from a sample until its copy is written.
        for i in 0..300_000 {
            csv.push_str(&format!("{i},{}.5\n", i * 2));
        }
        std::fs::write(dir.join("p.csv"), &csv).unwrap();
        let mut doc = Document::from_text("=view T := dataframe['p.csv']\n");
        doc.set_base(dir.to_str().unwrap());
        assert_eq!(doc.add_plot("P", "line", "T"), Ok(()));
        assert_eq!(doc.plot_columns("P"), vec!["id", "amount"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_csv_table_shows_its_sample_and_then_its_copy_alike() {
        let dir = std::env::temp_dir().join(format!("omasheet-csvt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        test_cache();
        let mut csv = String::from("Name,N,X,Day,At\n");
        for i in 0..1500 {
            let name = if i % 7 == 0 {
                "\"Smith, J\"".to_string()
            } else {
                format!("n{i}")
            };
            let n = if i % 11 == 0 {
                String::new()
            } else {
                (i % 13).to_string()
            };
            csv.push_str(&format!(
                "{name},{n},{}.5,2021-06-{:02},2021-06-01 00:{:02}:{:02}\n",
                i % 5,
                i % 28 + 1,
                i % 60,
                i % 59
            ));
        }
        std::fs::write(dir.join("x.csv"), &csv).unwrap();
        let text = "=view T := dataframe['x.csv']\n";
        let open = |screen: bool| {
            let mut doc = if screen {
                Document::on_screen(text, Style::ISO, Names::default())
            } else {
                Document::from_text(text)
            };
            doc.set_base(&dir);
            doc
        };
        let types = |doc: &Document| -> Vec<String> {
            doc.snapshot().sheets[0]
                .columns
                .iter()
                .map(|c| c.ty.clone())
                .collect()
        };
        let shown = |doc: &Document| -> Vec<Vec<String>> {
            doc.rows(0, 0, 1500)
                .into_iter()
                .map(|row| row.into_iter().map(|c| c.display).collect())
                .collect()
        };

        // On a screen, the sample at once, and the copy wanted.
        let mut screen = open(true);
        assert!(
            screen.snapshot().problems.is_empty(),
            "{:?}",
            screen.snapshot().problems
        );
        assert_eq!(screen.snapshot().sheets[0].nrows, crate::table::SAMPLE_ROWS);
        // It says it is a sample, for the grid to say there is more to come.
        assert!(screen.snapshot().sheets[0].sampled);
        assert_eq!(
            types(&screen),
            ["String", "Integer", "Decimal", "Date", "Datetime"]
        );
        let csv_path = dir.join("x.csv");
        assert_eq!(screen.to_convert(), vec![csv_path.clone()]);
        let sample = shown(&screen);
        assert_eq!(
            sample[0],
            ["Smith, J", "", "0.5", "2021-06-01", "2021-06-01T00:00"]
        );

        // Copied, it is the whole file, and its first rows are the sample's.
        crate::table::convert(&csv_path).unwrap();
        assert!(screen.converted(&csv_path));
        assert!(screen.to_convert().is_empty());
        assert_eq!(screen.snapshot().sheets[0].nrows, 1500);
        assert!(!screen.snapshot().sheets[0].sampled);
        assert_eq!(
            types(&screen),
            ["String", "Integer", "Decimal", "Date", "Datetime"]
        );
        assert_eq!(shown(&screen)[..sample.len()], sample[..]);

        // Read where it waits for the copy, the same rows.
        let waited = open(false);
        assert_eq!(shown(&waited), shown(&screen));
        // And the copy filters and sums as a Parquet table does.
        assert_eq!(
            screen
                .shown_rows(0, &[("At".into(), "*.minute() == 0".into())])
                .unwrap()
                .len(),
            25
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_json_table_names_a_sheet_and_shows_its_sample_and_then_its_copy_alike() {
        let dir = std::env::temp_dir().join(format!("omasheet-jsont-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        test_cache();
        let mut rows = Vec::new();
        for i in 0..1500 {
            rows.push(format!(
                "{{\"Name\": \"n{i}\", \"N\": {}, \"X\": {}.5, \"Day\": \"2021-06-{:02}\"}}",
                if i % 11 == 0 {
                    "null".to_string()
                } else {
                    (i % 13).to_string()
                },
                i % 5,
                i % 28 + 1,
            ));
        }
        let book = format!(
            "{{\"Rows\": [{}], \"Other\": [{{\"A\": 1}}, {{\"A\": 2}}]}}",
            rows.join(",")
        );
        std::fs::write(dir.join("book.json"), book).unwrap();
        let text =
            "=view T := dataframe['book.json#Rows']\n\n=view U := dataframe['book.json#Other']\n";
        let open = |screen: bool| {
            let mut doc = if screen {
                Document::on_screen(text, Style::ISO, Names::default())
            } else {
                Document::from_text(text)
            };
            doc.set_base(&dir);
            doc
        };
        let types = |doc: &Document, t: usize| -> Vec<String> {
            doc.snapshot().sheets[t]
                .columns
                .iter()
                .map(|c| c.ty.clone())
                .collect()
        };
        let shown = |doc: &Document, t: usize| -> Vec<Vec<String>> {
            doc.rows(t, 0, 1500)
                .into_iter()
                .map(|row| row.into_iter().map(|c| c.display).collect())
                .collect()
        };

        // On a screen, each sheet's sample at once, and a copy of each wanted.
        let mut screen = open(true);
        assert!(
            screen.snapshot().problems.is_empty(),
            "{:?}",
            screen.snapshot().problems
        );
        assert_eq!(screen.snapshot().sheets[0].nrows, crate::table::SAMPLE_ROWS);
        assert_eq!(screen.snapshot().sheets[1].nrows, 2);
        assert_eq!(types(&screen, 0), ["String", "Integer", "Decimal", "Date"]);
        assert_eq!(types(&screen, 1), ["Integer"]);
        let rows_path = dir.join("book.json#Rows");
        let other_path = dir.join("book.json#Other");
        assert_eq!(
            screen.to_convert(),
            vec![rows_path.clone(), other_path.clone()]
        );
        let sample = shown(&screen, 0);
        assert_eq!(sample[1], ["n1", "1", "1.5", "2021-06-02"]);
        // A null is empty.
        assert_eq!(sample[0][1], "");

        // Copied, each is the whole sheet, and the first rows are the sample's.
        crate::table::convert(&rows_path).unwrap();
        crate::table::convert(&other_path).unwrap();
        assert!(screen.converted(&rows_path));
        assert!(screen.to_convert().is_empty());
        assert_eq!(screen.snapshot().sheets[0].nrows, 1500);
        assert_eq!(screen.snapshot().sheets[1].nrows, 2);
        assert_eq!(shown(&screen, 0)[..sample.len()], sample[..]);
        assert_eq!(shown(&screen, 1), [["1"], ["2"]]);

        // Read where it waits for the copy, the same rows.
        let waited = open(false);
        assert_eq!(shown(&waited, 0), shown(&screen, 0));
        // Filters as a Parquet table does.
        assert_eq!(
            screen
                .shown_rows(0, &[("N".into(), "* == 3".into())])
                .unwrap()
                .len(),
            (0..1500).filter(|i| i % 11 != 0 && i % 13 == 3).count()
        );
        // A sheet that is not there is a diagnostic, not a panic.
        let missing = {
            let mut doc = Document::from_text("=view T := dataframe['book.json#Nope']\n");
            doc.set_base(&dir);
            doc
        };
        assert!(!missing.snapshot().problems.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_aggregate_over_a_copied_file_is_kept_across_edits_and_not_for_another_file() {
        let dir = std::env::temp_dir().join(format!("omasheet-answers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        test_cache();
        let write = |rows: usize, step: usize| {
            let mut csv = String::from("N,X\n");
            for i in 0..rows {
                csv.push_str(&format!("{},{}.5\n", i * step, i % 7));
            }
            std::fs::write(dir.join("a.csv"), csv).unwrap();
        };
        write(5_000, 1);
        let text = "=view T := dataframe['a.csv']\n\nN : Integer\nX : Decimal\n\n=end view\n\n\
                    const SumN = T.N.sum()\nconst SumX = T.X.sum()\nconst MaxN = T.N.max()\n";
        let mut doc = Document::from_text(text);
        doc.set_base(&dir);
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );
        let consts = |doc: &Document| -> Vec<String> {
            doc.snapshot()
                .consts
                .iter()
                .filter(|c| !c.builtin)
                .map(|c| c.display.clone())
                .collect()
        };
        let sum_n: usize = (0..5_000).sum();
        let first = consts(&doc);
        assert_eq!(first[0], sum_n.to_string());
        assert_eq!(first[2], "4999");
        let kept = doc.column_cache();
        assert_eq!(kept.answers, 3, "three answers kept: {kept:?}");
        assert_eq!(kept.answer_hits, 0);

        // An edit that touches none of it rebuilds, and the sums are given
        // from where they were kept: the same answers, none added up again.
        // A float sum is one the engine walks, and is kept as well.
        assert!(doc.set_text(&format!("{text}\nconst Again = 1\n")));
        let after = doc.column_cache();
        assert_eq!(after.answer_hits, 3, "{after:?}");
        assert_eq!(after.misses, kept.misses, "no column was read again");
        assert_eq!(consts(&doc)[..3], first[..]);

        // The file is not the same file now: its copy is another, and what
        // was kept of the first is not given for it.
        write(5_000, 2);
        assert!(doc.set_text(text));
        let again = consts(&doc);
        assert_eq!(again[0], (sum_n * 2).to_string());
        assert_eq!(again[2], "9998");
        assert_eq!(
            doc.column_cache().answer_hits,
            3,
            "nothing kept was given for it"
        );

        // A column declared as another type is another answer.
        let as_float = text.replace("N : Integer", "N : Float");
        assert!(doc.set_text(&as_float));
        // Three for the first copy, three for the second, and the two over
        // `N` again as a float: the sum of `X` is the same answer as it was.
        assert_eq!(doc.column_cache().answers, 8, "kept by the type as well");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_in_the_cache_keeps_its_identity_when_it_is_read() {
        let dir = std::env::temp_dir().join(format!("omasheet-identity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        test_cache();
        std::fs::write(dir.join("b.csv"), "N\n1\n2\n3\n").unwrap();
        let path = dir.join("b.csv");
        let copy = crate::table::convert(&path).unwrap();
        let before = crate::table::identity(&copy);
        // Read for a table, which touches it, a while later.
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(crate::table::located(&path, Copying::Wait).unwrap(), copy);
        assert_eq!(crate::table::identity(&copy), before);
        // A file that is not in the cache has the time it was written.
        let outside = crate::table::identity(&path).unwrap();
        assert!(outside.1.is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_mistake_in_one_sheet_leaves_a_table_its_rows() {
        let table = "=view Passengers := dataframe['titanic.parquet']\n\nSurvived : Integer\nPclass : Integer\nName : String\nSex : String\nAge : Float\nFare : Float\nSiblings : Integer from 'Siblings/Spouses Aboard'\nParents : Integer from 'Parents/Children Aboard'\n\n=end view\n";
        let mut doc = Document::from_text(table);
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"));
        let rows = doc.snapshot().sheets[0].rows.len();
        assert_eq!(rows, 887);
        // A sheet beside it that cannot be calculated.
        let wrong = format!(
            "{table}\n\n=sheet Dearest := Passengers |> sort(Nothing)\n\n=end view\n\n=end view\n"
        );
        assert!(doc.set_text(&wrong));
        assert!(!doc.snapshot().problems.is_empty());
        let passengers = doc
            .snapshot()
            .sheets
            .iter()
            .find(|s| s.name == "Passengers")
            .expect("the table is still a sheet");
        assert_eq!(passengers.rows.len(), rows, "the table lost its rows");
    }

    #[test]
    fn setting_the_text_is_one_step() {
        let mut doc = Document::from_text(SALES);
        assert!(!doc.set_text(SALES));
        assert!(!doc.can_undo());
        assert!(doc.set_text(&SALES.replace("| 100 ", "| 300 ")));
        assert_eq!(col(&doc, 0, 3), ["240", "50"]);
        // Text that is wrong is kept as it is, and said to be wrong.
        let wrong = SALES.replace("Revenue - Cost", "Revenue - Nothing");
        assert!(doc.set_text(&wrong));
        assert_eq!(doc.text(), wrong);
        assert!(!doc.snapshot().problems.is_empty());
        assert!(doc.undo() && doc.undo());
        assert_eq!(doc.text(), SALES);
    }

    #[test]
    fn a_prefixed_value_does_not_set_a_column_type() {
        let text = "=sheet Regs\n\n| Name | Addr |\n| ---- | ---- |\n| a    |      |\n| b    |      |\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        // The first cell gives the type that is shown, and the file says
        // nothing about it: only a type line or setting the type does
        // (D191), and the file keeps the text as it was entered (D186).
        assert!(doc.set_cell(0, 0, 1, "0xFF"));
        assert!(!doc.text().contains("Addr :"), "{}", doc.text());
        assert!(doc.text().contains("| 0xFF "), "{}", doc.text());
        let column = &doc.snapshot().sheets[0].columns[1];
        assert!(!column.declared && column.ty == "Hex");
        // The next cell widens the type, and neither cell is altered.
        assert!(doc.set_cell(0, 1, 1, "255"));
        assert!(!doc.text().contains("Addr :"), "{}", doc.text());
        assert_eq!(doc.snapshot().sheets[0].columns[1].ty, "Integer");
        assert_eq!(col(&doc, 0, 1), ["0xff", "255"]);
        // Setting the type holds every cell to it, and the file still has
        // what was entered: a cell written in another base is an error.
        assert!(doc.set_column_types(0, &[1], Some("Hex")));
        assert_eq!(col(&doc, 0, 1), ["0xff", "#ERROR"]);
        assert!(doc.text().contains("| 255 "), "{}", doc.text());
        // A number entered in a `Binary` column is written in binary.
        let mut doc =
            Document::from_text("=sheet T\n\nA : Binary\n\n| A |\n| - |\n|   |\n\n=end sheet\n");
        assert!(doc.set_cell(0, 0, 0, "0b1111"));
        assert_eq!(col(&doc, 0, 0), ["0b1111"]);
        // A cell of a declared `Hex` column is edited in hex, a negative one
        // so that it reads back (D132).
        let doc = Document::from_text(
            "=sheet T\n\nA : Hex\n\n| A    |\n| ---- |\n| 0xff |\n| -0x1 |\n\n=end sheet\n",
        );
        let rows = &doc.snapshot().sheets[0].rows;
        assert_eq!(
            (rows[0][0].source.as_str(), rows[1][0].source.as_str()),
            ("0xff", "-0x1")
        );
        assert_eq!(rows[1][0].exact, None);
        let mut doc = Document::from_text(SALES);
        assert!(doc.set_cell(0, 0, 1, "0x10"));
        assert!(!doc.text().contains(": Hex"), "{}", doc.text());
    }

    #[test]
    fn deleting_rows_and_columns_keeps_what_formulas_count_to() {
        let text = "=sheet T\n\n| A | B | C |\n| - | - | - |\n| 1 | = [A; 2] |  |\n| 2 | = [A; 0..3].sum() |  |\n| 3 | = [A; 1..3].sum() |  |\n| 4 | = [2; 0] |  |\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert!(doc.delete_rows(0, 1, 1));
        let out = doc.text();
        assert!(out.contains("= [A; 1] "), "{out}");
        assert!(out.contains("= [A; 1..2].sum()"), "{out}");
        let mut doc = Document::from_text(text);
        assert!(doc.delete_rows(0, 3, 1));
        let out = doc.text();
        assert!(out.contains("= [A; 0..2].sum()"), "{out}");
        assert!(out.contains("= [A; 1..2].sum()"), "{out}");
        let mut doc = Document::from_text(text);
        doc.delete_columns(0, 0, 1).unwrap();
        let out = doc.text();
        assert!(out.contains("= [1; 0] "), "{out}");
    }

    #[test]
    fn a_formula_past_its_domain_makes_the_column_complex() {
        let doc = Document::from_text(
            "=sheet T\n\nX | R\n--|--\n-4 | *\n4 | *\n\nR := sqrt(X)\n\n=end sheet\n",
        );
        assert_eq!(doc.snapshot().sheets[0].columns[1].ty, "Complex");
        let doc = Document::from_text(
            "=sheet T\n\nX | R\n--|--\n4 | *\n9 | *\n\nR := sqrt(X)\n\n=end sheet\n",
        );
        assert_eq!(doc.snapshot().sheets[0].columns[1].ty, "Float");
    }

    #[test]
    fn a_column_type_is_set_and_cleared() {
        let mut doc = Document::from_text(SALES);
        assert!(!doc.snapshot().sheets[0].columns[1].declared);
        // The first type line goes above the header row.
        assert!(doc.set_column_types(0, &[2], Some("Decimal")));
        assert!(
            doc.text()
                .contains("=sheet Sales\n\nCost : Decimal\n\n| Month | Revenue")
        );
        let column = &doc.snapshot().sheets[0].columns[2];
        assert!(column.declared && column.ty == "Decimal");
        // The rest follow the header row, their colons in line.
        assert!(doc.set_column_types(0, &[0, 3], Some("String")));
        assert!(
            doc.text()
                .contains("\n\nMonth  : String\nCost   : Decimal\nProfit : String\n\n| Month | ")
        );
        // A formula that does not fit its type is an error, not refused.
        assert!(!doc.snapshot().problems.is_empty());
        assert!(doc.set_column_types(0, &[3], Some("Decimal")));
        assert!(doc.text().contains("Profit : Decimal\n"));
        // The cells are left as written, and whole numbers are not decimals.
        assert!(!doc.snapshot().problems.is_empty());
        assert!(!doc.set_column_types(0, &[3], Some("Decimal")));
        assert!(!doc.set_column_types(0, &[3], Some("Whole")));
        // Cleared one at a time, and the last takes its blank line.
        assert!(doc.set_column_types(0, &[0, 3], None));
        assert!(
            doc.text()
                .contains("=sheet Sales\n\nCost   : Decimal\n\n| Month | ")
        );
        assert!(doc.set_column_types(0, &[1, 2], None));
        assert_eq!(doc.text(), SALES);
        assert!(!doc.set_column_types(0, &[2], None));
        assert!(doc.undo() && doc.undo());
        assert!(doc.text().contains("Profit : Decimal\n"));
    }

    #[test]
    fn a_column_of_quantities_is_set_formatted_and_says_its_unit() {
        // add-si-units: a kind of quantity is a column type, its format a unit.
        let src = "=sheet S\n\n| Weight |\n| ------ |\n| 5kg |\n| 300g |\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        assert_eq!(doc.snapshot().sheets[0].columns[0].unit, "");
        assert!(doc.set_column_types(0, &[0], Some("Mass")));
        let column = &doc.snapshot().sheets[0].columns[0];
        assert!(column.declared && column.ty == "Mass");
        // The unit it is held in, until it is told another.
        assert_eq!(column.unit, "kg");
        assert!(doc.text().contains("Weight : Mass\n"), "{}", doc.text());
        assert!(doc.set_column_format(0, &[0], Some("g")).is_ok());
        assert!(doc.text().contains("Weight : Mass[g]"), "{}", doc.text());
        let snap = doc.snapshot();
        let column = &snap.sheets[0].columns[0];
        assert_eq!(column.unit, "g");
        // The unit is said once, in the head, so the cells are numbers.
        assert!(column.lifted);
        assert_eq!(snap.sheets[0].rows[0][0].display, "5e3");
        assert_eq!(snap.sheets[0].rows[1][0].display, "3e2");
        // A unit of another dimension is refused, and the format kept.
        let why = doc.set_column_format(0, &[0], Some("m")).unwrap_err();
        assert!(why.contains("unit of Mass"), "{why}");
        assert!(doc.text().contains("Mass[g]"));
        // A column that is retyped to another kind drops a unit it cannot keep.
        assert!(doc.set_column_types(0, &[0], Some("Length")));
        assert!(!doc.text().contains("Mass"), "{}", doc.text());
        // And one that has no unit says none.
        assert!(doc.set_column_types(0, &[0], Some("Quantity")));
        assert_eq!(doc.snapshot().sheets[0].columns[0].unit, "");
    }

    #[test]
    fn the_constants_take_a_format_and_are_set_right() {
        let text = include_str!("../../examples/showcase/codata.omx");
        // The file may carry a format of its own; the test starts with none.
        let text: String = text.lines().filter(|l| !l.starts_with("consts [")).fold(
            String::new(),
            |mut out, l| {
                out.push_str(l);
                out.push('\n');
                out
            },
        );
        let mut doc = Document::from_text(&text);
        // Ten significant digits, a space before the unit, unless the file says.
        assert_eq!(doc.const_format(), "; _.10g");
        assert_eq!(doc.snapshot().consts[1].display, "6.62607015e-34 J⋅s");
        assert!(!doc.text().contains("consts ["));
        assert!(doc.snapshot().consts.iter().all(|c| c.numeric));
        assert!(Document::check_const_format(Some("; .9g")).is_ok());
        assert!(Document::check_const_format(Some("; q")).is_err());
        // None is `consts []`, and shows a derived constant cut, as before.
        assert_eq!(doc.set_const_format(None), Ok(()));
        assert!(doc.text().contains("\nconsts []\n"), "{}", doc.text());
        assert_eq!(doc.snapshot().consts[1].display, "6.62607015e-34J.s");
        // Another format is a line of its own, saved, and a reopened file has it.
        assert_eq!(doc.set_const_format(Some("; .9g")), Ok(()));
        assert_eq!(doc.text().matches("consts [").count(), 1);
        assert!(doc.text().contains("\nconsts [; .9g]\n"), "{}", doc.text());
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );
        let reopened = Document::from_text(doc.text());
        assert_eq!(reopened.const_format(), "; .9g");
        assert_eq!(reopened.snapshot().consts[1].display, "6.62607015e-34J⋅s");
        // The default takes the line out; undo brings the last one back.
        assert_eq!(doc.set_const_format(Some("; _.10g")), Ok(()));
        assert!(!doc.text().contains("consts"), "{}", doc.text());
        assert!(doc.undo());
        assert_eq!(doc.const_format(), "; .9g");
    }

    #[test]
    fn a_quantity_with_no_unit_is_offered_formats() {
        let any = format_suggestions("Quantity", "");
        assert_eq!(any.len(), 1, "{any:?}");
        let mass = format_suggestions("Mass", "g");
        assert!(mass.iter().any(|(f, _)| f == "g; .2f"), "{mass:?}");
        // Every one it offers is one the column takes.
        let ty = S::from_name("Mass").unwrap();
        for (f, _) in &mass {
            assert!(Format::parse(f, ty).is_ok(), "{f}");
        }
        assert!(mass.iter().any(|(f, _)| f == "vg"), "{mass:?}");
        // `general` keeps the unit, and comes first, so is what is seeded.
        assert_eq!(format_suggestions("Length", "mm")[0].0, "mm; general");
        assert_eq!(any[0].0, "general");
    }

    #[test]
    fn a_whole_sheet_is_declared_general_keeping_its_units_and_formats() {
        let src = "=sheet S\n\nL : Length[mm]\nM : Mass\nN : Decimal[.2f]\n\n| L | M | N | T |\n| - | - | - | - |\n| 5 | 2 | 1.5 | a |\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        assert!(!doc.sheet_general(0));
        assert_eq!(doc.set_sheet_general(0, true), Ok(()));
        let text = doc.text().to_string();
        assert!(text.starts_with("=sheet S[general]\n"), "{text}");
        // The columns are as they were: the sheet says, and a format of a
        // column's own is kept.
        assert!(
            text.contains("L : Length[mm]\nM : Mass\nN : Decimal[.2f]\n"),
            "{text}"
        );
        assert!(doc.sheet_general(0));
        let shown = |doc: &Document, c: usize| doc.snapshot().sheets[0].rows[0][c].display.clone();
        assert_eq!(shown(&doc, 2), "1.50");
        assert_eq!(doc.set_sheet_general(0, false), Ok(()));
        // Cleared, the types and units stay.
        let text = doc.text().to_string();
        assert!(text.starts_with("=sheet S\n"), "{text}");
        assert!(
            text.contains("L : Length[mm]\nM : Mass\nN : Decimal[.2f]\n"),
            "{text}"
        );
        assert!(!doc.sheet_general(0));
        // One step each.
        assert!(doc.undo());
        assert!(doc.sheet_general(0));
    }

    #[test]
    fn the_prefix_that_suits_is_offered_on_the_unit_without_its_own() {
        for (ty, unit, star) in [
            ("Length", "m", Some("*m")),
            ("Mass", "kg", Some("*g")),
            ("Data", "GiB", Some("*B")),
            ("Time", "s", Some("*s")),
            ("Time", "min", None),
            ("Temperature", "°C", None),
            ("Currency", "EUR", None),
        ] {
            let offered = format_suggestions(ty, unit);
            let found = offered.iter().find(|(f, _)| f.starts_with('*'));
            assert_eq!(found.map(|(f, _)| f.as_str()), star, "{ty}[{unit}]");
        }
    }

    #[test]
    fn a_unit_in_the_row_is_said_apart_from_its_number() {
        let src = "=sheet S\n\nA : Mass[g; v]\nB : Mass[g]\nC : Quantity[; .3g]\n\n| A | B | C |\n| - | - | - |\n| 5kg | 5kg | 2m |\n\n=end sheet\n";
        let doc = Document::from_text(src);
        let row = &doc.snapshot().sheets[0].rows[0];
        assert_eq!(row[0].display, "5000g");
        assert_eq!(row[0].unit.as_deref(), Some("g"));
        // In the head, so not in the row.
        assert_eq!(row[1].display, "5e3");
        assert_eq!(row[1].unit, None);
        assert_eq!(row[2].unit.as_deref(), Some("m"));
    }

    #[test]
    fn a_type_and_its_unit_are_set_in_one_step() {
        let src = "=sheet S\n\n| Dose |\n| ---- |\n| 5mg |\n| 2g |\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        assert!(doc.set_column_types(0, &[0], Some("Mass[mg]")));
        assert!(doc.text().contains("Dose : Mass[mg]"), "{}", doc.text());
        assert_eq!(
            doc.snapshot().sheets[0].rows[1][0].display,
            "2.0000000000000002e3"
        );
        // One step to undo.
        assert!(doc.undo());
        assert!(!doc.text().contains("Mass"), "{}", doc.text());
        // The unit the type holds anyway is the type alone, and takes a unit
        // set before away.
        assert!(doc.set_column_types(0, &[0], Some("Mass[mg]")));
        assert!(doc.set_column_types(0, &[0], Some("Mass[kg]")));
        assert!(doc.text().contains("Dose : Mass\n"), "{}", doc.text());
        // Not a unit of it, or not a type, changes nothing.
        let before = doc.text().to_string();
        assert!(!doc.set_column_types(0, &[0], Some("Mass[m]")));
        assert!(!doc.set_column_types(0, &[0], Some("Mass[")));
        assert_eq!(doc.text(), before);
        assert!(type_spec_problem("Mass[m]").contains("unit of Mass"));
        assert_eq!(type_spec_problem("Length[cm]"), "");
        assert!(!type_spec_problem("Temperature[kV]").is_empty());
        assert_eq!(type_spec_problem("Potential[MV]"), "");
        assert_eq!(unit_spec("MV").unwrap(), "Potential[MV]");
        assert!(unit_spec("KV").is_err());
    }

    #[test]
    fn a_unit_picks_the_kind_of_quantity_and_replaces_any_type() {
        assert_eq!(unit_spec("kg").unwrap(), "Mass[kg]");
        assert_eq!(unit_spec("mg").unwrap(), "Mass[mg]");
        assert_eq!(unit_spec("J").unwrap(), "Energy[J]");
        assert_eq!(unit_spec("N.m").unwrap(), "Torque[N.m]");
        assert_eq!(unit_spec("kN").unwrap(), "Force[kN]");
        assert!(unit_spec("furlong").unwrap_err().contains("not a unit"));
        // A column of text becomes a column of the kind, whatever it was.
        let src = "=sheet S\n\nDose : String\n\n| Dose |\n| ---- |\n| 5mg |\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        assert!(doc.set_column_types(0, &[0], Some(&unit_spec("mg").unwrap())));
        assert!(doc.text().contains("Dose : Mass[mg]"), "{}", doc.text());
        assert!(doc.set_column_types(0, &[0], Some(&unit_spec("m").unwrap())));
        assert!(doc.text().contains("Dose : Length\n"), "{}", doc.text());
    }

    /// The popup's examples are those of `docs/ui-format-popup..md`.
    #[test]
    fn the_popup_examples_are_the_ones_the_md_lists() {
        let md = include_str!("../../docs/ui-format-popup..md");
        let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for line in md.lines() {
            if let Some(title) = line.strip_prefix("## ") {
                sections.push((title.to_string(), Vec::new()));
            } else if let (Some(row), Some((_, rows))) =
                (line.strip_prefix("| `"), sections.last_mut())
                && let Some((f, shows)) = row.split_once("` | ")
            {
                rows.push((f.to_string(), shows.trim_end_matches(" |").to_string()));
            }
        }
        let lists =
            |ty: &str, unit: &str| -> Vec<(String, String)> { format_suggestions(ty, unit) };
        let md_of = |title: &str, unit: &str| -> Vec<(String, String)> {
            sections
                .iter()
                .find(|(t, _)| t == title)
                .unwrap_or_else(|| panic!("no section {title}"))
                .1
                .iter()
                .map(|(f, s)| (f.replace("<u>", unit).replace("<CUR>", unit), s.clone()))
                .collect()
        };
        for (title, ty, unit) in [
            ("no type", "", ""),
            ("Integer", "Integer", ""),
            ("Hex, Rgb", "Hex", ""),
            ("Octal", "Octal", ""),
            ("Binary", "Binary", ""),
            ("Decimal, Float, Percent, Fraction", "Decimal", ""),
            ("Complex", "Complex", ""),
            ("Scientific", "Scientific", ""),
            ("Quantity, with a unit", "Mass", "g"),
            ("Quantity, no unit", "Quantity", ""),
            ("Currency", "Currency", "EUR"),
            ("Date", "Date", ""),
            ("Clock", "Clock", ""),
            ("Datetime", "Datetime", ""),
            ("Duration", "Duration", ""),
            ("Boolean", "Boolean", ""),
            ("String, Email, Url, Uuid", "String", ""),
            ("GPS", "GPS", ""),
            ("Color", "Color", ""),
        ] {
            assert_eq!(lists(ty, unit), md_of(title, unit), "{title}");
        }
        // An angle and a time have the Quantity list, with theirs after the
        // first two lines.
        for (title, ty, unit) in [("Angle", "Angle", "rad"), ("Time", "Time", "s")] {
            let mut want = md_of("Quantity, with a unit", unit);
            let at = 2.min(want.len());
            want.splice(at..at, md_of(title, unit));
            assert_eq!(lists(ty, unit), want, "{title}");
        }
    }

    #[test]
    fn every_format_offered_is_one_the_column_takes() {
        for (ty, unit, at_least) in [
            ("Integer", "", 3),
            ("Complex", "", 5),
            ("Hex", "", 4),
            ("Octal", "", 3),
            ("Binary", "", 3),
            ("Decimal", "", 4),
            ("Float", "", 4),
            ("Scientific", "", 3),
            ("Boolean", "", 4),
            ("Date", "", 5),
            ("Clock", "", 3),
            ("Datetime", "", 4),
            ("Mass", "kg", 4),
        ] {
            let offered = format_suggestions(ty, unit);
            assert!(offered.len() >= at_least, "{ty}: only {offered:?}");
        }
        // A complex number takes a format of a number with places, for both
        // its parts.
        let complex = format_suggestions("Complex", "");
        assert!(complex.iter().any(|f| f.0 == ".2f"), "{complex:?}");
        assert!(!complex.iter().any(|f| f.0 == "'d"), "{complex:?}");
        assert!(!format_suggestions("Quantity", "").is_empty());
        let angle = format_suggestions("Angle", "°");
        for dms in ["dms", "dms.1"] {
            assert!(angle.iter().any(|f| f.0 == dms), "{angle:?}");
        }
        for ty in ["String", "Boolean", "Date"] {
            let offered = format_suggestions(ty, "");
            assert!(offered.iter().all(|f| f.0 != "general"), "{ty}");
        }
        // And Apply takes every one of them.
        let src = "=sheet S\n\nDue : Date\n\n| Due |\n| --- |\n| 2025-01-31 |\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        for (format, _) in format_suggestions("Date", "") {
            assert!(
                doc.set_column_format(0, &[0], Some(&format)).is_ok(),
                "{format}"
            );
        }
        let src = "=sheet S\n\nDone : Boolean\n\n| Done |\n| ---- |\n| true |\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        for (format, _) in format_suggestions("Boolean", "") {
            assert!(
                doc.set_column_format(0, &[0], Some(&format)).is_ok(),
                "{format}"
            );
        }
    }

    #[test]
    fn a_format_is_checked_without_being_set() {
        let src = "=sheet S\n\nDue : Date\nMass : Mass\n\n| Due | Mass |\n| --- | ---- |\n| 2025-01-31 | 5kg |\n\n=end sheet\n";
        let doc = Document::from_text(src);
        assert!(doc.check_column_format(0, &[0], Some("%d %b %Y")).is_ok());
        assert!(doc.check_column_format(0, &[0], None).is_ok());
        let bad = doc.check_column_format(0, &[1], Some("zzz")).unwrap_err();
        assert!(bad.contains("not a unit"), "{bad}");
        assert!(doc.check_column_format(0, &[1], Some("g; .1f")).is_ok());
        let wrong = doc.check_column_format(0, &[1], Some("m")).unwrap_err();
        assert!(wrong.contains("Mass"), "{wrong}");
        // Nothing was changed.
        assert!(!doc.text().contains("["), "{}", doc.text());
    }

    #[test]
    fn a_quantity_among_text_stays_a_quantity_set_as_a_number() {
        // A column of mixed kinds takes no type, and a cell keeps its own.
        let src = "=sheet S\n\n| V |\n| ------ |\n| 5m |\n| hello |\n| 3kg |\n\n=end sheet\n";
        let doc = Document::from_text(src);
        let snap = doc.snapshot();
        assert_eq!(snap.sheets[0].columns[0].ty, "");
        let rows = &snap.sheets[0].rows;
        assert_eq!(rows[0][0].value.kind(), "Quantity");
        assert!(rows[0][0].numeric && rows[2][0].numeric && !rows[1][0].numeric);
        assert_eq!(rows[1][0].value.kind(), "String");
    }

    #[test]
    fn a_format_stays_with_a_type_that_takes_it() {
        let src = SALES
            .replace(
                "=sheet Sales\n\n",
                "=sheet Sales\n\nCost : Decimal['.2f]\n\n",
            )
            .replace("| 60   |", "| 60.0 |")
            .replace("| 70   |", "| 70.0 |")
            .replace("Tax := Profit * Rate", "Tax := Revenue * Rate");
        let mut doc = Document::from_text(&src);
        assert!(doc.snapshot().problems.is_empty());
        assert!(doc.set_column_types(0, &[2], Some("Float")));
        assert!(doc.text().contains("Cost : Float['.2f]\n"));
        // The cells stay decimals, which a `Float` column does not take.
        assert!(!doc.snapshot().problems.is_empty());
        // An `Integer` takes no `f`, so the format goes with the old type.
        assert!(doc.set_column_types(0, &[2], Some("Integer")));
        assert!(doc.text().contains("Cost : Integer\n"));
    }

    #[test]
    fn a_text_column_is_set_clipped_or_wrapped() {
        let src = "=sheet T\n\nName : String\n\nName | N\nlong text | 1\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        assert!(doc.set_column_format(0, &[0], Some("wrap")).is_ok());
        assert!(doc.text().contains("Name : String[wrap]\n"));
        assert!(doc.snapshot().problems.is_empty());
        assert_eq!(
            doc.snapshot().sheets[0].columns[0].format.as_deref(),
            Some("wrap")
        );
        assert!(doc.set_column_format(0, &[0], Some("clip")).is_ok());
        assert!(doc.text().contains("Name : String[clip]\n"));
        // Nothing said is to spill, and a number takes neither.
        assert!(doc.set_column_format(0, &[0], None).is_ok());
        assert!(doc.text().contains("Name : String\n"));
        assert!(doc.set_column_format(0, &[0], Some("fit")).is_err());
        assert!(doc.set_column_format(0, &[1], Some("wrap")).is_err());
        assert_eq!(format_suggestions("String", "").len(), 2);
    }

    #[test]
    fn a_formatted_column_shows_its_format() {
        let src = "=sheet T\n\nA : Decimal['.2f]\nB : Integer[#x]\n\nA         | B   | C\n12345.678 | 255 | 12345.678\n\n=end sheet\n";
        let doc = Document::with_style(src, Style::ISO.numbers(',', '.'));
        let snap = doc.snapshot();
        assert!(snap.problems.is_empty());
        let row = &snap.sheets[0].rows[0];
        assert_eq!(row[0].display, "12.345,68");
        assert!(!row[0].shortened);
        // The editor starts from the cell as written, in full.
        assert_eq!(row[0].source, "12345.678");
        assert_eq!(row[1].display, "0xff");
        // A column with no format is shown as before.
        assert_eq!(row[2].display, "12345.678");
    }

    #[test]
    fn a_date_column_shows_its_format() {
        let src = "=sheet T\n\nDue : Date[%a %d %b %Y]\nAt : Clock[%I:%M %p]\nWhen : Datetime[%d/%m %H:%M %%]\n\nDue        | At    | When\n2025-01-31 | 17:05 | 2025-01-31T09:30:15\n\n=end sheet\n";
        let doc = Document::from_text(src);
        let snap = doc.snapshot();
        assert!(snap.problems.is_empty(), "{:?}", snap.problems);
        let row = &snap.sheets[0].rows[0];
        let shown: Vec<_> = row.iter().map(|c| c.display.as_str()).collect();
        assert_eq!(shown, ["Fri 31 Jan 2025", "05:05 PM", "31/01 09:30 %"]);
        assert_eq!(row[0].source, "2025-01-31");
        assert_eq!(
            snap.sheets[0].columns[2].format.as_deref(),
            Some("%d/%m %H:%M %%")
        );
    }

    #[test]
    fn a_date_format_shows_the_files_zone() {
        let src = "zone Europe/London\n\n=sheet T\n\nAt : Datetime[%H:%M %Z %z %s]\n\nAt\n2025-07-01T12:00\n2025-01-01T12:00\n\n=end sheet\n";
        let doc = Document::from_text(src);
        assert!(doc.snapshot().problems.is_empty());
        assert_eq!(
            col(&doc, 0, 0),
            ["12:00 BST +0100 1751367600", "12:00 GMT +0000 1735732800"]
        );
    }

    #[test]
    fn a_date_format_is_set_and_kept() {
        let src = "=sheet T\n\nDue : Date\n\nDue\n2025-01-31\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        assert_eq!(
            doc.set_column_format(0, &[0], Some("%d %H")),
            Err("Date takes the conversions of a date, as %d %b %Y".to_string())
        );
        assert!(doc.set_column_format(0, &[0], Some("%d %b %Y %]")).is_ok());
        assert!(
            doc.text().contains("Due : Date[%d %b %Y %]]\n"),
            "{}",
            doc.text()
        );
        assert_eq!(col(&doc, 0, 0), ["31 Jan 2025 ]"]);
        // A `Datetime` takes what a `Date` does; a `Clock` does not.
        assert!(doc.set_column_types(0, &[0], Some("Datetime")));
        assert!(
            doc.text().contains("Due : Datetime[%d %b %Y %]]\n"),
            "{}",
            doc.text()
        );
        assert!(doc.set_column_types(0, &[0], Some("Clock")));
        assert!(doc.text().contains("Due : Clock\n"), "{}", doc.text());
    }

    #[test]
    fn a_column_format_is_set_and_cleared() {
        let mut doc = Document::from_text(SALES);
        // `f` is not a conversion of a whole number, and nothing is set.
        assert_eq!(
            doc.set_column_format(0, &[1], Some("'.2f")),
            Err("Integer takes d, i, x, X, o, b or B".to_string())
        );
        assert!(doc.set_column_format(0, &[1], Some("q")).is_err());
        assert_eq!(
            doc.set_column_format(0, &[0], Some("d")),
            Err("a text format is `clip` or `wrap`".to_string())
        );
        assert_eq!(doc.text(), SALES);
        // An undeclared column takes only `general`: it is declared first.
        assert!(doc.set_column_format(0, &[1], Some("05d")).is_err());
        assert!(doc.set_column_types(0, &[1, 2], Some("Integer")));
        assert!(doc.set_column_format(0, &[1, 2], Some("05d")).is_ok());
        assert!(
            doc.text()
                .contains("=sheet Sales\n\nRevenue : Integer[05d]\nCost    : Integer[05d]\n\n"),
            "{}",
            doc.text()
        );
        assert_eq!(col(&doc, 0, 1), ["00100", "00120"]);
        let column = &doc.snapshot().sheets[0].columns[1];
        assert_eq!(column.format.as_deref(), Some("05d"));
        assert!(column.declared);
        assert!(doc.set_column_format(0, &[1], Some("#x")).is_ok());
        assert!(doc.text().contains("Revenue : Integer[#x]\n"));
        assert!(doc.set_column_format(0, &[1], None).is_ok());
        assert!(doc.text().contains("Revenue : Integer\n"));
        assert_eq!(col(&doc, 0, 1), ["100", "120"]);
    }

    #[test]
    fn a_scientific_column_takes_the_plus_minus_format() {
        let src = "=sheet T\n\nLength : Scientific\n\nLength\n11 ± 0.0816\n10.5(3)\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        // With no format, each value is in the concise form.
        assert_eq!(col(&doc, 0, 0), ["1.1000(82)e1", "1.050(30)e1"]);
        assert_eq!(
            doc.set_column_format(0, &[0], Some("x")),
            Err("`x` is for whole numbers: use 'e', 'f' or 'g'".to_string())
        );
        assert!(doc.set_column_format(0, &[0], Some("±")).is_ok());
        assert!(
            doc.text().contains("Length : Scientific[±]\n"),
            "{}",
            doc.text()
        );
        assert_eq!(col(&doc, 0, 0), ["11.000 ± 0.082", "10.50 ± 0.30"]);
        assert_eq!(
            doc.snapshot().sheets[0].columns[0].format.as_deref(),
            Some("±")
        );
        // `~` shows the value alone, at the places the uncertainty gives, and a
        // format with neither mark is the concise `(nn)`.
        assert!(doc.set_column_format(0, &[0], Some("~")).is_ok());
        assert_eq!(col(&doc, 0, 0), ["11.000", "10.50"]);
        assert!(doc.set_column_format(0, &[0], Some("~.1f")).is_ok());
        assert_eq!(col(&doc, 0, 0), ["11.0", "10.5"]);
        assert!(doc.set_column_format(0, &[0], Some(".1f")).is_ok());
        assert_eq!(col(&doc, 0, 0), ["11.0(1)", "10.5(3)"]);
        assert!(doc.set_column_format(0, &[0], Some("±")).is_ok());
        // An edit in the column is read as a scientific value.
        assert!(doc.set_cell(0, 0, 0, "12.0(4)"));
        assert_eq!(col(&doc, 0, 0), ["12.00 ± 0.40", "10.50 ± 0.30"]);
        assert!(doc.set_column_format(0, &[0], None).is_ok());
        assert!(
            doc.text().contains("Length : Scientific\n"),
            "{}",
            doc.text()
        );
        assert_eq!(col(&doc, 0, 0), ["1.200(40)e1", "1.050(30)e1"]);
    }

    #[test]
    fn editing_a_cell_changes_one_line() {
        let mut doc = Document::from_text(SALES);
        assert!(doc.set_cell(0, 1, 1, "130"));
        assert_eq!(doc.text(), SALES.replace("120", "130"));
        assert_eq!(col(&doc, 0, 3), ["40", "60"]);
        assert!(doc.undo());
        assert_eq!(doc.text(), SALES);
        assert!(doc.redo());
        assert_eq!(col(&doc, 0, 4), ["8.0", "12.0"]);
    }

    #[test]
    fn formula_cells_and_wider_cells() {
        let mut doc = Document::from_text(SALES);
        doc.set_cell(0, 1, 1, "= Sales[Revenue; *-1] * 2");
        assert_eq!(col(&doc, 0, 1), ["100", "200"]);
        assert!(
            doc.text()
                .contains("Jan   | 100                       | 60")
        );
        assert!(doc.text().contains("// sales\nconst Rate = 20%"));
        assert!(
            doc.text()
                .ends_with("Profit := Revenue - Cost\nTax := Profit * Rate\n\n=end sheet\n")
        );
    }

    #[test]
    fn rows_can_be_added_pasted_and_deleted() {
        let mut doc = Document::from_text(SALES);
        doc.set_cells(
            0,
            &[
                (2, 0, "Mar".into()),
                (2, 1, "150".into()),
                (2, 2, "80".into()),
                (3, 0, "Apr".into()),
            ],
        );
        assert_eq!(col(&doc, 0, 0), ["Jan", "Feb", "Mar", "Apr"]);
        assert_eq!(col(&doc, 0, 3), ["40", "50", "70", ""]);
        assert!(
            doc.text().contains(
                "| Feb   | 120     | 70   | *      | *   |\n| Mar   | 150     | 80   | *      | *   |\n| Apr   |         |      | *      | *   |\n\nProfit"
            )
        );
        doc.insert_rows(0, 0, 1);
        assert_eq!(col(&doc, 0, 0), ["", "Jan", "Feb", "Mar", "Apr"]);
        doc.delete_rows(0, 0, 2);
        assert_eq!(col(&doc, 0, 0), ["Feb", "Mar", "Apr"]);
        assert!(
            doc.text()
                .contains("| Month | Revenue | Cost | Profit | Tax |\n| ----- | ------- | ---- | ------ | --- |\n| Feb")
        );
    }

    #[test]
    fn columns_constants_and_sheets() {
        let mut doc = Document::from_text(SALES);
        doc.add_column(0, "Note").unwrap();
        assert!(doc.add_column(0, "Note").is_err());
        assert!(doc.add_column(0, "bad name").is_err());
        // A new column is the last one.
        doc.set_cell(0, 0, 5, "a | b");
        assert_eq!(doc.snapshot().sheets[0].rows[0][5].display, "a | b");
        doc.add_computed(0, "Margin", "Profit * 1.0 / Revenue")
            .unwrap();
        let names: Vec<_> = doc.snapshot().sheets[0]
            .columns
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(
            names,
            [
                "Month", "Revenue", "Cost", "Profit", "Tax", "Note", "Margin"
            ]
        );
        // A column of no declared type takes the type of its values.
        assert_eq!(col(&doc, 0, 6), ["0.4", "0.416666666666666667"]);
        assert_eq!(doc.snapshot().sheets[0].columns[6].ty, "Decimal");
        // A quotient of whole numbers is a fraction, exactly.
        doc.add_computed(0, "Ratio", "Profit / Revenue").unwrap();
        assert_eq!(col(&doc, 0, 7), ["2/5", "5/12"]);
        assert_eq!(doc.snapshot().sheets[0].columns[7].ty, "Fraction");
        // A decimal is shown in full, so there is no more of it to show.
        let exact = |doc: &Document| doc.snapshot().sheets[0].rows[1][6].exact.clone();
        assert_eq!(exact(&doc), None);
        doc.set_cell(0, 0, 6, "Profit * 1.0 / Cost");
        assert_eq!(
            col(&doc, 0, 6),
            ["0.666666666666666667", "0.714285714285714286"]
        );
        doc.set_const(0, "50%");
        assert_eq!(col(&doc, 0, 4), ["20.0", "25.0"]);
        doc.add_const("Extra", "Sales.Revenue.sum()").unwrap();
        assert_eq!(doc.snapshot().consts[1].display, "220");
        doc.add_sheet("Notes", None).unwrap();
        assert_eq!(doc.snapshot().sheets[1].rows.len(), 3);
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );
    }

    #[test]
    fn the_built_in_constants_are_listed_after_the_files_and_give_way_to_them() {
        let doc =
            Document::from_text("const c = 3\n\n=sheet T\n\n| X |\n| - |\n| 1 |\n\n=end sheet\n");
        let snap = doc.snapshot();
        let own: Vec<_> = snap.consts.iter().filter(|c| !c.builtin).collect();
        assert_eq!(own.len(), 1);
        assert_eq!(snap.consts[0].name, "c");
        let pi = snap.consts.iter().find(|c| c.name == "pi").unwrap();
        assert!(pi.builtin && pi.display.starts_with("3.14159"), "{pi:?}");
        // `c` is the file's, so the speed of light is not listed.
        assert_eq!(snap.consts.iter().filter(|c| c.name == "c").count(), 1);
        assert!(snap.problems.is_empty());
    }

    #[test]
    fn constants_can_be_deleted() {
        let mut doc = Document::from_text(
            "const A = 1\nconst B = 2\nconst C = 3\n\n=sheet T\n\n| X |\n| - |\n| 1 |\n\n=end sheet\n",
        );
        doc.delete_const(1).unwrap();
        let names: Vec<_> = doc
            .snapshot()
            .consts
            .iter()
            .filter(|c| !c.builtin)
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(names, ["A", "C"]);
        assert!(doc.delete_const(5).is_err());
        assert!(doc.delete_all_consts());
        assert!(doc.snapshot().consts.iter().all(|c| c.builtin));
        assert_eq!(doc.snapshot().sheets.len(), 1);
        assert!(doc.text().starts_with("=sheet T\n"), "{:?}", doc.text());
    }

    #[test]
    fn renaming_a_column_follows_its_references() {
        let text = format!(
            "{SALES}\n\n=sheet Top\n\nKind | Value                                 | Revenue\nSum  | = Sales.Revenue.sum()                 | *\nBig  | = Sales[Revenue; Revenue > 100].sum() | *\n\nRevenue := Value\n\n=end sheet\n"
        );
        let mut doc = Document::from_text(&text);
        let before = col(&doc, 0, 3);
        doc.rename_column(0, 1, "Income").unwrap();
        let renamed = doc.text().to_string();
        assert!(renamed.contains(
            "| Month | Income | Cost | Profit | Tax |\n| ----- | ------ | ---- | ------ | --- |\n| Jan   | 100    | 60   | *      | *   |\n"
        ));
        assert!(renamed.contains("Profit := Income - Cost"));
        assert!(renamed.contains("= Sales.Income.sum()"));
        assert!(renamed.contains("= Sales[Income; Income > 100].sum()"));
        // Another sheet's own column of the same name is left alone.
        assert!(renamed.contains("Revenue := Value"));
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );
        assert_eq!(col(&doc, 0, 3), before);
        assert_eq!(col(&doc, 1, 1), ["220", "120"]);

        // A computed column.
        doc.rename_column(0, 3, "Gain").unwrap();
        assert!(
            doc.text()
                .contains("Gain := Income - Cost\nTax := Gain * Rate")
        );
        assert!(doc.snapshot().problems.is_empty());

        assert!(doc.rename_column(0, 1, "Cost").is_err());
        assert!(doc.rename_column(0, 1, "Rate").is_err());
        assert!(doc.rename_column(0, 1, "bad name").is_err());
        // `Value` inside `Sales[...]` would be captured by the renamed column.
        let capture = format!(
            "{SALES}\n\n=sheet Top\n\nValue\n100\n\nN := Sales[; Revenue > Value].len()\n\n=end sheet\n"
        );
        let mut other = Document::from_text(&capture);
        assert!(other.rename_column(0, 1, "Value").is_err());
        assert_eq!(other.text(), capture);
        // Each rename is one undo step.
        doc.undo();
        assert_eq!(doc.text(), renamed);
        doc.undo();
        assert_eq!(doc.text(), text);
    }

    #[test]
    fn functions_are_listed_and_follow_a_renamed_column() {
        let text = "// Everything sold.\nfn Sold() = Sales.Revenue.sum()\nfn Net(a, b) = a - b\n\n"
            .to_string()
            + "=sheet Sales\n\nMonth | Revenue | Cost | Profit\nJan   | 100     | 60   | *\n\nProfit := Net(Revenue, Cost)\n\n=end sheet\n";
        let mut doc = Document::from_text(&text);
        assert!(doc.snapshot().problems.is_empty());
        let funcs = &doc.snapshot().funcs;
        assert_eq!(funcs[0].usage, "Sold()");
        assert_eq!(funcs[0].doc, "Everything sold.");
        assert_eq!(funcs[1].usage, "Net(a, b)");
        assert_eq!(funcs[1].source, "a - b");
        assert_eq!(col(&doc, 0, 3), ["40"]);

        doc.rename_column(0, 1, "Income").unwrap();
        assert!(doc.text().contains("fn Sold() = Sales.Income.sum()"));
        assert!(doc.text().contains("Profit := Net(Income, Cost)"));
        assert!(doc.snapshot().problems.is_empty());
    }

    #[test]
    fn a_sheet_of_formulas_alone_is_shown_and_not_edited() {
        // There is no text behind a cell of such a sheet and no row of its
        // own to change, so every edit of it is refused and the file is left
        // as it was.
        let text = "=sheet Data\n\n| Month | Revenue |\n| ----- | ------- |\n| Jan   | 10000   |\n| Feb   | 12000   |\n\n=end sheet\n\n=sheet Analysis\n\nTwice := Data[Revenue; *] * 2\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert!(doc.snapshot().problems.is_empty());
        assert_eq!(col(&doc, 1, 0), ["20000", "24000"]);
        assert!(doc.snapshot().sheets[1].derived);
        let why = doc.no_cells(1).unwrap();
        assert!(why.contains("Analysis"), "{why}");
        assert!(doc.read_only(1).is_none());
        assert!(!doc.set_cells(1, &[(0, 0, "9".to_string())]));
        assert!(!doc.insert_rows(1, 0, 1));
        assert!(!doc.delete_rows(1, 0, 1));
        assert_eq!(doc.add_column(1, "Extra").unwrap_err(), why);
        assert_eq!(doc.insert_column(1, 0, "Extra").unwrap_err(), why);
        assert_eq!(doc.delete_columns(1, 0, 1).unwrap_err(), why);
        assert!(!doc.set_column_types(1, &[0], Some("Integer")));
        assert_eq!(doc.text(), text);

        // Its formulas are its text, so they are edited as any sheet's: the
        // expression, the name, and another column after it. Typing into a
        // cell of a computed column is how the app reaches the formula, and
        // every column of this sheet is one.
        assert!(doc.set_cell(1, 0, 0, "Data[Revenue; *] * 3"));
        assert_eq!(col(&doc, 1, 0), ["30000", "36000"]);
        doc.rename_column(1, 0, "Thrice").unwrap();
        assert!(doc.text().contains("Thrice := Data[Revenue; *] * 3\n"));
        doc.add_computed(1, "Half", "Thrice / 6").unwrap();
        assert_eq!(
            doc.text(),
            "=sheet Data\n\n| Month | Revenue |\n| ----- | ------- |\n| Jan   | 10000   |\n| Feb   | 12000   |\n\n=end sheet\n\n=sheet Analysis\n\nThrice := Data[Revenue; *] * 3\nHalf := Thrice / 6\n\n=end sheet\n"
        );
        assert_eq!(col(&doc, 1, 1), ["5000/1", "6000/1"]);
        assert!(doc.snapshot().problems.is_empty());
        // One step each to undo, back to the file as it was.
        for _ in 0..3 {
            assert!(doc.undo());
        }
        assert_eq!(doc.text(), text);

        // The sheet that holds the rows is edited as ever, and the derived
        // one follows it.
        assert!(doc.set_cell(0, 1, 1, "20000"));
        assert_eq!(col(&doc, 1, 0), ["20000", "40000"]);
    }

    #[test]
    fn columns_can_be_deleted() {
        let text = "const Rate = 20%\n\n=sheet Sales\n\nCost : Int\nRevenue : Int\n\n\
                    | Month | Revenue | Cost | Note       | Profit | Tax |\n| ----- | ------- | ---- | ---------- | ------ | --- |\n| Jan   | 100     | 60   | a          | *      | *   |\n| Feb   | 120     | 70   | = [*-1; *] | *      | *   |\n\n\
                    Profit := Revenue - Cost\nTax := Profit * Rate\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        let names = |doc: &Document| -> Vec<String> {
            let columns = &doc.snapshot().sheets[0].columns;
            columns.iter().map(|c| c.name.clone()).collect()
        };
        // A data column goes with its cells and its type line; the formula
        // that counts columns still reads the one to its left.
        doc.delete_columns(0, 0, 1).unwrap();
        assert_eq!(names(&doc), ["Revenue", "Cost", "Note", "Profit", "Tax"]);
        assert!(
            doc.text().contains(
                "| Revenue | Cost | Note       | Profit | Tax |\n| ------- | ---- | ---------- | ------ | --- |\n| 100     | 60   | a          | *      | *   |\n| 120     | 70   | = [*-1; *] | *      | *   |\n"
            ),
            "{}",
            doc.text()
        );
        assert_eq!(col(&doc, 0, 2), ["a", "70"]);
        assert!(doc.snapshot().problems.is_empty());
        // A formula column goes with its line. What read it shows an error.
        doc.delete_columns(0, 3, 1).unwrap();
        assert_eq!(names(&doc), ["Revenue", "Cost", "Note", "Tax"]);
        assert!(!doc.text().contains("Profit :="));
        assert!(doc.snapshot().problems[0].message.contains("Profit"));
        // One step each to undo.
        assert!(doc.undo());
        assert!(doc.snapshot().problems.is_empty());
        assert!(doc.undo());
        assert_eq!(doc.text(), text);

        // Several at once, with their type lines, from the middle.
        doc.delete_columns(0, 1, 2).unwrap();
        assert_eq!(names(&doc), ["Month", "Note", "Profit", "Tax"]);
        assert!(!doc.text().contains("Cost : Int") && !doc.text().contains("Revenue : Int"));
        assert!(doc.undo());
        assert_eq!(doc.text(), text);

        // Both kinds at once.
        doc.delete_columns(0, 3, 2).unwrap();
        assert_eq!(names(&doc), ["Month", "Revenue", "Cost", "Tax"]);
        assert!(!doc.text().contains("Note") && !doc.text().contains("Profit :="));
        assert!(doc.undo());
        assert_eq!(doc.text(), text);

        // Every data column may go: a sheet of nothing but computed
        // columns keeps the rows it had, each cell a `*`, written once
        // with their count.
        doc.delete_columns(0, 0, 4).unwrap();
        assert_eq!(names(&doc), ["Profit", "Tax"]);
        assert_eq!(doc.snapshot().sheets[0].rows.len(), 2);
        assert!(
            doc.text()
                .contains("| Profit | Tax |\n| ------ | --- |\n| *      | *   | xx 2\n"),
            "{}",
            doc.text()
        );
        assert!(doc.undo());
        assert_eq!(doc.text(), text);

        // Not every column, and not off the sheet.
        assert!(
            doc.delete_columns(0, 0, 6)
                .unwrap_err()
                .contains("at least one")
        );
        assert!(doc.delete_columns(0, 5, 2).is_err());
        assert_eq!(doc.text(), text);
        // Down to one column, an empty cell is still a row.
        let mut two = Document::from_text("=sheet T\n\nA | B\n  | 1\nx | 2\n\n=end sheet\n");
        two.delete_columns(0, 1, 1).unwrap();
        assert_eq!(
            two.text(),
            "=sheet T\n\n| A   |\n| --- |\n|     |\n| x   |\n\n=end sheet\n"
        );
        assert_eq!(two.snapshot().sheets[0].rows.len(), 2);
    }

    #[test]
    fn errors_do_not_blank_the_grid() {
        let mut doc = Document::from_text(SALES);
        doc.set_cell(0, 0, 1, "= Revnue + 1");
        let t = &doc.snapshot().sheets[0];
        assert_eq!(t.rows[0][1].display, "#ERROR");
        assert!(t.rows[0][1].error.as_ref().unwrap().contains("Revnue"));
        assert_eq!(t.rows[1][3].display, "50");
        assert_eq!(doc.snapshot().problems.len(), 1);
        assert_eq!(doc.snapshot().problems[0].line, 8);
        // And the problem says which cell holds it, to be gone to.
        assert_eq!(doc.snapshot().problems[0].cell, Some((0, 0, 1)));
    }

    #[test]
    fn a_kind_of_text_says_which_cell_does_not_read_as_one() {
        let text = "=sheet Contacts\n\nContact : Email\n\n\
                    Contact | Note\nname@example.com | a\nnope | b\n\n=end sheet\n";
        let doc = Document::from_text(text);
        let rows = &doc.snapshot().sheets[0].rows;
        assert_eq!(rows[0][0].display, "name@example.com");
        assert_eq!(rows[1][0].display, "#ERROR");
        // The message is the app's own, with what can be typed as its help.
        assert_eq!(
            rows[1][0].error.as_deref(),
            Some(
                "column `Contact` is `Email` and cannot hold `nope` \
                 (expected an email address, e.g. name@example.com)"
            )
        );
        // The rest of the sheet is still there.
        assert_eq!(rows[1][1].display, "b");
        // And the problem names the cell: sheet 0, row 1, column 0.
        let problems = &doc.snapshot().problems;
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].cell, Some((0, 1, 0)));
    }

    #[test]
    fn a_failed_conversion_is_gone_to_at_the_row_that_failed() {
        let text = "=sheet Contacts\n\n\
                    Written | Checked\nname@example.com | *\nnope | *\nalso bad | *\n\n\
                    Checked := Written.Email()\n\n=end sheet\n";
        let doc = Document::from_text(text);
        let rows = &doc.snapshot().sheets[0].rows;
        assert_eq!(rows[0][1].display, "name@example.com");
        assert_eq!(rows[1][1].display, "#ERROR");
        assert_eq!(rows[2][1].display, "#ERROR");
        // Two failures, each gone to at the row it happened in, and neither
        // at row 0, which holds a cell that is perfectly well.
        let problems = &doc.snapshot().problems;
        let cells: Vec<_> = problems.iter().map(|p| p.cell).collect();
        assert_eq!(cells, [Some((0, 1, 1)), Some((0, 2, 1))]);
    }

    #[test]
    fn a_gps_point_is_a_value_of_its_own() {
        // The longitude and latitude with a point read as one in a column
        // with no type, by the parts they have; a pair of whole numbers or a
        // number with a comma in it stays text.
        let text = "=sheet T\n\n\
             Where | Other | Kind\n\
             -0.1278,51.5074 | 1,000 | *\n\
             2.3522, 48.8566 | 3,4 | *\n\n\
             Kind := Where.type()\n\n=end sheet\n";
        let doc = Document::from_text(text);
        let sheet = &doc.snapshot().sheets[0];
        let types: Vec<&str> = sheet.columns.iter().map(|c| c.ty.as_str()).collect();
        assert_eq!(types, ["GPS", "String", "String"]);
        assert_eq!(sheet.rows[1][0].display, "2.3522,48.8566");
        assert_eq!(sheet.rows[0][2].display, "GPS");
        // Three parts is a `GPS_PointXYZ`, four a `GPS_PointXYZM`.
        let doc = Document::from_text(
            "=sheet T\n\nA | B\n-0.1,51.5,35.2 | -0.1,51.5,35.2,12.0\n\n=end sheet\n",
        );
        let types: Vec<String> = doc.snapshot().sheets[0]
            .columns
            .iter()
            .map(|c| c.ty.clone())
            .collect();
        assert_eq!(types, ["GPS_PointXYZ", "GPS_PointXYZM"]);
        // Its parts are angles in degrees.
        let doc = Document::from_text(
            "=sheet T\n\nWhere | Lat | Back\n-0.1278,51.5074 | * | *\n\nLat := Where.lat() + 1°\nBack := Lat - 1° == Where.lat()\n\n=end sheet\n",
        );
        let row = &doc.snapshot().sheets[0].rows[0];
        assert_eq!(row[1].display, "52.5074°");
        assert_eq!(row[2].display, "true");
        // A declared column refuses a point out of range, and one of the
        // wrong number of parts.
        let doc = Document::from_text(
            "=sheet T\n\nWhere : GPS\n\n| Where |\n| ----- |\n| 0,51 |\n| 0.0,91.0 |\n| 0,51,3 |\n\n=end sheet\n",
        );
        let rows = &doc.snapshot().sheets[0].rows;
        assert_eq!(rows[0][0].display, "0.0,51.0");
        assert_eq!(doc.snapshot().problems.len(), 2);
        // It is held as GeoArrow's native point, a struct of floats.
        for (n, ty) in [(2, S::Gps), (3, S::GpsZ), (4, S::GpsZm)] {
            let dtype = crate::dtype::gps_dtype(n);
            assert_eq!(crate::dtype::gps_dims(&dtype), Some(n));
            assert_eq!(crate::dtype::type_of(&dtype), Some(ty));
        }
    }

    /// A view reads GeoParquet points, and packs the float columns of a file
    /// into one with `from`.
    #[test]
    fn a_view_reads_points_from_geoparquet_and_from_columns() {
        use polars::prelude::*;
        let dir = std::env::temp_dir().join(format!("omasheet-geo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let little =
            crate::geoparquet::point_wkb(&omasheet_omx::Gps::xy(-0.1278, 51.5074).unwrap());
        let wkb: BinaryChunked = vec![Some(&little[..]), None]
            .into_iter()
            .collect_ca("Pos".into());
        let mut frame = DataFrame::new_infer_height(vec![
            wkb.into_series().into_column(),
            Column::new("Lon".into(), [-0.1278, 2.3522]),
            Column::new("Lat".into(), [51.5074, 48.8566]),
            Column::new("Alt".into(), [35.2, 10.0]),
        ])
        .unwrap();
        let geo = r#"{"version":"1.1.0","primary_column":"Pos","columns":{"Pos":{"encoding":"WKB","geometry_types":["Point"]}}}"#;
        ParquetWriter::new(std::fs::File::create(dir.join("p.parquet")).unwrap())
            .with_key_value_metadata(Some(KeyValueMetadata::from_static(vec![(
                "geo".to_string(),
                geo.to_string(),
            )])))
            .finish(&mut frame)
            .unwrap();
        let mut doc = Document::from_text(
            "=view P := dataframe['p.parquet']\n\nPos : GPS\nWhere : GPS_PointXYZ from Lon, Lat, Alt\nFlat : GPS from Lon, Lat\n\n=end view\n",
        );
        doc.set_base(dir.to_str().unwrap());
        let rows = &doc.snapshot().sheets[0].rows;
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );
        assert_eq!(rows[0][0].display, "-0.1278,51.5074");
        assert_eq!(rows[1][0].display, "");
        assert_eq!(rows[0][1].display, "-0.1278,51.5074,35.2");
        assert_eq!(rows[1][2].display, "2.3522,48.8566");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_column_of_addresses_offers_the_kind_of_text_it_holds() {
        let text = "=sheet T\n\n\
             Contact | Site | Ref | Mixed | Count\n\
             a@example.com | https://example.com | 7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f | a@example.com | 7\n\
             b@example.co.uk | https://example.org/x | 00000000-0000-0000-0000-000000000000 | nope | 12\n\n=end sheet\n";
        let doc = Document::from_text(text);
        let shown: Vec<&str> = doc.snapshot().sheets[0]
            .columns
            .iter()
            .map(|column| column.ty.as_str())
            .collect();
        // Each column says in its header what its cells read as, and a
        // column with one odd cell, or of numbers, says what it did before.
        assert_eq!(shown, ["Email", "Url", "Uuid", "String", "Integer"]);
        // Nothing is declared by saying so: the header is shown muted, and
        // the file has no type line to go with it.
        assert!(doc.snapshot().sheets[0].columns.iter().all(|c| !c.declared));
        assert!(!doc.text().contains(": Email"));
    }

    #[test]
    fn an_empty_cell_does_not_stop_a_kind_of_text_being_offered() {
        let text = "=sheet T\n\n\
                    Contact | Link\n\
                    a@example.com | mailto:a@example.com\n\
                    | mailto:b@example.com\n\n=end sheet\n";
        let doc = Document::from_text(text);
        let ty = |c: usize| doc.snapshot().sheets[0].columns[c].ty.clone();
        assert_eq!(ty(0), "Email");
        // A `mailto:` address reads as both, and the web address wins.
        assert_eq!(ty(1), "Url");
        // A column with nothing in it says nothing.
        let empty = Document::from_text("=sheet T\n\nA | B\n| \n\n=end sheet\n");
        assert_eq!(empty.snapshot().sheets[0].columns[0].ty, "");
    }

    #[test]
    fn the_formula_of_a_calculated_sheet_is_edited_as_a_columns_is() {
        let text = "=sheet Sales\n\nMonth | Revenue\nJan | 100\nFeb | 120\nMar | 150\n\n=end sheet\n\n\
                    =sheet Top := Sales |> head(1)\n";
        let mut doc = Document::from_text(text);
        assert_eq!(doc.snapshot().sheets[1].rows.len(), 1);
        // An edit of any of its cells is an edit of the sheet's formula,
        // as one of a calculated column's cells is of the column's.
        assert!(doc.set_cell(1, 0, 0, ":= Sales |> head(2)"));
        assert_eq!(doc.snapshot().sheets[1].rows.len(), 2);
        assert!(doc.text().contains("=sheet Top := Sales |> head(2)"));
        // The mark is optional, the formula being what it is either way.
        assert!(doc.set_cell(1, 0, 0, "Sales |> head(3)"));
        assert_eq!(doc.snapshot().sheets[1].rows.len(), 3);
        // And one undoable step each time.
        assert!(doc.undo());
        assert_eq!(doc.snapshot().sheets[1].rows.len(), 2);
        // A sheet with no formula has none to set.
        assert!(!doc.set_sheet_formula(0, "Sales |> head(1)"));
    }

    #[test]
    fn each_kind_of_text_is_shown_an_example_that_reads_as_one() {
        let example = |ty| {
            let hint = entry_hint(&Style::ISO, ty);
            hint.split("e.g. ")
                .nth(1)
                .unwrap_or_else(|| panic!("no example in `{hint}`"))
                .to_string()
        };
        assert!(omasheet_omx::text::is_url(&example("Url")));
        assert!(omasheet_omx::text::is_email(&example("Email")));
        assert!(omasheet_omx::text::is_uuid(&example("Uuid")));
        assert!(omasheet_omx::text::is_gps(&example("GPS")));
    }

    #[test]
    fn dates_follow_the_style_but_the_text_stays_iso() {
        use omasheet_omx::date::Order;
        let text = "=sheet Log\n\nDay : Date\nAt : Clock\nSeen : Datetime\n\n\
                    Day | At | Seen | Note\n2026-10-08 | 17:47 | 2026-10-08T17:47 | a\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        let row = |doc: &Document, r: usize| -> Vec<String> {
            let cells = &doc.snapshot().sheets[0].rows[r];
            cells.iter().map(|c| c.display.clone()).collect()
        };
        assert_eq!(
            row(&doc, 0),
            ["2026-10-08", "17:47", "2026-10-08T17:47", "a"]
        );

        doc.set_style(Style::new(Order::Dmy, '/', false));
        assert_eq!(
            row(&doc, 0),
            ["08/10/2026", "17:47", "08/10/2026 17:47", "a"]
        );
        assert_eq!(doc.snapshot().sheets[0].rows[0][0].source, "2026-10-08");
        assert_eq!(doc.text(), text);

        // Typed the British way, stored the ISO way.
        doc.set_cells(
            0,
            &[
                (1, 0, "9/10/26".to_string()),
                (1, 1, "5:05 pm".to_string()),
                (1, 2, "9/10/2026 8:00".to_string()),
                (1, 3, "1/2/3".to_string()),
            ],
        );
        assert!(
            doc.text()
                .contains("2026-10-09 | 17:05 | 2026-10-09T08:00 | 1/2/3")
        );
        assert_eq!(
            row(&doc, 1),
            ["09/10/2026", "17:05", "09/10/2026 08:00", "1/2/3"]
        );
        doc.set_cell(0, 1, 2, "10/10/2026");
        assert!(doc.text().contains("2026-10-10T00:00"));
        assert!(doc.snapshot().problems.is_empty());

        // The same keys mean another day in the United States.
        doc.set_style(Style::new(Order::Mdy, '/', true));
        assert_eq!(row(&doc, 0)[2], "10/08/2026 5:47 PM");
        doc.set_cell(0, 0, 0, "3/4/2026");
        assert!(doc.text().contains("2026-03-04 | 17:47"));

        // A column with no type takes only what must be a date or a time.
        let mut loose = Document::from_text("=sheet T\n\nA | B\n  |\n  |\n\n=end sheet\n");
        loose.set_style(Style::new(Order::Dmy, '/', false));
        loose.set_cells(
            0,
            &[
                (0, 0, "8/10/2026".to_string()),
                (0, 1, "9:30".to_string()),
                (1, 0, "= 1/2".to_string()),
                (1, 1, "10.11.12".to_string()),
            ],
        );
        assert!(loose.text().contains("2026-10-08 | 09:30"));

        // A whole number and a part is kept as it was written, and makes the
        // column a `Fraction` one, which shows it the same way.
        let mut mixed =
            Document::from_text("=sheet T\n\nN : String\n\nA | N\n  |\n  |\n\n=end sheet\n");
        mixed.set_cells(
            0,
            &[
                (0, 0, " 2 3/4".to_string()),
                (1, 0, "-1 1/3".to_string()),
                (0, 1, "2 3/4".to_string()),
            ],
        );
        assert!(mixed.text().contains("2 3/4"), "{}", mixed.text());
        assert!(mixed.text().contains("-1 1/3"));
        assert!(!mixed.text().contains("2.75"), "{}", mixed.text());
        let cell = &mixed.snapshot().sheets[0].rows[0][0];
        assert_eq!(
            (cell.display.as_str(), cell.source.as_str()),
            ("11/4", "2 3/4")
        );
        assert_eq!(cell.exact, None);
        assert!(loose.text().contains("= 1/2"));
        assert!(loose.text().contains("10.11.12"));
    }

    #[test]
    fn the_source_is_aligned() {
        let ragged = "=sheet T\n\nA | Bee\n100 | x\n// a note\n2 |\n\n=end sheet\n\n=sheet U\n\nC|D\n1|22\n\n=end sheet\n";
        let mut doc = Document::from_text(ragged);
        // A Markdown table: outer pipes, a `---` line, every `|` in step.
        let aligned = "=sheet T\n\n| A   | Bee |\n| --- | --- |\n| 100 | x   |\n// a note\n| 2   |     |\n\n=end sheet\n\n\
                       =sheet U\n\n| C   | D   |\n| --- | --- |\n| 1   | 22  |\n\n=end sheet\n";
        assert_eq!(doc.aligned_text(), aligned);
        // Shown aligned, but not changed until it is edited.
        assert_eq!(doc.text(), ragged);
        assert!(doc.set_text(ragged));
        assert_eq!(doc.text(), aligned);
        // Read back as it was: the same cells, the empty one too.
        assert_eq!(col(&doc, 0, 1), ["x", ""]);
        assert_eq!(col(&doc, 1, 1), ["22"]);
        assert!(doc.snapshot().problems.is_empty());
        // One column is a table too, with an empty cell as a row.
        let one = Document::from_text("=sheet T\n\n| Name |\n|---|\n| Ana |\n|  |\n\n=end sheet\n");
        assert_eq!(col(&one, 0, 0), ["Ana", ""]);
        assert_eq!(
            one.aligned_text(),
            "=sheet T\n\n| Name |\n| ---- |\n| Ana  |\n|      |\n\n=end sheet\n"
        );
        // Text that does not parse is left as it is.
        let broken = "=sheet T\n\nA : Whole\n\nA | B\n1 | 2\n\n=end sheet\n";
        assert_eq!(Document::from_text(broken).aligned_text(), broken);
    }

    #[test]
    fn a_day_and_month_take_the_year_above_or_this_one() {
        let gb = Style::new(date::Order::Dmy, '/', false);
        let us = Style::new(date::Order::Mdy, '/', false);
        let this_year = date::civil_from_days(
            crate::zone::utc_now()
                .div_euclid(date::MICROS)
                .div_euclid(86_400),
        )
        .0;
        let start = "=sheet T\n\nOn : Date\n\n| On |\n| -- |\n|    |\n|    |\n|    |\n|    |\n\n=end sheet\n";
        let cells = |doc: &Document| -> Vec<String> {
            doc.text()
                .lines()
                .skip(6)
                .filter(|l| !l.is_empty() && *l != "=end sheet")
                .map(|l| l.trim_matches(['|', ' ']).to_string())
                .collect()
        };
        // Day first in Britain; the year is this one with none above.
        let mut doc = Document::with_style(start, gb);
        assert!(doc.set_cells(0, &[(0, 0, "2/3".into())]));
        assert_eq!(cells(&doc)[0], format!("{this_year}-03-02"));
        // An explicit year above is the year taken, and it carries on down.
        assert!(doc.set_cells(
            0,
            &[
                (1, 0, "5/6/2021".into()),
                (2, 0, "7/8".into()),
                (3, 0, "1/12".into())
            ]
        ));
        assert_eq!(
            &cells(&doc)[1..],
            ["2021-06-05", "2021-08-07", "2021-12-01"]
        );
        // Month first in the US.
        let mut doc = Document::with_style(start, us);
        assert!(doc.set_cells(0, &[(0, 0, "2/3".into())]));
        assert_eq!(cells(&doc)[0], format!("{this_year}-02-03"));
        // Not a day of the month is not a date, and is left as typed.
        assert!(doc.set_cells(0, &[(1, 0, "31/4".into())]));
        assert_eq!(cells(&doc)[1], "31/4");
    }

    #[test]
    fn entry_hints_follow_the_style() {
        let us = Style::new(date::Order::Mdy, '/', true);
        assert_eq!(
            entry_hint(&us, "Date"),
            "Date: MM/DD/YYYY, e.g. 01/31/2025 or ISO"
        );
        assert_eq!(entry_hint(&us, "Clock"), "Clock: e.g. 5:05 PM");
        assert_eq!(
            entry_hint(&us, "Datetime"),
            "Datetime: e.g. 01/31/2025 5:05 PM or ISO"
        );
        assert_eq!(
            entry_hint(&Style::ISO, "Datetime"),
            "Datetime: e.g. 2025-01-31T17:05"
        );
        assert_eq!(
            entry_hint(&us, "Duration"),
            "Duration: a timespan, e.g. PT1H30M"
        );
        assert_eq!(entry_hint(&us, ""), "");
        assert_eq!(entry_hint(&us, "Decimal[.2f]"), entry_hint(&us, "Decimal"));
        assert_eq!(
            entry_hint(&us, "Currency"),
            "Currency, an amount, e.g. $4, €5, £6 or 7BTC"
        );
        // A cell that does not fit says what would.
        let mut doc = Document::with_style(
            "=sheet T\n\nOn : Date\n\nOn\n2025-01-31\n\n=end sheet\n",
            us,
        );
        doc.set_cell(0, 0, 0, "soon");
        assert_eq!(
            doc.snapshot().sheets[0].rows[0][0].error.as_deref(),
            Some(
                "column `On` is `Date` and cannot hold `soon` \
                 (expected MM/DD/YYYY, e.g. 01/31/2025 or ISO)"
            )
        );
        assert!(
            doc.snapshot().problems[0]
                .message
                .contains("column `On` is `Date`")
        );
        // Every example is accepted as an entry for its type.
        for ty in ["Date", "Clock", "Datetime"] {
            let hint = entry_hint(&us, ty);
            let example = hint
                .split("e.g. ")
                .nth(1)
                .unwrap()
                .trim_end_matches(" or ISO");
            assert!(iso_entry(&us, ty, example, None).is_some(), "{hint}");
        }
    }

    #[test]
    fn a_file_in_another_zone_is_shown_on_local_clocks() {
        // A zone whose clocks this machine does not keep, wherever it is.
        let zone = match crate::zone::Zone::system().from_utc(0) {
            Some(32_400) => "America/New_York",
            _ => "Asia/Tokyo",
        };
        let text = format!("zone {zone}\n\n=sheet T\n\nAt\n2025-07-15T12:00\n\n=end sheet\n");
        // As the file writes it, for tools.
        let plain = Document::from_text(&text);
        assert_eq!(
            plain.snapshot().sheets[0].rows[0][0].display,
            "2025-07-15T12:00"
        );
        // For a person, on this machine's clocks; the source is untouched.
        let mut doc = Document::with_style(&text, Style::ISO);
        let cell = doc.snapshot().sheets[0].rows[0][0].clone();
        assert_eq!(cell.source, "2025-07-15T12:00");
        assert_ne!(cell.display, "2025-07-15T12:00");
        // What is typed is in the file's zone, as the source shows it.
        doc.set_cell(0, 0, 0, "2025-07-15T13:00");
        assert!(doc.text().contains("\n| 2025-07-15T13:00 |\n"));

        let bad = Document::from_text("zone Mars/Base\n\n=sheet T\n\nA\n1\n\n=end sheet\n");
        assert!(bad.snapshot().problems[0].message.contains("no time zone"));
        assert_eq!(bad.snapshot().sheets[0].rows[0][0].display, "1");
    }

    #[test]
    fn the_filter_legend_is_for_the_column_type() {
        let text = filter_help("String");
        assert!(text.contains("#\tText"), "{text}");
        assert!(text.contains(".starts_with(s)\tstarts with s"), "{text}");
        assert!(text.contains("==\tis equal to\t* == 'a'"), "{text}");
        assert!(text.contains("== ''\tis empty text\t* == ''"), "{text}");
        assert!(!text.contains("#\tParts of a date"));
        let number = filter_help("Float");
        assert!(number.contains(".is_nan()"));
        assert!(!number.contains(".starts_with"));
        assert!(filter_help("Date").contains(".weekday"));
        // No type: only what holds for every column.
        let any = filter_help("");
        assert!(any.contains("#\tCompare") && any.contains("#\tJoin"));
        assert!(!any.contains(".starts_with"));
        // Every row has its cells, and no heading stands twice in a row.
        for ty in ["String", "Float", "Date", ""] {
            let lines: Vec<String> = filter_help(ty).lines().map(String::from).collect();
            for (i, line) in lines.iter().enumerate() {
                if line.starts_with("#\t") {
                    assert!(
                        lines.get(i + 1).is_some_and(|n| !n.starts_with("#\t")),
                        "{ty}: {line}"
                    );
                } else {
                    let cells = if line.starts_with(":\t") { 2 } else { 3 };
                    assert_eq!(line.split('\t').count(), cells, "{ty}: {line}");
                }
            }
        }
    }

    #[test]
    fn every_filter_example_is_a_filter_the_column_takes() {
        let text = "=sheet T\n\nS : String\nF : Float\nD : Date\nT : Clock\nDT : Datetime\nU : Duration\n\n| S | F | D | T | DT | U |\n| - | - | - | - | - | - |\n| a | 1 | 2025-01-31 | 08:00 | 2025-01-31T08:00 | PT1H |\n\n=end sheet\n";
        let doc = Document::from_text(text);
        for (col, ty) in [
            (0, "String"),
            (1, "Float"),
            (2, "Date"),
            (3, "Clock"),
            (4, "Datetime"),
            (5, "Duration"),
        ] {
            for line in filter_help(ty)
                .lines()
                .filter(|l| !l.starts_with("#\t") && !l.starts_with(":\t"))
            {
                let example = line.split('\t').nth(2).unwrap();
                assert_eq!(doc.check_filter(0, col, example), Ok(()), "{ty}: {example}");
            }
        }
    }

    #[test]
    fn the_format_legend_is_for_the_column_type() {
        let mass = format_help("Mass");
        assert!(mass.contains("#\tuncertainty flags"), "{mass}");
        assert!(mass.contains("#\tunit flags"));
        assert!(!mass.contains("#\tDate"));
        // `*` is for a unit, `$` for money: a Currency is not a Quantity.
        assert!(mass.contains("*m → 1.5km") && !mass.contains("$EUR"));
        let money = format_help("Currency");
        assert!(money.contains("$EUR") && !money.contains("*m →"));
        let any = format_help("Quantity");
        assert!(any.contains("*m →") && !any.contains("$EUR"));
        let date = format_help("Date");
        assert!(
            date.contains("%Y %y\tyear: 2025 or 25\t%Y → 2025"),
            "{date}"
        );
        assert!(!date.contains("uncertainty"));
        let int = format_help("Integer");
        assert!(int.contains("#\tconversions"));
        assert!(int.contains("d\twhole") && !int.contains("f\tfixed"));
        let number = format_help("Decimal");
        assert!(number.contains("f\tfixed") && !number.contains("d\twhole"));
        for none in ["", "Nonesuch"] {
            assert_eq!(format_help(none), number);
        }
        // Every row has its three cells.
        for ty in ["Integer", "Float", "Scientific", "Mass", "Date", "Boolean"] {
            for line in format_help(ty).lines().filter(|l| !l.starts_with("#\t")) {
                let cells = if line.starts_with(":\t") { 2 } else { 3 };
                assert_eq!(line.split('\t').count(), cells, "{ty}: {line}");
            }
        }
    }

    #[test]
    fn a_block_of_cells_is_summed_exactly() {
        let text =
            "=sheet T\n\nName | A | B\nx | 1 | 0.5\ny | 2 |\nz | = 1.0/3 | 1e2\n\n=end sheet\n";
        let doc = Document::from_text(text);
        let sum = |from, to| doc.summary(0, from, to).unwrap();
        let numbers = |s: &str, a: &str| Some((s.to_string(), a.to_string()));
        // Exact numbers add up exactly, and are shown as cells are.
        let a = sum((0, 1), (2, 1));
        assert_eq!((a.count, a.numbers), (3, numbers("3.33", "1.11")));
        // Text counts but does not add; an empty cell does neither.
        let top = sum((0, 0), (1, 2));
        assert_eq!((top.count, top.numbers), (5, numbers("3.5", "1.17")));
        // One Num makes the total a Num.
        let b = sum((0, 2), (2, 2));
        assert_eq!((b.count, b.numbers), (2, numbers("1.005e2", "5.025e1")));
        let names = sum((0, 0), (2, 0));
        assert_eq!((names.count, names.numbers), (3, None));
        // A block that runs off the sheet is cut to it.
        assert_eq!(sum((2, 1), (9, 9)).count, 2);
        assert!(doc.summary(5, (0, 0), (1, 1)).is_none());
    }

    #[test]
    fn measures_of_one_kind_are_summed_and_averaged() {
        let doc = Document::from_text(concat!(
            "=sheet T\n\n| Mass | Money | Span | Mixed | Plain | Len | Odd |\n| - | - | - | - | - | - | - |\n",
            "| 5kg | $5 | 10s | 5kg | 1 | 5in | 1m.s |\n",
            "| 300g | $3 | 20s | 2m | 2 | 2m | 1km.s |\n\n=end sheet\n",
        ));
        let glance = |col| doc.summary(0, (0, col), (1, col)).unwrap();
        let of = |col| glance(col).numbers;
        let pair = |s: &str, m: &str| Some((s.to_string(), m.to_string()));
        // In the unit of the first, to two places.
        assert_eq!(of(0), pair("5.30kg", "2.65kg"));
        assert_eq!(of(1), pair("8.00USD", "4.00USD"));
        assert_eq!(of(2), pair("30.00s", "15.00s"));
        // Two kinds make no sum, and plain numbers still do.
        assert_eq!(of(3), None);
        assert_eq!(glance(3).count, 2);
        assert_eq!(of(4), pair("3", "1.5"));
        // Units that differ are summed in the type's own, not the first's.
        assert_eq!(of(5), pair("2.13m", "1.06m"));
        // Where the type has none, only the count.
        assert_eq!(of(6), None);
        assert_eq!(glance(6).count, 2);
        // Across columns, two kinds make none either.
        assert_eq!(doc.summary(0, (0, 0), (1, 1)).unwrap().numbers, None);
        // Under a filter, the rows shown are summed.
        let shown = doc.summary_of_rows(0, &[1], (0, 0)).unwrap();
        assert_eq!(shown.numbers, pair("300.00g", "300.00g"));
    }

    #[test]
    fn a_function_of_the_files_own_can_be_added_and_taken_out() {
        let mut doc = Document::from_text("=sheet T\n\n| A |\n| - |\n| 4 |\n\n=end sheet\n");
        assert!(doc.add_function("Half(x)", "= x / 2").is_ok());
        assert!(doc.text().starts_with("fn Half(x) = x / 2\n\n=sheet T\n"));
        assert_eq!(doc.snapshot().funcs[0].usage, "Half(x)");
        // It can be called.
        assert!(doc.add_function("fn Twice(a, b)", "Half(a) + b").is_ok());
        // A name in use, a builtin's, a bad head or no expression: refused.
        assert!(doc.add_function("Half(x)", "x").is_err());
        assert!(doc.add_function("sum(x)", "x").is_err());
        assert!(doc.add_function("Half", "x").is_err());
        assert!(doc.add_function("Odd(x)", "").is_err());
        assert!(doc.add_function("Odd(x)", "x +").is_err());
        assert_eq!(doc.snapshot().funcs.len(), 2);
        // Out again, with the comment above it.
        let mut doc = Document::from_text(
            "// Half of it.\nfn Half(x) = x / 2\n\n=sheet T\n\n| A |\n| - |\n| 4 |\n\n=end sheet\n",
        );
        assert!(doc.delete_function("Half").is_ok());
        assert_eq!(
            doc.text(),
            "=sheet T\n\n| A |\n| - |\n| 4 |\n\n=end sheet\n"
        );
        assert!(doc.delete_function("Half").is_err());
        assert!(doc.undo());
        assert_eq!(doc.snapshot().funcs.len(), 1);
    }

    #[test]
    fn a_decimal_takes_its_format_in_the_brackets() {
        let text = "=sheet T\n\nA : Decimal[.4f]\nB : Decimal\n\n| A | B | C |\n| - | - | - |\n| 5.0 | 1.5 | 2.0 |\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );
        let shown = |doc: &Document, c: usize| {
            doc.snapshot().sheets[0].rows[0][c]
                .display
                .trim()
                .to_string()
        };
        assert_eq!(shown(&doc, 0), "5.0000");
        // With no format every digit is shown.
        assert_eq!(shown(&doc, 1), "1.5");
        let ty = |doc: &Document, c: usize| doc.snapshot().sheets[0].columns[c].ty.clone();
        assert_eq!(
            (ty(&doc, 0).as_str(), ty(&doc, 1).as_str()),
            ("Decimal", "Decimal")
        );
        // A format set is written in the brackets, and taken away again.
        doc.set_column_format(0, &[1], Some(".1f")).unwrap();
        assert!(doc.text().contains("B : Decimal[.1f]"), "{}", doc.text());
        doc.set_column_format(0, &[1], None).unwrap();
        assert!(doc.text().contains("B : Decimal\n"), "{}", doc.text());
        doc.set_column_types(0, &[2], Some("Decimal[.2f]"));
        assert!(doc.text().contains("C : Decimal[.2f]"), "{}", doc.text());
        // Another type lets go of the format.
        doc.set_column_types(0, &[2], Some("Integer"));
        assert!(doc.text().contains("C : Integer\n"), "{}", doc.text());
    }

    #[test]
    fn a_filtered_block_is_summed_over_the_rows_shown() {
        let text = "=sheet T\n\nName | A\nx | 1\ny | 2\nz | 4\n\n=end sheet\n";
        let doc = Document::from_text(text);
        let s = doc.summary_of_rows(0, &[0, 2], (1, 1)).unwrap();
        assert_eq!(
            (s.count, s.numbers),
            (2, Some(("5".to_string(), "2.5".to_string())))
        );
    }

    #[test]
    fn columns_can_be_moved() {
        let mut doc = Document::from_text(SALES);
        let names = |doc: &Document| -> Vec<String> {
            let columns = &doc.snapshot().sheets[0].columns;
            columns.iter().map(|c| c.name.clone()).collect()
        };
        assert_eq!(names(&doc), ["Month", "Revenue", "Cost", "Profit", "Tax"]);

        // A data column, with its cells, and the sheet lined up again.
        doc.move_columns(0, 0, 1, 2).unwrap();
        assert_eq!(names(&doc), ["Revenue", "Cost", "Month", "Profit", "Tax"]);
        assert!(
            doc.text()
                .contains("| Revenue | Cost | Month | Profit | Tax |\n| ------- | ---- | ----- | ------ | --- |\n| 100     | 60   | Jan   | *      | *   |\n| 120     | 70   | Feb   | *      | *   |\n")
        );
        assert_eq!(col(&doc, 0, 2), ["Jan", "Feb"]);
        assert_eq!(col(&doc, 0, 3), ["40", "50"]);
        // Two at once, back to the left.
        doc.move_columns(0, 1, 2, 0).unwrap();
        assert_eq!(names(&doc), ["Cost", "Month", "Revenue", "Profit", "Tax"]);
        // One step to undo.
        assert!(doc.undo());
        assert_eq!(names(&doc), ["Revenue", "Cost", "Month", "Profit", "Tax"]);

        // A formula column, among the formula columns.
        doc.move_columns(0, 4, 1, 3).unwrap();
        assert_eq!(names(&doc), ["Revenue", "Cost", "Month", "Tax", "Profit"]);
        assert!(
            doc.text().contains(
                "| Revenue | Cost | Month | Tax | Profit |\n| ------- | ---- | ----- | --- | ------ |\n| 100     | 60   | Jan   | *   | *      |\n"
            )
        );
        assert_eq!(col(&doc, 0, 3), ["8.0", "10.0"]);
        assert!(doc.snapshot().problems.is_empty());

        // Not off the sheet.
        let before = doc.text().to_string();
        assert!(doc.move_columns(0, 3, 2, 4).is_err());
        assert!(doc.move_columns(0, 9, 1, 0).is_err());
        assert!(doc.move_columns(0, 1, 1, 1).is_ok());
        assert_eq!(doc.text(), before);
    }

    #[test]
    fn formula_columns_go_among_data_columns() {
        let text = "const Rate = 20%\n\n=sheet Sales\n\n\
                    | Month | Revenue | Cost | Left                  | Profit | Tax |\n\
                    | ----- | ------- | ---- | --------------------- | ------ | --- |\n\
                    | Jan   | 100     | 60   | = [*-1; *] + [*+1; *] | *      | *   |\n\
                    | Feb   | 120     | 70   | 5                     | *      | *   |\n\n\
                    Profit := Revenue - Cost\nTax := Profit * Rate\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        let names = |doc: &Document| -> Vec<String> {
            let columns = &doc.snapshot().sheets[0].columns;
            columns.iter().map(|c| c.name.clone()).collect()
        };
        assert!(doc.snapshot().problems.is_empty());
        assert_eq!(col(&doc, 0, 3), ["100", "5"]);

        // A formula column to the left of a data column. The cell that
        // counted columns from itself still reads the two it read, and the
        // `Name := expression` lines stay as they are.
        doc.move_columns(0, 4, 1, 2).unwrap();
        assert_eq!(
            names(&doc),
            ["Month", "Revenue", "Profit", "Cost", "Left", "Tax"]
        );
        let now = doc.text();
        assert!(
            now.contains(
                "| Month | Revenue | Profit | Cost | Left                  | Tax |\n\
                 | ----- | ------- | ------ | ---- | --------------------- | --- |\n\
                 | Jan   | 100     | *      | 60   | = [*-1; *] + [*-2; *] | *   |\n\
                 | Feb   | 120     | *      | 70   | 5                     | *   |\n"
            ),
            "{now}"
        );
        assert!(now.contains("\nProfit := Revenue - Cost\nTax := Profit * Rate\n"));
        assert_eq!(col(&doc, 0, 2), ["40", "50"]);
        assert_eq!(col(&doc, 0, 4), ["100", "5"]);
        assert!(doc.snapshot().problems.is_empty());
        // Its cells show its formula, and typing in one changes the formula.
        assert_eq!(
            doc.snapshot().sheets[0].rows[1][2].source,
            "= Revenue - Cost"
        );
        doc.set_cell(0, 1, 2, "= Revenue - Cost - 1");
        assert!(doc.text().contains("Profit := Revenue - Cost - 1\n"));
        assert_eq!(col(&doc, 0, 2), ["39", "49"]);
        assert!(doc.undo());

        // A new row has `*` there, and pasting over the column leaves it.
        doc.insert_rows(0, 2, 1);
        assert!(
            doc.text()
                .contains("\n|       |         | *      |      |                       | *   |\n")
        );
        doc.set_cells(
            0,
            &[(2, 1, "9".into()), (2, 2, "7".into()), (2, 3, "4".into())],
        );
        assert_eq!(col(&doc, 0, 2), ["40", "50", "5"]);
        assert!(doc.undo() && doc.undo());

        // A data column to the right of every formula column.
        doc.move_columns(0, 0, 1, 5).unwrap();
        assert_eq!(
            names(&doc),
            ["Revenue", "Profit", "Cost", "Left", "Tax", "Month"]
        );
        assert_eq!(col(&doc, 0, 4), ["8.0", "10.0"]);
        assert_eq!(col(&doc, 0, 5), ["Jan", "Feb"]);
        assert!(doc.undo());

        // A new column is the last, and a new formula column is named in
        // the header row, with its `*`s.
        let among = doc.text().to_string();
        doc.add_column(0, "Note").unwrap();
        doc.add_computed(0, "Net", "Profit - Tax").unwrap();
        assert_eq!(
            names(&doc),
            [
                "Month", "Revenue", "Profit", "Cost", "Left", "Tax", "Note", "Net"
            ]
        );
        assert!(doc.text().contains("| Tax | Note | Net |\n"));
        assert!(doc.text().contains("| *   |      | *   |\n"));
        assert!(
            doc.text()
                .contains("\nTax := Profit * Rate\nNet := Profit - Tax\n")
        );
        assert_eq!(col(&doc, 0, 7), ["32.0", "40.0"]);
        // Renamed with its formula, and deleted with it.
        doc.rename_column(0, 2, "Gain").unwrap();
        assert!(doc.text().contains("| Revenue | Gain | Cost |"));
        assert!(
            doc.text()
                .contains("\nGain := Revenue - Cost\nTax := Gain * Rate\n")
        );
        doc.delete_columns(0, 2, 1).unwrap();
        assert_eq!(
            names(&doc),
            ["Month", "Revenue", "Cost", "Left", "Tax", "Note", "Net"]
        );
        assert!(!doc.text().contains("Gain :=") && !doc.text().contains("| Gain"));
        assert!(doc.undo() && doc.undo() && doc.undo() && doc.undo());
        assert_eq!(doc.text(), among);
        assert!(doc.undo());
        assert_eq!(doc.text(), text);

        // Written by hand: a cell of a formula column that is not `*`, and
        // a formula column that the header row does not name.
        let bad = Document::from_text("=sheet T\n\nA | B\n1 | 2\n\nB := A + 1\n\n=end sheet\n");
        let problems = &bad.snapshot().problems;
        assert!(
            problems[0].message.contains("its cells are written `*`"),
            "{problems:?}"
        );
        let unnamed = Document::from_text("=sheet T\n\nA\n1\n\nB := A + 1\n\n=end sheet\n");
        let problems = &unnamed.snapshot().problems;
        assert!(
            problems[0].message.contains("is not in the header row"),
            "{problems:?}"
        );
        // It is still shown, and moving any column names it.
        assert_eq!(col(&unnamed, 0, 1), ["2"]);
        let mut fixed = unnamed;
        fixed.move_columns(0, 1, 1, 0).unwrap();
        assert_eq!(
            fixed.text(),
            "=sheet T\n\n| B   | A   |\n| --- | --- |\n| *   | 1   |\n\nB := A + 1\n\n=end sheet\n"
        );
        assert!(fixed.snapshot().problems.is_empty());
    }

    #[test]
    fn cut_cells_keep_what_they_read() {
        let cols = ["A", "B", "C", "D"];
        let moved =
            |cell: &str, from, block: Block, by| moved_cell(cell, from, &block, by, "T", 6, &cols);
        // Sideways counts the columns again, and up or down the rows.
        assert_eq!(
            moved("= [*-2; *] * 10", (2, 3), (2..3, 3..4), (0, -3)),
            "= [*+1; *] * 10"
        );
        assert_eq!(
            moved("= [B; *-1] + 10", (2, 3), (2..3, 3..4), (2, 0)),
            "= [B; *-3] + 10"
        );
        assert_eq!(
            moved("= T[*-1; *-1]", (2, 3), (2..3, 3..4), (1, -1)),
            "= T[*; *-2]"
        );
        // A plain `*` read of a cell that is not cut is that cell still, and
        // a range ending on one goes as it is.
        assert_eq!(
            moved("= [*; *-1]", (2, 3), (2..3, 3..4), (0, -2)),
            "= [*+2; *-1]"
        );
        assert_eq!(
            moved("= sum([B; *-2..*])", (2, 3), (2..3, 3..4), (2, 0)),
            "= sum([B; *-2..*])"
        );
        assert_eq!(
            moved("= sum([B; *-2..*-1])", (2, 3), (2..3, 3..4), (2, 0)),
            "= sum([B; *-4..*-3])"
        );
        // A number says where it means already, and a name alone or a `*`
        // is the row it was in (D221).
        assert_eq!(
            moved("= [1; 0] + [B; *] + B", (2, 3), (2..3, 3..4), (2, -2)),
            "= [1; 0] + [B; *-2] + [B; *-2]"
        );
        // Cells cut together stay as far apart; a number or a name follows. A
        // cell not cut with it is read where it is, a row up from here.
        assert_eq!(
            moved(
                "= [*-1; *] + [*-3; *] + [C; 2]",
                (2, 3),
                (2..3, 2..4),
                (1, -2)
            ),
            "= [*-1; *] + [*-1; *-1] + [A; 3]"
        );
        assert_eq!(moved("*-1", (2, 3), (2..3, 3..4), (0, -2)), "*-1");
    }

    #[test]
    fn formulas_follow_a_cut_cell() {
        let text = "const K = T[C; 1]\n\n=sheet T\n\nA | B | C | D                                    | E\n  |   | 1 | = [*-1; *] + C                       | *\n  |   | 5 | = [*-1; *] * 10 + [2; *-1] + T[C; *] | *\n  |   |   | = sum(T.C)                           | *\n\n\
                    E := C * 2\n\n=end sheet\n\n=sheet U\n\nX\n= T[2; 1] + T[; 1].C + T.C[1]\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert_eq!(col(&doc, 0, 3), ["2", "56", "6"]);
        // The 5 goes from C to A and down a row, as a cut and a paste do it.
        doc.set_cell(0, 1, 2, "");
        doc.paste_cut(0, (1, 2), (2, 0), &[vec!["5".to_string()]]);
        let now = doc.text();
        assert!(now.contains("const K = T[A; 2]\n"), "{now}");
        assert!(
            now.contains("| = [*-3; *+1] * 10 + [2; *-1] + T[A; *+1]"),
            "{now}"
        );
        assert!(now.contains("= T[0; 2] + T[; 2].A + T.A[2]"), "{now}");
        // A formula column and a whole column read the place.
        assert!(now.contains("E := C * 2\n"), "{now}");
        assert!(now.contains("= sum(T.C)"), "{now}");
        assert_eq!(col(&doc, 0, 3), ["2", "56", "1"]);
        assert_eq!(col(&doc, 1, 0), ["15"]);
        assert!(doc.snapshot().problems.is_empty());

        // A column named on its own follows too.
        let mut doc =
            Document::from_text("=sheet T\n\nA | B | C\n  | 5 | = B * 2\n  |   |\n\n=end sheet\n");
        doc.set_cell(0, 0, 1, "");
        doc.paste_cut(0, (0, 1), (1, 0), &[vec!["5".to_string()]]);
        assert!(doc.text().contains("| = [A; *+1] * 2"), "{}", doc.text());
        assert_eq!(col(&doc, 0, 2), ["10", ""]);

        // Put down on the cell it reads, a formula is an error, not refused.
        let mut doc = Document::from_text("=sheet T\n\nA | B\n1 | = [*-1; *]\n\n=end sheet\n");
        doc.set_cell(0, 0, 1, "");
        assert!(doc.paste_cut(0, (0, 1), (0, 0), &[vec!["= [*-1; *]".to_string()]]));
        assert!(
            doc.text().contains("\n| = [*; *] |     |\n"),
            "{}",
            doc.text()
        );
        assert!(!doc.snapshot().problems.is_empty());
    }

    #[test]
    fn edits_as_one_undo_as_one() {
        let text = "=sheet T\n\n| A   | B   |\n| --- | --- |\n| 1   | 2   |\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert!(doc.as_one(|doc| {
            doc.set_cell(0, 0, 0, "");
            doc.set_cell(0, 0, 1, "1");
        }));
        assert_eq!(col(&doc, 0, 1), ["1"]);
        assert!(doc.undo());
        assert_eq!(doc.text(), text);
        assert!(!doc.undo());
        assert!(!doc.as_one(|_| {}));
        // Edits that come to nothing leave nothing to undo.
        assert!(!doc.as_one(|doc| {
            doc.set_cell(0, 0, 0, "");
            doc.set_cell(0, 0, 0, "1");
        }));
        assert!(!doc.undo());
    }

    #[test]
    fn a_sheet_moves_with_its_comment() {
        let text = "// One\n=sheet T\n\n| A |\n| - |\n| 1 |\n\n=end sheet\n\n=sheet U\n\n| X |\n| - |\n| 2 |\n\n=end sheet\n\n// Three\n=sheet V\n\n| Y |\n| - |\n| 3 |\n\n=end sheet\n";
        let order = |doc: &Document| {
            doc.snapshot()
                .sheets
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
        };
        let mut doc = Document::from_text(text);
        doc.move_sheet(0, 2).unwrap();
        assert_eq!(order(&doc), ["U", "V", "T"]);
        assert!(doc.text().contains("// One\n=sheet T\n"));
        assert!(doc.snapshot().problems.is_empty());
        doc.move_sheet(2, 1).unwrap();
        assert_eq!(order(&doc), ["U", "T", "V"]);
        assert!(
            doc.text()
                .contains("| 1 |\n\n=end sheet\n\n// Three\n=sheet V\n")
        );
        doc.move_sheet(1, 0).unwrap();
        assert_eq!(doc.text(), text);
    }

    #[test]
    fn a_link_in_a_note_follows_its_target() {
        let map = |t: &NoteTarget| match t {
            NoteTarget::Sheet(_) => Some(NoteTarget::Sheet("U".into())),
            _ => None,
        };
        let text = "=note See [t](#T) and [c](#T.A)\n\n=sheet T\n\n=end sheet\n";
        assert_eq!(
            retarget_links(text, &map),
            "=note See [t](#U) and [c](#T.A)\n\n=sheet T\n\n=end sheet\n"
        );
    }

    const NOTED: &str = "=note[T] About T\n\n=note[T.A] The A\n\n=note[T[A;2]] Third\n\n\n=sheet T\n\n| A |\n| - |\n| 1 |\n| 2 |\n| 3 |\n\n=end sheet\n\n=sheet U\n\n| X |\n| - |\n| 9 |\n\n=end sheet\n";

    #[test]
    fn a_note_moves_with_its_sheet_across_a_gap() {
        let mut doc = Document::from_text(NOTED);
        doc.move_sheet(0, 1).unwrap();
        let text = doc.text().to_string();
        assert!(text.find("=sheet U\n").unwrap() < text.find("=note[T] About T").unwrap());
        assert!(doc.snapshot().problems.is_empty());
        doc.move_sheet(1, 0).unwrap();
        assert!(doc.text().starts_with("=note[T] About T"));
    }

    #[test]
    fn a_note_follows_a_renamed_sheet_and_column() {
        let mut doc = Document::from_text(NOTED);
        doc.rename_sheet(0, "Tab").unwrap();
        assert!(doc.text().contains("=note[Tab] About T"));
        assert!(doc.text().contains("=note[Tab.A] The A"));
        assert!(doc.text().contains("=note[Tab[A;2]] Third"));
        doc.rename_column(0, 0, "B").unwrap();
        assert!(doc.text().contains("=note[Tab.B] The A"));
        assert!(doc.text().contains("=note[Tab[B;2]] Third"));
        assert!(doc.snapshot().problems.is_empty());
    }

    #[test]
    fn a_note_follows_rows_inserted_and_deleted() {
        let mut doc = Document::from_text(NOTED);
        doc.insert_rows(0, 0, 2);
        assert!(doc.text().contains("=note[T[A;4]] Third"));
        doc.delete_rows(0, 0, 2);
        assert!(doc.text().contains("=note[T[A;2]] Third"));
        doc.delete_rows(0, 2, 1);
        assert!(!doc.text().contains("Third"));
        assert!(doc.text().contains("=note[T.A] The A"));
    }

    #[test]
    fn a_note_goes_with_a_deleted_column_or_sheet() {
        let text = NOTED.replace(
            "| A |\n| - |\n| 1 |\n| 2 |\n| 3 |",
            "| A | B |\n| - | - |\n| 1 | 4 |\n| 2 | 5 |\n| 3 | 6 |",
        );
        let mut doc = Document::from_text(&text);
        doc.delete_columns(0, 0, 1).unwrap();
        assert!(!doc.text().contains("The A") && !doc.text().contains("Third"));
        assert!(doc.text().contains("=note[T] About T"));
        doc.delete_sheet(0).unwrap();
        assert!(!doc.text().contains("=note[T]"));
    }

    #[test]
    fn a_sheet_is_duplicated_just_after_itself() {
        let text = "=sheet T\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n=end sheet\n\n// Kept\n=sheet U\n\n| X |\n| - |\n| 9 |\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert_eq!(doc.duplicate_sheet(0), Ok("T_001".to_string()));
        let names: Vec<_> = doc
            .snapshot()
            .sheets
            .iter()
            .map(|t| t.name.clone())
            .collect();
        assert_eq!(names, ["T", "T_001", "U"]);
        assert_eq!(doc.duplicate_sheet(0), Ok("T_002".to_string()));
        assert!(doc.snapshot().problems.is_empty());
        assert!(doc.text().contains("// Kept\n=sheet U\n"), "{}", doc.text());
    }

    #[test]
    fn a_sheet_goes_from_one_file_to_another_as_its_block_of_text() {
        let from = Document::from_text(
            "const VatRate = 20%\n\n=sheet Orders\n\n| Net | Gross |\n| --- | ----- |\n| 10  | *     |\n\nGross := Net * (1 + VatRate)\n\n=end sheet\n",
        );
        let block = from.sheet_block(0).unwrap();
        assert!(block.starts_with("=sheet Orders\n") && !block.contains("const"));
        // A file without the constant: pasted, and told what it lacks.
        let mut to = Document::from_text("=sheet Other\n\n| X |\n| - |\n| 9 |\n\n=end sheet\n");
        let (name, missing) = to.paste_sheet_block(&block, 0).unwrap();
        assert_eq!(
            (name.as_str(), missing),
            ("Orders", vec!["VatRate".to_string()])
        );
        let names: Vec<_> = to
            .snapshot()
            .sheets
            .iter()
            .map(|t| t.name.clone())
            .collect();
        assert_eq!(names, ["Other", "Orders"]);
        // Pasted again, it is `Orders_001`; and it is one step to undo.
        let (again, _) = to.paste_sheet_block(&block, 1).unwrap();
        assert_eq!(again, "Orders_001");
        assert!(to.undo() && to.undo());
        assert_eq!(to.snapshot().sheets.len(), 1);
        // A file with the constant is told of nothing, and a constant of
        // the name moves the sheet's out of the way.
        let mut with = Document::from_text(
            "const VatRate = 20%\nconst Orders = 1\n\n=sheet O\n\n| X |\n| - |\n| 9 |\n\n=end sheet\n",
        );
        let (name, missing) = with.paste_sheet_block(&block, 0).unwrap();
        assert_eq!(name, "Orders_001");
        assert!(missing.is_empty(), "{missing:?}");
        assert!(with.snapshot().problems.is_empty());
        // What is not a sheet is refused.
        assert!(with.paste_sheet_block("just some text", 0).is_err());
        assert!(with.paste_sheet_block("| A |\n| - |\n| 1 |\n", 0).is_err());
    }

    #[test]
    fn a_sheet_pasted_onto_another_replaces_it_under_its_name_copied() {
        let text = "=sheet T\n\n| A   | B   |\n| --- | --- |\n| 1   | 2   |\n\nB := A + 1\n\n=end sheet\n\n// Kept\n=sheet U\n\n| X |\n| - |\n| 9 |\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert_eq!(doc.paste_sheet(0, 1), Ok("T_001".to_string()));
        let columns = &doc.snapshot().sheets[1].columns;
        assert_eq!(
            columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["A", "B"]
        );
        assert_eq!(col(&doc, 1, 1), ["2"]);
        assert_eq!(doc.snapshot().sheets[1].name, "T_001");
        assert!(doc.text().contains("// Kept\n=sheet T_001\n"));
        // Pasted again, onto the copy: the next free name.
        assert_eq!(doc.paste_sheet(1, 0), Ok("T_002".to_string()));
        assert!(doc.undo());
        assert!(doc.undo());
        assert_eq!(doc.text(), text);
    }

    #[test]
    fn steps_joined_since_a_mark_undo_as_one() {
        let text = "=sheet T\n\n| A   | B   |\n| --- | --- |\n| 1   | 2   |\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        let mark = doc.undo_mark();
        doc.set_cell(0, 0, 0, "3");
        doc.rename_column(0, 1, "B_001").unwrap();
        doc.join_since(mark);
        assert!(doc.undo());
        assert_eq!(doc.text(), text);
        assert!(!doc.undo());
    }

    #[test]
    fn moved_rows_keep_a_range_that_starts_after() {
        let text = "=sheet T\n\nName | N | M\na | 1 |\nb | 2 |\nc | 3 |\n\
                    d | 4 | = sum([N; 0^..2]) + sum([N; ^2])\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert_eq!(col(&doc, 0, 2), ["", "", "", "8"]);
        // `b` to the bottom: the range still starts after `a`, and the
        // first two are whichever rows are first.
        doc.move_rows(0, 1, 1, 3).unwrap();
        let now = doc.text();
        assert!(now.contains("| = sum([N; 0^..3]) + sum([N; ^2])"), "{now}");
        // `a` to the bottom: there is no row left to start after.
        doc.move_rows(0, 0, 1, 3).unwrap();
        let now = doc.text();
        assert!(now.contains("| = sum([N; 0..2]) + sum([N; ^2])"), "{now}");
        assert!(doc.snapshot().problems.is_empty());
    }

    #[test]
    fn moved_rows_keep_what_reads_them() {
        let text = "const First = T[N; 0]\n\n=sheet T\n\nName | N | M                                   | Sum\na    | 1 |                                     | *\nb    | 2 |                                     | *\nc    | 3 | = [N; *-1] + 10                     | *\n\
                    d    | 4 | = [N; 0] + sum([N; 0..1]) + [N; -3] | *\n\nSum := N + ([N; *-1] // 0)\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert_eq!(col(&doc, 0, 2), ["", "", "12", "6"]);
        assert_eq!(col(&doc, 0, 3), ["1", "3", "5", "7"]);
        // `b` to the bottom: what read it still does, and the range follows
        // its ends, taking in the rows now between them.
        doc.move_rows(0, 1, 1, 3).unwrap();
        assert_eq!(col(&doc, 0, 0), ["a", "c", "d", "b"]);
        let now = doc.text();
        assert!(now.contains("| = [N; *+2] + 10"), "{now}");
        assert!(
            now.contains("| = [N; 0] + sum([N; 0..3]) + [N; -1]"),
            "{now}"
        );
        assert!(now.contains("const First = T[N; 0]\n"), "{now}");
        assert_eq!(col(&doc, 0, 2), ["", "12", "13", ""]);
        // The formula column still reads the row before, in the new order.
        assert!(now.contains("Sum := N + ([N; *-1] // 0)\n"), "{now}");
        assert_eq!(col(&doc, 0, 3), ["1", "4", "7", "6"]);
        assert!(doc.snapshot().problems.is_empty());
        // `a` down one: the number follows it, in the constant too.
        doc.move_rows(0, 0, 1, 1).unwrap();
        assert!(
            doc.text().contains("const First = T[N; 1]\n"),
            "{}",
            doc.text()
        );
        assert!(
            doc.text().contains("| = [N; 1] + sum([N; 1..3]) + [N; -1]"),
            "{}",
            doc.text()
        );
        assert!(doc.undo());
        assert!(doc.text().contains("const First = T[N; 0]\n"));
    }

    #[test]
    fn the_example_of_references_holds_through_moves_and_cuts() {
        // The checks that must hold through anything: `cell` and `own`.
        let failed = |doc: &Document| col(doc, 2, 2)[..2].join(" ");
        let cut = |doc: &mut Document, from: (usize, usize), to: (usize, usize)| {
            let source = doc.snapshot().sheets[0].rows[from.0][from.1].source.clone();
            doc.set_cell(0, from.0, from.1, "");
            doc.paste_cut(0, from, to, &[vec![source]]);
        };
        // The second part of the cut, copy and paste example, which stands
        // alone.
        let whole = include_str!("../../examples/ccp.omx");
        let text = &whole[whole.find("\nconst Corner").expect("the references part") + 1..];
        let mut doc = Document::from_text(text);
        assert_eq!(col(&doc, 2, 2), ["0", "0", "0", "0"]);

        // Rows and columns, moved about.
        doc.move_rows(0, 3, 4, 10).unwrap();
        assert_eq!(failed(&doc), "0 0", "{}", doc.text());
        doc.move_rows(0, 0, 1, 19).unwrap();
        doc.move_rows(0, 15, 5, 2).unwrap();
        assert_eq!(failed(&doc), "0 0", "{}", doc.text());
        doc.move_columns(0, 1, 2, 5).unwrap();
        assert_eq!(failed(&doc), "0 0", "{}", doc.text());
        doc.move_columns(0, 7, 1, 0).unwrap();
        doc.move_columns(0, 8, 1, 9).unwrap();
        assert_eq!(failed(&doc), "0 0", "{}", doc.text());
        assert!(doc.snapshot().problems.is_empty());

        // A number that much else reads, cut and put down elsewhere; then a
        // formula, into the gap it left.
        let mut doc = Document::from_text(text);
        cut(&mut doc, (0, 1), (10, 3));
        assert!(doc.text().contains("const Corner  = Grid[3; 10]\n"));
        assert_eq!(failed(&doc), "0 0", "{}", doc.text());
        cut(&mut doc, (17, 7), (0, 1));
        assert!(
            doc.text().contains("= [*+2; *+14] + [*+3; *+15]"),
            "{}",
            doc.text()
        );
        assert_eq!(failed(&doc), "0 0", "{}", doc.text());
        // And all of it moved again.
        doc.move_rows(0, 0, 3, 12).unwrap();
        doc.move_columns(0, 3, 1, 1).unwrap();
        assert_eq!(failed(&doc), "0 0", "{}", doc.text());
    }

    #[test]
    fn columns_can_be_put_in_and_copied() {
        let text = "const K = T[1; 0] + T[-1; 0]\n\n=sheet T\n\nA | B | C                                  | S\n1 | 2 | = [*-1; *] * 10 + [0; *] + [-3; *] | *\n3 | 4 | = [*-2; *]                         | *\n\n\
                    S := A + [1; *]\n\n=end sheet\n";
        let names = |doc: &Document| -> Vec<String> {
            let columns = &doc.snapshot().sheets[0].columns;
            columns.iter().map(|c| c.name.clone()).collect()
        };
        let mut doc = Document::from_text(text);
        assert_eq!(col(&doc, 0, 2), ["23", "3"]);
        // A new column to the left of B: what counted B or S still does.
        doc.insert_column(0, 1, "N").unwrap();
        assert_eq!(names(&doc), ["A", "N", "B", "C", "S"]);
        let now = doc.text();
        assert!(now.contains("const K = T[2; 0] + T[-1; 0]\n"), "{now}");
        assert!(
            now.contains("| = [*-1; *] * 10 + [0; *] + [-3; *]"),
            "{now}"
        );
        assert!(now.contains("| = [*-3; *]"), "{now}");
        assert!(now.contains("S := A + [2; *]\n"), "{now}");
        assert_eq!(col(&doc, 0, 3), ["23", "3"]);
        assert_eq!(col(&doc, 0, 4), ["3", "7"]);
        // One step to undo.
        assert!(doc.undo());
        assert_eq!(doc.text(), text);
        assert!(!doc.can_undo());

        // A formula column, before the others.
        doc.insert_computed(0, 0, "D", "A * 2").unwrap();
        assert_eq!(names(&doc), ["D", "A", "B", "C", "S"]);
        let now = doc.text();
        assert!(now.contains("const K = T[2; 0] + T[-1; 0]\n"), "{now}");
        assert!(now.contains("\n| D   | A   | B   | C "), "{now}");
        assert!(now.contains("\n| *   | 1   | 2   | = "), "{now}");
        assert_eq!(col(&doc, 0, 0), ["2", "6"]);
        assert_eq!(col(&doc, 0, 3), ["23", "3"]);
        assert_eq!(col(&doc, 0, 4), ["3", "7"]);
        assert!(doc.undo());
        assert_eq!(doc.text(), text);
    }

    #[test]
    fn rows_can_be_moved() {
        let text = "=sheet T\n\nName | N               | Sum\na    | 1               | *\nb    | 2               | *\nc    | = [N; *-1] + 10 | *\nd    | 4               | *\n\n\
                    Sum := N + ([N; *-1] // 0)\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert_eq!(col(&doc, 0, 2), ["1", "3", "14", "16"]);
        // One row down, with its formula; the running column follows.
        doc.move_rows(0, 0, 1, 2).unwrap();
        assert_eq!(col(&doc, 0, 0), ["b", "c", "a", "d"]);
        assert!(
            doc.text()
                .contains("| Name | N               | Sum |\n| ---- | --------------- | --- |\n| b    | 2               | *   |\n| c    | = [N; *-1] + 10 | *   |\n| a    | 1               | *   |\n| d    | 4               | *   |\n")
        );
        assert_eq!(col(&doc, 0, 1), ["2", "12", "1", "4"]);
        assert_eq!(col(&doc, 0, 2), ["2", "14", "13", "5"]);
        // Two at once, to the top; and one step to undo.
        doc.move_rows(0, 2, 2, 0).unwrap();
        assert_eq!(col(&doc, 0, 0), ["a", "d", "b", "c"]);
        assert!(doc.undo());
        assert_eq!(col(&doc, 0, 0), ["b", "c", "a", "d"]);
        // Not off the sheet.
        let before = doc.text().to_string();
        assert!(doc.move_rows(0, 3, 2, 0).is_err());
        assert!(doc.move_rows(0, 0, 2, 3).is_err());
        assert!(doc.move_rows(0, 1, 1, 1).is_ok());
        assert_eq!(doc.text(), before);
    }

    #[test]
    fn a_view_of_a_file_can_be_put_in() {
        let mut doc =
            Document::from_text("=sheet Sales\n\nMonth | Revenue\nJan   | 100\n\n=end sheet\n");
        doc.insert_view(usize::MAX, "Frame", "data/sales.parquet", |n| n.to_string())
            .unwrap();
        assert!(
            doc.text()
                .contains("=view Frame := dataframe['data/sales.parquet']\n"),
            "{}",
            doc.text()
        );
        assert!(
            doc.insert_view(0, "Frame", "x.csv", |n| n.to_string())
                .is_err()
        );
        assert!(doc.insert_view(0, "Other", "", |n| n.to_string()).is_err());
        assert!(
            doc.insert_view(0, "Other", "it's.csv", |n| n.to_string())
                .is_err()
        );
    }

    #[test]
    fn sheets_can_be_put_in_renamed_and_deleted() {
        let text = "const K = Sales.Revenue.sum()\n\n// The sales.\n=sheet Sales\n\nMonth | Revenue\nJan   | 100\nFeb   | 120\n\n=end sheet\n\n\
                    =sheet Summary\n\nLabel | Total                     | Twice\nAll   | = Sales[Revenue; 0] + K | *\n\nTwice := Sales.Revenue.sum() * 2\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        let names = |doc: &Document| -> Vec<String> {
            doc.snapshot()
                .sheets
                .iter()
                .map(|t| t.name.clone())
                .collect()
        };

        // Before a sheet, above its comment; after the last, at the end.
        doc.insert_sheet(0, "First", None).unwrap();
        doc.insert_sheet(2, "Middle", None).unwrap();
        doc.insert_sheet(4, "Last", None).unwrap();
        assert_eq!(names(&doc), ["First", "Sales", "Middle", "Summary", "Last"]);
        assert!(
            doc.text().contains("\n\n// The sales.\n=sheet Sales\n"),
            "{}",
            doc.text()
        );
        assert!(doc.insert_sheet(0, "Sales", None).is_err());
        assert!(doc.insert_sheet(0, "K", None).is_err());
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );

        // A new name is followed wherever the sheet is read.
        doc.rename_sheet(1, "Takings").unwrap();
        assert_eq!(names(&doc)[1], "Takings");
        assert!(
            doc.text().contains("const K = Takings.Revenue.sum()"),
            "{}",
            doc.text()
        );
        assert!(
            doc.text().contains("= Takings[Revenue; 0] + K"),
            "{}",
            doc.text()
        );
        assert!(
            doc.text().contains("Twice := Takings.Revenue.sum() * 2"),
            "{}",
            doc.text()
        );
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );
        assert_eq!(doc.snapshot().sheets[3].rows[0][1].display, "320");
        assert!(doc.rename_sheet(1, "Summary").is_err());
        assert!(doc.rename_sheet(1, "K").is_err());
        assert!(doc.rename_sheet(1, "bad name").is_err());
        assert!(doc.undo());
        assert_eq!(names(&doc)[1], "Sales");

        // Deleting takes the whole of it, and nothing of its neighbours.
        doc.delete_sheet(2).unwrap();
        doc.delete_sheet(3).unwrap();
        doc.delete_sheet(0).unwrap();
        assert_eq!(names(&doc), ["Sales", "Summary"]);
        assert_eq!(doc.text(), text);
        assert!(doc.delete_sheet(2).is_err());
        doc.delete_sheet(1).unwrap();
        doc.delete_sheet(0).unwrap();
        assert!(names(&doc).is_empty());
        assert_eq!(
            doc.text(),
            "const K = Sales.Revenue.sum()\n\n// The sales.\n"
        );
    }

    #[test]
    fn blank_document_is_valid() {
        let mut doc = Document::default();
        assert!(doc.snapshot().problems.is_empty());
        assert_eq!(doc.snapshot().sheets[0].rows.len(), 5);
        doc.set_cell(0, 0, 0, "1");
        doc.set_cell(0, 0, 1, "= A + 1");
        assert_eq!(doc.snapshot().sheets[0].rows[0][1].display, "2");
    }

    #[test]
    fn styles_are_set_from_the_grid() {
        let mut doc = Document::from_text(STYLED);
        let bold = CellStyle {
            bold: true,
            ..CellStyle::default()
        };
        let centre = CellStyle {
            align: omasheet_omx::style::Align::Center,
            level: 2,
            ..CellStyle::default()
        };
        assert!(doc.set_column_style(0, 1, centre));
        assert!(doc.set_row_style(0, 0, 1, bold));
        assert!(doc.set_row_style(0, 1, 1, CellStyle::default()));
        let t = doc.text();
        assert!(t.contains("| ## B "), "{t}");
        assert!(t.contains(":-:") || t.contains(":--:"), "{t}");
        assert!(t.contains("| **x** |"), "{t}");
        assert!(t.contains("| y "), "{t}");
    }

    const STYLED: &str = "=sheet T\n\n| **A** | _B_ |\n| :---- | --: |\n| x     | 1   |\n| **y** | 2   |\n\n=end sheet\n";

    #[test]
    fn a_width_is_the_length_of_the_rule() {
        let mut doc = Document::from_text(STYLED);
        // A rule as wide as the cells need says no width.
        assert_eq!(doc.snapshot().sheets[0].columns[0].style.width, 0);
        assert!(doc.set_columns_width(0, 0, 1, 12));
        assert!(doc.text().contains("| :----------- |"), "{}", doc.text());
        assert!(doc.text().contains("| x            |"), "{}", doc.text());
        assert_eq!(doc.snapshot().sheets[0].columns[0].style.width, 12);
        // A style set afterwards keeps it, and a width of 0 fits the cells again.
        assert!(doc.set_column_style(0, 0, CellStyle::default()));
        assert_eq!(doc.snapshot().sheets[0].columns[0].style.width, 12);
        assert!(doc.set_columns_width(0, 0, 1, 0));
        assert_eq!(doc.snapshot().sheets[0].columns[0].style.width, 0);
    }

    #[test]
    fn money_with_more_places_than_shown_is_given_in_full() {
        let doc = Document::from_text(
            "=sheet T\n\nG : [general]\nU : Currency[USD]\nF : Currency[USD; .2f]\n\n\
             | A   | G | U | F |\n| --- | - | - | - |\n| $10 | * | * | * |\n| $9  | * | * | * |\n\n\
             G := A / 3\nU := A / 3\nF := A / 3\n\n=end sheet\n",
        );
        let rows = &doc.snapshot().sheets[0].rows;
        // Under `general` and the currency's own places, a third is cut.
        for c in [1, 2] {
            assert!(rows[0][c].shortened, "{}", rows[0][c].display);
            assert_eq!(rows[0][c].exact.as_deref(), Some("3.333333333333333333USD"));
        }
        // Places the format gives are what it asks for.
        assert!(!rows[0][3].shortened);
        // A whole number of dollars has nothing more to say.
        assert!(!rows[1][2].shortened);
    }

    #[test]
    fn a_width_as_wide_as_the_cells_touches_its_pipes() {
        let mut doc = Document::from_text(
            "=sheet T\n\n| G          |\n| ---------- |\n| 9.8123(21) |\n\n=end sheet\n",
        );
        assert_eq!(doc.snapshot().sheets[0].columns[0].style.width, 0);
        assert!(doc.set_columns_width(0, 0, 1, 10));
        assert!(doc.text().contains("|------------|\n"), "{}", doc.text());
        assert!(doc.text().contains("| 9.8123(21) |"), "{}", doc.text());
        assert_eq!(doc.snapshot().sheets[0].columns[0].style.width, 10);
        // Read again from the text, it is still a width, and fitting clears it.
        let mut doc = Document::from_text(doc.text());
        assert_eq!(doc.snapshot().sheets[0].columns[0].style.width, 10);
        assert!(doc.set_columns_width(0, 0, 1, 0));
        assert!(doc.text().contains("| ---------- |"), "{}", doc.text());
        assert_eq!(doc.snapshot().sheets[0].columns[0].style.width, 0);
    }

    #[test]
    fn styles_survive_edits() {
        let mut doc = Document::from_text(STYLED);
        // The names and values are clean of their markers.
        assert_eq!(doc.snapshot().sheets[0].columns[0].name, "A");
        assert_eq!(doc.snapshot().sheets[0].rows[1][0].display, "y");
        // An edit keeps the row's and the column's markers and the rule.
        assert!(doc.set_cells(0, &[(1, 0, "z".into()), (1, 1, "5".into())]));
        assert!(doc.text().contains("| **z** | 5"), "{}", doc.text());
        assert!(doc.text().contains("| **A**"), "{}", doc.text());
        assert!(doc.text().contains("| :----"), "{}", doc.text());
        assert!(doc.text().contains("--: |"), "{}", doc.text());
        // A new row is plain, and a row removed takes its style with it.
        assert!(doc.insert_rows(0, 0, 1));
        assert!(doc.text().contains("| **z**"), "{}", doc.text());
    }

    #[test]
    fn headings_make_blocks_that_fold() {
        let mut doc = Document::from_text(
            "=sheet T\n\n| ## A | ## X | ### Y |\n| --- | --- | --- |\n| ## g | 1 | 2 |\n| a | 3 | 4 |\n| b | 5 | 6 |\n| ## h | 7 | 8 |\n\n=end sheet\n",
        );
        let t = &doc.snapshot().sheets[0];
        assert_eq!(t.row_outline.len(), 1);
        assert_eq!((t.row_outline[0].head, t.row_outline[0].end), (0, 3));
        // `## X` runs to the end of its level, and takes `### Y`.
        assert_eq!((t.col_outline[0].head, t.col_outline[0].end), (1, 3));
        assert_eq!(doc.unfolded_rows(0, &[0]), vec![0, 3]);
        assert_eq!(doc.unfolded_rows(0, &[]), vec![0, 1, 2, 3]);
        // Not a head, so nothing folds.
        assert_eq!(doc.unfolded_rows(0, &[1]), vec![0, 1, 2, 3]);
        assert!(doc.has_blocks(0));
        assert!(doc.sort_rows(0, 1, true).is_err());
    }

    #[test]
    fn block_totals_what_a_heading_row_heads() {
        let doc = Document::from_text(
            "=sheet T\n\n| P | N | Tot |\n| --- | --- | --- |\n| # a | | * |\n| ## b | | * |\n| x | 2 | * |\n| y | 3 | * |\n| ## c | | * |\n| z | 4 | * |\n\nTot := if [N; block].count() > 0 then [N; block].sum() else N\n\n=end sheet\n",
        );
        let shown: Vec<_> = doc.snapshot().sheets[0]
            .rows
            .iter()
            .map(|r| r[2].display.clone())
            .collect();
        assert_eq!(shown, ["9", "5", "2", "3", "4", "4"]);
    }

    #[test]
    fn summary_rows_close_blocks_and_stay_when_folded() {
        let doc = Document::from_text(
            "=sheet T\n\n| P | N |\n| --- | --- |\n| ## a | |\n| x | 2 |\n| y | 3 |\n| ^ sum | = [N; block].sum() |\n| ^ max | = [N; block].max() |\n| ## b | |\n| z | 4 |\n| ^ ## sum | = [N; block].sum() |\n\n=end sheet\n",
        );
        let shown: Vec<_> = doc.snapshot().sheets[0]
            .rows
            .iter()
            .map(|r| r[1].display.clone())
            .collect();
        assert_eq!(shown, ["", "2", "3", "5", "3", "", "4", "4"]);
        assert!(doc.has_blocks(0));
        // Closing a hides its summary rows too; its head shows them.
        assert_eq!(doc.unfolded_rows(0, &[0]), [0, 5, 6, 7]);
        assert_eq!(doc.unfolded_rows(0, &[0, 5]), [0, 5]);
    }

    #[test]
    fn a_rollup_is_a_sheet_of_blocks() {
        let doc = Document::from_text(
            "=sheet S\n\n| R | C | V |\n| --- | --- | --- |\n| a | x | 1 |\n| a | y | 2 |\n| b | z | 4 |\n\n=end sheet\n\n=sheet T := S |> rollup(R, C) |> agg(V.sum())\n",
        );
        let t = &doc.snapshot().sheets[1];
        let shown: Vec<_> = t
            .rows
            .iter()
            .map(|r| format!("{}/{}/{}", r[0].display, r[1].display, r[2].display))
            .collect();
        // The first column says each row's own name once, the keys beside
        // it are as they were.
        assert_eq!(t.tree, 2);
        assert_eq!(
            shown,
            [
                "a//",
                "x/x/1",
                "y/y/2",
                "a \u{3A3}//3",
                "b//",
                "z/z/4",
                "b \u{3A3}//4"
            ]
        );
        assert_eq!(
            t.row_styles
                .iter()
                .map(|s| (s.level, s.summary))
                .collect::<Vec<_>>(),
            [
                (1, false),
                (0, false),
                (0, false),
                (1, true),
                (1, false),
                (0, false),
                (1, true)
            ]
        );
        assert_eq!(t.row_outline.len(), 2);
        // Closed, the head shows what the summary does and the rest goes.
        assert_eq!(doc.unfolded_rows(1, &[0]), [0, 4, 5, 6]);
        // With the head taken away, its summary shows in its place.
        assert_eq!(doc.unfolded_rows_without(1, &[0], &[0]), [0, 3, 4, 5, 6]);
    }
}

#[cfg(test)]
mod declare_view_columns_tests {
    use super::*;

    #[test]
    fn a_view_typed_by_hand_gets_its_column_lines() {
        // The file is made by `demo_data/generate.sh` and is not in Git.
        let csv = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../demo_data/synthetic-10mb.csv"
        );
        if !std::path::Path::new(csv).exists() {
            eprintln!("{csv} is not there; demo_data/generate.sh makes it");
            return;
        }
        let mut doc = Document::from_text("=sheet S\n\n| A |\n| - |\n|   |\n\n=end sheet\n");
        doc.set_base(concat!(env!("CARGO_MANIFEST_DIR"), "/../demo_data"));
        doc.set_text("=view Syn := dataframe['synthetic-10mb.csv']\n\n=sheet Small := Syn |> filter(id < 20000) |> head(3)\n");
        assert!(
            doc.text().contains("\nid : Integer[general]\n"),
            "{}",
            doc.text()
        );
        assert!(
            doc.snapshot().problems.is_empty(),
            "{:?}",
            doc.snapshot().problems
        );
        // Once written they are not written again.
        assert!(!doc.declare_view_columns());
    }

    #[test]
    fn rows_repeated_with_xx_are_written_so() {
        let text = "=sheet T\n\n| A | B |\n| - | - |\n| 1 | * | xx 3\n| * | * | xx 2\n\nB := 1\n\n=end sheet\n";
        let mut doc = Document::from_text(text);
        assert_eq!(doc.snapshot().sheets[0].nrows, 5);
        // A cell changed in a repeated row splits it, the rest kept.
        assert!(doc.set_cell(0, 1, 0, "9"));
        let rows: Vec<&str> = doc
            .text()
            .lines()
            .filter(|l| l.starts_with("| ") && !l.contains('-'))
            .skip(1)
            .collect();
        assert_eq!(
            rows,
            [
                "| 1   | *   |",
                "| 9   | *   |",
                "| 1   | *   |",
                "| *   | *   | xx 2"
            ]
        );
        // A row of `*` added to a run of them makes it longer.
        let mut doc = Document::from_text(
            "=sheet T\n\n| A | B |\n| - | - |\n| * | * | xx 2\n\nA := 1\nB := 2\n\n=end sheet\n",
        );
        assert!(doc.insert_rows(0, 2, 1));
        assert!(
            doc.text().contains("| *   | *   | xx 3\n"),
            "{}",
            doc.text()
        );
        assert_eq!(doc.snapshot().sheets[0].nrows, 3);
        assert!(doc.delete_rows(0, 0, 2));
        assert!(doc.text().contains("| *   | *   |\n"), "{}", doc.text());
        assert!(!doc.text().contains("xx"), "{}", doc.text());
    }

    #[test]
    fn a_unit_named_in_words_is_written_as_its_symbol() {
        let words = super::unit_words;
        assert_eq!(words("Duration", "week"), "wk");
        assert_eq!(words("Duration", "weeks; .0f"), "wk; .0f");
        assert_eq!(words("Length", "kilometers"), "km");
        assert_eq!(words("Speed", "metre.second^-1"), "m.s^-1");
        assert_eq!(words("Level", "decibel"), "dB");
        assert_eq!(words("Length", "feet"), "ft");
        // A symbol, a word that names no unit, and another type's format.
        assert_eq!(words("Duration", "min"), "min");
        assert_eq!(words("Duration", "iso"), "iso");
        assert_eq!(words("String", "week"), "week");
    }

    #[test]
    fn declarations_are_written_with_no_blank_line_between() {
        let mut doc = super::Document::from_text(
            "=sheet T\n\n| A | B | C |\n| - | - | - |\n| 1 | 2 | 3 |\n\n=end sheet\n",
        );
        for col in [1, 0, 2] {
            doc.set_column_format(0, &[col], Some("general")).unwrap();
        }
        assert!(
            doc.text()
                .starts_with("=sheet T\n\nA : [general]\nB : [general]\nC : [general]\n\n|"),
            "{}",
            doc.text()
        );
    }

    #[test]
    fn a_column_may_take_the_name_of_a_built_in_constant() {
        let mut doc =
            super::Document::from_text("=sheet T\n\n| Gi |\n| -- |\n| 1  |\n\n=end sheet\n");
        doc.rename_column(0, 0, "G").unwrap();
        assert!(doc.text().contains("| G "), "{}", doc.text());
    }

    #[test]
    fn declaring_a_sheet_general_takes_a_columns_own_general_off() {
        let src = "=sheet S\n\nD : Date[%d %b %Y]\nN : Decimal[general]\nU : [general]\n\n| D | N | U |\n| - | - | - |\n| 2025-01-31 | 1.5 | 2 |\n\n=end sheet\n";
        let mut doc = Document::from_text(src);
        doc.set_sheet_general(0, true).unwrap();
        let text = doc.text().to_string();
        // A date has its format, and what the sheet says is not said twice.
        assert!(text.starts_with("=sheet S[general]\n"), "{text}");
        assert!(text.contains("D : Date[%d %b %Y]\nN : Decimal\n"), "{text}");
        assert!(!text.contains("U :"), "{text}");
        // Cleared, every column is shown as it is with no format.
        doc.set_sheet_general(0, false).unwrap();
        assert!(doc.text().starts_with("=sheet S\n"), "{}", doc.text());
    }

    #[test]
    fn a_sheet_declared_general_shows_its_unformatted_columns_so() {
        let src = "=sheet S[general]\n\nA : Decimal\nB : Decimal[.2f]\nL : Length[mm]\n\n| A | B | L |\n| - | - | - |\n| 0.33333333333 | 0.33333333333 | 5 |\n\n=end sheet\n";
        let doc = Document::from_text(src);
        let row = &doc.snapshot().sheets[0].rows[0];
        assert_eq!(row[0].display, "0.333·");
        assert_eq!(row[1].display, "0.33");
        assert!(doc.snapshot().sheets[0].columns[0].format.is_some());
    }
}
