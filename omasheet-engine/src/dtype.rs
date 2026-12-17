// Copyright (c) 2026 Stephen Roe

//! The boundary between an omasheet type and a Polars dtype: an omasheet
//! type is a name for one (`add-polars-dtypes`, D14), so this says which,
//! both ways, and converts one value across.

use crate::Value;
use omasheet_omx::ast::Lit;
use omasheet_omx::check::Cell;
use omasheet_omx::date::{DAY, MICROS, NANOS};
use omasheet_omx::decimal::{Dec, MAX_PRECISION};
use omasheet_omx::types::{Base, QId, S};
use polars::prelude::Column as PlColumn;
use polars::prelude::*;

/// The omasheet type a Polars dtype is named by, or `None` for a shape a
/// sheet cannot render: a list, a struct, a map.
pub fn type_of(dtype: &DataType) -> Option<S> {
    Some(match dtype {
        DataType::Boolean => S::Boolean,
        DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::Int64
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32
        | DataType::UInt64 => S::Int,
        DataType::Float32 | DataType::Float64 => S::Float,
        // The scale of the dtype is the places the column keeps.
        DataType::Decimal(..) => S::Decimal,
        DataType::String => S::String,
        DataType::Date => S::Date,
        DataType::Time => S::Clock,
        DataType::Datetime(..) => S::Datetime,
        DataType::Duration(_) => S::Duration,
        DataType::Null => S::Any,
        // The one struct a sheet can render: a `Complex` (D199).
        d if is_complex(d) => S::Complex,
        // A point: GeoArrow's native `PointXY`, `PointXYZ` or `PointXYZM`, a
        // struct of two to four `Float64`s, `x`, `y`, `z` and `m`.
        d if gps_dims(d).is_some() => S::gps_of(gps_dims(d).unwrap_or(2)).unwrap_or(S::Gps),
        // And the other: a `Scientific`, a value and its uncertainty.
        d if is_uncertain(d) => S::Scientific,
        _ => return None,
    })
}

/// A color a file holds as text.
fn color_cell(text: &str) -> Cell {
    match omasheet_omx::color::read(text) {
        Some(Ok(c)) => Cell::Lit(Lit::Color(std::sync::Arc::new(c))),
        _ if text.trim().is_empty() => Cell::Empty,
        _ => Cell::Invalid,
    }
}

