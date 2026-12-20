// Copyright (c) 2026 Stephen Roe

//! What a filter lowers and a computed column does not yet: a test is only
//! true or false, so how a value would be shown does not come into it.
//!
//! Each is Polars' own expression, so that a filter answers as Polars does.
//! Where Polars would answer what omasheet calls an error — a negative under
//! `sqrt`, text that is no number — the pass is not believed or fails, and
//! the rows are worked out one at a time, which says why.

use super::{Cx, Out, exact_scale, inner, is_float};
use crate::dtype::{decimal, gps_dims};
use omasheet_omx::ast::{BinOp, Lit, UnOp};
use omasheet_omx::funcs::MathFn;
use omasheet_omx::ir::{Func, Ir, Node};
use omasheet_omx::types::S;
use polars::prelude::*;
use siquant::Unit;

/// What lowering a filter has and lowering a column has not.
pub struct Filtering<'a> {
    /// The day `today()` is.
    pub today: i32,
    /// The type of a column of the sheet.
    pub kind: &'a dyn Fn(usize) -> S,
}

/// A value written as text the way omasheet writes it, of a column or a
/// written text whose form the plan can tell: a `Percent` column is a
/// decimal to Polars, and a `Float` is left to the engine.
fn text(node: &Node, cx: &Cx) -> Option<Out> {
    match &node.kind {
        Ir::Lit(Lit::String(_)) => inner(node, cx),
        Ir::RowCol { depth: 0, col } => {
            let kind = (cx.filtering.as_ref()?.kind)(*col);
            if !(kind.is_int()
                || matches!(
                    kind,
                    S::String | S::Decimal | S::Boolean | S::Date | S::Datetime | S::Clock
                ))
            {
                return None;
            }
            let out = inner(node, cx)?;
            // A cast of a time drops the fraction of its second.
            let written = match out.dtype {
                DataType::Time => out.expr.clone().dt().to_string("%H:%M:%S%.f"),
                _ => out.expr.clone().cast(DataType::String),
            };
            let cut = |e: Expr, pattern: &str, with: &str| {
                e.str().replace(lit(pattern), lit(with), false)
            };
            // Zeros that say nothing are not written: `1.50` is `1.5`, and
            // a time on the minute has no seconds.
            let expr = match out.dtype {
                DataType::Decimal(_, s) if s > 0 => cut(
                    cut(written, r"(\.\d*?)0+$", "${1}"),
                    r"\.$",
                    "",
                ),
                DataType::Datetime(..) | DataType::Time => cut(
                    cut(
                        cut(cut(written, " ", "T"), r"(\.\d*?)0+$", "${1}"),
                        r"\.$",
                        "",
                    ),
                    r"(:\d\d):00$",
                    "${1}",
                ),
                _ => written,
            };
            Out::new(expr, DataType::String)
        }
        _ => None,
    }
}

