// Copyright (c) 2026 Stephen Roe

//! Plots of sheet data as SVG: line, bar, pie, candlestick, scatter, area,
//! stacked bars, steps, histogram, box, heatmap, waterfall, bubble, donut, and
//! horizontal bars, side by side or stacked.
//!
//! The marks (lines, bars, candles, error bars) are drawn by `plotters`, in
//! the data's own coordinates. Everything with text in it (the axes' labels,
//! the title, the legend) is written here as SVG `<text>`, because
//! `plotters` measures text with a system font and this crate has none: the
//! text is set by whatever shows the SVG. The ink is `currentColor` and the
//! background is clear, so a plot follows the page's light or dark.

use plotters::coord::Shift;
use plotters::coord::types::RangedCoordf64;
use plotters::prelude::*;
use std::fmt::Write as _;

mod contour;
mod street;
pub use contour::middle as contour_middle;
pub use street::Tiles;

/// What kind of plot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Line,
    Bar,
    Pie,
    /// Of an uncertain value (`value ± σ`), or of open, high, low and close.
    Candle,
    /// Points at a number along `x`, with error bars for an uncertain value.
    Scatter,
    /// A line with the area under it filled.
    Area,
    /// Bars of the columns, one on another.
    Stacked,
    /// A line that holds its value until the next row.
    Step,
    /// The counts of a column's values in equal bins.
    Histogram,
    /// A box for each column: quartiles, whiskers and outliers.
    Box,
    /// A cell for each value, as dark as it is large.
    Heatmap,
    /// Changes, one after another, and the total they come to.
    Waterfall,
    /// Points sized by a second column.
    Bubble,
    /// A pie with a hole.
    Donut,
    /// Bars from left to right, the labels down the side.
    Hbar,
    /// The same, with the bars of a row one after another.
    Hstacked,
    /// Contour lines of a value at GPS points, longitude across.
    Contour,
}

impl Kind {
    pub const NAMES: &'static str = "line, bar, pie, candle, scatter, area, stacked, step, histogram, box, heatmap, waterfall, bubble, donut, hbar, hstacked, contour";

    pub fn parse(name: &str) -> Option<Kind> {
        Some(match name {
            "line" => Kind::Line,
            "bar" => Kind::Bar,
            "pie" => Kind::Pie,
            "candle" => Kind::Candle,
            "scatter" => Kind::Scatter,
            "area" => Kind::Area,
            "stacked" => Kind::Stacked,
            "step" => Kind::Step,
            "histogram" => Kind::Histogram,
            "box" => Kind::Box,
            "heatmap" => Kind::Heatmap,
            "waterfall" => Kind::Waterfall,
            "bubble" => Kind::Bubble,
            "donut" => Kind::Donut,
            "hbar" => Kind::Hbar,
            "hstacked" => Kind::Hstacked,
            "contour" => Kind::Contour,
            _ => return None,
        })
    }
}

/// A mark of a plot as it is drawn, for a click on it: a rectangle in the
/// pixels of the drawing, and the row (and column of values) it stands for.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub row: usize,
    /// Which column of values, counting from the first.
    pub series: usize,
}

/// The mark under pixel (`x`, `y`): of those that hold it, the smallest.
pub fn hit_at(hits: &[Hit], x: f64, y: f64) -> Option<&Hit> {
    hits.iter()
        .filter(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
        .min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)))
}

/// How a plot is drawn.
#[derive(Clone, Debug)]
pub struct Spec {
    pub kind: Kind,
    pub title: Option<String>,
    pub width: u32,
    pub height: u32,
    /// The multiple of the uncertainty a candle's body covers; its wick is
    /// twice as far.
    pub k: f64,
    /// For a histogram: how many bins (by default from the number of values).
    pub bins: Option<usize>,
    /// For a contour plot: about how many lines (by default 8).
    pub levels: Option<usize>,
    /// For a contour plot: what is drawn behind it, if anything.
    pub background: Option<Background>,
    /// For a contour plot: how far it is zoomed and where it is panned to.
    pub view: View,
    /// Where the tiles of a detailed background come from.
    pub tiles: Option<Tiles>,
    /// For a contour plot: each point named by its label.
    pub names: bool,
    /// For a contour plot: fill the bands between the lines.
    pub shade: bool,
    /// For a contour plot: draw the lines between the bands.
    pub lines: bool,
    /// Each value written at its mark, beyond its error bar: of `x`, of `y`
    /// or both.
    pub labels: Axes,
    /// Tick marks on an axis, and the axis drawn along its edge.
    pub ticks: Axes,
    /// Logarithmic axes: where they apply (a line, step, scatter or bubble
    /// plot for `y`, and numeric `x` for `x`), and a value that is not above
    /// zero is left out.
    pub logx: bool,
    pub logy: bool,
    /// A least-squares line through each series, in the axes as drawn: with
    /// log axes it is a power law or an exponential.
    pub fit: Fit,
    /// The unit of each column, at its axis (and, for `y`, in the legend).
    pub units: Axes,
    /// Axes that reach zero, whatever the values are (but not on a log axis).
    pub origin: Axes,
    /// Whether to draw the legend; where it is left to the plot, one for
    /// several columns of values.
    pub legend: Option<bool>,
    /// Whether a line or area plot marks its points, and a scatter plot
    /// draws them.
    pub points: bool,
    /// The name of a palette, or none for the first.
    pub palette: String,
}

/// How far a contour plot is zoomed in, and where it is panned to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// How many times larger than the plot that fits all its points; 1 is
    /// that plot.
    pub zoom: f64,
    /// How far the middle has moved from the middle of its points, east and
    /// then north, in the pixels of the plot at zoom 1.
    pub pan: (f64, f64),
}

impl Default for View {
    fn default() -> View {
        View {
            zoom: 1.0,
            pan: (0.0, 0.0),
        }
    }
}

impl View {
    /// The most it zooms in.
    pub const MOST: f64 = 4096.0;

    /// Zoomed by `factor` about the point (`x`, `y`) of the frame, which is
    /// that many pixels to the right of and below its middle: the place
    /// under it stays under it.
    pub fn zoomed(self, factor: f64, (x, y): (f64, f64)) -> View {
        let zoom = (self.zoom * factor).clamp(1.0, View::MOST);
        if zoom == 1.0 {
            return View::default();
        }
        View {
            zoom,
            pan: (
                self.pan.0 + x / self.zoom - x / zoom,
                self.pan.1 - y / self.zoom + y / zoom,
            ),
        }
    }

    /// Moved so that the map follows a drag of (`x`, `y`) pixels.
    pub fn dragged(self, (x, y): (f64, f64)) -> View {
        if self.zoom == 1.0 {
            return self;
        }
        View {
            zoom: self.zoom,
            pan: (self.pan.0 - x / self.zoom, self.pan.1 + y / self.zoom),
        }
    }
}

/// What is drawn behind a contour plot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Background {
    /// A street map, and not the coastlines alone.
    pub detail: bool,
    /// In greys or plain ink, and not in color.
    pub mono: bool,
    /// At full strength, and not faint.
    pub sharp: bool,
}

/// A curve fitted to the values of each series.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fit {
    #[default]
    None,
    /// The points joined in order by straight segments.
    Polyline,
    /// The least-squares line.
    Straight,
    /// The least-squares parabola.
    Quadratic,
    /// A smooth curve through the points, a cubic Bézier between each pair.
    Bezier,
}

/// Which axes a setting is for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Axes {
    pub x: bool,
    pub y: bool,
}

impl From<(bool, bool)> for Axes {
    fn from((x, y): (bool, bool)) -> Axes {
        Axes { x, y }
    }
}

impl Spec {
    pub fn new(kind: Kind) -> Spec {
        Spec {
            kind,
            title: None,
            width: 640,
            height: 360,
            k: 1.0,
            bins: None,
            levels: None,
            background: None,
            view: View::default(),
            tiles: None,
            names: false,
            shade: true,
            lines: true,
            labels: Axes::default(),
            ticks: Axes::default(),
            logx: false,
            logy: false,
            fit: Fit::None,
            units: Axes::default(),
            origin: Axes::default(),
            legend: None,
            points: true,
            palette: String::new(),
        }
    }
}

/// One column of values. A gap is `None`; `sigma` is the uncertainty of each
/// value, 0 where there is none.
#[derive(Clone, Debug, Default)]
pub struct Series {
    pub name: String,
    pub values: Vec<Option<f64>>,
    pub sigma: Vec<f64>,
    /// The unit of the values, where the column has one.
    pub unit: Option<String>,
    /// Each value as its column shows it, for a data label; empty where
    /// they are not known.
    pub shown: Vec<String>,
    /// Drawn against the axis on the right, of its own scale: on a line,
    /// step or scatter plot, beside a series on the left.
    pub right: bool,
    /// Whole numbers only, as a column of `Integer`: its axis steps by one
    /// at the least.
    pub whole: bool,
    /// A color for each mark, red, green, blue and alpha, where the data
    /// gives one: `None` takes the palette's.
    pub colors: Vec<Option<[u8; 4]>>,
}

/// What is plotted: a label for each row, and the columns of values.
#[derive(Clone, Debug, Default)]
pub struct Table {
    pub labels: Vec<String>,
    pub series: Vec<Series>,
    /// The labels as numbers, where every one is: a scatter or a bubble plot
    /// needs them, and a line or area is drawn at them.
    pub xs: Option<Vec<Option<f64>>>,
    /// The unit of `xs`.
    pub x_unit: Option<String>,
    /// The labels are whole numbers only, as `Series::whole`.
    pub x_whole: bool,
    /// The latitude of each row, for a contour plot, whose `xs` are the
    /// longitudes.
    pub ys: Option<Vec<Option<f64>>>,
}

/// The palettes a plot may be drawn in: a name and eight colors, the first
/// of which is the major one. The first is the default.
const PALETTES: [(&str, [u32; 8]); 7] = [
    (
        "classic",
        [
            0x4E79A7, 0xF28E2B, 0x59A14F, 0xE15759, 0x76B7B2, 0xB07AA1, 0xEDC948, 0x9C755F,
        ],
    ),
    (
        "vivid",
        [
            0x1F77FF, 0xFF7F0E, 0x2CC25A, 0xE8263D, 0x9B4DFF, 0x00C2D1, 0xFFD500, 0xFF4FA3,
        ],
    ),
    (
        "pastel",
        [
            0x8DB6E2, 0xF7B77E, 0xA3D49A, 0xF1A0A1, 0xB7DCD9, 0xD9B8D2, 0xF3E19A, 0xC9B3A4,
        ],
    ),
    (
        "earth",
        [
            0x8C5A2B, 0x5E7D3A, 0xC9892F, 0x9E3D2F, 0x4F6D7A, 0xB7A27B, 0x6B4A5A, 0x3E5641,
        ],
    ),
    (
        "cool",
        [
            0x2B6CB0, 0x2C9AB7, 0x3B5BA5, 0x4DB6AC, 0x7E57C2, 0x5C8FD6, 0x26A69A, 0x1B3F73,
        ],
    ),
    (
        "warm",
        [
            0xD9480F, 0xF08C00, 0xC92A2A, 0xE8590C, 0xF4B400, 0xA61E4D, 0xD6336C, 0x8A3B12,
        ],
    ),
    (
        "mono",
        [
            0x37474F, 0x78909C, 0x546E7A, 0xB0BEC5, 0x263238, 0x90A4AE, 0x607D8B, 0xCFD8DC,
        ],
    ),
];

/// The names of the palettes and their colors as `#rrggbb`.
pub fn palettes() -> Vec<(&'static str, Vec<String>)> {
    PALETTES
        .iter()
        .map(|(name, colors)| (*name, colors.iter().map(|c| format!("#{c:06x}")).collect()))
        .collect()
}

