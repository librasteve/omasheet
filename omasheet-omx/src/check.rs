// Copyright (c) 2026 Stephen Roe

//! Semantic analysis: from syntax to a checked [`Program`].
//!
//! Resolves every name, checks types and shapes, decides what each cell is
//! (literal or formula), records what each constant and column reads, and
//! orders the calculation. Nothing is evaluated here.

use crate::ast::{BinOp, Expr, ExprKind, Lit, UnOp};
use crate::colfmt::Format;
use crate::convert::{inferred, lit_type, parse_literal_with};
use crate::cycle::{self, Cyc};
use crate::date;
use crate::decimal::Dec;
use crate::deps;
use crate::diag::{Diagnostic, Span};
use crate::file::{FileAst, PLOT_KEYS, PLOT_KINDS, SourceDecl, parse_file};
use crate::funcs::{FUNCTIONS, MathFn};
use crate::ir::{Bound, ColSel, Func, Ir, Node, Offset, RowSel, Spec, Ties, Win};
use crate::parser::parse_expr;
use crate::rational::Rat;
use crate::types::{Base, DEFAULT_SCALE, DepKind, QId, S, SheetTy, Ty};
use std::mem;
use std::rc::Rc;
use std::sync::Arc;

/// A checked file, ready to evaluate.
#[derive(Debug, Default)]
pub struct Program {
    /// The time zone the file names for its date-times, and where.
    pub zone: Option<(String, Span)>,
    pub sheets: Vec<Sheet>,
    pub consts: Vec<Const>,
    /// The functions the file defines.
    pub funcs: Vec<UserFn>,
    /// Calculation order: each group only reads groups before it.
    pub order: Vec<Group>,
    /// Where the source names a column of a sheet: `(span, sheet, column)`.
    /// A formula checked more than once is listed more than once.
    pub col_refs: Vec<(Span, usize, usize)>,
    /// The plots the file declares.
    pub plots: Vec<Plot>,
    /// What is amiss but does not stop the file from being calculated.
    pub warnings: Vec<Diagnostic>,
}

/// A checked `plot`: what to draw, and the expression that gives the sheet
/// to draw it from. Its columns are named; which of the sheet's they are is
/// settled when it is drawn.
#[derive(Debug)]
pub struct Plot {
    pub name: String,
    pub span: Span,
    /// One of the kinds of `PLOT_KINDS`.
    pub kind: String,
    pub data: Node,
    pub data_span: Span,
    pub x: Option<String>,
    pub y: Vec<String>,
    /// The columns drawn against an axis of their own, on the right.
    pub y2: Vec<String>,
    /// A `Color` column that colors each point, bar or slice.
    pub color: Option<String>,
    pub title: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub k: Option<f64>,
    pub bins: Option<usize>,
    pub levels: Option<usize>,
    /// What is behind a contour plot, as words of `PLOT_MAP`; empty for
    /// nothing.
    pub map: String,
    /// The bands of a contour plot filled, not its lines alone.
    pub shade: bool,
    /// For a contour plot: draw the lines between the bands.
    pub lines: bool,
    /// Data labels, axis tick marks, logarithmic axes, a fitted line, and
    /// the units of the columns on the axes and in the legend.
    /// Each of the first three is for the x axis and the y axis.
    pub labels: (bool, bool),
    pub ticks: (bool, bool),
    pub units: (bool, bool),
    /// The axis reaches zero.
    pub origin: (bool, bool),
    pub logx: bool,
    pub logy: bool,
    /// `polyline`, `straight`, `quadratic` or `bezier`; empty for none.
    pub fit: String,
    /// `None` is the plot's own choice: a legend where there are several
    /// columns of values.
    pub legend: Option<bool>,
    /// Whether a line or area plot marks its points, and a scatter plot
    /// draws them.
    pub points: bool,
    /// The palette its colors come from; empty for the first.
    pub palette: String,
    /// The sheet its `data` is a view of, where it is known: its parent.
    pub sheet: Option<usize>,
}

#[derive(Debug)]
pub struct Sheet {
    pub name: String,
    pub cols: Vec<Column>,
    pub nrows: usize,
    /// Where the rows come from, for a sheet declared with `table`. Its
    /// columns are `ColKind::Frame`, and both the rows and `nrows` are filled
    /// in after checking by whoever can read the file.
    pub source: Option<Source>,
    /// The sheets this one's formulas read row for row, for a sheet written
    /// with no rows of its own: its `nrows` is the longest of theirs, or one
    /// row when it reads none, which [`resolve_rows`] works out once their
    /// own counts are known. `None` for a sheet whose rows are in the text
    /// or in a file.
    pub rows_from: Option<Vec<usize>>,
    /// The expression of a sheet computed from one, `sheet Top := Sales |>
    /// head(3)`, and the shape it gives. Its columns are `ColKind::View`,
    /// and its `nrows` is not known until the expression is evaluated, as a
    /// table's is not known until its file is read (D92).
    pub view: Option<Node>,
    pub view_of: Option<SheetTy>,
    /// The key columns of a sheet computed by `group_by` and `agg`, in the
    /// sheet [`Sheet::view`] gives: that sheet's rows are then grouped, one
    /// row a group, and the view keeps the first row of each (D81, D82).
    pub group: Option<Vec<usize>>,
    /// The sheet's groups are a `rollup`: a head row for each group of the
    /// outer keys, its rows, and a summary row.
    pub rollup: bool,
    /// What a sheet computed by `join` joins the sheet [`Sheet::view`]
    /// gives to (D85).
    pub join: Option<Join>,
    /// A sheet computed by `apply` of a function that gives rows of another
    /// sheet: its rows are those of the group they came of, with the row of
    /// the other sheet each pairs with, as a join's are.
    pub paired: bool,
}

/// A join of the sheet a view gives to another: its rows are the pairs of
/// rows whose keys are equal, the left sheet's columns read at the left row
/// and the right's at the right row.
#[derive(Debug)]
pub struct Join {
    /// The sheet joined to, as an expression giving one.
    pub right: Node,
    /// The key columns, in the left sheet and in the right, in pairs.
    pub left_keys: Vec<usize>,
    pub right_keys: Vec<usize>,
    /// A left join, which keeps a left row that matches nothing.
    pub left: bool,
}

/// The file a `table`'s rows live in: a path, which may be a glob.
#[derive(Clone, Debug)]
pub struct Source {
    pub path: String,
    /// The string in the `table` line, for a diagnostic to point at.
    pub span: Span,
}

impl Column {
    /// The format that shows the column's cells. A declared column of a kind
    /// of quantity that names no unit is shown in the kind's preferred one,
    /// as `Mass` is `Mass[kg]`.
    pub fn shown_format(&self) -> Option<std::borrow::Cow<'_, crate::colfmt::Format>> {
        use crate::colfmt::{Format, QuantityFormat};
        use std::borrow::Cow;
        // `general` on a quantity or duration keeps the unit it has with no
        // format, and asks for a number format, the usual one, so that the
        // number is rounded rather than shown in full.
        if matches!(self.format, Some(Format::General)) && matches!(self.ty, S::Quantity(_)) {
            let unit = match self.format_as(None).as_deref() {
                Some(Format::Quantity(q)) => q.unit.clone(),
                _ => None,
            };
            return Some(Cow::Owned(Format::Quantity(QuantityFormat {
                unit,
                number: Some(Default::default()),
                scale: None,
            })));
        }
        self.format_as(self.format.as_ref())
    }

    /// [`Column::shown_format`], were the column's format `format`.
    fn format_as<'a>(
        &self,
        format: Option<&'a crate::colfmt::Format>,
    ) -> Option<std::borrow::Cow<'a, crate::colfmt::Format>> {
        use crate::colfmt::{Format, QuantityFormat};
        use std::borrow::Cow;
        match (format, self.ty) {
            (Some(Format::Quantity(q)), S::Quantity(id))
                if q.unit.is_none() && self.declared && id.named().is_some() =>
            {
                let unit = crate::units::preferred(id)?;
                Some(Cow::Owned(Format::Quantity(QuantityFormat {
                    unit: Some(unit),
                    number: q.number,
                    scale: q.scale,
                })))
            }
            // A `Time` left to cells written as a clock is shown as one.
            (None, S::Quantity(_)) if self.clock_cells && !self.declared => Some(Cow::Owned(
                Format::Duration(crate::colfmt::DurationStyle::Clock),
            )),
            (Some(f), _) => Some(Cow::Borrowed(f)),
            (None, S::Quantity(id)) if self.declared && id.named().is_some() => {
                let unit = crate::units::preferred(id)?;
                // A bare `Angle` is `Angle[°; v.3f]`: `45.500°` in each row.
                let number = crate::colfmt::is_angle(id).then(|| crate::colfmt::SciFormat {
                    unit_down: true,
                    places: Some(3),
                    conv: crate::colfmt::SciConv::Fixed,
                    ..Default::default()
                });
                Some(Cow::Owned(Format::Quantity(QuantityFormat {
                    unit: Some(unit),
                    number,
                    scale: None,
                })))
            }
            (None, _) => None,
        }
    }

    /// The column's name for a printed table: with its unit after it where
    /// the cells are numbers, `Weight [kg]`.
    pub fn head(&self) -> String {
        // A column in whichever prefix suits each cell says so: `[*m]`.
        if let Some(crate::colfmt::Format::Quantity(q)) = self.shown_format().as_deref()
            && let Some(u) = &q.unit
            && q.number.is_some_and(|n| n.prefixed)
        {
            return format!("{} [*{}]", self.name, head_unit_text(u, q.number));
        }
        match self.head_unit() {
            Some(u) => format!("{} [{u}]", self.name),
            None => self.name.clone(),
        }
    }

    /// The unit a quantity column shows once, in its head, where its cells
    /// are numbers; `None` for a column that shows it in each row.
    pub fn head_unit(&self) -> Option<String> {
        match self.shown_format().as_deref() {
            Some(crate::colfmt::Format::Quantity(q)) if q.lifts(false) => {
                q.unit.as_ref().map(|u| head_unit_text(u, q.number))
            }
            _ => None,
        }
    }
}

/// A unit as a column's head shows it: as the SI recommends, `m⋅s⁻¹`, or as
/// the parser reads it, `m.s^-1`, where the format has `^`.
fn head_unit_text(unit: &impl ToString, number: Option<crate::colfmt::SciFormat>) -> String {
    let text = unit.to_string();
    if let Some(sub) = number.and_then(|n| n.sub) {
        crate::colfmt::sub_unit_text(&text, sub)
    } else if number.is_some_and(|n| n.ascii) {
        text
    } else {
        crate::colfmt::pretty_unit(&text)
    }
}

#[derive(Debug)]
pub struct Column {
    pub name: String,
    pub span: Span,
    pub ty: S,
    /// The type was written in the schema rather than inferred.
    pub declared: bool,
    pub kind: ColKind,
    /// The name the file holds this column under, when a `from` clause
    /// says it is not [`Column::name`]. Only a table's column has one.
    pub from: Option<String>,
    /// How the column's values are shown, where its type line says:
    /// `Price : Decimal['.2f]`.
    pub format: Option<Format>,
    /// The time zone a `Datetime` column declares, which its cells are the
    /// wall clock of: `Logged : Datetime("Europe/London")`.
    pub zone: Option<(String, Span)>,
    /// Every reference the formula makes reaches the row it is evaluated
    /// for, so the whole column is one expression over the columns it
    /// reads rather than a calculation per row. The dependency analysis
    /// already decides this, in [`DepKind::Same`]; it is kept here for
    /// whoever evaluates the column. False for a column whose values are
    /// not a formula at all, which has nothing to be lowered.
    pub elementwise: bool,
    /// Not elementwise, but reads the other columns of its own sheet only
    /// the way a window function does (`cum_sum`, `rank`...), or the same
    /// row: the whole column is one expression over a frame of the sheet's
    /// columns, as an elementwise one is. It is never calculated for a
    /// window of the rows, which would restart the running total.
    pub framewise: bool,
    /// For a column of times that declares no type: whether a cell is written
    /// as a signed clock, `+17:04`, and so shows each that way.
    pub clock_cells: bool,
}

#[derive(Debug)]
pub enum ColKind {
    Data(Vec<Cell>),
    Computed(Node),
    /// A column whose rows come from the sheet's [`Source`] rather than
    /// from the text, so it has no cells here and none with spans. Its
    /// values stay where the source holds them, and whoever reads the
    /// source keeps them.
    Frame,
    /// A column of a sheet computed from an expression, `sheet Top := Sales
    /// |> head(3)`: its values are the source sheet's own, at the rows the
    /// view keeps. The `usize` is the column's place in the source sheet
    /// (D90, D91).
    View(usize),
    /// An aggregate of a sheet computed by `group_by` and `agg`, evaluated
    /// once a group, its column names reading the rows of that group.
    Agg(Node),
    /// A column of the right sheet of a sheet computed by `join`, read at
    /// the right row each row of the join pairs: its place there.
    Joined(usize),
}

#[derive(Debug)]
pub enum Cell {
    Empty,
    Lit(Lit),
    /// Text written bare, not in quotes: it may hold Markdown.
    Markdown(String),
    Formula(Node),
    /// A cell that failed to check.
    Invalid,
}

#[derive(Debug)]
pub struct Const {
    pub name: String,
    pub node: Node,
    pub ty: Ty,
    /// The columns it names, when it is a list of them: `[Region, Month]`.
    /// Such a constant has no value, only the names for a function to take.
    pub columns: Option<Vec<String>>,
    stat: Option<Static>,
}

/// A function defined in the file with `fn`. It is checked afresh at
/// each call, for the types of that call's arguments.
#[derive(Clone, Debug)]
pub struct UserFn {
    pub name: String,
    pub span: Span,
    pub params: Vec<String>,
    /// `None` if the body did not parse.
    pub body: Option<Rc<Expr>>,
    /// The source text of the body.
    pub source: String,
    /// The comment written above the definition.
    pub doc: String,
}

impl UserFn {
    /// How it is called, such as `Margin(revenue, cost)`.
    pub fn usage(&self) -> String {
        format!("{}({})", self.name, self.params.join(", "))
    }
}

#[derive(Debug)]
pub enum Group {
    Const(usize),
    /// Columns (sheet, column) calculated together, row by row.
    Cols {
        cols: Vec<(usize, usize)>,
        reverse: bool,
    },
}

/// A constant whose value is plain from its source: `3` or `3..7`. A range
/// says whether it leaves out its first end, and its last.
#[derive(Clone, Copy, Debug)]
enum Static {
    Int(i64),
    Range(i64, i64, bool, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DepNode {
    Const(usize),
    Col(usize, usize),
}

type Dep = (DepNode, DepKind);

#[derive(Clone, Copy)]
enum ColSrc {
    /// Index into the header row.
    Data(usize),
    /// A column of a `table`: its rows are read from the sheet's source.
    Frame,
    /// Index into the sheet's computed declarations.
    Computed(usize),
    /// Already checked (when compiling an expression against a program).
    Done,
}

struct ColInfo {
    name: String,
    span: Span,
    declared: Option<S>,
    src: ColSrc,
    from: Option<String>,
}

struct SheetInfo {
    name: String,
    decl: usize,
    cols: Vec<ColInfo>,
    nrows: usize,
    source: Option<Source>,
    /// Written with no table of its own: every column is a `:=` line.
    rowless: bool,
}

struct ConstInfo {
    name: String,
    span: Span,
    decl: usize,
    stat: Option<Static>,
    /// The columns of a constant that is a list of them, for a checker made
    /// over a finished program, which has no source to read the list from.
    columns: Option<Vec<String>>,
}

enum St<T> {
    Pending,
    /// Being checked; carries the best type known so far.
    Busy(T),
    Done(T),
}

/// The rows an expression can see. The innermost row is last.
struct Scope {
    frames: Vec<usize>,
    /// `frames[0]` is the row that owns the expression (a cell's own row).
    own: bool,
    /// The column that owns the expression, in the sheet of `frames[0]`.
    col: Option<usize>,
    /// The sheet being grouped, inside an aggregate of `agg`: a name of one
    /// of its columns is that column over the rows of one group.
    group: Option<SheetTy>,
}

struct RowPick {
    sel: RowSel,
    one: bool,
    len: Option<usize>,
    kind: DepKind,
}

impl RowPick {
    /// Rows that cannot be told until a function is called: the selector
    /// rests on a parameter. Nothing that depends on them is checked.
    fn unknown(span: Span) -> RowPick {
        RowPick {
            sel: RowSel::Pred(Box::new(Node::error(span))),
            one: false,
            len: None,
            kind: DepKind::Whole,
        }
    }

    fn is_unknown(&self) -> bool {
        matches!(&self.sel, RowSel::Pred(node) if matches!(node.kind, Ir::Error))
    }

    fn all(len: Option<usize>) -> RowPick {
        RowPick {
            sel: RowSel::All,
            one: false,
            len,
            kind: DepKind::Whole,
        }
    }
}

struct Checker<'a> {
    src: u32,
    text: &'a str,
    ast: Option<&'a FileAst>,
    sheets: Vec<SheetInfo>,
    consts: Vec<ConstInfo>,
    funcs: Vec<UserFn>,
    /// The parameters of the function whose body is being checked: each
    /// name and the type of its argument, or `None` to check the body alone.
    params: Vec<(String, Option<Ty>)>,
    /// The functions whose bodies are being checked, outermost first.
    calling: Vec<usize>,
    col_state: Vec<Vec<St<S>>>,
    col_out: Vec<Vec<Option<ColKind>>>,
    col_deps: Vec<Vec<Vec<Dep>>>,
    /// The columns, (sheet, column), with a cell that reads a later row.
    cells_forward: Vec<(usize, usize)>,
    /// Per sheet and column, whether every column it reads it reads in the
    /// same row: [`Column::elementwise`]. Worked out in [`Checker::order`],
    /// which is where the dependencies are still to hand.
    elementwise: Vec<Vec<bool>>,
    /// And [`Column::framewise`].
    framewise: Vec<Vec<bool>>,
    /// And [`Column::clock_cells`], by sheet and column.
    clock_cells: std::collections::HashSet<(usize, usize)>,
    /// The format of a column whose formula ends in `fmt`, by sheet and
    /// column.
    fmt_formats: std::collections::HashMap<(usize, usize), Format>,
    /// The `fmt` last lowered: where it is, and the type it formats.
    last_fmt: Option<(Span, S)>,
    /// For a column of a calculated sheet that is another sheet's column, as
    /// a view's are, the sheet and column it is: it is shown as that one is.
    origin: std::collections::HashMap<(usize, usize), (usize, usize)>,
    /// Per sheet, the other sheets its formulas pick a row of with the
    /// cursor, each once. A sheet that holds no rows is as long as these.
    row_reads: Vec<Vec<usize>>,
    /// The lowered expression of each sheet computed from one, its shape,
    /// and what it read: the same three a const keeps, a view being a
    /// sheet-valued expression with no row around it (D90).
    view_state: Vec<St<Ty>>,
    view_out: Vec<Option<Node>>,
    group_out: Vec<Option<Vec<usize>>>,
    rollup_out: Vec<bool>,
    join_out: Vec<Option<Join>>,
    paired_out: Vec<bool>,
    view_deps: Vec<Vec<(DepNode, DepKind)>>,
    const_state: Vec<St<Ty>>,
    const_out: Vec<Option<Node>>,
    const_deps: Vec<Vec<Dep>>,
    /// Diagnostics and reads of the expression being checked right now.
    cur: Vec<Diagnostic>,
    deps: Vec<Dep>,
    done: Vec<Diagnostic>,
    col_refs: Vec<(Span, usize, usize)>,
    plots: Vec<Plot>,
}

/// Compile a file. If any diagnostic is returned the program must not be
/// evaluated.
pub fn compile(text: &str, src: u32) -> (Program, Vec<Diagnostic>) {
    let mut diags = Vec::new();
    let ast = parse_file(text, src, &mut diags);
    let mut ck = Checker::for_file(&ast, text, src);
    for i in 0..ck.funcs.len() {
        ck.check_func(i);
    }
    for i in 0..ck.consts.len() {
        ck.ensure_const(i);
    }
    // A view before the columns of any sheet: a sheet computed from an
    // expression has no columns until its expression says what they are.
    for t in 0..ck.sheets.len() {
        ck.ensure_view(t);
    }
    for t in 0..ck.sheets.len() {
        for c in 0..ck.sheets[t].cols.len() {
            ck.ensure_col(t, c);
        }
    }
    if let Some(ast) = ck.ast {
        for decl in &ast.plots {
            ck.ensure_plot(decl);
        }
    }
    if let Some(ast) = ck.ast {
        // A note belongs to what it names, so two may not name the same
        // thing; the bare `=note`, about no one thing, may be as many as wanted.
        let mut named: Vec<String> = Vec::new();
        for note in &ast.notes {
            ck.check_note(note);
            let key: String = note.target.split_whitespace().collect();
            if key.is_empty() {
                continue;
            }
            if named.contains(&key) {
                ck.err_help(
                    note.span,
                    format!("there is already a note about `{}`", note.target.trim()),
                    "a sheet, column, row or cell has one note: join the two",
                );
            } else {
                named.push(key);
            }
        }
        // A prompt may name what is not built yet, so only how its target
        // is written is checked, and that it is the only one for it.
        let mut asked: Vec<String> = Vec::new();
        for prompt in &ast.prompts {
            let key: String = prompt.target.split_whitespace().collect();
            use crate::file::NoteTarget;
            if !matches!(
                NoteTarget::parse(&prompt.target),
                Some(NoteTarget::File | NoteTarget::Sheet(_))
            ) {
                ck.err_help(
                    prompt.span,
                    format!("`{}` is not what a prompt can be about", prompt.target),
                    "a prompt is for the file, =prompt, or for a sheet, =prompt[Sheet]",
                );
            } else if asked.contains(&key) {
                ck.err_help(
                    prompt.span,
                    format!("there is already a prompt for `{}`", prompt.target.trim()),
                    "a sheet has one prompt: join the two",
                );
            } else if !key.is_empty() {
                asked.push(key);
            }
        }
        let mut found = mem::take(&mut ck.cur);
        ck.done.append(&mut found);
    }
    let mut warnings = Vec::new();
    if let Some(ast) = ck.ast {
        for note in &ast.notes {
            ck.check_links(note);
        }
        warnings = mem::take(&mut ck.cur);
    }
    let order = ck.order();
    diags.append(&mut ck.done);
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let mut program = ck.finish(order);
    program.warnings = warnings;
    resolve_rows(&mut program);
    (program, diags)
}

/// Fix the row count of every sheet written with no rows of its own: the
/// longest of the sheets its formulas read row for row, or one row when
/// they read none. A `table`'s own count is not known until its file is
/// read, so this is called again once it is, and a sheet that reads another
/// rowless sheet settles after it rather than in the same pass.
pub fn resolve_rows(program: &mut Program) {
    let plan: Vec<(usize, Vec<usize>)> = program
        .sheets
        .iter()
        .enumerate()
        .filter_map(|(t, sheet)| sheet.rows_from.clone().map(|from| (t, from)))
        .collect();
    for _ in 0..plan.len() {
        let mut moved = false;
        for (t, from) in &plan {
            let rows = match from.as_slice() {
                [] => 1,
                read => read
                    .iter()
                    .map(|&s| program.sheets[s].nrows)
                    .max()
                    .unwrap_or(0),
            };
            if program.sheets[*t].nrows != rows {
                program.sheets[*t].nrows = rows;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
}

/// Compile one expression that may refer to the sheets and constants of
/// `prog`. It has no current row.
pub fn compile_expr(prog: &Program, text: &str, src: u32) -> Result<(Node, Ty), Vec<Diagnostic>> {
    let expr = parse_expr(text, src, 0).map_err(|d| vec![d])?;
    let mut ck = Checker::for_program(prog, text, src);
    let mut scope = Scope {
        frames: Vec::new(),
        own: false,
        col: None,
        group: None,
    };
    let out = ck.lower(&expr, &mut scope);
    if ck.cur.is_empty() {
        Ok(out)
    } else {
        Err(ck.cur)
    }
}

/// A filter on column `col` of sheet `sheet`: an expression in which `*`
/// is this row's cell in that column (filter-by-expression D160, D161).
/// It is checked as a formula of the sheet's own rows is, so the engine
/// answers it a row at a time and Polars a column at a time, and it must
/// be true or false.
pub fn compile_filter(
    prog: &Program,
    sheet: usize,
    col: usize,
    text: &str,
) -> Result<Node, Vec<Diagnostic>> {
    let mut expr = parse_expr(text, 0, 0).map_err(|d| vec![d])?;
    let Some(name) = prog
        .sheets
        .get(sheet)
        .and_then(|t| t.cols.get(col))
        .map(|c| c.name.clone())
    else {
        return Err(vec![Diagnostic::new(expr.span, "there is no such column")]);
    };
    as_filter(&mut expr, &name).map_err(|d| vec![d])?;
    let mut ck = Checker::for_program(prog, text, 0);
    let mut scope = Scope {
        frames: vec![sheet],
        own: true,
        col: Some(col),
        group: None,
    };
    let (node, ty) = ck.lower(&expr, &mut scope);
    if !ck.cur.is_empty() {
        return Err(ck.cur);
    }
    match ty {
        Ty::Any | Ty::Scalar(S::Any | S::Boolean) => Ok(node),
        other => Err(vec![
            Diagnostic::new(
                expr.span,
                format!(
                    "a filter is true or false for each row, but this is {}",
                    other.describe()
                ),
            )
            .with_help("compare `*`, the cell, with something: `* > 10`"),
        ]),
    }
}

/// `*` made the cell of column `name`, and anything a filter does not take
/// refused where it is written: another column, a sheet, an index, an `if`.
fn as_filter(e: &mut Expr, name: &str) -> Result<(), Diagnostic> {
    let span = e.span;
    match &mut e.kind {
        ExprKind::Cursor => {
            e.kind = ExprKind::Name(name.to_string());
            Ok(())
        }
        ExprKind::Lit(_) => Ok(()),
        // The column by its own name is the same cell.
        ExprKind::Name(n) if n == name => Ok(()),
        ExprKind::Name(n) => Err(Diagnostic::new(
            span,
            format!("a filter is about its own column: write `*` for its value, not `{n}`"),
        )),
        ExprKind::Unary(_, a) => as_filter(a, name),
        // `* == ''` asks for an empty cell, whatever the column holds
        // (D165), and `* != ''` for one that is not.
        ExprKind::Binary(op @ (BinOp::Eq | BinOp::Ne), a, b)
            if [&**a, &**b]
                .iter()
                .any(|e| matches!(&e.kind, ExprKind::Lit(Lit::String(t)) if t.is_empty())) =>
        {
            let negate = *op == BinOp::Ne;
            let empty = |e: &Expr| matches!(&e.kind, ExprKind::Lit(Lit::String(t)) if t.is_empty());
            let mut value = if empty(a) {
                (**b).clone()
            } else {
                (**a).clone()
            };
            as_filter(&mut value, name)?;
            let test = Expr {
                kind: ExprKind::Call("is_null".into(), span, vec![value]),
                span,
            };
            e.kind = if negate {
                ExprKind::Unary(UnOp::Not, Box::new(test))
            } else {
                test.kind
            };
            Ok(())
        }
        ExprKind::Binary(_, a, b) => {
            as_filter(a, name)?;
            as_filter(b, name)
        }
        ExprKind::VecLit(items) => items.iter_mut().try_for_each(|i| as_filter(i, name)),
        // Every function a sheet formula has, and the file's own: what it
        // is given is still this cell or a value written out, and the
        // checker says whether the types fit.
        ExprKind::Call(_, _, args) => args.iter_mut().try_for_each(|a| as_filter(a, name)),
        // A function is always written with its parentheses.
        ExprKind::Field(_, f, at) if crate::funcs::FUNCTIONS.iter().any(|d| d.name == *f) => {
            Err(Diagnostic::new(*at, format!("`{f}` is a function"))
                .with_help(format!("write `*.{f}()`")))
        }
        _ => Err(
            Diagnostic::new(span, "a filter compares `*`, the cell, with values")
                .with_help("as `* > 10`, `0 < * <= 5` or `*.starts_with('A')`"),
        ),
    }
}

/// Zero written out: `0`, `0.0`, `-0`.
fn is_zero(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(Lit::Int(n, _)) => *n == 0,
        ExprKind::Lit(Lit::Decimal(d)) => d.is_zero(),
        ExprKind::Unary(UnOp::Neg, inner) => is_zero(inner),
        _ => false,
    }
}

/// A whole number written out: `4`, `-6`, `0x10`.
fn const_int(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Lit(Lit::Int(n, _)) => Some(*n),
        ExprKind::Unary(UnOp::Neg, inner) => const_int(inner).and_then(|n| n.checked_neg()),
        _ => None,
    }
}

/// A power written out, as the numerator and the denominator: `3`, `-2`,
/// `1/3`, `(1/2)`. A root is a denominator above 1.
fn const_power(e: &Expr) -> Option<(i16, u16)> {
    let (r, _) = seed_rat(e)?;
    let (num, den) = r.parts()?;
    Some((i16::try_from(num).ok()?, u16::try_from(den).ok()?))
}

/// Whether `a / b` is a quotient of whole numbers written out that comes to a
/// whole number: `4/2`.
fn divides(a: &Expr, b: &Expr) -> bool {
    match (const_int(a), const_int(b)) {
        (Some(a), Some(b)) => b != 0 && a.checked_rem(b) == Some(0),
        _ => false,
    }
}

/// Whether `e` is a quotient or a power, or is made from one: the kind of
/// `Decimal` that may well turn out whole (`4/2`), as a column's cannot be
/// told until its values are read.
fn from_quotient(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Binary(BinOp::Div | BinOp::Pow, _, _) => true,
        ExprKind::Binary(BinOp::Add | BinOp::Sub | BinOp::Mul, a, b) => {
            from_quotient(a) || from_quotient(b)
        }
        ExprKind::Unary(UnOp::Neg, inner) => from_quotient(inner),
        _ => false,
    }
}

/// Whether `ty`, the type of `e`, may stand where a whole number is wanted:
/// it is one, or it is a `Decimal` that a quotient made and whose value is
/// read when it is used, a fraction of it being reported there.
fn whole_enough(ty: &Ty, e: &Expr) -> bool {
    ty.is_whole() || (matches!(ty, Ty::Scalar(S::Decimal | S::Fraction)) && from_quotient(e))
}

fn static_of(e: &Expr) -> Option<Static> {
    fn int(e: &Expr) -> Option<i64> {
        match &e.kind {
            ExprKind::Lit(Lit::Int(n, _)) => Some(*n),
            ExprKind::Unary(UnOp::Neg, inner) => int(inner).map(|n| -n),
            _ => None,
        }
    }
    match &e.kind {
        ExprKind::Binary(op, lo, hi) if op.range_ends().is_some() => {
            let (after, exclusive) = op.range_ends()?;
            Some(Static::Range(int(lo)?, int(hi)?, after, exclusive))
        }
        ExprKind::Unary(UnOp::UpTo, n) => Some(Static::Range(0, int(n)?, false, true)),
        _ => int(e).map(Static::Int),
    }
}

/// A seed written as a plain number, for working out the step.
fn seed_num(e: &Expr) -> Option<Dec> {
    match &e.kind {
        ExprKind::Lit(Lit::Int(i, _)) => Some(Dec::from_i64(*i)),
        ExprKind::Lit(Lit::Decimal(r) | Lit::Percent(r)) => Some(*r),
        // A fraction written out, as near a decimal as one holds.
        ExprKind::Lit(Lit::Fraction(r)) => r.to_dec(crate::types::DEFAULT_SCALE as i32),
        ExprKind::Unary(UnOp::Neg, inner) => seed_num(inner).and_then(|r| r.checked_neg()),
        // `1/3` written out, where the lexer did not take it for one.
        ExprKind::Binary(BinOp::Div, a, b) => {
            let (a, b) = (seed_num(a)?, seed_num(b)?);
            a.checked_div(b)
        }
        _ => None,
    }
}

/// A seed that is a whole number or a fraction, exactly, with whether it is
/// written as a fraction. `1/3` is one, as the quotient of whole numbers is;
/// a decimal anywhere makes the seed none, for it is then rounded to its places.
fn seed_rat(e: &Expr) -> Option<(Rat, bool)> {
    match &e.kind {
        ExprKind::Lit(Lit::Int(i, _)) => Some((Rat::from_i64(*i), false)),
        ExprKind::Lit(Lit::Fraction(r)) => Some(((**r).clone(), true)),
        ExprKind::Unary(UnOp::Neg, inner) => seed_rat(inner).map(|(r, f)| (r.neg(), f)),
        ExprKind::Binary(BinOp::Div, a, b) => {
            let ((a, _), (b, _)) = (seed_rat(a)?, seed_rat(b)?);
            Some((a.div(&b)?, true))
        }
        _ => None,
    }
}

/// The rule of a sequence whose seeds are whole numbers and fractions, the
/// step worked out exactly: `1, 1/3` steps by `-2/3`, not by `-0.667`.
fn rat_rule(seeds: &[Expr], span: Span) -> Option<Rule> {
    let nums: Vec<(Rat, bool)> = seeds.iter().map(seed_rat).collect::<Option<_>>()?;
    if nums.len() < 2 || !nums.iter().any(|(_, f)| *f) {
        return None;
    }
    let nums: Vec<Rat> = nums.into_iter().map(|(r, _)| r).collect();
    let at = |kind| Expr { kind, span };
    let lit = |r: Rat| match r.to_i64() {
        Some(n) => Lit::Int(n, Base::Dec),
        None => Lit::Fraction(Arc::new(r)),
    };
    let step = |op, r: Rat| {
        Some(Rule::By(at(ExprKind::Binary(
            op,
            Box::new(at(ExprKind::Back(1))),
            Box::new(at(ExprKind::Lit(lit(r)))),
        ))))
    };
    let diff = nums[1].sub(&nums[0]);
    if nums.windows(2).all(|w| w[1].sub(&w[0]) == diff) {
        return step(BinOp::Add, diff);
    }
    if !nums[0].is_zero() {
        let ratio = nums[1].div(&nums[0])?;
        if nums.windows(2).all(|w| w[0].mul(&ratio) == w[1]) {
            return step(BinOp::Mul, ratio);
        }
    }
    None
}

/// What a sequence does for the rows its terms do not give: an expression
/// written in terms of `$-1`, or a step through a run of names.
enum Rule {
    By(Expr),
    Named(Cyc, i64),
    /// Dates a whole number of months apart, counted from the first so
    /// that a month end stays a month end rather than drifting back.
    Monthly {
        first: i32,
        step: i64,
        on: i64,
    },
}

/// A seed written as a date, time or date-time, as its own count of days
/// or seconds. Such a sequence only ever steps by a constant.
/// A seed of a sequence of dates or times, in the unit a whole number
/// beside it means: days for a `Date`, seconds for a `Time` or a
/// `Datetime`. That is the unit the step is then written in, so it is the
/// unit the terms must be compared in — not the finer one they are held in.
/// A seed written as a quantity, `5m` or `-0.5s`: value, uncertainty, unit.
fn seed_quantity(e: &Expr) -> Option<(f64, f64, siquant::Unit)> {
    match &e.kind {
        ExprKind::Lit(Lit::Quantity(v, s, u)) => Some((*v, *s, u.clone())),
        ExprKind::Unary(UnOp::Neg, inner) => seed_quantity(inner).map(|(v, s, u)| (-v, s, u)),
        _ => None,
    }
}

/// The rule of a sequence of quantities of one dimension, `1m, 2m ...` or
/// `0s, 0.5s ...`: a constant step added, or a constant ratio multiplied,
/// in the unit of the first term.
fn quantity_rule(seeds: &[Expr], span: Span) -> Option<Rule> {
    let quants: Vec<(f64, f64, siquant::Unit)> =
        seeds.iter().map(seed_quantity).collect::<Option<_>>()?;
    let unit = quants[0].2.clone();
    if quants.iter().any(|q| q.2.dims() != unit.dims()) {
        return None;
    }
    let base: Vec<f64> = quants.iter().map(|q| q.0 * q.2.factor()).collect();
    let at = |kind| Expr { kind, span };
    let back = || at(ExprKind::Back(1));
    let by = |op, v: f64, u: &siquant::Unit| {
        let lit = match op {
            BinOp::Add => Lit::Quantity(v / u.factor(), 0.0, u.clone()),
            _ => Lit::Float(v),
        };
        Rule::By(at(ExprKind::Binary(
            op,
            Box::new(back()),
            Box::new(at(ExprKind::Lit(lit))),
        )))
    };
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-300);
    if base.len() == 1 {
        return Some(by(BinOp::Add, unit.factor(), &unit));
    }
    let diff = base[1] - base[0];
    if base.windows(2).all(|w| close(w[1] - w[0], diff)) {
        return Some(by(BinOp::Add, diff, &unit));
    }
    if base[0] != 0.0 {
        let ratio = base[1] / base[0];
        if base
            .windows(2)
            .all(|w| w[0] != 0.0 && close(w[1] / w[0], ratio))
        {
            return Some(by(BinOp::Mul, ratio, &unit));
        }
    }
    None
}

