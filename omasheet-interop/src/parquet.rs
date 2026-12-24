// Copyright (c) 2026 Stephen Roe

//! Parquet, in both directions.
//!
//! Since the types are the Polars dtypes, a column is written as the Parquet
//! type its own name stands for, rather than converted into something near
//! it: an `Int` is an `int64`, a `Decimal` a `decimal(38, s)`, a `Date` a
//! `date32`. On the way in, a column's type is taken from the file's schema
//! and never guessed from its values.
//!
//! A `Quantity` is not one dtype. A column of a named kind, `Mass` or
//! `Mass[g]`, is the numbers in its unit, a `double` where no cell has an
//! uncertainty and a `value`, `sigma` struct where one does, and the kind is
//! kept as a string in the key-value metadata, under [`KIND`]. A plain
//! `Quantity` column holds different units cell by cell, so it is text, `5kg`,
//! with `Quantity` as its kind.
//!
//! With `--meta` (P34), what no format carries goes along in the file's
//! key-value metadata, under [`META`]: the file's zone, its constants and
//! functions, and the sheet's column types and formulas. It is written as
//! `.omx` source, the sheet with no rows, so it is read back by the same
//! parser as any file, and a reader that does not know it sees only the
//! columns.

use crate::{
    Datum, Exported, FAILED, Grid, Imported, Losses, Output, is_failure, text_cell, with_file,
    write_omx,
};
use omasheet_engine::dtype::type_of;
use omasheet_engine::omx::check::ColKind;
use omasheet_engine::omx::date::Style;
use omasheet_engine::omx::decimal::{Dec, MAX_PRECISION};
use omasheet_engine::omx::file::{SheetDecl, parse_file};
use omasheet_engine::omx::types::{Base, S};
use omasheet_engine::value::{format_exact, format_float};
use omasheet_engine::{Options, Value};
use polars::prelude::*;
use std::io::Cursor;

/// Said of a column whose values do not all fit the type it is written as.
/// A value no `Decimal(38, s)` holds — its point outside the scale a
/// Parquet decimal names — is written as a null. Public so that the app can
/// run an export, see this coming and ask before it writes the file.
pub const WIDE: &str = "values too wide for the column's type were written as null";

/// Said of a `Fraction` column written with `--decimal`.
const FRACTION_CUT: &str = "fractions were written as the nearest Float64 (--decimal)";

/// Whether a dtype is the struct a `Fraction` is written as: `num` and
/// `den`, both text.
fn is_fraction(dtype: &DataType) -> bool {
    *dtype
        == DataType::Struct(vec![
            Field::new("num".into(), DataType::String),
            Field::new("den".into(), DataType::String),
        ])
}

