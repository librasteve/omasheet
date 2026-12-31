// Copyright (c) 2026 Stephen Roe

//! Parser for the line-oriented `.omx` file format.
//!
//! ```omx
//! # a comment
//! zone Europe/London
//! const TaxRate = 20%
//! fn Margin(revenue, cost) = (revenue - cost) / revenue
//!
//! sheet Sales
//!
//! Revenue : Decimal
//!
//! Month | Revenue | Cost | Profit
//! Jan   | 10000   | 6000 | *
//!
//! Profit := Revenue - Cost
//! ```
//!
//! Cells are kept as raw text here; whether a cell is a literal or a formula
//! depends on the column type and is decided by the checker, as is whether a
//! column of the header row is a formula column, with `*` for its cells.

use crate::ast::Expr;
use crate::colfmt::{Format, closing};
use crate::diag::{Diagnostic, Span};
use crate::parser::parse_expr;
use crate::style::Style;
use crate::types::S;

#[derive(Debug, Default)]
pub struct FileAst {
    /// The time zone the file's date-times are in, if it names one.
    pub zone: Option<(String, Span)>,
    pub consts: Vec<ConstDecl>,
    pub funcs: Vec<FuncDecl>,
    pub sheets: Vec<SheetDecl>,
    pub plots: Vec<PlotDecl>,
    /// `=note[Target]` blocks, in file order.
    pub notes: Vec<NoteDecl>,
    /// `=prompt[Target]` blocks, in file order: what an LLM is asked to
    /// build there. Written as notes are.
    pub prompts: Vec<NoteDecl>,
    /// The `=report` block, if the file has one.
    pub report: Option<ReportDecl>,
}

/// `=report` to `=end report`: Markdown that is calculated against the file
/// and shown as its report.
#[derive(Debug)]
pub struct ReportDecl {
    /// The text between the two lines, less the blank ones over and under it.
    pub text: String,
    /// Those lines in the file, whole: from the start of the first line under
    /// `=report` to the start of the `=end report` line.
    pub body: std::ops::Range<usize>,
}

/// `=note[Target]` to `=end note`: text that belongs to a sheet, a column,
/// a row or a cell, or to nothing at all with a bare `=note`.
#[derive(Debug)]
pub struct NoteDecl {
    /// What is inside the brackets (`Sales`, `Sales.Revenue`,
    /// `Sales[Revenue; 3]`), empty for a bare `=note`.
    pub target: String,
    /// The text between the two lines, joined with newlines.
    pub text: String,
    /// From the `=note` line to the end of the `=end note` line.
    pub span: Span,
}

/// What a note is about, read from the brackets of `=note[...]`.
#[derive(Clone, Debug, PartialEq)]
pub enum NoteTarget {
    /// A bare `=note`.
    File,
    /// `Sales`: a sheet or a view.
    Sheet(String),
    /// `Sales.Revenue`
    Column(String, String),
    /// `Sales[;3]`, the rows counting from 0.
    Row(String, usize),
    /// `Sales[Revenue;3]`
    Cell(String, String, usize),
}

impl NoteTarget {
    /// Read the text between the brackets, or `None` if it is none of the
    /// four forms.
    pub fn parse(text: &str) -> Option<NoteTarget> {
        let text = text.trim();
        if text.is_empty() {
            return Some(NoteTarget::File);
        }
        let n = ident_len(text);
        if n == 0 {
            return None;
        }
        let (name, rest) = (&text[..n], text[n..].trim_start());
        if rest.is_empty() {
            return Some(NoteTarget::Sheet(name.to_string()));
        }
        if let Some(col) = rest.strip_prefix('.') {
            let col = col.trim();
            return (ident_len(col) == col.len() && !col.is_empty())
                .then(|| NoteTarget::Column(name.to_string(), col.to_string()));
        }
        let inner = rest.strip_prefix('[')?.strip_suffix(']')?;
        let (col, row) = inner.split_once(';')?;
        let (col, row) = (col.trim(), row.trim());
        let row: usize = row.parse().ok()?;
        if col.is_empty() {
            return Some(NoteTarget::Row(name.to_string(), row));
        }
        (ident_len(col) == col.len())
            .then(|| NoteTarget::Cell(name.to_string(), col.to_string(), row))
    }

    /// The target as it is written between the brackets.
    pub fn text(&self) -> String {
        match self {
            NoteTarget::File => String::new(),
            NoteTarget::Sheet(s) => s.clone(),
            NoteTarget::Column(s, c) => format!("{s}.{c}"),
            NoteTarget::Row(s, r) => format!("{s}[;{r}]"),
            NoteTarget::Cell(s, c, r) => format!("{s}[{c};{r}]"),
        }
    }

    /// The sheet it names, if it names one.
    pub fn sheet(&self) -> Option<&str> {
        match self {
            NoteTarget::File => None,
            NoteTarget::Sheet(s)
            | NoteTarget::Column(s, _)
            | NoteTarget::Row(s, _)
            | NoteTarget::Cell(s, _, _) => Some(s),
        }
    }
}

/// The opening line of a note or a prompt, `tag` being `=note` or `=prompt`:
/// its target (empty for a bare one) and the text after it on the same line,
/// which makes it a one-liner with no `=end` line; `None` if the line does
/// not open one.
fn tag_target<'a>(trimmed: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    let rest = trimmed.strip_prefix(tag)?;
    if let Some(after) = rest.strip_prefix('[') {
        // The brackets of a cell, `Sales[Revenue;3]`, are inside these.
        let mut depth = 1;
        let close = after.char_indices().find_map(|(i, c)| {
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            (depth == 0).then_some(i)
        })?;
        return Some((after[..close].trim(), after[close + 1..].trim()));
    }
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        return Some(("", rest.trim()));
    }
    None
}

/// A link inside the file, `[text](#Target)`, in Markdown.
#[derive(Debug, PartialEq, Eq)]
pub struct NoteLink {
    /// The whole link, from `[` to `)`.
    pub whole: std::ops::Range<usize>,
    /// The words of the link.
    pub label: std::ops::Range<usize>,
    /// What follows the `#`.
    pub target: std::ops::Range<usize>,
}