/// One value of a frame as a cell. The column's own type decides how an
/// exact number is held, so that a `Percent` column holds percentages and a
/// `Fraction` column fractions, as a sheet of text does.
pub fn cell_of(value: AnyValue<'_>, ty: S) -> Cell {
    // Polars works out whole numbers as decimals where they might not fit,
    // so a whole one in a column of a base comes back in that base.
    let exact = |d: Dec| match (ty, d.to_i64()) {
        (S::Percent, _) => Cell::Lit(Lit::Percent(d)),
        (S::Fraction, _) => Cell::Lit(Lit::Fraction(std::sync::Arc::new(
            omasheet_omx::rational::Rat::from_dec(d),
        ))),
        (t, Some(n)) if t.is_int() => Cell::Lit(Lit::Int(n, Base::of(t))),
        _ => Cell::Lit(Lit::Decimal(d)),
    };
    let whole = |n: i64| match ty {
        S::Decimal | S::Fraction | S::Percent => exact(Dec::from_i64(n)),
        _ => Cell::Lit(Lit::Int(n, Base::of(ty))),
    };
    match value {
        AnyValue::Null => Cell::Empty,
        AnyValue::Boolean(b) => Cell::Lit(Lit::Boolean(b)),
        // A plain `Quantity` is each cell's text.
        AnyValue::String(s) if ty.is_quantity() => quantity_cell(s),
        AnyValue::StringOwned(s) if ty.is_quantity() => quantity_cell(&s),
        AnyValue::String(s) if ty == S::Color => color_cell(s),
        AnyValue::StringOwned(s) if ty == S::Color => color_cell(&s),
        AnyValue::String(s) => Cell::Lit(Lit::String(s.to_string())),
        AnyValue::StringOwned(s) => Cell::Lit(Lit::String(s.to_string())),
        AnyValue::Int8(n) => whole(n as i64),
        AnyValue::Int16(n) => whole(n as i64),
        AnyValue::Int32(n) => whole(n as i64),
        AnyValue::Int64(n) => whole(n),
        AnyValue::UInt8(n) => whole(n as i64),
        AnyValue::UInt16(n) => whole(n as i64),
        AnyValue::UInt32(n) => whole(n as i64),
        // A `u64` past an `i64` is still exact as a decimal.
        AnyValue::UInt64(n) => match i64::try_from(n) {
            Ok(n) => whole(n),
            Err(_) => Dec::new(n as i128, 0).map_or(Cell::Invalid, exact),
        },
        AnyValue::Float32(f) => Cell::Lit(Lit::Float(f as f64)),
        AnyValue::Float64(f) => Cell::Lit(Lit::Float(f)),
        AnyValue::Decimal(unscaled, _, scale) => {
            Dec::new(unscaled, scale as i32).map_or(Cell::Invalid, exact)
        }
        AnyValue::Date(days) => Cell::Lit(Lit::Date(days)),
        // The fraction of a second is kept, now that a literal can write
        // one (4.4, 4.5). A date-time is held to the microsecond (D68), so
        // a Parquet column in nanoseconds keeps what that unit reaches and
        // no more; that is the unit's own limit rather than a truncation
        // the file would hide, since what is kept is what it writes back.
        AnyValue::Datetime(n, unit, _) | AnyValue::DatetimeOwned(n, unit, _) => {
            let micros = match unit {
                TimeUnit::Nanoseconds => Some(n.div_euclid(NANOS / MICROS)),
                TimeUnit::Microseconds => Some(n),
                TimeUnit::Milliseconds => n.checked_mul(MICROS / 1_000),
            };
            match micros.filter(|m| i32::try_from(m.div_euclid(DAY * MICROS)).is_ok()) {
                Some(micros) => Cell::Lit(Lit::Datetime(micros)),
                None => Cell::Invalid,
            }
        }
        // A time of day is nanoseconds, which is what Polars holds too.
        AnyValue::Time(ns) => Cell::Lit(Lit::Clock(ns)),
        // A duration is held to the microsecond, as a date-time is.
        AnyValue::Duration(n, unit) => {
            let micros = match unit {
                TimeUnit::Nanoseconds => Some(n / (NANOS / MICROS)),
                TimeUnit::Microseconds => Some(n),
                TimeUnit::Milliseconds => n.checked_mul(MICROS / 1_000),
            };
            micros.map_or(Cell::Invalid, |m| Cell::Lit(Lit::Duration(m)))
        }
        // A `Complex` is a struct of two `Float64`s. Both parts null is a
        // null; one is not a number (D199).
        value @ (AnyValue::Struct(..) | AnyValue::StructOwned(_)) if ty == S::Complex => {
            match complex_parts(value) {
                Some((Some(re), Some(im))) => Cell::Lit(Lit::Complex(re, im)),
                Some((None, None)) => Cell::Empty,
                _ => Cell::Invalid,
            }
        }
        // A point is a struct of two to four `Float64`s. All its parts null
        // is a null; one is not a point.
        value @ (AnyValue::Struct(..) | AnyValue::StructOwned(_)) if ty.is_gps() => {
            match gps_parts(value) {
                Some(parts) if parts.iter().all(Option::is_none) => Cell::Empty,
                Some(parts) if parts.len() == ty.gps_dims() => {
                    let held: Option<Vec<f64>> = parts.into_iter().collect();
                    match held.and_then(|p| omasheet_omx::Gps::of(&p)) {
                        Some(g) => Cell::Lit(Lit::Gps(g)),
                        None => Cell::Invalid,
                    }
                }
                _ => Cell::Invalid,
            }
        }
        // A `Scientific` is a struct of `value` and `sigma`. Both null is a
        // null; one is not a number.
        value @ (AnyValue::Struct(..) | AnyValue::StructOwned(_)) if ty == S::Scientific => {
            match complex_parts(value) {
                Some((Some(v), Some(s))) if s >= 0.0 || s.is_nan() => {
                    Cell::Lit(Lit::Scientific(v, s))
                }
                Some((None, None)) => Cell::Empty,
                _ => Cell::Invalid,
            }
        }
        // A `Quantity` of a named kind is a struct of `value` and `sigma`,
        // as a `Scientific` is: the column's unit is not a part of it.
        value @ (AnyValue::Struct(..) | AnyValue::StructOwned(_)) if ty.is_quantity() => {
            match complex_parts(value) {
                Some((Some(v), Some(s))) if s >= 0.0 || s.is_nan() => {
                    Cell::Lit(Lit::Scientific(v, s))
                }
                Some((None, None)) => Cell::Empty,
                _ => Cell::Invalid,
            }
        }
        // Anything else is held as Polars shows it.
        other => Cell::Lit(Lit::String(other.to_string())),
    }
}

