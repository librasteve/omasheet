// Copyright (c) 2026 Stephen Roe

//! Omasheet in Markdown.
//!
//! A Markdown document may hold files and quote their values:
//!
//! - a fenced `omx` block is `.omx` source, and is shown as its sheets;
//! - `{{ expression }}` in the text is replaced by the expression's value;
//! - `files:` in the front matter names `.omx` files to read as well.
//!
//! Everything the document names is one file. [`render`] calculates it and
//! gives the document back as Markdown with the values in place, or as HTML.

pub mod code;
pub mod highlight;
pub mod note;

use omasheet_engine::omx::colfmt::Format as ColFormat;
use omasheet_engine::omx::file::{is_zone_name, parse_file};
use omasheet_engine::omx::ir::{ColSel, Func, Ir, Node};
use omasheet_engine::omx::style::blocks as outline_blocks;
use omasheet_engine::omx::{Diagnostic, Sources, Span, compile, compile_expr};
use omasheet_engine::value::View;
use omasheet_engine::{Engine, Options, Outcome, Value, base_of, table};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use std::ops::Range;
use std::rc::Rc;

/// What a rendered document is written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Markdown, with values and sheets in place: plain text to read in a
    /// terminal, and a document for any Markdown tool.
    Markdown,
    /// A whole HTML page.
    Html,
}

fn extensions() -> pulldown_cmark::Options {
    use pulldown_cmark::Options as O;
    O::ENABLE_TABLES
        | O::ENABLE_STRIKETHROUGH
        | O::ENABLE_FOOTNOTES
        | O::ENABLE_TASKLISTS
        | O::ENABLE_YAML_STYLE_METADATA_BLOCKS
}

/// What the front matter says: the files it names, each with where it is
/// named, and the title.
#[derive(Default)]
struct Front {
    files: Vec<(String, Range<usize>)>,
    title: Option<String>,
}

/// A YAML value with its quotes and surrounding space taken off, and where
/// it is in `text`.
fn scalar(text: &str, range: Range<usize>) -> Option<(String, Range<usize>)> {
    let raw = &text[range.clone()];
    let lead = raw.len() - raw.trim_start().len();
    let mut value = raw.trim();
    let mut start = range.start + lead;
    for quote in ['"', '\''] {
        if value.len() >= 2 && value.starts_with(quote) && value.ends_with(quote) {
            value = &value[1..value.len() - 1];
            start += 1;
        }
    }
    (!value.is_empty()).then(|| (value.to_string(), start..start + value.len()))
}

/// Read the front matter: the lines between a first line of `---` and the
/// next. Only `files` and `title` are looked at.
fn front_matter(text: &str) -> Front {
    let mut front = Front::default();
    let mut lines = text.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return front;
    }
    let mut at = text.find('\n').map_or(text.len(), |i| i + 1);
    let mut in_files = false;
    for line in lines {
        let here = at;
        at += line.len();
        let body = line.trim_end();
        if body == "---" || body == "..." {
            return front;
        }
        if let Some(item) = body.trim_start().strip_prefix("- ").filter(|_| in_files) {
            let start = here + body.len() - item.len();
            front.files.extend(scalar(text, start..start + item.len()));
            continue;
        }
        in_files = false;
        let Some((key, value)) = body.split_once(':') else {
            continue;
        };
        let start = here + key.len() + 1;
        let range = start..start + value.len();
        match key {
            "title" => front.title = scalar(text, range).map(|(title, _)| title),
            "files" | "file" => {
                let inner = value.trim();
                if let Some(list) = inner.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                    let mut from = start + value.find('[').unwrap_or(0) + 1;
                    for part in list.split(',') {
                        front.files.extend(scalar(text, from..from + part.len()));
                        from += part.len() + 1;
                    }
                } else if inner.is_empty() {
                    in_files = true;
                } else {
                    front.files.extend(scalar(text, range));
                }
            }
            _ => {}
        }
    }
    // It never closed: it was not front matter.
    Front::default()
}

/// A fenced `omx` block: all of it, and the parts of it that are source.
struct Block {
    range: Range<usize>,
    source: Vec<Range<usize>>,
}