/// The internal links of `text`, in order. Code, in backticks or fenced,
/// holds none.
pub fn note_links(text: &str) -> Vec<NoteLink> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    // Where each `[` still open stands.
    let mut open = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'`' => {
                let ticks = bytes[i..].iter().take_while(|b| **b == b'`').count();
                let fence = &text[i..i + ticks];
                i += match text[i + ticks..].find(fence) {
                    Some(k) => ticks + k + ticks,
                    None => ticks,
                };
                continue;
            }
            b'[' => open.push(i),
            b']' => {
                if let Some(start) = open.pop()
                    && text[i + 1..].starts_with("(#")
                {
                    let from = i + 3;
                    let end = text[from..].find(|c: char| c == ')' || c.is_whitespace());
                    if let Some(k) = end
                        && bytes[from + k] == b')'
                    {
                        found.push(NoteLink {
                            whole: start..from + k + 1,
                            label: start + 1..i,
                            target: from..from + k,
                        });
                        i = from + k;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    found
}

/// `text` with each internal link as its words alone, for where there is
/// nothing to go to.
pub fn plain_links(text: &str) -> String {
    let mut out = text.to_string();
    for link in note_links(text).into_iter().rev() {
        out.replace_range(link.whole, &text[link.label]);
    }
    out
}

/// The controls a `plot` takes.
pub const PLOT_KEYS: &str = "type, data, x, y, y2, color, title, width, height, k, bins, levels, labels, ticks, units, origin, logx, logy, fit, map, shade, legend, points, palette";

/// The controls of a plot that are `true` or `false`.
pub const PLOT_FLAGS: [&str; 4] = ["logx", "logy", "legend", "points"];

/// The words of a plot's `map`, a pair for each choice: the coastlines or a
/// street map, in color or not, faint or not.
pub const PLOT_MAP: [[&str; 2]; 3] = [["outline", "detail"], ["color", "mono"], ["muted", "sharp"]];

/// The palettes of a plot, the first being the default.
pub const PLOT_PALETTES: [&str; 7] = [
    "classic", "vivid", "pastel", "earth", "cool", "warm", "mono",
];

/// What `fit` may be: a kind of curve fitted to the values, or `true` for
/// the first, or `false` for none.
pub const PLOT_FITS: &str = "none, polyline, straight, quadratic or bezier";

/// The curve `value` of `fit` names: `none` is the points joined by straight
/// segments, with no fit, and `false` says the same, as does leaving it out.
pub fn fit_kind(value: &str) -> Option<&'static str> {
    match value {
        "false" | "none" => Some("none"),
        "true" | "straight" => Some("straight"),
        "quadratic" => Some("quadratic"),
        "bezier" => Some("bezier"),
        "polyline" => Some("polyline"),
        _ => None,
    }
}

/// The controls that are for an axis or both: `x`, `y`, `both`, `true` (as
/// `both`) or `false`.
pub const PLOT_AXIS_FLAGS: [&str; 4] = ["labels", "ticks", "units", "origin"];

/// What `value` of an axis control says: for the x axis, and the y axis.
pub fn axis_flag(value: &str) -> Option<(bool, bool)> {
    match value {
        "x" => Some((true, false)),
        "y" => Some((false, true)),
        "both" | "true" => Some((true, true)),
        "false" => Some((false, false)),
        _ => None,
    }
}

/// The kinds of plot.
pub const PLOT_KINDS: &str = "line, bar, pie, candle, scatter, area, stacked, step, histogram, box, heatmap, waterfall, bubble, donut, hbar, hstacked, contour";

/// `plot <Name>` and its `key: value` lines, to the next blank line.
#[derive(Debug)]
pub struct PlotDecl {
    pub name: String,
    pub span: Span,
    pub controls: Vec<PlotControl>,
    /// Where its last line ends: the declaration is the lines from the one
    /// with its name to here.
    pub end: usize,
}

/// One `key: value` line of a plot.
#[derive(Debug)]
pub struct PlotControl {
    pub key: String,
    pub key_span: Span,
    /// The text after the colon, trimmed.
    pub value: String,
    pub value_span: Span,
    /// For `data`: its expression, `None` if it did not parse.
    pub expr: Option<Expr>,
}

#[derive(Debug)]
pub struct ConstDecl {
    pub name: String,
    pub span: Span,
    /// `None` if the expression did not parse.
    pub expr: Option<Expr>,
    /// The source text of the expression, parsed or not.
    pub expr_span: Span,
}

/// `fn <Name>(<parameters>) = <expr>`
#[derive(Debug)]
pub struct FuncDecl {
    pub name: String,
    pub span: Span,
    pub params: Vec<(String, Span)>,
    /// `None` if the expression did not parse.
    pub expr: Option<Expr>,
    pub expr_span: Span,
    /// The comment lines directly above the definition, joined.
    pub doc: String,
}

/// `view <Name> := dataframe["<path>"]`: where a sheet's rows come from,
/// when they are not in the file.
#[derive(Debug)]
pub struct SourceDecl {
    /// `None` if the expression did not parse.
    pub expr: Option<Expr>,
    /// The source text of the expression, parsed or not.
    pub expr_span: Span,
}

#[derive(Debug)]
pub struct SheetDecl {
    pub name: String,
    pub span: Span,
    /// `Some` for a `table`: its rows live outside the file.
    pub source: Option<SourceDecl>,
    /// `Some` for a sheet computed from an expression that gives a sheet,
    /// `sheet Top := Sales |> head(3)`: its rows are a view of another
    /// sheet's. Kept apart from `source` so that a table still means a
    /// table, whose rows are read from a file (D90).
    pub formula: Option<SourceDecl>,
    pub schema: Vec<SchemaLine>,
    /// The columns a `Name : [general]` line names: the format alone, with
    /// no type declared; each with where its name is.
    pub general: Vec<(String, Span)>,
    /// `sheet Sales[general]`: every column that takes `general` and has no
    /// format of its own is shown by it. Where the `[general]` is.
    pub all_general: Option<Span>,
    pub header: Vec<(String, Span)>,
    pub rows: Vec<Vec<CellSrc>>,
    /// The header line, the separator line if any, and each kept row's line
    /// (without line endings), for tools that rewrite a sheet in place.
    pub header_line: Span,
    pub separator_line: Option<Span>,
    /// Each column's style, in the header's order: the alignment its rule
    /// line says, and the markers of its header cell.
    pub col_styles: Vec<Style>,
    /// Each row's style, in the rows' order: the markers of its leftmost
    /// cell, which are not in the cell's text.
    pub row_styles: Vec<Style>,
    pub row_lines: Vec<Span>,
    pub computed: Vec<ComputedDecl>,
    /// The `=end sheet` (or `=end view`) line that closes it, where it has one.
    pub end_line: Option<Span>,
}

/// What stands between the names of a `from Lon, Lat, Alt` clause where it is
/// held in one string, which a column name cannot hold.
pub const MULTI: char = '\u{1f}';

#[derive(Debug)]
pub struct SchemaLine {
    pub name: String,
    pub span: Span,
    pub ty: S,
    /// The name the file holds this column under, when it is not the name
    /// used here: `Siblings : Int from 'Siblings/Spouses Aboard'`. Only a
    /// table's column is read from a file, so only a table's line has one.
    pub from: Option<String>,
    /// The quoted name, for a diagnostic about it; default without one.
    pub from_span: Span,
    /// How the column's values are shown: `Price : Decimal['.2f]`,
    /// `Due : Date[%d %b %Y]`.
    pub format: Option<Format>,
    /// The time zone a `Datetime` column declares: `Logged :
    /// Datetime("Europe/London")`. Its cells are the wall clock of that
    /// zone. The name is as written; whether there is such a zone is for
    /// the engine.
    pub zone: Option<(String, Span)>,
}

#[derive(Debug)]
pub struct ComputedDecl {
    pub name: String,
    pub span: Span,
    pub expr: Option<Expr>,
    pub expr_span: Span,
}

/// One cell: its text with surrounding whitespace removed, and where it is.
#[derive(Clone, Debug)]
pub struct CellSrc {
    pub text: String,
    pub span: Span,
}

struct Line<'a> {
    start: usize,
    text: &'a str,
}

pub fn ident_len(s: &str) -> usize {
    let b = s.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_alphabetic() || b[0] == b'_') {
        return 0;
    }
    b.iter()
        .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_')
        .count()
}

/// The text of a single-quoted string at the start of `s`, and the length
/// of the string as written: code, as `from 'Siblings/Spouses Aboard'` is
/// (D168). `\\'` and `\\\\` stand for what they quote, as in an expression.
/// `None` if `s` does not open with a quote or does not close.
fn quoted(s: &str) -> Option<(String, usize)> {
    let b = s.as_bytes();
    if b.first() != Some(&b'\'') {
        return None;
    }
    let mut out = String::new();
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'\'' => return Some((out, i + 1)),
            b'\\' if i + 1 < b.len() => {
                out.push(b[i + 1] as char);
                i += 2;
            }
            _ => {
                let c = s[i..].chars().next()?;
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    None
}

/// `keyword` followed by whitespace: the rest of the line, trimmed at the left.
fn after_keyword<'a>(s: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(keyword)?;
    rest.starts_with([' ', '\t']).then(|| rest.trim_start())
}

/// A header line written `=sheet Name`, `=sheet[Name]`, `=view Name := ...`
/// or `=plot Name`, as the same line written with the `=` and the brackets
/// round the name blanked, so that every offset in it stays where it was:
/// `sheet Name`. And which of the three it is.
fn new_header(line: &str) -> Option<(String, &'static str)> {
    let lead = line.len() - line.trim_start().len();
    let rest = &line[lead..];
    for kw in ["sheet", "view", "plot"] {
        let Some(after) = rest.strip_prefix('=').and_then(|r| r.strip_prefix(kw)) else {
            continue;
        };
        if !after.starts_with([' ', '\t', '[']) {
            continue;
        }
        let mut bytes = line.as_bytes().to_vec();
        bytes[lead] = b' ';
        if after.starts_with('[') {
            let open = lead + 1 + kw.len();
            if let Some(close) = line[open..].find(']').map(|k| open + k) {
                bytes[open] = b' ';
                bytes[close] = b' ';
            }
        }
        return Some((String::from_utf8(bytes).unwrap_or_default(), kw));
    }
    None
}