/// The type a column of this dtype is read as when the file's metadata
/// gives it the kind `kind`, `Mass`, `Mass[g]` or `Quantity`; `None` where
/// the dtype is not what that kind is written as: numbers (a `double`, or a
/// struct of `value` and `sigma`) for a named kind, text for `Quantity`.
pub fn quantity_kind(dtype: &DataType, kind: &str) -> Option<S> {
    let id = QId::from_name(kind.split('[').next().unwrap_or(kind).trim())?;
    let fits = match (id.named(), dtype) {
        (None, d) => *d == DataType::String,
        (Some(_), d) => matches!(d, DataType::Float32 | DataType::Float64) || is_uncertain(d),
    };
    fits.then_some(S::Quantity(id))
}

/// The unit in the brackets of a kind, `g` of `Mass[g]`, with any number
/// format after a `;` left on.
pub fn kind_unit(kind: &str) -> Option<&str> {
    let (_, rest) = kind.split_once('[')?;
    rest.strip_suffix(']')
}

/// A quantity written as text, `5kg`, or with an uncertainty,
/// `10.5 ± 0.3kg`, as the three parts of a `Lit::Quantity`.
pub fn quantity_of_text(text: &str) -> Option<(f64, f64, siquant::Unit)> {
    use omasheet_omx::convert::parse_literal_with;
    let text = text.trim();
    if let Some((value, rest)) = text.split_once('±') {
        let (value, number, unit) = split_uncertain(value, rest);
        let unit = siquant::Unit::parse(unit, siquant::Scope::Any).ok()?;
        return Some((value.parse().ok()?, number.parse().ok()?, unit));
    }
    match parse_literal_with(text, true)? {
        Lit::Quantity(v, s, u) => Some((v, s, u)),
        _ => None,
    }
}

/// `10.5 ± 0.3kg` as `10.5`, `0.3` and `kg`: the unit follows the longest
/// number there is at the head of what follows the `±`.
pub fn split_uncertain<'a>(value: &'a str, rest: &'a str) -> (&'a str, &'a str, &'a str) {
    let (value, rest) = (value.trim(), rest.trim());
    let number = (1..=rest.len())
        .rev()
        .filter(|n| rest.is_char_boundary(*n))
        .find(|n| {
            let head = &rest[..*n];
            head.chars()
                .all(|c| c.is_ascii_digit() || ".eE+-".contains(c))
                && head.parse::<f64>().is_ok()
        })
        .unwrap_or(0);
    (value, &rest[..number], &rest[number..])
}

fn quantity_cell(text: &str) -> Cell {
    match quantity_of_text(text) {
        Some((v, s, u)) => Cell::Lit(Lit::Quantity(v, s, u)),
        None => Cell::Invalid,
    }
}