/// The `omx` blocks of a document, and the parts of it where `{{` is not
/// an interpolation: code, HTML and the front matter.
fn scan(text: &str) -> (Vec<Block>, Vec<Range<usize>>) {
    let mut blocks = Vec::new();
    let mut skip = Vec::new();
    let mut open: Option<Block> = None;
    for (event, range) in Parser::new_ext(text, extensions()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                let omx = matches!(&kind, CodeBlockKind::Fenced(info)
                    if info.split_whitespace().next() == Some("omx"));
                skip.push(range.clone());
                open = omx.then_some(Block {
                    range,
                    source: Vec::new(),
                });
            }
            Event::End(TagEnd::CodeBlock) => blocks.extend(open.take()),
            Event::Text(_) => {
                if let Some(block) = open.as_mut() {
                    block.source.push(range);
                }
            }
            Event::Start(Tag::MetadataBlock(_) | Tag::HtmlBlock)
            | Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_) => skip.push(range),
            _ => {}
        }
    }
    (blocks, skip)
}

/// Each `{{ expression }}` outside `skip`: all of it, and the expression.
/// A `{{` that is not closed in its paragraph, or follows a backslash, is
/// text.
fn interpolations(text: &str, skip: &[Range<usize>]) -> Vec<(Range<usize>, Range<usize>)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find("{{").map(|i| at + i) {
        if let Some(inside) = skip.iter().find(|r| r.contains(&open)) {
            at = inside.end.max(open + 2);
            continue;
        }
        let from = open + 2;
        let close = text[from..].find("}}").map(|i| from + i);
        let escaped = text[..open].ends_with('\\');
        match close.filter(|close| !escaped && !text[from..*close].contains("\n\n")) {
            Some(close) => {
                found.push((open..close + 2, from..close));
                at = close + 2;
            }
            None => at = from,
        }
    }
    found
}

/// A part of the one file a document is, and the source it came from.
struct Segment {
    at: usize,
    len: usize,
    src: u32,
    base: usize,
}

/// The one file of a document, put together from its blocks and the files
/// it names, with what is needed to say where in them a diagnostic is.
#[derive(Default)]
struct Joined {
    text: String,
    segments: Vec<Segment>,
}

impl Joined {
    fn push(&mut self, part: &str, src: u32, base: usize) {
        self.segments.push(Segment {
            at: self.text.len(),
            len: part.len(),
            src,
            base,
        });
        self.text.push_str(part);
        self.text.push_str("\n\n");
    }

    /// A place in the joined file as a place in the source it came from.
    fn locate(&self, span: Span) -> Span {
        let start = span.start as usize;
        match self
            .segments
            .iter()
            .find(|s| (s.at..=s.at + s.len).contains(&start))
        {
            Some(s) => Span::new(
                s.src,
                start - s.at + s.base,
                (span.end as usize).min(s.at + s.len) - s.at + s.base,
            ),
            None => Span::new(0, 0, 0),
        }
    }
}

/// Take the `zone` line out of a file's text, if it has one before its
/// first sheet: its name and where that is. A document's files are joined
/// into one, and only the first lines of that one may name the zone.
fn take_zone(text: &mut String) -> Option<(String, usize)> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with("=sheet")
            || trimmed.starts_with("=view")
            || trimmed.starts_with("=plot")
        {
            return None;
        }
        if let Some(name) = trimmed.strip_prefix("zone ").map(str::trim)
            && is_zone_name(name)
        {
            let start = at + line.find(name)?;
            let (from, to) = (at, at + line.trim_end_matches(['\n', '\r']).len());
            let name = name.to_string();
            text.replace_range(from..to, &" ".repeat(to - from));
            return Some((name, start));
        }
        at += line.len();
    }
    None
}