/// `=end sheet`, `=end view` or `=end plot`: which one.
fn end_header(trimmed: &str) -> Option<&'static str> {
    let rest = trimmed.strip_prefix("=end")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    ["sheet", "view", "plot"]
        .into_iter()
        .find(|kw| rest.trim() == *kw)
}

/// Whether a line is the start of something of the file's own: a header, a
/// constant, a function or a zone.
fn starts_item(trimmed: &str) -> bool {
    new_header(trimmed).is_some()
        || after_keyword(trimmed, "const").is_some()
        || after_keyword(trimmed, "fn").is_some()
        || after_keyword(trimmed, "zone").is_some()
}

/// Whether the lines from `from` on end with `=end <kw>` before anything
/// else of the file's own starts: a `=sheet Name := ...` that has lines
/// under it, and an end.
fn ends_with(lines: &[Line], from: usize, kw: &str) -> bool {
    for l in &lines[from.min(lines.len())..] {
        let t = l.text.trim();
        if let Some(found) = end_header(t) {
            return found == kw;
        }
        if starts_item(t) {
            return false;
        }
    }
    false
}

/// Net count of unclosed `(` and `[` outside strings and comments. Code
/// quotes with `'`; a `"` is counted too, so that a string written the old
/// way is reported where it is rather than taking the lines after it.
fn open_brackets(s: &str) -> i32 {
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        let in_string = quote.is_some();
        match c {
            '\\' if in_string => {
                chars.next();
            }
            '\'' | '"' if quote.is_none_or(|q| q == c) => {
                quote = if in_string { None } else { Some(c) };
            }
            '(' | '[' if !in_string => depth += 1,
            ')' | ']' if !in_string => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// Split a row at `|`, ignoring `|` inside strings and the `|>` operator.
pub fn split_cells(line: &str, start: usize, src: u32) -> Vec<CellSrc> {
    let b = line.as_bytes();
    let mut cells = Vec::new();
    let mut from = 0;
    // The quote a string was opened with: `"` in a cell, and `'` as well
    // in a formula cell, `= …`, which is code (D168). A bare cell is text,
    // and its apostrophes are its own.
    let mut quote: Option<u8> = None;
    let mut i = 0;
    let mut push = |from: usize, to: usize| {
        let raw = &line[from..to];
        let lead = raw.len() - raw.trim_start().len();
        let text = raw.trim();
        cells.push(CellSrc {
            text: text.to_string(),
            span: Span::new(src, start + from + lead, start + from + lead + text.len()),
        });
    };
    while i < b.len() {
        let in_string = quote.is_some();
        match b[i] {
            b'\\' if in_string => i += 1,
            q @ (b'"' | b'\'')
                if quote.is_none_or(|open| open == q)
                    && (q == b'"' || in_string || line[from..i].trim_start().starts_with('=')) =>
            {
                quote = if in_string { None } else { Some(q) };
            }
            // `|>` is the pipe, and `+|` in a formula a bitwise or (D140).
            b'|' if !in_string
                && b.get(i + 1) != Some(&b'>')
                && !(i > 0 && b[i - 1] == b'+' && line[from..i].trim_start().starts_with('=')) =>
            {
                push(from, i);
                from = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    push(from, b.len());
    cells
}

/// Split a parameter list at `,`.
fn split_params(inner: &str, start: usize, src: u32) -> Vec<CellSrc> {
    let mut out = Vec::new();
    let mut from = 0;
    for part in inner.split(',') {
        let lead = part.len() - part.trim_start().len();
        let text = part.trim();
        out.push(CellSrc {
            text: text.to_string(),
            span: Span::new(src, start + from + lead, start + from + lead + text.len()),
        });
        from += part.len() + 1;
    }
    out
}

/// A line of a sheet written with outer pipes, `| a | b |`, without its
/// first and last `|`: where what is left starts in the line, and it.
fn strip_outer(line: &str) -> (usize, &str) {
    let lead = line.len() - line.trim_start().len();
    let Some(inner) = line.trim().strip_prefix('|') else {
        return (0, line);
    };
    (lead + 1, inner.strip_suffix('|').unwrap_or(inner))
}

/// The most times `xx` repeats a row of a table.
pub const MAX_REPEAT: usize = 1_000_000;

/// A row written `| * | * | xx 12`: the row up to its last `|`, the count
/// as written, and where the count starts in the line. `None` for any
/// other line.
pub fn repeat_suffix(line: &str) -> Option<(&str, &str, usize)> {
    let end = line.trim_end();
    let pipe = end.rfind('|')?;
    let after = &end[pipe + 1..];
    let rest = after.trim_start().strip_prefix("xx")?;
    let count = rest.trim_start();
    if count.len() == rest.len()
        || count.is_empty()
        || !count.bytes().all(|b| b.is_ascii_digit() || b == b'_')
    {
        return None;
    }
    Some((&line[..=pipe], count, end.len() - count.len()))
}

fn is_separator(line: &str) -> bool {
    line.contains('-')
        && line
            .chars()
            .all(|c| matches!(c, '-' | '|' | ':' | ' ' | '\t'))
}

/// Whether `s` could be the name of a time zone, such as `Europe/London`,
/// `UTC` or `Etc/GMT+5`. Whether there is such a zone is for the engine.
pub fn is_zone_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_-+".contains(c))
}

/// The format `text` of a column of type `ty`, at `span`, or `None` with a
/// diagnostic where it does not read or the type does not take it.
fn read_format(text: &str, ty: S, span: Span, diags: &mut Vec<Diagnostic>) -> Option<Format> {
    if crate::colfmt::is_general(text) {
        return Some(Format::General);
    }
    let Some(takes) = Format::conversions_of(ty) else {
        diags.push(
            Diagnostic::new(span, format!("{ty} does not take a format")).with_help(
                "only Integer, Decimal, Float, Scientific, Quantity types, Boolean, Date, Clock, Time and Datetime take a format",
            ),
        );
        return None;
    };
    let f = match Format::parse(text, ty) {
        Ok(f) => f,
        Err(e) => {
            let start = span.start as usize + e.at;
            diags.push(
                // One with nothing to point at points at the `]`.
                Diagnostic::new(Span::new(span.src, start, start + e.len.max(1)), e.message)
                    .with_help(Format::help(ty)),
            );
            return None;
        }
    };
    if f.takes(ty) {
        return Some(f);
    }
    // A date format points at the conversion its type does not take.
    let span = match &f {
        Format::Date(d) => match d.refused(ty) {
            Some(c) => {
                let (at, len) = d.span_of(c);
                let start = span.start as usize + at;
                Span::new(span.src, start, start + len)
            }
            None => span,
        },
        Format::Number(_)
        | Format::Scientific(_)
        | Format::Quantity(_)
        | Format::Boolean(_)
        | Format::Text(_)
        | Format::Duration(_)
        | Format::Dms(_)
        | Format::Color(_)
        | Format::General => span,
    };
    diags.push(
        Diagnostic::new(span, format!("{ty} does not take the format `{f}`"))
            .with_help(format!("{ty} takes {takes}")),
    );
    None
}

pub fn parse_file(text: &str, src: u32, diags: &mut Vec<Diagnostic>) -> FileAst {
    let mut lines = Vec::new();
    let mut offset = 0;
    for raw in text.split_inclusive('\n') {
        lines.push(Line {
            start: offset,
            text: raw.trim_end_matches(['\n', '\r']),
        });
        offset += raw.len();
    }

    let mut ast = FileAst::default();
    let mut sheet: Option<SheetDecl> = None;
    // The `=sheet` or `=view` that has no `=end` yet, and where it is.
    let mut open: Option<(&'static str, Span)> = None;
    let mut in_body = false; // the header row has been read
    let mut after_header = false; // the next line may be a separator row
    let mut outer = false; // the sheet's lines start and end with `|`
    let mut i = 0;
    // The comment lines directly above the line being read.
    let mut doc: Vec<&str> = Vec::new();

    // An expression that starts at `from` on line `i`, plus continuation
    // lines: indented lines, and any lines while a bracket is still open.
    let expression = |i: &mut usize, from: usize, diags: &mut Vec<Diagnostic>| {
        let mut end = lines[*i].start + lines[*i].text.len();
        while *i + 1 < lines.len() {
            let next = &lines[*i + 1];
            let open = open_brackets(&text[from..end]) > 0;
            let indented = next.text.starts_with([' ', '\t']) && !next.text.trim().is_empty();
            if !(open || indented) {
                break;
            }
            *i += 1;
            end = next.start + next.text.len();
        }
        let lead = text[from..end].len() - text[from..end].trim_start().len();
        let span = Span::new(
            src,
            from + lead,
            from + text[from..end].trim_end().len().max(lead),
        );
        let expr = match parse_expr(&text[from..end], src, from) {
            Ok(e) => Some(e),
            Err(d) => {
                diags.push(d);
                None
            }
        };
        (expr, span)
    };

    while i < lines.len() {
        let line = &lines[i];
        let trimmed = line.text.trim();
        let lead = line.text.len() - line.text.trim_start().len();
        let at = line.start + lead;
        if let Some(comment) = trimmed.strip_prefix("//") {
            doc.push(comment.trim());
            i += 1;
            continue;
        }
        let above = std::mem::take(&mut doc);
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // =note[Target] ... =end note, and =prompt the same way
        let tagged = [("note", "=note"), ("prompt", "=prompt")]
            .into_iter()
            .find_map(|(kind, tag)| tag_target(trimmed, tag).map(|found| (kind, found)));
        if let Some((kind, (target, inline))) = tagged {
            let into = if kind == "note" {
                &mut ast.notes
            } else {
                &mut ast.prompts
            };
            if !inline.is_empty() {
                into.push(NoteDecl {
                    target: target.to_string(),
                    text: inline.to_string(),
                    span: Span::new(src, at, at + trimmed.len()),
                });
                i += 1;
                continue;
            }
            let end = format!("=end {kind}");
            let close = (i + 1..lines.len()).find(|&j| lines[j].text.trim() == end);
            let Some(close) = close else {
                diags.push(
                    Diagnostic::new(
                        Span::new(src, at, at + trimmed.len()),
                        format!("this {kind} is never closed"),
                    )
                    .with_help(format!("end it with a line `{end}`")),
                );
                i += 1;
                continue;
            };
            // A note inside a sheet, among its type and formula lines, does
            // not end it: a comment does not either.
            // A blank line is left over the text and under it, so that a
            // Markdown reader sees the markers as lines of their own.
            let body = &lines[i + 1..close];
            let first = body.iter().position(|l| !l.text.trim().is_empty());
            let last = body.iter().rposition(|l| !l.text.trim().is_empty());
            let text = match (first, last) {
                (Some(a), Some(b)) => body[a..=b]
                    .iter()
                    .map(|l| l.text.trim_end())
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            into.push(NoteDecl {
                target: target.to_string(),
                text,
                span: Span::new(
                    src,
                    at,
                    lines[close].start + lines[close].text.trim_end().len(),
                ),
            });
            i = close + 1;
            continue;
        }

        // =report ... =end report
        if let Some(rest) = trimmed
            .strip_prefix("=report")
            .filter(|r| r.is_empty() || r.starts_with([' ', '\t']))
        {
            let head = Span::new(src, at, at + trimmed.len());
            let close = (i + 1..lines.len()).find(|&j| lines[j].text.trim() == "=end report");
            let Some(close) = close else {
                diags.push(
                    Diagnostic::new(head, "this report is never closed")
                        .with_help("end it with a line `=end report`"),
                );
                i += 1;
                continue;
            };
            if !rest.trim().is_empty() {
                diags.push(
                    Diagnostic::new(head, "a report takes no name")
                        .with_help("write `=report` on a line of its own"),
                );
            } else if ast.report.is_some() {
                diags.push(
                    Diagnostic::new(head, "a file has one report")
                        .with_help("add this one's text to the first"),
                );
            } else {
                let body = &lines[i + 1..close];
                let first = body.iter().position(|l| !l.text.trim().is_empty());
                let last = body.iter().rposition(|l| !l.text.trim().is_empty());
                let text = match (first, last) {
                    (Some(a), Some(b)) => body[a..=b]
                        .iter()
                        .map(|l| l.text.trim_end())
                        .collect::<Vec<_>>()
                        .join("\n"),
                    _ => String::new(),
                };
                ast.report = Some(ReportDecl {
                    text,
                    body: lines[i + 1].start..lines[close].start,
                });
            }
            i = close + 1;
            continue;
        }

        // =end sheet, =end view: the line that closes what `=sheet` or `=view` opened.
        if let Some(kw) = end_header(trimmed) {
            let span = Span::new(src, at, at + trimmed.len());
            match (open.take(), sheet.take()) {
                (Some((k, _)), Some(mut t)) if k == kw => {
                    t.end_line = Some(span);
                    t.settle_widths();
                    ast.sheets.push(t);
                }
                (_, found) => {
                    ast.sheets.extend(found.map(|mut t| {
                        t.settle_widths();
                        t
                    }));
                    diags.push(
                        Diagnostic::new(span, format!("`=end {kw}` closes nothing")).with_help(
                            format!(
                                "it ends what `=sheet`, `=view` or `=plot` opened, as `=end {kw}`"
                            ),
                        ),
                    );
                }
            }
            in_body = false;
            after_header = false;
            i += 1;
            continue;
        }

        // =sheet, =view and =plot lines are read as `sheet`, `view` and `plot`
        // lines with the `=` and the brackets blanked. A bare keyword is not
        // one, and falls through to the "expected" error.
        let normal;
        let (trimmed, at, is_new) = match new_header(line.text) {
            Some((text, _)) => {
                normal = text;
                let lead = normal.len() - normal.trim_start().len();
                (normal.trim(), line.start + lead, true)
            }
            None => (trimmed, at, false),
        };
        // A header with no end on a line of its own before the next one.
        let unclosed = |open: &mut Option<(&'static str, Span)>, diags: &mut Vec<Diagnostic>| {
            if let Some((kw, span)) = open.take() {
                diags.push(
                    Diagnostic::new(span, format!("this {kw} is never closed"))
                        .with_help(format!("end it with a line `=end {kw}`")),
                );
            }
        };

        // sheet <Name> := <expr>: its rows are a view of another sheet's.
        if let Some(rest) = after_keyword(trimmed, "sheet").filter(|_| is_new) {
            let n = ident_len(rest);
            let tail = rest[n..].trim_start();
            if n > 0 && tail.starts_with(":=") {
                unclosed(&mut open, diags);
                ast.sheets.extend(sheet.take().map(|mut t| {
                    t.settle_widths();
                    t
                }));
                let name_at = at + (trimmed.len() - rest.len());
                let expr_at = at + (trimmed.len() - tail.len()) + 2;
                let (expr, expr_span) = expression(&mut i, expr_at, diags);
                sheet = Some(SheetDecl {
                    name: rest[..n].to_string(),
                    span: Span::new(src, name_at, name_at + n),
                    source: None,
                    formula: Some(SourceDecl { expr, expr_span }),
                    schema: Vec::new(),
                    general: Vec::new(),
                    all_general: None,
                    header: Vec::new(),
                    header_line: Span::default(),
                    separator_line: None,
                    col_styles: Vec::new(),
                    row_styles: Vec::new(),
                    row_lines: Vec::new(),
                    rows: Vec::new(),
                    computed: Vec::new(),
                    end_line: None,
                });
                // A line alone, or a head with lines under it and an `=end`.
                if ends_with(&lines, i + 1, "sheet") {
                    let span = sheet.as_ref().map(|t| t.span).unwrap_or_default();
                    open = Some(("sheet", span));
                } else {
                    ast.sheets.extend(sheet.take().map(|mut t| {
                        t.settle_widths();
                        t
                    }));
                }
                in_body = false;
                after_header = false;
                i += 1;
                continue;
            }
        }

        // sheet <Name>, or sheet <Name>[general]
        if let Some(rest) = after_keyword(trimmed, "sheet").filter(|_| is_new) {
            let n = ident_len(rest);
            let all = rest[n..]
                .trim()
                .strip_prefix('[')
                .and_then(|b| b.strip_suffix(']'))
                .filter(|b| crate::colfmt::is_general(b));
            if n > 0 && (rest[n..].trim().is_empty() || all.is_some()) {
                unclosed(&mut open, diags);
                ast.sheets.extend(sheet.take().map(|mut t| {
                    t.settle_widths();
                    t
                }));
                let name_at = at + (trimmed.len() - rest.len());
                sheet = Some(SheetDecl {
                    name: rest[..n].to_string(),
                    span: Span::new(src, name_at, name_at + n),
                    source: None,
                    formula: None,
                    schema: Vec::new(),
                    general: Vec::new(),
                    all_general: all.map(|_| {
                        let open = name_at + n + (rest[n..].len() - rest[n..].trim_start().len());
                        Span::new(src, open, open + rest[n..].trim().len())
                    }),
                    header: Vec::new(),
                    header_line: Span::default(),
                    separator_line: None,
                    col_styles: Vec::new(),
                    row_styles: Vec::new(),
                    row_lines: Vec::new(),
                    rows: Vec::new(),
                    computed: Vec::new(),
                    end_line: None,
                });
                open = sheet.as_ref().map(|t| ("sheet", t.span));
                in_body = false;
                after_header = false;
                i += 1;
                continue;
            }
        }

        // view <Name> := <expr>
        if let Some(rest) = after_keyword(trimmed, "view").filter(|_| is_new) {
            let n = ident_len(rest);
            let tail = rest[n..].trim_start();
            if n > 0 && tail.starts_with(":=") {
                unclosed(&mut open, diags);
                ast.sheets.extend(sheet.take().map(|mut t| {
                    t.settle_widths();
                    t
                }));
                let name_at = at + (trimmed.len() - rest.len());
                let expr_at = at + (trimmed.len() - tail.len()) + 2;
                let (expr, expr_span) = expression(&mut i, expr_at, diags);
                sheet = Some(SheetDecl {
                    name: rest[..n].to_string(),
                    span: Span::new(src, name_at, name_at + n),
                    source: Some(SourceDecl { expr, expr_span }),
                    formula: None,
                    schema: Vec::new(),
                    general: Vec::new(),
                    all_general: None,
                    header: Vec::new(),
                    header_line: Span::default(),
                    separator_line: None,
                    col_styles: Vec::new(),
                    row_styles: Vec::new(),
                    row_lines: Vec::new(),
                    rows: Vec::new(),
                    computed: Vec::new(),
                    end_line: None,
                });
                // A line alone, or a head with lines under it and an `=end`.
                if ends_with(&lines, i + 1, "view") {
                    let span = sheet.as_ref().map(|t| t.span).unwrap_or_default();
                    open = Some(("view", span));
                } else {
                    ast.sheets.extend(sheet.take().map(|mut t| {
                        t.settle_widths();
                        t
                    }));
                }
                in_body = false;
                after_header = false;
                i += 1;
                continue;
            }
        }

        // zone <Area/City>, before the first sheet
        if let Some(rest) = after_keyword(trimmed, "zone").filter(|_| sheet.is_none())
            && ast.sheets.is_empty()
            && is_zone_name(rest.trim())
        {
            let name = rest.trim();
            let name_at = at + (trimmed.len() - rest.len());
            let span = Span::new(src, name_at, name_at + name.len());
            if ast.zone.is_some() {
                diags.push(Diagnostic::new(span, "the file already has a `zone`"));
            } else {
                ast.zone = Some((name.to_string(), span));
            }
            i += 1;
            continue;
        }

        // consts [<format>], before the first sheet: how the constants'
        // values are shown. The engine reads it from the text.
        if sheet.is_none()
            && ast.sheets.is_empty()
            && after_keyword(trimmed, "consts")
                .is_some_and(|rest| rest.starts_with('[') && rest.ends_with(']'))
        {
            i += 1;
            continue;
        }

        // plot <Name>, and its `key: value` lines to the next blank line. The
        // lines are taken here: left to a sheet, `x: Month` would read as
        // the type of a column `x`.
        if let Some(rest) = after_keyword(trimmed, "plot").filter(|_| is_new) {
            let n = ident_len(rest);
            if n > 0 && rest[n..].trim().is_empty() {
                unclosed(&mut open, diags);
                ast.sheets.extend(sheet.take().map(|mut t| {
                    t.settle_widths();
                    t
                }));
                in_body = false;
                after_header = false;
                let name_at = at + (trimmed.len() - rest.len());
                let mut plot = PlotDecl {
                    name: rest[..n].to_string(),
                    span: Span::new(src, name_at, name_at + n),
                    controls: Vec::new(),
                    end: 0,
                };
                let mut closed = false;
                while i + 1 < lines.len() && !starts_item(lines[i + 1].text.trim()) {
                    i += 1;
                    let line = &lines[i];
                    let body = line.text.trim();
                    if end_header(body) == Some("plot") {
                        closed = true;
                        break;
                    }
                    if body.starts_with("//") || body.is_empty() {
                        continue;
                    }
                    let lead = line.text.len() - line.text.trim_start().len();
                    let from = line.start + lead;
                    let Some((key, after)) = body.split_once(':') else {
                        diags.push(
                            Diagnostic::new(
                                Span::new(src, from, from + body.len()),
                                format!("expected `key: value`, found `{body}`"),
                            )
                            .with_help(format!("the controls of a plot are {PLOT_KEYS}")),
                        );
                        continue;
                    };
                    let value = after.trim();
                    let value_at = from + key.len() + 1 + (after.len() - after.trim_start().len());
                    let key = key.trim_end();
                    let expr = if key == "data" && !value.is_empty() {
                        match parse_expr(value, src, value_at) {
                            Ok(e) => Some(e),
                            Err(d) => {
                                diags.push(d);
                                None
                            }
                        }
                    } else {
                        None
                    };
                    plot.controls.push(PlotControl {
                        key: key.to_string(),
                        key_span: Span::new(src, from, from + key.len()),
                        value: value.to_string(),
                        value_span: Span::new(src, value_at, value_at + value.len()),
                        expr,
                    });
                }
                if !closed {
                    diags.push(
                        Diagnostic::new(plot.span, "this plot is never closed")
                            .with_help("end it with a line `=end plot`"),
                    );
                }
                plot.end = lines[i].start + lines[i].text.trim_end().len();
                ast.plots.push(plot);
                i += 1;
                continue;
            }
        }

        // const <Name> = <expr>
        if let Some(rest) = after_keyword(trimmed, "const") {
            let n = ident_len(rest);
            let tail = rest[n..].trim_start();
            if n > 0 && tail.starts_with('=') && !tail.starts_with("==") {
                ast.sheets.extend(sheet.take().map(|mut t| {
                    t.settle_widths();
                    t
                }));
                let name_at = at + (trimmed.len() - rest.len());
                let expr_at = at + (trimmed.len() - tail.len()) + 1;
                let (expr, expr_span) = expression(&mut i, expr_at, diags);
                ast.consts.push(ConstDecl {
                    name: rest[..n].to_string(),
                    span: Span::new(src, name_at, name_at + n),
                    expr,
                    expr_span,
                });
                i += 1;
                continue;
            }
        }

        // fn <Name>(<parameters>) = <expr>
        if let Some(rest) = after_keyword(trimmed, "fn") {
            let n = ident_len(rest);
            if n > 0 && rest[n..].trim_start().starts_with('(') {
                let name_at = at + (trimmed.len() - rest.len());
                let open = name_at + n + rest[n..].find('(').unwrap_or(0);
                let close = rest[n..].find(')').map(|k| name_at + n + k);
                let tail = close.map_or("", |k| {
                    text[k + 1..line.start + line.text.len()].trim_start()
                });
                let mut params = Vec::new();
                let mut ok = tail.starts_with('=') && !tail.starts_with("==");
                if let Some(close) = close.filter(|_| ok) {
                    let inner = &text[open + 1..close];
                    if !inner.trim().is_empty() {
                        for cell in split_params(inner, open + 1, src) {
                            ok &= ident_len(&cell.text) == cell.text.len() && !cell.text.is_empty();
                            params.push((cell.text, cell.span));
                        }
                    }
                }
                if !ok {
                    diags.push(
                        Diagnostic::new(
                            Span::new(src, at, at + trimmed.len()),
                            "expected `fn <Name>(<parameters>) = <expression>`",
                        )
                        .with_help(
                            "for example `fn Margin(revenue, cost) = (revenue - cost) / revenue`",
                        ),
                    );
                    i += 1;
                    continue;
                }
                ast.sheets.extend(sheet.take().map(|mut t| {
                    t.settle_widths();
                    t
                }));
                let expr_at = line.start + line.text.len() - tail.len() + 1;
                let (expr, expr_span) = expression(&mut i, expr_at, diags);
                ast.funcs.push(FuncDecl {
                    name: rest[..n].to_string(),
                    span: Span::new(src, name_at, name_at + n),
                    params,
                    expr,
                    expr_span,
                    doc: above.join(" "),
                });
                i += 1;
                continue;
            }
        }

        let Some(t) = sheet.as_mut() else {
            diags.push(
                Diagnostic::new(
                    Span::new(src, at, at + trimmed.len()),
                    "expected `=sheet <Name>`, `=view <Name> := dataframe['<path>']`, \
                     `=plot <Name>`, `=report`, `const <Name> = <expression>`, \
                     `fn <Name>(<parameters>) = <expression>` or `zone <Area/City>`",
                )
                .with_help("rows of data belong between a `=sheet` line and its `=end sheet`"),
            );
            i += 1;
            continue;
        };

        let n = ident_len(trimmed);
        let tail = trimmed[n..].trim_start();

        // <Column> := <expr>
        if n > 0 && tail.starts_with(":=") {
            let expr_at = at + (trimmed.len() - tail.len()) + 2;
            let (expr, expr_span) = expression(&mut i, expr_at, diags);
            t.computed.push(ComputedDecl {
                name: trimmed[..n].to_string(),
                span: Span::new(src, at, at + n),
                expr,
                expr_span,
            });
            after_header = false;
            i += 1;
            continue;
        }

        // <Column> : <Type>, before the header row only
        if !in_body && n > 0 && tail.starts_with(':') && !trimmed.contains('|') {
            let body = tail[1..].trim();
            let ty_at = at
                + (trimmed.len() - tail.len())
                + 1
                + (tail[1..].len() - tail[1..].trim_start().len());
            // `Int from 'Siblings/Spouses Aboard'`: the type, and the name
            // the file holds the column under. A name Polars allows and
            // omasheet does not is reached this way and no other.
            let k = ident_len(body);
            // `Decimal['.2f]`: the type, and how its values are shown. The
            // format is read once the type says which kind it is.
            let mut format_text = None;
            let mut after_ty = &body[k..];
            // `Datetime("Europe/London")`: the zone its cells are the wall
            // clock of, before any format.
            let mut zone = None;
            if k > 0 && after_ty.starts_with('(') {
                let open = ty_at + k + 1;
                let inner = &after_ty[1..];
                match inner.find(')') {
                    Some(close) => {
                        let text = inner[..close].trim();
                        {
                            let name = text
                                .strip_prefix('"')
                                .and_then(|t| t.strip_suffix('"'))
                                .or_else(|| {
                                    text.strip_prefix('\'').and_then(|t| t.strip_suffix('\''))
                                });
                            match name {
                                Some(name) if is_zone_name(name) => {
                                    zone = Some((
                                        name.to_string(),
                                        Span::new(src, open, open + close),
                                    ));
                                }
                                _ => diags.push(
                                    Diagnostic::new(
                                        Span::new(src, open, open + close),
                                        "a zone is the name of a time zone in quotes".to_string(),
                                    )
                                    .with_help("as `Datetime(\"Europe/London\")`"),
                                ),
                            }
                            after_ty = &after_ty[close + 2..];
                        }
                    }
                    None => {
                        diags.push(Diagnostic::new(
                            Span::new(src, open - 1, ty_at + body.len()),
                            "a zone is closed with `)`".to_string(),
                        ));
                        after_ty = "";
                    }
                }
            }
            if body
                .trim()
                .strip_prefix('[')
                .and_then(|b| b.strip_suffix(']'))
                .is_some_and(crate::colfmt::is_general)
            {
                t.general
                    .push((trimmed[..n].to_string(), Span::new(src, at, at + n)));
                i += 1;
                continue;
            }
            if k > 0 && after_ty.starts_with('[') {
                let open = ty_at + k + 1;
                match closing(&after_ty[1..]) {
                    Some(close) => {
                        let inner = &after_ty[1..close + 1];
                        format_text = Some((inner, open));
                        after_ty = &after_ty[close + 2..];
                    }
                    None => {
                        diags.push(Diagnostic::new(
                            Span::new(src, open - 1, ty_at + body.len()),
                            "a format is closed with `]`".to_string(),
                        ));
                        after_ty = "";
                    }
                }
            }
            let (ty_text, after) = match after_keyword(after_ty.trim_start(), "from") {
                Some(rest) if k > 0 => (&body[..k], Some(rest)),
                _ if body.len() - after_ty.len() > k => {
                    if !after_ty.trim().is_empty() {
                        let at = ty_at + body.len() - after_ty.len();
                        diags.push(Diagnostic::new(
                            Span::new(src, at, at + after_ty.trim_end().len()),
                            "a format is the last thing on its line, or before `from`".to_string(),
                        ));
                    }
                    (&body[..k], None)
                }
                _ => (body, None),
            };
            let mut from = None;
            let mut from_span = Span::default();
            if let Some(rest) = after {
                let rest_at = ty_at + (body.len() - rest.len());
                // A point is made of the columns of the file, named in the
                // order of its cell text: `from Lon, Lat, Alt`.
                let parts: Vec<&str> = rest.trim().split(',').map(str::trim).collect();
                let names = parts.len() >= 2
                    && parts.iter().all(|p| {
                        !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '_')
                    });
                match quoted(rest) {
                    Some((name, used)) if rest[used..].trim().is_empty() => {
                        from_span = Span::new(src, rest_at, rest_at + used);
                        from = Some(name);
                    }
                    _ if names => {
                        from_span = Span::new(src, rest_at, rest_at + rest.trim_end().len());
                        from = Some(parts.join(&MULTI.to_string()));
                    }
                    _ => diags.push(
                        Diagnostic::new(
                            Span::new(src, rest_at, rest_at + rest.trim_end().len()),
                            "a `from` names the column in the file".to_string(),
                        )
                        .with_help("the name is in quotes, as `from 'Siblings/Spouses Aboard'`"),
                    ),
                }
            }
            match S::from_name(ty_text) {
                Some(ty) => {
                    let format = format_text.and_then(|(text, open)| {
                        read_format(text, ty, Span::new(src, open, open + text.len()), diags)
                    });
                    t.schema.push(SchemaLine {
                        name: trimmed[..n].to_string(),
                        span: Span::new(src, at, at + n),
                        ty,
                        from,
                        from_span,
                        format,
                        zone,
                    })
                }
                None => diags.push(
                    Diagnostic::new(
                        Span::new(src, ty_at, ty_at + ty_text.len()),
                        format!("unknown type `{ty_text}`"),
                    )
                    .with_help(
                        "the types are Int, Decimal, Fraction, Percent, Float, Scientific, Complex, String, Date, Clock, Datetime, Duration, Time, Boolean and Color, and Quantity or a kind of quantity such as Length, Mass or Force",
                    ),
                ),
            }
            i += 1;
            continue;
        }

        // The cells of a line of the sheet, inside its outer pipes if it
        // is written with them. A header row cannot start with an empty
        // cell, so a `|` at the start of it says so for the whole sheet.
        if !in_body {
            outer = trimmed.starts_with('|');
        }
        let (inside, cells_text) = if outer {
            strip_outer(line.text)
        } else {
            (0, line.text)
        };

        if !in_body {
            // The header row.
            for cell in split_cells(cells_text, line.start + inside, src) {
                let (style, name) = Style::strip(&cell.text);
                if ident_len(name) == name.len() && !name.is_empty() {
                    // The span is the name's alone, so that renaming a
                    // column keeps its markers.
                    let at = cell.span.start as usize
                        + (name.as_ptr() as usize - cell.text.as_ptr() as usize);
                    let span = Span::new(src, at, at + name.len());
                    t.col_styles.push(style);
                    t.header.push((name.to_string(), span));
                } else {
                    diags.push(
                        Diagnostic::new(
                            cell.span,
                            format!("`{}` is not a valid column name", cell.text),
                        )
                        .with_help("column names use letters, digits and `_`"),
                    );
                    t.col_styles.push(Style::default());
                    t.header.push((format!("_{}", t.header.len()), cell.span));
                }
            }
            t.header_line = Span::new(src, line.start, line.start + line.text.len());
            in_body = true;
            after_header = true;
            i += 1;
            continue;
        }

        if after_header && is_separator(trimmed) {
            t.separator_line = Some(Span::new(src, line.start, line.start + line.text.len()));
            let rule = split_cells(cells_text, line.start + inside, src);
            let raw: Vec<&str> = cells_text.split('|').collect();
            for (k, (style, cell)) in t.col_styles.iter_mut().zip(&rule).enumerate() {
                style.align = Style::align_of_rule(&cell.text);
                // A `---` longer than four says a width, in a table with
                // outer pipes; `settle_widths` drops one that only pads.
                // One that touches its pipes, `|------|`, fills the spaces
                // beside it as well, so it says two less, and is a width
                // even where it is as wide as the cells.
                let dashes = cell.text.trim().chars().count();
                let tight = raw.get(k).is_some_and(|r| !r.is_empty() && r.trim() == *r);
                if outer && tight && dashes >= 6 {
                    style.width = (dashes - 2).min(u16::MAX as usize) as u16;
                    style.pinned = true;
                } else if outer && dashes >= 4 {
                    style.width = dashes.min(u16::MAX as usize) as u16;
                }
            }
            after_header = false;
            i += 1;
            continue;
        }
        after_header = false;

        // `| * | * | xx 12`: the row, twelve times over.
        let mut times = 1;
        let (inside, cells_text) = match repeat_suffix(line.text).filter(|_| outer) {
            Some((body, count, count_at)) => {
                let count_span = Span::new(
                    src,
                    line.start + count_at,
                    line.start + count_at + count.len(),
                );
                match count.replace('_', "").parse::<usize>() {
                    Ok(n) if (1..=MAX_REPEAT).contains(&n) => times = n,
                    _ => diags.push(
                        Diagnostic::new(
                            count_span,
                            format!(
                                "a row is repeated from 1 to {MAX_REPEAT} times, not `{count}`"
                            ),
                        )
                        .with_help("write the count after the row: `| * | * | xx 12`"),
                    ),
                }
                strip_outer(body)
            }
            None => (inside, cells_text),
        };

        let cells = split_cells(cells_text, line.start + inside, src);
        if cells.len() != t.header.len() {
            diags.push(Diagnostic::new(
                Span::new(src, at, at + trimmed.len()),
                format!(
                    "this row has {} cell{} but sheet `{}` has {} column{}",
                    cells.len(),
                    if cells.len() == 1 { "" } else { "s" },
                    t.name,
                    t.header.len(),
                    if t.header.len() == 1 { "" } else { "s" },
                ),
            ));
        } else {
            let mut cells = cells;
            let mut style = Style::default();
            if let Some(first) = cells.first_mut() {
                let (st, text) = Style::strip(&first.text);
                style = st;
                if !st.is_plain() {
                    let at = first.span.start as usize
                        + (text.as_ptr() as usize - first.text.as_ptr() as usize);
                    first.span = Span::new(src, at, at + text.len());
                    first.text = text.to_string();
                }
            }
            // A formula cell is one cell's own; written once for many rows,
            // it would be the same formula in each.
            if times > 1
                && let Some(cell) = cells.iter().find(|c| c.text.starts_with('='))
            {
                diags.push(
                    Diagnostic::new(
                        cell.span,
                        "a row repeated with `xx` cannot hold a formula cell",
                    )
                    .with_help("make it a computed column, `Name := …`, with `*` in its cells"),
                );
            }
            for _ in 1..times {
                t.row_styles.push(style);
                t.rows.push(cells.clone());
                t.row_lines
                    .push(Span::new(src, line.start, line.start + line.text.len()));
            }
            t.row_styles.push(style);
            t.rows.push(cells);
            t.row_lines
                .push(Span::new(src, line.start, line.start + line.text.len()));
        }
        i += 1;
    }
    if let Some((kw, span)) = open.take() {
        diags.push(
            Diagnostic::new(span, format!("this {kw} is never closed"))
                .with_help(format!("end it with a line `=end {kw}`")),
        );
    }
    ast.sheets.extend(sheet.take().map(|mut t| {
        t.settle_widths();
        t
    }));
    ast
}

impl SheetDecl {
    /// A column whose rule line is as wide as its cells needs is aligned,
    /// not set to a width: its `width` is 0, so that it fits its cells.
    fn settle_widths(&mut self) {
        for k in 0..self.header.len() {
            let Some(style) = self.col_styles.get(k).copied() else {
                continue;
            };
            if style.width == 0 || style.pinned {
                continue;
            }
            let mut natural = style.wrap(&self.header[k].0).chars().count().max(3);
            for (i, row) in self.rows.iter().enumerate() {
                let Some(cell) = row.get(k) else { continue };
                let text = &cell.text;
                let rs = self.row_styles.get(i).copied().unwrap_or_default();
                let n = if k == 0
                    && !rs.is_plain()
                    && !text.is_empty()
                    && text != "*"
                    && !text.starts_with('=')
                {
                    rs.wrap(text).chars().count()
                } else {
                    text.chars().count()
                };
                natural = natural.max(n);
            }
            if style.width as usize == natural {
                self.col_styles[k].width = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_cells_around_strings_and_pipes() {
        let cells = split_cells("a | \"x | y\" | = T |> sum() ", 0, 0);
        let texts: Vec<_> = cells.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["a", "\"x | y\"", "= T |> sum()"]);
        assert_eq!(cells[1].span.start, 4);
        // A formula's string is in single quotes; a bare cell's apostrophe
        // is only a character (D168).
        let cells = split_cells("don't | = A // 'x | y' | it's", 0, 0);
        let texts: Vec<_> = cells.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["don't", "= A // 'x | y'", "it's"]);
        // A bitwise or stays in a formula, and divides any other cell.
        let cells = split_cells("a | = 0x10 +| 0x01 | A+|B", 0, 0);
        let texts: Vec<_> = cells.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["a", "= 0x10 +| 0x01", "A+", "B"]);
    }

    #[test]
    fn parses_a_sheet() {
        let mut diags = Vec::new();
        let src = "const Rate = 20%\n\n=sheet Sales\n\nRevenue : Decimal\n\nMonth | Revenue | Tax\n------|---------|----\nJan | 100 | *\nFeb | 120 | *\n\nTax := Revenue * Rate\n\n=end sheet\n";
        let ast = parse_file(src, 0, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(ast.consts.len(), 1);
        let t = &ast.sheets[0];
        assert_eq!((t.header.len(), t.rows.len(), t.computed.len()), (3, 2, 1));
        assert_eq!(t.schema[0].ty, S::Decimal);
    }

    #[test]
    fn parses_a_sheet_between_outer_pipes() {
        let mut diags = Vec::new();
        let src = "=sheet T\n\n| A | B |\n| --- | --- |\n| 1 | \"x | y\" |\n| 2 |  |\n\n=end sheet\n\n=sheet One\n\n| Name |\n| Ana |\n|  |\n\n=end sheet\n";
        let ast = parse_file(src, 0, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        let texts = |t: &SheetDecl| -> Vec<Vec<String>> {
            t.rows
                .iter()
                .map(|r| r.iter().map(|c| c.text.clone()).collect())
                .collect()
        };
        let t = &ast.sheets[0];
        assert_eq!(t.header[1].0, "B");
        assert_eq!(texts(t), [["1", "\"x | y\""], ["2", ""]]);
        assert!(t.separator_line.is_some());
        // Spans still point into the file.
        let span = t.rows[0][1].span;
        assert_eq!(&src[span.start as usize..span.end as usize], "\"x | y\"");
        assert_eq!(texts(&ast.sheets[1]), [["Ana"], [""]]);
        // Without outer pipes, a `|` at the start of a row is an empty cell.
        let ast = parse_file("=sheet T\n\nA | B\n| 2\n\n=end sheet\n", 0, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(texts(&ast.sheets[0]), [["", "2"]]);
    }

    #[test]
    fn parses_a_number_format() {
        let mut diags = Vec::new();
        let src = "=view T := dataframe['x.parquet']\n\nPrice : Decimal['.2f]\nCount : Integer[#x] from 'Count of'\nAge : Float\n\n=end view\n";
        let ast = parse_file(src, 0, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        let schema = &ast.sheets[0].schema;
        assert_eq!(schema[0].ty, S::Decimal);
        assert_eq!(
            schema[0].format.as_ref().map(|f| f.to_string()).as_deref(),
            Some("'.2f")
        );
        assert_eq!(
            schema[1].format.as_ref().map(|f| f.to_string()).as_deref(),
            Some("#x")
        );
        assert_eq!(schema[1].from.as_deref(), Some("Count of"));
        assert!(schema[2].format.is_none());
    }

    #[test]
    fn reports_a_format_that_does_not_read() {
        let errors = |line: &str| {
            let mut diags = Vec::new();
            let src = format!("=sheet T\n\n{line}\n\nA\n1\n\n=end sheet\n");
            parse_file(&src, 0, &mut diags);
            diags
                .iter()
                .map(|d| {
                    (
                        src[d.span.start as usize..d.span.end as usize].to_string(),
                        d.message.clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let one = |line: &str| {
            let e = errors(line);
            assert_eq!(e.len(), 1, "{line}: {e:?}");
            e[0].clone()
        };
        let (at, message) = one("A : Decimal[012.2q]");
        assert_eq!(at, "q");
        assert!(message.contains("`q`"), "{message}");
        let (at, message) = one("A : Integer[.2f]");
        assert_eq!(at, ".2f");
        assert!(message.contains("Integer"), "{message}");
        let (at, message) = one("A : String[5d]");
        assert_eq!(at, "5d");
        assert!(message.contains("`clip`"), "{message}");
        assert!(one("A : Integer[d").1.contains("`]`"));
        assert!(one("A : Integer[d] x").1.contains("last thing"));
        assert!(one("A : Integer[]").1.contains("empty"));
        let (at, message) = one("A : Date[%d %q %Y]");
        assert_eq!(at, "q");
        assert!(message.contains("`q`"), "{message}");
        let (at, message) = one("A : Date[%d %-H:%M]");
        assert_eq!(at, "%-H");
        assert!(message.contains("Date"), "{message}");
        assert!(one("A : Clock[%d]").1.contains("Clock"));
    }

    #[test]
    fn parses_a_date_format() {
        let mut diags = Vec::new();
        let src = "=sheet T\n\nDue : Date[%d %b %Y]\nAt : Datetime[%]%H%] %z]\nT : Clock[%I:%M %p]\n\nDue\n2025-01-31\n\n=end sheet\n";
        let ast = parse_file(src, 0, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        let schema = &ast.sheets[0].schema;
        let shown: Vec<_> = schema
            .iter()
            .map(|l| l.format.as_ref().unwrap().to_string())
            .collect();
        assert_eq!(shown, ["%d %b %Y", "%]%H%] %z", "%I:%M %p"]);
        assert_eq!(schema[1].ty, S::Datetime);
    }

    #[test]
    fn parses_a_from_clause() {
        let mut diags = Vec::new();
        let src = "=view T := dataframe['x.parquet']\n\nSiblings : Int from 'Siblings/Spouses Aboard'\nAge : Float\n\n=end view\n";
        let ast = parse_file(src, 0, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        let schema = &ast.sheets[0].schema;
        assert_eq!(schema[0].ty, S::Int);
        assert_eq!(schema[0].from.as_deref(), Some("Siblings/Spouses Aboard"));
        // The span covers the quoted name, for a diagnostic about it.
        let span = schema[0].from_span;
        assert_eq!(
            &src[span.start as usize..span.end as usize],
            "'Siblings/Spouses Aboard'"
        );
        // A column of its own name has none.
        assert_eq!(schema[1].from, None);

        // A `from` with no name in quotes says so, and the type still reads.
        let mut diags = Vec::new();
        let ast = parse_file(
            "=view T := dataframe['x']\n\nA : Int from B\n\n=end view\n",
            0,
            &mut diags,
        );
        assert_eq!(ast.sheets[0].schema[0].ty, S::Int);
        assert!(
            diags.iter().any(|d| d.message.contains("names the column")),
            "{diags:?}"
        );
    }

    #[test]
    fn parses_a_function() {
        let mut diags = Vec::new();
        let src = "// Profit as a share\n// of revenue.\nfn Margin(revenue, cost) =\n  (revenue - cost) / revenue\nfn Vat() = 20%\n";
        let ast = parse_file(src, 0, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        let f = &ast.funcs[0];
        assert_eq!(f.name, "Margin");
        assert_eq!(f.doc, "Profit as a share of revenue.");
        let names: Vec<_> = f.params.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(names, ["revenue", "cost"]);
        assert_eq!(
            &src[f.params[1].1.start as usize..f.params[1].1.end as usize],
            "cost"
        );
        assert!(f.expr.is_some());
        assert!(ast.funcs[1].params.is_empty() && ast.funcs[1].doc.is_empty());

        parse_file("fn Bad(a b) = 1\n", 0, &mut diags);
        parse_file("fn Bad(a) 1\n", 0, &mut diags);
        assert_eq!(diags.len(), 2);
    }

    #[test]
    fn ragged_row_is_an_error() {
        let mut diags = Vec::new();
        parse_file(
            "=sheet T\n\nA | B\n1 | 2 | 3\n\n=end sheet\n",
            0,
            &mut diags,
        );
        assert_eq!(diags.len(), 1);
        assert!(diags[0].message.contains("sheet `T`"));
    }

    #[test]
    fn a_row_repeated_with_xx() {
        let mut diags = Vec::new();
        let src =
            "=sheet T\n\n| A | B |\n| - | - |\n| 1 | * | xx 3\n| 2 | * |\n\nB := A\n\n=end sheet\n";
        let ast = parse_file(src, 0, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        let t = &ast.sheets[0];
        let firsts: Vec<&str> = t.rows.iter().map(|r| r[0].text.as_str()).collect();
        assert_eq!(firsts, ["1", "1", "1", "2"]);
        // The three share their line, which is the whole of it.
        assert_eq!(t.row_lines[0], t.row_lines[2]);
        assert_ne!(t.row_lines[2], t.row_lines[3]);
        let line = t.row_lines[0];
        assert_eq!(
            &src[line.start as usize..line.end as usize],
            "| 1 | * | xx 3"
        );

        // A count of none, and a formula cell written for many rows.
        for (row, says) in [
            ("| 1 | * | xx 0", "from 1 to"),
            ("| = 1 | * | xx 2", "formula cell"),
        ] {
            let mut diags = Vec::new();
            parse_file(
                &format!("=sheet T\n\n| A | B |\n| - | - |\n{row}\n\nB := 1\n\n=end sheet\n"),
                0,
                &mut diags,
            );
            assert_eq!(diags.len(), 1, "{diags:?}");
            assert!(diags[0].message.contains(says), "{}", diags[0].message);
        }
        // `xx` as a cell's own text, between pipes, is text.
        let ast = parse_file(
            "=sheet T\n\n| A |\n| - |\n| xx 3 |\n\n=end sheet\n",
            0,
            &mut diags,
        );
        assert_eq!(ast.sheets[0].rows.len(), 1);
        assert_eq!(ast.sheets[0].rows[0][0].text, "xx 3");
    }
}