/// The Polars dtype an omasheet type is held as, with the scale an exact
/// number is held at. A percentage and a fraction are an exact number in a
/// dress rather than a dtype of their own (D69), so each is the decimal its
/// values are and [`cell_of`] puts the dress back on. A web address, an email
/// address and a UUID are text in a dress the same way. `None` only for a
/// column of anything, which no one dtype holds.
pub fn dtype(ty: S, scale: u32) -> Option<DataType> {
    Some(match ty {
        // A whole number in any base is the same `Int64`; the base is the
        // column's, from its type.
        S::Int | S::Hex | S::Rgb | S::Octal | S::Binary => DataType::Int64,
        S::Decimal | S::Fraction | S::Percent => decimal(scale),
        S::Float => DataType::Float64,
        S::Complex => complex_dtype(),
        S::Gps | S::GpsZ | S::GpsZm => gps_dtype(ty.gps_dims()),
        S::Scientific => uncertain_dtype(),
        S::String | S::Url | S::Email | S::Uuid | S::Color => DataType::String,
        S::Boolean => DataType::Boolean,
        S::Date => DataType::Date,
        S::Clock => DataType::Time,
        S::Datetime => DataType::Datetime(TimeUnit::Microseconds, None),
        S::Duration => DataType::Duration(TimeUnit::Microseconds),
        // A quantity has no dtype of its own yet.
        S::Quantity(_) => return None,
        S::Any => return None,
    })
}

/// The dtype a `Complex` is stored as: a struct of two `Float64`s, `re` and
/// `im`, which is all of Polars that holds one (D195).
pub fn complex_dtype() -> DataType {
    DataType::Struct(vec![
        Field::new("re".into(), DataType::Float64),
        Field::new("im".into(), DataType::Float64),
    ])
}

/// The dtype a point of `dims` parts is held as: GeoArrow's native point,
/// a struct of `Float64`s, `x` the longitude, `y` the latitude, `z` the
/// altitude in metres and `m` the measure.
pub fn gps_dtype(dims: usize) -> DataType {
    DataType::Struct(
        ["x", "y", "z", "m"]
            .iter()
            .take(dims.clamp(2, 4))
            .map(|n| Field::new((*n).into(), DataType::Float64))
            .collect(),
    )
}

/// How many parts the point is that a dtype holds, 2, 3 or 4, if it is one
/// of the structs of [`gps_dtype`].
pub fn gps_dims(dtype: &DataType) -> Option<usize> {
    (2..=4).find(|n| *dtype == gps_dtype(*n))
}

/// The parts of one value of a [`gps_dtype`] column, longitude first, each
/// `None` where it is null. `None` if the value is not such a struct.
pub fn gps_parts(value: AnyValue<'_>) -> Option<Vec<Option<f64>>> {
    let AnyValue::StructOwned(parts) = value.into_static() else {
        return None;
    };
    parts
        .0
        .iter()
        .map(|v| match v {
            AnyValue::Float64(x) => Some(Some(*x)),
            AnyValue::Null => Some(None),
            _ => None,
        })
        .collect()
}

/// The dtype a `Scientific` is stored as: a struct of two `Float64`s, `value`
/// and `sigma`.
pub fn uncertain_dtype() -> DataType {
    DataType::Struct(vec![
        Field::new("value".into(), DataType::Float64),
        Field::new("sigma".into(), DataType::Float64),
    ])
}

/// Whether a dtype is exactly the struct a `Scientific` is stored as.
pub fn is_uncertain(dtype: &DataType) -> bool {
    *dtype == uncertain_dtype()
}