/// A value as it goes into the document. Text written bare in a cell may
/// hold Markdown, and is left to be read as that: `**bold**`,
/// `[a link](there)`. For a page, what it holds that would be read as HTML
/// is escaped, outside a code span, where it is text already. Text written
/// in quotes or made by a formula is shown as it is, with what Markdown
/// reads as markup escaped, and so is any other value on a page.
fn place(engine: &Engine, value: &Value, format: Format, shown: Option<&ColFormat>) -> String {
    let text = engine.show_in(value, false, shown);
    if !value.is_markdown() {
        if format == Format::Markdown && !matches!(value, Value::String(..)) {
            return text;
        }
        let marks = ['\\', '`', '*', '_', '[', ']', '<', '>', '&', '#', '~'];
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if marks.contains(&c) {
                out.push('\\');
            }
            out.push(c);
        }
        return out;
    }
    if format == Format::Markdown {
        return text;
    }
    let text = text.as_str();
    let ticks = |from: &str| from.len() - from.trim_start_matches('`').len();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '`' {
            // A code span runs to as many backticks as opened it.
            let run = ticks(rest);
            let mut at = run;
            let close = loop {
                let Some(next) = rest[at..].find('`').map(|i| at + i) else {
                    break None;
                };
                let found = ticks(&rest[next..]);
                if found == run {
                    break Some(next + found);
                }
                at = next + found;
            };
            let end = close.unwrap_or(run);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        if matches!(c, '<' | '>' | '&') {
            out.push('\\');
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// What Markdown reads a line of text as, as a cell of a table in a page
/// has it.
fn inline(text: &str) -> Vec<Event<'static>> {
    let line = text.replace('|', "\\|").replace('\n', " ");
    let table = format!("| {line} |\n| --- |\n");
    let mut inside = false;
    Parser::new_ext(&table, extensions())
        .filter(|event| match event {
            Event::Start(Tag::TableCell) => {
                inside = true;
                false
            }
            Event::End(TagEnd::TableCell) => {
                inside = false;
                false
            }
            _ => inside,
        })
        .map(Event::into_static)
        .collect()
}

/// Text that holds Markdown as the HTML of a line: `a <strong>slow</strong>
/// start`. HTML in the text is shown as text.
pub fn inline_html(text: &str) -> String {
    let events = inline(text).into_iter().map(|event| match event {
        Event::Html(html) | Event::InlineHtml(html) => Event::Text(html),
        event => event,
    });
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events);
    html
}

/// Whether Markdown reads the text as nothing but itself: no markup in it,
/// so it is shown the same as Markdown or not.
pub fn is_plain(text: &str) -> bool {
    let mut read = String::new();
    for event in inline(text) {
        match event {
            Event::Text(part) => read.push_str(&part),
            _ => return false,
        }
    }
    read == text
}

/// The column `node` reads, where it reads one and nothing more: a whole
/// column, `Sales.Price`, some of its cells, `Sales.Price[0]`, or one cell
/// of a row, `Sales[0].Price`.
fn column_read(node: &Node) -> Option<(usize, usize)> {
    fn sheet_of(node: &Node) -> Option<usize> {
        match &node.kind {
            Ir::Sheet(t) => Some(*t),
            Ir::Index { base, .. } => sheet_of(base),
            _ => None,
        }
    }
    match &node.kind {
        Ir::Column { sheet, col } => Some((*sheet, *col)),
        // `Sheet[Col; row]` reads one column of the sheet.
        Ir::Index {
            base,
            cols: ColSel::One(col),
            ..
        } if sheet_of(base).is_some() => Some((sheet_of(base)?, *col)),
        Ir::Index { base, .. } => column_read(base),
        Ir::Field { base, col } => Some((sheet_of(base)?, *col)),
        _ => None,
    }
}

/// The column a total, mean, extreme or end of a column is of, `Sales.Revenue.sum()`:
/// a measure of the same kind as the column, so that where the column's
/// format is a quantity's, money in dollars, it is shown by it.
fn aggregate_of(node: &Node) -> Option<(usize, usize)> {
    match &node.kind {
        Ir::Call(
            Func::Sum
            | Func::Mean
            | Func::Min
            | Func::Max
            | Func::Median
            | Func::First
            | Func::Last,
            args,
        ) if args.len() == 1 => column_read(&args[0]),
        _ => None,
    }
}