/// A digit string, with a sign for the numerator.
fn whole_text(s: &str, signed: bool) -> bool {
    let digits = s.strip_prefix('-').filter(|_| signed).unwrap_or(s);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Said of a column Parquet has no type for, written as text instead.
const AS_TEXT: &str = "columns of no one type were written as text";

/// The number of seconds in a day, for a date-time.
const DAY: i64 = 86_400;

/// Microseconds in a second, the unit a date-time is written in.
const MICROS: i64 = 1_000_000;

/// Nanoseconds in a second, the unit a time of day is written in.
const NANOS: i64 = 1_000_000_000;

/// The exact number a value holds, if it is one. A decimal of more places
/// than a `Decimal` keeps is read as a `Fraction`, and is the decimal it was
/// written as; a fraction that no decimal ends is not.
fn exact(v: &Value) -> Option<Dec> {
    match v {
        Value::Int(n, _) => Some(Dec::from_i64(*n)),
        Value::Decimal(d) | Value::Percent(d) => Some(*d),
        Value::Fraction(r) => r.to_dec_exact(),
        _ => None,
    }
}

/// One sheet of a file as a Polars frame: a series for each column, of the
/// dtype the column's own type names.
fn frame(
    file: &crate::File,
    t: usize,
    losses: &mut Losses,
    decimal: bool,
) -> Result<(DataFrame, Vec<(String, String)>), String> {
    let sheet = &file.program.sheets[t];
    let rows = sheet.nrows;
    let mut columns: Vec<Column> = Vec::with_capacity(sheet.cols.len());
    let mut kinds: Vec<(String, String)> = Vec::new();

    for (c, col) in sheet.cols.iter().enumerate() {
        let name: PlSmallStr = col.name.as_str().into();
        let cells: Vec<Value> = (0..rows)
            .map(|r| {
                let v = file.engine.cell_shown(t, c, r);
                if is_failure(&v) {
                    losses.add(FAILED, file.column(t, c));
                    Value::Null
                } else {
                    v
                }
            })
            .collect();

        // A column left to its cells takes the widest of what they hold, and
        // a division by zero is a `Float`: `Inf`, `-Inf` or `NaN`. So an
        // exact column with one in it is written as a `Float`, which holds
        // them, where a decimal has no room (the exact cells keep their
        // value, as a `Float` has it).
        let ty = if !col.declared
            && col.ty.is_exact()
            && cells.iter().any(|v| matches!(v, Value::Float(_)))
        {
            S::Float
        } else {
            col.ty
        };
        // A whole column of nulls has no type of its own to write.
        let series = match ty {
            S::Int | S::Hex | S::Rgb | S::Octal | S::Binary => {
                let v: Vec<Option<i64>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Int(n, _) => Some(*n),
                        Value::Null => None,
                        // A whole number past an `i64`, which an `Int64`
                        // column has no room for: a null, and said so.
                        _ => {
                            losses.add(WIDE, file.column(t, c));
                            None
                        }
                    })
                    .collect();
                Series::new(name, v)
            }
            S::Decimal | S::Percent => {
                // One scale for the whole column, as a Parquet decimal has:
                // the widest scale any value needs, but no wider than the
                // narrowest any of them can be written at: one long value
                // must not push the others past what they can hold.
                // Only the values a Parquet decimal can hold have a say in
                // its scale: one whose point sits outside `0..=38` is
                // written as a null below, and must not drag the scale of
                // the values around it down with it.
                let wanted = cells
                    .iter()
                    .filter_map(exact)
                    .map(|d| d.scale())
                    .filter(|s| (0..=MAX_PRECISION as i32).contains(s))
                    .max()
                    .unwrap_or(0);
                let room = cells
                    .iter()
                    .filter_map(exact)
                    .map(|d| d.max_scale())
                    .filter(|s| *s >= 0)
                    .min()
                    .unwrap_or(MAX_PRECISION as i32);
                // A Parquet decimal names a scale of `0..=38`, so a value
                // whose point sits outside that is written as a null.
                let scale = wanted.min(room).clamp(0, MAX_PRECISION as i32);
                let v: Vec<Option<i128>> = cells
                    .iter()
                    .map(|v| {
                        let Some(d) = exact(v) else {
                            if matches!(v, Value::Fraction(_)) {
                                losses.add(WIDE, file.column(t, c));
                            }
                            return None;
                        };
                        match d.rescale(scale) {
                            // A value rounded away to nothing was too small
                            // for the column, as one that will not rescale
                            // at all was too large.
                            Some(r) if r.is_zero() && !d.is_zero() => {
                                losses.add(WIDE, file.column(t, c));
                                None
                            }
                            Some(r) => Some(r.unscaled()),
                            None => {
                                losses.add(WIDE, file.column(t, c));
                                None
                            }
                        }
                    })
                    .collect();
                // The values are already unscaled digits, so the series is
                // built as a decimal rather than cast to one: casting an
                // integer to a decimal scales it, which is not what these
                // are.
                let ca: Int128Chunked = v.into_iter().collect_ca(name);
                ca.into_decimal_unchecked(MAX_PRECISION as usize, scale as usize)
                    .into_series()
            }
            S::Float => {
                let v: Vec<Option<f64>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Float(f) => Some(*f),
                        other => exact(other).map(|d| d.to_f64()),
                    })
                    .collect();
                Series::new(name, v)
            }
            // A struct of two `Float64`s, `re` and `im` (D195). A null cell
            // has both parts null.
            S::Complex => {
                let part = |pick: fn((f64, f64)) -> f64, name: &str| {
                    let v: Vec<Option<f64>> = cells
                        .iter()
                        .map(|v| match v {
                            Value::Complex(re, im) => Some(pick((*re, *im))),
                            other => exact(other).map(|d| pick((d.to_f64(), 0.0))),
                        })
                        .collect();
                    Series::new(name.into(), v)
                };
                let (re, im) = (part(|z| z.0, "re"), part(|z| z.1, "im"));
                StructChunked::from_series(name, cells.len(), [re, im].iter())
                    .map_err(|e| e.to_string())?
                    .into_series()
            }
            // A point is GeoParquet's, a `Point`, a `Point Z` or a `Point ZM`
            // by the column's type, with the file's `geo` metadata naming it:
            // the native struct of floats, or Well-Known Binary for one with
            // a measure. A null cell is a null.
            S::Gps | S::GpsZ | S::GpsZm => {
                let rows: Vec<Option<Vec<u8>>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Gps(g) => Some(omasheet_engine::geoparquet::point_wkb(g)),
                        _ => None,
                    })
                    .collect();
                let ca: BinaryChunked = rows.iter().map(|r| r.as_deref()).collect_ca(name);
                kinds.push((col.name.clone(), ty.to_string()));
                if omasheet_engine::geoparquet::encoding(ty.gps_dims()) == "WKB" {
                    ca.into_series()
                } else {
                    native(ca.into_series(), ty.gps_dims())?
                }
            }
            // A struct of two `Float64`s, `value` and `sigma`. A null cell
            // has both parts null.
            S::Scientific => {
                let part = |pick: fn((f64, f64)) -> f64, name: &str| {
                    let v: Vec<Option<f64>> = cells
                        .iter()
                        .map(|v| match v {
                            Value::Scientific(x, s) => Some(pick((*x, *s))),
                            other => exact(other).map(|d| pick((d.to_f64(), 0.0))),
                        })
                        .collect();
                    Series::new(name.into(), v)
                };
                let (x, s) = (part(|p| p.0, "value"), part(|p| p.1, "sigma"));
                StructChunked::from_series(name, cells.len(), [x, s].iter())
                    .map_err(|e| e.to_string())?
                    .into_series()
            }
            // Numbers in the column's unit, or text where a cell has its
            // own; the kind goes in the metadata.
            S::Quantity(id) => {
                let (series, kind) = quantity_series(name, col, id, &cells)?;
                kinds.push((col.name.clone(), kind));
                series
            }
            // The exact `Fraction`: a struct of two strings, `num` and
            // `den`, which need no fixed-width integer, with the kind in the
            // metadata (T13). With `--decimal` it is the nearest `Float64`,
            // and said to be cut.
            S::Fraction if decimal => {
                losses.add(FRACTION_CUT, file.column(t, c));
                let v: Vec<Option<f64>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Float(f) => Some(*f),
                        Value::Fraction(r) => Some(r.to_f64()),
                        other => exact(other).map(|d| d.to_f64()),
                    })
                    .collect();
                Series::new(name, v)
            }
            S::Fraction => {
                let parts = |v: &Value| match v {
                    Value::Fraction(r) => Some((r.numer().to_string(), r.denom().to_string())),
                    other => exact(other).map(|d| {
                        let r = omasheet_engine::omx::rational::Rat::from_dec(d);
                        (r.numer().to_string(), r.denom().to_string())
                    }),
                };
                let part = |pick: fn((String, String)) -> String, name: &str| {
                    let v: Vec<Option<String>> = cells.iter().map(|v| parts(v).map(pick)).collect();
                    Series::new(name.into(), v)
                };
                let (num, den) = (part(|p| p.0, "num"), part(|p| p.1, "den"));
                kinds.push((col.name.clone(), "Fraction".to_string()));
                StructChunked::from_series(name, cells.len(), [num, den].iter())
                    .map_err(|e| e.to_string())?
                    .into_series()
            }
            S::Boolean => {
                let v: Vec<Option<bool>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Boolean(b) => Some(*b),
                        _ => None,
                    })
                    .collect();
                Series::new(name, v)
            }
            S::Date => {
                let v: Vec<Option<i32>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Date(d) => Some(*d),
                        _ => None,
                    })
                    .collect();
                Series::new(name, v)
                    .cast(&DataType::Date)
                    .map_err(|e| e.to_string())?
            }
            S::Clock => {
                let v: Vec<Option<i64>> = cells
                    .iter()
                    .map(|v| match v {
                        // No scaling: a `Time` is held in the nanoseconds
                        // Polars holds one in.
                        Value::Clock(ns) => Some(*ns),
                        _ => None,
                    })
                    .collect();
                Series::new(name, v)
                    .cast(&DataType::Time)
                    .map_err(|e| e.to_string())?
            }
            S::Duration => {
                let v: Vec<Option<i64>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Duration(us) => Some(*us),
                        _ => None,
                    })
                    .collect();
                Series::new(name, v)
                    .cast(&DataType::Duration(TimeUnit::Microseconds))
                    .map_err(|e| e.to_string())?
            }
            // A column that declares a zone is written as the instants its
            // cells are, in that zone, as Polars holds a zoned `Datetime`.
            S::Datetime if col.zone.is_some() => {
                let zone = col.zone.as_ref().map(|(z, _)| z.as_str());
                let v: Vec<Option<i64>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Datetime(_, Some(z)) => Some(z.utc),
                        _ => None,
                    })
                    .collect();
                Series::new(name, v)
                    .cast(&DataType::Datetime(
                        TimeUnit::Microseconds,
                        TimeZone::opt_try_new(zone).map_err(|e| e.to_string())?,
                    ))
                    .map_err(|e| e.to_string())?
            }
            S::Datetime => {
                let v: Vec<Option<i64>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Datetime(us, None) => Some(*us),
                        Value::Datetime(_, Some(z)) => Some(z.wall),
                        _ => None,
                    })
                    .collect();
                Series::new(name, v)
                    .cast(&DataType::Datetime(TimeUnit::Microseconds, None))
                    .map_err(|e| e.to_string())?
            }
            // A color is its text, with the type in the metadata.
            S::Color => {
                kinds.push((col.name.clone(), "Color".to_string()));
                let v: Vec<Option<String>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Null => None,
                        other => Some(format_exact(other, false, &Style::ISO)),
                    })
                    .collect();
                Series::new(name, v)
            }
            // No one type: written the way a file writes it, as text.
            _ => {
                if !cells
                    .iter()
                    .all(|v| matches!(v, Value::Null | Value::String(..)))
                {
                    losses.add(AS_TEXT, file.column(t, c));
                }
                let v: Vec<Option<String>> = cells
                    .iter()
                    .map(|v| match v {
                        Value::Null => None,
                        other => Some(format_exact(other, false, &Style::ISO)),
                    })
                    .collect();
                Series::new(name, v)
            }
        };
        // A `table`'s whole numbers go back at the width and sign the file
        // held them in, which an `Int` has no name for. A value that will
        // not fit it, because the sheet was edited, keeps the `Int64`.
        let series = match col.kind {
            ColKind::Frame if *series.dtype() == DataType::Int64 => file
                .engine
                .frame_values(t, c)
                .map(|held| held.dtype().clone())
                .filter(|dtype| dtype.is_integer())
                .and_then(|dtype| series.cast(&dtype).ok())
                .filter(|narrow| narrow.null_count() == series.null_count())
                .unwrap_or(series),
            _ => series,
        };
        columns.push(series.into_column());
    }

    let df = DataFrame::new_infer_height(columns).map_err(|e| e.to_string())?;
    Ok((df, kinds))
}