/// A `Scientific` column, or one of quantities in one unit, as a struct of
/// `value` and `sigma`, which is what Parquet holds and what a lowered
/// operation is read from (widen-polars-lowering D-W4, D-W5). An exact number
/// among the cells has an uncertainty of nought, as the writer reads it;
/// `None` for a value that is neither a number nor empty. The caller has
/// checked that every quantity is in the column's unit.
pub fn uncertain_column(name: &str, values: &[Value]) -> Option<PlColumn> {
    let part = |pick: fn((f64, f64)) -> f64, field: &str| -> Option<Series> {
        let parts: Option<Vec<Option<f64>>> = values
            .iter()
            .map(|v| match v {
                Value::Scientific(x, s) => Some(Some(pick((*x, *s)))),
                Value::Float(f) => Some(Some(pick((*f, 0.0)))),
                Value::Quantity(q) => Some(Some(pick((q.value(), q.sigma())))),
                Value::Null => Some(None),
                Value::Int(n, _) => Some(Some(pick((*n as f64, 0.0)))),
                Value::Decimal(d) => Some(Some(pick((d.to_f64(), 0.0)))),
                _ => None,
            })
            .collect();
        Some(Series::new(field.into(), parts?))
    };
    let (value, sigma) = (part(|p| p.0, "value")?, part(|p| p.1, "sigma")?);
    let name: PlSmallStr = name.into();
    Some(
        StructChunked::from_series(name, values.len(), [value, sigma].iter())
            .ok()?
            .into_series()
            .into_column(),
    )
}

/// The dtype of a quantity inside a plan: the two fields of a `Scientific`
/// and a third, so that nothing that does not know about units takes it for
/// one. Only `lower` makes or reads it; the unit is the `Out`'s.
pub fn quantity_dtype() -> DataType {
    DataType::Struct(vec![
        Field::new("value".into(), DataType::Float64),
        Field::new("sigma".into(), DataType::Float64),
        Field::new("quantity".into(), DataType::Boolean),
    ])
}

/// The two parts of one value of a [`complex_dtype`] column (`re` and `im`)
/// or of an [`uncertain_dtype`] one (`value` and `sigma`), each `None`
/// where it is null. `None` if the value is not such a struct.
pub fn complex_parts(value: AnyValue<'_>) -> Option<(Option<f64>, Option<f64>)> {
    let AnyValue::StructOwned(parts) = value.into_static() else {
        return None;
    };
    let part = |v: &AnyValue<'_>| match v {
        AnyValue::Float64(f) => Some(Some(*f)),
        AnyValue::Null => Some(None),
        _ => None,
    };
    match parts.0.as_slice() {
        [re, im] => Some((part(re)?, part(im)?)),
        _ => None,
    }
}

/// Whether a dtype is exactly the struct a `Complex` is stored as: `re`
/// then `im`, both `Float64`, and nothing else (D199).
pub fn is_complex(dtype: &DataType) -> bool {
    *dtype == complex_dtype()
}

/// `Decimal(38, scale)`: the dtype a `Dec` is, since a `Dec` was built to be
/// one. The precision is always the full 38, which is what a Parquet write
/// and the schema in the text agree on (D72a).
pub fn decimal(scale: u32) -> DataType {
    DataType::Decimal(MAX_PRECISION as usize, scale as usize)
}