/// Rows and columns of a sheet as a Markdown table, numbers to the right.
/// A sheet shown with its notes: the note about the sheet as a paragraph
/// above it, and the notes about its columns, rows and cells as a list
/// under it.
fn with_notes(notes: &[omasheet_engine::omx::file::NoteDecl], name: &str, table: String) -> String {
    use omasheet_engine::omx::file::{NoteTarget, plain_links};
    let mut above = String::new();
    let mut under = String::new();
    for note in notes {
        match NoteTarget::parse(&note.target) {
            Some(NoteTarget::Sheet(s)) if s == name => {
                above.push_str(plain_links(note.text.trim()).as_str());
                above.push_str("\n\n");
            }
            Some(t) if t.sheet() == Some(name) => {
                let text = plain_links(note.text.trim());
                let mut lines = text.lines();
                under.push_str(&format!(
                    "- `{}`: {}\n",
                    t.text(),
                    lines.next().unwrap_or("")
                ));
                for line in lines {
                    under.push_str(&format!("  {line}\n"));
                }
            }
            _ => {}
        }
    }
    let under = if under.is_empty() {
        under
    } else {
        format!("\n\n{under}")
    };
    format!("{above}{}{under}", table.trim_end_matches('\n'))
        + if table.ends_with('\n') { "\n" } else { "" }
}

fn sheet(
    engine: &Engine,
    program: &omasheet_engine::omx::Program,
    view: &View,
    format: Format,
    decl: Option<&omasheet_engine::omx::file::SheetDecl>,
) -> String {
    use omasheet_engine::omx::style::{Align, Style};
    let cols = &program.sheets[view.sheet].cols;
    // The style of a column the file's header row says, and of a row its
    // leftmost cell says. A heading is bold, as a table has no headings.
    let col_style = |c: usize| {
        decl.and_then(|d| {
            let k = d.header.iter().position(|h| h.0 == cols[c].name)?;
            d.col_styles.get(k).copied()
        })
        .unwrap_or_default()
    };
    let row_style = |r: usize| {
        decl.and_then(|d| d.row_styles.get(r).copied())
            .unwrap_or_default()
    };
    let plain = |s: Style| Style {
        level: 0,
        bold: s.bold || s.level > 0,
        ..s
    };
    let aligns: Vec<Align> = view.cols.iter().map(|&c| col_style(c).align).collect();
    let wrapped = |text: String, style: Style| {
        if text.is_empty() {
            text
        } else {
            plain(style).wrap(&text)
        }
    };
    let mut grid: Vec<Vec<String>> = vec![
        view.cols
            .iter()
            .map(|&c| wrapped(cols[c].head(), col_style(c)))
            .collect(),
    ];
    let mut numeric = vec![true; view.cols.len()];
    for &r in view.rows.iter() {
        let mut line = Vec::with_capacity(view.cols.len());
        for (k, &c) in view.cols.iter().enumerate() {
            let value = engine.cell_shown(view.sheet, c, r);
            // A quantity is set right, as the grid sets it.
            let number = value.is_numeric() || matches!(value, Value::Quantity(_));
            if !matches!(value, Value::Null | Value::Error) && !number {
                numeric[k] = false;
            }
            let shown = place(engine, &value, format, cols[c].shown_format().as_deref());
            let shown = shown.replace('|', "\\|").replace('\n', " ");
            // A heading level is the leftmost cell's, from its row; the
            // column's is its header cell's.
            let (cs, rs) = (col_style(c), row_style(r));
            let (cs, rs) = (
                Style { level: 0, ..cs },
                Style {
                    level: if k == 0 { rs.level } else { 0 },
                    ..rs
                },
            );
            line.push(wrapped(shown, cs.over(rs)));
        }
        grid.push(line);
    }
    let widths: Vec<usize> = (0..view.cols.len())
        .map(|k| {
            grid.iter()
                .map(|row| row[k].chars().count())
                .max()
                .unwrap_or(0)
                .max(3)
        })
        .collect();
    // Said alignment wins; otherwise numbers go to the right.
    let right = |k: usize| match aligns[k] {
        Align::Right => true,
        Align::Auto => numeric[k],
        _ => false,
    };
    // A sheet with blocks is a table of its own in a page, so that the
    // edge of each block can be drawn a little fatter.
    if format == Format::Html
        && let Some(_) = decl
    {
        let rows: Vec<u8> = view.rows.iter().map(|&r| row_style(r).level).collect();
        let rows_sum: Vec<bool> = view.rows.iter().map(|&r| row_style(r).summary).collect();
        let columns: Vec<u8> = view.cols.iter().map(|&c| col_style(c).level).collect();
        let cols_sum: Vec<bool> = view.cols.iter().map(|&c| col_style(c).summary).collect();
        let (rb, cb) = (
            outline_blocks(&rows, &rows_sum),
            outline_blocks(&columns, &cols_sum),
        );
        if !rb.is_empty() || !cb.is_empty() {
            let row_end = |i: usize| rb.iter().any(|b| b.end == i + 1);
            let col_end = |k: usize| cb.iter().any(|b| b.end == k + 1);
            let cell = |text: &str| {
                let mut html = String::new();
                pulldown_cmark::html::push_html(
                    &mut html,
                    inline(&text.replace("\\|", "|")).into_iter(),
                );
                html.trim_end().to_string()
            };
            let mut out = String::from("<table>\n");
            for (i, row) in grid.iter().enumerate() {
                let tag = if i == 0 { "th" } else { "td" };
                let ends = i > 0 && row_end(i - 1);
                out.push_str(if ends { "<tr class=\"rend\">" } else { "<tr>" });
                for (k, text) in row.iter().enumerate() {
                    let align = match aligns[k] {
                        Align::Center => "center",
                        _ if right(k) => "right",
                        _ => "left",
                    };
                    let class = if col_end(k) { " class=\"cend\"" } else { "" };
                    out.push_str(&format!(
                        "<{tag}{class} style=\"text-align:{align}\">{}</{tag}>",
                        cell(text)
                    ));
                }
                out.push_str("</tr>\n");
            }
            out.push_str("</table>\n");
            return out;
        }
    }
    let mut out = String::new();
    for (i, row) in grid.iter().enumerate() {
        let cells: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(k, text)| {
                let pad = " ".repeat(widths[k] - text.chars().count());
                if right(k) {
                    format!("{pad}{text}")
                } else {
                    format!("{text}{pad}")
                }
            })
            .collect();
        out.push_str(&format!("| {} |\n", cells.join(" | ")));
        if i == 0 {
            let rule: Vec<String> = (0..widths.len())
                .map(|k| {
                    let dashes = "-".repeat(widths[k] - 1);
                    match aligns[k] {
                        Align::Center => format!(":{}:", "-".repeat(widths[k] - 2)),
                        _ if right(k) => format!("{dashes}:"),
                        _ => format!(":{dashes}"),
                    }
                })
                .collect();
            out.push_str(&format!("| {} |\n", rule.join(" | ")));
        }
    }
    out
}