/// The key prefix under which the kind of a `Quantity` column is kept, by
/// column: `omasheet.kind.Weight` is `Mass[g]`.
pub const KIND: &str = "omasheet.kind.";

/// A column of quantities as a series, and the kind it is read back as.
/// A named kind is `value` in the column's unit, and a struct of `value` and
/// `sigma` where any cell has an uncertainty; `Quantity` is each cell's text.
fn quantity_series(
    name: PlSmallStr,
    col: &omasheet_engine::omx::check::Column,
    id: omasheet_engine::omx::types::QId,
    cells: &[Value],
) -> Result<(Series, String), String> {
    use omasheet_engine::omx::colfmt::Format;
    let unit = match &col.format {
        Some(Format::Quantity(f)) if f.unit.is_some() => f.unit.clone(),
        _ => omasheet_engine::omx::units::preferred(id),
    };
    let Some(unit) = unit.filter(|_| id.named().is_some()) else {
        let text: Vec<Option<String>> = cells
            .iter()
            .map(|v| match v {
                Value::Null => None,
                v => Some(format_exact(v, false, &Style::ISO)),
            })
            .collect();
        return Ok((Series::new(name, text), "Quantity".to_string()));
    };
    let kind = match &col.format {
        Some(Format::Quantity(f)) => format!("{}[{f}]", id.name()),
        _ => id.name(),
    };
    let parts: Vec<Option<(f64, f64)>> = cells
        .iter()
        .map(|v| match v {
            Value::Quantity(q) => q.convert(&unit).ok().map(|q| (q.value(), q.sigma())),
            Value::Int(n, _) => Some((*n as f64, 0.0)),
            Value::Float(f) => Some((*f, 0.0)),
            Value::Scientific(x, s) => Some((*x, *s)),
            Value::Decimal(d) | Value::Percent(d) => Some((d.to_f64(), 0.0)),
            Value::Fraction(r) => Some((r.to_f64(), 0.0)),
            _ => None,
        })
        .collect();
    let value: Vec<Option<f64>> = parts.iter().map(|p| p.map(|p| p.0)).collect();
    if parts.iter().flatten().all(|p| p.1 == 0.0) {
        return Ok((Series::new(name, value), kind));
    }
    let sigma: Vec<Option<f64>> = parts.iter().map(|p| p.map(|p| p.1)).collect();
    let fields = [
        Series::new("value".into(), value),
        Series::new("sigma".into(), sigma),
    ];
    let series = StructChunked::from_series(name, cells.len(), fields.iter())
        .map_err(|e| e.to_string())?
        .into_series();
    Ok((series, kind))
}