/// The calls a filter lowers besides those of any expression.
pub fn call(func: Func, args: &[Node], cx: &Cx) -> Option<Out> {
    let filtering = cx.filtering.as_ref()?;
    match func {
        Func::Today => {
            let day = Scalar::new(DataType::Date, AnyValue::Date(filtering.today));
            return Out::new(lit(day), DataType::Date);
        }
        // `concat` and a template string.
        Func::Interpolate => {
            let mut parts = args.iter().map(|a| text(a, cx));
            let first = parts.next()??;
            let whole = parts.try_fold(first.expr, |all, part| Some(all + part?.expr))?;
            return Out::new(whole, DataType::String);
        }
        // How many pieces a text splits into.
        Func::Len | Func::Count => {
            let [arg] = args else {
                return None;
            };
            let Ir::Call(Func::Split, parts) = &arg.kind else {
                return None;
            };
            let [whole, by] = parts.as_slice() else {
                return None;
            };
            let Ir::Lit(Lit::String(by)) = &by.kind else {
                return None;
            };
            let whole = inner(whole, cx)?;
            if whole.dtype != DataType::String || by.is_empty() {
                return None;
            }
            let pieces = whole.expr.str().split(lit(by.clone())).list().len();
            return Out::new(pieces.cast(DataType::Int64), DataType::Int64);
        }
        Func::RoundDigits => {
            let [x, places] = args else {
                return None;
            };
            let Ir::Lit(Lit::Int(places, _)) = places.kind else {
                return None;
            };
            let places = u32::try_from(places).ok()?;
            let x = inner(x, cx)?;
            return match exact_scale(&x.dtype) {
                Some(0) => Some(x),
                Some(_) => Out::new(x.expr.round(places, RoundMode::HalfToEven), x.dtype),
                None if is_float(&x.dtype) => {
                    Out::new(x.expr.round(places, RoundMode::HalfToEven), x.dtype)
                }
                None => None,
            };
        }
        _ => {}
    }
    let [arg] = args else {
        return None;
    };
    if let Func::To(S::String) = func {
        return text(arg, cx);
    }
    let out = inner(arg, cx)?;
    if out.unit.is_some() {
        return None;
    }
    let exact = exact_scale(&out.dtype);
    let number = is_float(&out.dtype) || exact.is_some();
    match func {
        Func::Math(m) if number && !m.gives_angle() => math(m, out, cx),
        Func::To(to) if to.is_int() || matches!(to, S::Float | S::Percent) => {
            let text = out.dtype == DataType::String;
            if !(number || text || out.dtype == DataType::Boolean) {
                return None;
            }
            let dtype = match to {
                S::Float => DataType::Float64,
                S::Percent => decimal(18),
                _ => DataType::Int64,
            };
            // Towards zero, which a cast of a decimal would not be.
            let value = if dtype == DataType::Int64 && number {
                truncated(out.expr, exact)
            } else {
                out.expr
            };
            // Strict: text that is no number fails the pass.
            Out::new(value.strict_cast(dtype.clone()), dtype)
        }
        // The next number; the next text is the engine's.
        Func::Succ if number => {
            let one = Out::new(lit(1i64), DataType::Int64)?;
            super::binary(BinOp::Add, out, one, cx)
        }
        Func::EndOfMonth if out.dtype == DataType::Date => {
            Out::new(out.expr.dt().month_end(), DataType::Date)
        }
        Func::StartOfMonth if out.dtype == DataType::Date => {
            Out::new(out.expr.dt().month_start(), DataType::Date)
        }
        Func::GpsM if gps_dims(&out.dtype) == Some(4) => part_of_point(out, "m", cx),
        _ => None,
    }
}

/// A number with what is after its point cut off.
fn truncated(x: Expr, exact: Option<u32>) -> Expr {
    if exact == Some(0) {
        return x;
    }
    when(x.clone().lt(lit(0)))
        .then(x.clone().ceil())
        .otherwise(x.floor())
}

/// A function of one number, as Polars has it.
fn math(m: MathFn, out: Out, cx: &Cx) -> Option<Out> {
    let exact = exact_scale(&out.dtype);
    let x = out.expr.clone();
    // What keeps an exact number exact.
    let kept = |e: Expr| Out::new(e, out.dtype.clone());
    match m {
        MathFn::Abs => return kept(x.abs()),
        MathFn::Sign => return kept(x.sign()),
        MathFn::Floor | MathFn::Ceil | MathFn::Round | MathFn::RoundTiesAway => {
            if exact == Some(0) {
                return Some(out);
            }
            return kept(match m {
                MathFn::Floor => x.floor(),
                MathFn::Ceil => x.ceil(),
                MathFn::Round => x.round(0, RoundMode::HalfToEven),
                _ => x.round(0, RoundMode::HalfAwayFromZero),
            });
        }
        _ => {}
    }
    let x = x.cast(DataType::Float64);
    // Outside its real domain omasheet's answer is a `Complex`.
    let outside = match m {
        MathFn::Sqrt | MathFn::Ln | MathFn::Log10 | MathFn::Log2 => Some(x.clone().lt(lit(0.0))),
        MathFn::Arccosh => Some(x.clone().lt(lit(1.0))),
        MathFn::Arctanh => Some(x.clone().abs().gt(lit(1.0))),
        _ => None,
    };
    if let Some(outside) = outside {
        cx.risks.borrow_mut().push(outside);
    }
    let value = match m {
        MathFn::Sqrt => x.sqrt(),
        MathFn::Exp => x.exp(),
        MathFn::Ln => x.log(lit(std::f64::consts::E)),
        MathFn::Log10 => x.log(lit(10.0)),
        MathFn::Log2 => x.log(lit(2.0)),
        MathFn::Sin => x.sin(),
        MathFn::Cos => x.cos(),
        MathFn::Tan => x.tan(),
        MathFn::Sinh => x.sinh(),
        MathFn::Cosh => x.cosh(),
        MathFn::Tanh => x.tanh(),
        MathFn::Arcsinh => x.arcsinh(),
        MathFn::Arccosh => x.arccosh(),
        MathFn::Arctanh => x.arctanh(),
        MathFn::Radians => x.radians(),
        MathFn::Degrees => x.degrees(),
        _ => return None,
    };
    Out::new(value, DataType::Float64)
}