/// A column's calculated values as the Polars column its type names, or
/// `None` where a value does not fit that type.
///
/// The twin of [`cell_of`], and the lossless one: where
/// `omasheet-interop`'s Parquet writer puts a null in place of a value too
/// wide for the column and says so as a loss, this gives nothing at all.
/// Its caller is deciding whether to lower a calculation, and a calculation
/// that would quietly drop a value is one to leave on the engine.
pub fn column_of(name: &str, ty: S, values: &[Value]) -> Option<PlColumn> {
    let name: PlSmallStr = name.into();
    let exact = |v: &Value| match v {
        Value::Int(n, _) => Some(Dec::from_i64(*n)),
        Value::Decimal(d) => Some(*d),
        _ => None,
    };
    // Every value or none of it: `collect` over an `Option` stops at the
    // first value the type has no room for.
    let all = |f: &dyn Fn(&Value) -> Option<Option<i64>>| -> Option<Vec<Option<i64>>> {
        values.iter().map(f).collect()
    };
    let null = |v: &Value| matches!(v, Value::Null);
    // The column as a `Decimal(38, s)`, `pick` saying which values it is
    // willing to read: one scale for the whole column, as a Polars decimal
    // has, which is the widest any value needs. A value that cannot be
    // written at that scale is not written at all, so the column is
    // declined.
    let decimals = |name: PlSmallStr, pick: &dyn Fn(&Value) -> Option<Dec>| -> Option<Series> {
        // A Polars decimal names a scale of `0..=38` and no other, so a
        // value whose point sits outside that is one this column cannot
        // hold: the scale is clamped, and the rescale below then declines.
        let scale = values
            .iter()
            .filter_map(pick)
            .map(|d| d.scale())
            .max()
            .unwrap_or(0)
            .clamp(0, MAX_PRECISION as i32);
        let digits: Vec<Option<i128>> = values
            .iter()
            .map(|v| match v {
                v if null(v) => Some(None),
                v => {
                    let d = pick(v)?;
                    let at = d.rescale(scale)?;
                    // A value rounded away to nothing is a value lost, and
                    // this column is the lossless one.
                    if at.is_zero() && !d.is_zero() {
                        return None;
                    }
                    Some(Some(at.unscaled()))
                }
            })
            .collect::<Option<_>>()?;
        // The values are unscaled digits already, so the series is built as
        // a decimal rather than cast to one: casting an integer to a
        // decimal scales it, which is not what these are.
        let ca: Int128Chunked = digits.into_iter().collect_ca(name);
        Some(
            ca.into_decimal_unchecked(MAX_PRECISION as usize, scale as usize)
                .into_series(),
        )
    };
    let series = match ty {
        S::Int | S::Hex | S::Rgb | S::Octal | S::Binary => Series::new(
            name,
            all(&|v| match v {
                Value::Int(n, _) => Some(Some(*n)),
                v if null(v) => Some(None),
                _ => None,
            })?,
        ),
        // A column of a percentage and a bare number is a `Decimal`
        // (`S::wider`), so a percentage is read as the plain number it holds.
        S::Decimal => decimals(name.clone(), &|v| match v {
            Value::Percent(d) => Some(*d),
            other => exact(other),
        })?,
        // A percentage and a fraction are an exact number in a dress, and
        // the dress is display (D69): `cell_of` puts it back on from the
        // column's own type, which is what a table's column declared as one
        // already relies on. So such a column is held as the
        // `Decimal(38, s)` its values already are. Only the matching dress
        // is read — a bare number among them would come back wearing one,
        // which is not what the sheet of text says.
        S::Percent => decimals(name.clone(), &|v| match v {
            Value::Percent(d) => Some(*d),
            _ => None,
        })?,
        // A rational is not a Polars dtype: a column of them is the
        // engine's, never lowered.
        S::Fraction => return None,
        S::Float => {
            let v: Vec<Option<f64>> = values
                .iter()
                .map(|v| match v {
                    Value::Float(f) => Some(Some(*f)),
                    v if null(v) => Some(None),
                    _ => None,
                })
                .collect::<Option<_>>()?;
            Series::new(name, v)
        }
        S::String | S::Url | S::Email | S::Uuid => {
            let v: Vec<Option<&str>> = values
                .iter()
                .map(|v| match v {
                    Value::String(s, _) => Some(Some(&**s)),
                    v if null(v) => Some(None),
                    _ => None,
                })
                .collect::<Option<_>>()?;
            Series::new(name, v)
        }
        S::Boolean => {
            let v: Vec<Option<bool>> = values
                .iter()
                .map(|v| match v {
                    Value::Boolean(b) => Some(Some(*b)),
                    v if null(v) => Some(None),
                    _ => None,
                })
                .collect::<Option<_>>()?;
            Series::new(name, v)
        }
        S::Date => {
            let v: Vec<Option<i32>> = values
                .iter()
                .map(|v| match v {
                    Value::Date(d) => Some(Some(*d)),
                    v if null(v) => Some(None),
                    _ => None,
                })
                .collect::<Option<_>>()?;
            Series::new(name, v).cast(&DataType::Date).ok()?
        }
        // A `Time` and a `Datetime` are held in the units Polars holds them
        // in, so neither is scaled on the way across.
        S::Clock => Series::new(
            name,
            all(&|v| match v {
                Value::Clock(ns) => Some(Some(*ns)),
                v if null(v) => Some(None),
                _ => None,
            })?,
        )
        .cast(&DataType::Time)
        .ok()?,
        S::Datetime => Series::new(
            name,
            all(&|v| match v {
                Value::Datetime(us, None) => Some(Some(*us)),
                v if null(v) => Some(None),
                _ => None,
            })?,
        )
        .cast(&DataType::Datetime(TimeUnit::Microseconds, None))
        .ok()?,
        S::Duration => Series::new(
            name,
            all(&|v| match v {
                Value::Duration(us) => Some(Some(*us)),
                v if null(v) => Some(None),
                _ => None,
            })?,
        )
        .cast(&DataType::Duration(TimeUnit::Microseconds))
        .ok()?,
        // Polars has no arithmetic for a struct, so a `Complex` column is
        // the engine's to calculate and is never handed over (D200).
        S::Complex => return None,
        // Nor for a point, a struct of floats.
        S::Gps | S::GpsZ | S::GpsZm => return None,
        // Nor for a color, which Polars knows only as text.
        S::Color => return None,
        // Nor for a `Scientific`, nor for a quantity.
        S::Scientific | S::Quantity(_) => return None,
        // A column of anything: there is no one dtype to hold it as.
        S::Any => return None,
    };
    Some(series.into_column())
}