/// The cell for a `Quantity` column's text: `5kg` is a literal, and
/// `10.5kg ± 0.3kg` a formula, which a cell has no literal for.
fn quantity_text(text: &str, ty: S) -> Datum {
    if let Some((value, rest)) = text.split_once('±') {
        // `10.5 ± 0.3kg` is the formula `10.5kg ± 0.3kg`.
        let (value, number, unit) = omasheet_engine::dtype::split_uncertain(value, rest);
        return Datum::Formula(format!("{value}{unit} ± {number}{unit}"));
    }
    Datum::Lit(text.to_string(), ty)
}

/// One Parquet file for each sheet of a file, or for the one named.
/// The key under which `--meta` keeps the file's source, sheet by sheet.
pub const META: &str = "omasheet";

pub fn export(
    name: &str,
    text: &str,
    sheet: Option<&str>,
    options: Options,
) -> Result<Exported, Vec<String>> {
    write(name, text, sheet, options, false, false)
}

/// As [`export`], with what no format carries in the key-value metadata of
/// each file written (P34).
pub fn export_meta(
    name: &str,
    text: &str,
    sheet: Option<&str>,
    options: Options,
) -> Result<Exported, Vec<String>> {
    write(name, text, sheet, options, true, false)
}

/// As [`export`] or [`export_meta`], with `--decimal` (T13): a `Fraction`
/// column is written as the nearest `Float64` rather than as the exact
/// `{num, den}` struct, for a reader that has no use for the struct, and the
/// columns it cut are said.
pub fn export_with(
    name: &str,
    text: &str,
    sheet: Option<&str>,
    options: Options,
    meta: bool,
    decimal: bool,
) -> Result<Exported, Vec<String>> {
    write(name, text, sheet, options, meta, decimal)
}