thread_local! {
    /// The palette the plot being drawn uses.
    static CURRENT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn pick(i: usize) -> (u8, u8, u8) {
    let c = CURRENT.with(|p| PALETTES[p.get()].1)[i % 8];
    ((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn color(i: usize) -> RGBColor {
    let (r, g, b) = pick(i);
    RGBColor(r, g, b)
}

fn hex(i: usize) -> String {
    let (r, g, b) = pick(i);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The color of the mark of row `i` and its opacity: the row's own, or the
/// palette's `p`. Pure black is nudged, which is what the ink is written as
/// before it is made to follow the page.
fn mark(s: &Series, i: usize, p: usize) -> (RGBColor, f64) {
    match s.colors.get(i).copied().flatten() {
        Some([0, 0, 0, a]) => (RGBColor(0, 0, 1), f64::from(a) / 255.0),
        Some([r, g, b, a]) => (RGBColor(r, g, b), f64::from(a) / 255.0),
        None => (color(p), 1.0),
    }
}

/// The `fill` of that mark in SVG, with its opacity where it is not full.
fn mark_fill(s: &Series, i: usize, p: usize) -> String {
    let (RGBColor(r, g, b), a) = mark(s, i, p);
    let opacity = if a < 1.0 {
        format!("\" fill-opacity=\"{a:.3}")
    } else {
        String::new()
    };
    format!("#{r:02x}{g:02x}{b:02x}{opacity}")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A number as an axis shows it: no more places than its step needs.
fn tick_text(v: f64, step: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e9 || v.abs() < 1e-6) {
        return format!("{v:e}");
    }
    let places = if step >= 1.0 {
        0
    } else {
        (-step.log10().floor()) as usize
    };
    format!("{v:.places$}")
}

/// Round numbers from `lo` to `hi`, about `n` of them, and the step.
fn nice_ticks(lo: f64, hi: f64, n: usize) -> (Vec<f64>, f64) {
    let span = (hi - lo).max(f64::MIN_POSITIVE);
    let raw = span / n.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    let first = (lo / step).ceil() as i64;
    let last = (hi / step).floor() as i64;
    ((first..=last).map(|i| i as f64 * step).collect(), step)
}

/// Where the labels of an axis go, and what they say. A logarithmic axis is
/// in the logarithms of its values: a label at each power of ten, and at 2
/// and 5 of each where it spans fewer than three.
fn axis_ticks(lo: f64, hi: f64, n: usize, log: bool, whole: bool) -> Vec<(f64, String)> {
    if !log {
        let (mut ticks, mut step) = nice_ticks(lo, hi, n);
        // Whole numbers have no labels between them.
        if whole && step < 1.0 {
            step = 1.0;
            ticks = ((lo.ceil() as i64)..=(hi.floor() as i64))
                .map(|i| i as f64)
                .collect();
        }
        return ticks.into_iter().map(|v| (v, tick_text(v, step))).collect();
    }
    let every = (((hi - lo) / 8.0).ceil() as i32).max(1);
    let mantissas: &[f64] = if hi - lo < 3.0 {
        &[1.0, 2.0, 5.0]
    } else {
        &[1.0]
    };
    let mut out = Vec::new();
    for k in (lo.floor() as i32)..=(hi.ceil() as i32) {
        if k.rem_euclid(every) != 0 {
            continue;
        }
        let base = 10f64.powi(k);
        for m in mantissas {
            let at = (m * base).log10();
            if at >= lo - 1e-9 && at <= hi + 1e-9 {
                out.push((at, tick_text(m * base, base.min(1.0))));
            }
        }
    }
    out
}

/// The table with the logarithms of what a log axis is drawn from, and
/// whether each axis is one. A value that is not above zero has none.
fn log_table(spec: &Spec, table: &Table) -> (Table, bool, bool) {
    let kind = spec.kind;
    let logy = spec.logy && matches!(kind, Kind::Line | Kind::Step | Kind::Scatter | Kind::Bubble);
    let logx = spec.logx
        && table.xs.is_some()
        && matches!(
            kind,
            Kind::Line | Kind::Step | Kind::Scatter | Kind::Bubble | Kind::Area
        );
    let mut t = table.clone();
    if logy {
        for (i, s) in t.series.iter_mut().enumerate() {
            // A bubble's second column is a size, not a height.
            if kind == Kind::Bubble && i > 0 {
                continue;
            }
            for v in s.values.iter_mut() {
                *v = v.filter(|x| *x > 0.0).map(f64::log10);
            }
            s.sigma.iter_mut().for_each(|x| *x = 0.0);
        }
    }
    if logx && let Some(xs) = t.xs.as_mut() {
        for x in xs.iter_mut() {
            *x = x.filter(|v| *v > 0.0).map(f64::log10);
        }
    }
    (t, logx, logy)
}

/// The unit the series share, where they all have one.
fn common_unit(series: &[Series]) -> Option<String> {
    let first = series.first()?.unit.clone()?;
    series
        .iter()
        .all(|s| s.unit.as_ref() == Some(&first))
        .then_some(first)
}

type Chart<'a> = ChartContext<'a, SVGBackend<'a>, Cartesian2d<RangedCoordf64, RangedCoordf64>>;

/// The SVG of a plot, or why there is none.
pub fn render(spec: &Spec, table: &Table) -> Result<String, String> {
    render_hits(spec, table).map(|(svg, _)| svg)
}

/// The SVG of a plot, and where its marks are.
pub fn render_hits(spec: &Spec, table: &Table) -> Result<(String, Vec<Hit>), String> {
    if table.labels.is_empty() {
        return Err("there are no rows to plot".to_string());
    }
    if table.series.is_empty() {
        return Err("there is no column of values to plot".to_string());
    }
    CURRENT.with(|p| {
        p.set(
            PALETTES
                .iter()
                .position(|(n, _)| *n == spec.palette)
                .unwrap_or(0),
        )
    });
    let (w, h) = (spec.width.max(120), spec.height.max(90));
    let mut buf = String::new();
    let mut text = String::new();
    let mut hits = Vec::new();
    {
        let root = SVGBackend::with_string(&mut buf, (w, h)).into_drawing_area();
        match spec.kind {
            Kind::Pie => pie(spec, table, 0.0, &mut text)?,
            Kind::Donut => pie(spec, table, 0.55, &mut text)?,
            Kind::Heatmap => heatmap(spec, table, &mut text, &mut hits)?,
            Kind::Contour => contour::draw(spec, table, &mut text, &mut hits)?,
            Kind::Hbar | Kind::Hstacked => hbar(spec, table, &mut text, &mut hits)?,
            _ => {
                let (table, logx, logy) = log_table(spec, table);
                let mut prep = prepare(spec, &table)?;
                (prep.logx, prep.logy) = (logx, logy);
                cartesian(spec, &prep, &root, &mut text, &mut hits)?;
            }
        }
        root.present().map_err(|e| e.to_string())?;
    }
    let at = buf.rfind("</svg>").ok_or("the SVG was not written")?;
    let mut out = buf[..at].to_string();
    if let Some(title) = &spec.title {
        let _ = writeln!(
            text,
            "<text x=\"{}\" y=\"20\" text-anchor=\"middle\" font-size=\"15\" font-weight=\"600\">{}</text>",
            w / 2,
            escape(title)
        );
    }
    let _ = writeln!(
        out,
        "<g font-family=\"sans-serif\" font-size=\"12\" fill=\"#000000\">\n{text}</g>"
    );
    out.push_str("</svg>");
    // Ink follows the page; and no blank line, which would end an HTML
    // block in Markdown.
    let out = out.replace("#000000", "currentColor");
    let svg = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Ok((svg, hits))
}

/// The legend: a swatch and a name for each, along the top.
fn legend(names: &[(String, String)], width: f64, text: &mut String) {
    let size = |n: &str| 26.0 + n.chars().count() as f64 * 6.5;
    let total: f64 = names.iter().map(|(n, _)| size(n)).sum();
    let mut x = ((width - total) / 2.0).max(8.0);
    for (name, fill) in names {
        let _ = writeln!(
            text,
            "<rect x=\"{x:.1}\" y=\"30\" width=\"12\" height=\"12\" rx=\"2\" fill=\"{fill}\"/>\n<text x=\"{:.1}\" y=\"40\">{}</text>",
            x + 17.0,
            escape(name)
        );
        x += size(name);
    }
}

/// The quartiles of one column, and the whiskers (the furthest values within
/// 1.5 times the range between the quartiles) and the values beyond them.
struct BoxStat {
    lo: f64,
    q1: f64,
    med: f64,
    q3: f64,
    hi: f64,
    outliers: Vec<f64>,
}

/// What a plot is drawn from, once the kind has made of the table what it
/// needs.
struct Prep {
    table: Table,
    /// The labels as numbers, for the kinds drawn at them.
    xv: Option<Vec<f64>>,
    boxes: Vec<BoxStat>,
    /// A waterfall's bars: where each starts and ends.
    bars: Vec<(f64, f64)>,
    /// A line in the corner, about what is drawn.
    note: Option<String>,
    /// The axes are logarithmic: the values are already their logarithms.
    logx: bool,
    logy: bool,
}

fn quantile(sorted: &[f64], p: f64) -> f64 {
    let at = p * (sorted.len() - 1) as f64;
    let (a, b) = (at.floor() as usize, at.ceil() as usize);
    sorted[a] + (sorted[b] - sorted[a]) * (at - a as f64)
}

fn prepare(spec: &Spec, table: &Table) -> Result<Prep, String> {
    let mut prep = Prep {
        table: table.clone(),
        xv: None,
        boxes: Vec::new(),
        bars: Vec::new(),
        note: None,
        logx: false,
        logy: false,
    };
    let numbers = |s: &Series| -> Vec<f64> {
        s.values
            .iter()
            .flatten()
            .copied()
            .filter(|v| v.is_finite())
            .collect()
    };
    match spec.kind {
        Kind::Scatter | Kind::Bubble | Kind::Line | Kind::Step | Kind::Area => {
            prep.xv = table
                .xs
                .as_ref()
                .map(|xs| xs.iter().map(|x| x.unwrap_or(f64::NAN)).collect());
            if prep.xv.is_none() && matches!(spec.kind, Kind::Scatter | Kind::Bubble) {
                return Err(format!(
                    "a {} plot needs numbers in `x`, and the labels are not",
                    if spec.kind == Kind::Scatter {
                        "scatter"
                    } else {
                        "bubble"
                    }
                ));
            }
            if spec.kind == Kind::Bubble && table.series.len() < 2 {
                return Err(
                    "a bubble plot needs two columns of values: the height, then the size"
                        .to_string(),
                );
            }
        }
        Kind::Histogram => {
            let all: Vec<f64> = table.series.iter().flat_map(numbers).collect();
            if all.is_empty() {
                return Err("there are no numbers to plot".to_string());
            }
            let n = all.len();
            let bins = spec
                .bins
                .unwrap_or_else(|| (((n as f64).log2().ceil() as usize) + 1).clamp(3, 40))
                .max(1);
            let (mut lo, mut hi) = all
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                    (a.min(*v), b.max(*v))
                });
            if lo == hi {
                lo -= 0.5;
                hi += 0.5;
            }
            let width = (hi - lo) / bins as f64;
            let mut series = Vec::new();
            for s in &table.series {
                let mut counts = vec![0.0; bins];
                for v in numbers(s) {
                    let b = (((v - lo) / width) as usize).min(bins - 1);
                    counts[b] += 1.0;
                }
                series.push(Series {
                    name: s.name.clone(),
                    values: counts.into_iter().map(Some).collect(),
                    sigma: vec![0.0; bins],
                    unit: None,
                    shown: Vec::new(),
                    right: false,
                    whole: true,
                    ..Series::default()
                });
            }
            prep.table = Table {
                labels: (0..bins)
                    .map(|b| tick_text(lo + (b as f64 + 0.5) * width, width))
                    .collect(),
                series,
                xs: None,
                x_unit: None,
                x_whole: false,
                ys: None,
            };
            prep.note = Some(format!(
                "{n} values, {bins} bins of {}",
                tick_text(width, width / 10.0)
            ));
        }
        Kind::Box => {
            let mut labels = Vec::new();
            for s in &table.series {
                let mut v = numbers(s);
                if v.is_empty() {
                    continue;
                }
                v.sort_by(|a, b| a.total_cmp(b));
                let (q1, med, q3) = (quantile(&v, 0.25), quantile(&v, 0.5), quantile(&v, 0.75));
                let reach = 1.5 * (q3 - q1);
                let inside = |x: &&f64| **x >= q1 - reach && **x <= q3 + reach;
                let lo = v
                    .iter()
                    .filter(inside)
                    .fold(f64::INFINITY, |a, b| a.min(*b));
                let hi = v
                    .iter()
                    .filter(inside)
                    .fold(f64::NEG_INFINITY, |a, b| a.max(*b));
                let outliers = v.iter().filter(|x| !inside(x)).copied().collect();
                prep.boxes.push(BoxStat {
                    lo,
                    q1,
                    med,
                    q3,
                    hi,
                    outliers,
                });
                labels.push(s.name.clone());
            }
            if prep.boxes.is_empty() {
                return Err("there are no numbers to plot".to_string());
            }
            prep.table = Table {
                labels,
                series: Vec::new(),
                xs: None,
                x_unit: None,
                x_whole: false,
                ys: None,
            };
            prep.note = Some("box: quartiles, whiskers to 1.5 × the range".to_string());
        }
        Kind::Waterfall => {
            let s = &table.series[0];
            let mut level = 0.0;
            for v in &s.values {
                let d = v.unwrap_or(0.0);
                prep.bars.push((level, level + d));
                level += d;
            }
            prep.bars.push((0.0, level));
            let mut labels = table.labels.clone();
            labels.push("Total".to_string());
            let n = labels.len();
            prep.table = Table {
                labels,
                series: vec![Series {
                    name: s.name.clone(),
                    values: prep.bars.iter().map(|b| Some(b.1)).collect(),
                    sigma: vec![0.0; n],
                    unit: s.unit.clone(),
                    shown: Vec::new(),
                    right: false,
                    whole: s.whole,
                    ..Series::default()
                }],
                xs: None,
                x_unit: None,
                x_whole: false,
                ys: None,
            };
        }
        _ => {}
    }
    Ok(prep)
}

fn cartesian(
    spec: &Spec,
    prep: &Prep,
    root: &DrawingArea<SVGBackend, Shift>,
    text: &mut String,
    hits: &mut Vec<Hit>,
) -> Result<(), String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let kind = spec.kind;
    let table = &prep.table;
    let n = table.labels.len();
    let series = &table.series;
    let ohlc = kind == Kind::Candle && series.len() == 4;
    if kind == Kind::Candle && !ohlc && series.len() != 1 {
        return Err(
            "a candle plot takes one uncertain column, or four: open, high, low and close"
                .to_string(),
        );
    }
    // Bars start at zero, and an area is filled down to it.
    let zero = matches!(
        kind,
        Kind::Bar | Kind::Area | Kind::Stacked | Kind::Histogram | Kind::Waterfall
    );
    let numeric_x = prep.xv.is_some();
    let xat = |i: usize| prep.xv.as_ref().map_or(i as f64, |v| v[i]);

    // What the vertical axis must cover.
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut see = |v: f64| {
        lo = lo.min(v);
        hi = hi.max(v);
    };
    let ys = if kind == Kind::Bubble {
        &series[..1]
    } else {
        &series[..]
    };
    // Series on an axis of their own on the right, beside those on the left.
    let dual = matches!(
        kind,
        Kind::Line | Kind::Step | Kind::Scatter | Kind::Bar | Kind::Area
    ) && series.iter().any(|s| s.right)
        && series.iter().any(|s| !s.right);
    let on_left = |s: &Series| !dual || !s.right;
    match kind {
        Kind::Stacked => {
            for i in 0..n {
                let (mut up, mut down) = (0.0, 0.0);
                for s in series {
                    let v = s.values.get(i).copied().flatten().unwrap_or(0.0);
                    if v >= 0.0 { up += v } else { down += v }
                }
                see(up);
                see(down);
            }
        }
        Kind::Box => {
            for b in &prep.boxes {
                see(b.lo);
                see(b.hi);
                b.outliers.iter().for_each(|v| see(*v));
            }
        }
        Kind::Waterfall => prep.bars.iter().for_each(|b| {
            see(b.0);
            see(b.1);
        }),
        _ => {
            for s in ys.iter().filter(|s| on_left(s)) {
                for (i, v) in s.values.iter().enumerate() {
                    let Some(v) = v else { continue };
                    let sigma = s.sigma.get(i).copied().unwrap_or(0.0);
                    let reach = match kind {
                        Kind::Candle => 2.0 * spec.k * sigma,
                        Kind::Line | Kind::Bar | Kind::Scatter => sigma,
                        _ => 0.0,
                    };
                    see(v - reach);
                    see(v + reach);
                }
            }
        }
    }
    if !lo.is_finite() {
        return Err("there are no numbers to plot".to_string());
    }
    if zero || (spec.origin.y && !prep.logy) {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    }
    if lo == hi {
        lo -= 1.0;
        hi += 1.0;
    }
    let (below, above) = match kind {
        Kind::Bar => (0.0, 0.0),
        Kind::Bubble => ((hi - lo) * 0.12, (hi - lo) * 0.12),
        _ if zero => (0.0, (hi - lo) * 0.04),
        _ => ((hi - lo) * 0.05, (hi - lo) * 0.05),
    };
    let (ylo, yhi) = (lo - below, hi + above);
    // An axis of whole numbers only: those of its series are all.
    let whole = |right: bool| {
        let mut on = ys.iter().filter(|s| (dual && s.right) == right).peekable();
        on.peek().is_some() && on.all(|s| s.whole)
    };
    let yticks = axis_ticks(ylo, yhi, 6, prep.logy, whole(false));
    // The reach of the right axis, padded as the left is.
    let right_axis = if dual {
        let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
        for s in series.iter().filter(|s| s.right) {
            for (i, v) in s.values.iter().enumerate() {
                let Some(v) = v else { continue };
                let sigma = match kind {
                    Kind::Line | Kind::Scatter | Kind::Bar => {
                        s.sigma.get(i).copied().unwrap_or(0.0)
                    }
                    _ => 0.0,
                };
                (a, b) = (a.min(v - sigma), b.max(v + sigma));
            }
        }
        if zero {
            // Bars stand on zero on both axes: the right is the left, scaled.
            let up = if yhi > 0.0 { b.max(0.0) / yhi } else { 0.0 };
            let down = if ylo < 0.0 { a.min(0.0) / ylo } else { 0.0 };
            let m = up.max(down);
            let m = if m > 0.0 && m.is_finite() { m } else { 1.0 };
            a.is_finite().then_some((ylo * m, yhi * m))
        } else {
            if spec.origin.y && !prep.logy {
                (a, b) = (a.min(0.0), b.max(0.0));
            }
            if a == b {
                (a, b) = (a - 1.0, b + 1.0);
            }
            a.is_finite()
                .then_some((a - (b - a) * 0.05, b + (b - a) * 0.05))
        }
    } else {
        None
    };
    // A value on the right, as a height on the left's scale, and back.
    let (rlo, scale) = right_axis.map_or((0.0, 1.0), |(a, b)| (a, (yhi - ylo) / (b - a)));
    let to_left = |v: f64| ylo + (v - rlo) * scale;
    let from_left = |s: &Series, v: f64| {
        if right_axis.is_some() && s.right {
            (v - ylo) / scale + rlo
        } else {
            v
        }
    };
    let rticks = right_axis.map(|(a, b)| axis_ticks(a, b, 6, prep.logy, whole(true)));
    let value_unit_series = if kind == Kind::Bubble {
        &series[..1]
    } else {
        &series[..]
    };
    let left_series: Vec<Series> = value_unit_series
        .iter()
        .filter(|s| on_left(s))
        .cloned()
        .collect();
    let right_series: Vec<Series> = series.iter().filter(|s| dual && s.right).cloned().collect();
    let yunit = if spec.units.y {
        common_unit(&left_series)
    } else {
        None
    };
    let y2unit = if spec.units.y && rticks.is_some() {
        common_unit(&right_series)
    } else {
        None
    };
    // From here on, a series on the right is drawn in the left's heights.
    let mapped: Vec<Series>;
    let series: &[Series] = if right_axis.is_some() {
        mapped = series
            .iter()
            .map(|s| {
                let mut t = s.clone();
                if s.right {
                    t.values = s.values.iter().map(|v| v.map(to_left)).collect();
                    t.sigma = s.sigma.iter().map(|x| x * scale).collect();
                }
                t
            })
            .collect();
        &mapped
    } else {
        series
    };
    let ys = if kind == Kind::Bubble {
        &series[..1]
    } else {
        series
    };
    let xunit = if spec.units.x && numeric_x {
        table.x_unit.clone()
    } else {
        None
    };

    let (width, height) = (spec.width as f64, spec.height as f64);
    let multi = series.len() > 1
        && matches!(
            kind,
            Kind::Line
                | Kind::Bar
                | Kind::Area
                | Kind::Stacked
                | Kind::Step
                | Kind::Scatter
                | Kind::Histogram
        );
    // A legend names the columns: by default where there are several.
    let legend_on = spec.legend.unwrap_or(multi)
        && matches!(
            kind,
            Kind::Line
                | Kind::Bar
                | Kind::Area
                | Kind::Stacked
                | Kind::Step
                | Kind::Scatter
                | Kind::Histogram
        );
    let left = 18.0
        + yticks
            .iter()
            .map(|(_, t)| t.chars().count())
            .max()
            .unwrap_or(2) as f64
            * 6.5;
    let (right, top, bottom) = (
        rticks.as_ref().map_or(16.0, |t| {
            18.0 + t.iter().map(|(_, l)| l.chars().count()).max().unwrap_or(2) as f64 * 6.5
        }),
        match (legend_on, spec.title.is_some()) {
            (true, _) => 52.0,
            (false, true) => 34.0,
            _ => 12.0,
        } + if yunit.is_some() || y2unit.is_some() {
            12.0
        } else {
            0.0
        },
        30.0 + if xunit.is_some() { 12.0 } else { 0.0 },
    );
    let (x0, x1) = if numeric_x {
        let xs: Vec<f64> = (0..n).map(xat).filter(|x| x.is_finite()).collect();
        let (a, b) = xs
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                (a.min(*x), b.max(*x))
            });
        if !a.is_finite() {
            return Err("there are no numbers along `x`".to_string());
        }
        let (a, b) = if spec.origin.x && !prep.logx {
            (a.min(0.0), b.max(0.0))
        } else {
            (a, b)
        };
        let span = if b > a { b - a } else { 2.0 };
        let pad = span
            * if matches!(kind, Kind::Scatter | Kind::Bubble) {
                0.08
            } else {
                0.0
            };
        if b > a {
            (a - pad, b + pad)
        } else {
            (a - 1.0, a + 1.0)
        }
    } else {
        match kind {
            Kind::Bar
            | Kind::Candle
            | Kind::Stacked
            | Kind::Histogram
            | Kind::Box
            | Kind::Waterfall => (-0.5, n as f64 - 0.5),
            _ if n == 1 => (-0.5, 0.5),
            _ => (0.0, (n - 1) as f64),
        }
    };
    let area = root.margin(top as i32, bottom as i32, left as i32, right as i32);
    let mut chart: Chart = ChartBuilder::on(&area)
        .build_cartesian_2d(x0..x1, ylo..yhi)
        .map_err(|x| e(&x))?;
    // Pixels in the whole drawing, not in the margin's area.
    let px = |chart: &Chart, x: f64, y: f64| {
        let (a, b) = chart.backend_coord(&(x, y));
        (a as f64, b as f64)
    };

    // The grid, and the vertical axis' labels.
    for (t, label) in &yticks {
        chart
            .draw_series(std::iter::once(PathElement::new(
                vec![(x0, *t), (x1, *t)],
                BLACK.mix(0.12).stroke_width(1),
            )))
            .map_err(|x| e(&x))?;
        let (_, y) = px(&chart, x0, *t);
        let _ = writeln!(
            text,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" opacity=\"0.75\">{}</text>",
            left - 6.0,
            y + 4.0,
            label
        );
        if spec.ticks.y {
            let _ = writeln!(
                text,
                "<line x1=\"{:.1}\" x2=\"{left:.1}\" y1=\"{y:.1}\" y2=\"{y:.1}\" stroke=\"#000000\" opacity=\"0.55\"/>",
                left - 4.0
            );
        }
    }
    // The axes along the edges of the plot.
    if spec.ticks.y {
        let _ = writeln!(
            text,
            "<path d=\"M{left:.1} {top:.1}V{:.1}\" fill=\"none\" stroke=\"#000000\" opacity=\"0.55\"/>",
            height - bottom
        );
    }
    if spec.ticks.x {
        let _ = writeln!(
            text,
            "<path d=\"M{left:.1} {:.1}H{:.1}\" fill=\"none\" stroke=\"#000000\" opacity=\"0.55\"/>",
            height - bottom,
            width - right
        );
    }
    if let Some(unit) = &yunit {
        // Set against the axis; where it is too long for the margin, from the
        // edge of the drawing, so that it is not cut off.
        let fits = unit.chars().count() as f64 * 6.5 + 6.0 <= left - 6.0;
        let _ = writeln!(
            text,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"{}\" opacity=\"0.75\" font-style=\"italic\">{}</text>",
            if fits { left - 6.0 } else { 8.0 },
            top - 6.0,
            if fits { "end" } else { "start" },
            escape(unit)
        );
    }
    if let Some(ticks) = &rticks {
        // In the series' own color, where the right axis has one.
        let ink = match right_series.len() {
            1 => series
                .iter()
                .position(|s| s.right)
                .map_or("#000000".to_string(), hex),
            _ => "#000000".to_string(),
        };
        let edge = width - right;
        for (t, label) in ticks {
            let (_, y) = px(&chart, x1, to_left(*t));
            let _ = writeln!(
                text,
                "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"{ink}\" opacity=\"0.75\">{}</text>",
                edge + 6.0,
                y + 4.0,
                label
            );
            if spec.ticks.y {
                let _ = writeln!(
                    text,
                    "<line x1=\"{edge:.1}\" x2=\"{:.1}\" y1=\"{y:.1}\" y2=\"{y:.1}\" stroke=\"#000000\" opacity=\"0.55\"/>",
                    edge + 4.0
                );
            }
        }
        if spec.ticks.y {
            let _ = writeln!(
                text,
                "<path d=\"M{edge:.1} {top:.1}V{:.1}\" fill=\"none\" stroke=\"#000000\" opacity=\"0.55\"/>",
                height - bottom
            );
        }
        if let Some(unit) = &y2unit {
            let fits = unit.chars().count() as f64 * 6.5 + 6.0 <= right - 6.0;
            let _ = writeln!(
                text,
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"{}\" fill=\"{ink}\" opacity=\"0.75\" font-style=\"italic\">{}</text>",
                if fits { edge + 6.0 } else { width - 8.0 },
                top - 6.0,
                if fits { "start" } else { "end" },
                escape(unit)
            );
        }
    }
    if let Some(unit) = &xunit {
        let _ = writeln!(
            text,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" opacity=\"0.75\" font-style=\"italic\">{}</text>",
            width - right,
            height - 4.0,
            escape(unit)
        );
    }
    // The axis along the bottom, at zero where that is in view.
    let base = if !prep.logy && ylo <= 0.0 && yhi >= 0.0 {
        0.0
    } else {
        ylo
    };
    chart
        .draw_series(std::iter::once(PathElement::new(
            vec![(x0, base), (x1, base)],
            BLACK.mix(0.55).stroke_width(1),
        )))
        .map_err(|x| e(&x))?;

    // The labels along it, thinned to what fits.
    if numeric_x {
        let xt = axis_ticks(
            x0,
            x1,
            ((width - left - right) / 70.0).max(2.0) as usize,
            prep.logx,
            table.x_whole,
        );
        for (t, label) in xt {
            chart
                .draw_series(std::iter::once(PathElement::new(
                    vec![(t, ylo), (t, yhi)],
                    BLACK.mix(0.08).stroke_width(1),
                )))
                .map_err(|x| e(&x))?;
            let (x, _) = px(&chart, t, base);
            let _ = writeln!(
                text,
                "<text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" opacity=\"0.75\">{}</text>",
                height - bottom + 16.0,
                label
            );
            if spec.ticks.x {
                let _ = writeln!(
                    text,
                    "<line x1=\"{x:.1}\" x2=\"{x:.1}\" y1=\"{:.1}\" y2=\"{:.1}\" stroke=\"#000000\" opacity=\"0.55\"/>",
                    height - bottom,
                    height - bottom + 4.0
                );
            }
        }
    } else {
        let longest = table
            .labels
            .iter()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(1);
        let every = ((longest as f64 * 6.5 + 10.0) * n as f64 / (width - left - right))
            .ceil()
            .max(1.0) as usize;
        for (i, label) in table.labels.iter().enumerate().step_by(every) {
            let (x, _) = px(&chart, i as f64, base);
            let _ = writeln!(
                text,
                "<text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" opacity=\"0.75\">{}</text>",
                height - bottom + 16.0,
                escape(label)
            );
            if spec.ticks.x {
                let _ = writeln!(
                    text,
                    "<line x1=\"{x:.1}\" x2=\"{x:.1}\" y1=\"{:.1}\" y2=\"{:.1}\" stroke=\"#000000\" opacity=\"0.55\"/>",
                    height - bottom,
                    height - bottom + 4.0
                );
            }
        }
    }

    match kind {
        Kind::Line | Kind::Step | Kind::Area => {
            for (si, s) in series.iter().enumerate() {
                let c = color(si);
                // A gap breaks the line.
                let mut runs: Vec<Vec<(f64, f64)>> = vec![Vec::new()];
                for (i, v) in s.values.iter().enumerate() {
                    match v {
                        Some(v) if xat(i).is_finite() => {
                            runs.last_mut().unwrap().push((xat(i), *v))
                        }
                        _ => runs.push(Vec::new()),
                    }
                }
                for run in runs {
                    match kind {
                        Kind::Step => {
                            let mut path = Vec::new();
                            for (j, p) in run.iter().enumerate() {
                                path.push(*p);
                                if let Some(next) = run.get(j + 1) {
                                    path.push((next.0, p.1));
                                }
                            }
                            if path.len() > 1 {
                                chart
                                    .draw_series(LineSeries::new(path, c.stroke_width(2)))
                                    .map_err(|x| e(&x))?;
                            }
                        }
                        // An area with a curve is shaded to the curve, which is
                        // drawn with the fits: here are only its points.
                        Kind::Area if !matches!(spec.fit, Fit::None | Fit::Polyline) => {
                            if spec.points {
                                chart
                                    .draw_series(run.iter().map(|p| Circle::new(*p, 3, c.filled())))
                                    .map_err(|x| e(&x))?;
                            }
                        }
                        Kind::Area => {
                            if run.len() > 1 {
                                let mut shape = vec![(run[0].0, base)];
                                shape.extend(run.iter().copied());
                                shape.push((run[run.len() - 1].0, base));
                                chart
                                    .draw_series(std::iter::once(Polygon::new(
                                        shape,
                                        c.mix(0.3).filled(),
                                    )))
                                    .map_err(|x| e(&x))?;
                                chart
                                    .draw_series(LineSeries::new(run.clone(), c.stroke_width(2)))
                                    .map_err(|x| e(&x))?;
                            }
                            if spec.points {
                                chart
                                    .draw_series(run.iter().map(|p| Circle::new(*p, 3, c.filled())))
                                    .map_err(|x| e(&x))?;
                            }
                        }
                        _ => {
                            // With a fit, that is the line: the points keep their error bars.
                            if run.len() > 1 && spec.fit == Fit::Polyline {
                                chart
                                    .draw_series(LineSeries::new(run.clone(), c.stroke_width(2)))
                                    .map_err(|x| e(&x))?;
                            }
                            if spec.points {
                                chart
                                    .draw_series(run.iter().map(|p| Circle::new(*p, 3, c.filled())))
                                    .map_err(|x| e(&x))?;
                            }
                        }
                    }
                }
                if kind == Kind::Line {
                    error_bars(&mut chart, s, xat, c.mix(1.0))?;
                }
            }
        }
        Kind::Scatter => {
            for (si, s) in series.iter().enumerate() {
                let c = color(si);
                chart
                    .draw_series(s.values.iter().enumerate().filter_map(|(i, v)| {
                        let v = (*v).filter(|_| spec.points)?;
                        let (c, a) = mark(s, i, si);
                        xat(i)
                            .is_finite()
                            .then(|| Circle::new((xat(i), v), 4, c.mix(0.85 * a).filled()))
                    }))
                    .map_err(|x| e(&x))?;
                error_bars(&mut chart, s, xat, c.mix(1.0))?;
            }
        }
        Kind::Bubble => {
            let size = &series[1];
            let sizes: Vec<f64> = size.values.iter().flatten().copied().collect();
            let (smin, smax) = sizes
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                    (a.min(*v), b.max(*v))
                });
            let reach = ((width - left - right).min(height - top - bottom) / 12.0).max(10.0);
            for i in 0..n {
                let (Some(v), Some(sz)) = (series[0].values[i], size.values[i]) else {
                    continue;
                };
                if !xat(i).is_finite() {
                    continue;
                }
                let frac = if smax > smin {
                    ((sz - smin) / (smax - smin)).sqrt()
                } else {
                    0.5
                };
                let (x, y) = px(&chart, xat(i), v);
                let r = 4.0 + (reach - 4.0) * frac;
                hits.push(Hit {
                    x: x - r,
                    y: y - r,
                    w: 2.0 * r,
                    h: 2.0 * r,
                    row: i,
                    series: 0,
                });
                let (RGBColor(red, green, blue), a) = mark(&series[0], i, 0);
                let fill = format!("#{red:02x}{green:02x}{blue:02x}");
                let edge = if a < 1.0 {
                    format!(" stroke-opacity=\"{a:.2}\"")
                } else {
                    String::new()
                };
                let _ = writeln!(
                    text,
                    "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{r:.1}\" fill=\"{fill}\" fill-opacity=\"{:.2}\" stroke=\"{fill}\"{edge}/>",
                    0.55 * a
                );
            }
            let _ = (&series[1].name, ());
        }
        Kind::Bar | Kind::Histogram => {
            let slot = if kind == Kind::Histogram { 1.0 } else { 0.8 } / series.len() as f64;
            let fill = if kind == Kind::Histogram { 0.5 } else { 0.44 };
            for (si, s) in series.iter().enumerate() {
                let origin = if kind == Kind::Histogram { 0.5 } else { 0.4 };
                let centre = |i: usize| i as f64 - origin + (si as f64 + 0.5) * slot;
                chart
                    .draw_series(s.values.iter().enumerate().filter_map(|(i, v)| {
                        let v = (*v)?;
                        let (c, a) = mark(s, i, si);
                        Some(Rectangle::new(
                            [(centre(i) - slot * fill, 0.0), (centre(i) + slot * fill, v)],
                            if kind == Kind::Histogram {
                                c.mix(0.8 * a).filled()
                            } else {
                                c.mix(a).filled()
                            },
                        ))
                    }))
                    .map_err(|x| e(&x))?;
                if kind == Kind::Bar {
                    error_bars(&mut chart, s, centre, BLACK.mix(0.7))?;
                }
            }
        }
        Kind::Stacked => {
            for i in 0..n {
                let (mut up, mut down) = (0.0, 0.0);
                for (si, s) in series.iter().enumerate() {
                    let v = s.values.get(i).copied().flatten().unwrap_or(0.0);
                    let (from, to) = if v >= 0.0 {
                        up += v;
                        (up - v, up)
                    } else {
                        down += v;
                        (down - v, down)
                    };
                    chart
                        .draw_series(std::iter::once(Rectangle::new(
                            [(i as f64 - 0.4, from), (i as f64 + 0.4, to)],
                            color(si).filled(),
                        )))
                        .map_err(|x| e(&x))?;
                }
            }
        }
        Kind::Waterfall => {
            let last = prep.bars.len() - 1;
            for (i, (from, to)) in prep.bars.iter().enumerate() {
                let c = if i == last {
                    color(0)
                } else if to >= from {
                    color(2)
                } else {
                    color(3)
                };
                chart
                    .draw_series(std::iter::once(Rectangle::new(
                        [(i as f64 - 0.35, *from), (i as f64 + 0.35, *to)],
                        c.filled(),
                    )))
                    .map_err(|x| e(&x))?;
                if i < last {
                    chart
                        .draw_series(std::iter::once(PathElement::new(
                            vec![(i as f64 + 0.35, *to), (i as f64 + 0.65, *to)],
                            BLACK.mix(0.5).stroke_width(1),
                        )))
                        .map_err(|x| e(&x))?;
                }
            }
        }
        Kind::Box => {
            for (i, b) in prep.boxes.iter().enumerate() {
                let c = color(i);
                let x = i as f64;
                let ink = BLACK.mix(0.8).stroke_width(1);
                let lines = [
                    vec![(x, b.lo), (x, b.q1)],
                    vec![(x, b.q3), (x, b.hi)],
                    vec![(x - 0.12, b.lo), (x + 0.12, b.lo)],
                    vec![(x - 0.12, b.hi), (x + 0.12, b.hi)],
                ];
                for l in lines {
                    chart
                        .draw_series(std::iter::once(PathElement::new(l, ink)))
                        .map_err(|x| e(&x))?;
                }
                chart
                    .draw_series(std::iter::once(Rectangle::new(
                        [(x - 0.25, b.q1), (x + 0.25, b.q3)],
                        c.mix(0.6).filled(),
                    )))
                    .map_err(|x| e(&x))?;
                chart
                    .draw_series(std::iter::once(Rectangle::new(
                        [(x - 0.25, b.q1), (x + 0.25, b.q3)],
                        c.stroke_width(1),
                    )))
                    .map_err(|x| e(&x))?;
                chart
                    .draw_series(std::iter::once(PathElement::new(
                        vec![(x - 0.25, b.med), (x + 0.25, b.med)],
                        BLACK.stroke_width(2),
                    )))
                    .map_err(|x| e(&x))?;
                chart
                    .draw_series(
                        b.outliers
                            .iter()
                            .map(|v| Circle::new((x, *v), 3, c.stroke_width(1))),
                    )
                    .map_err(|x| e(&x))?;
            }
        }
        Kind::Candle => {
            let (up, down) = (color(2), color(3));
            // A body a third of its slot wide, and the value's tick across it.
            let unit = (width - left - right) / (x1 - x0);
            let body = (unit / 3.0).clamp(6.0, 40.0).round();
            let half = body / 2.0 / unit;
            for i in 0..n {
                let get = |s: usize| series[s].values.get(i).copied().flatten();
                let (open, high, low, close, gain, loss, centre) = if ohlc {
                    let (Some(o), Some(hh), Some(l), Some(c)) = (get(0), get(1), get(2), get(3))
                    else {
                        continue;
                    };
                    (o, hh, l, c, up.filled(), down.filled(), None)
                } else {
                    let Some(v) = get(0) else { continue };
                    let sigma = series[0].sigma.get(i).copied().unwrap_or(0.0);
                    let c = color(0).filled();
                    (
                        v - spec.k * sigma,
                        v + 2.0 * spec.k * sigma,
                        v - 2.0 * spec.k * sigma,
                        v + spec.k * sigma,
                        c,
                        c,
                        Some(v),
                    )
                };
                chart
                    .draw_series(std::iter::once(CandleStick::new(
                        i as f64,
                        open,
                        high,
                        low,
                        close,
                        gain,
                        loss,
                        body as u32,
                    )))
                    .map_err(|x| e(&x))?;
                if let Some(v) = centre {
                    // The value itself, across the body.
                    chart
                        .draw_series(std::iter::once(PathElement::new(
                            vec![(i as f64 - half, v), (i as f64 + half, v)],
                            WHITE.mix(0.9).stroke_width(2),
                        )))
                        .map_err(|x| e(&x))?;
                }
            }
        }
        Kind::Pie | Kind::Donut | Kind::Heatmap | Kind::Hbar | Kind::Hstacked | Kind::Contour => {
            unreachable!("not drawn on axes")
        }
    }

    // Where the marks are, for a click on one.
    let cell = |chart: &Chart, xa: f64, ya: f64, xb: f64, yb: f64, row: usize, series: usize| {
        let (p, q) = (px(chart, xa, ya), px(chart, xb, yb));
        Hit {
            x: p.0.min(q.0),
            y: p.1.min(q.1),
            w: (p.0 - q.0).abs().max(1.0),
            h: (p.1 - q.1).abs().max(1.0),
            row,
            series,
        }
    };
    let dot = |chart: &Chart, x: f64, y: f64, row: usize, series: usize| {
        let (a, b) = px(chart, x, y);
        Hit {
            x: a - 8.0,
            y: b - 8.0,
            w: 16.0,
            h: 16.0,
            row,
            series,
        }
    };
    match kind {
        Kind::Line | Kind::Step | Kind::Area | Kind::Scatter => {
            for (si, s) in series.iter().enumerate() {
                let mut last: Option<(usize, f64, f64)> = None;
                for (i, v) in s.values.iter().enumerate() {
                    let (Some(v), true) = (v, xat(i).is_finite()) else {
                        last = None;
                        continue;
                    };
                    let (a, b) = px(&chart, xat(i), *v);
                    // The line between two points is a mark too, as the row
                    // of the nearer one: a point every few pixels along it.
                    if let (Some((j, ax, ay)), false) = (last, kind == Kind::Scatter) {
                        let len = ((a - ax).powi(2) + (b - ay).powi(2)).sqrt();
                        let steps = (len / 8.0).ceil() as usize;
                        for k in 1..steps {
                            let t = k as f64 / steps as f64;
                            let row = if t < 0.5 { j } else { i };
                            let (x, y) = (ax + (a - ax) * t, ay + (b - ay) * t);
                            hits.push(Hit {
                                x: x - 6.0,
                                y: y - 6.0,
                                w: 12.0,
                                h: 12.0,
                                row,
                                series: si,
                            });
                        }
                    }
                    hits.push(dot(&chart, xat(i), *v, i, si));
                    last = Some((i, a, b));
                }
            }
        }
        Kind::Bar => {
            let slot = 0.8 / series.len() as f64;
            for (si, s) in series.iter().enumerate() {
                for (i, v) in s.values.iter().enumerate() {
                    if let Some(v) = v {
                        let c = i as f64 - 0.4 + (si as f64 + 0.5) * slot;
                        hits.push(cell(
                            &chart,
                            c - slot * 0.44,
                            0.0,
                            c + slot * 0.44,
                            *v,
                            i,
                            si,
                        ));
                    }
                }
            }
        }
        Kind::Stacked => {
            for i in 0..n {
                let (mut up, mut down) = (0.0, 0.0);
                for (si, s) in series.iter().enumerate() {
                    let v = s.values.get(i).copied().flatten().unwrap_or(0.0);
                    let (from, to) = if v >= 0.0 {
                        up += v;
                        (up - v, up)
                    } else {
                        down += v;
                        (down - v, down)
                    };
                    if s.values.get(i).copied().flatten().is_some() {
                        hits.push(cell(
                            &chart,
                            i as f64 - 0.4,
                            from,
                            i as f64 + 0.4,
                            to,
                            i,
                            si,
                        ));
                    }
                }
            }
        }
        Kind::Candle => {
            for i in 0..n {
                let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for s in series {
                    if let Some(v) = s.values.get(i).copied().flatten() {
                        let reach = if ohlc {
                            0.0
                        } else {
                            2.0 * spec.k * s.sigma.get(i).copied().unwrap_or(0.0)
                        };
                        lo = lo.min(v - reach);
                        hi = hi.max(v + reach);
                    }
                }
                if lo.is_finite() {
                    hits.push(cell(&chart, i as f64 - 0.3, lo, i as f64 + 0.3, hi, i, 0));
                }
            }
        }
        Kind::Waterfall => {
            for (i, (from, to)) in prep.bars.iter().enumerate().take(prep.bars.len() - 1) {
                hits.push(cell(
                    &chart,
                    i as f64 - 0.35,
                    *from,
                    i as f64 + 0.35,
                    *to,
                    i,
                    0,
                ));
            }
        }
        _ => {}
    }

    // Each value, at its mark and beyond its error bar: its `x`, its `y` or
    // both.
    let value_text = |v: f64| short(if prep.logy { 10f64.powf(v) } else { v });
    // As the column's format shows them: the labels are the cells' text.
    let x_text = |i: usize| escape(table.labels.get(i).map_or("", String::as_str));
    let y_text = |s: Option<&Series>, i: usize, v: f64| match s.and_then(|s| s.shown.get(i)) {
        Some(shown) if !shown.is_empty() => escape(shown),
        _ => value_text(s.map_or(v, |s| from_left(s, v))),
    };
    let mark_text = |s: Option<&Series>, i: usize, v: f64| match (spec.labels.x, spec.labels.y) {
        (true, true) => format!("{}, {}", x_text(i), y_text(s, i, v)),
        (true, false) => x_text(i),
        _ => y_text(s, i, v),
    };
    let mut put = |x: f64, y: f64, label: String| {
        let _ = writeln!(
            text,
            "<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" font-size=\"10\" opacity=\"0.85\">{label}</text>"
        );
    };
    if spec.labels.x || spec.labels.y {
        // Past the error bar, where the value has one.
        let bars = matches!(kind, Kind::Line | Kind::Bar | Kind::Scatter);
        match kind {
            Kind::Line | Kind::Step | Kind::Area | Kind::Scatter | Kind::Bubble => {
                for s in ys {
                    for (i, v) in s.values.iter().enumerate() {
                        if let (Some(v), true) = (v, xat(i).is_finite()) {
                            let sigma = if bars {
                                s.sigma.get(i).copied().unwrap_or(0.0)
                            } else {
                                0.0
                            };
                            let (x, y) = px(&chart, xat(i), v + sigma);
                            put(x, y - 8.0, mark_text(Some(s), i, *v));
                        }
                    }
                }
            }
            Kind::Bar | Kind::Histogram => {
                let (slot, origin) = if kind == Kind::Histogram {
                    (1.0 / series.len() as f64, 0.5)
                } else {
                    (0.8 / series.len() as f64, 0.4)
                };
                for (si, s) in series.iter().enumerate() {
                    for (i, v) in s.values.iter().enumerate() {
                        if let Some(v) = v {
                            let c = i as f64 - origin + (si as f64 + 0.5) * slot;
                            let sigma = if bars {
                                s.sigma.get(i).copied().unwrap_or(0.0)
                            } else {
                                0.0
                            };
                            let (x, y) = if *v >= 0.0 {
                                px(&chart, c, v + sigma)
                            } else {
                                px(&chart, c, v - sigma)
                            };
                            put(
                                x,
                                if *v >= 0.0 { y - 4.0 } else { y + 12.0 },
                                mark_text(Some(s), i, *v),
                            );
                        }
                    }
                }
            }
            // Above the wick: the value, or the close of open, high, low, close.
            Kind::Candle => {
                let (shown, high) = if ohlc { (3, 1) } else { (0, 0) };
                for i in 0..n {
                    let (Some(v), Some(top)) = (
                        series[shown].values.get(i).copied().flatten(),
                        series[high].values.get(i).copied().flatten(),
                    ) else {
                        continue;
                    };
                    let reach = if ohlc {
                        0.0
                    } else {
                        2.0 * spec.k * series[0].sigma.get(i).copied().unwrap_or(0.0)
                    };
                    let (x, y) = px(&chart, i as f64, top + reach);
                    put(x, y - 4.0, mark_text(Some(&series[shown]), i, v));
                }
            }
            Kind::Waterfall => {
                let last = prep.bars.len() - 1;
                for (i, (from, to)) in prep.bars.iter().enumerate() {
                    let (x, y) = px(&chart, i as f64, from.max(*to));
                    put(
                        x,
                        y - 4.0,
                        mark_text(None, i, if i == last { *to } else { to - from }),
                    );
                }
            }
            _ => {}
        }
    }
    // A curve fitted through each series, in the axes as drawn. It is cut to the plot
    // by its geometry: a clip path would be drawn as a shape by some renderers.
    let (pt, pb) = (top, height - bottom);
    // A polyline of a line plot is its line, drawn with it; a step or an area has its own.
    let polyline_here = matches!(kind, Kind::Scatter | Kind::Bubble);
    if spec.fit != Fit::None
        && (spec.fit != Fit::Polyline || polyline_here)
        && matches!(
            kind,
            Kind::Line | Kind::Step | Kind::Area | Kind::Scatter | Kind::Bubble
        )
    {
        let sign = |b: f64| if b < 0.0 { "−" } else { "+" };
        for (si, s) in ys.iter().enumerate() {
            let mut pts: Vec<(f64, f64)> = s
                .values
                .iter()
                .enumerate()
                .filter_map(|(i, v)| Some((xat(i), (*v)?)))
                .filter(|(x, _)| x.is_finite())
                .collect();
            if pts.len() < 2 {
                continue;
            }
            // A polyline or a curve through the points goes from row to row, as a
            // line plot does, and a gap breaks it: a spiral stays a spiral.
            let mut runs: Vec<Vec<(f64, f64)>> = vec![Vec::new()];
            for (i, v) in s.values.iter().enumerate() {
                match v {
                    Some(v) if xat(i).is_finite() => {
                        runs.last_mut().unwrap().push(px(&chart, xat(i), *v))
                    }
                    _ => runs.push(Vec::new()),
                }
            }
            runs.retain(|r| r.len() > 1);
            pts.sort_by(|a, b| a.0.total_cmp(&b.0));
            // A line or a parabola goes on across the whole of the axis, to the origin
            // where that is in view; a curve through the points stops at them.
            // So does an area's, as its shading does.
            let (xa, xb) = if matches!(spec.fit, Fit::Bezier | Fit::Polyline) || kind == Kind::Area
            {
                (pts[0].0, pts[pts.len() - 1].0)
            } else {
                (x0, x1)
            };
            let (mut path, mut equation) = (String::new(), String::new());
            // The outline of what an area shades under its curve.
            let mut fill = String::new();
            // Shade from the curve through `top`, in pixels, to the baseline.
            let shade = |fill: &mut String, top: &str, from: f64, to: f64| {
                let floor = px(&chart, pts[0].0, base).1.clamp(pt, pb);
                let _ = write!(fill, "{top}L{to:.1} {floor:.1}L{from:.1} {floor:.1}Z");
            };
            // A line or a curve of x, sampled and held within the plot.
            let under = |fill: &mut String, at: &dyn Fn(f64) -> f64| {
                let mut top = String::new();
                for j in 0..=120 {
                    let x = xa + (xb - xa) * j as f64 / 120.0;
                    let (u, v) = px(&chart, x, at(x));
                    let mark = if j == 0 { "M" } else { "L" };
                    let _ = write!(top, "{mark}{u:.1} {:.1}", v.clamp(pt, pb));
                }
                shade(fill, &top, px(&chart, xa, base).0, px(&chart, xb, base).0);
            };
            match spec.fit {
                Fit::Polyline => {
                    for run in &runs {
                        for (j, (u, v)) in run.iter().enumerate() {
                            let _ = write!(path, "{}{u:.1} {v:.1}", if j == 0 { "M" } else { "L" });
                        }
                    }
                }
                Fit::Bezier => {
                    // Catmull-Rom through the points, as cubic Béziers.
                    for p in &runs {
                        let start = path.len();
                        let _ = write!(path, "M{:.1} {:.1}", p[0].0, p[0].1);
                        for j in 0..p.len() - 1 {
                            let (p0, p1, p2) = (p[j.saturating_sub(1)], p[j], p[j + 1]);
                            let p3 = p[(j + 2).min(p.len() - 1)];
                            let _ = write!(
                                path,
                                "C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                                p1.0 + (p2.0 - p0.0) / 6.0,
                                p1.1 + (p2.1 - p0.1) / 6.0,
                                p2.0 - (p3.0 - p1.0) / 6.0,
                                p2.1 - (p3.1 - p1.1) / 6.0,
                                p2.0,
                                p2.1
                            );
                        }
                        if kind == Kind::Area {
                            shade(&mut fill, &path[start..], p[0].0, p[p.len() - 1].0);
                        }
                    }
                }
                Fit::Quadratic if pts.len() >= 3 => {
                    // Least squares by the normal equations, about the mean x so
                    // that they stay well conditioned.
                    let mx = pts.iter().map(|p| p.0).sum::<f64>() / pts.len() as f64;
                    let sum = |f: &dyn Fn(f64, f64) -> f64| {
                        pts.iter().map(|(x, y)| f(x - mx, *y)).sum::<f64>()
                    };
                    let (s0, s1, s2, s3, s4) = (
                        pts.len() as f64,
                        sum(&|x, _| x),
                        sum(&|x, _| x * x),
                        sum(&|x, _| x * x * x),
                        sum(&|x, _| x * x * x * x),
                    );
                    let (t0, t1, t2) = (sum(&|_, y| y), sum(&|x, y| x * y), sum(&|x, y| x * x * y));
                    let det = |m: [[f64; 3]; 3]| {
                        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
                            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
                    };
                    let m = [[s4, s3, s2], [s3, s2, s1], [s2, s1, s0]];
                    let d = det(m);
                    if d.abs() <= 1e-12 * m[0][0].abs().max(1e-300) * m[1][1].abs().max(1e-300) * s0
                    {
                        continue;
                    }
                    let col = |c: usize, v: [f64; 3]| {
                        let mut r = m;
                        for k in 0..3 {
                            r[k][c] = v[k];
                        }
                        det(r) / d
                    };
                    let (a, b, c) = (
                        col(0, [t2, t1, t0]),
                        col(1, [t2, t1, t0]),
                        col(2, [t2, t1, t0]),
                    );
                    let at = |x: f64| a * (x - mx).powi(2) + b * (x - mx) + c;
                    if kind == Kind::Area {
                        under(&mut fill, &at);
                    }
                    // A point off the plot ends the stroke, and the next one starts another.
                    let mut pen = false;
                    for j in 0..=120 {
                        let x = xa + (xb - xa) * j as f64 / 120.0;
                        let (u, v) = px(&chart, x, at(x));
                        if v < pt || v > pb {
                            pen = false;
                            continue;
                        }
                        let _ = write!(path, "{}{u:.1} {v:.1}", if pen { "L" } else { "M" });
                        pen = true;
                    }
                    // Back to the plain powers of x for the equation, on the
                    // series' own axis.
                    let (qa, qb, qc) = (a, b - 2.0 * a * mx, c - b * mx + a * mx * mx);
                    let off = from_left(s, 0.0);
                    let k = from_left(s, 1.0) - off;
                    let (qa, qb, qc) = (qa * k, qb * k, qc * k + off);
                    equation = if prep.logx || prep.logy {
                        "quadratic, on the log axes".to_string()
                    } else {
                        format!(
                            "y = {}x² {} {}x {} {}",
                            short(qa),
                            sign(qb),
                            short(qb.abs()),
                            sign(qc),
                            short(qc.abs())
                        )
                    };
                }
                _ => {
                    let m = pts.len() as f64;
                    let (sx, sy) = pts.iter().fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
                    let sxx: f64 = pts.iter().map(|(x, _)| x * x).sum();
                    let sxy: f64 = pts.iter().map(|(x, y)| x * y).sum();
                    let den = m * sxx - sx * sx;
                    if den.abs() <= 1e-12 * (m * sxx).abs().max(1e-300) {
                        continue;
                    }
                    let a = (m * sxy - sx * sy) / den;
                    let b = (sy - a * sx) / m;
                    if kind == Kind::Area {
                        under(&mut fill, &|x| a * x + b);
                    }
                    // The part of the line that is within the heights of the plot.
                    let (mut xa, mut xb) = (xa, xb);
                    if a != 0.0 {
                        let (u, v) = ((ylo - b) / a, (yhi - b) / a);
                        xa = xa.max(u.min(v));
                        xb = xb.min(u.max(v));
                    } else if b < ylo || b > yhi {
                        continue;
                    }
                    if xa > xb {
                        continue;
                    }
                    let (p, q) = (px(&chart, xa, a * xa + b), px(&chart, xb, a * xb + b));
                    let _ = write!(path, "M{:.1} {:.1}L{:.1} {:.1}", p.0, p.1, q.0, q.1);
                    // The equation on the series' own axis.
                    let off = from_left(s, 0.0);
                    let (a, b) = (a * (from_left(s, 1.0) - off), from_left(s, b));
                    equation = match (prep.logx, prep.logy) {
                        (false, false) => {
                            format!("y = {}x {} {}", short(a), sign(b), short(b.abs()))
                        }
                        (false, true) => {
                            format!("y = {} × {}^x", short(10f64.powf(b)), short(10f64.powf(a)))
                        }
                        (true, true) => format!("y = {} × x^{}", short(10f64.powf(b)), short(a)),
                        (true, false) => {
                            format!("y = {} log₁₀x {} {}", short(a), sign(b), short(b.abs()))
                        }
                    };
                }
            }
            if !fill.is_empty() {
                let _ = writeln!(
                    text,
                    "<path d=\"{fill}\" fill=\"{}\" fill-opacity=\"0.3\" stroke=\"none\"/>",
                    hex(si)
                );
            }
            if path.is_empty() {
                continue;
            }
            let _ = writeln!(
                text,
                "<path d=\"{path}\" fill=\"none\" stroke=\"{}\" {}/>",
                hex(si),
                // The line of a line or area plot, whole; on the others it is dashed over the points.
                if matches!(kind, Kind::Line | Kind::Area) || spec.fit == Fit::Polyline {
                    "stroke-width=\"2\""
                } else {
                    "stroke-width=\"1.5\" stroke-dasharray=\"6 4\""
                }
            );
            if !equation.is_empty() {
                // At the top of the series' own axis, whichever way the fit
                // slopes, so that it stays put as the data changes.
                let on_left = !(right_axis.is_some() && s.right);
                if right_axis.is_some() && s.right {
                    equation = equation.replacen("y = ", "y′ = ", 1);
                }
                // Each below the one before on its side.
                let row = if right_axis.is_some() {
                    ys[..si].iter().filter(|o| o.right == s.right).count()
                } else {
                    si
                };
                let _ = writeln!(
                    text,
                    "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"{}\" font-size=\"11\" fill=\"{}\">{}</text>",
                    if on_left {
                        left + 8.0
                    } else {
                        width - right - 6.0
                    },
                    top + 14.0 + 14.0 * row as f64,
                    if on_left { "start" } else { "end" },
                    hex(si),
                    escape(&equation)
                );
            }
        }
    }

    if legend_on {
        let names: Vec<(String, String)> = series
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let name = match (&s.unit, spec.units.y) {
                    (Some(u), true) => format!("{} ({u})", s.name),
                    _ => s.name.clone(),
                };
                let name = if right_axis.is_some() && s.right {
                    format!("{name} (y′)")
                } else {
                    name
                };
                (name, hex(i))
            })
            .collect();
        legend(&names, width, text);
    }
    let note = if kind == Kind::Candle {
        Some(if ohlc {
            "open, high, low, close".to_string()
        } else {
            format!("body ±{}σ, wick ±{}σ", spec.k, 2.0 * spec.k)
        })
    } else if kind == Kind::Bubble {
        Some(format!("size: {}", series[1].name))
    } else {
        prep.note.clone()
    };
    if let (Some(note), false) = (note, multi) {
        let _ = writeln!(
            text,
            "<text class=\"note\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" opacity=\"0.6\" font-size=\"11\">{}</text>\n<desc>{}</desc>",
            width - right,
            14.0,
            escape(&note),
            escape(&note)
        );
    }
    Ok(())
}