const STYLE: &str = "\
:root { color-scheme: light dark; }
body { font: 16px/1.6 system-ui, sans-serif; max-width: 46rem; margin: 2rem auto; padding: 0 1rem; }
sheet { border-collapse: collapse; margin: 1rem 0; font-variant-numeric: tabular-nums; }
th, td { padding: 0.25rem 0.75rem; border-bottom: 1px solid color-mix(in srgb, currentColor 20%, transparent); }
th { border-bottom-width: 2px; }
th.cend, td.cend { border-right: 2px solid color-mix(in srgb, currentColor 40%, transparent); }
tr.rend td { border-bottom: 2px solid color-mix(in srgb, currentColor 40%, transparent); }
code, pre { font-family: ui-monospace, monospace; font-size: 0.9em; }
pre { overflow-x: auto; padding: 0.75rem; border: 1px solid color-mix(in srgb, currentColor 20%, transparent); }
";

/// A Markdown document as an HTML page.
fn html_page(markdown: &str, title: &str) -> String {
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, Parser::new_ext(markdown, extensions()));
    let safe = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{safe}</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n{body}</body>\n</html>\n"
    )
}

/// The first heading of a document, as plain text.
fn first_heading(markdown: &str) -> Option<String> {
    let mut inside = false;
    let mut title = String::new();
    for event in Parser::new_ext(markdown, extensions()) {
        match event {
            Event::Start(Tag::Heading { .. }) => inside = true,
            Event::End(TagEnd::Heading(_)) => return Some(title),
            Event::Text(t) | Event::Code(t) if inside => title.push_str(&t),
            _ => {}
        }
    }
    None
}