fn write(
    name: &str,
    text: &str,
    sheet: Option<&str>,
    options: Options,
    meta: bool,
    decimal: bool,
) -> Result<Exported, Vec<String>> {
    with_file(name, text, sheet, options, |file| {
        let mut exported = Exported::default();
        let mut losses = Losses::default();
        let several = file.sheets.len() > 1;
        for &t in &file.sheets {
            let (mut df, kinds) = frame(file, t, &mut losses, decimal)?;
            let mut bytes = Cursor::new(Vec::new());
            let mut pairs: Vec<(String, String)> = kinds
                .into_iter()
                .map(|(column, kind)| (format!("{KIND}{column}"), kind))
                .collect();
            if meta {
                pairs.push((META.to_string(), skeleton(text, file.name(t), file)));
            }
            // GeoParquet's `geo` metadata names the point columns.
            let points: Vec<(String, usize)> = pairs
                .iter()
                .filter_map(|(k, v)| {
                    let column = k.strip_prefix(KIND)?;
                    Some((column.to_string(), S::from_name(v)?.gps_dims()))
                })
                .filter(|(_, dims)| *dims > 0)
                .collect();
            if let Some(geo) = omasheet_engine::geoparquet::geo_metadata(&points) {
                pairs.push(("geo".to_string(), geo));
            }
            let kept = (!pairs.is_empty()).then(|| KeyValueMetadata::from_static(pairs));
            ParquetWriter::new(&mut bytes)
                .with_key_value_metadata(kept)
                .finish(&mut df)
                .map_err(|e| e.to_string())?;
            exported.files.push(Output {
                sheet: several.then(|| file.name(t).to_string()),
                bytes: bytes.into_inner(),
            });
        }
        exported.notices = losses.notices();
        Ok(exported)
    })
}

/// Well-Known Binary points of `dims` parts as GeoArrow's struct of floats.
/// A column with no point in it says nothing of its parts, and is made so.
fn native(wkb: Series, dims: usize) -> Result<Series, String> {
    let name = wkb.name().clone();
    let dtype = omasheet_engine::dtype::gps_dtype(dims);
    if wkb.null_count() == wkb.len() {
        return Ok(Series::full_null(name, wkb.len(), &dtype));
    }
    omasheet_engine::geoparquet::points_from_wkb(&wkb)
        .ok_or_else(|| format!("`{name}` does not hold points"))
}

/// The whole lines of `text` from `start` to `end`, without the last line
/// end.
fn lines(text: &str, start: usize, end: usize) -> &str {
    let from = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let to = text[end..].find('\n').map_or(text.len(), |i| end + i);
    text[from..to].trim_end()
}