fn seed_time(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Lit(Lit::Date(d)) => Some(*d as i64),
        ExprKind::Lit(Lit::Clock(t)) => Some(t.div_euclid(date::NANOS)),
        ExprKind::Lit(Lit::Datetime(t)) => Some(t.div_euclid(date::MICROS)),
        _ => None,
    }
}

/// `1.month()` and the rest: how many, and of what. Only a plain number
/// takes a unit, so `Placed.month()` is still the month of a date.
fn duration_of(e: &Expr) -> Option<(i64, &'static str)> {
    let (base, name) = match &e.kind {
        ExprKind::Call(name, _, args) if args.len() == 1 => (&args[0], name.as_str()),
        _ => return None,
    };
    let unit = ["day", "week", "month", "year"]
        .into_iter()
        .find(|u| *u == name)?;
    let ExprKind::Lit(Lit::Int(n, _)) = &base.kind else {
        return None;
    };
    Some((*n, unit))
}

/// A seed written as a plain date, which is the only kind that can step
/// by months.
fn seed_date(e: &Expr) -> Option<i32> {
    match &e.kind {
        ExprKind::Lit(Lit::Date(d)) => Some(*d),
        _ => None,
    }
}

/// A seed written as plain text.
fn seed_text(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Lit(Lit::String(s)) => Some(s),
        _ => None,
    }
}

/// A worked-out step as a literal: a whole number where it is one.
fn num_lit(r: Dec) -> Lit {
    match r.to_i64() {
        Some(n) => Lit::Int(n, Base::Dec),
        None => Lit::Decimal(r),
    }
}

/// Dates that are a whole number of months apart: the same day of each
/// month, or the last day where the month is too short. The day they are
/// counted from is the largest one given, so that the ends of months are
/// read as ends of months.
fn monthly_step(seeds: &[Expr]) -> Option<Rule> {
    if seeds.len() < 2 {
        return None;
    }
    let dates: Vec<i32> = seeds.iter().map(seed_date).collect::<Option<_>>()?;
    let parts: Vec<(i64, i64, i64)> = dates
        .iter()
        .map(|d| date::civil_from_days(*d as i64))
        .collect();
    let anchor = parts.iter().map(|(_, _, d)| *d).max()?;
    if !parts
        .iter()
        .all(|(y, m, d)| *d == anchor.min(date::days_in_month(*y, *m)))
    {
        return None;
    }
    let months: Vec<i64> = parts.iter().map(|(y, m, _)| y * 12 + m).collect();
    let step = months[1] - months[0];
    if step == 0 || !months.windows(2).all(|w| w[1] - w[0] == step) {
        return None;
    }
    Some(Rule::Monthly {
        first: dates[0],
        step,
        on: anchor,
    })
}

/// The base, keys and aggregates of `Base |> group_by(Keys) |> agg(Aggs)`,
/// or the base, keys and function of `... |> apply(Fn)`, and whether it is
/// the second.
/// A grouping: base, keys, aggregates and two flags.
type Grouped<'a> = (&'a Expr, &'a [Expr], &'a [Expr], bool, bool);

fn grouped(e: &Expr) -> Option<Grouped<'_>> {
    let ExprKind::Call(name, _, args) = &e.kind else {
        return None;
    };
    let apply = match name.as_str() {
        "agg" => false,
        "apply" => true,
        _ => return None,
    };
    let (inner, aggs) = args.split_first()?;
    let ExprKind::Call(name, _, args) = &inner.kind else {
        return None;
    };
    if name != "group_by" && name != "rollup" {
        return None;
    }
    let (base, keys) = args.split_first()?;
    Some((base, keys, aggs, apply, name == "rollup"))
}

/// The name an aggregate's column takes from the expression, when it is a
/// function of one column: `Revenue.sum()` is `Revenue_sum` (D83).
fn derived_name(e: &Expr) -> Option<String> {
    let ExprKind::Call(func, _, args) = &e.kind else {
        return None;
    };
    // Formatting changes how an aggregate is shown, not what it is of.
    if func == "fmt" {
        return args.first().and_then(derived_name);
    }
    match args.first().map(|a| &a.kind) {
        Some(ExprKind::Name(col)) => Some(format!("{col}_{func}")),
        _ => None,
    }
}

/// An expression as it would be written, for a `help:` line: a column's
/// name, which is the one the mistake it is for will have.
fn source_text(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Name(n) => n.clone(),
        _ => "Column".into(),
    }
}

fn has_cursor(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Cursor => true,
        ExprKind::Lit(_) | ExprKind::Name(_) | ExprKind::Own | ExprKind::Back(_) => false,
        // A sequence makes its own cursor reads when it is lowered.
        ExprKind::Seq { .. } => false,
        ExprKind::Unary(_, a)
        | ExprKind::Field(a, ..)
        | ExprKind::Named(_, _, a)
        | ExprKind::By(a, _) => has_cursor(a),
        ExprKind::Binary(_, a, b) => has_cursor(a) || has_cursor(b),
        ExprKind::If(a, b, c) => has_cursor(a) || has_cursor(b) || has_cursor(c),
        ExprKind::VecLit(items) | ExprKind::Call(_, _, items) => items.iter().any(has_cursor),
        // A cursor inside a nested index belongs to that index.
        ExprKind::Index(base, _) => has_cursor(base),
    }
}

/// `*`, `* + n` or `* - n`: the offset expression and whether it is negated.
fn cursor_form(e: &Expr) -> Option<Option<(bool, &Expr)>> {
    match &e.kind {
        ExprKind::Cursor => Some(None),
        ExprKind::Binary(op @ (BinOp::Add | BinOp::Sub), l, r)
            if matches!(l.kind, ExprKind::Cursor) =>
        {
            Some(Some((*op == BinOp::Sub, r)))
        }
        _ => None,
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1].eq_ignore_ascii_case(&b[j - 1]) {
                0
            } else {
                1
            };
            let next = (prev + cost).min(row[j] + 1).min(row[j - 1] + 1);
            prev = row[j];
            row[j] = next;
        }
    }
    row[b.len()]
}

fn closest<'n>(name: &str, candidates: impl Iterator<Item = &'n str>) -> Option<&'n str> {
    candidates
        .map(|c| (edit_distance(name, c), c))
        .filter(|(d, c)| *d <= 2 && *d < name.len().max(c.len()))
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