/// Reads a file the front matter names, by the path written there: its
/// name for diagnostics and its text, or why it cannot be read.
pub type Load<'a> = dyn Fn(&str) -> Result<(String, String), String> + 'a;

/// Render the Markdown document `text`, called `name`, with its Omasheet
/// content calculated.
///
/// Any diagnostic means the document was not rendered.
pub fn render(name: &str, text: &str, load: &Load, format: Format, options: Options) -> Outcome {
    render_over(name, text, None, load, format, options)
}

/// Render the `=report` of the `.omx` text `file`. A diagnostic names its
/// place in the file.
pub fn render_report(name: &str, file: &str, format: Format, options: Options) -> Outcome {
    let Some(found) = parse_file(file, 0, &mut Vec::new()).report else {
        let mut out = Outcome::default();
        out.errors
            .push(format!("{name}: error: the file has no `=report`\n"));
        return out;
    };
    // The document is the file with all but the report's lines blanked, so
    // that every place in the report is the same place in the file.
    let text: String = file
        .char_indices()
        .map(|(at, c)| {
            if found.body.contains(&at) || c == '\n' || c == '\r' {
                c.to_string()
            } else {
                " ".repeat(c.len_utf8())
            }
        })
        .collect();
    let load = |_: &str| Err("a report reads the file it is in".to_string());
    let mut out = render_over(name, &text, Some(file), &load, format, options);
    if format == Format::Markdown && out.ok() {
        let lines: Vec<&str> = out.output.lines().collect();
        let first = lines.iter().position(|l| !l.trim().is_empty());
        let last = lines.iter().rposition(|l| !l.trim().is_empty());
        out.output = match (first, last) {
            (Some(a), Some(b)) => format!("{}\n", lines[a..=b].join("\n")),
            _ => String::new(),
        };
    }
    out
}