/// What `--meta` keeps of sheet `name`: the file's zone, constants and
/// functions, then the sheet with its type lines and formulas and none of
/// its rows. A table's or a computed sheet's columns are written as a sheet
/// of its own, since it is the values that go with them now, and a `from`
/// is left off with the file it named.
fn skeleton(text: &str, name: &str, file: &crate::File) -> String {
    let ast = parse_file(text, 0, &mut Vec::new());
    let mut out = String::new();
    if let Some((zone, _)) = &ast.zone {
        out.push_str(&format!("zone {zone}\n\n"));
    }
    for c in &ast.consts {
        out.push_str(lines(text, c.span.start as usize, c.expr_span.end as usize));
        out.push('\n');
    }
    for f in &ast.funcs {
        out.push_str(lines(text, f.span.start as usize, f.expr_span.end as usize));
        out.push('\n');
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(&format!("sheet {name}\n\n"));
    let decl: Option<&SheetDecl> = ast.sheets.iter().find(|d| d.name == name);
    if let Some(decl) = decl
        && !decl.schema.is_empty()
    {
        for l in &decl.schema {
            let line = lines(text, l.span.start as usize, l.span.end as usize);
            let line = match l.from {
                Some(_) => line[..line.rfind(" from ").unwrap_or(line.len())].trim_end(),
                None => line,
            };
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
    }
    let Some(sheet) = file.program.sheets.iter().find(|s| s.name == name) else {
        return out;
    };
    let names: Vec<&str> = sheet.cols.iter().map(|c| c.name.as_str()).collect();
    out.push_str(&format!("| {} |\n", names.join(" | ")));
    let rule: Vec<String> = names.iter().map(|n| "-".repeat(n.len().max(3))).collect();
    out.push_str(&format!("| {} |\n", rule.join(" | ")));
    if let Some(decl) = decl
        && !decl.computed.is_empty()
    {
        out.push('\n');
        for c in &decl.computed {
            out.push_str(lines(text, c.span.start as usize, c.expr_span.end as usize));
            out.push('\n');
        }
    }
    out
}

/// A `Datetime` of a Parquet file as the wall clock it is written as. One in
/// a zone is held as the instant, so it is put on that zone's clocks, which
/// is what a column that declares the zone holds.
fn datetime_cell(n: i64, unit: TimeUnit, zone: Option<&str>) -> Datum {
    use omasheet_engine::omx::date;
    let micros = match unit {
        TimeUnit::Nanoseconds => n.div_euclid(NANOS / MICROS),
        TimeUnit::Microseconds => n,
        TimeUnit::Milliseconds => n.saturating_mul(1_000),
    };
    let wall = match zone {
        None => Some(micros),
        Some(name) => omasheet_engine::zone::Zone::named(name).and_then(|z| z.from_utc(micros)),
    };
    let Some(secs) = wall.map(|w| w.div_euclid(MICROS)) else {
        return Datum::Empty;
    };
    match i32::try_from(secs.div_euclid(DAY)) {
        Ok(_) => Datum::Lit(date::format_datetime(secs * MICROS), S::Datetime),
        Err(_) => Datum::Empty,
    }
}

/// One cell of a Parquet column, as the type its schema gives.
fn cell(value: AnyValue<'_>, ty: S) -> Datum {
    use omasheet_engine::omx::date;
    match value {
        AnyValue::Null => Datum::Empty,
        AnyValue::Boolean(b) => Datum::Lit(b.to_string(), S::Boolean),
        AnyValue::String(s) => Datum::Text(s.to_string()),
        AnyValue::StringOwned(s) => Datum::Text(s.to_string()),
        AnyValue::Int8(n) => Datum::Lit(n.to_string(), S::Int),
        AnyValue::Int16(n) => Datum::Lit(n.to_string(), S::Int),
        AnyValue::Int32(n) => Datum::Lit(n.to_string(), S::Int),
        AnyValue::Int64(n) => Datum::Lit(n.to_string(), S::Int),
        AnyValue::UInt8(n) => Datum::Lit(n.to_string(), S::Int),
        AnyValue::UInt16(n) => Datum::Lit(n.to_string(), S::Int),
        AnyValue::UInt32(n) => Datum::Lit(n.to_string(), S::Int),
        // A `u64` past an `i64` is still exact as a decimal.
        AnyValue::UInt64(n) => Datum::Lit(
            n.to_string(),
            if n > i64::MAX as u64 {
                S::Decimal
            } else {
                S::Int
            },
        ),
        AnyValue::Float32(f) => Datum::Lit(float_text(f as f64), S::Float),
        AnyValue::Float64(f) => Datum::Lit(float_text(f), S::Float),
        AnyValue::Decimal(unscaled, _, scale) => match Dec::new(unscaled, scale as i32) {
            // The places the column keeps ride on the type, so that one with
            // many is declared and not read back as a fraction.
            Some(d) => Datum::Lit(d.to_plain_string(), S::Decimal),
            None => Datum::Empty,
        },
        AnyValue::Date(days) => Datum::Lit(date::format(days), S::Date),
        AnyValue::Datetime(n, unit, tz) => datetime_cell(n, unit, tz.map(|z| z.as_str())),
        AnyValue::DatetimeOwned(n, unit, tz) => {
            datetime_cell(n, unit, tz.as_ref().map(|z| z.as_str()))
        }
        AnyValue::Time(ns) => Datum::Lit(date::format_time(ns.div_euclid(NANOS) * NANOS), S::Clock),
        // A duration is held to the microsecond, and written in ISO 8601.
        AnyValue::Duration(n, unit) => {
            let micros = match unit {
                TimeUnit::Nanoseconds => Some(n / (NANOS / MICROS)),
                TimeUnit::Microseconds => Some(n),
                TimeUnit::Milliseconds => n.checked_mul(MICROS / 1_000),
            };
            match micros {
                Some(m) => Datum::Lit(omasheet_engine::omx::duration::format(m), S::Duration),
                None => Datum::Empty,
            }
        }
        // A `Complex`: a struct of `re` and `im`, written as `3+4i`.
        value @ (AnyValue::Struct(..) | AnyValue::StructOwned(_)) if ty == S::Complex => {
            match omasheet_engine::dtype::complex_parts(value) {
                Some((Some(re), Some(im))) => {
                    // Each part as a `Float` is written, so that a very
                    // large or small one is in e notation, not in digits.
                    let sign = if im.is_sign_negative() && !im.is_nan() {
                        '-'
                    } else {
                        '+'
                    };
                    let i = if im.is_finite() { "i" } else { "\\i" };
                    Datum::Lit(
                        format!("{}{sign}{}{i}", float_text(re), float_text(im.abs())),
                        S::Complex,
                    )
                }
                Some((None, None)) => Datum::Empty,
                _ => Datum::Empty,
            }
        }
        // A point: GeoArrow's native struct of `x`, `y` and where it has them
        // `z` and `m`, written as `lon,lat` with the rest after.
        value @ (AnyValue::Struct(..) | AnyValue::StructOwned(_)) if ty.is_gps() => {
            match omasheet_engine::dtype::gps_parts(value) {
                Some(parts) if parts.len() == ty.gps_dims() => {
                    let held: Option<Vec<f64>> = parts.into_iter().collect();
                    match held.and_then(|p| omasheet_engine::omx::Gps::of(&p)) {
                        Some(g) => Datum::Lit(omasheet_engine::omx::convert::gps_text(&g), ty),
                        None => Datum::Empty,
                    }
                }
                _ => Datum::Empty,
            }
        }
        // A `Fraction`: a struct of `num` and `den`, written as `n/d`.
        value @ (AnyValue::Struct(..) | AnyValue::StructOwned(_)) if ty == S::Fraction => {
            let AnyValue::StructOwned(parts) = value.into_static() else {
                return Datum::Empty;
            };
            match parts.0.as_slice() {
                [AnyValue::StringOwned(n), AnyValue::StringOwned(d)]
                    if whole_text(n, true)
                        && whole_text(d, false)
                        && d.bytes().any(|b| b != b'0') =>
                {
                    // `n` alone where the part is a whole, unless that is too
                    // long a whole number to read as a fraction: `n/1`.
                    let text = if &**d == "1" && n.parse::<i64>().is_ok() {
                        n.to_string()
                    } else {
                        format!("{n}/{d}")
                    };
                    Datum::Lit(text, S::Fraction)
                }
                _ => Datum::Empty,
            }
        }
        // A `Scientific`: a struct of `value` and `sigma`, written as
        // `10.5 ± 0.3`, or as the number where there is no uncertainty.
        value @ (AnyValue::Struct(..) | AnyValue::StructOwned(_)) if ty == S::Scientific => {
            match omasheet_engine::dtype::complex_parts(value) {
                Some((Some(x), Some(0.0))) => Datum::Lit(float_text(x), S::Scientific),
                Some((Some(x), Some(s))) => Datum::Lit(
                    format!("{} ± {}", float_text(x), float_text(s)),
                    S::Scientific,
                ),
                _ => Datum::Empty,
            }
        }
        // Anything else is written the way Polars shows it, as text.
        other => Datum::Lit(other.to_string(), ty),
    }
}

/// The source `--meta` kept, with the rows of `df` put under its header:
/// a computed column's cells are `*` again, and its values in the file are
/// passed over for its formula.
fn restored(kept: &str, df: &DataFrame) -> Result<Imported, String> {
    let ast = parse_file(kept, 0, &mut Vec::new());
    let Some(decl) = ast.sheets.first() else {
        return Err(format!("its `{META}` metadata holds no sheet"));
    };
    let computed = |name: &str| decl.computed.iter().any(|c| c.name == name);
    // A whole number in a `Hex`, `Octal` or `Binary` column is written in
    // its base, as the app writes one typed into it: the file holds only
    // the number.
    let base = |name: &str| {
        let ty = decl
            .schema
            .iter()
            .find(|l| l.name == name)
            .map_or(S::Any, |l| l.ty);
        Base::of(ty)
    };
    let mut lines: Vec<Vec<String>> = vec![decl.header.iter().map(|(h, _)| h.clone()).collect()];
    for r in 0..df.height() {
        let mut row = Vec::with_capacity(decl.header.len());
        for (name, _) in &decl.header {
            let cell = match df.column(name) {
                _ if computed(name) => "*".to_string(),
                Ok(column) => {
                    let ty = type_of(column.dtype()).unwrap_or(S::String);
                    let declared = decl.schema.iter().find(|l| l.name == *name).map(|l| l.ty);
                    let datum = match cell(column.get(r).map_err(|e| e.to_string())?, ty) {
                        // A plain `Quantity` is each cell's text.
                        Datum::Text(text) if matches!(declared, Some(S::Quantity(_))) => {
                            quantity_text(&text, declared.unwrap_or(S::String))
                        }
                        datum => datum,
                    };
                    match datum {
                        Datum::Empty => String::new(),
                        Datum::Lit(text, S::Int) if base(name) != Base::Dec => {
                            match text.parse::<i64>() {
                                Ok(n) => base(name).write(n),
                                Err(_) => text,
                            }
                        }
                        Datum::Lit(text, from) => match declared {
                            Some(to) => crate::literal_of(&text, from, to),
                            None => text,
                        },
                        Datum::Text(text) => text_cell(&text),
                        Datum::Formula(f) => format!("= {f}"),
                    }
                }
                // A column the file no longer has is left empty.
                Err(_) => String::new(),
            };
            row.push(cell);
        }
        lines.push(row);
    }
    let widths: Vec<usize> = (0..decl.header.len())
        .map(|c| {
            lines
                .iter()
                .map(|l| l[c].chars().count())
                .max()
                .unwrap_or(0)
                .max(3)
        })
        .collect();
    let line = |cells: &[String]| {
        let padded: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(cell, w)| format!("{cell}{}", " ".repeat(w - cell.chars().count())))
            .collect();
        format!("| {} |\n", padded.join(" | "))
    };
    let mut table = line(&lines[0]);
    table.push_str(&line(
        &widths.iter().map(|w| "-".repeat(*w)).collect::<Vec<_>>(),
    ));
    for row in &lines[1..] {
        table.push_str(&line(row));
    }
    // The header and its rule, which is all of the table `--meta` keeps.
    let start = decl.header_line.start as usize;
    let end = decl.separator_line.unwrap_or(decl.header_line).end as usize;
    let end = end + usize::from(kept[end..].starts_with('\n'));
    let source = format!("{}{table}{}", &kept[..start], &kept[end..]);
    Ok(Imported {
        source,
        notices: Vec::new(),
    })
}

/// A `Float` as a cell holds one: the shortest form that reads back as the
/// same `Float`, which is how a file writes one.
fn float_text(f: f64) -> String {
    format_float(f, true)
}

/// A Parquet file as `.omx` source: one sheet, named after the file. One
/// written with `--meta` is the source it keeps, with the file's rows put
/// in it.
pub fn import(name: &str, bytes: &[u8]) -> Result<Imported, String> {
    let mut reader = ParquetReader::new(Cursor::new(bytes.to_vec()));
    let pairs: Vec<(String, String)> = reader
        .get_metadata()
        .map_err(|e| e.to_string())?
        .key_value_metadata()
        .iter()
        .flatten()
        .filter_map(|kv| Some((kv.key.clone(), kv.value.clone()?)))
        .collect();
    let kept = pairs
        .iter()
        .find(|(k, _)| k == META)
        .map(|(_, v)| v.clone());
    let mut df = reader.finish().map_err(|e| e.to_string())?;
    // A GeoParquet column of Well-Known Binary points is the struct of floats
    // a point is held as, and any other geometry is said to be left out.
    let mut geometry = Vec::new();
    for (column, encoding, dims) in pairs
        .iter()
        .find(|(k, _)| k == "geo")
        .map(|(_, v)| omasheet_engine::geoparquet::geo_columns(v))
        .unwrap_or_default()
    {
        let held = df
            .column(&column)
            .ok()
            .map(|c| c.as_materialized_series().clone());
        let points = match (encoding.as_str(), dims, held) {
            // Its list of geometry types may be empty: the bytes say.
            ("WKB", _, Some(s)) => omasheet_engine::geoparquet::points_from_wkb(&s),
            // GeoParquet 1.1's native encoding is the struct of floats a
            // point is held as, read below as any such struct is.
            // Its list of geometry types may be empty.
            ("point", _, Some(s)) if omasheet_engine::dtype::gps_dims(s.dtype()).is_some() => {
                Some(s)
            }
            _ => None,
        };
        match points {
            Some(s) => {
                let _ = df.with_column(s.into_column());
            }
            None => geometry.push(column),
        }
    }
    if let Some(kept) = kept {
        return restored(&kept, &df);
    }
    let mut notices = Vec::new();

    // The schema says what each column is; the values are never consulted.
    let mut kept: Vec<(String, S)> = Vec::new();
    let mut nested = Vec::new();
    for column in df.columns() {
        match type_of(column.dtype()) {
            Some(ty) => kept.push((column.name().to_string(), ty)),
            None if is_fraction(column.dtype()) => {
                kept.push((column.name().to_string(), S::Fraction));
            }
            None => nested.push(column.name().to_string()),
        }
    }
    if !geometry.is_empty() {
        notices.push(format!(
            "only GeoParquet points are read, so these geometry columns were left out: {}",
            geometry.join(", ")
        ));
    }
    if !nested.is_empty() {
        notices.push(format!(
            "columns Parquet holds in a shape a sheet cannot render were left out: {}",
            nested.join(", ")
        ));
    }

    // A `UInt64` has values an `Int` cannot hold. They are read as exact
    // decimals, so nothing is lost, but the column is no longer all `Int`.
    for (name, _) in &kept {
        let column = df.column(name).map_err(|e| e.to_string())?;
        if *column.dtype() == DataType::UInt64
            && column
                .u64()
                .ok()
                .and_then(|ca| ca.max())
                .is_some_and(|m| m > i64::MAX as u64)
        {
            notices.push(format!(
                "`{name}` is a UInt64 with values above {}: those were read as Decimals",
                i64::MAX
            ));
        }
    }

    // A `Datetime` in a zone keeps it, as a declared zone.
    let zones: Vec<Option<String>> = kept
        .iter()
        .map(
            |(name, _)| match df.column(name).map(|c| c.dtype().clone()) {
                Ok(DataType::Datetime(_, Some(tz))) => Some(tz.to_string()),
                _ => None,
            },
        )
        .collect();

    // The kind a column was written with, where its dtype is one that kind
    // is written as: numbers for a named kind, text for `Quantity`.
    let kinds: Vec<Option<String>> = kept
        .iter()
        .map(|(name, ty)| {
            let kind = pairs
                .iter()
                .find(|(k, _)| *k == format!("{KIND}{name}"))?
                .1
                .clone();
            if kind == "Color" {
                return (*ty == S::String).then_some(kind);
            }
            let base = kind.split('[').next().unwrap_or(&kind);
            let id = omasheet_engine::omx::types::QId::from_name(base)?;
            let fits = match (id.named(), ty) {
                (None, _) => *ty == S::String,
                (Some(_), ty) => matches!(ty, S::Float | S::Scientific),
            };
            fits.then_some(kind)
        })
        .collect();

    let mut rows: Vec<Vec<Datum>> = Vec::with_capacity(df.height() + 1);
    rows.push(
        kept.iter()
            .map(|(name, _)| Datum::Text(name.clone()))
            .collect(),
    );
    for r in 0..df.height() {
        let mut row = Vec::with_capacity(kept.len());
        for (name, ty) in &kept {
            let column = df.column(name).map_err(|e| e.to_string())?;
            let value = column.get(r).map_err(|e| e.to_string())?;
            let datum = cell(value, *ty);
            let general = kinds[row.len()].as_deref() == Some("Quantity");
            let color = kinds[row.len()].as_deref() == Some("Color");
            row.push(match datum {
                Datum::Text(text) if color => Datum::Lit(text, S::Color),
                Datum::Text(text) | Datum::Lit(text, _) if general => {
                    quantity_text(&text, S::Quantity(omasheet_engine::omx::types::QId::ANY))
                }
                datum => datum,
            });
        }
        rows.push(row);
    }

    // Each cell carries the type its column's schema gave, so the schema
    // lines written come from the file and not from reading the values.
    let mut grid = Grid::from_rows(name, rows);
    grid.fixed = true;
    grid.zones = zones;
    grid.kinds = kinds;
    let source = write_omx(vec![grid], &mut notices);
    Ok(Imported { source, notices })
}