/// A column that declares a zone, as Polars holds one: the instants, with
/// the zone on the dtype. `None` for a value that is not a date-time in a
/// zone, or a zone Polars has no name for.
pub fn zoned_column(name: &str, zone: &str, values: &[Value]) -> Option<PlColumn> {
    let instants: Vec<Option<i64>> = values
        .iter()
        .map(|v| match v {
            Value::Datetime(_, Some(z)) => Some(Some(z.utc)),
            Value::Null => Some(None),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let tz = TimeZone::opt_try_new(Some(zone)).ok()?;
    Series::new(name.into(), instants)
        .cast(&DataType::Datetime(TimeUnit::Microseconds, tz))
        .ok()
        .map(Series::into_column)
}

/// A point as Well-Known Binary, little-endian, the way GeoParquet holds
/// one: `Point`, `Point Z` or `Point ZM` by its parts.
pub fn point_wkb(g: &omasheet_omx::Gps) -> Vec<u8> {
    let kind: u32 = match g.dims() {
        2 => 1,
        3 => 1001,
        _ => 3001,
    };
    let mut out = vec![1u8];
    out.extend(kind.to_le_bytes());
    for part in g.parts() {
        out.extend(part.to_le_bytes());
    }
    out
}

/// The point that Well-Known Binary holds, of either byte order, ISO or the
/// older Z flag: `None` for what is not a point of two, three or four parts,
/// a measure alone (`Point M`) included, or is not in range.
pub fn wkb_point(bytes: &[u8]) -> Option<omasheet_omx::Gps> {
    let (&order, rest) = bytes.split_first()?;
    let little = match order {
        1 => true,
        0 => false,
        _ => return None,
    };
    let word = |at: usize| -> Option<[u8; 4]> { rest.get(at..at + 4)?.try_into().ok() };
    let kind = if little {
        u32::from_le_bytes(word(0)?)
    } else {
        u32::from_be_bytes(word(0)?)
    };
    let dims = match kind {
        1 => 2,
        1001 | 0x8000_0001 => 3,
        3001 | 0xC000_0001 => 4,
        _ => return None,
    };
    let parts: Option<Vec<f64>> = (0..dims)
        .map(|i| {
            let at = 4 + 8 * i;
            let raw: [u8; 8] = rest.get(at..at + 8)?.try_into().ok()?;
            Some(if little {
                f64::from_le_bytes(raw)
            } else {
                f64::from_be_bytes(raw)
            })
        })
        .collect();
    if rest.len() != 4 + 8 * dims {
        return None;
    }
    omasheet_omx::Gps::of(&parts?)
}

/// The `geo` metadata of a GeoParquet file whose geometry columns are the
/// point columns named, each with its number of parts: the first is the
/// primary geometry. The CRS is left out, which GeoParquet takes as
/// OGC:CRS84, longitude then latitude on WGS84.
pub fn geo_metadata(columns: &[(String, usize)]) -> Option<String> {
    let (primary, _) = columns.first()?;
    let mut map = serde_json::Map::new();
    for (name, dims) in columns {
        let kind = match dims {
            2 => "Point",
            3 => "Point Z",
            _ => "Point ZM",
        };
        map.insert(
            name.clone(),
            serde_json::json!({"encoding": "WKB", "geometry_types": [kind]}),
        );
    }
    Some(
        serde_json::json!({"version": "1.1.0", "primary_column": primary, "columns": map})
            .to_string(),
    )
}

/// The geometry columns a `geo` metadata value names, each with its encoding
/// and, where it names one geometry type that is a point, its number of
/// parts.
pub fn geo_columns(json: &str) -> Vec<(String, String, Option<usize>)> {
    let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return Vec::new();
    };
    let Some(serde_json::Value::Object(columns)) = root.get("columns") else {
        return Vec::new();
    };
    columns
        .iter()
        .map(|(name, meta)| {
            let encoding = meta["encoding"].as_str().unwrap_or("").to_string();
            let types = meta["geometry_types"].as_array();
            let dims = types
                .filter(|t| t.len() == 1)
                .and_then(|t| t[0].as_str())
                .and_then(|t| match t {
                    "Point" => Some(2),
                    "Point Z" => Some(3),
                    "Point ZM" => Some(4),
                    _ => None,
                });
            (name.clone(), encoding, dims)
        })
        .collect()
}

/// A column of Well-Known Binary points as the struct of floats a point is
/// held as in [`gps_dtype`], of the most parts any point of it has, or `None`
/// where it is not binary or holds what is not a point.
pub fn points_from_wkb(column: &Series) -> Option<Series> {
    let binary = column.binary().ok()?;
    let points: Vec<Option<omasheet_omx::Gps>> = binary
        .iter()
        .map(|b| match b {
            None => Some(None),
            Some(b) => wkb_point(b).map(Some),
        })
        .collect::<Option<_>>()?;
    let dims = points.iter().flatten().map(|g| g.dims()).max().unwrap_or(2);
    // A column has one type: its points all have the same parts.
    if points.iter().flatten().any(|g| g.dims() != dims) {
        return None;
    }
    let part = |i: usize, name: &str| {
        let v: Vec<Option<f64>> = points.iter().map(|g| g.map(|g| g.parts()[i])).collect();
        Series::new(name.into(), v)
    };
    let parts: Vec<Series> = ["x", "y", "z", "m"]
        .iter()
        .take(dims)
        .enumerate()
        .map(|(i, n)| part(i, n))
        .collect();
    StructChunked::from_series(column.name().clone(), column.len(), parts.iter())
        .ok()
        .map(|s| s.into_series())
}

/// The Well-Known Binary of a column of points held as in [`gps_dtype`].
pub fn points_to_wkb(column: &Series) -> Option<Series> {
    let strukt = column.struct_().ok()?;
    let fields = strukt.fields_as_series();
    let parts: Vec<Vec<Option<f64>>> = fields
        .iter()
        .map(|f| f.f64().ok().map(|c| c.iter().collect::<Vec<_>>()))
        .collect::<Option<_>>()?;
    let rows: Vec<Option<Vec<u8>>> = (0..column.len())
        .map(|i| {
            let row: Option<Vec<f64>> = parts.iter().map(|p| p[i]).collect();
            row.and_then(|r: Vec<f64>| omasheet_omx::Gps::of(&r)).map(|g| point_wkb(&g))
        })
        .collect();
    let ca: BinaryChunked = rows
        .iter()
        .map(|r| r.as_deref())
        .collect_ca(column.name().clone());
    Some(ca.into_series())
}