/// An error bar for each value of a series that has an uncertainty.
fn error_bars(
    chart: &mut Chart,
    s: &Series,
    x_of: impl Fn(usize) -> f64,
    ink: RGBAColor,
) -> Result<(), String> {
    for (i, v) in s.values.iter().enumerate() {
        let (Some(v), Some(sigma)) = (v, s.sigma.get(i)) else {
            continue;
        };
        if *sigma <= 0.0 || !x_of(i).is_finite() {
            continue;
        }
        chart
            .draw_series(std::iter::once(ErrorBar::new_vertical(
                x_of(i),
                v - sigma,
                *v,
                v + sigma,
                ink.stroke_width(1),
                6,
            )))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A number in a cell of a heatmap: three significant figures.
fn short(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    if v.abs() >= 1e5 || v.abs() < 1e-3 {
        return format!("{v:.1e}");
    }
    let places = (1 - v.abs().log10().floor() as i32).clamp(0, 6) as usize;
    format!("{v:.places$}")
}

/// A cell for each value, a row for each row of the sheet and a column for
/// each column of values, as dark as the value is large.
fn heatmap(
    spec: &Spec,
    table: &Table,
    text: &mut String,
    hits: &mut Vec<Hit>,
) -> Result<(), String> {
    let all: Vec<f64> = table
        .series
        .iter()
        .flat_map(|s| s.values.iter().flatten().copied())
        .filter(|v| v.is_finite())
        .collect();
    if all.is_empty() {
        return Err("there are no numbers to plot".to_string());
    }
    let (lo, hi) = all
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(*v), b.max(*v))
        });
    let frac = |v: f64| if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
    let (w, h) = (spec.width as f64, spec.height as f64);
    let rows = table.labels.len();
    let cols = table.series.len();
    let label_w = table
        .labels
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(1) as f64
        * 6.5
        + 14.0;
    let top = if spec.title.is_some() { 52.0 } else { 30.0 };
    let (left, right, bottom) = (label_w, 64.0, 12.0);
    let (cw, ch) = (
        (w - left - right) / cols as f64,
        (h - top - bottom) / rows as f64,
    );
    if cw < 2.0 || ch < 2.0 {
        return Err("there is no room for so many cells: make the plot larger".to_string());
    }
    let every = ((26.0 / cw).ceil() as usize).max(1);
    for (j, s) in table.series.iter().enumerate().step_by(every) {
        let _ = writeln!(
            text,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" opacity=\"0.75\">{}</text>",
            left + (j as f64 + 0.5) * cw,
            top - 6.0,
            escape(&s.name)
        );
    }
    let numbers = cw >= 30.0 && ch >= 14.0;
    for (i, label) in table.labels.iter().enumerate() {
        let y = top + i as f64 * ch;
        if ch >= 12.0 {
            let _ = writeln!(
                text,
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" opacity=\"0.75\">{}</text>",
                left - 6.0,
                y + ch / 2.0 + 4.0,
                escape(label)
            );
        }
        for (j, s) in table.series.iter().enumerate() {
            let Some(v) = s.values.get(i).copied().flatten().filter(|v| v.is_finite()) else {
                continue;
            };
            let f = frac(v);
            let x = left + j as f64 * cw;
            hits.push(Hit {
                x,
                y,
                w: cw,
                h: ch,
                row: i,
                series: j,
            });
            let _ = writeln!(
                text,
                "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{cw:.1}\" height=\"{ch:.1}\" fill=\"{}\" fill-opacity=\"{:.2}\" stroke=\"#ffffff\" stroke-opacity=\"0.25\"/>",
                hex(0),
                0.08 + 0.92 * f
            );
            if numbers {
                let ink = if f > 0.55 { "#ffffff" } else { "#000000" };
                let _ = writeln!(
                    text,
                    "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"{ink}\">{}</text>",
                    x + cw / 2.0,
                    y + ch / 2.0 + 3.5,
                    short(v)
                );
            }
        }
    }
    // The scale: the lightest at the bottom, the darkest at the top.
    let (sx, steps) = (w - right + 18.0, 24);
    let (sy, sh) = (top, (h - top - bottom).min(160.0));
    for k in 0..steps {
        let f = 1.0 - (k as f64 + 0.5) / steps as f64;
        let _ = writeln!(
            text,
            "<rect x=\"{sx:.1}\" y=\"{:.1}\" width=\"12\" height=\"{:.2}\" fill=\"{}\" fill-opacity=\"{:.2}\"/>",
            sy + sh * k as f64 / steps as f64,
            sh / steps as f64 + 0.5,
            hex(0),
            0.08 + 0.92 * f
        );
    }
    let _ = writeln!(
        text,
        "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" opacity=\"0.75\">{}</text>\n<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" opacity=\"0.75\">{}</text>",
        sx + 16.0,
        sy + 8.0,
        short(hi),
        sx + 16.0,
        sy + sh,
        short(lo)
    );
    Ok(())
}