/// A field of a point, the engine's where a point is there and it is not.
fn part_of_point(point: Out, field: &str, cx: &Cx) -> Option<Out> {
    let value = point.expr.clone().struct_().field_by_name(field);
    if matches!(field, "z" | "m") {
        let x = point.expr.struct_().field_by_name("x");
        cx.risks
            .borrow_mut()
            .push(x.is_not_null().and(value.clone().is_null()));
    }
    Out::new(value, DataType::Float64)
}

/// A comparison only a filter lowers: of a quantity a function gives — a
/// point's latitude or altitude, an inverse sine — with one written out,
/// `p.lon() > -1.3°`, or of a `Float` with a decimal written out.
pub fn compare_written(op: BinOp, l: &Node, r: &Node, cx: &Cx) -> Option<Out> {
    if !matches!(
        op,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge
    ) {
        return None;
    }
    // A quantity written out, as a number of `unit`.
    let written = |node: &Node, unit: &Unit| {
        let (node, sign) = match &node.kind {
            Ir::Unary(UnOp::Neg, operand) => (&**operand, -1.0),
            _ => (node, 1.0),
        };
        let Ir::Lit(Lit::Quantity(value, sigma, given)) = &node.kind else {
            return None;
        };
        let number = converted(lit(sign * value), given, unit)?;
        (*sigma == 0.0).then(|| Out::new(number, DataType::Float64))?
    };
    // A `Float` beside a decimal written out, `*.exp() > 1.5`: both `f64`.
    let decimal = |node: &Node| match &node.kind {
        Ir::Lit(Lit::Decimal(d) | Lit::Percent(d)) => {
            Out::new(lit(d.to_f64()), DataType::Float64)
        }
        _ => None,
    };
    for (one, other, turned) in [(l, r, false), (r, l, true)] {
        if let Some(number) = decimal(other) {
            let out = inner(one, cx)?;
            if is_float(&out.dtype) {
                return match turned {
                    false => super::compare(op, out, number),
                    true => super::compare(op, number, out),
                };
            }
        }
    }
    match (measured(l, cx), measured(r, cx)) {
        (Some((a, unit)), None) => super::compare(op, a, written(r, &unit)?),
        (None, Some((b, unit))) => super::compare(op, written(l, &unit)?, b),
        _ => None,
    }
}

/// A number of one unit as one of another of the same dimension.
fn converted(x: Expr, from: &Unit, to: &Unit) -> Option<Expr> {
    if from.to_string() == to.to_string() {
        return Some(x);
    }
    let plain = |u: &Unit| !u.is_affine() && !u.is_scale();
    (plain(from) && plain(to) && from.dims() == to.dims())
        .then(|| x * lit(from.factor()) / lit(to.factor()))
}

/// A quantity a function gives: its number, and the unit that is in.
fn measured(node: &Node, cx: &Cx) -> Option<(Out, Unit)> {
    let Ir::Call(func, args) = &node.kind else {
        return None;
    };
    let unit = |name: &str| Unit::parse(name, siquant::Scope::Live).ok();
    let arg = || inner(args.first()?, cx);
    match func {
        Func::Lat | Func::Lon | Func::Alt => {
            let (field, held, dims) = match func {
                Func::Lat => ("y", "°", 2),
                Func::Lon => ("x", "°", 2),
                _ => ("z", "m", 3),
            };
            let point = arg()?;
            (gps_dims(&point.dtype)? >= dims).then_some(())?;
            Some((part_of_point(point, field, cx)?, unit(held)?))
        }
        // The inverse of `sin`, `cos` and `tan`: an angle in radians.
        Func::Math(m) if m.gives_angle() => {
            let out = arg()?;
            if out.unit.is_some() || !(is_float(&out.dtype) || exact_scale(&out.dtype).is_some()) {
                return None;
            }
            let x = out.expr.cast(DataType::Float64);
            if matches!(m, MathFn::Arcsin | MathFn::Arccos) {
                cx.risks.borrow_mut().push(x.clone().abs().gt(lit(1.0)));
            }
            let angle = match m {
                MathFn::Arcsin => x.arcsin(),
                MathFn::Arccos => x.arccos(),
                _ => x.arctan(),
            };
            Some((Out::new(angle, DataType::Float64)?, unit("rad")?))
        }
        // `.to('°')` of any of these.
        Func::ToUnit => {
            let [of, to] = args.as_slice() else {
                return None;
            };
            let Ir::Lit(Lit::String(to)) = &to.kind else {
                return None;
            };
            let (value, from) = measured(of, cx)?;
            let to = unit(to)?;
            let number = converted(value.expr, &from, &to)?;
            Some((Out::new(number, DataType::Float64)?, to))
        }
        _ => None,
    }
}