/// [`render`], with `under` read as a file of the document, as one its front
/// matter names is.
fn render_over(
    name: &str,
    text: &str,
    under: Option<&str>,
    load: &Load,
    format: Format,
    options: Options,
) -> Outcome {
    let mut out = Outcome::default();
    let mut sources = Sources::new();
    let md = sources.add(name, text);
    let front = front_matter(text);
    let (blocks, skip) = scan(text);

    // The files the front matter names, then the document's own blocks:
    // the text of the document with all but the blocks blanked out, so
    // that every place in a block is the same place in the document.
    let mut parts: Vec<(String, u32)> = Vec::new();
    if let Some(file) = under {
        parts.push((file.to_string(), sources.add(name, file.to_string())));
    }
    let mut unread = Vec::new();
    for (path, range) in &front.files {
        match load(path) {
            Ok((name, file)) => {
                let src = sources.add(name, file.clone());
                parts.push((file, src));
            }
            Err(why) => unread.push(Diagnostic::new(
                Span::new(md, range.start, range.end),
                format!("cannot read `{path}`: {why}"),
            )),
        }
    }
    if !unread.is_empty() {
        out.errors.extend(unread.iter().map(|d| sources.render(d)));
        return out;
    }
    let mut own: Vec<u8> = text
        .bytes()
        .map(|b| if b == b'\n' { b'\n' } else { b' ' })
        .collect();
    for range in blocks.iter().flat_map(|b| b.source.iter()) {
        own[range.clone()].copy_from_slice(&text.as_bytes()[range.clone()]);
    }
    parts.push((String::from_utf8(own).unwrap_or_default(), md));

    let mut joined = Joined::default();
    let mut zone: Option<String> = None;
    let mut clashes = Vec::new();
    let mut zones = Vec::new();
    for (part, src) in &mut parts {
        if let Some((name, at)) = take_zone(part) {
            let span = Span::new(*src, at, at + name.len());
            match &zone {
                Some(first) if *first != name => clashes.push(
                    Diagnostic::new(
                        span,
                        format!("the document is already in the zone `{first}`"),
                    )
                    .with_help("the files of one document share a time zone"),
                ),
                Some(_) => {}
                None => {
                    zones.push((name.clone(), *src, at));
                    zone = Some(name);
                }
            }
        }
    }
    if !clashes.is_empty() {
        out.errors.extend(clashes.iter().map(|d| sources.render(d)));
        return out;
    }
    if let Some((name, src, at)) = zones.first() {
        joined.text.push_str("zone ");
        joined.push(name, *src, *at);
    }
    for (part, src) in &parts {
        joined.push(part, *src, 0);
    }

    // Diagnostics name places in the joined file (source 0) or in an
    // expression (source 1) that starts at `base` in the document.
    let locate = |d: &Diagnostic, base: usize| {
        let mut d = d.clone();
        d.span = match d.span.src {
            0 => joined.locate(d.span),
            _ => Span::new(md, d.span.start as usize + base, d.span.end as usize + base),
        };
        sources.render(&d)
    };
    let (mut program, mut diags) = compile(&joined.text, 0);
    // A `view` holds its rows in a file of its own, which has to be read
    // before the document can show them (D62).
    let mut tables = table::Tables::default();
    if diags.is_empty() {
        tables = table::read(&mut program, base_of(&options), &mut diags);
    }
    if !diags.is_empty() {
        out.errors.extend(diags.iter().map(|d| locate(d, 0)));
        return out;
    }
    let tables = omasheet_engine::resolve_views(&mut program, &options, tables);
    let program = program;
    let engine = Engine::with_tables(&program, options, tables);
    engine.run();
    let diags = engine.take_diags();
    if !diags.is_empty() {
        out.errors.extend(diags.iter().map(|d| locate(d, 0)));
        return out;
    }

    // What takes the place of each block and each interpolation.
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    for block in &blocks {
        let source: String = block.source.iter().map(|r| &text[r.clone()]).collect();
        let declared = parse_file(&source, 0, &mut Vec::new());
        // The sheets and the plots of the block, in the order written.
        let mut parts: Vec<(u32, String)> = declared
            .sheets
            .iter()
            .filter_map(|decl| {
                Some((
                    decl,
                    program.sheets.iter().position(|t| t.name == decl.name)?,
                ))
            })
            .map(|(decl, t)| {
                let view = View {
                    sheet: t,
                    rows: Rc::new((0..program.sheets[t].nrows).collect()),
                    cols: Rc::new((0..program.sheets[t].cols.len()).collect()),
                };
                let table = sheet(&engine, &program, &view, format, Some(decl));
                (
                    decl.span.start,
                    with_notes(&declared.notes, &decl.name, table),
                )
            })
            .collect();
        for decl in &declared.plots {
            let Some(found) = omasheet_engine::plot::find(&program, &decl.name) else {
                continue;
            };
            match omasheet_engine::plot::svg(&engine, &program, found, None) {
                // Apart from the text around it: an HTML block runs to the
                // next blank line.
                Ok(svg) => parts.push((decl.span.start, format!("\n{svg}\n"))),
                Err(diags) => out.errors.extend(diags.iter().map(|d| locate(d, 0))),
            }
        }
        parts.sort_by_key(|(at, _)| *at);
        let sheets: Vec<String> = parts.into_iter().map(|(_, text)| text).collect();
        let mut shown = sheets.join("\n");
        let mut range = block.range.clone();
        if shown.is_empty() {
            // A block of constants shows nothing, and leaves no gap.
            let rest = &text[range.end..];
            range.end += rest.len() - rest.trim_start_matches(['\n', '\r']).len();
        } else if !text[range.clone()].ends_with('\n') {
            shown.truncate(shown.trim_end().len());
        }
        changes.push((range, shown));
    }
    for (whole, inner) in interpolations(text, &skip) {
        let expr = &text[inner.clone()];
        if expr.trim().is_empty() {
            let d = Diagnostic::new(
                Span::new(md, whole.start, whole.end),
                "there is nothing to evaluate",
            )
            .with_help("write an expression, such as `{{ Sales.Revenue.sum() }}`");
            out.errors.push(sources.render(&d));
            continue;
        }
        // The name of a plot is drawn where it is written.
        if let Some(found) = omasheet_engine::plot::find(&program, expr.trim()) {
            match omasheet_engine::plot::svg(&engine, &program, found, None) {
                Ok(svg) => {
                    let before = &text[..whole.start];
                    let lead = match before {
                        b if b.is_empty() || b.ends_with("\n\n") => "",
                        b if b.ends_with('\n') => "\n",
                        _ => "\n\n",
                    };
                    let after = &text[whole.end..];
                    let tail = if after.is_empty() || after.starts_with('\n') {
                        ""
                    } else {
                        "\n\n"
                    };
                    changes.push((whole, format!("{lead}{svg}{tail}")));
                }
                Err(diags) => out.errors.extend(diags.iter().map(|d| locate(d, 0))),
            }
            continue;
        }
        let node = match compile_expr(&program, expr, 1) {
            Ok((node, _)) => node,
            Err(diags) => {
                out.errors
                    .extend(diags.iter().map(|d| locate(d, inner.start)));
                continue;
            }
        };
        // What reads one column, or a cell of it, shows by its format.
        let format_of = |(t, c): (usize, usize)| {
            program
                .sheets
                .get(t)?
                .cols
                .get(c)?
                .shown_format()
                .map(std::borrow::Cow::into_owned)
        };
        let shown_by = column_read(&node)
            .and_then(format_of)
            // A total of a column of quantities is a quantity of its unit, which
            // a total of numbers has no such format to say.
            .or_else(|| {
                aggregate_of(&node)
                    .and_then(format_of)
                    .filter(|f| matches!(f, ColFormat::Quantity(_)))
            })
            // A value in a sentence has no column head to give its unit.
            .map(|f| match f {
                ColFormat::Quantity(mut q) => {
                    let mut n = q.number.unwrap_or_default();
                    n.unit_down = true;
                    q.number = Some(n);
                    ColFormat::Quantity(q)
                }
                other => other,
            });
        let shown_by = shown_by.as_ref();
        // A sheet stands apart from the text around it.
        let apart = |view: &View| {
            let shown = sheet(&engine, &program, view, format, None);
            let before = &text[..whole.start];
            let lead = match before {
                b if b.is_empty() || b.ends_with("\n\n") => "",
                b if b.ends_with('\n') => "\n",
                _ => "\n\n",
            };
            let after = &text[whole.end..];
            let tail = if after.is_empty() || after.starts_with('\n') {
                ""
            } else {
                "\n\n"
            };
            format!("{lead}{}{tail}", shown.trim_end())
        };
        let shown = match engine.eval_top(&node) {
            Some(Value::Sheet(view)) => apart(&view),
            Some(Value::Row(row)) => apart(&View {
                sheet: row.sheet,
                rows: Rc::new(vec![row.row]),
                cols: row.cols.clone(),
            }),
            // Several values read as a list: `Jan, Feb`.
            Some(Value::Vector(items)) => {
                let shown: Vec<String> = items
                    .iter()
                    .map(|v| place(&engine, v, format, shown_by))
                    .collect();
                shown.join(", ")
            }
            Some(value) => place(&engine, &value, format, shown_by),
            None => {
                let diags = engine.take_diags();
                out.errors
                    .extend(diags.iter().map(|d| locate(d, inner.start)));
                continue;
            }
        };
        changes.push((whole, shown));
    }
    if !out.errors.is_empty() {
        return out;
    }

    changes.sort_by_key(|(range, _)| range.start);
    let mut markdown = String::with_capacity(text.len());
    let mut at = 0;
    for (range, shown) in &changes {
        if range.start < at {
            continue;
        }
        markdown.push_str(&text[at..range.start]);
        markdown.push_str(shown);
        at = range.end;
    }
    markdown.push_str(&text[at..]);

    out.output = match format {
        Format::Markdown => markdown,
        Format::Html => {
            let title = front
                .title
                .or_else(|| first_heading(&markdown))
                .unwrap_or_else(|| name.to_string());
            html_page(&markdown, &title)
        }
    };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_is_rendered_against_its_file() {
        let file = "=sheet S\n\n| A |\n| - |\n| 2 |\n| 3 |\n\n=end sheet\n\n=report\n\nIt is {{ S.A.sum() }}.\n\n=end report\n";
        let got = render_report("f.omx", file, Format::Markdown, Options::default());
        assert_eq!(got.output, "It is 5.\n", "{:?}", got.errors);
    }
}