impl<'a> Checker<'a> {
    fn empty(text: &'a str, src: u32) -> Checker<'a> {
        Checker {
            src,
            text,
            ast: None,
            sheets: Vec::new(),
            consts: Vec::new(),
            funcs: Vec::new(),
            params: Vec::new(),
            calling: Vec::new(),
            col_state: Vec::new(),
            col_out: Vec::new(),
            col_deps: Vec::new(),
            cells_forward: Vec::new(),
            elementwise: Vec::new(),
            framewise: Vec::new(),
            clock_cells: std::collections::HashSet::new(),
            fmt_formats: std::collections::HashMap::new(),
            last_fmt: None,
            origin: std::collections::HashMap::new(),
            row_reads: Vec::new(),
            view_state: Vec::new(),
            view_out: Vec::new(),
            group_out: Vec::new(),
            rollup_out: Vec::new(),
            join_out: Vec::new(),
            paired_out: Vec::new(),
            view_deps: Vec::new(),
            const_state: Vec::new(),
            const_out: Vec::new(),
            const_deps: Vec::new(),
            cur: Vec::new(),
            deps: Vec::new(),
            done: Vec::new(),
            col_refs: Vec::new(),
            plots: Vec::new(),
        }
    }

    fn for_program(prog: &Program, text: &'a str, src: u32) -> Checker<'a> {
        let mut ck = Checker::empty(text, src);
        for (i, t) in prog.sheets.iter().enumerate() {
            ck.col_state
                .push(t.cols.iter().map(|c| St::Done(c.ty)).collect());
            ck.row_reads.push(Vec::new());
            ck.view_state.push(St::Done(Ty::Any));
            ck.view_out.push(None);
            ck.group_out.push(None);
            ck.rollup_out.push(false);
            ck.join_out.push(None);
            ck.paired_out.push(false);
            ck.view_deps.push(Vec::new());
            ck.sheets.push(SheetInfo {
                name: t.name.clone(),
                decl: i,
                nrows: t.nrows,
                source: t.source.clone(),
                rowless: t.rows_from.is_some(),
                cols: t
                    .cols
                    .iter()
                    .map(|c| ColInfo {
                        name: c.name.clone(),
                        span: c.span,
                        declared: None,
                        src: ColSrc::Done,
                        from: c.from.clone(),
                    })
                    .collect(),
            });
        }
        for (i, c) in prog.consts.iter().enumerate() {
            ck.const_state.push(St::Done(c.ty.clone()));
            ck.consts.push(ConstInfo {
                name: c.name.clone(),
                span: c.node.span,
                decl: i,
                stat: c.stat,
                columns: c.columns.clone(),
            });
        }
        ck.funcs = prog.funcs.clone();
        ck
    }

    /// Collect declarations and report clashes; nothing is lowered yet.
    fn for_file(ast: &'a FileAst, text: &'a str, src: u32) -> Checker<'a> {
        let mut ck = Checker::empty(text, src);
        ck.ast = Some(ast);

        for (decl, t) in ast.sheets.iter().enumerate() {
            if ck.sheets.iter().any(|x| x.name == t.name) {
                ck.done.push(Diagnostic::new(
                    t.span,
                    format!("sheet `{}` is already defined", t.name),
                ));
                continue;
            }
            let mut cols: Vec<ColInfo> = Vec::new();
            // A sheet written as `:=` lines alone holds no rows: its columns
            // are those lines, in the order they are written, and its row
            // count is the one of the sheets they read.
            let rowless = t.source.is_none()
                && t.header.is_empty()
                && t.rows.is_empty()
                && !t.computed.is_empty();
            // A `table` has no rows in the text: its columns are the schema
            // lines, in the order they are written, and what they are read
            // from is the source.
            let source = t.source.as_ref().and_then(|s| ck.source_path(s, &t.name));
            if t.source.is_some() {
                if !t.rows.is_empty() || !t.header.is_empty() {
                    ck.done.push(
                        Diagnostic::new(
                            t.header_line,
                            format!("view `{}` has rows of its own", t.name),
                        )
                        .with_help("a view's rows come from its source: remove them"),
                    );
                }
                for line in &t.schema {
                    // The type line of a decorator is not a column of the file.
                    if cols.iter().any(|c| c.name == line.name)
                        || t.computed.iter().any(|c| c.name == line.name)
                    {
                        continue;
                    }
                    // A decorator written among the schema lines sits among
                    // the columns where it is written.
                    for (k, cd) in t.computed.iter().enumerate() {
                        if cd.span.start < line.span.start
                            && !cols.iter().any(|c| c.name == cd.name)
                        {
                            cols.push(ColInfo {
                                name: cd.name.clone(),
                                span: cd.span,
                                declared: None,
                                src: ColSrc::Computed(k),
                                from: None,
                            });
                        }
                    }
                    cols.push(ColInfo {
                        name: line.name.clone(),
                        span: line.span,
                        declared: None,
                        src: ColSrc::Frame,
                        from: line.from.clone(),
                    });
                }
            }
            for (h, (name, span)) in t.header.iter().enumerate() {
                if cols.iter().any(|c| &c.name == name) {
                    ck.done.push(Diagnostic::new(
                        *span,
                        format!("column `{name}` appears twice in sheet `{}`", t.name),
                    ));
                }
                // A formula column is named in the header row, where it sits
                // among the others, and its cells are written `*`.
                let src = match t.computed.iter().position(|cd| &cd.name == name) {
                    Some(k) => {
                        for cell in t.rows.iter().filter_map(|row| row.get(h)) {
                            if cell.text != "*" {
                                ck.done.push(
                                    Diagnostic::new(
                                        cell.span,
                                        format!("`{name}` is a formula column: its cells are written `*`"),
                                    )
                                    .with_help(format!(
                                        "the formula is `{name} := ...` below the rows"
                                    )),
                                );
                            }
                        }
                        ColSrc::Computed(k)
                    }
                    None => ColSrc::Data(h),
                };
                cols.push(ColInfo {
                    name: name.clone(),
                    span: *span,
                    declared: None,
                    src,
                    from: None,
                });
            }
            for (k, cd) in t.computed.iter().enumerate() {
                if let Some(other) = cols.iter().find(|c| c.name == cd.name) {
                    // Its place is the one the header row gave it.
                    if !matches!(other.src, ColSrc::Computed(j) if j == k) {
                        ck.done.push(Diagnostic::new(
                            cd.span,
                            format!("computed column `{}` is defined twice", cd.name),
                        ));
                    }
                    continue;
                }
                if t.source.is_none() && !rowless {
                    ck.done.push(
                        Diagnostic::new(
                            cd.span,
                            format!(
                                "formula column `{}` is not in the header row of sheet `{}`",
                                cd.name, t.name
                            ),
                        )
                        .with_help(format!(
                            "name `{}` in the header row where it goes, and write `*` in its cells",
                            cd.name
                        )),
                    );
                }
                // It is still a column, so that what reads it is not also
                // reported.
                cols.push(ColInfo {
                    name: cd.name.clone(),
                    span: cd.span,
                    declared: None,
                    src: ColSrc::Computed(k),
                    from: None,
                });
            }
            for line in &t.schema {
                if line.from.is_some() && t.source.is_none() {
                    ck.done.push(
                        Diagnostic::new(
                            line.from_span,
                            format!("sheet `{}` reads no file", t.name),
                        )
                        .with_help(
                            "`from` names a column of a view's Parquet; this sheet holds its own rows",
                        ),
                    );
                }
                if let Some((_, span)) = &line.zone {
                    if line.ty != S::Datetime {
                        ck.done.push(
                            Diagnostic::new(*span, format!("{} does not take a zone", line.ty))
                                .with_help("only a Datetime column declares a zone"),
                        );
                    } else if t.source.is_some() {
                        ck.done.push(
                            Diagnostic::new(
                                *span,
                                format!(
                                    "`{}` is read from a file, which holds its own zone",
                                    line.name
                                ),
                            )
                            .with_help("a declared zone is for a column of cells"),
                        );
                    }
                }
                match cols.iter_mut().find(|c| c.name == line.name) {
                    Some(c) if c.declared.is_some() => ck.done.push(Diagnostic::new(
                        line.span,
                        format!("the type of `{}` is declared twice", line.name),
                    )),
                    Some(c) => c.declared = Some(line.ty),
                    None => {
                        let mut d = Diagnostic::new(
                            line.span,
                            format!("sheet `{}` has no column `{}`", t.name, line.name),
                        );
                        if let Some(c) = closest(&line.name, cols.iter().map(|c| c.name.as_str())) {
                            d = d.with_help(format!("did you mean `{c}`?"));
                        }
                        ck.done.push(d);
                    }
                }
            }
            ck.col_state
                .push(cols.iter().map(|_| St::Pending).collect());
            ck.col_out.push(cols.iter().map(|_| None).collect());
            ck.col_deps.push(cols.iter().map(|_| Vec::new()).collect());
            ck.row_reads.push(Vec::new());
            // A sheet computed from an expression has it to lower, and its
            // columns are not known until that is done (D91).
            ck.view_state.push(match t.formula {
                Some(_) => St::Pending,
                None => St::Done(Ty::Any),
            });
            ck.view_out.push(None);
            ck.group_out.push(None);
            ck.rollup_out.push(false);
            ck.join_out.push(None);
            ck.paired_out.push(false);
            ck.view_deps.push(Vec::new());
            ck.sheets.push(SheetInfo {
                name: t.name.clone(),
                decl,
                cols,
                // A table's rows are not here to count: the row count comes
                // from the file when the source is read, and a rowless
                // sheet's from the sheets its formulas read.
                nrows: t.rows.len(),
                source,
                rowless,
            });
        }

        for (decl, c) in ast.consts.iter().enumerate() {
            let clash = if ck.consts.iter().any(|x| x.name == c.name) {
                Some("constant")
            } else if ck.sheets.iter().any(|t| t.name == c.name) {
                Some("sheet")
            } else {
                None
            };
            if let Some(what) = clash {
                ck.done.push(Diagnostic::new(
                    c.span,
                    format!("the name `{}` is already used by a {what}", c.name),
                ));
                continue;
            }
            ck.consts.push(ConstInfo {
                name: c.name.clone(),
                span: c.span,
                decl,
                stat: c.expr.as_ref().and_then(static_of),
                columns: None,
            });
            ck.const_state.push(St::Pending);
            ck.const_out.push(None);
            ck.const_deps.push(Vec::new());
        }

        for f in &ast.funcs {
            if FUNCTIONS.iter().any(|b| b.name == f.name) {
                ck.done.push(Diagnostic::new(
                    f.span,
                    format!("`{}` is a built-in function", f.name),
                ));
                continue;
            }
            if ck.funcs.iter().any(|x| x.name == f.name) {
                ck.done.push(Diagnostic::new(
                    f.span,
                    format!("function `{}` is already defined", f.name),
                ));
                continue;
            }
            for (k, (name, span)) in f.params.iter().enumerate() {
                if f.params[..k].iter().any(|p| &p.0 == name) {
                    ck.done.push(Diagnostic::new(
                        *span,
                        format!("function `{}` has two parameters named `{name}`", f.name),
                    ));
                }
            }
            ck.funcs.push(UserFn {
                name: f.name.clone(),
                span: f.span,
                params: f.params.iter().map(|p| p.0.clone()).collect(),
                body: f.expr.clone().map(Rc::new),
                source: text[f.expr_span.start as usize..f.expr_span.end as usize].to_string(),
                doc: f.doc.clone(),
            });
        }
        ck
    }

    fn err(&mut self, span: Span, message: impl Into<String>) {
        self.cur.push(Diagnostic::new(span, message));
    }

    fn err_help(&mut self, span: Span, message: impl Into<String>, help: impl Into<String>) {
        self.cur
            .push(Diagnostic::new(span, message).with_help(help));
    }

    fn snippet(&self, span: Span) -> &str {
        self.text
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
            .trim()
    }

    fn find_col(&self, t: usize, name: &str) -> Option<usize> {
        self.sheets[t].cols.iter().position(|c| c.name == name)
    }

    /// How many rows sheet `t` has, if the check can know: a file's rows
    /// are not counted until it is read, so a row by number is checked
    /// against them then, not here.
    /// The rows of sheet `t`, where the text says how many: not those of a
    /// view, of a sheet calculated from an expression or of one of `:=`
    /// lines alone, which are known only once it is worked out.
    fn known_rows(&self, t: usize) -> Option<usize> {
        let info = &self.sheets[t];
        let calculated = self
            .ast
            .is_some_and(|a| a.sheets[info.decl].formula.is_some());
        if info.source.is_some() || info.rowless || calculated {
            None
        } else {
            Some(info.nrows)
        }
    }

    fn all_cols(&self, t: usize) -> Rc<Vec<usize>> {
        Rc::new((0..self.sheets[t].cols.len()).collect())
    }

    // ---- lazily checked declarations --------------------------------------

    fn col_type(&mut self, t: usize, c: usize) -> S {
        if let Some(d) = self.sheets[t].cols[c].declared {
            return d;
        }
        if matches!(self.col_state[t][c], St::Pending) {
            self.ensure_col(t, c);
        }
        match &self.col_state[t][c] {
            St::Busy(s) | St::Done(s) => *s,
            St::Pending => S::Any,
        }
    }

    fn const_type(&mut self, i: usize) -> Ty {
        if matches!(self.const_state[i], St::Pending) {
            self.ensure_const(i);
        }
        match &self.const_state[i] {
            St::Busy(t) | St::Done(t) => t.clone(),
            St::Pending => Ty::Any,
        }
    }

    /// The columns a constant names, when it is a list of them:
    /// `const Keys = [Region, Month]`. It is one when its value is a list of
    /// bare names and none of them is a constant, a sheet or a function,
    /// which would make it an ordinary list. The names are not looked up
    /// here, there being no sheet; whichever sheet the list is used on has
    /// to have them.
    fn column_list(&self, name: &str) -> Option<Vec<Expr>> {
        let info = self.consts.iter().find(|c| c.name == name)?;
        if let Some(columns) = &info.columns {
            return Some(
                columns
                    .iter()
                    .map(|n| Expr {
                        kind: ExprKind::Name(n.clone()),
                        span: Span::default(),
                    })
                    .collect(),
            );
        }
        let ast = self.ast?;
        let ExprKind::VecLit(items) = &ast.consts[info.decl].expr.as_ref()?.kind else {
            return None;
        };
        let bare = !items.is_empty()
            && items.iter().all(|i| match &i.kind {
                ExprKind::Name(n) => {
                    !self.consts.iter().any(|c| &c.name == n)
                        && !self.sheets.iter().any(|t| &t.name == n)
                        && !self.funcs.iter().any(|f| &f.name == n)
                }
                _ => false,
            });
        bare.then(|| items.clone())
    }

    /// `args` with each name from `from` on that is a list of columns
    /// replaced by the columns, so that `group_by(Keys)` is
    /// `group_by(Region, Month)`. A name a sheet has as a column is that
    /// column, and is left.
    fn spliced(&self, args: &[Expr], from: usize) -> Vec<Expr> {
        let is_column = |n: &str| {
            self.sheets
                .iter()
                .any(|t| t.cols.iter().any(|c| c.name == n))
        };
        let mut out = Vec::with_capacity(args.len());
        for (i, a) in args.iter().enumerate() {
            if i >= from
                && let ExprKind::Name(n) = &a.kind
                && !is_column(n)
                && let Some(items) = self.column_list(n)
            {
                out.extend(items);
            } else {
                out.push(a.clone());
            }
        }
        out
    }

    fn ensure_const(&mut self, i: usize) {
        if !matches!(self.const_state[i], St::Pending) {
            return;
        }
        let Some(ast) = self.ast else { return };
        self.const_state[i] = St::Busy(Ty::Any);
        let saved = (mem::take(&mut self.cur), mem::take(&mut self.deps));
        let decl = &ast.consts[self.consts[i].decl];
        let (node, ty) = match &decl.expr {
            // Names of columns of whichever sheet it is used on, so there
            // is nothing here to look them up in.
            Some(_) if self.column_list(&self.consts[i].name).is_some() => {
                (Node::error(decl.span), Ty::Any)
            }
            Some(e) => {
                let mut scope = Scope {
                    frames: Vec::new(),
                    own: false,
                    col: None,
                    group: None,
                };
                self.lower(e, &mut scope)
            }
            None => (Node::error(decl.span), Ty::Any),
        };
        self.const_out[i] = Some(node);
        self.const_state[i] = St::Done(ty);
        self.const_deps[i] = mem::replace(&mut self.deps, saved.1);
        let mut found = mem::replace(&mut self.cur, saved.0);
        self.done.append(&mut found);
    }

    /// Check where a note points: a sheet, a column, a row or a cell that
    /// the file has.
    fn check_note(&mut self, note: &crate::file::NoteDecl) {
        use crate::file::NoteTarget;
        let Some(target) = NoteTarget::parse(&note.target) else {
            self.err_help(
                note.span,
                format!("`{}` is not what a note can be about", note.target),
                "write =note[Sheet], =note[Sheet.Column], =note[Sheet[;3]] or =note[Sheet[Column;3]]",
            );
            return;
        };
        self.check_place(note.span, &target);
    }

    /// Warn of each link in a note that goes nowhere.
    fn check_links(&mut self, note: &crate::file::NoteDecl) {
        use crate::file::NoteTarget;
        let Some(body) = self
            .text
            .get(note.span.start as usize..note.span.end as usize)
        else {
            return;
        };
        for link in crate::file::note_links(body) {
            let at = |k: usize| note.span.start as usize + k;
            let span = Span::new(note.span.src, at(link.whole.start), at(link.whole.end));
            let written = &body[link.target.clone()];
            match NoteTarget::parse(written) {
                Some(target) if target.sheet().is_some() => self.check_place(span, &target),
                _ => self.err_help(
                    span,
                    format!("`#{written}` is not a place to link to"),
                    "write #Sheet, #Sheet.Column, #Sheet[;3] or #Sheet[Column;3]",
                ),
            }
        }
    }

    /// Report a target that names a sheet, column or row the file lacks.
    fn check_place(&mut self, span: Span, target: &crate::file::NoteTarget) {
        use crate::file::NoteTarget;
        let Some(sheet) = target.sheet() else { return };
        let Some(t) = self.sheets.iter().position(|t| t.name == sheet) else {
            let help = match closest(sheet, self.sheets.iter().map(|t| t.name.as_str())) {
                Some(near) => format!("did you mean `{near}`?"),
                None => "a note names a sheet or a view of the file".to_string(),
            };
            self.err_help(span, format!("there is no sheet `{sheet}`"), help);
            return;
        };
        let column = match target {
            NoteTarget::Column(_, c) | NoteTarget::Cell(_, c, _) => Some(c),
            _ => None,
        };
        if let Some(c) = column
            && !self.sheets[t].cols.iter().any(|x| x.name == *c)
        {
            let names = self.sheets[t].cols.iter().map(|x| x.name.as_str());
            let help = match closest(c, names) {
                Some(near) => format!("did you mean `{near}`?"),
                None => format!("`{sheet}` has no column `{c}`"),
            };
            self.err_help(span, format!("there is no column `{c}` in `{sheet}`"), help);
            return;
        }
        let row = match target {
            NoteTarget::Row(_, r) | NoteTarget::Cell(_, _, r) => Some(*r),
            _ => None,
        };
        // Only a sheet whose rows are in the file has a count to check.
        let plain = self.sheets[t].source.is_none()
            && !self.sheets[t].rowless
            && self.ast.is_some_and(|a| {
                a.sheets
                    .get(self.sheets[t].decl)
                    .is_some_and(|d| d.source.is_none() && d.formula.is_none())
            });
        if let (Some(r), true) = (row, plain) {
            let n = self.sheets[t].nrows;
            if r >= n {
                self.err_help(
                    span,
                    format!("`{sheet}` has no row {r}"),
                    format!("its rows are 0 to {}", n.saturating_sub(1)),
                );
            }
        }
    }

    /// Check a `plot`: its controls, and the sheet its `data` gives.
    fn ensure_plot(&mut self, decl: &crate::file::PlotDecl) {
        let saved = (mem::take(&mut self.cur), mem::take(&mut self.deps));
        let name = decl.name.clone();
        let taken = self.sheets.iter().any(|t| t.name == name)
            || self.consts.iter().any(|c| c.name == name)
            || self.plots.iter().any(|p| p.name == name);
        if taken {
            self.err_help(
                decl.span,
                format!("the name `{name}` is already used"),
                "a plot, a sheet and a constant each have a name of their own",
            );
        }
        let mut kind = None;
        let mut data: Option<(Node, Ty, Span)> = None;
        let (mut x, mut y, mut y2, mut title) = (None, Vec::new(), Vec::new(), None);
        let mut color: Option<(String, Span)> = None;
        let (mut width, mut height, mut k, mut bins) = (None, None, None, None);
        let mut levels = None;
        let mut map = String::new();
        let mut shade = true;
        let mut lines = true;
        let mut flags = [false; 2];
        let mut fit = "";
        let mut axis_flags = [(false, false); 4];
        let mut legend = None;
        let mut points = true;
        let mut palette = "";
        let mut seen: Vec<&str> = Vec::new();
        for c in &decl.controls {
            if !PLOT_KEYS.split(", ").any(|key| key == c.key) {
                self.err_help(
                    c.key_span,
                    format!("`{}` is not a control of a plot", c.key),
                    format!("the controls are {PLOT_KEYS}"),
                );
                continue;
            }
            if seen.contains(&c.key.as_str()) {
                self.err(c.key_span, format!("`{}` is given twice", c.key));
                continue;
            }
            seen.push(&c.key);
            if c.value.is_empty() {
                self.err(c.key_span, format!("`{}` has no value", c.key));
                continue;
            }
            match c.key.as_str() {
                "type" => {
                    if PLOT_KINDS.split(", ").any(|k| k == c.value) {
                        kind = Some(c.value.clone());
                    } else {
                        self.err_help(
                            c.value_span,
                            format!("`{}` is not a kind of plot", c.value),
                            format!("the types are {PLOT_KINDS}"),
                        );
                    }
                }
                "data" => {
                    if let Some(e) = &c.expr {
                        let mut scope = Scope {
                            frames: Vec::new(),
                            own: false,
                            col: None,
                            group: None,
                        };
                        let (node, ty) = self.lower(e, &mut scope);
                        data = Some((node, ty, c.value_span));
                    }
                }
                "x" => x = Some((c.value.clone(), c.value_span)),
                "color" => color = Some((c.value.clone(), c.value_span)),
                "y" | "y2" => {
                    let at = c.value_span.start;
                    let mut from = 0;
                    let list = if c.key == "y" { &mut y } else { &mut y2 };
                    for part in c.value.split(',') {
                        let lead = part.len() - part.trim_start().len();
                        let name = part.trim();
                        let a = at + (from + lead) as u32;
                        list.push((
                            name.to_string(),
                            Span::new(c.value_span.src, a as usize, a as usize + name.len()),
                        ));
                        from += part.len() + 1;
                    }
                }
                "title" => title = Some(c.value.trim_matches('"').to_string()),
                "width" | "height" => match c.value.parse::<u32>() {
                    Ok(n) if (100..=4000).contains(&n) => {
                        if c.key == "width" {
                            width = Some(n);
                        } else {
                            height = Some(n);
                        }
                    }
                    _ => self.err(
                        c.value_span,
                        format!("`{}` is a whole number of pixels, 100 to 4000", c.key),
                    ),
                },
                key if crate::file::PLOT_FLAGS.contains(&key) => match c.value.as_str() {
                    "true" | "false" => {
                        let on = c.value == "true";
                        match key {
                            "logx" => flags[0] = on,
                            "logy" => flags[1] = on,
                            "points" => points = on,
                            _ => legend = Some(on),
                        }
                    }
                    _ => self.err(c.value_span, format!("`{key}` is `true` or `false`")),
                },
                "shade" => match c.value.as_str() {
                    "true" => {}
                    "false" => shade = false,
                    "none" => (shade, lines) = (false, false),
                    _ => self.err(c.value_span, "`shade` is `true`, `false` or `none`"),
                },
                "palette" => match crate::file::PLOT_PALETTES.iter().find(|p| **p == c.value) {
                    Some(name) => palette = name,
                    None => self.err(
                        c.value_span,
                        format!("`palette` is {}", crate::file::PLOT_PALETTES.join(", ")),
                    ),
                },
                "fit" => match crate::file::fit_kind(&c.value) {
                    Some(kind) => fit = kind,
                    None => self.err(c.value_span, format!("`fit` is {}", crate::file::PLOT_FITS)),
                },
                key if crate::file::PLOT_AXIS_FLAGS.contains(&key) => {
                    match crate::file::axis_flag(&c.value) {
                        Some(on) => {
                            if let Some(at) =
                                crate::file::PLOT_AXIS_FLAGS.iter().position(|f| *f == key)
                            {
                                axis_flags[at] = on;
                            }
                        }
                        None => self.err(
                            c.value_span,
                            format!("`{key}` is `x`, `y`, `both` or `false`"),
                        ),
                    }
                }
                "map" => {
                    let words: Vec<&str> = c.value.split_whitespace().collect();
                    // One of each pair at most.
                    let fits = crate::file::PLOT_MAP
                        .iter()
                        .all(|pair| words.iter().filter(|w| pair.contains(w)).count() <= 1)
                        && words
                            .iter()
                            .all(|w| crate::file::PLOT_MAP.iter().any(|p| p.contains(w)));
                    if c.value == "false" {
                        map.clear();
                    } else if c.value == "true" {
                        map = "outline".to_string();
                    } else if fits && !words.is_empty() {
                        map = words.join(" ");
                    } else {
                        self.err(
                            c.value_span,
                            "`map` is `outline` or `detail`, then `color` or `mono` and `muted` or `sharp`, or `false`",
                        );
                    }
                }
                "bins" => match c.value.parse::<usize>() {
                    Ok(n) if (1..=200).contains(&n) => bins = Some(n),
                    _ => self.err(c.value_span, "`bins` is a whole number, 1 to 200"),
                },
                "levels" => match c.value.parse::<usize>() {
                    Ok(n) if (2..=30).contains(&n) => levels = Some(n),
                    _ => self.err(c.value_span, "`levels` is a whole number, 2 to 30"),
                },
                _ => match c.value.parse::<f64>() {
                    Ok(n) if n > 0.0 && n.is_finite() => k = Some(n),
                    _ => self.err(c.value_span, "`k` is a number above zero"),
                },
            }
        }
        if kind.is_none() && !seen.contains(&"type") {
            self.err_help(
                decl.span,
                format!("plot `{name}` needs a `type:`"),
                format!("write `type: line`; the types are {PLOT_KINDS}"),
            );
        }
        if !seen.contains(&"data") {
            self.err_help(
                decl.span,
                format!("plot `{name}` needs a `data:`"),
                "write the sheet to plot, such as `data: Readings`",
            );
        }
        // The sheet it gives, and the columns of it that are named.
        let mut shown = None;
        let mut parent = None;
        if let Some((_, ty, span)) = &data {
            match ty {
                Ty::Sheet(shape) => {
                    let names: Vec<String> = shape
                        .cols
                        .iter()
                        .filter_map(|&c| Some(self.sheets[shape.sheet].cols.get(c)?.name.clone()))
                        .collect();
                    // A view of a file that declares no columns has none to
                    // check against until the file is read: then they are
                    // the file's own.
                    let unread = names.is_empty() && self.sheets[shape.sheet].source.is_some();
                    let named = x
                        .iter()
                        .chain(y.iter())
                        .chain(y2.iter())
                        .chain(color.iter())
                        .filter(|_| !unread);
                    let mut bad = Vec::new();
                    for (n, at) in named {
                        if !names.contains(n) {
                            bad.push((n.clone(), *at));
                        }
                    }
                    for (n, at) in bad {
                        self.err_help(
                            at,
                            format!("`data` has no column `{n}`"),
                            format!("its columns are {}", names.join(", ")),
                        );
                    }
                    if let Some((n, at)) = &color {
                        let found = shape.cols.iter().copied().find(|&c| {
                            self.sheets[shape.sheet]
                                .cols
                                .get(c)
                                .is_some_and(|i| i.name == *n)
                        });
                        let ty = found.map(|c| self.col_type(shape.sheet, c));
                        if ty.is_some_and(|t| !matches!(t, S::Color | S::Any)) {
                            self.err_help(
                                *at,
                                format!("`color` needs a `Color` column, and `{n}` is not one"),
                                format!("declare it `{n} : Color`"),
                            );
                        }
                    }
                    if y.is_empty() && names.len() < 2 && !unread {
                        self.err(*span, "`data` has no column of values besides `x`");
                    }
                    shown = Some(());
                    parent = Some(shape.sheet);
                }
                Ty::Any => shown = Some(()),
                other => {
                    let d = other.describe();
                    self.err_help(
                        *span,
                        format!("`data` gives {d}, and a plot needs a sheet"),
                        "give a sheet, or a sheet piped through stages, such as `Readings |> select(Time, Value)`",
                    );
                }
            }
        }
        if let (Some((_, at)), Some(kind)) = (&color, &kind) {
            if !matches!(
                kind.as_str(),
                "scatter" | "bubble" | "bar" | "hbar" | "pie" | "donut"
            ) {
                self.err_help(
                    *at,
                    format!("a {kind} plot takes no `color`"),
                    "color scatter, bubble, bar, hbar, pie and donut",
                );
            }
            // A bubble's second column is its size.
            if y.len() + y2.len() > if kind == "bubble" { 2 } else { 1 } {
                self.err(*at, "`color:` needs one `y` column");
            }
        }
        let mut found = mem::replace(&mut self.cur, saved.0);
        self.done.append(&mut found);
        self.deps = saved.1;
        if let (Some(kind), Some((node, _, data_span)), Some(())) = (kind, data, shown) {
            self.plots.push(Plot {
                name,
                span: decl.span,
                kind,
                data: node,
                data_span,
                x: x.map(|(n, _)| n),
                y: y.into_iter().map(|(n, _)| n).collect(),
                y2: y2.into_iter().map(|(n, _)| n).collect(),
                color: color.map(|(n, _)| n),
                title,
                width,
                height,
                k,
                bins,
                levels,
                map,
                shade,
                lines,
                labels: axis_flags[0],
                ticks: axis_flags[1],
                units: axis_flags[2],
                origin: axis_flags[3],
                logx: flags[0],
                logy: flags[1],
                fit: fit.to_string(),
                legend,
                points,
                palette: palette.to_string(),
                sheet: parent,
            });
        }
    }

    /// Lower the expression of a sheet computed from one. A view is a
    /// sheet-valued expression with no row around it, so this is
    /// [`Checker::ensure_const`] with a shape it insists on.
    fn ensure_view(&mut self, t: usize) {
        if !matches!(self.view_state[t], St::Pending) {
            return;
        }
        let Some(ast) = self.ast else { return };
        self.view_state[t] = St::Busy(Ty::Any);
        let saved = (mem::take(&mut self.cur), mem::take(&mut self.deps));
        let decl = &ast.sheets[self.sheets[t].decl];
        let Some(formula) = decl.formula.as_ref() else {
            self.view_state[t] = St::Done(Ty::Any);
            return;
        };
        let made = formula.expr.as_ref().and_then(|e| {
            if let Some((base, keys, aggs, apply, roll)) = grouped(e) {
                let made = self.lower_group(t, base, keys, aggs, apply, e.span);
                // A rollup is a grouping with heads and summaries between.
                self.rollup_out[t] = roll && !apply && self.group_out[t].is_some();
                Some(made)
            } else if let ExprKind::Call(name, _, args) = &e.kind
                && name == "join"
            {
                Some(self.lower_join(t, args, e.span))
            } else {
                None
            }
        });
        if let Some((node, ty)) = made {
            self.view_out[t] = Some(node);
            self.view_state[t] = St::Done(ty);
            self.view_deps[t] = mem::replace(&mut self.deps, saved.1);
            let mut found = mem::replace(&mut self.cur, saved.0);
            self.done.append(&mut found);
            return;
        }
        let (node, ty) = match &formula.expr {
            Some(e) => {
                let mut scope = Scope {
                    frames: Vec::new(),
                    own: false,
                    col: None,
                    group: None,
                };
                self.lower(e, &mut scope)
            }
            None => (Node::error(formula.expr_span), Ty::Any),
        };
        // Only a sheet can be a sheet. A column, a number and a range are
        // the three that will be tried.
        let ty = match &ty {
            Ty::Sheet(_) | Ty::Any => ty,
            other => {
                if !matches!(node.kind, Ir::Error) {
                    self.err_help(
                        formula.expr_span,
                        format!(
                            "sheet `{}` is computed from {}, and a sheet needs a sheet",
                            decl.name,
                            other.describe()
                        ),
                        "a sheet comes of a sheet and the stages over one, such as `Sales |> head(3)`",
                    );
                }
                Ty::Any
            }
        };
        // Its columns, each the source sheet's at the place the view keeps
        // it. Made here rather than in `finish` so that a sheet calculated
        // from this one sees them (D91).
        if let Ty::Sheet(shape) = &ty {
            let shape = shape.clone();
            for &c in shape.cols.iter() {
                let Some(from) = self.sheets[shape.sheet].cols.get(c) else {
                    continue;
                };
                let (name, span) = (from.name.clone(), from.span);
                let ty = self.col_type(shape.sheet, c);
                self.origin
                    .insert((t, self.sheets[t].cols.len()), (shape.sheet, c));
                self.sheets[t].cols.push(ColInfo {
                    name,
                    span,
                    declared: None,
                    src: ColSrc::Done,
                    from: None,
                });
                self.col_state[t].push(St::Done(ty));
                self.col_out[t].push(Some(ColKind::View(c)));
                self.col_deps[t].push(Vec::new());
            }
        }
        self.view_out[t] = Some(node);
        self.view_state[t] = St::Done(ty);
        self.view_deps[t] = mem::replace(&mut self.deps, saved.1);
        let mut found = mem::replace(&mut self.cur, saved.0);
        self.done.append(&mut found);
    }

    /// Lower a sheet computed by `Base |> group_by(Keys) |> agg(Aggregates)`:
    /// the key columns, borrowed from the base as a view's are, then one
    /// column for each aggregate. The node given back is the base's, which
    /// the engine groups (D81, D82).
    fn lower_group(
        &mut self,
        t: usize,
        base: &Expr,
        keys: &[Expr],
        aggs: &[Expr],
        apply: bool,
        span: Span,
    ) -> (Node, Ty) {
        let usage = if apply {
            "Sales |> group_by(Region) |> apply(Worth)"
        } else {
            "Sales |> group_by(Region) |> agg(Revenue.sum())"
        };
        let stage = if apply { "apply" } else { "agg" };
        let keys = &self.spliced(keys, 0)[..];
        let mut scope = Scope {
            frames: Vec::new(),
            own: false,
            col: None,
            group: None,
        };
        let (node, ty) = self.lower(base, &mut scope);
        let shape = match ty {
            Ty::Sheet(shape) => shape,
            Ty::Any => return (node, Ty::Any),
            other => {
                if !matches!(node.kind, Ir::Error) {
                    self.err(
                        base.span,
                        format!("`group_by` needs a sheet, but this is {}", other.describe()),
                    );
                }
                return (Node::error(span), Ty::Any);
            }
        };
        if keys.is_empty() {
            self.err_help(
                span,
                "`group_by` needs a column to group the rows by",
                format!("usage: `{usage}`"),
            );
            return (Node::error(span), Ty::Any);
        }
        if aggs.is_empty() {
            self.err_help(
                span,
                if apply {
                    "`apply` needs a function to call on each group".to_string()
                } else {
                    "`agg` needs an aggregate to work out for each group".to_string()
                },
                format!("usage: `{usage}`"),
            );
            return (Node::error(span), Ty::Any);
        }
        if apply && aggs.len() != 1 {
            self.err_help(
                span,
                "`apply` takes the name of one function",
                format!("usage: `{usage}`"),
            );
            return (Node::error(span), Ty::Any);
        }
        let base_node = node.clone();
        let mut names: Vec<(String, Span)> = Vec::new();
        let mut key_cols = Vec::new();
        for k in keys {
            let ExprKind::Name(name) = &k.kind else {
                self.err(k.span, "`group_by` takes column names");
                return (Node::error(span), Ty::Any);
            };
            let Some(c) = self.col_in(&shape, name) else {
                self.no_column(&shape, name, k.span);
                return (Node::error(span), Ty::Any);
            };
            self.col_refs.push((k.span, shape.sheet, c));
            self.deps
                .push((DepNode::Col(shape.sheet, c), DepKind::Whole));
            key_cols.push(c);
            names.push((name.clone(), k.span));
        }
        let mut columns = Vec::new();
        let mut origins: Vec<Option<(usize, usize)>> = Vec::new();
        for &c in &key_cols {
            origins.push(Some((shape.sheet, c)));
            let from_span = self.sheets[shape.sheet].cols[c].span;
            let ty = self.col_type(shape.sheet, c);
            columns.push((
                self.sheets[shape.sheet].cols[c].name.clone(),
                from_span,
                ty,
                ColKind::View(c),
            ));
        }
        for a in aggs {
            let (given, e) = match &a.kind {
                ExprKind::Named(name, name_span, e) => (Some((name.clone(), *name_span)), &**e),
                _ => (None, a),
            };
            // `apply` calls a function of one sheet on each group's rows;
            // `agg` works an aggregate out over them.
            let (mut node, ty, derived) = if apply {
                let ExprKind::Name(fname) = &e.kind else {
                    self.err_help(
                        e.span,
                        "`apply` takes the name of a function",
                        format!("usage: `{usage}`"),
                    );
                    return (Node::error(span), Ty::Any);
                };
                let Some(f) = self.funcs.iter().position(|f| &f.name == fname) else {
                    self.err_help(
                        e.span,
                        format!(
                            "`apply` needs a function the file defines, and there is no `{fname}`"
                        ),
                        "define it with `fn Name(rows) = …`",
                    );
                    return (Node::error(span), Ty::Any);
                };
                if self.funcs[f].params.len() != 1 {
                    self.err_help(
                        e.span,
                        format!(
                            "`apply` calls `{fname}` with the rows of one group, so it takes one argument, not {}",
                            self.funcs[f].params.len()
                        ),
                        format!("usage: `{}`", self.funcs[f].usage()),
                    );
                    return (Node::error(span), Ty::Any);
                }
                let rows = (Node::new(Ir::GroupSheet, e.span), Ty::Sheet(shape.clone()));
                let (node, ty) = self.apply_nodes(f, e.span, vec![rows], e.span);
                if matches!(node.kind, Ir::Error) {
                    return (Node::error(span), Ty::Any);
                }
                (node, ty, Some(fname.clone()))
            } else {
                let mut scope = Scope {
                    frames: Vec::new(),
                    own: false,
                    col: None,
                    group: Some(shape.clone()),
                };
                let (node, ty) = self.lower(e, &mut scope);
                (node, ty, derived_name(e))
            };
            let mut formatted = None;
            if !apply && matches!(ty, Ty::Scalar(_)) {
                node = match self.column_fmt(e, node) {
                    Ok((value, of, format)) => {
                        formatted = Some((of, format));
                        value
                    }
                    Err(node) => node,
                };
            }
            let s = match ty {
                _ if formatted.is_some() => formatted.as_ref().map_or(S::Any, |f| f.0),
                Ty::Scalar(s) => s,
                Ty::Any => S::Any,
                // The mistake a reader makes first: a column where its
                // aggregate was meant.
                // A function that gives rows of the sheet it is called on
                // makes those rows, with the keys read through the source.
                Ty::Sheet(rows) if apply => {
                    let other = rows.sheet != shape.sheet;
                    for &c in rows.cols.iter() {
                        if let Some((clash, _)) = names
                            .iter()
                            .find(|(n, _)| *n == self.sheets[rows.sheet].cols[c].name)
                        {
                            self.err_help(
                                e.span,
                                format!(
                                    "the function gives a column `{clash}`, which is also a key"
                                ),
                                "leave it out of the function's sheet, for example with `select`",
                            );
                            return (Node::error(span), Ty::Any);
                        }
                    }
                    let cols: Vec<usize> =
                        key_cols.iter().chain(rows.cols.iter()).copied().collect();
                    for (at, &c) in cols.iter().enumerate() {
                        // The keys are the grouped sheet's; the function's
                        // columns are its own sheet's, read at the row each
                        // result row pairs with where that is another sheet.
                        let (from_sheet, kind) = if at < key_cols.len() {
                            (shape.sheet, ColKind::View(c))
                        } else if other {
                            self.deps
                                .push((DepNode::Col(rows.sheet, c), DepKind::Whole));
                            (rows.sheet, ColKind::Joined(c))
                        } else {
                            (shape.sheet, ColKind::View(c))
                        };
                        let from = &self.sheets[from_sheet].cols[c];
                        let (name, from_span) = (from.name.clone(), from.span);
                        let ty = self.col_type(from_sheet, c);
                        self.origin
                            .insert((t, self.sheets[t].cols.len()), (from_sheet, c));
                        self.sheets[t].cols.push(ColInfo {
                            name,
                            span: from_span,
                            declared: None,
                            src: ColSrc::Done,
                            from: None,
                        });
                        self.col_state[t].push(St::Done(ty));
                        self.col_out[t].push(Some(kind));
                        self.col_deps[t].push(Vec::new());
                    }
                    self.paired_out[t] = other;
                    let out = SheetTy {
                        sheet: shape.sheet,
                        cols: Rc::new(if other {
                            key_cols.clone()
                        } else {
                            cols.clone()
                        }),
                        rows: None,
                        kind: shape.kind,
                    };
                    let node = Node::new(
                        Ir::GroupApply {
                            base: Box::new(base_node),
                            keys: key_cols,
                            body: Box::new(node),
                            cols,
                            other: other.then_some(rows.sheet),
                        },
                        span,
                    );
                    return (node, Ty::Sheet(out));
                }
                // A column is one value a group where it has one row, as a
                // cell's is.
                Ty::Vector(s, _) if apply => {
                    node = Node::new(Ir::Single(Box::new(node)), e.span);
                    s
                }
                Ty::Vector(..) => {
                    self.err_help(
                        e.span,
                        "in `agg` a column is the rows of one group, so it needs an aggregate",
                        format!(
                            "for example `{}.sum()` or `{}.mean()`",
                            source_text(e),
                            source_text(e)
                        ),
                    );
                    return (Node::error(span), Ty::Any);
                }
                other => {
                    self.err(
                        e.span,
                        format!(
                            "an aggregate gives one value a group, but this is {}",
                            other.describe()
                        ),
                    );
                    return (Node::error(span), Ty::Any);
                }
            };
            let Some((name, name_span)) = given.or_else(|| derived.map(|n| (n, e.span))) else {
                self.err_help(
                    a.span,
                    "this aggregate needs a name for its column",
                    "name it with `:=`, for example `agg(Total := (Price * Qty).sum())`",
                );
                return (Node::error(span), Ty::Any);
            };
            if names.iter().any(|(n, _)| *n == name) {
                self.err_help(
                    a.span,
                    format!("`{stage}` makes two columns named `{name}`"),
                    format!("name one of them with `:=`, for example `{stage}(Other := …)`"),
                );
                return (Node::error(span), Ty::Any);
            }
            names.push((name.clone(), name_span));
            if let Some((_, format)) = formatted {
                // The columns go in after the loop, in this order.
                let at = (t, self.sheets[t].cols.len() + columns.len());
                self.fmt_formats.insert(at, format);
            }
            columns.push((name, name_span, s, ColKind::Agg(node)));
            origins.push(None);
        }
        for (at, (name, span, ty, kind)) in columns.into_iter().enumerate() {
            if let Some(from) = origins[at] {
                self.origin.insert((t, self.sheets[t].cols.len()), from);
            }
            self.sheets[t].cols.push(ColInfo {
                name,
                span,
                declared: None,
                src: ColSrc::Done,
                from: None,
            });
            self.col_state[t].push(St::Done(ty));
            self.col_out[t].push(Some(kind));
            self.col_deps[t].push(Vec::new());
        }
        self.group_out[t] = Some(key_cols);
        (node, Ty::Sheet(shape))
    }

    /// Lower a sheet computed by `Left |> join(Right, Keys, left)`: the left
    /// sheet's columns, borrowed as a view's are, then the right sheet's
    /// other than its keys, a name the left already has taking `_right`
    /// after it as Polars' does. The node given back is the left sheet's,
    /// and what it is joined to is kept for the engine (D85).
    fn lower_join(&mut self, t: usize, args: &[Expr], span: Span) -> (Node, Ty) {
        let args = &self.spliced(args, 2)[..];
        let usage = "=sheet Both := Sales |> join(Targets, Month, left)";
        let fail = |ck: &mut Checker, at: Span, why: &str| {
            ck.err_help(at, why.to_string(), format!("usage: `{usage}`"));
            (Node::error(span), Ty::Any)
        };
        if args.len() < 3 {
            return fail(
                self,
                span,
                "`join` needs a sheet, a sheet to join it to and a key column",
            );
        }
        let mut scope = Scope {
            frames: Vec::new(),
            own: false,
            col: None,
            group: None,
        };
        let (node, lty) = self.lower(&args[0], &mut scope);
        let (right, rty) = self.lower(&args[1], &mut scope);
        let (lshape, rshape) = match (lty, rty) {
            (Ty::Sheet(l), Ty::Sheet(r)) => (l, r),
            (Ty::Any, _) | (_, Ty::Any) => return (Node::error(span), Ty::Any),
            (Ty::Sheet(_), other) => {
                if !matches!(right.kind, Ir::Error) {
                    self.err(
                        args[1].span,
                        format!(
                            "`join` joins a sheet to a sheet, but this is {}",
                            other.describe()
                        ),
                    );
                }
                return (Node::error(span), Ty::Any);
            }
            (other, _) => {
                if !matches!(node.kind, Ir::Error) {
                    self.err(
                        args[0].span,
                        format!("`join` needs a sheet, but this is {}", other.describe()),
                    );
                }
                return (Node::error(span), Ty::Any);
            }
        };
        // The kind of join, a bare word in the last place (D84): a key
        // column of that name is looked for first.
        let mut keys = &args[2..];
        let mut left = false;
        if let Some(last) = keys.last()
            && let ExprKind::Name(word) = &last.kind
            && matches!(word.as_str(), "inner" | "left")
            && (self.col_in(&lshape, word).is_none() || self.col_in(&rshape, word).is_none())
        {
            left = word == "left";
            keys = &keys[..keys.len() - 1];
        }
        if keys.is_empty() {
            return fail(self, span, "`join` needs a key column to join the rows on");
        }
        let (mut left_keys, mut right_keys) = (Vec::new(), Vec::new());
        for k in keys {
            let ExprKind::Name(name) = &k.kind else {
                self.err(k.span, "`join` takes the names of key columns");
                return (Node::error(span), Ty::Any);
            };
            let Some(lc) = self.col_in(&lshape, name) else {
                self.no_column(&lshape, name, k.span);
                return (Node::error(span), Ty::Any);
            };
            let Some(rc) = self.col_in(&rshape, name) else {
                self.no_column(&rshape, name, k.span);
                return (Node::error(span), Ty::Any);
            };
            self.col_refs.push((k.span, lshape.sheet, lc));
            self.col_refs.push((k.span, rshape.sheet, rc));
            self.deps
                .push((DepNode::Col(lshape.sheet, lc), DepKind::Whole));
            self.deps
                .push((DepNode::Col(rshape.sheet, rc), DepKind::Whole));
            left_keys.push(lc);
            right_keys.push(rc);
        }
        let mut columns: Vec<(String, Span, S, ColKind)> = Vec::new();
        let mut origins: Vec<(usize, usize)> = Vec::new();
        for &c in lshape.cols.iter() {
            origins.push((lshape.sheet, c));
            let from = &self.sheets[lshape.sheet].cols[c];
            let (name, from_span) = (from.name.clone(), from.span);
            let ty = self.col_type(lshape.sheet, c);
            columns.push((name, from_span, ty, ColKind::View(c)));
        }
        for &c in rshape.cols.iter() {
            if right_keys.contains(&c) {
                continue;
            }
            let from = &self.sheets[rshape.sheet].cols[c];
            let (mut name, from_span) = (from.name.clone(), from.span);
            if columns.iter().any(|col| col.0 == name) {
                name = format!("{name}_right");
                if columns.iter().any(|col| col.0 == name) {
                    self.err_help(
                        args[1].span,
                        format!("`join` makes two columns named `{name}`"),
                        "select the columns to keep before the join, so that no two are named alike",
                    );
                    return (Node::error(span), Ty::Any);
                }
            }
            self.deps
                .push((DepNode::Col(rshape.sheet, c), DepKind::Whole));
            let ty = self.col_type(rshape.sheet, c);
            columns.push((name, from_span, ty, ColKind::Joined(c)));
            origins.push((rshape.sheet, c));
        }
        for (at, (name, span, ty, kind)) in columns.into_iter().enumerate() {
            self.origin
                .insert((t, self.sheets[t].cols.len()), origins[at]);
            self.sheets[t].cols.push(ColInfo {
                name,
                span,
                declared: None,
                src: ColSrc::Done,
                from: None,
            });
            self.col_state[t].push(St::Done(ty));
            self.col_out[t].push(Some(kind));
            self.col_deps[t].push(Vec::new());
        }
        self.join_out[t] = Some(Join {
            right,
            left_keys,
            right_keys,
            left,
        });
        (node, Ty::Sheet(lshape))
    }

    fn ensure_col(&mut self, t: usize, c: usize) {
        if !matches!(self.col_state[t][c], St::Pending) {
            return;
        }
        let Some(ast) = self.ast else { return };
        let decl = &ast.sheets[self.sheets[t].decl];
        let declared = self.sheets[t].cols[c].declared;
        let saved = (mem::take(&mut self.cur), mem::take(&mut self.deps));

        let (kind, ty) = match self.sheets[t].cols[c].src {
            ColSrc::Done => unreachable!("a checked program has no pending columns"),
            ColSrc::Computed(k) => {
                self.col_state[t][c] = St::Busy(declared.unwrap_or(S::Any));
                let cd = &decl.computed[k];
                match &cd.expr {
                    Some(e) => {
                        let (mut node, mut s) = self.lower_cell(e, t, c, true);
                        // A declared column keeps its type and format.
                        if declared.is_none() {
                            node = match self.column_fmt(e, node) {
                                Ok((value, of, format)) => {
                                    s = of;
                                    self.fmt_formats.insert((t, c), format);
                                    value
                                }
                                Err(node) => node,
                            };
                        }
                        let before = self.cur.len();
                        let s = self.fit_declared(s, declared, e.span, &cd.name);
                        // A result the column does not hold is not shown.
                        if self.cur.len() > before {
                            node = Node::error(e.span);
                        }
                        (ColKind::Computed(node), s)
                    }
                    None => (
                        ColKind::Computed(Node::error(cd.span)),
                        declared.unwrap_or(S::Any),
                    ),
                }
            }
            ColSrc::Frame => {
                // The rows are not in the text. The type is the declared one,
                // and the cells arrive when the source is read.
                (ColKind::Frame, declared.unwrap_or(S::Any))
            }
            ColSrc::Data(h) => {
                // A column of quantities holds them in its unit: the one its
                // format names, or the preferred unit of its type (D233).
                let column_unit = match declared {
                    Some(S::Quantity(id)) => decl
                        .schema
                        .iter()
                        .find(|l| l.name == self.sheets[t].cols[c].name)
                        .and_then(|l| match &l.format {
                            Some(Format::Quantity(q)) => q.unit.clone(),
                            _ => None,
                        })
                        .or_else(|| crate::units::preferred(id)),
                    _ => None,
                };
                // A column of pence or cents reads a bare number as a hundredth.
                let bare_scale = match declared {
                    Some(S::Quantity(_)) => decl
                        .schema
                        .iter()
                        .find(|l| l.name == self.sheets[t].cols[c].name)
                        .and_then(|l| match &l.format {
                            Some(Format::Quantity(q)) => q.number.and_then(|n| n.sub),
                            _ => None,
                        })
                        .map_or(1.0, |_| 0.01),
                    _ => 1.0,
                };
                // A column of booleans also reads its own two symbols.
                let symbols = match declared {
                    Some(S::Boolean) => decl
                        .schema
                        .iter()
                        .find(|l| l.name == self.sheets[t].cols[c].name)
                        .and_then(|l| match &l.format {
                            Some(Format::Boolean(b)) => Some((b.yes, b.no)),
                            _ => None,
                        }),
                    _ => None,
                };
                // Literal cells first, so that formulas in the column that
                // read the column see its literal type.
                let mut cells = Vec::with_capacity(decl.rows.len());
                let mut formulas = Vec::new();
                let mut inferred: Option<S> = None;
                let mut widen = |s: S| {
                    inferred = Some(match inferred {
                        None => s,
                        Some(prev) => prev.join(s).unwrap_or(S::Any),
                    });
                };
                for (r, row) in decl.rows.iter().enumerate() {
                    let cell = &row[h];
                    if cell.text.is_empty() {
                        cells.push(Cell::Empty);
                    } else if cell.text.starts_with('=') {
                        formulas.push(r);
                        cells.push(Cell::Invalid);
                    } else {
                        match self.literal_cell(
                            &cell.text,
                            cell.span,
                            declared,
                            column_unit.as_ref(),
                            bare_scale,
                            symbols,
                        ) {
                            Some(lit) => {
                                widen(lit_type(&lit));
                                cells.push(match lit {
                                    // In quotes it is text as it is.
                                    Lit::String(s) if !quoted(&cell.text) => Cell::Markdown(s),
                                    lit => Cell::Lit(lit),
                                });
                            }
                            None => cells.push(Cell::Invalid),
                        }
                    }
                }
                self.col_state[t][c] = St::Busy(declared.or(inferred).unwrap_or(S::Any));
                let name = self.sheets[t].cols[c].name.clone();
                for r in formulas {
                    let cell = &decl.rows[r][h];
                    let at = cell.span.start as usize + 1;
                    match parse_expr(&cell.text[1..], self.src, at) {
                        Ok(e) => {
                            let mark = self.deps.len();
                            let (mut node, s) = self.lower_cell(&e, t, c, false);
                            self.pin_rows(mark, t, c);
                            if declared.is_some() {
                                let before = self.cur.len();
                                self.fit_declared(s, declared, e.span, &name);
                                if self.cur.len() > before {
                                    node = Node::error(e.span);
                                }
                            } else if s != S::Any || inferred.is_none() {
                                inferred = Some(match inferred {
                                    None => s,
                                    Some(prev) => prev.join(s).unwrap_or(S::Any),
                                });
                            }
                            cells[r] = Cell::Formula(node);
                        }
                        Err(d) => self.cur.push(d),
                    }
                }
                // A column of times left to its cells, one of them written as a
                // clock, is shown as clocks.
                let time = siquant::Dim::of(siquant::Base::Time);
                if declared.is_none()
                    && matches!(inferred, Some(S::Quantity(_)))
                    && cells.iter().all(|cell| match cell {
                        Cell::Lit(Lit::Quantity(_, _, u)) => u.dims() == time,
                        Cell::Lit(_) | Cell::Markdown(_) => false,
                        _ => true,
                    })
                    && decl
                        .rows
                        .iter()
                        .any(|row| crate::duration::writes_clock(&row[h].text))
                {
                    self.clock_cells.insert((t, c));
                }
                (
                    ColKind::Data(cells),
                    declared.or(inferred).unwrap_or(S::Any),
                )
            }
        };

        self.col_out[t][c] = Some(kind);
        self.col_state[t][c] = St::Done(ty);
        self.col_deps[t][c] = mem::replace(&mut self.deps, saved.1);
        let mut found = mem::replace(&mut self.cur, saved.0);
        self.done.append(&mut found);
    }

    /// Check the body of a function on its own, for what is wrong with it
    /// whatever it is called with. Nothing is kept: each call checks it again.
    fn check_func(&mut self, f: usize) {
        let Some(body) = self.funcs[f].body.clone() else {
            return;
        };
        let saved = (mem::take(&mut self.cur), mem::take(&mut self.deps));
        let params = self.funcs[f]
            .params
            .iter()
            .map(|p| (p.clone(), None))
            .collect();
        let outer = mem::replace(&mut self.params, params);
        self.calling.push(f);
        let mut scope = Scope {
            frames: Vec::new(),
            own: false,
            col: None,
            group: None,
        };
        self.lower(&body, &mut scope);
        self.calling.pop();
        self.params = outer;
        self.deps = saved.1;
        let mut found = mem::replace(&mut self.cur, saved.0);
        self.done.append(&mut found);
    }

    /// A call of function `f`: its body, checked for these arguments. What
    /// is wrong inside the body is reported at the call.
    fn apply(
        &mut self,
        f: usize,
        name_span: Span,
        args: &[Expr],
        span: Span,
        sc: &mut Scope,
    ) -> (Node, Ty) {
        let fail = (Node::error(span), Ty::Any);
        let func = self.funcs[f].clone();
        if args.len() != func.params.len() {
            let want = func.params.len();
            self.err_help(
                span,
                format!(
                    "`{}` takes {want} argument{}, found {}",
                    func.name,
                    if want == 1 { "" } else { "s" },
                    args.len()
                ),
                format!("usage: `{}`", func.usage()),
            );
            return fail;
        }
        if self.calling.contains(&f) {
            self.err_help(
                name_span,
                format!("function `{}` calls itself", func.name),
                "a function cannot be defined in terms of itself",
            );
            return fail;
        }
        let lowered: Vec<(Node, Ty)> = args.iter().map(|arg| self.lower(arg, sc)).collect();
        self.apply_nodes(f, name_span, lowered, span)
    }

    /// A call of function `f` with arguments already lowered: its body,
    /// checked for them. What is wrong inside the body is reported at the
    /// call.
    fn apply_nodes(
        &mut self,
        f: usize,
        name_span: Span,
        args: Vec<(Node, Ty)>,
        span: Span,
    ) -> (Node, Ty) {
        let fail = (Node::error(span), Ty::Any);
        let func = self.funcs[f].clone();
        let mut nodes = Vec::new();
        let mut params = Vec::new();
        for ((node, ty), param) in args.into_iter().zip(&func.params) {
            // An argument that failed to check is unknown to the body.
            let known = !matches!(node.kind, Ir::Error);
            params.push((param.clone(), known.then_some(ty)));
            nodes.push(node);
        }
        // The definition already carries the complaint.
        let Some(body) = func.body else { return fail };

        let outer = mem::replace(&mut self.params, params);
        let reported = mem::take(&mut self.cur);
        self.calling.push(f);
        let mut scope = Scope {
            frames: Vec::new(),
            own: false,
            col: None,
            group: None,
        };
        let (body, ty) = self.lower(&body, &mut scope);
        self.calling.pop();
        self.params = outer;
        let inside = mem::replace(&mut self.cur, reported);
        for d in &inside {
            let mut at = Diagnostic::new(name_span, format!("in `{}`: {}", func.name, d.message));
            at.help = d.help.clone();
            if !self
                .cur
                .iter()
                .any(|x| x.span == at.span && x.message == at.message)
            {
                self.cur.push(at);
            }
        }
        if !inside.is_empty() {
            return fail;
        }
        (
            Node::new(
                Ir::Apply {
                    name: func.name,
                    args: nodes,
                    body: Box::new(body),
                },
                span,
            ),
            ty,
        )
    }

    /// A cell of column `c` of sheet `t` is one row, so its own row and any
    /// offset from it, among the dependencies from `mark` on, are rows fixed
    /// in place: `*-3` in one cell and `*+2` in another make no cycle of
    /// their columns. A cell that does read itself is found when it is
    /// calculated, but for `*` of its own column, which is plain here.
    fn pin_rows(&mut self, mark: usize, t: usize, c: usize) {
        for (to, kind) in &mut self.deps[mark..] {
            match *kind {
                DepKind::Fwd => self.cells_forward.push((t, c)),
                DepKind::Back => {}
                DepKind::Same if *to != DepNode::Col(t, c) => {}
                _ => continue,
            }
            *kind = DepKind::Fixed;
        }
    }

    /// Lower an expression that produces one cell of sheet `t`; `whole`
    /// for a computed column's formula, which may give the whole column
    /// instead: a vector or a range that reads no row of its own.
    fn lower_cell(&mut self, e: &Expr, t: usize, c: usize, whole: bool) -> (Node, S) {
        let mut scope = Scope {
            frames: vec![t],
            own: true,
            col: Some(c),
            group: None,
        };
        let (node, ty) = self.lower(e, &mut scope);
        match ty {
            Ty::Scalar(s) => (node, s),
            Ty::Any => (node, S::Any),
            Ty::Vector(s, _) if whole && !crate::ir::reads_row(&node, 0) => {
                let span = node.span;
                (Node::new(Ir::Fill(Box::new(node)), span), s)
            }
            Ty::Range if whole && !crate::ir::reads_row(&node, 0) => {
                let span = node.span;
                (Node::new(Ir::Fill(Box::new(node)), span), S::Int)
            }
            Ty::Vector(s, _) => {
                let span = node.span;
                (Node::new(Ir::Single(Box::new(node)), span), s)
            }
            other => {
                self.err_help(
                    e.span,
                    format!("a cell holds one value, but this is {}", other.describe()),
                    "select one column and aggregate it, for example `.Revenue.sum()`",
                );
                (Node::error(e.span), S::Any)
            }
        }
    }

    /// A date `n` units on: months and years step by months, and weeks and
    /// days by days.
    fn lower_duration(
        &mut self,
        base: &Expr,
        n: i64,
        unit: &str,
        span: Span,
        sc: &mut Scope,
    ) -> (Node, Ty) {
        let (node, ty) = self.lower(base, sc);
        let dated = |s: S| matches!(s, S::Any | S::Date | S::Datetime);
        let out = match ty {
            Ty::Any => Ty::Any,
            Ty::Scalar(s) if dated(s) => Ty::Scalar(s),
            Ty::Vector(s, k) if dated(s) => Ty::Vector(s, k),
            other => {
                self.err_help(
                    span,
                    format!(
                        "`{n}.{unit}` belongs next to a date, found {}",
                        other.describe()
                    ),
                    "a date plus a plain number is that many days later",
                );
                return (Node::error(span), Ty::Any);
            }
        };
        let int = |n: i64| Node::new(Ir::Lit(Lit::Int(n, Base::Dec)), span);
        let node = match unit {
            "month" => Node::new(Ir::Call(Func::AddMonths, vec![node, int(n)]), span),
            "year" => Node::new(Ir::Call(Func::AddMonths, vec![node, int(n * 12)]), span),
            "week" => Node::new(
                Ir::Binary(BinOp::Add, Box::new(node), Box::new(int(n * 7))),
                span,
            ),
            _ => Node::new(
                Ir::Binary(BinOp::Add, Box::new(node), Box::new(int(n))),
                span,
            ),
        };
        (node, out)
    }

    /// `$-n` as the index it stands for: this column, `n` rows back. The
    /// rest of checking then sees an ordinary read of an earlier row.
    fn back_ref(&mut self, n: u32, span: Span, sc: &Scope) -> Option<Expr> {
        let Some(c) = sc.col.filter(|_| sc.own && !sc.frames.is_empty()) else {
            self.err_help(
                span,
                "`$-1` needs a column to count back in",
                "a back-reference belongs in a sequence that fills a column, such as `0, 1, $-1 + $-2 ... Inf`",
            );
            return None;
        };
        let name = self.sheets[sc.frames[0]].cols[c].name.clone();
        let at = |kind| Expr { kind, span };
        Some(at(ExprKind::Index(
            Box::new(at(ExprKind::Own)),
            vec![
                Some(at(ExprKind::Name(name))),
                Some(at(ExprKind::Binary(
                    BinOp::Sub,
                    Box::new(at(ExprKind::Cursor)),
                    Box::new(at(ExprKind::Lit(Lit::Int(n as i64, Base::Dec)))),
                ))),
            ],
        )))
    }

    /// A sequence, `seeds ... limit`, as the column it fills: the seeds for
    /// the first rows, then the rule for the rest, stopping at the limit.
    fn lower_seq(
        &mut self,
        seeds: &[Expr],
        rule: &Option<Box<Expr>>,
        limit: &Expr,
        span: Span,
        sc: &mut Scope,
    ) -> (Node, Ty) {
        let fail = (Node::error(span), Ty::Any);
        if sc.col.is_none() || !sc.own || sc.frames.is_empty() {
            self.err_help(
                span,
                "a sequence fills a column",
                "write it as a computed column, such as `Double := 1, 2, 4 ... Inf`",
            );
            return fail;
        }
        if seeds.is_empty() {
            self.err_help(
                span,
                "a sequence needs a term to start from",
                "give its first terms before the rule, such as `0, 1, $-1 + $-2 ... Inf`",
            );
            return fail;
        }
        let (rule_node, rule_ty) = match rule {
            Some(r) => self.lower(r, sc),
            None => match self.infer_rule(seeds, span) {
                Some(Rule::By(e)) => self.lower(&e, sc),
                Some(Rule::Monthly { first, step, on }) => {
                    let from = Node::new(Ir::Lit(Lit::Date(first)), span);
                    let on_months = Node::new(
                        Ir::Binary(
                            BinOp::Mul,
                            Box::new(Node::new(Ir::RowIndex { depth: 0 }, span)),
                            Box::new(Node::new(Ir::Lit(Lit::Int(step, Base::Dec)), span)),
                        ),
                        span,
                    );
                    let day = Node::new(Ir::Lit(Lit::Int(on, Base::Dec)), span);
                    (
                        Node::new(Ir::Call(Func::AddMonths, vec![from, on_months, day]), span),
                        Ty::Scalar(S::Date),
                    )
                }
                Some(Rule::Named(kind, step)) => {
                    let Some(prev) = self.back_ref(1, span, sc) else {
                        return fail;
                    };
                    let (prev, _) = self.lower(&prev, sc);
                    let step = Node::new(Ir::Lit(Lit::Int(step, Base::Dec)), span);
                    (
                        Node::new(Ir::Call(Func::Cycle(kind), vec![prev, step]), span),
                        Ty::Scalar(S::String),
                    )
                }
                None => return fail,
            },
        };
        let mut nodes = Vec::with_capacity(seeds.len());
        let mut ty = rule_ty;
        for seed in seeds {
            let (node, s) = self.lower(seed, sc);
            ty = match (&ty, &s) {
                (Ty::Scalar(x), Ty::Scalar(y)) => match x.join(*y) {
                    Some(j) => Ty::Scalar(j),
                    None => {
                        self.err(
                            seed.span,
                            format!("the terms of a sequence have different types: {x} and {y}"),
                        );
                        Ty::Any
                    }
                },
                (x, y) if x == y => x.clone(),
                _ => Ty::Any,
            };
            nodes.push(node);
        }

        // Which way the sequence runs, for a numeric limit.
        let nums: Vec<Dec> = seeds.iter().filter_map(seed_num).collect();
        let times: Vec<i64> = seeds.iter().filter_map(seed_time).collect();
        let quants: Vec<f64> = seeds
            .iter()
            .filter_map(seed_quantity)
            .map(|(v, _, u)| v * u.factor())
            .collect();
        let descends = (nums.len() > 1 && nums[1] < nums[0])
            || (times.len() > 1 && times[1] < times[0])
            || (quants.len() > 1 && quants[1] < quants[0]);
        let body = match self.seq_limit(limit, rule_node, descends, span, sc) {
            Some(node) => node,
            None => return fail,
        };

        // `if ROW == 0 then s0 else if ROW == 1 then s1 else … else body`.
        let int = |n: usize| Node::new(Ir::Lit(Lit::Int(n as i64, Base::Dec)), span);
        let out = nodes
            .into_iter()
            .enumerate()
            .rev()
            .fold(body, |rest, (i, seed)| {
                let at = Node::new(
                    Ir::Binary(
                        BinOp::Eq,
                        Box::new(Node::new(Ir::RowIndex { depth: 0 }, span)),
                        Box::new(int(i)),
                    ),
                    span,
                );
                Node::new(Ir::If(Box::new(at), Box::new(seed), Box::new(rest)), span)
            });
        (out, ty)
    }

    /// The rule of a sequence that gives none: the step between its seeds.
    fn infer_rule(&mut self, seeds: &[Expr], span: Span) -> Option<Rule> {
        let at = |kind| Expr { kind, span };
        let back = || at(ExprKind::Back(1));
        if let Some(words) = seeds.iter().map(seed_text).collect::<Option<Vec<_>>>() {
            // The days of the week and the months of the year first, so
            // that `"Monday", "Tuesday"` is not read letter by letter.
            if let Some((kind, step)) = cycle::detect(&words) {
                return Some(Rule::Named(kind, step));
            }
            return Some(Rule::By(at(ExprKind::Call(
                "succ".to_string(),
                span,
                vec![back()],
            ))));
        }
        if let Some(times) = seeds.iter().map(seed_time).collect::<Option<Vec<_>>>() {
            // A date plus a whole number is that many days later, and a
            // time that many seconds later, so the step is a plain number.
            let step_by = |n: i64| {
                Some(Rule::By(at(ExprKind::Binary(
                    BinOp::Add,
                    Box::new(back()),
                    Box::new(at(ExprKind::Lit(Lit::Int(n, Base::Dec)))),
                ))))
            };
            if times.len() == 1 {
                return step_by(1);
            }
            // The same day of each month reads as months, not as the days
            // between them, which vary with the month's length.
            if let Some(monthly) = monthly_step(seeds) {
                return Some(monthly);
            }
            let diff = times[1] - times[0];
            if times.windows(2).all(|w| w[1] - w[0] == diff) {
                return step_by(diff);
            }
            self.err_help(
                span,
                "these terms are not evenly spaced",
                "a sequence of dates steps by a fixed number of days or of months, and one of times by seconds: give the rule instead, such as `$-1 + 7`",
            );
            return None;
        }
        if let Some(rule) = rat_rule(seeds, span) {
            return Some(rule);
        }
        if let Some(rule) = quantity_rule(seeds, span) {
            return Some(rule);
        }
        let nums: Option<Vec<Dec>> = seeds.iter().map(seed_num).collect();
        let Some(nums) = nums else {
            self.err_help(
                span,
                "the step of this sequence cannot be worked out",
                "give its rule, such as `0, 1, $-1 + $-2 ... Inf`, or write plain numbers or text as its first terms",
            );
            return None;
        };
        let step = |op, r: Dec| {
            Some(Rule::By(at(ExprKind::Binary(
                op,
                Box::new(back()),
                Box::new(at(ExprKind::Lit(num_lit(r)))),
            ))))
        };
        if nums.len() == 1 {
            return step(BinOp::Add, Dec::ONE);
        }
        let diff = nums[1].checked_sub(nums[0]);
        if let Some(diff) = diff
            && nums
                .windows(2)
                .all(|w| w[1].checked_sub(w[0]) == Some(diff))
        {
            return step(BinOp::Add, diff);
        }
        let zero = Dec::ZERO;
        if nums[0] != zero {
            let ratio = nums[1].checked_div(nums[0]);
            // Checked by multiplying out rather than dividing each pair: a
            // ratio of rounded decimals does not come back the same when it
            // is taken again, where multiplying by it does.
            if let Some(ratio) = ratio
                && nums
                    .windows(2)
                    .all(|w| w[0] != zero && w[0].checked_mul(ratio) == Some(w[1]))
            {
                return step(BinOp::Mul, ratio);
            }
        }
        self.err_help(
            span,
            "these terms are neither an arithmetic nor a geometric sequence",
            "their differences and their ratios both vary: give the rule instead, such as `$-1 + $-2`",
        );
        None
    }

    /// Wrap the rule so that the sequence stops at its limit. `Inf` runs to
    /// the end of the column and needs no wrapping.
    fn seq_limit(
        &mut self,
        limit: &Expr,
        rule: Node,
        descends: bool,
        span: Span,
        sc: &mut Scope,
    ) -> Option<Node> {
        if matches!(&limit.kind, ExprKind::Lit(Lit::Float(f)) if f.is_infinite() && *f > 0.0) {
            return Some(rule);
        }
        let (stop, stop_ty) = self.lower(limit, sc);
        let empty = Node::new(Ir::Empty, span);
        let text = matches!(stop_ty, Ty::Scalar(S::String));
        if text {
            // Letters have no useful order across lengths, so a text
            // sequence ends on the term that is the limit.
            let prev = self.back_ref(1, span, sc)?;
            let (prev, _) = self.lower(&prev, sc);
            let done = Node::new(Ir::Binary(BinOp::Eq, Box::new(prev), Box::new(stop)), span);
            return Some(Node::new(
                Ir::If(Box::new(done), Box::new(empty), Box::new(rule)),
                span,
            ));
        }
        let ordered = match stop_ty {
            Ty::Any => true,
            Ty::Scalar(s) => {
                s.is_numeric()
                    || s.is_quantity()
                    || matches!(s, S::Any | S::Date | S::Clock | S::Datetime | S::Duration)
            }
            _ => false,
        };
        if !ordered {
            self.err(
                limit.span,
                format!(
                    "the limit of a sequence must be a number, date, time, text or `Inf`, found {}",
                    stop_ty.describe()
                ),
            );
            return None;
        }
        // An ordered sequence ends once it passes its limit, in whichever
        // direction it runs.
        let past = Node::new(
            Ir::Binary(
                if descends { BinOp::Lt } else { BinOp::Gt },
                Box::new(rule.clone()),
                Box::new(stop),
            ),
            span,
        );
        Some(Node::new(
            Ir::If(Box::new(past), Box::new(empty), Box::new(rule)),
            span,
        ))
    }

    /// Note that the sheet being checked picks a row of `sheet` with the
    /// cursor, as `Sales[Revenue; *]` does: a sheet that holds no rows of
    /// its own is as long as the sheets it reads this way. A cursor on the
    /// sheet's own rows says nothing about its length, and nor does an
    /// aggregate, which reads a whole column rather than a row.
    fn aligns_with(&mut self, sheet: Option<usize>, sc: &Scope) {
        if let Some(s) = sheet
            && sc.own
            && let Some(&own) = sc.frames.first()
            && s != own
            && !self.row_reads[own].contains(&s)
        {
            self.row_reads[own].push(s);
        }
    }

    /// The path in `dataframe["<path>"]`, the one source a `view` may have.
    /// `None`, with a diagnostic, for anything else written there.
    fn source_path(&mut self, decl: &SourceDecl, sheet: &str) -> Option<Source> {
        let expr = decl.expr.as_ref()?;
        if let ExprKind::Index(base, slots) = &expr.kind
            && let ExprKind::Name(name) = &base.kind
            && name == "dataframe"
            && let [Some(arg)] = slots.as_slice()
            && let ExprKind::Lit(Lit::String(path)) = &arg.kind
        {
            return Some(Source {
                path: path.clone(),
                span: arg.span,
            });
        }
        self.done.push(
            Diagnostic::new(
                decl.expr_span,
                format!("view `{sheet}` does not say what to read"),
            )
            .with_help("a view is written `view <Name> := dataframe['<path>']`"),
        );
        None
    }

    fn fit_declared(&mut self, found: S, declared: Option<S>, span: Span, column: &str) -> S {
        let Some(want) = declared else { return found };
        // A number in a column of quantities is read in the column's unit
        // when the value is stored (D233).
        let bare = found.is_numeric() && found != S::Complex && want.is_quantity();
        if !found.assignable_to(want) && !bare {
            let an = |ty: &str| {
                if ty.starts_with(['I', 'U', 'E', 'A', 'O']) {
                    "an"
                } else {
                    "a"
                }
            };
            let (wanted, given) = (want.to_string(), found.to_string());
            // The conversion's name is the type's, without its places or unit.
            let to = wanted.split('[').next().unwrap_or(&wanted);
            let help = match (found, want) {
                (S::Complex, S::Float) => "for the real part, write `re(...)`".to_string(),
                _ if found.converts_to(want) => {
                    let lost = if found == S::Scientific && want != S::Complex {
                        " (drops the uncertainty)"
                    } else {
                        ""
                    };
                    format!("to convert the result, write `(...).{to}()`{lost}")
                }
                _ => "change the declared type or the formula".to_string(),
            };
            self.err_help(
                span,
                format!(
                    "column `{column}` is `{wanted}`, but this formula gives {} `{given}`",
                    an(&given)
                ),
                help,
            );
        }
        want
    }

    /// A cell without a leading `=`: a literal, never an expression.
    fn literal_cell(
        &mut self,
        text: &str,
        span: Span,
        declared: Option<S>,
        column: Option<&siquant::Unit>,
        bare_scale: f64,
        symbols: Option<(char, char)>,
    ) -> Option<Lit> {
        // A cell of an `.omx` file may hold a quantity or a scale (D229).
        let parsed = parse_literal_with(text, true);
        let Some(want) = declared else {
            return Some(
                parsed
                    .map(inferred)
                    .unwrap_or_else(|| Lit::String(text.to_string())),
            );
        };
        if want == S::String {
            return Some(match parsed {
                Some(Lit::String(s)) => Lit::String(s),
                _ => Lit::String(text.to_string()),
            });
        }
        let parsed_as = parsed.clone();
        let fitted = match (parsed, want) {
            // A whole number is written in the base of its column.
            (Some(l @ Lit::Int(_, base)), want) if want.is_int() && base.ty() == want => Some(l),
            // `Rgb` has no literal of its own: it is written in hex.
            (Some(Lit::Int(n, Base::Hex)), S::Rgb) => Some(Lit::Int(n, Base::Rgb)),
            (Some(l @ Lit::Fraction(_)), S::Fraction) => Some(l),
            (Some(l @ Lit::Decimal(r)), S::Decimal) => {
                // A cell is held exactly or refused, not rounded.
                if let Err((said, help)) = crate::convert::fits(&r, text) {
                    self.err_help(span, said, help);
                    return None;
                }
                Some(l)
            }
            // A whole number past 64 bits says so.
            (Some(Lit::Decimal(d)), want)
                if want.is_int() && d.trimmed().scale() <= 0 && d.to_i64().is_none() =>
            {
                self.err_help(
                    span,
                    format!("`{text}` is too large for `{want}`, which holds 64 bits: up to about 9.2e18"),
                    "use `Fraction`",
                );
                return None;
            }
            (Some(l @ Lit::Percent(_)), S::Percent) => Some(l),
            (Some(l @ Lit::Float(_)), S::Float) => Some(l),
            (Some(l @ Lit::Scientific(..)), S::Scientific) => Some(l),
            (Some(l @ Lit::Complex(..)), S::Complex) => Some(l),
            // A quantity in a column of quantities: of the column's
            // dimension, if it names one. It is converted to the column's
            // unit when it is stored.
            (Some(Lit::Quantity(v, s, u)), S::Quantity(q)) => {
                match crate::units::dress(v, s, Some(&u), q, column) {
                    Ok(Some((v, s, u))) => Some(Lit::Quantity(v, s, u)),
                    Ok(None) => Some(Lit::Quantity(v, s, u)),
                    Err(said) => {
                        self.err_help(
                            span,
                            format!("`{text}` is not a `{}`: {said}", q.name()),
                            "use a unit of the column's dimension, or change the column's type",
                        );
                        return None;
                    }
                }
            }
            // A number is read in the column's unit.
            (
                Some(
                    l @ (Lit::Int(..)
                    | Lit::Decimal(_)
                    | Lit::Fraction(_)
                    | Lit::Percent(_)
                    | Lit::Float(_)
                    | Lit::Scientific(..)),
                ),
                S::Quantity(q),
            ) if column.is_some() => match crate::convert::convert(&l, S::Scientific) {
                Ok(Lit::Scientific(v, s)) => {
                    match crate::units::dress(v * bare_scale, s * bare_scale, None, q, column) {
                        Ok(Some((v, s, u))) => Some(Lit::Quantity(v, s, u)),
                        _ => Some(l),
                    }
                }
                _ => Some(l),
            },
            // A constant with no dimension has no unit to write: in a column
            // of quantities of any kind it is a `Scientific`.
            (Some(l @ Lit::Scientific(..)), S::Quantity(q)) if q == QId::ANY => Some(l),
            (Some(l @ Lit::Date(_)), S::Date) => Some(l),
            (Some(l @ Lit::Clock(_)), S::Clock) => Some(l),
            (Some(l @ Lit::Datetime(_)), S::Datetime) => Some(l),
            (Some(l @ Lit::Duration(_)), S::Duration) => Some(l),
            // A quantity of time, `139s`, is a `Time`, which `.Duration()` casts.
            (Some(Lit::Quantity(_, _, unit)), S::Duration)
                if unit.dims() == siquant::Dim::of(siquant::Base::Time) =>
            {
                self.err_help(
                    span,
                    format!("`{text}` is a `Time`, not a `Duration`"),
                    "write a `Duration` as `PT1H30M`, or change the column to `Time`",
                );
                return None;
            }
            (Some(l @ Lit::Boolean(_)), S::Boolean) => Some(l),
            // A `Boolean` column also reads `1` and `0`, `x` and `o`, `X`
            // and `O`; no other column or undeclared cell does.
            (_, S::Boolean) => match text.trim() {
                "1" | "x" | "X" => Some(Lit::Boolean(true)),
                "0" | "o" | "O" => Some(Lit::Boolean(false)),
                t => symbols.and_then(|(yes, no)| {
                    let mut chars = t.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) if c == yes => Some(Lit::Boolean(true)),
                        (Some(c), None) if c == no => Some(Lit::Boolean(false)),
                        _ => None,
                    }
                }),
            },
            // A point is read from its text, `lon,lat`, the space round the
            // comma allowed, and with the parts its column has. Quoted text is
            // read as what it holds.
            (parsed, S::Gps | S::GpsZ | S::GpsZm) => {
                let held = match parsed {
                    Some(Lit::Gps(g)) => {
                        return (g.dims() == want.gps_dims()).then_some(Lit::Gps(g));
                    }
                    Some(Lit::String(s)) => s,
                    _ => text.to_string(),
                };
                crate::text::parse_gps(&held)
                    .filter(|g| g.dims() == want.gps_dims())
                    .map(Lit::Gps)
            }
            // A color column also reads a short hex. A name is `<red>`.
            (parsed, S::Color) => {
                let held = match parsed {
                    Some(Lit::Color(c)) => return Some(Lit::Color(c)),
                    Some(Lit::String(s)) => s,
                    _ => text.to_string(),
                };
                match crate::color::parse(&held) {
                    Some(Ok(c)) => Some(Lit::Color(std::sync::Arc::new(c))),
                    Some(Err(why)) => {
                        self.err(span, format!("`{text}` is not a `Color`: {why}"));
                        return None;
                    }
                    None => None,
                }
            }
            // A narrower kind of text is the text itself, once it reads as
            // one. Quoted text is read as what it holds.
            (parsed, S::Url | S::Email | S::Uuid) => {
                let held = match parsed {
                    Some(Lit::String(s)) => s,
                    _ => text.to_string(),
                };
                let reads = match want {
                    S::Url => crate::text::is_url(&held),
                    S::Email => crate::text::is_email(&held),
                    _ => crate::text::is_uuid(&held),
                };
                reads.then_some(Lit::String(held))
            }
            _ => None,
        };
        if fitted.is_none() {
            // A number of another type says which it is, and how the
            // column's type writes it.
            let number = |t: S| t.is_exact() || matches!(t, S::Float | S::Scientific | S::Complex);
            if (number(want) || want.is_quantity())
                && let Some(l) = &parsed_as
                && number(crate::convert::lit_type(l))
            {
                let found = crate::convert::lit_type(l);
                let written = match (l, want) {
                    (Lit::Int(..), S::Decimal) => Some(format!("{text}.0")),
                    (Lit::Int(..), S::Float) => Some(format!("{text}e0")),
                    (Lit::Int(..), S::Fraction) => Some(format!("{text}/1")),
                    (Lit::Decimal(_), S::Float) => Some(format!("{text}e0")),
                    (Lit::Int(n, _), S::Rgb) => Some(format!("0x{n:06x}")),
                    _ => None,
                };
                let a = |t: S| {
                    if matches!(t, S::Int | S::Octal | S::Rgb) {
                        "an"
                    } else {
                        "a"
                    }
                };
                // One short example of what the column takes: the cell's own
                // number where it can be rewritten as that.
                let example = written.unwrap_or_else(|| match want {
                    S::Int => "42".into(),
                    S::Decimal => "1.5".into(),
                    S::Float => "1.5e0".into(),
                    S::Fraction => "1/2".into(),
                    S::Percent => "50%".into(),
                    S::Scientific => "1.5(2)".into(),
                    S::Complex => "1+2i".into(),
                    S::Hex => "0xff".into(),
                    S::Rgb => "0xff8800".into(),
                    S::Octal => "0o17".into(),
                    S::Binary => "0b1011".into(),
                    S::Quantity(id) => {
                        crate::units::preferred(id).map_or("5kg".into(), |u| format!("5{u}"))
                    }
                    _ => format!("a `{want}`"),
                });
                let help = format!("write e.g. `{example}`");
                self.err_help(
                    span,
                    format!(
                        "`{text}` is {} `{found}` literal, not {} `{want}`",
                        a(found),
                        a(want)
                    ),
                    help,
                );
                return None;
            }
            let article = if matches!(want, S::Int | S::Octal | S::Email) {
                "an"
            } else {
                "a"
            };
            self.err_help(
                span,
                format!("`{text}` is not {article} `{want}` literal"),
                match want {
                    S::Int => "enter a whole number such as `42`, or start the cell with `=` for a formula",
                    S::Hex => "enter a whole number such as `0xff`, or start the cell with `=` for a formula",
                    S::Rgb => "enter a whole number such as `0x0000ff`, or start the cell with `=` for a formula",
                    S::Octal => "enter a whole number such as `0o17`, or start the cell with `=` for a formula",
                    S::Binary => "enter a whole number such as `0b101`, or start the cell with `=` for a formula",
                    S::Decimal => "enter a number such as `19.99`, or start the cell with `=` for a formula",
                    S::Fraction => "enter a fraction such as `1/7` or `2 3/4`, or start the cell with `=` for a formula",
                    S::Percent => "enter a percentage such as `20%`, or start the cell with `=` for a formula",
                    S::Float => "enter a number such as `1.5e0` or `2e-3`, or start the cell with `=` for a formula",
                    S::Scientific => "enter a number with its uncertainty such as `10.5(3)` or `10 ± 0.3`, or start the cell with `=` for a formula",
                    S::Complex => "enter a complex number such as `3+4i`, or start the cell with `=` for a formula",
                    S::Quantity(_) => "enter a number with an SI unit such as `5kg` or `9.81m.s^-2`, or start the cell with `=` for a formula",
                    S::Boolean => "enter `true`, `false`, `1`, `0`, `x` or `o`, or the column's own symbols, or start the cell with `=` for a formula",
                    S::Date => "enter a date such as `2025-01-31`, or start the cell with `=` for a formula",
                    S::Clock => "enter a time such as `09:30` or `09:30:15`, or start the cell with `=` for a formula",
                    S::Datetime => "enter a date-time such as `2025-01-31T09:30`, or start the cell with `=` for a formula",
                    S::Duration => "enter a duration such as `PT1H30M`, or start the cell with `=` for a formula",
                    S::Url => "enter a web address such as `https://example.com`, or start the cell with `=` for a formula",
                    S::Email => "enter an email address such as `name@example.com`, or start the cell with `=` for a formula",
                    S::Uuid => "enter a UUID such as `7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f`, or start the cell with `=` for a formula",
                    S::Gps => "enter a longitude and latitude in decimal degrees such as `-0.1278,51.5074`, or start the cell with `=` for a formula",
                    S::GpsZ => "enter a longitude, latitude and altitude such as `-0.1278,51.5074,35.2`, or start the cell with `=` for a formula",
                    S::GpsZm => "enter a longitude, latitude, altitude and measure such as `-0.1278,51.5074,35.2,12`, or start the cell with `=` for a formula",
                    S::Color => "enter a color such as `#ff8800`, `oklch(70% 0.15 30)` or `<red>`, or start the cell with `=` for a formula",
                    _ => "a formula cell starts with `=`",
                },
            );
        }
        fitted
    }

    // ---- expressions -------------------------------------------------------

    /// Whether `distance` here is between colors rather than points. The
    /// arguments are lowered again afterwards, so nothing said here is kept.
    fn is_color_distance(&mut self, args: &[Expr], sc: &mut Scope) -> bool {
        let said = self.done.len();
        let color = args.iter().any(|a| {
            matches!(
                self.lower(a, sc).1,
                Ty::Scalar(S::Color) | Ty::Vector(S::Color, _)
            )
        });
        self.done.truncate(said);
        color
    }

    fn lower(&mut self, e: &Expr, sc: &mut Scope) -> (Node, Ty) {
        let span = e.span;
        let fail = (Node::error(span), Ty::Any);
        match &e.kind {
            ExprKind::Lit(l) => {
                let l = inferred(l.clone());
                let ty = lit_type(&l);
                (Node::new(Ir::Lit(l), span), Ty::Scalar(ty))
            }
            ExprKind::Name(name) => self.lower_name(name, span, sc),
            // A row slot reads `by` itself, and nowhere else has one.
            ExprKind::By(..) => {
                self.err_help(
                    span,
                    "`by` counts rows within a partition, and only in a row slot",
                    "for example `Sales[Revenue; *-1 by Region]`",
                );
                fail
            }
            // Only `agg` takes a named argument, and reads it itself.
            ExprKind::Named(..) => {
                self.err_help(
                    span,
                    "`:=` names an aggregate, and only inside `agg`",
                    "usage: `Sales |> group_by(Region) |> agg(Total := Revenue.sum())`",
                );
                fail
            }
            ExprKind::Back(n) => match self.back_ref(*n, span, sc) {
                Some(e) => self.lower(&e, sc),
                None => fail,
            },
            ExprKind::Seq { seeds, rule, limit } => self.lower_seq(seeds, rule, limit, span, sc),
            ExprKind::Own => {
                if !sc.own || sc.frames.is_empty() {
                    self.err_help(
                        span,
                        "an index with no sheet name needs a current sheet",
                        "name the sheet, for example `Sales[Revenue; 0]`",
                    );
                    return fail;
                }
                let t = sc.frames[0];
                let ty = Ty::Sheet(SheetTy {
                    sheet: t,
                    cols: self.all_cols(t),
                    rows: self.known_rows(t),
                    kind: DepKind::Whole,
                });
                (Node::new(Ir::Sheet(t), span), ty)
            }
            ExprKind::Cursor => {
                self.err_help(
                    span,
                    "`*` is the current row and can only be used as a row position",
                    "for example `Sales[Revenue; *-1]`; multiplication needs a value on both sides",
                );
                fail
            }
            ExprKind::Unary(UnOp::UpTo, operand) => {
                let (node, ty) = self.lower(operand, sc);
                if !whole_enough(&ty, operand) {
                    self.err(
                        operand.span,
                        format!("the end of a range must be Int, found {}", ty.describe()),
                    );
                    return fail;
                }
                (
                    Node::new(Ir::Unary(UnOp::UpTo, Box::new(node)), span),
                    Ty::Range,
                )
            }
            ExprKind::Unary(op, operand) => {
                let (node, ty) = self.lower(operand, sc);
                let (s, vector) = match &ty {
                    Ty::Any => return (Node::new(Ir::Unary(*op, Box::new(node)), span), Ty::Any),
                    Ty::Scalar(s) => (*s, None),
                    Ty::Vector(s, n) => (*s, Some(*n)),
                    other => {
                        self.err(
                            span,
                            format!("cannot apply `{}` to {}", unop_text(*op), other.describe()),
                        );
                        return fail;
                    }
                };
                let ok = match op {
                    UnOp::Neg => {
                        s.is_numeric() || s == S::Duration || s == S::Color || s.is_quantity()
                    }
                    UnOp::Not => matches!(s, S::Boolean | S::Any),
                    UnOp::BitNot => s.is_int() || s == S::Any,
                    UnOp::UpTo => false,
                };
                if !ok {
                    self.err(span, format!("cannot apply `{}` to {s}", unop_text(*op)));
                    return fail;
                }
                let out = match vector {
                    Some(n) => Ty::Vector(s, n),
                    None => Ty::Scalar(s),
                };
                (Node::new(Ir::Unary(*op, Box::new(node)), span), out)
            }
            ExprKind::Binary(op @ (BinOp::Add | BinOp::Sub), l, r) if duration_of(r).is_some() => {
                let (n, unit) = duration_of(r).unwrap();
                let n = if *op == BinOp::Sub { -n } else { n };
                self.lower_duration(l, n, unit, span, sc)
            }
            ExprKind::Binary(op, l, r) => self.lower_binary(*op, l, r, span, sc),
            ExprKind::If(c, a, b) => {
                let (cn, cty) = self.lower(c, sc);
                if !matches!(cty, Ty::Any | Ty::Scalar(S::Boolean | S::Any)) {
                    self.err(
                        c.span,
                        format!(
                            "the condition of `if` must be Boolean, found {}",
                            cty.describe()
                        ),
                    );
                }
                let (an, aty) = self.lower(a, sc);
                let (bn, bty) = self.lower(b, sc);
                let ty = match (&aty, &bty) {
                    (Ty::Scalar(x), Ty::Scalar(y)) => match x.join(*y) {
                        Some(s) => Ty::Scalar(s),
                        None => {
                            self.err(
                                span,
                                format!("the branches of `if` have different types: {x} and {y}"),
                            );
                            Ty::Any
                        }
                    },
                    (x, y) if x == y => x.clone(),
                    _ => Ty::Any,
                };
                (
                    Node::new(Ir::If(Box::new(cn), Box::new(an), Box::new(bn)), span),
                    ty,
                )
            }
            ExprKind::VecLit(items) => {
                let mut nodes = Vec::new();
                let mut elem: Option<S> = None;
                for item in items {
                    let (node, ty) = self.lower(item, sc);
                    let s = match ty {
                        Ty::Scalar(s) => s,
                        Ty::Any => S::Any,
                        other => {
                            self.err(
                                item.span,
                                format!(
                                    "a vector holds single values, but this is {}",
                                    other.describe()
                                ),
                            );
                            S::Any
                        }
                    };
                    elem = Some(match elem {
                        None => s,
                        Some(prev) => prev.join(s).unwrap_or_else(|| {
                            self.err(item.span, format!("this vector mixes {prev} and {s}"));
                            S::Any
                        }),
                    });
                    nodes.push(node);
                }
                let n = nodes.len();
                (
                    Node::new(Ir::VecLit(nodes), span),
                    Ty::Vector(elem.unwrap_or(S::Any), Some(n)),
                )
            }
            ExprKind::Index(base, slots) => {
                let (b, bty) = self.lower(base, sc);
                let slots: Vec<Option<&Expr>> = slots.iter().map(|s| s.as_ref()).collect();
                self.index(b, bty, &slots, span, sc)
            }
            ExprKind::Field(base, name, name_span) => {
                let (b, bty) = self.lower(base, sc);
                match bty {
                    Ty::Sheet(tt) | Ty::Row(tt) if self.col_in(&tt, name).is_none() => {
                        self.no_column(&tt, name, *name_span);
                        fail
                    }
                    Ty::Sheet(tt) => {
                        let c = self.col_in(&tt, name).unwrap();
                        self.col_refs.push((*name_span, tt.sheet, c));
                        self.deps.push((DepNode::Col(tt.sheet, c), tt.kind));
                        let s = self.col_type(tt.sheet, c);
                        let kind = if matches!(b.kind, Ir::Sheet(_)) {
                            Ir::Column {
                                sheet: tt.sheet,
                                col: c,
                            }
                        } else {
                            Ir::Field {
                                base: Box::new(b),
                                col: c,
                            }
                        };
                        (Node::new(kind, span), Ty::Vector(s, tt.rows))
                    }
                    Ty::Row(tt) => {
                        let c = self.col_in(&tt, name).unwrap();
                        self.col_refs.push((*name_span, tt.sheet, c));
                        self.deps.push((DepNode::Col(tt.sheet, c), tt.kind));
                        let s = self.col_type(tt.sheet, c);
                        (
                            Node::new(
                                Ir::Field {
                                    base: Box::new(b),
                                    col: c,
                                },
                                span,
                            ),
                            Ty::Scalar(s),
                        )
                    }
                    Ty::Any if matches!(b.kind, Ir::Error) => fail,
                    // A function is always written with its parentheses:
                    // `x.Integer()`, `n.month()`.
                    _ if S::from_name(name).is_some()
                        || ["day", "week", "month", "year"].contains(&name.as_str()) =>
                    {
                        self.err_help(
                            *name_span,
                            format!("`{name}` is a function"),
                            format!("write `.{name}()`"),
                        );
                        fail
                    }
                    other => {
                        self.err(
                            *name_span,
                            format!(
                                "`.{name}` needs a sheet or a row, but this is {}",
                                other.describe()
                            ),
                        );
                        fail
                    }
                }
            }
            ExprKind::Call(name, name_span, args) => {
                self.lower_call(name, *name_span, args, span, sc)
            }
        }
    }

    /// `Int(x)` or `x.Int()`: a value, or each value of a vector,
    /// as the type `to`.
    fn convert(
        &mut self,
        name: &str,
        to: S,
        arg: Node,
        aty: Ty,
        arg_span: Span,
        span: Span,
    ) -> (Node, Ty) {
        let ty = match aty {
            Ty::Any => Ty::Any,
            Ty::Scalar(s) if s.converts_to(to) => Ty::Scalar(to),
            Ty::Vector(s, n) if s.converts_to(to) => Ty::Vector(to, n),
            other => {
                if !matches!(arg.kind, Ir::Error) {
                    self.err(
                        arg_span,
                        format!("`{name}` cannot be applied to {}", other.describe()),
                    );
                }
                return (Node::error(span), Ty::Any);
            }
        };
        (Node::new(Ir::Call(Func::To(to), vec![arg]), span), ty)
    }

    fn col_in(&self, tt: &SheetTy, name: &str) -> Option<usize> {
        tt.cols
            .iter()
            .copied()
            .find(|&c| self.sheets[tt.sheet].cols[c].name == name)
    }

    fn no_column(&mut self, tt: &SheetTy, name: &str, span: Span) {
        let sheet = &self.sheets[tt.sheet];
        let mut d = Diagnostic::new(
            span,
            format!("sheet `{}` has no column `{name}`", sheet.name),
        );
        let names = tt.cols.iter().map(|&c| sheet.cols[c].name.as_str());
        if let Some(c) = closest(name, names) {
            d = d.with_help(format!("did you mean `{c}`?"));
        }
        self.cur.push(d);
    }

    fn lower_name(&mut self, name: &str, span: Span, sc: &mut Scope) -> (Node, Ty) {
        if let Some(i) = self.params.iter().position(|p| p.0 == name) {
            return match self.params[i].1.clone() {
                Some(ty) => (Node::new(Ir::Arg(i), span), ty),
                // Unknown until the function is called: nothing that
                // depends on it is checked.
                None => (Node::error(span), Ty::Any),
            };
        }
        for i in (0..sc.frames.len()).rev() {
            let t = sc.frames[i];
            if let Some(c) = self.find_col(t, name) {
                self.col_refs.push((span, t, c));
                let kind = if i == 0 && sc.own {
                    DepKind::Same
                } else {
                    DepKind::Whole
                };
                self.deps.push((DepNode::Col(t, c), kind));
                let s = self.col_type(t, c);
                let depth = sc.frames.len() - 1 - i;
                return (Node::new(Ir::RowCol { depth, col: c }, span), Ty::Scalar(s));
            }
        }
        if let Some(shape) = sc.group.clone()
            && let Some(c) = self.col_in(&shape, name)
        {
            self.col_refs.push((span, shape.sheet, c));
            self.deps
                .push((DepNode::Col(shape.sheet, c), DepKind::Whole));
            let s = self.col_type(shape.sheet, c);
            return (Node::new(Ir::GroupCol(c), span), Ty::Vector(s, None));
        }
        if self.column_list(name).is_some() {
            self.err_help(
                span,
                format!("`{name}` is a list of columns"),
                format!("use it where a function takes columns, as `Sales |> group_by({name})`"),
            );
            return (Node::error(span), Ty::Any);
        }
        if let Some(i) = self.consts.iter().position(|c| c.name == name) {
            self.deps.push((DepNode::Const(i), DepKind::Whole));
            let ty = self.const_type(i);
            return (Node::new(Ir::Const(i), span), ty);
        }
        if let Some(t) = self.sheets.iter().position(|t| t.name == name) {
            // A sheet calculated from an expression has no columns until it
            // is worked out, and one being worked out is one reading itself.
            if matches!(self.view_state[t], St::Busy(_)) {
                self.err(span, format!("sheet `{name}` is calculated from itself"));
                return (Node::error(span), Ty::Any);
            }
            self.ensure_view(t);
            let ty = Ty::Sheet(SheetTy {
                sheet: t,
                cols: self.all_cols(t),
                rows: self.known_rows(t),
                kind: DepKind::Whole,
            });
            return (Node::new(Ir::Sheet(t), span), ty);
        }
        if let Some(l) = prelude(name) {
            let ty = Ty::Scalar(lit_type(&l));
            return (Node::new(Ir::Lit(l), span), ty);
        }

        let mut d = Diagnostic::new(span, format!("unknown name `{name}`"));
        let owner = self
            .sheets
            .iter()
            .find(|t| t.cols.iter().any(|c| c.name == name));
        if let Some(t) = owner {
            d = d.with_help(format!(
                "`{name}` is a column of `{}`; write `{}.{name}` for the whole column",
                t.name, t.name
            ));
        } else {
            let frames = sc.frames.clone();
            let names = frames
                .iter()
                .flat_map(|&t| self.sheets[t].cols.iter().map(|c| c.name.as_str()))
                .chain(self.params.iter().map(|p| p.0.as_str()))
                .chain(self.consts.iter().map(|c| c.name.as_str()))
                .chain(self.sheets.iter().map(|t| t.name.as_str()));
            if let Some(c) = closest(name, names) {
                d = d.with_help(format!("did you mean `{c}`?"));
            }
        }
        self.cur.push(d);
        (Node::error(span), Ty::Any)
    }

    fn lower_binary(
        &mut self,
        op: BinOp,
        l: &Expr,
        r: &Expr,
        span: Span,
        sc: &mut Scope,
    ) -> (Node, Ty) {
        let (ln, lty) = self.lower(l, sc);
        let (rn, rty) = self.lower(r, sc);
        let poisoned = matches!(ln.kind, Ir::Error) || matches!(rn.kind, Ir::Error);
        let node = Node::new(Ir::Binary(op, Box::new(ln), Box::new(rn)), span);
        if poisoned {
            return (node, Ty::Any);
        }
        let fail = (Node::error(span), Ty::Any);
        let sym = op.symbol();

        match op {
            BinOp::Range | BinOp::RangeEx | BinOp::RangeFrom | BinOp::RangeBoth => {
                for (ty, e) in [(&lty, l), (&rty, r)] {
                    if !whole_enough(ty, e) {
                        self.err_help(
                            e.span,
                            format!("the ends of a range must be Int, found {}", ty.describe()),
                            "to step through quantities, decimals, dates or text, write a sequence in a computed column, such as `1m, 2m ... 10m` or `0s, 0.5s ... 12s`",
                        );
                        return fail;
                    }
                }
                return (node, Ty::Range);
            }
            BinOp::Fallback => {
                let left = match &lty {
                    Ty::Any => S::Any,
                    Ty::Scalar(s) | Ty::Vector(s, _) => *s,
                    other => {
                        self.err(
                            l.span,
                            format!("`//` needs a value on its left, found {}", other.describe()),
                        );
                        return fail;
                    }
                };
                let right = match &rty {
                    Ty::Any => S::Any,
                    Ty::Scalar(s) => *s,
                    other => {
                        self.err(
                            r.span,
                            format!(
                                "the fallback after `//` must be a single value, found {}",
                                other.describe()
                            ),
                        );
                        return fail;
                    }
                };
                // An unknown left side takes the type of its fallback.
                let s = if left == S::Any {
                    right
                } else {
                    match left.join(right) {
                        Some(s) => s,
                        None => {
                            self.err(
                                span,
                                format!("`//` cannot fall back from {left} to {right}"),
                            );
                            return fail;
                        }
                    }
                };
                return (node, Ty::Scalar(s));
            }
            BinOp::In => {
                let needle = match &lty {
                    Ty::Any => S::Any,
                    Ty::Scalar(s) => *s,
                    other => {
                        self.err(
                            l.span,
                            format!(
                                "`in` needs a single value on its left, found {}",
                                other.describe()
                            ),
                        );
                        return fail;
                    }
                };
                let hay = match &rty {
                    Ty::Any => S::Any,
                    Ty::Vector(s, _) => *s,
                    Ty::Range => S::Int,
                    other => {
                        self.err(
                            r.span,
                            format!(
                                "`in` needs a vector or range on its right, found {}",
                                other.describe()
                            ),
                        );
                        return fail;
                    }
                };
                if needle.join(hay).is_none() {
                    self.err(
                        span,
                        format!("cannot look for {needle} in a vector of {hay}"),
                    );
                    return fail;
                }
                return (node, Ty::Scalar(S::Boolean));
            }
            _ => {}
        }

        // Element-wise operators: arithmetic, comparison, and / or.
        let mut parts = Vec::new();
        for ty in [&lty, &rty] {
            parts.push(match ty {
                Ty::Any => return (node, Ty::Any),
                Ty::Scalar(s) => (*s, None),
                Ty::Vector(s, n) => (*s, Some(*n)),
                other => {
                    self.err_help(
                        span,
                        format!("cannot apply `{sym}` to {}", other.describe()),
                        "select a column first, for example `Sales.Revenue`",
                    );
                    return fail;
                }
            });
        }
        let ((a, av), (b, bv)) = (parts[0], parts[1]);
        let unknown = a == S::Any || b == S::Any;
        let timed = |s: S| s.is_temporal() || s == S::Duration;
        // What is not known yet, beside a duration, is worked out with the value.
        let unknown_span = matches!(op, BinOp::Mul | BinOp::Div)
            && ((a == S::Any && b == S::Duration) || (a == S::Duration && b == S::Any));
        let elem = if unknown_span {
            S::Any
        } else if op.is_arithmetic() && (a == S::Color || b == S::Color) {
            // A color is a vector in OKLab: added to another, or scaled.
            let n = |s: S| s == S::Any || (s.is_numeric() && s != S::Complex);
            let color = |s: S| s == S::Color || s == S::Any;
            let ok = match op {
                BinOp::Add | BinOp::Sub => color(a) && color(b),
                BinOp::Mul => (a == S::Color && n(b)) || (n(a) && b == S::Color),
                BinOp::Div => a == S::Color && n(b),
                _ => false,
            };
            if !ok {
                self.err_help(
                    span,
                    format!("cannot apply `{sym}` to {a} and {b}"),
                    "add or subtract two colors, or multiply or divide one by a number",
                );
                return fail;
            }
            S::Color
        } else if op.is_arithmetic() && (timed(a) || timed(b)) {
            // A duration is scaled by a number: `PT1H * 3`, `P1D / 2`.
            let scaled = |d: S, n: S| d == S::Duration && n.is_numeric();
            let shifted = match op {
                BinOp::Add => a.shift(false, b),
                BinOp::Sub => a.shift(true, b),
                BinOp::Mul if scaled(a, b) || scaled(b, a) => Some(S::Duration),
                BinOp::Div if scaled(a, b) => Some(S::Duration),
                // Two durations over each other are a plain number.
                BinOp::Div if a == S::Duration && b == S::Duration => Some(S::Float),
                _ => None,
            };
            let Some(s) = shifted else {
                self.err_help(
                    span,
                    format!("cannot apply `{sym}` to {a} and {b}"),
                    if a.is_quantity() || b.is_quantity() {
                        "a quantity of time, `3h`, is a `Time`: cast it with `.Duration()` first, \
                         or a `Duration` with `.Time()`"
                    } else {
                        "add or subtract a Duration, whole days with a Date, or whole seconds with a \
                         Clock or Datetime; subtract two of the same kind; add a Date and a Clock; \
                         multiply or divide a Duration by a number"
                    },
                );
                return fail;
            };
            s
        } else if (a.is_quantity() || b.is_quantity())
            && (op.is_arithmetic() || op == BinOp::PlusMinus)
        {
            // Quantities (add-si-units). The dimensions are checked when the
            // values are, so where a result may have none (`6m / 3m` is a
            // number) the type is not known until then.
            let (qa, qb) = (a.is_quantity(), b.is_quantity());
            let plain = |s: S| s.is_numeric() && s != S::Any && s != S::Complex;
            let found = if unknown {
                Some(S::Any)
            } else {
                match op {
                    BinOp::Add | BinOp::Sub if qa && qb => {
                        Some(if a == b { a } else { S::Quantity(QId::ANY) })
                    }
                    BinOp::Mul | BinOp::Div if qa && qb => Some(match (a, b) {
                        (S::Quantity(x), S::Quantity(y)) => {
                            crate::units::product_type(x, y, op == BinOp::Div)
                                .map_or(S::Any, S::Quantity)
                        }
                        _ => S::Any,
                    }),
                    BinOp::Mul if qa && plain(b) => Some(a),
                    BinOp::Mul if plain(a) && qb => Some(b),
                    BinOp::Div if qa && plain(b) => Some(a),
                    BinOp::Div if plain(a) && qb => Some(S::Quantity(QId::ANY)),
                    BinOp::Pow if qa && plain(b) => match (a, const_power(r)) {
                        (S::Quantity(x), Some((num, den))) if den <= 4 => {
                            match crate::units::power_type(x, num, den) {
                                Ok(t) => Some(t.map_or(S::Any, S::Quantity)),
                                Err(m) => {
                                    self.err(span, m);
                                    return fail;
                                }
                            }
                        }
                        _ => Some(S::Any),
                    },
                    BinOp::PlusMinus if qa && (qb || plain(b)) => Some(a),
                    _ => None,
                }
            };
            let Some(s) = found else {
                self.err_help(
                    span,
                    format!("cannot apply `{sym}` to {a} and {b}"),
                    "add or subtract quantities with units, as `5kg + 300g`; multiply or divide \
                     them by a number or another quantity; a power takes a whole number",
                );
                return fail;
            };
            s
        } else if op == BinOp::PlusMinus {
            // A value and its uncertainty: two real numbers that are
            // neither uncertain themselves nor complex.
            let real = |s: S| s.is_exact() || matches!(s, S::Float | S::Any);
            if !(real(a) && real(b)) {
                self.err_help(
                    span,
                    format!("`{sym}` needs real numbers on both sides, found {a} and {b}"),
                    "write the value and its uncertainty as plain numbers, `10 ± 0.1`",
                );
                return fail;
            }
            S::Scientific
        } else if op.is_arithmetic() {
            if !(a.is_numeric() && b.is_numeric()) {
                self.err(span, format!("cannot apply `{sym}` to {a} and {b}"));
                return fail;
            }
            if unknown {
                S::Any
            } else {
                // A whole exponent written as it is, `2 ** 64`, cannot be
                // negative, so the power keeps the type of its base.
                let whole = matches!(r.kind, ExprKind::Lit(Lit::Int(_, _)));
                match (op, a.wider(b)) {
                    (BinOp::Pow, w) if whole && (w.is_int() || w.is_decimal()) => w,
                    // A power is exact only for a whole exponent; any other
                    // is worked out in floating point, and of a negative
                    // base is a `Complex`, `(-4) ** 0.5`, so which it is
                    // waits for the value.
                    (BinOp::Pow, w)
                        if !matches!(w, S::Scientific | S::Complex)
                            && !b.is_int()
                            && b != S::Any =>
                    {
                        S::Any
                    }
                    // No exact number is a division by zero, so a divisor
                    // written as zero makes it a `Float`: `Inf`, `-Inf`
                    // or `NaN`.
                    (BinOp::Div | BinOp::Rem, w) if w.is_exact() && is_zero(r) => S::Float,
                    // A quotient of whole numbers written out that comes to
                    // one, `4/2`, is a whole number.
                    (BinOp::Div, w) if w.is_int() && divides(l, r) => S::Int,
                    // A quotient of whole numbers is the exact rational it
                    // comes to, a `Fraction`: `1/3 * 3` is `1`.
                    (BinOp::Div, w) if w.is_int() => S::Fraction,
                    // A power of whole numbers is the exact rational it comes
                    // to, as a quotient is: `10 ** -2` is `1/100`, and a
                    // big power is not rounded.
                    (BinOp::Pow, w) if w.is_int() => S::Fraction,
                    // A quotient or a power of decimals is a decimal, though
                    // it need not end.
                    (BinOp::Div | BinOp::Pow, w) if w.is_int() || w.is_decimal() => S::Decimal,
                    // Anything else is the wider of the two, so that two
                    // fractions give a fraction and two percentages a
                    // percentage.
                    (_, w) => w,
                }
            }
        } else if op.is_bitwise() {
            let whole = |s: S, e: &Expr| {
                s.is_int()
                    || s == S::Any
                    || ((s.is_decimal() || s == S::Fraction) && from_quotient(e))
            };
            if !whole(a, l) || !whole(b, r) {
                self.err(
                    span,
                    format!("`{sym}` needs whole numbers on both sides, found {a} and {b}"),
                );
                return fail;
            }
            match op {
                // A shift is of the number on its left, by a count.
                BinOp::Shl | BinOp::Shr => a,
                // Of two in one base, that base; of any mix, an `Integer`
                // (D134).
                _ if unknown => S::Any,
                _ if a == b => a,
                _ => S::Int,
            }
        } else if op.is_comparison() {
            let equality = matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Approx);
            let ok = unknown
                || match a.join(b) {
                    Some(S::Boolean | S::Complex | S::Color) => equality,
                    Some(_) => true,
                    None => false,
                };
            if !ok {
                if a.join(b) == Some(S::Complex) {
                    self.err_help(
                        span,
                        format!(
                            "cannot compare {a} and {b} with `{sym}`: Complex values have no order"
                        ),
                        "compare their parts, for example `abs(z) < abs(w)`, or use `=` and `!=`",
                    );
                } else {
                    self.err(span, format!("cannot compare {a} and {b} with `{sym}`"));
                }
                return fail;
            }
            S::Boolean
        } else {
            if !matches!(a, S::Boolean | S::Any) || !matches!(b, S::Boolean | S::Any) {
                self.err(
                    span,
                    format!("`{sym}` needs Boolean on both sides, found {a} and {b}"),
                );
                return fail;
            }
            S::Boolean
        };
        // A product, a quotient or a power of exact numbers is worked out
        // exactly and rounded once, to the scale its type has.
        let node = match elem {
            S::Decimal
                if matches!(op, BinOp::Mul | BinOp::Div | BinOp::Pow)
                    && a.is_exact()
                    && b.is_exact() =>
            {
                Node::new(Ir::Call(Func::Settle(DEFAULT_SCALE), vec![node]), span)
            }
            _ => node,
        };
        let ty = match (av, bv) {
            (None, None) => Ty::Scalar(elem),
            (Some(n), None) | (None, Some(n)) => Ty::Vector(elem, n),
            (Some(Some(x)), Some(Some(y))) if x != y => {
                self.err(
                    span,
                    format!("cannot apply `{sym}` to vectors of different lengths: {x} and {y}"),
                );
                return fail;
            }
            (Some(x), Some(y)) => Ty::Vector(elem, x.or(y)),
        };
        (node, ty)
    }

    /// The tests Polars has that give a boolean, and the text functions
    /// they are written with, under Polars' names (filter-by-expression
    /// D174). Each is a function of one value, so a column formula or a
    /// filter answers it a row at a time and Polars a column at a time,
    /// except the four that ask about a value among its column's.
    /// The window functions: `Amount.cum_sum(Date by Account)`, a value down
    /// a column that reads the rows around it. The column is the receiver;
    /// then come a lag or window length where there is one, then the order
    /// key with the partition after it as `by Key`. Over this row's cell
    /// the whole column is given to the call and the row's place, as
    /// `is_unique` is; over a column, each element's answer.
    fn lower_window(
        &mut self,
        name: &str,
        args: &[Expr],
        span: Span,
        sc: &mut Scope,
    ) -> (Node, Ty) {
        let fail = (Node::error(span), Ty::Any);
        let rolling = name.starts_with("rolling_");
        let lagged = matches!(name, "diff" | "pct_change");
        let ranking = name == "rank";
        let usage = match name {
            _ if rolling => format!("Amount.{name}(3), or Amount.{name}(3, Date by Account)"),
            "diff" | "pct_change" => format!("Amount.{name}(), Amount.{name}(2, Date by Account)"),
            "rank" => {
                "Score.rank(), Score.rank(min, desc by Region), Score.rank(by Region)".to_string()
            }
            _ => format!("Amount.{name}(), or Amount.{name}(Date by Account)"),
        };
        if args.is_empty() {
            self.err_help(
                span,
                format!("`{name}` runs down a column, which it is called on"),
                format!("usage: `{usage}`"),
            );
            return fail;
        }
        let mut rest: Vec<&Expr> = args[1..].iter().collect();
        // The partition: `by Key` on the last argument.
        let mut by: Vec<(String, Span)> = Vec::new();
        if let Some(last) = rest.last()
            && let ExprKind::By(inner, keys) = &last.kind
        {
            by = keys.clone();
            let n = rest.len();
            // `by Key` alone has nothing before it.
            if matches!(inner.kind, ExprKind::Own) {
                rest.pop();
            } else {
                rest[n - 1] = inner;
            }
        }
        if rest.iter().any(|e| matches!(e.kind, ExprKind::By(..))) {
            self.err_help(
                span,
                "`by` goes after the last argument only",
                format!("usage: `{usage}`"),
            );
            return fail;
        }
        // A lag or a window length, a whole number written out.
        let mut n: i64 = if lagged { 1 } else { 0 };
        if (lagged || rolling)
            && let Some(first) = rest.first()
            && let ExprKind::Lit(Lit::Int(k, _)) = &first.kind
        {
            if *k < 1 {
                self.err(
                    first.span,
                    format!("`{name}` needs a whole number of 1 or more"),
                );
                return fail;
            }
            n = *k;
            rest.remove(0);
        }
        if rolling && n == 0 {
            self.err_help(
                span,
                format!("`{name}` needs the length of the window"),
                format!("usage: `{usage}`"),
            );
            return fail;
        }
        // `rank` takes words: how ties are numbered, and `desc`.
        let (mut ties, mut desc) = (Ties::Average, false);
        if ranking {
            for e in rest.drain(..) {
                match &e.kind {
                    ExprKind::Name(w) => match w.as_str() {
                        "average" => ties = Ties::Average,
                        "min" => ties = Ties::Min,
                        "max" => ties = Ties::Max,
                        "dense" => ties = Ties::Dense,
                        "ordinal" => ties = Ties::Ordinal,
                        "desc" => desc = true,
                        "asc" => desc = false,
                        other => {
                            self.err_help(
                                e.span,
                                format!("`rank` does not take `{other}`"),
                                "the words are average, min, max, dense, ordinal and desc",
                            );
                            return fail;
                        }
                    },
                    _ => {
                        self.err_help(
                            e.span,
                            "`rank` takes words, not a value",
                            format!("usage: `{usage}`"),
                        );
                        return fail;
                    }
                }
            }
        }
        if rest.len() > 1 {
            self.err_help(
                span,
                format!("`{name}` takes at most one order key, then `by` its partition"),
                format!("usage: `{usage}`"),
            );
            return fail;
        }
        let (recv, rty) = self.lower(&args[0], sc);
        if matches!(recv.kind, Ir::Error) {
            return fail;
        }
        // Over this row's cell, or over a column.
        let (s, row_depth, len) = match (&rty, &recv.kind) {
            (Ty::Scalar(s), Ir::RowCol { depth, .. }) => (*s, Some(*depth), None),
            (Ty::Vector(s, n), _) => (*s, None, *n),
            _ => {
                self.err_help(
                    args[0].span,
                    format!(
                        "`{name}` runs down a column, but this is {}",
                        rty.describe()
                    ),
                    "as `Name.{name}()` in a column's formula, or `Sales.Name.{name}()`"
                        .replace("{name}", name),
                );
                return fail;
            }
        };
        // The sheet the partition keys are columns of.
        let home: Option<usize> = match (&recv.kind, row_depth) {
            (Ir::RowCol { .. }, Some(d)) => Some(sc.frames[sc.frames.len() - 1 - d]),
            (Ir::Column { sheet, .. }, None) => Some(*sheet),
            _ => None,
        };
        let numeric = s.is_numeric() && s != S::Complex;
        let ordered = numeric || s.is_temporal() || s == S::Duration || s.is_quantity();
        let (fits, out, what): (bool, S, &str) = match name {
            "cum_sum" => (numeric || s == S::Duration || s.is_quantity(), s, "numbers"),
            "cum_prod" => (numeric, s, "numbers"),
            "cum_min" | "cum_max" => (ordered, s, "numbers, dates or times"),
            "cum_count" => (true, S::Int, "values"),
            "diff" => {
                let out = if s.is_temporal() {
                    s.shift(true, s).unwrap_or(S::Any)
                } else {
                    s
                };
                (
                    numeric || s.is_temporal() || s == S::Duration || s.is_quantity(),
                    out,
                    "numbers, dates or times",
                )
            }
            "pct_change" => (numeric && s != S::Scientific, S::Float, "numbers"),
            "rank" => (
                ordered || s.is_text(),
                if ties == Ties::Average {
                    S::Float
                } else {
                    S::Int
                },
                "numbers, text, dates or times",
            ),
            "forward_fill" | "backward_fill" => (true, s, "values"),
            "rolling_mean" => (
                numeric || s == S::Duration || s.is_quantity(),
                if s.is_int() || s.is_decimal() {
                    S::Decimal
                } else {
                    s
                },
                "numbers",
            ),
            "rolling_sum" => (numeric || s == S::Duration || s.is_quantity(), s, "numbers"),
            "rolling_min" | "rolling_max" => (ordered, s, "numbers, dates or times"),
            _ => (numeric && s != S::Scientific, S::Float, "numbers"),
        };
        if !fits {
            self.err(
                args[0].span,
                format!("`{name}` needs {what}, but this is {s}"),
            );
            return fail;
        }
        let win = match name {
            "cum_sum" => Win::CumSum,
            "cum_min" => Win::CumMin,
            "cum_max" => Win::CumMax,
            "cum_prod" => Win::CumProd,
            "cum_count" => Win::CumCount,
            "diff" => Win::Diff,
            "pct_change" => Win::PctChange,
            "rank" => Win::Rank(ties),
            "forward_fill" => Win::ForwardFill,
            "backward_fill" => Win::BackwardFill,
            "rolling_sum" => Win::RollingSum,
            "rolling_mean" => Win::RollingMean,
            "rolling_min" => Win::RollingMin,
            "rolling_max" => Win::RollingMax,
            _ => Win::RollingStd,
        };
        let row = row_depth.is_some();
        // A window over the formula's own sheet is one a frame of its
        // columns can answer whole.
        let window_dep = if row_depth == Some(0) {
            DepKind::Frame
        } else {
            DepKind::Whole
        };
        let mut call: Vec<Node> = Vec::new();
        // The column itself, whole.
        match (&recv.kind, row_depth, home) {
            (Ir::RowCol { col, .. }, Some(_), Some(t)) => {
                self.deps.push((DepNode::Col(t, *col), window_dep));
                call.push(Node::new(
                    Ir::Column {
                        sheet: t,
                        col: *col,
                    },
                    span,
                ));
            }
            _ => call.push(recv),
        }
        call.push(Node::new(Ir::Lit(Lit::Int(n, Base::Dec)), span));
        // The order key.
        let mut order = false;
        if !ranking && let Some(key) = rest.first() {
            let (kn, kty) = self.lower(key, sc);
            if matches!(kn.kind, Ir::Error) {
                return fail;
            }
            order = true;
            match (&kn.kind, &kty, home) {
                (Ir::RowCol { depth, col }, Ty::Scalar(_), Some(t))
                    if Some(*depth) == row_depth =>
                {
                    self.deps.push((DepNode::Col(t, *col), window_dep));
                    call.push(Node::new(
                        Ir::Column {
                            sheet: t,
                            col: *col,
                        },
                        span,
                    ));
                }
                (_, Ty::Vector(..), _) if !row => call.push(kn),
                _ => {
                    self.err_help(
                        key.span,
                        "the order key must be a column of the same sheet",
                        format!("usage: `{usage}`"),
                    );
                    return fail;
                }
            }
        }
        // The partition keys, columns of the same sheet.
        let mut parts = 0u8;
        for (key, at) in &by {
            let Some(t) = home else {
                self.err(*at, "`by` needs a column of a sheet to partition by");
                return fail;
            };
            let Some(c) = self.find_col(t, key) else {
                let tt = SheetTy {
                    sheet: t,
                    cols: self.all_cols(t),
                    rows: None,
                    kind: DepKind::Whole,
                };
                self.no_column(&tt, key, *at);
                return fail;
            };
            self.col_refs.push((*at, t, c));
            self.deps.push((DepNode::Col(t, c), window_dep));
            call.push(Node::new(Ir::Column { sheet: t, col: c }, span));
            parts += 1;
        }
        if let Some(depth) = row_depth {
            call.push(Node::new(Ir::RowIndex { depth }, span));
        }
        let spec = Spec {
            win,
            desc,
            order,
            parts,
            row,
        };
        let ty = if row {
            Ty::Scalar(out)
        } else {
            Ty::Vector(out, len)
        };
        (Node::new(Ir::Call(Func::Window(spec), call), span), ty)
    }

    /// `x.fmt("'.2f")`: a value, or each of a column's, as text in a format.
    /// `a xx n` and `a ++ b`: vectors made of values, vectors and ranges,
    /// laid end to end.
    fn lower_list(&mut self, name: &str, args: &[Expr], span: Span, sc: &mut Scope) -> (Node, Ty) {
        let fail = (Node::new(Ir::Error, span), Ty::Any);
        // What each part holds: a value, or the values of a vector or a
        // range, which are whole numbers.
        let part = |ck: &mut Checker, sc: &mut Scope, e: &Expr| -> Option<(Node, S)> {
            let (node, ty) = ck.lower(e, sc);
            let s = match ty {
                Ty::Any => S::Any,
                Ty::Scalar(s) | Ty::Vector(s, _) => s,
                Ty::Range => S::Int,
                other => {
                    if !matches!(node.kind, Ir::Error) {
                        ck.err_help(
                            e.span,
                            format!(
                                "`{name}` takes values, vectors and ranges, but this is {}",
                                other.describe()
                            ),
                            "take a column of a sheet with `.Name`",
                        );
                    }
                    return None;
                }
            };
            Some((node, s))
        };
        if name == "xx" {
            let Some((value, s)) = part(self, sc, &args[0]) else {
                return fail;
            };
            let (count, cty) = self.lower(&args[1], sc);
            if !cty.is_whole() {
                if !matches!(count.kind, Ir::Error) {
                    self.err_help(
                        args[1].span,
                        format!(
                            "`xx` needs a whole number of times, but this is {}",
                            cty.describe()
                        ),
                        "usage: `'Q' xx 3`, `[1, 2] xx 2`",
                    );
                }
                return fail;
            }
            return (
                Node::new(Ir::Call(Func::Repeat, vec![value, count]), span),
                Ty::Vector(s, None),
            );
        }
        let (Some((a, sa)), Some((b, sb))) = (part(self, sc, &args[0]), part(self, sc, &args[1]))
        else {
            return fail;
        };
        let s = match sa.join(sb) {
            Some(s) => s,
            None => {
                self.err(span, format!("`++` joins {sa} and {sb}, which do not mix"));
                return fail;
            }
        };
        (
            Node::new(Ir::Call(Func::Concat, vec![a, b]), span),
            Ty::Vector(s, None),
        )
    }

    fn lower_fmt(&mut self, args: &[Expr], span: Span, sc: &mut Scope) -> (Node, Ty) {
        let fail = (Node::error(span), Ty::Any);
        if args.len() != 2 {
            self.err_help(
                span,
                format!(
                    "`fmt` takes a value and a format, found {} arguments",
                    args.len()
                ),
                "usage: `Sales.Price.fmt('.2f')`".to_string(),
            );
            return fail;
        }
        let (val, vty) = self.lower(&args[0], sc);
        let (spec, sty) = self.lower(&args[1], sc);
        if matches!(val.kind, Ir::Error) || matches!(spec.kind, Ir::Error) {
            return fail;
        }
        if !matches!(&sty, Ty::Any) && !matches!(&sty, Ty::Scalar(s) if *s == S::Any || s.is_text())
        {
            self.err_help(
                args[1].span,
                format!(
                    "`fmt` needs a format as text, but this is {}",
                    sty.describe()
                ),
                "usage: `Sales.Price.fmt('.2f')`".to_string(),
            );
            return fail;
        }
        let ty = match &vty {
            Ty::Any => Ty::Scalar(S::String),
            Ty::Scalar(_) => Ty::Scalar(S::String),
            Ty::Vector(_, n) => Ty::Vector(S::String, *n),
            other => {
                self.err(
                    args[0].span,
                    format!(
                        "`fmt` needs a value or a column, but this is {}",
                        other.describe()
                    ),
                );
                return fail;
            }
        };
        // A format written out is checked here, against what it formats.
        if let ExprKind::Lit(Lit::String(text)) = &args[1].kind
            && let Ty::Scalar(s) | Ty::Vector(s, _) = &vty
            && *s != S::Any
            && let Err(why) = Format::read_for(text, *s)
        {
            self.err(args[1].span, why);
            return fail;
        }
        if let Ty::Scalar(s) | Ty::Vector(s, _) = &vty {
            self.last_fmt = Some((span, *s));
        }
        (Node::new(Ir::Call(Func::Fmt, vec![val, spec]), span), ty)
    }

    /// A column formula that ends in `fmt` with a number's format written
    /// out gives the column the number and that format, not text: the value,
    /// its type and the format. `Err` gives back any other formula's node.
    /// `node` is what `e` was just lowered to.
    fn column_fmt(&mut self, e: &Expr, node: Node) -> Result<(Node, S, Format), Node> {
        let ExprKind::Call(_, _, args) = &e.kind else {
            return Err(node);
        };
        let Some(ExprKind::Lit(Lit::String(text))) = args.get(1).map(|a| &a.kind) else {
            return Err(node);
        };
        let Some((span, s)) = self.last_fmt else {
            return Err(node);
        };
        let numeric = s != S::Any && (s.is_numeric() || s.is_quantity() || s == S::Duration);
        if span != e.span || !numeric {
            return Err(node);
        }
        let Ok(format @ (Format::Number(_) | Format::Scientific(_) | Format::Quantity(_))) =
            Format::read_for(text, s)
        else {
            return Err(node);
        };
        let value = |kind| match kind {
            Ir::Call(Func::Fmt, mut args) => Ok(args.swap_remove(0)),
            kind => Err(Node::new(kind, span)),
        };
        let span_of = node.span;
        match node.kind {
            // One value of a column, as a cell takes it.
            Ir::Single(inner) => match value(inner.kind) {
                Ok(v) => Ok((Node::new(Ir::Single(Box::new(v)), span_of), s, format)),
                Err(back) => Err(Node::new(Ir::Single(Box::new(back)), span_of)),
            },
            kind => value(kind).map(|v| (v, s, format)),
        }
    }

    fn lower_test(&mut self, name: &str, args: &[Expr], span: Span, sc: &mut Scope) -> (Node, Ty) {
        let fail = (Node::error(span), Ty::Any);
        let two = matches!(
            name,
            "starts_with" | "ends_with" | "contains" | "matches" | "contains_any"
        );
        let usage = match name {
            "starts_with" => "Name.starts_with('A')".to_string(),
            "ends_with" => "Name.ends_with('son')".to_string(),
            "contains" => "Name.contains('an')".to_string(),
            "matches" => "Name.matches('^A.*n$')".to_string(),
            "contains_any" => "Name.contains_any(['an', 'en'])".to_string(),
            "is_leap_year" => "Placed.is_leap_year()".to_string(),
            "len_chars" | "to_lowercase" | "to_uppercase" => format!("Name.{name}()"),
            "is_finite" | "is_infinite" => format!("Price.{name}()"),
            _ => format!("Sales.Name.{name}()"),
        };
        let want = if two { 2 } else { 1 };
        if args.len() != want {
            self.err_help(
                span,
                format!(
                    "`{name}` takes {want} argument{}, found {}",
                    if want == 1 { "" } else { "s" },
                    args.len()
                ),
                format!("usage: `{usage}`"),
            );
            return fail;
        }
        // `x.is_in(list)` is `x in list` (D173), with `fill_null` below.
        // `starts_with('A'..'C')`: the first letter in a range, which is a
        // pair of comparisons and no slicing (D167).
        if name == "starts_with"
            && let ExprKind::Binary(
                op @ (BinOp::Range | BinOp::RangeEx | BinOp::RangeFrom | BinOp::RangeBoth),
                lo,
                hi,
            ) = &args[1].kind
        {
            let letter = |e: &Expr| match &e.kind {
                ExprKind::Lit(Lit::String(s)) if s.chars().count() == 1 => s.chars().next(),
                _ => None,
            };
            let next = |c: char| char::from_u32(c as u32 + 1);
            let after = matches!(op, BinOp::RangeFrom | BinOp::RangeBoth);
            let before = matches!(op, BinOp::RangeEx | BinOp::RangeBoth);
            let bounds = letter(lo).zip(letter(hi)).and_then(|(lo, hi)| {
                let from = if after { next(lo)? } else { lo };
                let to = if before { hi } else { next(hi)? };
                Some((from, to))
            });
            let Some((from, to)) = bounds else {
                self.err_help(
                    args[1].span,
                    "a range in `starts_with` is of single letters",
                    "as `Name.starts_with('A'..'C')`",
                );
                return fail;
            };
            let text = |c: char| Expr {
                kind: ExprKind::Lit(Lit::String(c.to_string())),
                span: args[1].span,
            };
            let compare = |op: BinOp, c: char| Expr {
                kind: ExprKind::Binary(op, Box::new(args[0].clone()), Box::new(text(c))),
                span,
            };
            let form = Expr {
                kind: ExprKind::Binary(
                    BinOp::And,
                    Box::new(compare(BinOp::Ge, from)),
                    Box::new(compare(BinOp::Lt, to)),
                ),
                span,
            };
            return self.lower(&form, sc);
        }
        let column = matches!(
            name,
            "is_unique" | "is_duplicated" | "is_first_distinct" | "is_last_distinct"
        );
        let (takes, gives, what): (fn(S) -> bool, S, &str) = match name {
            "is_finite" | "is_infinite" => (S::is_numeric, S::Boolean, "a number"),
            "is_leap_year" => (
                |s| matches!(s, S::Date | S::Datetime),
                S::Boolean,
                "a Date or a Datetime",
            ),
            "len_chars" => (S::is_text, S::Int, "text"),
            "to_lowercase" | "to_uppercase" => (S::is_text, S::String, "text"),
            _ if column => (|_| true, S::Boolean, "a value"),
            _ => (S::is_text, S::Boolean, "text"),
        };
        let (arg, aty) = self.lower(&args[0], sc);
        let ty = match &aty {
            Ty::Any | Ty::Scalar(S::Any) => Ty::Scalar(gives),
            Ty::Scalar(s) if takes(*s) => Ty::Scalar(gives),
            Ty::Vector(s, n) if *s == S::Any || takes(*s) => Ty::Vector(gives, *n),
            other => {
                if !matches!(arg.kind, Ir::Error) {
                    self.err(
                        args[0].span,
                        format!("`{name}` needs {what}, but this is {}", other.describe()),
                    );
                }
                return fail;
            }
        };
        let func = match name {
            "is_finite" => Func::IsFinite,
            "is_infinite" => Func::IsInfinite,
            "is_leap_year" => Func::IsLeapYear,
            "len_chars" => Func::LenChars,
            "to_lowercase" => Func::ToLowercase,
            "to_uppercase" => Func::ToUppercase,
            "starts_with" => Func::StartsWith,
            "ends_with" => Func::EndsWith,
            "contains" => Func::Contains,
            "matches" => Func::Matches,
            "contains_any" => Func::ContainsAny,
            "is_unique" => Func::IsUnique,
            "is_duplicated" => Func::IsDuplicated,
            "is_first_distinct" => Func::IsFirstDistinct,
            _ => Func::IsLastDistinct,
        };
        let mut call = vec![arg];
        if two {
            let (pat, pty) = self.lower(&args[1], sc);
            let text = |s: &S| *s == S::Any || s.is_text();
            let fits = match (&pty, name) {
                (Ty::Any, _) => true,
                (Ty::Vector(s, _), "contains_any") => text(s),
                (Ty::Scalar(s), n) if n != "contains_any" => text(s),
                _ => false,
            };
            if !fits {
                if !matches!(pat.kind, Ir::Error) {
                    let looked = if name == "contains_any" {
                        "a vector of texts"
                    } else {
                        "text"
                    };
                    self.err_help(
                        args[1].span,
                        format!(
                            "`{name}` looks for {looked}, but this is {}",
                            pty.describe()
                        ),
                        format!("usage: `{usage}`"),
                    );
                }
                return fail;
            }
            // A regex written out is checked here, not met a row at a time.
            if name == "matches"
                && let ExprKind::Lit(Lit::String(re)) = &args[1].kind
                && let Err(e) = regex::Regex::new(re)
            {
                let why = e.to_string();
                let last = why.lines().last().unwrap_or("").trim().to_string();
                self.err(args[1].span, format!("this is not a regex: {last}"));
                return fail;
            }
            call.push(pat);
        }
        // A value among its column's: over a vector each element's answer;
        // over this row's cell, the column is given too, and the row's place.
        if column && !matches!(ty, Ty::Vector(..)) {
            let Ir::RowCol { depth, col } = call[0].kind else {
                if !matches!(call[0].kind, Ir::Error) {
                    self.err_help(
                        args[0].span,
                        format!(
                            "`{name}` asks about a value among its column's, so it takes a column"
                        ),
                        format!(
                            "as `Name.{name}()` in a column's formula, or `Sales.Name.{name}()`"
                        ),
                    );
                }
                return fail;
            };
            let t = sc.frames[sc.frames.len() - 1 - depth];
            self.deps.push((DepNode::Col(t, col), DepKind::Whole));
            call.push(Node::new(Ir::Column { sheet: t, col }, span));
            call.push(Node::new(Ir::RowIndex { depth }, span));
        }
        (Node::new(Ir::Call(func, call), span), ty)
    }

    fn lower_call(
        &mut self,
        name: &str,
        name_span: Span,
        args: &[Expr],
        span: Span,
        sc: &mut Scope,
    ) -> (Node, Ty) {
        let fail = (Node::error(span), Ty::Any);
        let spliced;
        let args = if matches!(name, "select" | "sort") {
            spliced = self.spliced(args, 1);
            &spliced[..]
        } else {
            args
        };
        let arity = |ck: &mut Checker, want: usize, usage: &str| {
            if args.len() == want {
                true
            } else {
                ck.err_help(
                    span,
                    format!(
                        "`{name}` takes {want} argument{}, found {}",
                        if want == 1 { "" } else { "s" },
                        args.len()
                    ),
                    format!("usage: `{usage}`"),
                );
                false
            }
        };
        match name {
            "sum" | "mean" | "min" | "max" | "count" | "len" | "median" | "product" | "first"
            | "last" => {
                // Any number of vectors, or single values among them, taken
                // together: `sum([A; 0..2], [A; 5])`.
                if args.is_empty() {
                    arity(self, 1, &format!("Sales.Revenue.{name}()"));
                    return fail;
                }
                let many = args.len() > 1;
                let func = match name {
                    "sum" => Func::Sum,
                    "mean" => Func::Mean,
                    "min" => Func::Min,
                    "max" => Func::Max,
                    "count" => Func::Count,
                    "median" => Func::Median,
                    "product" => Func::Product,
                    "first" => Func::First,
                    "last" => Func::Last,
                    _ => Func::Len,
                };
                let mut nodes = Vec::new();
                let mut joined: Option<S> = None;
                let mut any = false;
                for a in args {
                    let (arg, aty) = self.lower(a, sc);
                    let (arg, s) = match aty {
                        Ty::Any => {
                            any = true;
                            (arg, S::Any)
                        }
                        Ty::Scalar(s) if many => (arg, s),
                        Ty::Vector(s, _) => (arg, s),
                        Ty::Range => (arg, S::Int),
                        Ty::Sheet(_) if func == Func::Len && !many => {
                            return (
                                Node::new(Ir::Call(func, vec![arg]), span),
                                Ty::Scalar(S::Int),
                            );
                        }
                        Ty::Sheet(_) if func == Func::Count && !many => {
                            self.err_help(
                                a.span,
                                "`count` counts the values of a column, not the rows of a sheet",
                                "for the rows of a sheet, write `len`",
                            );
                            return fail;
                        }
                        // The cells of one row, such as `[*-4..*-1; *]`.
                        Ty::Row(tt) => {
                            let mut s: Option<Option<S>> = None;
                            for &c in tt.cols.iter() {
                                self.deps.push((DepNode::Col(tt.sheet, c), tt.kind));
                                let ty = self.col_type(tt.sheet, c);
                                s = Some(match s {
                                    None => Some(ty),
                                    Some(so_far) => so_far.and_then(|x| x.join(ty)),
                                });
                            }
                            match s {
                                Some(Some(s)) => (arg, s),
                                None => (arg, S::Any),
                                Some(None) => {
                                    self.err_help(
                                    a.span,
                                    format!("`{name}` needs values of one type, but the columns of this row differ"),
                                    "select columns of the same type, for example `[1..3; *]`",
                                );
                                    return fail;
                                }
                            }
                        }
                        // A block of cells, such as `[0..1; 2..5]`: every cell
                        // of it, when its columns are of one type.
                        Ty::Sheet(tt) if tt.cols.len() > 1 => {
                            let mut s: Option<S> = None;
                            for &c in tt.cols.iter() {
                                self.deps.push((DepNode::Col(tt.sheet, c), tt.kind));
                                let ty = self.col_type(tt.sheet, c);
                                s = match s {
                                    None => Some(ty),
                                    Some(so_far) => match so_far.join(ty) {
                                        Some(j) => Some(j),
                                        None => {
                                            self.err_help(
                                            a.span,
                                            format!("`{name}` needs values of one type, but the columns of this block differ"),
                                            "select columns of the same type, for example `[1..3; 0..5]`",
                                        );
                                            return fail;
                                        }
                                    },
                                };
                            }
                            (arg, s.unwrap_or(S::Any))
                        }
                        Ty::Sheet(tt) if tt.cols.len() == 1 => {
                            let c = tt.cols[0];
                            self.deps.push((DepNode::Col(tt.sheet, c), tt.kind));
                            let s = self.col_type(tt.sheet, c);
                            let arg_span = arg.span;
                            (
                                Node::new(
                                    Ir::Field {
                                        base: Box::new(arg),
                                        col: c,
                                    },
                                    arg_span,
                                ),
                                s,
                            )
                        }
                        other => {
                            self.err_help(
                                a.span,
                                format!(
                                    "`{name}` needs a vector, but this is {}",
                                    other.describe()
                                ),
                                "select one column, for example `Sheet1.A`",
                            );
                            return fail;
                        }
                    };
                    joined = match joined {
                        None => Some(s),
                        Some(so_far) => match so_far.join(s) {
                            Some(j) => Some(j),
                            None => {
                                self.err_help(
                                a.span,
                                format!("`{name}` needs values of one type, but this is {s} and the rest {so_far}"),
                                "take values of the same type together",
                            );
                                return fail;
                            }
                        },
                    };
                    nodes.push(arg);
                }
                if any {
                    return (Node::new(Ir::Call(func, nodes), span), Ty::Any);
                }
                let s = joined.unwrap_or(S::Any);
                let out = match func {
                    Func::Count | Func::Len => S::Int,
                    // A length of time adds up, and has an average.
                    Func::Sum | Func::Mean | Func::Median if s == S::Duration => s,
                    // Colors add up as vectors do.
                    Func::Sum | Func::Mean if s == S::Color => s,
                    // Quantities add up, and have a mean and a middle, in a
                    // unit (add-si-units); their product has another.
                    Func::Sum | Func::Mean | Func::Median if s.is_quantity() => s,
                    Func::Product if s.is_quantity() => S::Any,
                    Func::Sum | Func::Mean | Func::Median | Func::Product if !s.is_numeric() => {
                        self.err(span, format!("cannot take the `{name}` of {s} values"));
                        return fail;
                    }
                    Func::Mean | Func::Median if s.is_int() || s.is_decimal() => S::Decimal,
                    Func::Min | Func::Max if matches!(s, S::Boolean | S::Complex | S::Color) => {
                        self.err(span, format!("{s} values have no order for `{name}`"));
                        return fail;
                    }
                    _ => s,
                };
                let call = Node::new(Ir::Call(func, nodes), span);
                // A mean or a middle of exact numbers is a quotient, and is
                // rounded once to the places its type has.
                let call = match (func, out) {
                    (Func::Mean | Func::Median, S::Decimal | S::Percent) => {
                        Node::new(Ir::Call(Func::Settle(DEFAULT_SCALE), vec![call]), span)
                    }
                    _ => call,
                };
                (call, Ty::Scalar(out))
            }
            // One vector and a number: the degrees of freedom to subtract,
            // or the fraction of the way through.
            // Selections written as functions, each the selection it is
            // equivalent to: no new IR and nothing new to evaluate.
            // The function spellings of `//` and `in`, which already mean
            // exactly this.
            // The gates and the aggregates of `Boolean`s, each written out in
            // what there already is: no new IR, and the same rule for an
            // empty value as `and` and `or` have.
            "xor" | "nand" | "nor" => {
                if !arity(self, 2, &format!("{name}(A, B)")) {
                    return fail;
                }
                let at = |kind| Expr { kind, span };
                let bin = |op, a: Expr, b: Expr| at(ExprKind::Binary(op, Box::new(a), Box::new(b)));
                let not = |a: Expr| at(ExprKind::Unary(UnOp::Not, Box::new(a)));
                let (a, b) = (args[0].clone(), args[1].clone());
                let form = match name {
                    "nand" => not(bin(BinOp::And, a, b)),
                    "nor" => not(bin(BinOp::Or, a, b)),
                    _ => bin(
                        BinOp::And,
                        bin(BinOp::Or, a.clone(), b.clone()),
                        not(bin(BinOp::And, a, b)),
                    ),
                };
                self.lower(&form, sc)
            }
            "all" | "any" | "none" => {
                if !arity(self, 1, &format!("Board.A.{name}()")) {
                    return fail;
                }
                let at = |kind| Expr { kind, span };
                let call = |f: &str, x: &Expr| {
                    at(ExprKind::Call(f.to_string(), name_span, vec![x.clone()]))
                };
                let bin = |op, a: Expr, b: Expr| at(ExprKind::Binary(op, Box::new(a), Box::new(b)));
                // Empty values are left out, as `sum` and `count` leave
                // them: how many are true, against how many there are.
                let x = &args[0];
                let trues = call("sum", &call("Integer", x));
                let form = match name {
                    "all" => bin(BinOp::Eq, trues, call("count", x)),
                    "any" => bin(BinOp::Gt, trues, at(ExprKind::Lit(Lit::Int(0, Base::Dec)))),
                    _ => bin(BinOp::Eq, trues, at(ExprKind::Lit(Lit::Int(0, Base::Dec)))),
                };
                self.lower(&form, sc)
            }
            "fill_null" | "is_in" => {
                let op = if name == "fill_null" {
                    BinOp::Fallback
                } else {
                    BinOp::In
                };
                if !arity(self, 2, &format!("{name}(x, y)")) {
                    return fail;
                }
                let form = Expr {
                    kind: ExprKind::Binary(
                        op,
                        Box::new(args[0].clone()),
                        Box::new(args[1].clone()),
                    ),
                    span,
                };
                self.lower(&form, sc)
            }
            "is_finite" | "is_infinite" | "is_leap_year" | "len_chars" | "to_lowercase"
            | "to_uppercase" | "starts_with" | "ends_with" | "contains" | "matches"
            | "contains_any" | "is_unique" | "is_duplicated" | "is_first_distinct"
            | "is_last_distinct" => self.lower_test(name, args, span, sc),
            "fmt" => self.lower_fmt(args, span, sc),
            "rand" => {
                if !arity(self, 0, "rand()") {
                    return fail;
                }
                (
                    Node::new(Ir::Call(Func::Rand, Vec::new()), span),
                    Ty::Scalar(S::Float),
                )
            }
            "xx" | "++" => self.lower_list(name, args, span, sc),
            "roll" | "pick" => {
                if args.is_empty() || args.len() > 2 {
                    self.err_help(
                        span,
                        format!("`{name}` takes a column and, if you want more than one, a count"),
                        format!("usage: `Sales.Item.{name}()` or `Sales.Item.{name}(3)`"),
                    );
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                let s = match aty {
                    Ty::Any => S::Any,
                    Ty::Vector(s, _) => s,
                    Ty::Range => S::Int,
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err(
                                args[0].span,
                                format!(
                                    "`{name}` takes from a column, but this is {}",
                                    other.describe()
                                ),
                            );
                        }
                        return fail;
                    }
                };
                let mut nodes = vec![arg];
                if let Some(n) = args.get(1) {
                    let (count, nty) = self.lower(n, sc);
                    if !nty.is_whole() {
                        if !matches!(count.kind, Ir::Error) {
                            self.err(
                                n.span,
                                format!(
                                    "`{name}` needs a whole number to take, but this is {}",
                                    nty.describe()
                                ),
                            );
                        }
                        return fail;
                    }
                    nodes.push(count);
                }
                let ty = if nodes.len() == 2 {
                    Ty::Vector(s, None)
                } else {
                    Ty::Scalar(s)
                };
                let func = if name == "roll" {
                    Func::Roll
                } else {
                    Func::Pick
                };
                (Node::new(Ir::Call(func, nodes), span), ty)
            }
            "cum_sum" | "cum_min" | "cum_max" | "cum_prod" | "cum_count" | "diff"
            | "pct_change" | "rank" | "forward_fill" | "backward_fill" | "rolling_sum"
            | "rolling_mean" | "rolling_min" | "rolling_max" | "rolling_std" => {
                self.lower_window(name, args, span, sc)
            }
            "is_null" | "is_not_null" | "is_nan" | "is_not_nan" => {
                if !arity(self, 1, &format!("Sheet.Column.{name}()")) {
                    return fail;
                }
                // The negative one is the positive one, negated.
                if let Some(positive) = name.strip_prefix("is_not_") {
                    let inner = Expr {
                        kind: ExprKind::Call(
                            format!("is_{positive}"),
                            name_span,
                            vec![args[0].clone()],
                        ),
                        span,
                    };
                    let form = Expr {
                        kind: ExprKind::Unary(UnOp::Not, Box::new(inner)),
                        span,
                    };
                    return self.lower(&form, sc);
                }
                let (arg, aty) = self.lower(&args[0], sc);
                let ty = match aty {
                    Ty::Vector(_, n) => Ty::Vector(S::Boolean, n),
                    Ty::Any | Ty::Scalar(_) => Ty::Scalar(S::Boolean),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err(
                                args[0].span,
                                format!("`{name}` needs a value, but this is {}", other.describe()),
                            );
                        }
                        return fail;
                    }
                };
                let func = if name == "is_nan" {
                    Func::IsNan
                } else {
                    Func::IsNull
                };
                (Node::new(Ir::Call(func, vec![arg]), span), ty)
            }
            // `cast(x, Int)`, the Polars spelling of `Int(x)`.
            "cast" => {
                if !arity(self, 2, "cast(x, Int)") {
                    return fail;
                }
                let ExprKind::Name(to_name) = &args[1].kind else {
                    self.err_help(
                        args[1].span,
                        "`cast` takes the name of a type",
                        "usage: `cast(x, Int)`",
                    );
                    return fail;
                };
                let Some(to) = S::from_name(to_name) else {
                    self.err(args[1].span, format!("unknown type `{to_name}`"));
                    return fail;
                };
                let to_name = to_name.clone();
                let (arg, aty) = self.lower(&args[0], sc);
                self.convert(&to_name, to, arg, aty, args[0].span, span)
            }
            "head" | "tail" | "shift" => {
                let usage = match name {
                    "head" => "Sales |> head(5)",
                    "tail" => "Sales |> tail(5)",
                    _ => "Sales.Revenue.shift(1)",
                };
                if !arity(self, 2, usage) {
                    return fail;
                }
                let at = |kind| Expr { kind, span };
                let n = Box::new(args[1].clone());
                let slot = match name {
                    // The first `n` rows.
                    "head" => at(ExprKind::Unary(UnOp::UpTo, n)),
                    // From `n` back of the end to the end.
                    "tail" => at(ExprKind::Binary(
                        BinOp::Range,
                        Box::new(at(ExprKind::Unary(UnOp::Neg, n))),
                        Box::new(at(ExprKind::Lit(Lit::Int(-1, Base::Dec)))),
                    )),
                    // The row `n` back of this one.
                    _ => at(ExprKind::Binary(
                        BinOp::Sub,
                        Box::new(at(ExprKind::Cursor)),
                        n,
                    )),
                };
                let (b, bty) = self.lower(&args[0], sc);
                // A sheet takes `[columns; rows]` and a column takes the
                // rows alone.
                let slots: Vec<Option<&Expr>> = if matches!(bty, Ty::Sheet(_)) {
                    vec![None, Some(&slot)]
                } else {
                    vec![Some(&slot)]
                };
                self.index(b, bty, &slots, span, sc)
            }
            "std" | "var" | "quantile" => {
                let takes_q = name == "quantile";
                let usage = if takes_q {
                    "Sheet.Column.quantile(0.9)".to_string()
                } else {
                    format!("Sheet.Column.{name}()")
                };
                let wrong = if takes_q {
                    args.len() != 2
                } else {
                    args.is_empty() || args.len() > 2
                };
                if wrong {
                    self.err_help(
                        span,
                        format!(
                            "`{name}` takes {} arguments, found {}",
                            if takes_q { "2" } else { "1 or 2" },
                            args.len()
                        ),
                        format!("usage: `{usage}`"),
                    );
                    return fail;
                }
                let (v, vty) = self.lower(&args[0], sc);
                let numeric = match vty {
                    Ty::Any => true,
                    Ty::Vector(s, _) => s.is_numeric() || s == S::Any,
                    _ => false,
                };
                if !numeric {
                    if !matches!(v.kind, Ir::Error) {
                        self.err_help(
                            args[0].span,
                            format!(
                                "`{name}` needs a vector of numbers, but this is {}",
                                vty.describe()
                            ),
                            "select one column, for example `Sheet1.A`",
                        );
                    }
                    return fail;
                }
                let mut nodes = vec![v];
                if let Some(a) = args.get(1) {
                    let (n, nty) = self.lower(a, sc);
                    let ok = matches!(nty, Ty::Any | Ty::Scalar(S::Any))
                        || matches!(nty, Ty::Scalar(s) if s.is_numeric());
                    if !ok {
                        if !matches!(n.kind, Ir::Error) {
                            self.err(
                                a.span,
                                format!(
                                    "`{name}` needs a single number, but this is {}",
                                    nty.describe()
                                ),
                            );
                        }
                        return fail;
                    }
                    nodes.push(n);
                }
                let func = match name {
                    "std" => Func::Std,
                    "var" => Func::Var,
                    _ => Func::Quantile,
                };
                // A variance is exact where its values are, a standard
                // deviation needs a root, and a quantile taken at the
                // nearest value is one of the values.
                let s = match vty {
                    Ty::Vector(s, _) => s,
                    _ => S::Any,
                };
                if s.is_quantity() && matches!(func, Func::Std | Func::Var) {
                    self.err_help(
                        span,
                        format!("`{name}` of quantities is not supported"),
                        "take the values of the quantities with `.Float()` after converting them \
                         to one unit, or use `min`, `max`, `mean` and `median`",
                    );
                    return fail;
                }
                let ty = match func {
                    _ if s == S::Any => Ty::Any,
                    Func::Std => Ty::Scalar(S::Float),
                    Func::Var if s == S::Scientific => Ty::Scalar(S::Float),
                    Func::Var if s.is_int() || s.is_decimal() => Ty::Scalar(S::Decimal),
                    _ => Ty::Scalar(s),
                };
                (Node::new(Ir::Call(func, nodes), span), ty)
            }
            "add_months" | "month_end" | "month_start" => {
                let months = name == "add_months";
                let shape = if months {
                    "add_months(x, n)"
                } else {
                    "month_end(x)"
                };
                if !arity(self, if months { 2 } else { 1 }, shape) {
                    return fail;
                }
                let (date, dty) = self.lower(&args[0], sc);
                let dated = |s: S| matches!(s, S::Any | S::Date | S::Datetime);
                let ty = match dty {
                    Ty::Any => Ty::Any,
                    Ty::Scalar(s) if dated(s) => Ty::Scalar(s),
                    Ty::Vector(s, n) if dated(s) => Ty::Vector(s, n),
                    other => {
                        self.err(
                            args[0].span,
                            format!("`{name}` takes a date, found {}", other.describe()),
                        );
                        return fail;
                    }
                };
                let mut nodes = vec![date];
                if months {
                    let (n, nty) = self.lower(&args[1], sc);
                    if !whole_enough(&nty, &args[1]) {
                        self.err(
                            args[1].span,
                            format!("a number of months must be Int, found {}", nty.describe()),
                        );
                    }
                    nodes.push(n);
                }
                let func = match name {
                    "add_months" => Func::AddMonths,
                    "month_end" => Func::EndOfMonth,
                    _ => Func::StartOfMonth,
                };
                (Node::new(Ir::Call(func, nodes), span), ty)
            }
            "succ" => {
                if !arity(self, 1, "succ(x)") {
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                let ty = match aty {
                    Ty::Any => Ty::Any,
                    Ty::Scalar(s) if s.is_numeric() || matches!(s, S::String | S::Any) => {
                        Ty::Scalar(s)
                    }
                    Ty::Vector(s, n) if s.is_numeric() || matches!(s, S::String | S::Any) => {
                        Ty::Vector(s, n)
                    }
                    other => {
                        self.err(
                            args[0].span,
                            format!("`succ` takes a number or text, found {}", other.describe()),
                        );
                        return fail;
                    }
                };
                (Node::new(Ir::Call(Func::Succ, vec![arg]), span), ty)
            }
            "factorial" => {
                if !arity(self, 1, "factorial(n)") {
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                let ty = match aty {
                    Ty::Any => Ty::Any,
                    Ty::Scalar(s) if matches!(s, S::Int | S::Any) => Ty::Scalar(s),
                    Ty::Vector(s, n) if matches!(s, S::Int | S::Any) => Ty::Vector(s, n),
                    other => {
                        self.err(
                            args[0].span,
                            format!("`!` takes a whole number, found {}", other.describe()),
                        );
                        return fail;
                    }
                };
                (Node::new(Ir::Call(Func::Factorial, vec![arg]), span), ty)
            }
            "today" | "now" => {
                if !arity(self, 0, &format!("{name}()")) {
                    return fail;
                }
                let (func, s) = if name == "today" {
                    (Func::Today, S::Date)
                } else {
                    (Func::Now, S::Datetime)
                };
                (Node::new(Ir::Call(func, Vec::new()), span), Ty::Scalar(s))
            }
            "year" | "month" | "day" | "weekday" | "hour" | "minute" | "second" | "millisecond"
            | "microsecond" | "nanosecond" | "date" | "time" | "quarter" | "week"
            | "ordinal_day" => {
                if !arity(self, 1, &format!("Orders.Placed.{name}()")) {
                    return fail;
                }
                let (func, from, out) = match name {
                    "year" => (Func::Year, S::Date, S::Int),
                    "month" => (Func::Month, S::Date, S::Int),
                    "day" => (Func::Day, S::Date, S::Int),
                    "weekday" => (Func::Weekday, S::Date, S::Int),
                    "quarter" => (Func::Quarter, S::Date, S::Int),
                    "week" => (Func::Week, S::Date, S::Int),
                    "ordinal_day" => (Func::OrdinalDay, S::Date, S::Int),
                    "hour" => (Func::Hour, S::Clock, S::Int),
                    "minute" => (Func::Minute, S::Clock, S::Int),
                    "second" => (Func::Second, S::Clock, S::Int),
                    // The fraction of a second, each as a whole number of
                    // its own unit: `09:30:00.5` is 500 milliseconds.
                    "millisecond" => (Func::Millisecond, S::Clock, S::Int),
                    "microsecond" => (Func::Microsecond, S::Clock, S::Int),
                    "nanosecond" => (Func::Nanosecond, S::Clock, S::Int),
                    "date" => (Func::DateOf, S::Date, S::Date),
                    _ => (Func::TimeOf, S::Clock, S::Clock),
                };
                let (arg, aty) = self.lower(&args[0], sc);
                let fits = |s: S| matches!(s, S::Any | S::Datetime) || s == from;
                let ty = match aty {
                    Ty::Any | Ty::Scalar(S::Any) => Ty::Scalar(out),
                    Ty::Scalar(s) if fits(s) => Ty::Scalar(out),
                    Ty::Vector(s, n) if fits(s) => Ty::Vector(out, n),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err(
                                args[0].span,
                                format!(
                                    "`{name}` needs a {from} or a Datetime, but this is {}",
                                    other.describe()
                                ),
                            );
                        }
                        return fail;
                    }
                };
                (Node::new(Ir::Call(func, vec![arg]), span), ty)
            }
            "total_days" | "total_hours" | "total_minutes" | "total_seconds" => {
                if !arity(self, 1, &format!("Shifts.Length.{name}()")) {
                    return fail;
                }
                let unit = match name {
                    "total_days" => date::DAY_MICROS,
                    "total_hours" => 3_600 * date::MICROS,
                    "total_minutes" => 60 * date::MICROS,
                    _ => date::MICROS,
                };
                let (arg, aty) = self.lower(&args[0], sc);
                let ty = match aty {
                    Ty::Any | Ty::Scalar(S::Any | S::Duration) => Ty::Scalar(S::Decimal),
                    Ty::Vector(S::Any | S::Duration, n) => Ty::Vector(S::Decimal, n),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err(
                                args[0].span,
                                format!(
                                    "`{name}` needs a Duration, but this is {}",
                                    other.describe()
                                ),
                            );
                        }
                        return fail;
                    }
                };
                (Node::new(Ir::Call(Func::Total(unit), vec![arg]), span), ty)
            }
            "to" => {
                if !arity(self, 2, "Weight.to('g')") {
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                let ty = match aty {
                    Ty::Any | Ty::Scalar(S::Any) => Ty::Any,
                    Ty::Scalar(q @ S::Quantity(_)) => Ty::Scalar(q),
                    Ty::Vector(q @ S::Quantity(_), n) => Ty::Vector(q, n),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err_help(
                                args[0].span,
                                format!("`to` needs a quantity, but this is {}", other.describe()),
                                "a quantity is a number with an SI unit, `5kg`; a `Duration` is one after `.Time()`",
                            );
                        }
                        return fail;
                    }
                };
                let (unit, uty) = self.lower(&args[1], sc);
                if !matches!(uty, Ty::Any | Ty::Scalar(S::Any | S::String)) {
                    self.err_help(
                        args[1].span,
                        format!(
                            "`to` needs the name of a unit, but this is {}",
                            uty.describe()
                        ),
                        "for example `'g'` or `'m.s^-1'`",
                    );
                    return fail;
                }
                // A unit written out is checked now, so its error has a place.
                if let ExprKind::Lit(Lit::String(text)) = &args[1].kind
                    && let Err(e) = siquant::Unit::parse(text, siquant::Scope::Any)
                {
                    self.err(args[1].span, format!("`{text}` is not a unit: {e}"));
                    return fail;
                }
                (Node::new(Ir::Call(Func::ToUnit, vec![arg, unit]), span), ty)
            }
            "unit" | "value" | "uncertainty" => {
                if !arity(self, 1, &format!("Weight.{name}()")) {
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                // `unit` is a quantity's alone. `value` takes a plain number
                // too, which is its own value, and drops an uncertainty.
                let unit = name == "unit";
                let sigma = name == "uncertainty";
                let out = |s: S| match s {
                    S::Quantity(_) if unit => Some(S::String),
                    _ if unit => None,
                    S::Quantity(_) | S::Scientific => Some(S::Float),
                    S::Complex => None,
                    s if s.is_numeric() && sigma => Some(S::Float),
                    s if s.is_numeric() => Some(s),
                    _ => None,
                };
                let ty = match aty {
                    Ty::Any | Ty::Scalar(S::Any) => Ty::Any,
                    Ty::Scalar(s) if out(s).is_some() => Ty::Scalar(out(s).unwrap_or(s)),
                    Ty::Vector(s, n) if out(s).is_some() => Ty::Vector(out(s).unwrap_or(s), n),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            let needs = if unit {
                                "a quantity"
                            } else {
                                "a number or a quantity"
                            };
                            self.err_help(
                                args[0].span,
                                format!("`{name}` needs {needs}, but this is {}", other.describe()),
                                "a quantity is a number with an SI unit, `5kg`",
                            );
                        }
                        return fail;
                    }
                };
                let func = match name {
                    "unit" => Func::UnitOf,
                    "uncertainty" => Func::UncertaintyOf,
                    _ => Func::ValueOf,
                };
                (Node::new(Ir::Call(func, vec![arg]), span), ty)
            }
            "concat" => {
                if args.is_empty() {
                    self.err_help(
                        span,
                        "`concat` needs something to join",
                        "usage: `concat('a', x)`, or write a template, `` `a {x}` ``",
                    );
                    return fail;
                }
                let mut lowered = Vec::new();
                let (mut vector, mut any) = (None, false);
                for arg in args {
                    let (node, ty) = self.lower(arg, sc);
                    match ty {
                        Ty::Any | Ty::Scalar(S::Any) => any = true,
                        Ty::Scalar(_) => {}
                        Ty::Vector(_, n) => vector = vector.or(Some(n)),
                        other => {
                            if !matches!(node.kind, Ir::Error) {
                                self.err(
                                    arg.span,
                                    format!(
                                        "`concat` joins values, but this is {}",
                                        other.describe()
                                    ),
                                );
                            }
                            return fail;
                        }
                    }
                    lowered.push(node);
                }
                let ty = match vector {
                    _ if any => Ty::Any,
                    Some(n) => Ty::Vector(S::String, n),
                    None => Ty::Scalar(S::String),
                };
                (Node::new(Ir::Call(Func::Interpolate, lowered), span), ty)
            }
            "dms" => {
                if !(1..=2).contains(&args.len()) {
                    self.err_help(
                        span,
                        format!("`dms` takes 1 or 2 arguments, found {}", args.len()),
                        "usage: `Bearing.dms(2)`",
                    );
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                let ty = match aty {
                    Ty::Any | Ty::Scalar(S::Any) => Ty::Any,
                    Ty::Scalar(S::Quantity(_)) => Ty::Scalar(S::String),
                    Ty::Vector(S::Quantity(_), n) => Ty::Vector(S::String, n),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err_help(
                                args[0].span,
                                format!("`dms` needs an angle, but this is {}", other.describe()),
                                "an angle is a number with an angle unit, `45.5°`",
                            );
                        }
                        return fail;
                    }
                };
                let mut lowered = vec![arg];
                if let Some(places) = args.get(1) {
                    let (p, pty) = self.lower(places, sc);
                    if !matches!(pty, Ty::Any | Ty::Scalar(S::Any | S::Int)) {
                        self.err(
                            places.span,
                            format!(
                                "`dms` needs a whole number of places, but this is {}",
                                pty.describe()
                            ),
                        );
                        return fail;
                    }
                    lowered.push(p);
                }
                (Node::new(Ir::Call(Func::Dms, lowered), span), ty)
            }
            "dB" | "Bel" | "ratio" => {
                let usage = match name {
                    "dB" => "Gain.dB('amplitude')",
                    "Bel" => "Gain.Bel()",
                    _ => "Level.ratio()",
                };
                if !(1..=2).contains(&args.len()) {
                    self.err_help(
                        span,
                        format!("`{name}` takes 1 or 2 arguments, found {}", args.len()),
                        format!("usage: `{usage}`"),
                    );
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                let level = match crate::types::QId::from_name("Level") {
                    Some(q) => S::Quantity(q),
                    None => S::Float,
                };
                let part = if name == "ratio" { S::Float } else { level };
                let ty = match aty {
                    Ty::Any | Ty::Scalar(S::Any) => Ty::Any,
                    Ty::Scalar(_) => Ty::Scalar(part),
                    Ty::Vector(_, n) => Ty::Vector(part, n),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err(
                                args[0].span,
                                format!(
                                    "`{name}` needs a number, but this is {}",
                                    other.describe()
                                ),
                            );
                        }
                        return fail;
                    }
                };
                let mut lowered = vec![arg];
                if let Some(how) = args.get(1) {
                    let (h, hty) = self.lower(how, sc);
                    if !matches!(hty, Ty::Any | Ty::Scalar(S::Any | S::String)) {
                        self.err_help(
                            how.span,
                            format!(
                                "`{name}` takes 'power' or 'amplitude', but this is {}",
                                hty.describe()
                            ),
                            format!("usage: `{usage}`"),
                        );
                        return fail;
                    }
                    lowered.push(h);
                }
                let func = match name {
                    "dB" => Func::Db,
                    "Bel" => Func::Bel,
                    _ => Func::Ratio,
                };
                (Node::new(Ir::Call(func, lowered), span), ty)
            }
            "convert_time_zone" | "utc" | "local" | "base_utc_offset" | "time_zone" => {
                let takes_zone = name == "convert_time_zone";
                let usage = if takes_zone {
                    "Orders.Placed.convert_time_zone('Asia/Tokyo')".to_string()
                } else {
                    format!("Orders.Placed.{name}()")
                };
                if !arity(self, if takes_zone { 2 } else { 1 }, &usage) {
                    return fail;
                }
                let (func, out) = match name {
                    "convert_time_zone" => (Func::ToZone, S::Datetime),
                    "utc" => (Func::Utc, S::Datetime),
                    "local" => (Func::Local, S::Datetime),
                    "base_utc_offset" => (Func::Offset, S::Int),
                    _ => (Func::ZoneName, S::String),
                };
                let (arg, aty) = self.lower(&args[0], sc);
                let ty = match aty {
                    Ty::Any | Ty::Scalar(S::Any | S::Datetime) => Ty::Scalar(out),
                    Ty::Vector(S::Any | S::Datetime, n) => Ty::Vector(out, n),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err_help(
                                args[0].span,
                                format!(
                                    "`{name}` needs a Datetime, but this is {}",
                                    other.describe()
                                ),
                                "a Date or a Time alone is in no time zone; add them to make a \
                                 Datetime",
                            );
                        }
                        return fail;
                    }
                };
                let mut nodes = vec![arg];
                if takes_zone {
                    let (zone, zty) = self.lower(&args[1], sc);
                    if !matches!(zty, Ty::Any | Ty::Scalar(S::Any | S::String)) {
                        self.err_help(
                            args[1].span,
                            format!(
                                "`convert_time_zone` needs the name of a time zone, but this is {}",
                                zty.describe()
                            ),
                            "for example `'Europe/London'`",
                        );
                        return fail;
                    }
                    nodes.push(zone);
                }
                (Node::new(Ir::Call(func, nodes), span), ty)
            }
            "filter" => {
                if !arity(self, 2, "Sales |> filter(Region == 'UK')") {
                    return fail;
                }
                let (b, bty) = self.lower(&args[0], sc);
                if !matches!(bty, Ty::Sheet(_) | Ty::Any) {
                    self.err(
                        args[0].span,
                        format!("`filter` needs a sheet, but this is {}", bty.describe()),
                    );
                    return fail;
                }
                self.index(b, bty, &[None, Some(&args[1])], span, sc)
            }
            "select" => {
                if args.len() < 2 {
                    self.err_help(
                        span,
                        "`select` needs a sheet and at least one column",
                        "usage: `Readings |> select(Time, Value)`",
                    );
                    return fail;
                }
                let (b, bty) = self.lower(&args[0], sc);
                let Ty::Sheet(tt) = bty else {
                    if !matches!(b.kind, Ir::Error) {
                        self.err(
                            args[0].span,
                            format!("`select` needs a sheet, but this is {}", bty.describe()),
                        );
                    }
                    return fail;
                };
                let mut cols = Vec::new();
                for a in &args[1..] {
                    let ExprKind::Name(col) = &a.kind else {
                        self.err(a.span, "`select` takes column names");
                        return fail;
                    };
                    match self.col_in(&tt, col) {
                        Some(c) => {
                            self.col_refs.push((a.span, tt.sheet, c));
                            cols.push(c)
                        }
                        None => {
                            self.no_column(&tt, col, a.span);
                            return fail;
                        }
                    }
                }
                let ty = Ty::Sheet(SheetTy {
                    sheet: tt.sheet,
                    cols: Rc::new(cols.clone()),
                    rows: tt.rows,
                    kind: tt.kind,
                });
                (
                    Node::new(
                        Ir::Index {
                            base: Box::new(b),
                            rows: RowSel::All,
                            cols: ColSel::Many(cols),
                        },
                        span,
                    ),
                    ty,
                )
            }
            // `Sales |> sort(Revenue)`, and `sort(Revenue, desc)` for the
            // other direction. OMX has no keyword arguments, so the
            // direction is a bare word in the last place, as `cast(x, Int)`
            // takes a bare type name. A column of that name is a key, so a
            // column is looked for before the word is read as a direction.
            "sort" => {
                let usage = "Sales |> sort(Revenue, desc)";
                if args.is_empty() {
                    self.err_help(
                        span,
                        "`sort` needs a sheet or a column",
                        format!("usage: `{usage}`"),
                    );
                    return fail;
                }
                let (b, bty) = self.lower(&args[0], sc);
                let mut rest = &args[1..];
                let mut desc = false;
                if let Some(last) = rest.last()
                    && let ExprKind::Name(word) = &last.kind
                {
                    let is_column = match &bty {
                        Ty::Sheet(tt) => self.col_in(tt, word).is_some(),
                        _ => false,
                    };
                    if !is_column && matches!(word.as_str(), "asc" | "desc") {
                        desc = word == "desc";
                        rest = &rest[..rest.len() - 1];
                    }
                }
                let failed = matches!(b.kind, Ir::Error);
                let sorted = |keys, ty| {
                    (
                        Node::new(
                            Ir::Index {
                                base: Box::new(b),
                                rows: RowSel::Order { keys, desc },
                                cols: ColSel::All,
                            },
                            span,
                        ),
                        ty,
                    )
                };
                match bty {
                    Ty::Sheet(tt) => {
                        if rest.is_empty() {
                            self.err_help(
                                span,
                                "`sort` needs a column to order a sheet by",
                                format!("usage: `{usage}`"),
                            );
                            return fail;
                        }
                        let mut keys = Vec::new();
                        for a in rest {
                            let ExprKind::Name(col) = &a.kind else {
                                self.err(a.span, "`sort` takes column names");
                                return fail;
                            };
                            match self.col_in(&tt, col) {
                                Some(c) => {
                                    self.col_refs.push((a.span, tt.sheet, c));
                                    keys.push(c);
                                }
                                None => {
                                    self.no_column(&tt, col, a.span);
                                    return fail;
                                }
                            }
                        }
                        // The same columns and the same rows, in another
                        // order, so the type passes through unchanged.
                        let ty = Ty::Sheet(tt);
                        sorted(keys, ty)
                    }
                    // Over a column the values are their own key, so a
                    // column name has nothing to name.
                    Ty::Vector(..) | Ty::Any if rest.is_empty() => sorted(Vec::new(), bty),
                    // What a function's parameter is is not known where it
                    // is defined; it is checked where it is called.
                    Ty::Any => fail,
                    other => {
                        if !rest.is_empty() && matches!(other, Ty::Vector(..)) {
                            self.err_help(
                                rest[0].span,
                                "`sort` over a column takes no column name",
                                "usage: `Sales.Revenue |> sort(desc)`",
                            );
                        } else if !failed {
                            self.err(
                                args[0].span,
                                format!(
                                    "`sort` needs a sheet or a column, but this is {}",
                                    other.describe()
                                ),
                            );
                        }
                        fail
                    }
                }
            }
            // `x.split()` gives the parts of a value as a vector, and
            // `join('Type', parts…)` makes a value of the type from them.
            "split" => {
                if !(1..=2).contains(&args.len()) {
                    self.err_help(
                        span,
                        "`split` takes the value, and for a `String` a delimiter",
                        "usage: `Value.split()` or `Text.split(',')`",
                    );
                    return fail;
                }
                let (node, ty) = self.lower(&args[0], sc);
                let held = match &ty {
                    Ty::Scalar(s) => Some(*s),
                    _ => None,
                };
                let element = match held {
                    None => S::Any,
                    Some(s) if s.is_gps() || s == S::Complex => S::Float,
                    Some(S::Fraction) => S::Int,
                    Some(S::String) => S::String,
                    Some(S::Datetime | S::Color | S::Quantity(_)) => S::Any,
                    Some(S::Any) => S::Any,
                    Some(other) => {
                        self.err(args[0].span, format!("a `{other}` has no parts to split"));
                        return fail;
                    }
                };
                let delimited = held == Some(S::String);
                if delimited != (args.len() == 2) && held.is_some_and(|s| s != S::Any) {
                    self.err_help(
                        span,
                        if delimited {
                            "a `String` is split by a delimiter".to_string()
                        } else {
                            "only a `String` takes a delimiter".to_string()
                        },
                        if delimited {
                            "usage: `Text.split(',')`"
                        } else {
                            "usage: `Value.split()`"
                        },
                    );
                    return fail;
                }
                let mut nodes = vec![node];
                for a in &args[1..] {
                    nodes.push(self.lower(a, sc).0);
                }
                (
                    Node::new(Ir::Call(Func::Split, nodes), span),
                    Ty::Vector(element, None),
                )
            }
            "join"
                if matches!(
                    args.first().map(|a| &a.kind),
                    Some(ExprKind::Lit(Lit::String(_)))
                ) =>
            {
                let Some(ExprKind::Lit(Lit::String(type_name))) = args.first().map(|a| &a.kind)
                else {
                    return fail;
                };
                let Some(target) = S::from_name(type_name) else {
                    self.err(args[0].span, format!("`{type_name}` is not a type"));
                    return fail;
                };
                let parts = match target {
                    s if s.is_gps() => s.gps_dims(),
                    S::Complex | S::Datetime | S::Fraction => 2,
                    S::Quantity(_) => 3,
                    S::Color => 4,
                    S::String => 0,
                    other => {
                        self.err(args[0].span, format!("a `{other}` has no parts to join"));
                        return fail;
                    }
                };
                let given = args.len() - 1;
                if (parts > 0 && given != parts) || (parts == 0 && given < 2) {
                    self.err(
                        span,
                        if parts == 0 {
                            "a `String` is joined from a delimiter and the pieces".to_string()
                        } else {
                            format!("a `{target}` has {parts} parts, found {given}")
                        },
                    );
                    return fail;
                }
                let nodes = args.iter().map(|a| self.lower(a, sc).0).collect();
                (
                    Node::new(Ir::Call(Func::Join, nodes), span),
                    Ty::Scalar(target),
                )
            }
            // `group_by`, `agg` and `join` make a sheet of new rows, so
            // they are the whole of a sheet's formula and are read there.
            "group_by" | "rollup" | "agg" | "apply" | "join" => {
                let example = match name {
                    "join" => "=sheet Both := Sales |> join(Targets, Month)",
                    "apply" => "=sheet ByRegion := Sales |> group_by(Region) |> apply(Worth)",
                    _ => "=sheet ByRegion := Sales |> group_by(Region) |> agg(Revenue.sum())",
                };
                self.err_help(
                    span,
                    format!("`{name}` makes a sheet of its own, so it ends a sheet's formula"),
                    format!("write it as `{example}`, and use the sheet by its name from there"),
                );
                fail
            }
            "Complex" if args.len() == 2 => {
                let mut nodes = Vec::new();
                for a in args {
                    let (node, ty) = self.lower(a, sc);
                    if !matches!(
                        ty,
                        Ty::Any
                            | Ty::Scalar(
                                S::Any
                                    | S::Int
                                    | S::Hex
                                    | S::Rgb
                                    | S::Octal
                                    | S::Binary
                                    | S::Decimal
                                    | S::Fraction
                                    | S::Percent
                                    | S::Float
                                    | S::Scientific
                            )
                    ) {
                        self.err(
                            a.span,
                            format!(
                                "`Complex` needs real numbers, but this is {}",
                                ty.describe()
                            ),
                        );
                        return fail;
                    }
                    nodes.push(node);
                }
                (
                    Node::new(Ir::Call(Func::Complex, nodes), span),
                    Ty::Scalar(S::Complex),
                )
            }
            // A point on the Earth: `GPS(lon, lat)`, with an altitude and a
            // measure for the point types of three and four parts, its
            // parts, and the way from one to another.
            "GPS" | "GPS_PointXY" | "GPS_PointXYZ" | "GPS_PointXYZM"
                if (2..=4).contains(&args.len()) =>
            {
                let wanted = match name {
                    "GPS_PointXY" => Some(2),
                    "GPS_PointXYZ" => Some(3),
                    "GPS_PointXYZM" => Some(4),
                    _ => None,
                };
                if wanted.is_some_and(|n| n != args.len()) {
                    self.err(
                        span,
                        format!(
                            "`{name}` takes {} parts, in order longitude, latitude, altitude, measure",
                            wanted.unwrap_or(0)
                        ),
                    );
                    return fail;
                }
                let mut nodes = Vec::new();
                for a in args {
                    let (node, ty) = self.lower(a, sc);
                    if !matches!(
                        ty,
                        Ty::Any
                            | Ty::Scalar(
                                S::Any
                                    | S::Int
                                    | S::Decimal
                                    | S::Fraction
                                    | S::Float
                                    | S::Quantity(_)
                            )
                    ) {
                        self.err(
                            a.span,
                            format!(
                                "`{name}` needs a longitude and a latitude in degrees, then an altitude in metres and a measure, but this is {}",
                                ty.describe()
                            ),
                        );
                        return fail;
                    }
                    nodes.push(node);
                }
                (
                    Node::new(Ir::Call(Func::GpsNew, nodes), span),
                    Ty::Scalar(S::gps_of(args.len()).unwrap_or(S::Gps)),
                )
            }
            // `oklch(l, c, h)` and the parts of a color.
            "oklch" | "lightness" | "chroma" | "hue" | "alpha" | "mix" => {
                let (func, usage, takes): (Func, &str, &[usize]) = match name {
                    "oklch" => (Func::ColorNew, "oklch(0.7, 0.15, 30)", &[3, 4]),
                    "lightness" => (Func::Lightness, "Tint.lightness()", &[1]),
                    "chroma" => (Func::Chroma, "Tint.chroma()", &[1]),
                    "hue" => (Func::Hue, "Tint.hue()", &[1]),
                    "alpha" => (Func::Alpha, "Tint.alpha()", &[1]),
                    _ => (Func::Mix, "Tint.mix(<white>, 0.5)", &[3]),
                };
                if !takes.contains(&args.len()) && !arity(self, takes[0], usage) {
                    return fail;
                }
                let mut nodes = Vec::new();
                let mut vector = None;
                for (i, a) in args.iter().enumerate() {
                    let (node, ty) = self.lower(a, sc);
                    let color = match func {
                        Func::ColorNew => false,
                        Func::Mix => i < 2,
                        _ => true,
                    };
                    let fits = |s: S| match color {
                        true => matches!(s, S::Any | S::Color | S::String),
                        // A hue may be an angle, as `.hue()` gives it.
                        false => {
                            s == S::Any
                                || (s.is_numeric() && s != S::Complex)
                                || (i == 2 && func == Func::ColorNew && s.is_quantity())
                        }
                    };
                    match ty {
                        Ty::Any => {}
                        Ty::Scalar(s) if fits(s) => {}
                        Ty::Vector(s, n) if fits(s) && takes == [1] => vector = Some(n),
                        other => {
                            let wants = if color { "a color" } else { "a number" };
                            self.err_help(
                                a.span,
                                format!("`{name}` takes {wants}, found {}", other.describe()),
                                format!("as `{usage}`"),
                            );
                            return fail;
                        }
                    }
                    nodes.push(node);
                }
                let part = match func {
                    Func::ColorNew | Func::Mix => S::Color,
                    Func::Hue => {
                        crate::types::QId::from_name("Angle").map_or(S::Float, S::Quantity)
                    }
                    _ => S::Float,
                };
                let ty = match vector {
                    Some(n) => Ty::Vector(part, n),
                    None => Ty::Scalar(part),
                };
                (Node::new(Ir::Call(func, nodes), span), ty)
            }
            // Of two colors it is the difference between them.
            "distance" if self.is_color_distance(args, sc) => {
                if !arity(self, 2, "Tint.distance(<red>)") {
                    return fail;
                }
                let nodes = args.iter().map(|a| self.lower(a, sc).0).collect();
                (
                    Node::new(Ir::Call(Func::Distance, nodes), span),
                    Ty::Scalar(S::Float),
                )
            }
            "lat" | "lon" | "alt" | "measure" | "distance" | "bearing" => {
                let two = matches!(name, "distance" | "bearing");
                let usage = match name {
                    "lat" => "Here.lat()",
                    "lon" => "Here.lon()",
                    "alt" => "Here.alt()",
                    "measure" => "Here.measure()",
                    "distance" => "Here.distance(There)",
                    _ => "Here.bearing(There)",
                };
                if !arity(self, if two { 2 } else { 1 }, usage) {
                    return fail;
                }
                let mut nodes = Vec::new();
                let mut vector = None;
                // The parts a point needs to have for this: `alt` needs three.
                let part_needs = match name {
                    "alt" => 3,
                    "measure" => 4,
                    _ => 2,
                };
                for a in args {
                    let (node, ty) = self.lower(a, sc);
                    match ty {
                        Ty::Any | Ty::Scalar(S::Any | S::String) => {}
                        Ty::Scalar(s) if s.is_gps() && s.gps_dims() >= part_needs => {}
                        Ty::Vector(S::Any | S::String, n) if !two => vector = Some(n),
                        Ty::Vector(s, n) if !two && s.is_gps() && s.gps_dims() >= part_needs => {
                            vector = Some(n)
                        }
                        Ty::Scalar(s) | Ty::Vector(s, _) if s.is_gps() => {
                            self.err(
                                a.span,
                                format!(
                                    "a `{s}` has no {}",
                                    if name == "measure" {
                                        "measure"
                                    } else {
                                        "altitude"
                                    }
                                ),
                            );
                            return fail;
                        }
                        other => {
                            self.err_help(
                                a.span,
                                format!("`{name}` takes a GPS point, found {}", other.describe()),
                                "a point is written `-0.1278,51.5074`, or made with `GPS(lon, lat)`",
                            );
                            return fail;
                        }
                    }
                    nodes.push(node);
                }
                let func = match name {
                    "lat" => Func::Lat,
                    "lon" => Func::Lon,
                    "alt" => Func::Alt,
                    "measure" => Func::GpsM,
                    "distance" => Func::Distance,
                    _ => Func::Bearing,
                };
                let part = match name {
                    "lat" | "lon" => match crate::types::QId::from_name("Angle") {
                        Some(q) => S::Quantity(q),
                        None => S::Float,
                    },
                    "alt" => match crate::types::QId::from_name("Length") {
                        Some(q) => S::Quantity(q),
                        None => S::Float,
                    },
                    "measure" => S::Float,
                    "distance" => match crate::types::QId::from_name("Length") {
                        Some(q) => S::Quantity(q),
                        None => S::Float,
                    },
                    _ => match crate::types::QId::from_name("Angle") {
                        Some(q) => S::Quantity(q),
                        None => S::Float,
                    },
                };
                let ty = match vector {
                    Some(n) => Ty::Vector(part, n),
                    None => Ty::Scalar(part),
                };
                (Node::new(Ir::Call(func, nodes), span), ty)
            }
            // `type(x)`: the name of the type of a value, `'Length'`.
            "type" => {
                if !arity(self, 1, "x.type()") {
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                let named = |s: S| match s {
                    // A quantity not declared as a kind has only its
                    // dimension, which is read from the value, as is what
                    // is not known until then.
                    S::Any => None,
                    S::Quantity(q) if q.named().is_none() => None,
                    s => Some(s.to_string()),
                };
                match aty {
                    Ty::Scalar(s) | Ty::Vector(s, _) => match named(s) {
                        Some(n) => (
                            Node::new(Ir::Lit(Lit::String(n)), span),
                            Ty::Scalar(S::String),
                        ),
                        None => (
                            Node::new(Ir::Call(Func::TypeOf, vec![arg]), span),
                            Ty::Scalar(S::String),
                        ),
                    },
                    Ty::Any => (
                        Node::new(Ir::Call(Func::TypeOf, vec![arg]), span),
                        Ty::Scalar(S::String),
                    ),
                    other => {
                        self.err(
                            args[0].span,
                            format!("`type` needs a value, but this is {}", other.describe()),
                        );
                        fail
                    }
                }
            }
            // A quantity kind or `Duration` also takes a unit: `Length(x)`
            // reads a number in the kind's own unit, `Length(x, 'km')` in the
            // one given, and a quantity is converted to it.
            _ if S::from_name(name).is_some() => {
                let to = S::from_name(name).unwrap_or(S::Any);
                let with_unit = matches!(to, S::Quantity(_) | S::Duration);
                if with_unit && args.len() == 2 {
                    let (unit, uty) = self.lower(&args[1], sc);
                    if !matches!(uty, Ty::Scalar(S::String) | Ty::Any) {
                        self.err_help(
                            args[1].span,
                            format!("the unit must be text, but this is {}", uty.describe()),
                            format!("usage: `{name}(x, 'km')`"),
                        );
                        return fail;
                    }
                    let (arg, aty) = self.lower(&args[0], sc);
                    let (mut node, ty) = self.convert(name, to, arg, aty, args[0].span, span);
                    if let Ir::Call(_, a) = &mut node.kind {
                        a.push(unit);
                    }
                    return (node, ty);
                }
                let usage = if with_unit {
                    format!("{name}(x) or {name}(x, 'km')")
                } else {
                    format!("{name}(x)")
                };
                if !arity(self, 1, &usage) {
                    return fail;
                }
                let (arg, aty) = self.lower(&args[0], sc);
                self.convert(name, to, arg, aty, args[0].span, span)
            }
            // `round(x, scale)`: to the nearest multiple of `scale`, as in
            // Raku. It means `round(x / scale) * scale`, so its type is that
            // of the arithmetic: `round(19.99, 0.1)` is a Decimal. That form
            // is lowered to find the type and to say what is wrong with it,
            // and the multiple is then taken as one step: scaling a rounded
            // Float back up lands it a hair off the number the scale names,
            // `2.78` as `2.7800000000000002`.
            // `round(x, n)` is to `n` decimal places, as Polars has it. The
            // nearest multiple of something is `round(x / m) * m`, which says
            // so and needs no function of its own.
            "round" if args.len() != 1 => {
                if args.len() != 2 {
                    self.err_help(
                        span,
                        format!("`round` takes 1 or 2 arguments, found {}", args.len()),
                        "usage: `round(x)`, or `round(x, 2)` to two decimal places",
                    );
                    return fail;
                }
                // The places first, so that what is wrong with them is said
                // once and the number itself is not blamed for it.
                let (places, pty) = self.lower(&args[1], sc);
                if matches!(places.kind, Ir::Error) {
                    return fail;
                }
                if !whole_enough(&pty, &args[1]) {
                    self.err_help(
                        args[1].span,
                        format!(
                            "the second argument of `round` is a number of decimal places, \
                             found {}",
                            pty.describe()
                        ),
                        "usage: `round(x, 2)` to two places. For the nearest multiple \
                         of something, divide, round and multiply back: \
                         `round(x / 100) * 100`",
                    );
                    return fail;
                }
                let (x, xty) = self.lower(&args[0], sc);
                let ty = match xty {
                    Ty::Any => Ty::Any,
                    Ty::Scalar(s) if s.is_numeric() || s == S::Any => Ty::Scalar(s),
                    Ty::Vector(s, n) if s.is_numeric() || s == S::Any => Ty::Vector(s, n),
                    other => {
                        if !matches!(x.kind, Ir::Error) {
                            self.err(args[0].span, format!("cannot round {}", other.describe()));
                        }
                        return fail;
                    }
                };
                (
                    Node::new(Ir::Call(Func::RoundDigits, vec![x, places]), span),
                    ty,
                )
            }
            _ if MathFn::from_name(name).is_some() => {
                if !arity(self, 1, &format!("{name}(x)")) {
                    return fail;
                }
                let Some(m) = MathFn::from_name(name) else {
                    return fail;
                };
                // An exact number stays exact where the function allows it.
                let out = |s: S| match s {
                    S::Any => Some(S::Any),
                    S::Complex => m.of_complex().or(m.casts_to_float().then_some(S::Float)),
                    S::Scientific => Some(S::Scientific),
                    // `sqrt` of a quantity has half its unit, and `abs` the
                    // same; the engine says which functions a unit allows.
                    S::Quantity(_) => Some(S::Any),
                    s if s.is_exact() && m.is_whole() => Some(S::Int),
                    s if s.is_exact() && m.is_exact() => Some(s),
                    s if s.is_exact() || s == S::Float => Some(S::Float),
                    // Whatever `.Float` takes: a Boolean, text, a real Complex.
                    s if m.casts_to_float() && s.converts_to(S::Float) => Some(S::Float),
                    _ => None,
                };
                // The inverse trigonometric functions give an angle, in
                // radians, where they give a real number.
                let out = |s: S| match out(s) {
                    // A real outside the function's real domain gives a
                    // `Complex`, `sqrt(-4)` or `arcsin(2)`, with no unit,
                    // so which it is waits for the value. A `Scientific`
                    // stays real.
                    Some(r)
                        if m.may_leave_domain()
                            && r.is_numeric()
                            && !matches!(r, S::Scientific | S::Complex) =>
                    {
                        Some(S::Any)
                    }
                    Some(S::Float | S::Scientific) if m.gives_angle() => {
                        QId::from_name("Angle").map(S::Quantity)
                    }
                    other => other,
                };
                let (arg, aty) = self.lower(&args[0], sc);
                let ty = match aty {
                    Ty::Any => Ty::Any,
                    Ty::Scalar(s) if out(s).is_some() => Ty::Scalar(out(s).unwrap_or(S::Any)),
                    Ty::Vector(s, n) if out(s).is_some() => Ty::Vector(out(s).unwrap_or(S::Any), n),
                    other => {
                        if !matches!(arg.kind, Ir::Error) {
                            self.err(
                                args[0].span,
                                format!("`{name}` cannot be applied to {}", other.describe()),
                            );
                        }
                        return fail;
                    }
                };
                (Node::new(Ir::Call(Func::Math(m), vec![arg]), span), ty)
            }
            _ if self.funcs.iter().any(|f| f.name == name) => {
                let Some(f) = self.funcs.iter().position(|f| f.name == name) else {
                    return fail;
                };
                self.apply(f, name_span, args, span, sc)
            }
            _ => {
                let known = FUNCTIONS
                    .iter()
                    .map(|f| f.name)
                    .chain(self.funcs.iter().map(|f| f.name.as_str()));
                let mut d = Diagnostic::new(name_span, format!("unknown function `{name}`"));
                d = match closest(name, known) {
                    Some(c) => d.with_help(format!("did you mean `{c}`?")),
                    None => d.with_help("the function directory lists every function"),
                };
                self.cur.push(d);
                fail
            }
        }
    }

    // ---- indexing ----------------------------------------------------------

    fn index(
        &mut self,
        b: Node,
        bty: Ty,
        slots: &[Option<&Expr>],
        span: Span,
        sc: &mut Scope,
    ) -> (Node, Ty) {
        let fail = (Node::error(span), Ty::Any);
        match bty {
            Ty::Sheet(tt) => {
                if slots.len() > 2 {
                    self.err(span, "a sheet has two dimensions: `[columns; rows]`");
                    return fail;
                }
                let direct = matches!(b.kind, Ir::Sheet(_));
                // `[columns; rows]`: the columns come first.
                let pick =
                    self.rowsel(slots.get(1).copied().flatten(), Some(tt.sheet), tt.rows, sc);
                if pick.is_unknown() {
                    return fail;
                }
                let kind = if direct { pick.kind } else { DepKind::Whole };
                let own = sc.col.filter(|_| sc.own).map(|c| (sc.frames[0], c));
                let Some(cols) = self.colsel(slots.first().copied().flatten(), &tt, own) else {
                    return fail;
                };
                let sub = |cols: Rc<Vec<usize>>, rows| SheetTy {
                    sheet: tt.sheet,
                    cols,
                    rows,
                    kind,
                };
                let ty = match (&cols, pick.one) {
                    (ColSel::One(c), one) => {
                        self.deps.push((DepNode::Col(tt.sheet, *c), kind));
                        let s = self.col_type(tt.sheet, *c);
                        if one {
                            Ty::Scalar(s)
                        } else {
                            Ty::Vector(s, pick.len)
                        }
                    }
                    (ColSel::All, true) => Ty::Row(sub(tt.cols.clone(), None)),
                    (ColSel::All, false) => Ty::Sheet(sub(tt.cols.clone(), pick.len)),
                    (ColSel::Many(v), true) => Ty::Row(sub(Rc::new(v.clone()), None)),
                    (ColSel::Many(v), false) => Ty::Sheet(sub(Rc::new(v.clone()), pick.len)),
                };
                (
                    Node::new(
                        Ir::Index {
                            base: Box::new(b),
                            rows: pick.sel,
                            cols,
                        },
                        span,
                    ),
                    ty,
                )
            }
            // A range is indexed as the vector of whole numbers it is.
            Ty::Range => self.index(b, Ty::Vector(S::Int, None), slots, span, sc),
            Ty::Vector(s, n) => {
                if slots.len() != 1 {
                    self.err(span, "a vector has one dimension: `[position]`");
                    return fail;
                }
                let pick = self.rowsel(slots[0], None, n, sc);
                if pick.is_unknown() {
                    return fail;
                }
                let ty = if pick.one {
                    Ty::Scalar(s)
                } else {
                    Ty::Vector(s, pick.len)
                };
                (
                    Node::new(
                        Ir::Index {
                            base: Box::new(b),
                            rows: pick.sel,
                            cols: ColSel::All,
                        },
                        span,
                    ),
                    ty,
                )
            }
            Ty::Any if matches!(b.kind, Ir::Error) => fail,
            other => {
                self.err(span, format!("cannot index {}", other.describe()));
                fail
            }
        }
    }

    fn offset(&mut self, form: Option<(bool, &Expr)>, sc: &mut Scope) -> (Offset, Option<i64>) {
        let Some((negative, e)) = form else {
            return (Offset(None), Some(0));
        };
        let (node, ty) = self.lower(e, sc);
        if !whole_enough(&ty, e) {
            self.err(
                e.span,
                format!("a row offset must be Int, found {}", ty.describe()),
            );
        }
        let known = match static_of(e) {
            Some(Static::Int(n)) => Some(if negative { -n } else { n }),
            _ => None,
        };
        (Offset(Some((negative, Box::new(node)))), known)
    }

    fn rowsel(
        &mut self,
        slot: Option<&Expr>,
        sheet: Option<usize>,
        nrows: Option<usize>,
        sc: &mut Scope,
    ) -> RowPick {
        let Some(e) = slot else {
            return RowPick::all(nrows);
        };
        // Whether cursor offsets here are relative to the cell's own row in
        // its own sheet, which is what makes "previous row" safe to read.
        let own = sc.own && sheet == Some(sc.frames[0]);
        let need_row = |ck: &mut Checker, e: &Expr| {
            if !sc.own {
                let text = ck.snippet(e.span).to_string();
                ck.err_help(
                    e.span,
                    format!("`{text}` needs a current row"),
                    "`*` is the current row; an empty slot selects every row",
                );
                false
            } else {
                true
            }
        };

        // `*-1 by Region`: the cursor's offset, counted among the rows of
        // the cursor's partition. Moving within it is moving the same way
        // in the sheet, so its kind is the cursor's; the keys are read at
        // every row, to find the partition.
        if let ExprKind::By(inner, keys) = &e.kind {
            let Some(form) = cursor_form(inner) else {
                self.err_help(
                    inner.span,
                    "`by` counts a cursor offset within a partition",
                    "for example `[Revenue; *-1 by Region]`",
                );
                return RowPick::unknown(e.span);
            };
            let Some(t) = sheet else {
                self.err(e.span, "`by` needs a sheet whose columns to partition by");
                return RowPick::unknown(e.span);
            };
            if !need_row(self, e) {
                return RowPick::all(nrows);
            }
            self.aligns_with(sheet, sc);
            let mut cols = Vec::new();
            for (name, at) in keys {
                let Some(c) = self.find_col(t, name) else {
                    let tt = SheetTy {
                        sheet: t,
                        cols: self.all_cols(t),
                        rows: nrows,
                        kind: DepKind::Whole,
                    };
                    self.no_column(&tt, name, *at);
                    return RowPick::unknown(e.span);
                };
                self.col_refs.push((*at, t, c));
                self.deps.push((DepNode::Col(t, c), DepKind::Whole));
                cols.push(c);
            }
            let (off, known) = self.offset(form, sc);
            let kind = match known {
                Some(0) if own => DepKind::Same,
                Some(n) if own && n < 0 => DepKind::Back,
                Some(n) if own && n > 0 => DepKind::Fwd,
                _ => DepKind::Whole,
            };
            return RowPick {
                sel: RowSel::CursorBy { off, keys: cols },
                one: true,
                len: None,
                kind,
            };
        }

        if let Some(form) = cursor_form(e) {
            if !need_row(self, e) {
                return RowPick::all(nrows);
            }
            self.aligns_with(sheet, sc);
            let (off, known) = self.offset(form, sc);
            let kind = match known {
                Some(0) if own => DepKind::Same,
                Some(n) if own && n < 0 => DepKind::Back,
                Some(n) if own && n > 0 => DepKind::Fwd,
                _ => DepKind::Whole,
            };
            return RowPick {
                sel: RowSel::Cursor(off),
                one: true,
                len: None,
                kind,
            };
        }

        if let ExprKind::Binary(op, lo, hi) = &e.kind
            && let Some((after, exclusive)) = op.range_ends()
            && (cursor_form(lo).is_some() || cursor_form(hi).is_some())
        {
            {
                if !need_row(self, e) {
                    return RowPick::all(nrows);
                }
                self.aligns_with(sheet, sc);
                let mut bound = |ck: &mut Checker, e: &Expr| match cursor_form(e) {
                    Some(form) => {
                        let (off, known) = ck.offset(form, sc);
                        (Bound::Cursor(off), known)
                    }
                    None => {
                        let (node, ty) = ck.lower(e, sc);
                        if !whole_enough(&ty, e) {
                            ck.err(
                                e.span,
                                format!("the ends of a range must be Int, found {}", ty.describe()),
                            );
                        }
                        (Bound::Abs(Box::new(node)), None)
                    }
                };
                let (lo_b, lo_off) = bound(self, lo);
                let (hi_b, hi_off) = bound(self, hi);
                let lo_off = lo_off.map(|n| if after { n + 1 } else { n });
                let last = hi_off.map(|n| if exclusive { n - 1 } else { n });
                let kind = match (lo_off, last) {
                    (_, Some(n)) if own && n < 0 => DepKind::Back,
                    (Some(n), _) if own && n > 0 => DepKind::Fwd,
                    _ => DepKind::Whole,
                };
                return RowPick {
                    sel: RowSel::Range {
                        lo: lo_b,
                        hi: hi_b,
                        after,
                        exclusive,
                    },
                    one: false,
                    len: None,
                    kind,
                };
            }
        }

        // `block`: the rows under the row that heads a block, or above a
        // summary row that closes one.
        if let ExprKind::Name(name) = &e.kind
            && name == "block"
            && let Some(t) = sheet
            && self.find_col(t, "block").is_none()
        {
            if !need_row(self, e) {
                return RowPick::all(nrows);
            }
            self.aligns_with(sheet, sc);
            let styles = self
                .ast
                .and_then(|ast| ast.sheets.get(self.sheets[t].decl))
                .map(|d| d.row_styles.clone())
                .unwrap_or_default();
            let levels = styles.iter().map(|s| s.level).collect();
            let summary = styles.iter().map(|s| s.summary).collect();
            // A summary row reads the rows of its own column that it sums,
            // which is a cycle only if one of those reads it: found when run.
            return RowPick {
                sel: RowSel::Block { levels, summary },
                one: false,
                len: None,
                kind: DepKind::Fixed,
            };
        }

        if has_cursor(e) {
            self.err_help(
                e.span,
                "`*` can only be a row position, an offset from it, or the end of a range",
                "for example `[; *]`, `[; *-1]` or `[; 0..*]`",
            );
            return RowPick::all(nrows);
        }

        // A condition on the candidate row?
        let mut trial_errors = Vec::new();
        if let Some(t) = sheet {
            let (dmark, pmark) = (self.cur.len(), self.deps.len());
            sc.frames.push(t);
            let (node, ty) = self.lower(e, sc);
            sc.frames.pop();
            if ty == Ty::Scalar(S::Boolean) {
                return RowPick {
                    sel: RowSel::Pred(Box::new(node)),
                    one: false,
                    len: None,
                    kind: DepKind::Whole,
                };
            }
            if ty == Ty::Any && self.cur.len() == dmark && self.unknown_params() {
                return RowPick::unknown(e.span);
            }
            trial_errors = self.cur.split_off(dmark);
            self.deps.truncate(pmark);
        }

        // Otherwise a position, a range or a mask, seen from outside.
        let dmark = self.cur.len();
        let (node, ty) = self.lower(e, sc);
        if self.cur.len() > dmark {
            if !trial_errors.is_empty() {
                self.cur.truncate(dmark);
                self.cur.append(&mut trial_errors);
            }
            return RowPick::all(nrows);
        }
        match ty {
            Ty::Scalar(s) if s.is_int() || whole_enough(&Ty::Scalar(s), e) => {
                if let (Some(Static::Int(k)), Some(n)) = (static_of(e), nrows) {
                    let at = if k < 0 { k + n as i64 } else { k };
                    if at < 0 || at >= n as i64 {
                        self.err(
                            e.span,
                            format!(
                                "row {k} is out of range: there {} {n} row{}",
                                if n == 1 { "is" } else { "are" },
                                if n == 1 { "" } else { "s" }
                            ),
                        );
                    }
                }
                // A row by number is one cell, and so is no cycle of its
                // own: it is one if that cell reads itself, which the
                // calculation finds and names.
                let kind = match static_of(e) {
                    Some(Static::Int(_)) if own => DepKind::Fixed,
                    _ => DepKind::Whole,
                };
                RowPick {
                    sel: RowSel::Pos(Box::new(node)),
                    one: true,
                    len: None,
                    kind,
                }
            }
            Ty::Range => RowPick {
                sel: RowSel::RangeVal(Box::new(node)),
                one: false,
                len: None,
                kind: DepKind::Whole,
            },
            Ty::Vector(S::Boolean, len) => {
                if let (Some(a), Some(b)) = (len, nrows)
                    && a != b
                {
                    self.err(
                        e.span,
                        format!("this mask has {a} values but there are {b} rows"),
                    );
                }
                RowPick {
                    sel: RowSel::Mask(Box::new(node)),
                    one: false,
                    len: None,
                    kind: DepKind::Whole,
                }
            }
            Ty::Any if self.unknown_params() => RowPick::unknown(e.span),
            other => {
                self.err_help(
                    e.span,
                    format!(
                        "a row selector must be a position, a range or a condition, found {}",
                        other.describe()
                    ),
                    "for example `[; 0]`, `[; 0..2]`, `[; *-1]` or `[; Region == 'UK']`",
                );
                RowPick::all(nrows)
            }
        }
    }

    /// Whether a function body is being checked for arguments not all known.
    fn unknown_params(&self) -> bool {
        self.params.iter().any(|p| p.1.is_none())
    }

    fn static_in(&self, e: &Expr) -> Option<Static> {
        if let ExprKind::Name(name) = &e.kind {
            if self.params.iter().any(|p| &p.0 == name) {
                return None;
            }
            return self.consts.iter().find(|c| &c.name == name)?.stat;
        }
        static_of(e)
    }

    /// `own` is the sheet and column of the formula being checked, if it
    /// is in a cell.
    fn colsel(
        &mut self,
        slot: Option<&Expr>,
        tt: &SheetTy,
        own: Option<(usize, usize)>,
    ) -> Option<ColSel> {
        let Some(e) = slot else {
            return Some(ColSel::All);
        };
        // `*-4..*-1`: a range with an end counted from the formula's own
        // column.
        if let ExprKind::Binary(op, lo, hi) = &e.kind
            && let Some((after, exclusive)) = op.range_ends()
            && (cursor_form(lo).is_some() || cursor_form(hi).is_some())
        {
            let here = own
                .filter(|(t, _)| *t == tt.sheet)
                .and_then(|(_, c)| tt.cols.iter().position(|&x| x == c));
            let Some(here) = here else {
                self.err_help(
                    e.span,
                    "`*` as a column is the column of the formula, in its own sheet",
                    "name the columns, or count them from the first: `[1..3; *]`",
                );
                return None;
            };
            let n = tt.cols.len() as i64;
            let end = |ck: &mut Checker, e: &Expr| {
                let at = match cursor_form(e) {
                    Some(None) => Some(here as i64),
                    Some(Some((negative, by))) => match ck.static_in(by) {
                        Some(Static::Int(k)) => Some(here as i64 + if negative { -k } else { k }),
                        _ => None,
                    },
                    None => match ck.static_in(e) {
                        Some(Static::Int(k)) => Some(if k < 0 { k + n } else { k }),
                        _ => None,
                    },
                };
                if at.is_none() {
                    ck.err(e.span, "the ends of a column range must be whole numbers");
                }
                at
            };
            let (first, last) = (end(self, lo)?, end(self, hi)?);
            let first = if after { first + 1 } else { first };
            let last = if exclusive { last - 1 } else { last };
            if first < 0 || last >= n {
                self.err(
                    e.span,
                    format!(
                        "this range runs past the {} column",
                        if first < 0 { "first" } else { "last" }
                    ),
                );
                return None;
            }
            return Some(ColSel::Many(
                (first..=last).map(|k| tt.cols[k as usize]).collect(),
            ));
        }
        // `*`, `*+1`, `*-2`: a column counted from the formula's own.
        if let Some(form) = cursor_form(e) {
            let here = own
                .filter(|(t, _)| *t == tt.sheet)
                .and_then(|(_, c)| tt.cols.iter().position(|&x| x == c));
            let Some(here) = here else {
                self.err_help(
                    e.span,
                    "`*` as a column is the column of the formula, in its own sheet",
                    "name the column, for example `[Revenue; *-1]`",
                );
                return None;
            };
            let offset = match form {
                None => Some(0),
                Some((negative, by)) => match self.static_in(by) {
                    Some(Static::Int(k)) => Some(if negative { -k } else { k }),
                    _ => None,
                },
            };
            let Some(offset) = offset else {
                self.err(e.span, "a column offset must be a whole number");
                return None;
            };
            let at = here as i64 + offset;
            if at < 0 || at >= tt.cols.len() as i64 {
                self.err(
                    e.span,
                    format!(
                        "there is no column {} to the {} of this one",
                        offset.abs(),
                        if offset < 0 { "left" } else { "right" }
                    ),
                );
                return None;
            }
            return Some(ColSel::One(tt.cols[at as usize]));
        }
        if let ExprKind::Name(name) = &e.kind
            && let Some(c) = self.col_in(tt, name)
        {
            self.col_refs.push((e.span, tt.sheet, c));
            return Some(ColSel::One(c));
        }
        let n = tt.cols.len() as i64;
        let at = |k: i64| if k < 0 { k + n } else { k };
        let out_of_range = |ck: &mut Checker, k: i64| {
            ck.err(
                e.span,
                format!(
                    "column {k} is out of range: there {} {n} column{}",
                    if n == 1 { "is" } else { "are" },
                    if n == 1 { "" } else { "s" }
                ),
            );
            None
        };
        match self.static_in(e) {
            Some(Static::Int(k)) => {
                if at(k) < 0 || at(k) >= n {
                    return out_of_range(self, k);
                }
                Some(ColSel::One(tt.cols[at(k) as usize]))
            }
            Some(Static::Range(lo, hi, after, exclusive)) => {
                let lo_at = if after { at(lo) + 1 } else { at(lo) };
                let hi_at = if exclusive { at(hi) - 1 } else { at(hi) };
                if lo_at < 0 || lo_at >= n {
                    return out_of_range(self, lo);
                }
                if hi_at >= n {
                    return out_of_range(self, hi);
                }
                Some(ColSel::Many(
                    (lo_at..=hi_at).map(|k| tt.cols[k as usize]).collect(),
                ))
            }
            None => {
                if let ExprKind::Name(name) = &e.kind {
                    self.no_column(tt, name, e.span);
                } else {
                    self.err_help(
                        e.span,
                        "a column selector must be a column name, a position or a range",
                        "for example `[Revenue]`, `[0]` or `[1..3]`, before any `;`",
                    );
                }
                None
            }
        }
    }

    // ---- ordering ----------------------------------------------------------

    /// Order the calculation and report circular references.
    fn order(&mut self) -> Vec<Group> {
        // Which columns are elementwise, while the dependencies are still
        // here to say so. A constant is one value for every row, so reading
        // one says nothing about which row a formula reaches; only a read of
        // another column does, and `Same` is the kind that reaches its own.
        self.elementwise = self
            .col_deps
            .iter()
            .map(|cols| {
                cols.iter()
                    .map(|deps| {
                        deps.iter().all(|&(to, kind)| match to {
                            DepNode::Col(..) => kind == DepKind::Same,
                            DepNode::Const(_) => true,
                        })
                    })
                    .collect()
            })
            .collect();
        self.framewise = self
            .col_deps
            .iter()
            .map(|cols| {
                cols.iter()
                    .map(|deps| {
                        deps.iter().any(|&(_, kind)| kind == DepKind::Frame)
                            && deps.iter().all(|&(to, kind)| match to {
                                DepNode::Col(..) => matches!(kind, DepKind::Same | DepKind::Frame),
                                DepNode::Const(_) => true,
                            })
                    })
                    .collect()
            })
            .collect();
        let nconsts = self.consts.len();
        let mut nodes: Vec<DepNode> = (0..nconsts).map(DepNode::Const).collect();
        for (t, sheet) in self.sheets.iter().enumerate() {
            nodes.extend((0..sheet.cols.len()).map(|c| DepNode::Col(t, c)));
        }
        let id = |n: DepNode| nodes.iter().position(|x| *x == n).unwrap();
        let edges: Vec<Vec<(usize, DepKind)>> = nodes
            .iter()
            .map(|n| {
                let deps = match *n {
                    DepNode::Const(i) => &self.const_deps[i],
                    DepNode::Col(t, c) => &self.col_deps[t][c],
                };
                let mut out: Vec<(usize, DepKind)> = Vec::new();
                for &(to, kind) in deps {
                    let edge = (id(to), kind);
                    if !out.contains(&edge) {
                        out.push(edge);
                    }
                }
                out
            })
            .collect();

        let mut groups = Vec::new();
        for scc in deps::analyse(&edges) {
            if let Some(cycle) = &scc.cycle {
                let one_sheet = cycle.iter().all(|&n| match (nodes[n], nodes[cycle[0]]) {
                    (DepNode::Col(a, _), DepNode::Col(b, _)) => a == b,
                    _ => false,
                });
                let label = |n: usize| match nodes[n] {
                    DepNode::Const(i) => self.consts[i].name.clone(),
                    DepNode::Col(t, c) if one_sheet => self.sheets[t].cols[c].name.clone(),
                    DepNode::Col(t, c) => {
                        format!("{}.{}", self.sheets[t].name, self.sheets[t].cols[c].name)
                    }
                };
                let mut path: Vec<String> = cycle.iter().map(|&n| label(n)).collect();
                path.push(label(cycle[0]));
                let span = match nodes[cycle[0]] {
                    DepNode::Const(i) => self.consts[i].span,
                    DepNode::Col(t, c) => self.sheets[t].cols[c].span,
                };
                self.done.push(
                    Diagnostic::new(span, format!("circular reference: {}", path.join(" → ")))
                        .with_help("a column may read its own earlier rows, such as `[; *-1]`, or one row by number, such as `[; 0]`, but not itself in the same row or all of itself"),
                );
            }
            match nodes[scc.nodes[0]] {
                DepNode::Const(i) => groups.push(Group::Const(i)),
                DepNode::Col(..) => groups.push(Group::Cols {
                    cols: scc
                        .nodes
                        .iter()
                        .filter_map(|&n| match nodes[n] {
                            DepNode::Col(t, c) => Some((t, c)),
                            DepNode::Const(_) => None,
                        })
                        .collect(),
                    // Cells that read later rows are calculated last row
                    // first, so that a long chain of them is not followed
                    // from one end.
                    reverse: scc.reverse
                        || scc.nodes.iter().any(|&n| match nodes[n] {
                            DepNode::Col(t, c) => self.cells_forward.contains(&(t, c)),
                            DepNode::Const(_) => false,
                        }),
                }),
            }
        }
        groups
    }

    fn finish(mut self, order: Vec<Group>) -> Program {
        let mut sheets: Vec<Sheet> = Vec::new();
        for (t, info) in mem::take(&mut self.sheets).into_iter().enumerate() {
            let rows_from = info.rowless.then(|| self.row_reads[t].clone());
            let mut cols = Vec::new();
            for (c, col) in info.cols.into_iter().enumerate() {
                let ty = match &self.col_state[t][c] {
                    St::Done(s) | St::Busy(s) => *s,
                    St::Pending => S::Any,
                };
                let kind = self.col_out[t][c]
                    .take()
                    .unwrap_or(ColKind::Computed(Node::error(col.span)));
                let line = self
                    .ast
                    .and_then(|ast| ast.sheets.get(info.decl))
                    .and_then(|decl| decl.schema.iter().find(|l| l.name == col.name));
                let general = self
                    .ast
                    .and_then(|ast| ast.sheets.get(info.decl))
                    .is_some_and(|decl| decl.general.iter().any(|g| g.0 == col.name));
                let format = line
                    .and_then(|l| l.format.clone())
                    .or_else(|| general.then_some(crate::colfmt::Format::General))
                    .or_else(|| self.fmt_formats.get(&(t, c)).cloned());
                // `sheet Sales[general]`: a column that takes `general` and has
                // no number format of its own is shown by it, its unit kept.
                let whole = self
                    .ast
                    .and_then(|ast| ast.sheets.get(info.decl))
                    .is_some_and(|decl| decl.all_general.is_some())
                    && (ty.is_numeric() || ty.is_quantity() || ty == S::Duration);
                let format = match format {
                    None if whole => Some(crate::colfmt::Format::General),
                    Some(crate::colfmt::Format::Quantity(mut q)) if whole && q.number.is_none() => {
                        q.number = Some(crate::colfmt::SciFormat::default());
                        Some(crate::colfmt::Format::Quantity(q))
                    }
                    other => other,
                };
                let zone = line
                    .filter(|l| l.ty == S::Datetime)
                    .and_then(|l| l.zone.clone());
                cols.push(Column {
                    name: col.name,
                    span: col.span,
                    ty,
                    declared: col.declared.is_some(),
                    from: col.from,
                    format,
                    zone,
                    // A column of cells or of a file's own rows is not a
                    // formula, so there is nothing of it to lower, whatever
                    // the cells' own formulas read.
                    elementwise: matches!(kind, ColKind::Computed(_)) && self.elementwise[t][c],
                    framewise: matches!(kind, ColKind::Computed(_)) && self.framewise[t][c],
                    clock_cells: self.clock_cells.contains(&(t, c)),
                    kind,
                });
            }
            let view = self.view_out[t].take();
            let group = self.group_out[t].take();
            let rollup = self.rollup_out[t];
            let join = self.join_out[t].take();
            let paired = self.paired_out[t];
            let view_of = match &self.view_state[t] {
                St::Done(Ty::Sheet(shape)) | St::Busy(Ty::Sheet(shape)) => Some(shape.clone()),
                _ => None,
            };
            sheets.push(Sheet {
                name: info.name,
                cols,
                nrows: info.nrows,
                source: info.source,
                rows_from,
                view,
                view_of,
                group,
                rollup,
                join,
                paired,
            });
        }
        // A column of a calculated sheet that is another sheet's is shown as
        // that one is, in the dollars of its format: passed down as far as
        // sheets are calculated from sheets.
        for _ in 0..sheets.len() {
            let mut changed = false;
            for t in 0..sheets.len() {
                for c in 0..sheets[t].cols.len() {
                    if sheets[t].cols[c].format.is_some() {
                        continue;
                    }
                    let Some(&(from_t, from_c)) = self.origin.get(&(t, c)) else {
                        continue;
                    };
                    let inherited = sheets
                        .get(from_t)
                        .and_then(|s| s.cols.get(from_c))
                        .and_then(|col| col.format.clone());
                    if inherited.is_some() {
                        sheets[t].cols[c].format = inherited;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let mut consts = Vec::new();
        let lists: Vec<Option<Vec<String>>> = self
            .consts
            .iter()
            .map(|c| {
                self.column_list(&c.name).map(|items| {
                    items
                        .iter()
                        .filter_map(|i| match &i.kind {
                            ExprKind::Name(n) => Some(n.clone()),
                            _ => None,
                        })
                        .collect()
                })
            })
            .collect();
        for (i, info) in mem::take(&mut self.consts).into_iter().enumerate() {
            let ty = match &self.const_state[i] {
                St::Done(t) | St::Busy(t) => t.clone(),
                St::Pending => Ty::Any,
            };
            let columns = lists[i].clone().or(info.columns.clone());
            consts.push(Const {
                columns,
                name: info.name,
                node: self.const_out[i].take().unwrap_or(Node::error(info.span)),
                ty,
                stat: info.stat,
            });
        }
        Program {
            zone: self.ast.and_then(|ast| ast.zone.clone()),
            sheets,
            consts,
            funcs: mem::take(&mut self.funcs),
            order,
            col_refs: mem::take(&mut self.col_refs),
            warnings: Vec::new(),
            plots: mem::take(&mut self.plots),
        }
    }
}

fn unop_text(op: UnOp) -> &'static str {
    match op {
        UnOp::Neg => "-",
        UnOp::Not => "not",
        UnOp::BitNot => "+^",
        UnOp::UpTo => "^",
    }
}

/// Whether the text of a cell is text written in quotes.
fn quoted(cell: &str) -> bool {
    matches!(crate::convert::parse_literal(cell), Some(Lit::String(_)))
}

/// The constants every file has, which its own `const`, column or sheet of
/// the same name shadows. The exact ones are as the 2019 SI defines them;
/// `G` and `me` are CODATA 2022; `au` is as the IAU fixes it, and `ly` and
/// `ld` are `c` times a Julian year and a day. `gn` and `planck` are not `g` and `h`, which
/// are the gram and the hour.
pub const PRELUDE: &[(&str, &str)] = &[
    ("pi", "circumference over diameter"),
    ("tau", "2 pi, a whole turn"),
    ("e", "base of the natural logarithm"),
    ("phi", "the golden ratio"),
    ("i", "the imaginary unit"),
    ("c", "the speed of light"),
    ("gn", "standard gravity"),
    ("planck", "the Planck constant"),
    ("hbar", "planck / tau"),
    ("kB", "the Boltzmann constant"),
    ("NA", "the Avogadro constant"),
    ("R", "the gas constant"),
    ("qe", "the elementary charge"),
    ("G", "the gravitational constant"),
    ("me", "the electron mass"),
    ("au", "the astronomical unit"),
    ("ly", "the light year"),
    ("ld", "the light day"),
];

pub fn prelude(name: &str) -> Option<Lit> {
    let q = |v: f64, u: &str| {
        siquant::Unit::parse(u, siquant::Scope::Live)
            .ok()
            .map(|u| Lit::Quantity(v, 0.0, u))
    };
    match name {
        "pi" => Some(Lit::Float(std::f64::consts::PI)),
        "tau" => Some(Lit::Float(std::f64::consts::TAU)),
        "e" => Some(Lit::Float(std::f64::consts::E)),
        "phi" => Some(Lit::Float(std::f64::consts::GOLDEN_RATIO)),
        "i" => Some(Lit::Complex(0.0, 1.0)),
        "c" => q(299_792_458.0, "m.s^-1"),
        "gn" => q(9.80665, "m.s^-2"),
        "planck" => q(6.62607015e-34, "J.s"),
        "hbar" => q(6.62607015e-34 / std::f64::consts::TAU, "J.s"),
        "kB" => q(1.380649e-23, "J.K^-1"),
        "NA" => q(6.02214076e23, "mol^-1"),
        "R" => q(6.02214076e23 * 1.380649e-23, "J.mol^-1.K^-1"),
        "qe" => q(1.602176634e-19, "C"),
        "G" => q(6.67430e-11, "m^3.kg^-1.s^-2"),
        "me" => q(9.1093837139e-31, "kg"),
        // Exact: the IAU astronomical unit, and the distance light goes in a
        // Julian year (365.25 days) and in a day.
        "au" => q(149_597_870_700.0, "m"),
        "ly" => q(9_460_730_472_580_800.0, "m"),
        "ld" => q(25_902_068_371_200.0, "m"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sheet of the four columns `Month`, `Revenue`, `Cost` and `Balance`,
    /// with `formulas` added as computed columns.
    fn sheet(formulas: &str) -> Program {
        let names: Vec<&str> = formulas
            .lines()
            .filter_map(|l| l.split_once(":=").map(|(name, _)| name.trim()))
            .collect();
        let header = names.iter().map(|n| format!(" {n} |")).collect::<String>();
        let cells = names.iter().map(|_| " * |").collect::<String>();
        let text = format!(
            "=sheet Sales\n\n\
             | Month | Revenue | Cost |{header}\n\
             | Jan   | 100     | 60   |{cells}\n\
             | Feb   | 120     | 70   |{cells}\n\n\
             {formulas}\n\n=end sheet\n"
        );
        let (program, diags) = compile(&text, 0);
        assert!(diags.is_empty(), "{text}\n{diags:?}");
        program
    }

    /// Whether the column named `name` of the first sheet is elementwise.
    fn is_elementwise(program: &Program, name: &str) -> bool {
        let col = program.sheets[0]
            .cols
            .iter()
            .find(|c| c.name == name)
            .expect("the column is there");
        col.elementwise
    }

    #[test]
    fn a_same_row_formula_is_elementwise() {
        let p = sheet("Profit := Revenue - Cost");
        assert!(is_elementwise(&p, "Profit"));
    }

    #[test]
    fn a_formula_of_literals_is_elementwise() {
        let p = sheet("One := 1 + 1");
        assert!(is_elementwise(&p, "One"));
    }

    #[test]
    fn reading_an_earlier_row_is_not_elementwise() {
        let p = sheet("Running := Revenue + [Running; *-1] // 0");
        assert!(!is_elementwise(&p, "Running"));
    }

    /// A sheet whose column `B` holds a seed in its first row and a cell
    /// that reads a row of `B` by number.
    fn seeded(cell: &str) -> Vec<Diagnostic> {
        let text = format!(
            "=sheet T\n\n| A | B |\n| - | - |\n| 1 | 100 |\n| 2 | {cell} |\n\n=end sheet\n"
        );
        compile(&text, 0).1
    }

    #[test]
    fn a_cell_may_read_a_row_of_its_own_column_by_number() {
        // The seed is a literal, so nothing reads itself (D227).
        assert!(seeded("=[B; 0]*A").is_empty());
        assert!(seeded("=[B; -2]*A").is_empty());
        // All of the column, or a row that is not fixed, still is.
        assert!(!seeded("=sum(B)").is_empty());
    }

    #[test]
    fn reading_a_whole_column_is_not_elementwise() {
        let p = sheet("Share := Revenue / Sales.Revenue.sum()");
        assert!(!is_elementwise(&p, "Share"));
    }

    #[test]
    fn a_column_of_cells_is_not_elementwise() {
        let p = sheet("Profit := Revenue - Cost");
        // `Revenue` holds cells of its own, so there is no formula of it to
        // be lowered, elementwise or not.
        assert!(!is_elementwise(&p, "Revenue"));
    }
}