/// A bar from zero for each value, a group of them for each row, the first
/// row at the top and its label at the left. Stacked, a row's values make one
/// bar, each starting where the last ended, those below zero going left.
fn hbar(spec: &Spec, table: &Table, text: &mut String, hits: &mut Vec<Hit>) -> Result<(), String> {
    let stacked = spec.kind == Kind::Hstacked;
    // Series on an axis of their own along the top, beside those on the bottom.
    let dual =
        !stacked && table.series.iter().any(|s| s.right) && table.series.iter().any(|s| !s.right);
    // The values and their uncertainties reach from zero; stacked, their sums.
    let (mut lo, mut hi, mut any) = (0f64, 0f64, false);
    for i in 0..table.labels.len() {
        let (mut up, mut down) = (0.0, 0.0);
        for s in table.series.iter().filter(|s| !dual || !s.right) {
            let Some(v) = s.values.get(i).copied().flatten().filter(|v| v.is_finite()) else {
                continue;
            };
            any = true;
            if stacked {
                if v >= 0.0 {
                    up += v
                } else {
                    down += v
                }
                (lo, hi) = (lo.min(down), hi.max(up));
            } else {
                let sigma = s.sigma.get(i).copied().unwrap_or(0.0);
                (lo, hi) = (lo.min(v - sigma), hi.max(v + sigma));
            }
        }
    }
    if !any {
        return Err("there are no numbers to plot".to_string());
    }
    if hi <= lo {
        hi = 1.0;
    }
    // The top axis is the bottom one scaled, so that the bars all stand on zero.
    let m = if dual {
        let (mut a, mut b) = (0f64, 0f64);
        for s in table.series.iter().filter(|s| s.right) {
            for (i, v) in s.values.iter().enumerate() {
                let Some(v) = v.filter(|v| v.is_finite()) else {
                    continue;
                };
                let sigma = s.sigma.get(i).copied().unwrap_or(0.0);
                (a, b) = (a.min(v - sigma), b.max(v + sigma));
            }
        }
        let up = if hi > 0.0 { b / hi } else { 0.0 };
        let down = if lo < 0.0 { a / lo } else { 0.0 };
        let m = up.max(down);
        if m > 0.0 && m.is_finite() { m } else { 1.0 }
    } else {
        1.0
    };
    let real = |s: &Series, v: f64| if dual && s.right { v * m } else { v };
    let mapped;
    let table = if dual {
        let mut t = table.clone();
        for s in t.series.iter_mut().filter(|s| s.right) {
            s.values.iter_mut().for_each(|v| *v = v.map(|v| v / m));
            s.sigma.iter_mut().for_each(|x| *x /= m);
        }
        mapped = t;
        &mapped
    } else {
        table
    };
    let (w, h) = (spec.width as f64, spec.height as f64);
    let rows = table.labels.len();
    let n = table.series.len();
    let keyed = spec.legend.unwrap_or(n > 1);
    let (bottom_series, top_series): (Vec<Series>, Vec<Series>) = table
        .series
        .iter()
        .cloned()
        .partition(|s| !dual || !s.right);
    let unit = if spec.units.y {
        common_unit(&bottom_series)
    } else {
        None
    };
    let top_unit = if spec.units.y && dual {
        common_unit(&top_series)
    } else {
        None
    };
    // A value written at the end of its bar.
    let written = |s: &Series, i: usize, v: f64| {
        s.shown
            .get(i)
            .filter(|t| !t.is_empty())
            .cloned()
            .unwrap_or_else(|| short(real(s, v)))
    };
    let mut room = 0f64;
    // Stacked, a value is written inside its part of the bar.
    if spec.labels.y && !stacked {
        for s in &table.series {
            for (i, v) in s.values.iter().enumerate() {
                if let Some(v) = v {
                    room = room.max(written(s, i, *v).chars().count() as f64 * 6.5 + 8.0);
                }
            }
        }
    }
    let longest = table
        .labels
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(1);
    let left = (longest as f64 * 6.5 + 14.0).min(w * 0.45) + if lo < 0.0 { room } else { 0.0 };
    let top = if keyed {
        52.0
    } else if spec.title.is_some() {
        32.0
    } else {
        8.0
    } + if dual { 18.0 } else { 0.0 }
        + if top_unit.is_some() { 14.0 } else { 0.0 };
    let bottom = if unit.is_some() { 38.0 } else { 24.0 };
    let (pw, ph) = (w - left - room - 20.0, h - top - bottom);
    let each = ph / rows as f64;
    let bar = each * 0.8 / if stacked { 1.0 } else { n as f64 };
    if pw < 20.0 || bar < 1.0 {
        return Err("there is no room for so many bars: make the plot larger".to_string());
    }
    let (ticks, step) = nice_ticks(lo, hi, ((pw / 70.0) as usize).max(2));
    let at = |v: f64| left + (v - lo) / (hi - lo) * pw;
    for t in ticks {
        let x = at(t);
        let _ = writeln!(
            text,
            "<line x1=\"{x:.1}\" y1=\"{top:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\" stroke=\"#000000\" stroke-opacity=\"0.15\"/>\n<text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" opacity=\"0.75\">{}</text>",
            top + ph,
            top + ph + 16.0,
            tick_text(t, step)
        );
        if spec.ticks.y {
            let _ = writeln!(
                text,
                "<line x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\" stroke=\"#000000\"/>",
                top + ph,
                top + ph + 4.0
            );
        }
    }
    if spec.ticks.y {
        let _ = writeln!(
            text,
            "<line x1=\"{left:.1}\" y1=\"{0:.1}\" x2=\"{1:.1}\" y2=\"{0:.1}\" stroke=\"#000000\"/>",
            top + ph,
            left + pw
        );
    }
    // The axis along the top, in the series' own color where it has one.
    if dual {
        let ink = match top_series.len() {
            1 => table
                .series
                .iter()
                .position(|s| s.right)
                .map_or("#000000".to_string(), hex),
            _ => "#000000".to_string(),
        };
        let (ticks, step) = nice_ticks(lo * m, hi * m, ((pw / 70.0) as usize).max(2));
        for t in ticks {
            let x = at(t / m);
            let _ = writeln!(
                text,
                "<text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{ink}\" opacity=\"0.75\">{}</text>",
                top - 6.0,
                tick_text(t, step)
            );
            if spec.ticks.y {
                let _ = writeln!(
                    text,
                    "<line x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{x:.1}\" y2=\"{top:.1}\" stroke=\"#000000\"/>",
                    top - 4.0
                );
            }
        }
        if spec.ticks.y {
            let _ = writeln!(
                text,
                "<line x1=\"{left:.1}\" y1=\"{top:.1}\" x2=\"{:.1}\" y2=\"{top:.1}\" stroke=\"#000000\"/>",
                left + pw
            );
        }
        if let Some(u) = &top_unit {
            let _ = writeln!(
                text,
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{ink}\" opacity=\"0.75\">{}</text>",
                left + pw / 2.0,
                top - 22.0,
                escape(u)
            );
        }
    }
    // Labels too close to read are thinned.
    let every = ((12.0 / each).ceil() as usize).max(1);
    let zero = at(0.0);
    for (i, label) in table.labels.iter().enumerate() {
        let y = top + i as f64 * each;
        if i % every == 0 {
            let _ = writeln!(
                text,
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\">{}</text>",
                left - if lo < 0.0 { room } else { 0.0 } - 6.0,
                y + each / 2.0 + 4.0,
                escape(label)
            );
        }
        let (mut up, mut down) = (0.0, 0.0);
        for (j, s) in table.series.iter().enumerate() {
            let Some(v) = s.values.get(i).copied().flatten().filter(|v| v.is_finite()) else {
                continue;
            };
            let by = y + each * 0.1 + if stacked { 0.0 } else { j as f64 * bar };
            let (from, to) = if !stacked {
                (0.0, v)
            } else if v >= 0.0 {
                up += v;
                (up - v, up)
            } else {
                down += v;
                (down - v, down)
            };
            let (x, bw) = (at(from).min(at(to)), (at(to) - at(from)).abs());
            hits.push(Hit {
                x,
                y: by,
                w: bw.max(2.0),
                h: bar,
                row: i,
                series: j,
            });
            let _ = writeln!(
                text,
                "<rect x=\"{x:.1}\" y=\"{by:.1}\" width=\"{bw:.1}\" height=\"{bar:.1}\" fill=\"{}\"/>",
                mark_fill(s, i, j)
            );
            if stacked {
                let value = written(s, i, v);
                if spec.labels.y && bar >= 12.0 && bw >= value.chars().count() as f64 * 6.5 + 6.0 {
                    let _ = writeln!(
                        text,
                        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" fill=\"#ffffff\">{}</text>",
                        x + bw / 2.0,
                        by + bar / 2.0 + 4.0,
                        escape(&value)
                    );
                }
                continue;
            }
            let sigma = s.sigma.get(i).copied().unwrap_or(0.0);
            let mid = by + bar / 2.0;
            if sigma > 0.0 {
                let (a, b, cap) = (at(v - sigma), at(v + sigma), (bar / 4.0).min(4.0));
                let _ = writeln!(
                    text,
                    "<path d=\"M{a:.1},{mid:.1} H{b:.1} M{a:.1},{0:.1} V{1:.1} M{b:.1},{0:.1} V{1:.1}\" stroke=\"#000000\" fill=\"none\"/>",
                    mid - cap,
                    mid + cap
                );
            }
            if spec.labels.y && bar >= 8.0 {
                let (end, anchor) = if v < 0.0 {
                    (at(v - sigma) - 4.0, "end")
                } else {
                    (at(v + sigma) + 4.0, "start")
                };
                let _ = writeln!(
                    text,
                    "<text x=\"{end:.1}\" y=\"{:.1}\" text-anchor=\"{anchor}\" font-size=\"{}\">{}</text>",
                    mid + 3.5,
                    if bar >= 12.0 { 11 } else { 9 },
                    escape(&written(s, i, v))
                );
            }
        }
    }
    let _ = writeln!(
        text,
        "<line x1=\"{zero:.1}\" y1=\"{top:.1}\" x2=\"{zero:.1}\" y2=\"{:.1}\" stroke=\"#000000\" stroke-opacity=\"0.5\"/>",
        top + ph
    );
    if let Some(unit) = &unit {
        let _ = writeln!(
            text,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" opacity=\"0.75\">{}</text>",
            left + pw / 2.0,
            h - 6.0,
            escape(unit)
        );
    }
    if keyed {
        let names: Vec<(String, String)> = table
            .series
            .iter()
            .enumerate()
            .map(|(j, s)| {
                let name = match &s.unit {
                    Some(u) if spec.units.y => format!("{} [{u}]", s.name),
                    _ => s.name.clone(),
                };
                let name = if dual && s.right {
                    format!("{name} (x′)")
                } else {
                    name
                };
                (name, hex(j))
            })
            .collect();
        legend(&names, w, text);
    }
    Ok(())
}

fn pie(spec: &Spec, table: &Table, hole: f64, text: &mut String) -> Result<(), String> {
    let s = &table.series[0];
    // The row of each slice, for its color.
    let (rows, items): (Vec<usize>, Vec<(&str, f64)>) = table
        .labels
        .iter()
        .zip(&s.values)
        .enumerate()
        .filter_map(|(r, (l, v))| Some((r, (l.as_str(), (*v)?))))
        .unzip();
    if let Some((l, v)) = items.iter().find(|(_, v)| *v < 0.0) {
        return Err(format!(
            "a {} cannot show a negative value: `{l}` is {v}",
            if hole > 0.0 { "donut" } else { "pie" }
        ));
    }
    let total: f64 = items.iter().map(|(_, v)| v).sum();
    if total <= 0.0 {
        return Err("a pie needs values that add to more than zero".to_string());
    }
    let (w, h) = (spec.width as f64, spec.height as f64);
    let top = if spec.title.is_some() { 32.0 } else { 8.0 };
    // The pie on the left, the key on the right.
    let key_w = items
        .iter()
        .map(|(l, _)| l.chars().count() as f64 * 6.5 + 64.0)
        .fold(0.0, f64::max);
    let r = ((w - key_w - 40.0).min(h - top - 16.0) / 2.0).max(20.0);
    let (cx, cy) = (16.0 + r, top + (h - top) / 2.0);
    let mut angle = -std::f64::consts::FRAC_PI_2;
    for (i, (_, v)) in items.iter().enumerate() {
        let sweep = v / total * std::f64::consts::TAU;
        let (x0, y0) = (cx + r * angle.cos(), cy + r * angle.sin());
        let end = angle + sweep;
        let (x1, y1) = (cx + r * end.cos(), cy + r * end.sin());
        let ri = r * hole;
        if sweep >= std::f64::consts::TAU - 1e-9 {
            if hole > 0.0 {
                let _ = writeln!(
                    text,
                    "<path fill-rule=\"evenodd\" d=\"M{:.1},{cy:.1} a{r:.1},{r:.1} 0 1,0 {:.1},0 a{r:.1},{r:.1} 0 1,0 -{:.1},0 Z M{:.1},{cy:.1} a{ri:.1},{ri:.1} 0 1,0 {:.1},0 a{ri:.1},{ri:.1} 0 1,0 -{:.1},0 Z\" fill=\"{}\"/>",
                    cx - r,
                    2.0 * r,
                    2.0 * r,
                    cx - ri,
                    2.0 * ri,
                    2.0 * ri,
                    mark_fill(s, rows[i], i)
                );
            } else {
                let _ = writeln!(
                    text,
                    "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{}\"/>",
                    mark_fill(s, rows[i], i)
                );
            }
        } else if sweep > 0.0 && hole > 0.0 {
            let large = u8::from(sweep > std::f64::consts::PI);
            let (ix0, iy0) = (cx + ri * angle.cos(), cy + ri * angle.sin());
            let (ix1, iy1) = (cx + ri * end.cos(), cy + ri * end.sin());
            let _ = writeln!(
                text,
                "<path d=\"M{x0:.1},{y0:.1} A{r:.1},{r:.1} 0 {large} 1 {x1:.1},{y1:.1} L{ix1:.1},{iy1:.1} A{ri:.1},{ri:.1} 0 {large} 0 {ix0:.1},{iy0:.1} Z\" fill=\"{}\" stroke=\"#ffffff\" stroke-opacity=\"0.6\"/>",
                mark_fill(s, rows[i], i)
            );
        } else if sweep > 0.0 {
            let large = u8::from(sweep > std::f64::consts::PI);
            let _ = writeln!(
                text,
                "<path d=\"M{cx:.1},{cy:.1} L{x0:.1},{y0:.1} A{r:.1},{r:.1} 0 {large} 1 {x1:.1},{y1:.1} Z\" fill=\"{}\" stroke=\"#ffffff\" stroke-opacity=\"0.6\"/>",
                mark_fill(s, rows[i], i)
            );
        }
        angle = end;
    }
    let x = 16.0 + 2.0 * r + 24.0;
    let mut y = (cy - items.len() as f64 * 9.0).max(top);
    for (i, (l, v)) in items.iter().enumerate() {
        let _ = writeln!(
            text,
            "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"12\" height=\"12\" rx=\"2\" fill=\"{}\"/>\n<text x=\"{:.1}\" y=\"{:.1}\">{} <tspan opacity=\"0.65\">{:.1}%</tspan></text>",
            mark_fill(s, rows[i], i),
            x + 18.0,
            y + 10.0,
            escape(l),
            v / total * 100.0
        );
        y += 18.0;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table {
            labels: ["Jan", "Feb", "Mar"].map(String::from).to_vec(),
            series: vec![
                Series {
                    name: "Revenue".into(),
                    values: vec![Some(100.0), Some(120.0), Some(150.0)],
                    sigma: vec![0.0; 3],
                    unit: None,
                    shown: Vec::new(),
                    right: false,
                    whole: false,
                    ..Series::default()
                },
                Series {
                    name: "Cost".into(),
                    values: vec![Some(60.0), None, Some(90.0)],
                    sigma: vec![0.0; 3],
                    unit: None,
                    shown: Vec::new(),
                    right: false,
                    whole: false,
                    ..Series::default()
                },
            ],
            xs: None,
            x_unit: None,
            x_whole: false,
            ys: None,
        }
    }

    fn svg(kind: Kind, t: &Table) -> String {
        let mut spec = Spec::new(kind);
        spec.title = Some("A & B".into());
        render(&spec, t).unwrap()
    }

    #[test]
    fn line_is_a_polyline_for_each_run_with_a_legend() {
        let mut spec = Spec::new(Kind::Line);
        spec.title = Some("A & B".into());
        assert!(
            !render(&spec, &table())
                .unwrap()
                .contains("stroke-width=\"2\"")
        );
        spec.fit = Fit::Polyline;
        let s = render(&spec, &table()).unwrap();
        assert!(s.starts_with("<svg"), "{s}");
        assert!(s.ends_with("</svg>"));
        assert!(s.contains("A &amp; B"));
        assert!(s.contains(">Revenue<") && s.contains(">Cost<"));
        assert!(s.contains("currentColor") && !s.contains("#000000"));
        assert!(!s.contains("\n\n"));
        // Revenue is one run; Cost is two single points, which are no line.
        assert_eq!(s.matches("stroke-width=\"2\"").count(), 1, "{s}");
        assert_eq!(s.matches("<circle").count(), 5);
    }

    #[test]
    fn a_series_on_the_right_has_an_axis_of_its_own() {
        let mut t = table();
        t.series[1].values = vec![Some(6000.0), Some(7000.0), Some(9000.0)];
        let one = svg(Kind::Line, &t);
        t.series[1].right = true;
        let two = svg(Kind::Line, &t);
        // Its own labels on the right, in its color, and an arrow in the legend.
        assert!(!one.contains("opacity=\"0.75\">9000<"), "{one}");
        assert!(
            two.contains(&format!("fill=\"{}\" opacity=\"0.75\">9000<", hex(1))),
            "{two}"
        );
        assert!(two.contains(">Cost (y′)<"), "{two}");
        // Its last point is at the top of the plot, as Revenue's is.
        let tops = |s: &str| {
            s.match_indices("<circle")
                .map(|(at, _)| {
                    let cy = &s[at..][s[at..].find("cy=\"").unwrap() + 4..];
                    cy[..cy.find('"').unwrap()].parse::<f64>().unwrap()
                })
                .collect::<Vec<f64>>()
        };
        let c = tops(&two);
        assert!((c[2] - c[5]).abs() < 1.0, "{c:?}");
        // Bars stand on zero on both; stacked ones have one axis.
        assert!(svg(Kind::Bar, &t).contains(">Cost (y′)<"));
        assert!(!svg(Kind::Stacked, &t).contains("(y′)"));
        let across = svg(Kind::Hbar, &t);
        assert!(
            across.contains(">Cost (x′)<") && across.contains(">8000<"),
            "{across}"
        );
    }

    #[test]
    fn whole_numbers_have_no_ticks_between_them() {
        let mut t = table();
        t.series = vec![Series {
            name: "Count".into(),
            values: vec![Some(1.0), Some(2.0), Some(3.0)],
            sigma: vec![0.0; 3],
            ..Series::default()
        }];
        assert!(svg(Kind::Line, &t).contains(">1.5<"));
        t.series[0].whole = true;
        let s = svg(Kind::Line, &t);
        assert!(!s.contains(">1.5<") && s.contains(">2<"), "{s}");
    }

    #[test]
    fn bar_is_a_rect_for_each_value() {
        let s = svg(Kind::Bar, &table());
        // Five values, and two legend swatches.
        assert_eq!(s.matches("<rect").count(), 5 + 2, "{s}");
    }

    #[test]
    fn a_mark_takes_the_color_of_its_row() {
        for kind in [Kind::Bar, Kind::Hbar, Kind::Pie, Kind::Donut, Kind::Scatter] {
            let mut t = table();
            t.series.truncate(1);
            t.series[0].colors = vec![Some([1, 2, 3, 255]), None, Some([0, 0, 0, 128])];
            if kind == Kind::Scatter {
                t.xs = Some(vec![Some(1.0), Some(2.0), Some(3.0)]);
            }
            let out = svg(kind, &t).to_lowercase();
            assert!(
                out.contains("#010203") && out.contains("#000001"),
                "{kind:?}: {out}"
            );
        }
    }

    #[test]
    fn pie_is_a_slice_for_each_value_with_percentages() {
        let mut t = table();
        t.series.truncate(1);
        let s = svg(Kind::Pie, &t);
        assert_eq!(s.matches("<path").count(), 3);
        assert!(s.contains("27.0%"), "{s}");
        t.series[0].values[0] = Some(-1.0);
        assert!(render(&Spec::new(Kind::Pie), &t).is_err());
    }

    #[test]
    fn candle_of_an_uncertain_column() {
        let mut t = table();
        t.series.truncate(1);
        t.series[0].sigma = vec![5.0, 8.0, 10.0];
        let s = svg(Kind::Candle, &t);
        assert!(s.contains("body ±1σ, wick ±2σ"), "{s}");
        assert!(s.matches("<rect").count() >= 3, "{s}");
    }

    #[test]
    fn candle_needs_one_column_or_four() {
        assert!(render(&Spec::new(Kind::Candle), &table()).is_err());
    }

    #[test]
    fn nothing_to_plot_is_an_error() {
        assert!(render(&Spec::new(Kind::Line), &Table::default()).is_err());
    }

    fn numeric() -> Table {
        let mut t = table();
        t.xs = Some(vec![Some(1.0), Some(2.0), Some(4.0)]);
        t.series[1].values[1] = Some(80.0);
        t.series[0].sigma = vec![5.0, 5.0, 5.0];
        t
    }

    #[test]
    fn scatter_is_a_circle_for_each_value_with_error_bars() {
        let s = svg(Kind::Scatter, &numeric());
        // Six points, and a mark at the centre of each of three error bars.
        assert_eq!(s.matches("<circle").count(), 6 + 3, "{s}");
        assert!(render(&Spec::new(Kind::Scatter), &table()).is_err());
    }

    #[test]
    fn a_line_is_drawn_at_numeric_labels() {
        let a = svg(Kind::Line, &numeric());
        let b = svg(Kind::Line, &table());
        assert_ne!(a, b);
        assert!(a.contains(">4.0<"), "{a}");
    }

    #[test]
    fn area_step_and_stacked_are_drawn() {
        assert!(svg(Kind::Area, &table()).contains("<polygon"));
        assert!(svg(Kind::Step, &table()).contains("<polyline"));
        // Five values and two legend swatches.
        assert_eq!(svg(Kind::Stacked, &table()).matches("<rect").count(), 6 + 2);
    }

    #[test]
    fn histogram_counts_into_bins() {
        let mut t = table();
        t.series.truncate(1);
        let mut spec = Spec::new(Kind::Histogram);
        spec.bins = Some(3);
        let s = render(&spec, &t).unwrap();
        assert!(s.contains("3 values, 3 bins"), "{s}");
        assert_eq!(s.matches("<rect").count(), 3, "{s}");
    }

    #[test]
    fn box_has_a_box_for_each_column_and_outliers() {
        let mut t = table();
        t.series[0].values = (0..11)
            .map(|i| Some(if i == 10 { 90.0 } else { 10.0 + i as f64 }))
            .collect();
        t.series[1].values = (0..11).map(|i| Some(i as f64)).collect();
        let s = svg(Kind::Box, &t);
        // The box is a fill and an outline each, and one outlier.
        assert_eq!(s.matches("<circle").count(), 1, "{s}");
        assert!(s.contains("1.5 × the range"));
    }

    #[test]
    fn heatmap_has_a_cell_for_each_value() {
        let s = svg(Kind::Heatmap, &table());
        // Five values (one is a gap) and the scale's 24 steps.
        assert_eq!(s.matches("<rect").count(), 5 + 24, "{s}");
    }

    #[test]
    fn waterfall_ends_in_the_total() {
        let mut t = table();
        t.series.truncate(1);
        let s = svg(Kind::Waterfall, &t);
        assert!(s.contains(">Total<"), "{s}");
        assert_eq!(s.matches("<rect").count(), 4, "{s}");
    }

    #[test]
    fn bubble_is_sized_by_its_second_column() {
        let s = svg(Kind::Bubble, &numeric());
        assert_eq!(s.matches("<circle").count(), 3, "{s}");
        assert!(s.contains("size: Cost"));
        let mut t = numeric();
        t.series.truncate(1);
        assert!(render(&Spec::new(Kind::Bubble), &t).is_err());
    }

    #[test]
    fn donut_is_a_ring_for_each_value() {
        let mut t = table();
        t.series.truncate(1);
        let s = svg(Kind::Donut, &t);
        assert_eq!(s.matches("<path").count(), 3);
    }

    #[test]
    fn hstacked_is_one_bar_for_each_label() {
        let (_, hits) = render_hits(&Spec::new(Kind::Hstacked), &table()).unwrap();
        let first: Vec<&Hit> = hits.iter().filter(|h| h.row == 0).collect();
        assert!(first.len() > 1);
        assert_eq!(first[0].y, first[1].y);
        assert!((first[0].x + first[0].w - first[1].x).abs() < 1e-6);
    }

    #[test]
    fn hbar_is_a_row_of_bars_for_each_label() {
        let (s, hits) = render_hits(&Spec::new(Kind::Hbar), &table()).unwrap();
        // Five values, and two legend swatches.
        assert_eq!(s.matches("<rect").count(), 5 + 2, "{s}");
        // Down the side: the rows in order, and the longer bar the larger value.
        assert!(hits[0].y < hits[2].y && hits[0].w > hits[1].w, "{hits:?}");
        let mut spec = Spec::new(Kind::Hbar);
        spec.labels.y = true;
        let mut t = table();
        t.series[0].values[0] = Some(-25.0);
        let s = render(&spec, &t).unwrap();
        assert!(s.contains(">-25<"), "{s}");
        spec.height = 90;
        t.labels = vec!["a".into(); 200];
        assert!(render(&spec, &t).is_err());
    }
}
