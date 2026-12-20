// Copyright (c) 2026 Stephen Roe

//! An omasheet expression as a Polars one, or nothing at all.
//!
//! This is the second of the two gates a column passes to be calculated in
//! one step rather than row by row (D66). The first is
//! [`omasheet_omx::check::Column::elementwise`], which says every reference
//! the formula makes reaches the row it is evaluated for. This says Polars
//! has the same answer for every part of it.
//!
//! [`expr`] is total: an expression it does not handle is declined, never
//! approximated. Everything it declines the engine calculates as it always
//! did, so a gap here costs speed and never an answer — which is why the
//! set it handles is small and grows only against a test that the two paths
//! agree.
//!
//! What it does not handle, on purpose rather than for want of writing:
//!
//! - **A column of no one type** (widen-polars-lowering D-W1, D-W2). A plan
//!   is over columns whose type the checker knows, declared or inferred from
//!   all of their cells, which `plan_column` reads in. A `Fraction` is
//!   arbitrary precision and not a `Decimal(38, s)`, and anything typed `Any`
//!   (a column of mixed types) has no type to choose a lowering by, so a
//!   plan over either is the engine's. So is a value that is a vector, a
//!   sheet or a row.
//! - **A quotient past 21 places, and a mean that Polars gives as `f64`**
//!   (D72). A Polars quotient has `max(x, y) + 4` digits after the point and
//!   cannot be given more than 21, where `Dec` is only equal to itself down to
//!   30; and a Polars mean over a decimal column comes back `f64`. Within
//!   that a quotient is lowered by `settle`, and over floating-point numbers
//!   a quotient by `arith` and a mean by its `sum` and its `count` (D72b).
//! - **A percentage literal or a fraction literal**, which are an exact
//!   number in a dress rather than a dtype (D69). A `Percent` column is
//!   lowered as the `Decimal` it holds (D69a), and so is a column of a
//!   percentage and a bare number, which is a `Decimal`; what is declined is
//!   a `Lit::Percent` or percent constant met in the expression itself, which
//!   `widen-polars-lowering` takes up (D-W3).
//! - **A quantity or an uncertain value in arithmetic.** The unit and the
//!   propagated uncertainty are the engine's own; `widen-polars-lowering`
//!   takes these up (D-W4, D-W5).
//! - **Dates and times in arithmetic.** A whole number beside one counts
//!   days, or seconds, which is a scaling per type rather than an addition.
//!   The two are compared, though, both sides being whole numbers of the
//!   same unit.
//! - **Most calls.** [`call`] says which are here and why the rest are not;
//!   the short of it is that a conversion, a rounding and a zone are
//!   omasheet's own rules rather than Polars'. A filter lowers many more
//!   ([`filter`]), where only the truth of a test is kept.

mod filter;
pub use filter::Filtering;

use crate::Value;
use crate::dtype::{decimal, is_uncertain, quantity_dtype, type_of, uncertain_dtype};
use omasheet_omx::ast::{BinOp, Lit, UnOp};
use omasheet_omx::decimal::MAX_PRECISION;
use omasheet_omx::ir::{Func, Ir, Node, Spec, Ties, Win};
use omasheet_omx::types::S;
use polars::prelude::Column as PlColumn;
use polars::prelude::*;
use siquant::Unit;
use std::cell::RefCell;

/// A lowered expression and the dtype it gives, which is what decides
/// whether the operation above it may be lowered in turn.
#[derive(Clone)]
pub struct Out {
    pub expr: Expr,
    pub dtype: DataType,
    /// The unit of a quantity, whose dtype is then [`quantity_dtype`]: the
    /// value and the sigma are numbers of that unit (D-W4).
    pub unit: Option<Unit>,
}

impl Out {
    /// What an operation gives. Never a date-time in a zone: a zoned column
    /// may be read and compared, but its instants are held as Polars holds
    /// them and a sheet shows them on the zone's clocks, so one that left
    /// the plan would be read back as a wall clock. An operation that would
    /// give one is not lowered.
    fn new(expr: Expr, dtype: DataType) -> Option<Out> {
        (!zoned(&dtype)).then_some(Out {
            expr,
            dtype,
            unit: None,
        })
    }

    /// The omasheet type this gives, or `None` for a dtype no omasheet type
    /// names.
    pub fn ty(&self) -> Option<S> {
        type_of(&self.dtype)
    }
}

/// What a lowered expression needs from outside itself: the columns of the
/// sheet it runs over, and what a constant holds.
///
/// A column is asked for by index and comes back as the frame holds it, and
/// the ones asked for are remembered: the frame the expression is evaluated
/// over then holds exactly the columns it read, which is also how only the
/// columns a calculation needs are ever built.
pub struct Cx<'a> {
    column: &'a dyn Fn(usize) -> Option<PlColumn>,
    constant: &'a dyn Fn(usize) -> Option<Value>,
    /// The unit a column of quantities holds its values in.
    unit: &'a dyn Fn(usize) -> Option<Unit>,
    taken: RefCell<Vec<PlColumn>>,
    /// For each `+`, `-` and `*` of exact numbers, a test that is true where
    /// the result might need more digits than a decimal holds.
    risks: RefCell<Vec<Expr>>,
    /// Whether a window function was lowered, whose first rows of a
    /// partition are empty with every column they read present: nothing
    /// that the caller's test for a null it cannot account for can tell
    /// from a failure.
    windowed: std::cell::Cell<bool>,
    /// Set where what is lowered is a filter's test.
    pub filtering: Option<Filtering<'a>>,
    /// What each function being lowered was given, innermost last.
    args: RefCell<Vec<Vec<Out>>>,
}

impl<'a> Cx<'a> {
    pub fn new(
        column: &'a dyn Fn(usize) -> Option<PlColumn>,
        constant: &'a dyn Fn(usize) -> Option<Value>,
        unit: &'a dyn Fn(usize) -> Option<Unit>,
    ) -> Cx<'a> {
        Cx {
            column,
            constant,
            unit,
            taken: RefCell::new(Vec::new()),
            risks: RefCell::new(Vec::new()),
            windowed: std::cell::Cell::new(false),
            filtering: None,
            args: RefCell::new(Vec::new()),
        }
    }

    /// Whether the expression holds a window function.
    pub fn windowed(&self) -> bool {
        self.windowed.get()
    }

    /// True for a row where some exact `+`, `-` or `*` of the expression
    /// might not fit: Polars wraps such a result, or answers an error, where
    /// the engine moves its point, so a plan with one in it is not believed.
    /// `None` where the expression has no such operation to be careful of.
    pub fn at_risk(&self) -> Option<Expr> {
        self.risks
            .borrow()
            .iter()
            .cloned()
            .reduce(|a, b| a.or(b))
            .map(|risk| risk.fill_null(lit(false)))
    }

    /// The columns the expression read, each once, in the order it asked
    /// for them.
    pub fn taken(self) -> Vec<PlColumn> {
        self.taken.into_inner()
    }

    fn read(&self, c: usize) -> Option<Out> {
        let column = (self.column)(c)?;
        let (name, dtype) = (column.name().clone(), column.dtype().clone());
        // A column of quantities is a `value` and a `sigma` in the column's
        // unit, which is the plan's to know and Polars' not.
        let unit = (self.unit)(c);
        let mut taken = self.taken.borrow_mut();
        if !taken.iter().any(|held| held.name() == &name) {
            taken.push(column);
        }
        drop(taken);
        if let Some(unit) = unit {
            // Money is exact, and a `Dec` of the engine's, where Polars
            // would add it up in floating point.
            if unit.dims() == siquant::Dim::of(siquant::Base::Currency) {
                return None;
            }
            // The file's own column is the numbers alone, or a struct of the
            // numbers and their uncertainties.
            let expr = match &dtype {
                d if is_uncertain(d) => col(name),
                DataType::Float64 => {
                    as_struct(vec![col(name).alias("value"), lit(0.0).alias("sigma")])
                }
                _ => return None,
            };
            return Some(Out {
                expr,
                dtype: quantity_dtype(),
                unit: Some(unit),
            });
        }
        // A date-time in a zone is held as an instant. It is read in
        // microseconds only, and compared with a column of the same zone
        // only (see `pair`): against a wall clock it would be compared by
        // the zone it is shown on, which the engine works out.
        if matches!(dtype, DataType::Datetime(_, Some(_))) {
            return zoned(&dtype).then(|| Out {
                expr: col(name),
                dtype,
                unit: None,
            });
        }
        // A Parquet date-time in nanoseconds or milliseconds is read as the
        // microseconds a sheet holds, as `dtype::cell` reads each value:
        // nanoseconds floored, so a time before 1970 rounds down as there.
        let us = DataType::Datetime(TimeUnit::Microseconds, None);
        match dtype {
            DataType::Datetime(TimeUnit::Nanoseconds, None) => {
                // Polars' own cast, stepped down one where it went up.
                let ns = col(name.clone()).cast(DataType::Int64);
                let t = col(name).cast(us.clone()).cast(DataType::Int64);
                let floored = when((t.clone() * lit(1_000i64)).gt(ns))
                    .then(t.clone() - lit(1i64))
                    .otherwise(t);
                Out::new(floored.cast(us.clone()), us)
            }
            DataType::Datetime(TimeUnit::Milliseconds, None) => {
                Out::new(col(name).cast(us.clone()), us)
            }
            _ => Out::new(col(name), dtype),
        }
    }
}

/// An expression as one Polars expression over the whole column, or `None`
/// where Polars has not the same answer for some part of it.
pub fn expr(node: &Node, cx: &Cx) -> Option<Out> {
    // A column in a zone is read only to be compared; as the answer itself
    // it is not lowered.
    inner(node, cx).filter(|out| !zoned(&out.dtype))
}

fn inner(node: &Node, cx: &Cx) -> Option<Out> {
    match &node.kind {
        Ir::Lit(l) => literal(l),
        Ir::Const(i) => literal(&lit_of((cx.constant)(*i)?)?),
        // The row the formula is evaluated for, which is the only row a
        // lowered expression has: a reference reaching out of it is one the
        // first gate has already refused, and one reaching a row of an
        // enclosing sheet is a frame this expression is not over.
        Ir::RowCol { depth: 0, col } => cx.read(*col),
        // A column of the rows of a group, which `run_group` has over the
        // whole sheet and groups after: one value of it per row.
        Ir::GroupCol(col) => cx.read(*col),
        Ir::Call(func, args) => call(*func, args, cx).or_else(|| filter::call(*func, args, cx)),
        // In a filter, the file's own function is its body with what it was
        // given in place of its arguments.
        Ir::Apply { args, body, .. } if cx.filtering.is_some() => {
            let given: Option<Vec<Out>> = args.iter().map(|a| inner(a, cx)).collect();
            cx.args.borrow_mut().push(given?);
            let out = inner(body, cx);
            cx.args.borrow_mut().pop();
            out
        }
        Ir::Arg(i) => cx.args.borrow().last()?.get(*i).cloned(),
        Ir::Single(value) if cx.filtering.is_some() => inner(value, cx),
        Ir::Binary(BinOp::In, l, r) => within(inner(l, cx)?, r, cx),
        Ir::Unary(op, operand) => unary(*op, inner(operand, cx)?),
        Ir::Binary(op, l, r) => cx
            .filtering
            .as_ref()
            .and_then(|_| filter::compare_written(*op, l, r, cx))
            .or_else(|| binary(*op, inner(l, cx)?, inner(r, cx)?, cx)),
        Ir::If(cond, yes, no) => {
            let cond = inner(cond, cx)?;
            if cond.dtype != DataType::Boolean {
                return None;
            }
            let (yes, no) = (inner(yes, cx)?, inner(no, cx)?);
            let (yes, no, dtype) = pair(yes, no)?;
            Out::new(when(cond.expr).then(yes).otherwise(no), dtype)
        }
        _ => None,
    }
}

/// A product or a quotient of exact numbers, worked out exactly by Polars
/// and rounded once to `places`, a tie to even, as the engine rounds it.
///
/// Polars multiplies at the larger of the two scales, so the sides are cast to
/// their sum first (`arith`) and the product is exact, to be rounded by the
/// cast to `places`.
fn settle(places: u32, node: &Node, cx: &Cx) -> Option<Out> {
    let Ir::Binary(op, l, r) = &node.kind else {
        return None;
    };
    let exact = match op {
        BinOp::Mul => {
            let (a, b) = (inner(l, cx)?, inner(r, cx)?);
            match (exact_scale(&a.dtype), exact_scale(&b.dtype)) {
                // More places between them than are kept, and neither side
                // has more: Polars multiplies and rounds in one step.
                (Some(x), Some(y)) if x.max(y) <= places && x + y > places => {
                    return rounded_product(a, b, places, cx);
                }
                _ => arith(BinOp::Mul, a, b, cx)?,
            }
        }
        // A small whole power is the base multiplied by itself, exactly:
        // each step holds the scale of the steps so far, and `arith` refuses
        // one that passes 38 digits or may not fit (T19). The one rounding
        // is the one below, so it agrees with the engine's exact power.
        BinOp::Pow => {
            let Ir::Lit(Lit::Int(n, _)) = r.kind else {
                return None;
            };
            if !(2..=38).contains(&n) {
                return None;
            }
            let base = inner(l, cx)?;
            exact_scale(&base.dtype)?;
            let mut power = base.clone();
            for _ in 1..n {
                power = arith(BinOp::Mul, power, base.clone(), cx)?;
            }
            power
        }
        // Polars 0.55 rounds a decimal quotient to nearest at the larger scale
        // of its sides, where 0.51 truncated at that scale plus four. Rounded
        // there and again here, a quotient can differ from the engine's single
        // rounding in its last place, so a quotient is the engine's.
        _ => return None,
    };
    let held = exact_scale(&exact.dtype)?;
    let target = decimal(places);
    if held <= places {
        return Out::new(exact.expr.strict_cast(target.clone()), target);
    }
    // A cast to a smaller scale rounds to the nearest, a tie to the even
    // one (Polars 0.55), as the engine does.
    Out::new(exact.expr.cast(target.clone()), target)
}

/// A product rounded once to `places`, a tie to even: both sides at that
/// scale, where Polars multiplies in 256 bits and rounds the product back to
/// it. Casting to the sum of the scales instead, as [`arith`] does to keep a
/// product exact, would leave two sides of eighteen places room for no more
/// than 99. Neither side may have more than `places`, or the cast would
/// round it before the product did.
fn rounded_product(l: Out, r: Out, places: u32, cx: &Cx) -> Option<Out> {
    let (lf, rf) = (
        l.expr.clone().cast(DataType::Float64),
        r.expr.clone().cast(DataType::Float64),
    );
    // As in `arith`: a row near what 38 digits hold is not one the plan is
    // believed for.
    let limit = 9.9e37 / 10f64.powi(places as i32);
    for size in [lf.clone(), rf.clone(), lf * rf] {
        let beyond = size.clone().gt_eq(lit(limit)).or(size.lt_eq(lit(-limit)));
        cx.risks.borrow_mut().push(beyond);
    }
    let target = decimal(places);
    let product = l.expr.strict_cast(target.clone()) * r.expr.strict_cast(target.clone());
    Out::new(product, target)
}

/// A window function (`cum_sum`, `diff`, `rank`, `rolling_min`...) down a
/// column, as one Polars expression: the function wrapped in
/// `over(partition, order_by = key)`, which Polars answers in the original
/// row order. `None` unless every column it reads is a dtype Polars gives
/// the engine's answer for: a whole number or a float, and the temporal
/// types where the function is an order and no arithmetic. Anything else is
/// the engine's, which works every other type exactly.
///
/// The arguments are those the checker builds: the column, the lag or
/// window length, the order key if there is one, the partition columns,
/// and the place of the row, which says the call is over this sheet's own
/// frame and which Polars has no use for.
fn window(spec: Spec, args: &[Node], cx: &Cx) -> Option<Out> {
    if !spec.row || !matches!(args.last()?.kind, Ir::RowIndex { depth: 0 }) {
        return None;
    }
    // A narrower whole number is the `Int64` a sheet holds it as.
    let column = |node: &Node| match node.kind {
        Ir::Column { col, .. } => cx.read(col).map(|out| match out.dtype {
            DataType::Int8
            | DataType::Int16
            | DataType::Int32
            | DataType::UInt8
            | DataType::UInt16
            | DataType::UInt32 => Out {
                expr: out.expr.cast(DataType::Int64),
                dtype: DataType::Int64,
                unit: None,
            },
            _ => out,
        }),
        _ => None,
    };
    let value = column(args.first()?)?;
    let Ir::Lit(Lit::Int(n, _)) = args.get(1)?.kind else {
        return None;
    };
    let mut at = 2;
    let order = if spec.order {
        at += 1;
        Some(column(args.get(2)?)?)
    } else {
        None
    };
    let parts: Vec<Out> = args
        .get(at..args.len() - 1)?
        .iter()
        .map(column)
        .collect::<Option<_>>()?;
    // The keys are compared as Polars compares them where that is the
    // engine's order: whole numbers, text and the temporal types. A float
    // key has its `NaN`, which the two put in different places.
    let keyed = |k: &Out| {
        matches!(
            k.dtype,
            DataType::Int64 | DataType::String | DataType::Boolean
        ) || temporal(&k.dtype)
    };
    if !order.iter().all(keyed) || !parts.iter().all(keyed) {
        return None;
    }
    let whole = value.dtype == DataType::Int64;
    let float = value.dtype == DataType::Float64;
    // A decimal, at the scale its column keeps. Polars cumulates, differs,
    // ranks and fills it, but has no rolling window, no cumulative product
    // and no ratio of one that is the engine's.
    let places = match value.dtype {
        DataType::Decimal(_, s) => Some(s as i32),
        _ => None,
    };
    let decimal = places.is_some();
    let number = whole || float || decimal;
    let x = value.expr.clone();
    // A float with a `NaN` in it is the engine's: where the functions put
    // it in an order differs.
    let nan_free = |cx: &Cx| {
        if float {
            cx.risks.borrow_mut().push(x.clone().is_nan().any(true));
        }
    };
    // A whole number total or difference that might pass an `i64`, which
    // Polars wraps and the engine moves its point for.
    let may_overflow = |cx: &Cx, by: f64| {
        let limit = match (whole, places) {
            (true, _) => 9.0e18,
            // The digits a decimal holds are 38 of them, a scale of which
            // are after the point.
            (_, Some(s)) => 9.9e37 / 10f64.powi(s),
            _ => return,
        };
        let size = x.clone().cast(DataType::Float64).abs().sum();
        cx.risks
            .borrow_mut()
            .push(size.gt_eq(lit(limit / by)).fill_null(lit(false)));
    };
    let window_size = usize::try_from(n).ok().filter(|w| *w >= 1);
    let rolling = |window_size: usize| RollingOptionsFixedWindow {
        window_size,
        min_periods: window_size,
        ..Default::default()
    };
    let (expr, dtype) = match spec.win {
        Win::CumSum if number => {
            may_overflow(cx, 1.0);
            (x.cum_sum(false), value.dtype.clone())
        }
        Win::CumProd if float => (x.cum_prod(false), value.dtype.clone()),
        // A ratio of two decimals is not the engine's to give as a float
        // the way Polars casts them, nor is a rolling window of one.
        Win::PctChange | Win::RollingSum | Win::RollingMin | Win::RollingMax if decimal => {
            return None;
        }
        Win::CumMin | Win::CumMax if number || temporal(&value.dtype) => {
            nan_free(cx);
            let e = if spec.win == Win::CumMin {
                x.cum_min(false)
            } else {
                x.cum_max(false)
            };
            (e, value.dtype.clone())
        }
        // The values so far that are not empty, counted by hand: every
        // dtype, and an empty cell is counted past as it is by the engine.
        Win::CumCount => (
            x.is_not_null().cast(DataType::Int64).cum_sum(false),
            DataType::Int64,
        ),
        Win::Diff if number => {
            may_overflow(cx, 2.0);
            let lag = usize::try_from(n).ok().filter(|w| *w >= 1)?;
            (
                x.diff(lit(lag as i64), polars::series::ops::NullBehavior::Ignore),
                value.dtype.clone(),
            )
        }
        Win::PctChange if number => {
            window_size?;
            let f = x.cast(DataType::Float64);
            (f.clone() / f.shift(lit(n)) - lit(1.0), DataType::Float64)
        }
        Win::Rank(ties) if number => {
            nan_free(cx);
            let method = match ties {
                Ties::Average => RankMethod::Average,
                Ties::Min => RankMethod::Min,
                Ties::Max => RankMethod::Max,
                Ties::Dense => RankMethod::Dense,
                Ties::Ordinal => RankMethod::Ordinal,
            };
            let ranked = x.rank(
                RankOptions {
                    method,
                    descending: spec.desc,
                },
                None,
            );
            if ties == Ties::Average {
                (ranked, DataType::Float64)
            } else {
                (ranked.cast(DataType::Int64), DataType::Int64)
            }
        }
        Win::ForwardFill | Win::BackwardFill if number || holdable(&value.dtype) => {
            let strategy = if spec.win == Win::ForwardFill {
                FillNullStrategy::Forward(None)
            } else {
                FillNullStrategy::Backward(None)
            };
            (x.fill_null_with_strategy(strategy), value.dtype.clone())
        }
        // A window of whole numbers adds exactly in either; of floats the
        // engine adds each window afresh where Polars slides one along, and
        // the last digit can differ, so that and the mean are the engine's.
        Win::RollingSum if whole => {
            may_overflow(cx, 1.0);
            (x.rolling_sum(rolling(window_size?)), value.dtype.clone())
        }
        Win::RollingMin | Win::RollingMax if number => {
            nan_free(cx);
            let w = rolling(window_size?);
            let e = if spec.win == Win::RollingMin {
                x.rolling_min(w)
            } else {
                x.rolling_max(w)
            };
            (e, value.dtype.clone())
        }
        _ => return None,
    };
    let by: Option<Vec<Expr>> =
        (!parts.is_empty()).then(|| parts.iter().map(|p| p.expr.clone()).collect());
    let ordered = order.map(|k| {
        (
            vec![k.expr],
            SortOptions::default().with_maintain_order(true),
        )
    });
    // Windows over nothing at all are the expression as it is.
    let expr = if by.is_none() && ordered.is_none() {
        expr
    } else {
        expr.over_with_options(by, ordered, WindowMapping::GroupsToRows)
            .ok()?
    };
    cx.windowed.set(true);
    Out::new(expr, dtype)
}

/// An aggregate over one whole column as a Polars expression, or `None`
/// where Polars' answer is not the engine's.
///
/// `mean` is never here (D72): Polars answers it with an `f64` where the
/// engine answers exactly. The caller lowers it all the same, as a `sum`
/// and a `count` asked for here and divided by the engine, so the division
/// is a `Dec`'s own. Nor is any aggregate that adds floating-point numbers
/// up — `sum`, `product`, and `mean` again — because addition of them is
/// not associative, so a sum collected in parallel and a sum folded from
/// the left are not the same number. `min` and `max` do not care in which
/// order they look, so a float is no trouble to them.
pub fn aggregate(func: Func, name: &PlSmallStr, dtype: &DataType) -> Option<Expr> {
    let column = || col(name.clone());
    // A sum or an extreme of exact numbers widens to a decimal first, an
    // `Int64` included, for the reason `arith` widens: a `Dec` holds 38
    // digits where an `i64` holds 19, so a column whose total overflows
    // Polars' own addition still has an answer on the engine. Getting that
    // answer is the caller's part — 38 digits is not every total either,
    // and Polars wraps rather than refusing, so the caller bounds the sum
    // before it believes it (D72d).
    let exact = exact_scale(dtype).map(|scale| column().strict_cast(decimal(scale)));
    Some(match func {
        // How many rows there are, and how many of them hold a value:
        // Polars' `len` counts the rows and its `count` the values that are
        // not null, which is the same pair and the whole difference between
        // the two here.
        Func::Len => column().len(),
        Func::Count => column().count(),
        Func::Sum => exact?.sum(),
        // D71a, with `propagate_nans` on: omasheet holds a `NaN` to be
        // greatest, which makes its `max` exactly Polars' `nan_max` and its
        // `min` exactly Polars' default `min`. The two part company over a
        // column of nothing but `NaN`s, where the default `min` is null and
        // omasheet answers the `NaN`, and the caller is what detects that.
        Func::Max => match exact {
            Some(exact) => exact.max(),
            None if is_float(dtype) => column().nan_max(),
            None if temporal(dtype) => column().max(),
            None => return None,
        },
        Func::Min => match exact {
            Some(exact) => exact.min(),
            None if is_float(dtype) => column().min(),
            None if temporal(dtype) => column().min(),
            None => return None,
        },
        _ => return None,
    })
}

/// Whether a column holds a number at all, for the one case D71a leaves on
/// the engine: `min` over a floating-point column of nothing but `NaN`s.
pub fn has_a_number(name: &PlSmallStr) -> Expr {
    col(name.clone()).is_not_nan().any(true)
}

/// Whether this is a dtype a floating-point number is held as.
pub fn float(dtype: &DataType) -> bool {
    is_float(dtype)
}

/// A literal as a Polars one. An exact number is a `Decimal(38, s)`, which
/// is what a `Dec` was built to be.
fn literal(l: &Lit) -> Option<Out> {
    match l {
        Lit::Int(n, _) => Out::new(lit(*n), DataType::Int64),
        // A percentage holds the plain number (`20%` is `0.2`), and the dress
        // is display (D69): the number is a `Decimal`, and the result's own
        // dress is the checker's, from `S::wider` (widen-polars-lowering D-W3).
        Lit::Decimal(d) | Lit::Percent(d) => {
            // Polars names a scale of `0..=38`: a number held past that, as
            // `1e80` is, has no decimal to be and keeps its calculation on
            // the engine.
            let scale = u32::try_from(d.scale())
                .ok()
                .filter(|s| *s <= MAX_PRECISION)?;
            let dtype = decimal(scale);
            let value = AnyValue::Decimal(d.unscaled(), 38, scale as usize);
            Out::new(lit(Scalar::new(dtype.clone(), value)), dtype)
        }
        Lit::Float(f) => Out::new(lit(*f), DataType::Float64),
        // Polars has no arithmetic for a struct, so a `Complex` stays on
        // the engine (D200).
        Lit::Complex(..) | Lit::Gps(..) | Lit::Color(_) => None,
        // Nor for one with an uncertainty.
        Lit::Scientific(..) => None,
        // Nor for a quantity, which has a unit (add-si-units).
        Lit::Quantity(..) => None,
        Lit::String(s) => Out::new(lit(s.clone()), DataType::String),
        Lit::Boolean(b) => Out::new(lit(*b), DataType::Boolean),
        Lit::Date(d) => Out::new(
            lit(Scalar::new(DataType::Date, AnyValue::Date(*d))),
            DataType::Date,
        ),
        Lit::Clock(ns) => Out::new(
            lit(Scalar::new(DataType::Time, AnyValue::Time(*ns))),
            DataType::Time,
        ),
        Lit::Datetime(us) => {
            let dtype = DataType::Datetime(TimeUnit::Microseconds, None);
            let value = AnyValue::DatetimeOwned(*us, TimeUnit::Microseconds, None);
            Out::new(lit(Scalar::new(dtype.clone(), value)), dtype)
        }
        Lit::Duration(us) => {
            let dtype = DataType::Duration(TimeUnit::Microseconds);
            let value = AnyValue::Duration(*us, TimeUnit::Microseconds);
            Out::new(lit(Scalar::new(dtype.clone(), value)), dtype)
        }
        // A fraction is arbitrary precision, not a `Decimal(38, s)` (D-W2).
        Lit::Fraction(_) => None,
    }
}

/// A calculated value as the literal it was written as, or `None` for one
/// no literal can write: a percentage or a fraction, whose dress belongs to
/// a column rather than to a value; a date-time in another zone, whose zone
/// a Polars column carries on its dtype and not per value (D70); and
/// nothing, which has no type to be a literal of.
fn lit_of(v: Value) -> Option<Lit> {
    Some(match v {
        Value::Int(n, b) => Lit::Int(n, b),
        Value::Decimal(d) => Lit::Decimal(d),
        Value::Percent(d) => Lit::Percent(d),
        Value::Float(f) => Lit::Float(f),
        Value::String(s, _) => Lit::String(s.to_string()),
        Value::Boolean(b) => Lit::Boolean(b),
        Value::Date(d) => Lit::Date(d),
        Value::Clock(t) => Lit::Clock(t),
        Value::Datetime(t, None) => Lit::Datetime(t),
        Value::Duration(t) => Lit::Duration(t),
        _ => return None,
    })
}

fn unary(op: UnOp, operand: Out) -> Option<Out> {
    match (op, exact_scale(&operand.dtype)) {
        // Negation of an exact number is `0 - x` on the engine, so it is
        // the same widening into a decimal here.
        (UnOp::Neg, Some(scale)) => {
            let dtype = decimal(scale);
            Out::new(-operand.expr.strict_cast(dtype.clone()), dtype)
        }
        (UnOp::Neg, None) if is_float(&operand.dtype) => Out::new(-operand.expr, DataType::Float64),
        (UnOp::Not, _) if operand.dtype == DataType::Boolean => {
            Out::new(operand.expr.not(), DataType::Boolean)
        }
        // Polars' `not` of an integer is its bitwise complement.
        (UnOp::BitNot, _) if operand.dtype == DataType::Int64 => {
            Out::new(operand.expr.not(), DataType::Int64)
        }
        // `^n` is a range, which no column holds.
        _ => None,
    }
}

/// A call of one argument as one Polars expression, or `None` where Polars
/// has not the same answer for it.
///
/// Most calls are not here, and two kinds of reason keep them out. Some are
/// omasheet's own and not Polars': every conversion reads and writes a
/// value the way the text does, `round` and the exact `floor` and `ceil`
/// work on a `Dec`, and a zone call answers from the engine's own tables.
/// The rest are Polars' but behind a feature this build does not enable —
/// `abs`, `sign`, `round`, `floor`, `ceil`, `exp`, `log` and every
/// trigonometric function among them — which is a size question (task 1.3)
/// rather than a semantic one.
fn call(func: Func, args: &[Node], cx: &Cx) -> Option<Out> {
    // The tests of text against text (filter-by-expression D174): both
    // sides text, and the answer a truth value, empty of an empty cell.
    if let Func::StartsWith | Func::EndsWith | Func::Contains | Func::Matches = func {
        let [text, part] = args else {
            return None;
        };
        let (text, part) = (inner(text, cx)?, inner(part, cx)?);
        if text.dtype != DataType::String || part.dtype != DataType::String {
            return None;
        }
        let s = text.expr.str();
        let test = match func {
            Func::StartsWith => s.starts_with(part.expr),
            Func::EndsWith => s.ends_with(part.expr),
            Func::Contains => s.contains_literal(part.expr),
            // Polars calls a regex match `contains`; strict, so that a bad
            // one fails rather than matching nothing.
            _ => s.contains(part.expr, true),
        };
        return Out::new(test, DataType::Boolean);
    }
    if func == Func::ContainsAny {
        let [text, parts] = args else {
            return None;
        };
        let text = inner(text, cx)?;
        let Ir::VecLit(items) = &parts.kind else {
            return None;
        };
        let parts: Vec<String> = items
            .iter()
            .map(|item| match &item.kind {
                Ir::Lit(Lit::String(s)) => Some(s.clone()),
                _ => None,
            })
            .collect::<Option<_>>()?;
        if text.dtype != DataType::String {
            return None;
        }
        let parts = lit(Series::new(PlSmallStr::EMPTY, parts)).implode(true);
        return Out::new(
            text.expr.str().contains_any(parts, false),
            DataType::Boolean,
        );
    }
    // A product or a quotient of exact numbers, rounded once to a scale.
    if let Func::Settle(places) = func {
        let [node] = args else {
            return None;
        };
        return settle(u32::from(places), node, cx);
    }
    // A window function: the whole column, down its partitions in the order
    // of its key, which Polars runs over the frame of the sheet's columns.
    if let Func::Window(spec) = func {
        return window(spec, args, cx);
    }
    // A value among its column's. Over this row's cell the checker gives
    // the column and the row's place as well, which Polars needs neither
    // of: its answer is a column's already.
    if let Func::IsUnique | Func::IsDuplicated | Func::IsFirstDistinct | Func::IsLastDistinct = func
    {
        let column = inner(args.first()?, cx)?;
        let kept = exact_scale(&column.dtype) == Some(0)
            || is_float(&column.dtype)
            || holdable(&column.dtype);
        if !kept {
            return None;
        }
        let test = match func {
            Func::IsUnique => column.expr.is_unique(),
            Func::IsDuplicated => column.expr.is_duplicated(),
            Func::IsFirstDistinct => column.expr.is_first_distinct(),
            _ => column.expr.is_last_distinct(),
        };
        return Out::new(test, DataType::Boolean);
    }
    let [arg] = args else {
        return None;
    };
    let out = inner(arg, cx)?;
    Some(match func {
        // Whether a cell is empty, which is the one call that asks about
        // the absence rather than the value, so every dtype answers it and
        // the answer is never itself empty.
        Func::IsNull => Out::new(out.expr.is_null(), DataType::Boolean)?,
        // Whether it holds a `NaN`, which only a floating-point column can.
        // Over any other the engine answers `false` for every value it
        // holds, and Polars has no answer at all, so it is left alone.
        Func::IsNan if is_float(&out.dtype) => Out::new(out.expr.is_nan(), DataType::Boolean)?,
        Func::IsFinite if is_float(&out.dtype) => {
            Out::new(out.expr.is_finite(), DataType::Boolean)?
        }
        Func::IsInfinite if is_float(&out.dtype) => {
            Out::new(out.expr.is_infinite(), DataType::Boolean)?
        }
        // An exact number is always finite, and empty stays empty.
        Func::IsFinite | Func::IsInfinite if exact_scale(&out.dtype).is_some() => Out::new(
            when(out.expr.is_not_null())
                .then(lit(func == Func::IsFinite))
                .otherwise(lit(NULL).cast(DataType::Boolean)),
            DataType::Boolean,
        )?,
        Func::IsLeapYear
            if matches!(
                out.dtype,
                DataType::Date | DataType::Datetime(TimeUnit::Microseconds, None)
            ) =>
        {
            Out::new(out.expr.dt().is_leap_year(), DataType::Boolean)?
        }
        Func::LenChars if out.dtype == DataType::String => Out::new(
            out.expr.str().len_chars().cast(DataType::Int64),
            DataType::Int64,
        )?,
        Func::ToLowercase if out.dtype == DataType::String => {
            Out::new(out.expr.str().to_lowercase(), DataType::String)?
        }
        Func::ToUppercase if out.dtype == DataType::String => {
            Out::new(out.expr.str().to_uppercase(), DataType::String)?
        }
        // A part of a date or a time. The dtype says which parts there are:
        // a `Date` has no hour and a `Time` no month, and the engine
        // reports either as an error, so a column with the wrong half is
        // not lowered rather than lowered to something that differs.
        // Polars counts the days of the week from Monday as `date::weekday`
        // does, and its week is the ISO week, which is the one the engine
        // works out from each Thursday.
        _ => return part(func, out),
    })
}

/// A date or time part, cast to the `Int64` a whole number is held as:
/// Polars answers these in an `Int32` or a `UInt32`, and a column of them
/// should be the width every other whole number in a sheet has.
fn part(func: Func, out: Out) -> Option<Out> {
    let dated = matches!(
        out.dtype,
        DataType::Date | DataType::Datetime(TimeUnit::Microseconds, None)
    );
    let timed = matches!(
        out.dtype,
        DataType::Time | DataType::Datetime(TimeUnit::Microseconds, None)
    );
    let dt = out.expr.clone().dt();
    let whole = |expr: Expr| Out::new(expr.cast(DataType::Int64), DataType::Int64);
    match func {
        Func::Year if dated => whole(dt.year()),
        Func::Month if dated => whole(dt.month()),
        Func::Day if dated => whole(dt.day()),
        Func::Weekday if dated => whole(dt.weekday()),
        Func::Quarter if dated => whole(dt.quarter()),
        Func::Week if dated => whole(dt.week()),
        Func::OrdinalDay if dated => whole(dt.ordinal_day()),
        Func::Hour if timed => whole(dt.hour()),
        Func::Minute if timed => whole(dt.minute()),
        Func::Second if timed => whole(dt.second()),
        // The day a date-time falls on, and the time of day it is at. Both
        // are a whole division of the microseconds since the epoch, and
        // before it that division has to floor rather than truncate, which
        // is why the dates these are tested over include one in 1969.
        Func::DateOf if dated => Out::new(out.expr.cast(DataType::Date), DataType::Date),
        Func::TimeOf if timed => Out::new(out.expr.cast(DataType::Time), DataType::Time),
        _ => None,
    }
}

/// `x in list` and `x.is_in(list)`: Polars' `is_in` over a list written
/// out, every element a literal of the needle's dtype, and `is_between`
/// over a range of whole numbers for a whole number. An empty needle is
/// empty and an empty element matches nothing, on both paths.
fn within(needle: Out, hay: &Node, cx: &Cx) -> Option<Out> {
    match &hay.kind {
        Ir::VecLit(items) => {
            let values: Vec<AnyValue<'static>> = items
                .iter()
                .map(|item| match &item.kind {
                    Ir::Lit(l) => element(l, &needle.dtype),
                    _ => None,
                })
                .collect::<Option<_>>()?;
            let list =
                Series::from_any_values_and_dtype(PlSmallStr::EMPTY, &values, &needle.dtype, true)
                    .ok()?;
            Out::new(
                needle.expr.is_in(lit(list).implode(true), false),
                DataType::Boolean,
            )
        }
        Ir::Binary(op, lo, hi) if exact_scale(&needle.dtype) == Some(0) => {
            let (after, exclusive) = op.range_ends()?;
            let (lo, hi) = (inner(lo, cx)?, inner(hi, cx)?);
            between(needle, lo, hi, after, exclusive)
        }
        Ir::Unary(UnOp::UpTo, hi) if exact_scale(&needle.dtype) == Some(0) => {
            let hi = inner(hi, cx)?;
            between(
                needle,
                Out::new(lit(0i64), DataType::Int64)?,
                hi,
                false,
                true,
            )
        }
        _ => None,
    }
}

fn between(needle: Out, lo: Out, hi: Out, after: bool, exclusive: bool) -> Option<Out> {
    if exact_scale(&lo.dtype) != Some(0) || exact_scale(&hi.dtype) != Some(0) {
        return None;
    }
    let closed = match (after, exclusive) {
        (false, false) => ClosedInterval::Both,
        (false, true) => ClosedInterval::Left,
        (true, false) => ClosedInterval::Right,
        (true, true) => ClosedInterval::None,
    };
    let int = |e: Expr| e.strict_cast(DataType::Int64);
    Out::new(
        int(needle.expr).is_between(int(lo.expr), int(hi.expr), closed),
        DataType::Boolean,
    )
}

/// A literal as an element of a list of `dtype`, or `None` where it is not
/// exactly one: a list of another dtype is the engine's to compare.
fn element(l: &Lit, dtype: &DataType) -> Option<AnyValue<'static>> {
    Some(match (l, dtype) {
        (Lit::Int(n, _), d) if exact_scale(d) == Some(0) => AnyValue::Int64(*n),
        (Lit::Float(f), DataType::Float64) => AnyValue::Float64(*f),
        (Lit::String(s), DataType::String) => AnyValue::StringOwned(s.as_str().into()),
        (Lit::Boolean(b), DataType::Boolean) => AnyValue::Boolean(*b),
        (Lit::Date(d), DataType::Date) => AnyValue::Date(*d),
        (Lit::Datetime(us), DataType::Datetime(TimeUnit::Microseconds, None)) => {
            AnyValue::Datetime(*us, TimeUnit::Microseconds, None)
        }
        (Lit::Clock(ns), DataType::Time) => AnyValue::Time(*ns),
        _ => return None,
    })
}

/// The value and the uncertainty of an operand of a `Scientific` operation:
/// the two fields of one, or a whole number, a decimal or a `Float` with an
/// uncertainty of nought. A decimal is the `Float` the engine makes of it,
/// `unscaled / 10^scale`, which the tests check is the same to the bit.
fn uncertain_parts(o: &Out) -> Option<(Expr, Expr)> {
    match &o.dtype {
        d if is_uncertain(d) => Some((
            o.expr.clone().struct_().field_by_name("value"),
            o.expr.clone().struct_().field_by_name("sigma"),
        )),
        DataType::Int64 | DataType::Decimal(..) => {
            Some((o.expr.clone().cast(DataType::Float64), lit(0.0)))
        }
        DataType::Float64 => Some((o.expr.clone(), lit(0.0))),
        _ => None,
    }
}

/// `+ - * /` of values that carry an uncertainty, to first order and with the
/// two independent, as `value::uncertain_arith` does: a value expression and
/// a sigma expression, both `Float64`, over the `value` and `sigma` fields.
/// The sigma is `sqrt(a² + b²)` where the engine has `hypot`, so it may differ
/// in the last place; the value is the same to the bit.
fn scientific(op: BinOp, l: Out, r: Out, cx: &Cx) -> Option<Out> {
    let ((x, sx), (y, sy)) = (uncertain_parts(&l)?, uncertain_parts(&r)?);
    // A term that is zero because its uncertainty is, whatever the slope.
    let term = |slope: Expr, s: Expr| {
        when(s.clone().eq(lit(0.0)))
            .then(lit(0.0))
            .otherwise(slope * s)
    };
    let hypot = |a: Expr, b: Expr| (a.clone() * a + b.clone() * b).sqrt();
    let (value, sigma) = match op {
        BinOp::Add => (x + y, hypot(sx, sy)),
        BinOp::Sub => (x - y, hypot(sx, sy)),
        BinOp::Mul => (x.clone() * y.clone(), hypot(term(y, sx), term(x, sy))),
        BinOp::Div => {
            // A zero divisor is the engine's to answer.
            cx.risks.borrow_mut().push(y.clone().eq(lit(0.0)));
            (
                x.clone() / y.clone(),
                hypot(
                    term(lit(1.0) / y.clone(), sx),
                    term(-x.clone() / (y.clone() * y), sy),
                ),
            )
        }
        _ => return None,
    };
    let dtype = uncertain_dtype();
    Out::new(
        as_struct(vec![value.alias("value"), sigma.alias("sigma")]),
        dtype,
    )
}

/// The value, the uncertainty and the unit of an operand of a quantity
/// operation: a quantity, or a number, which has no dimension.
fn quantity_parts(o: &Out, other: &Unit) -> Option<(Expr, Expr, Unit)> {
    match &o.unit {
        Some(unit) => Some((
            o.expr.clone().struct_().field_by_name("value"),
            o.expr.clone().struct_().field_by_name("sigma"),
            unit.clone(),
        )),
        None => {
            let (x, s) = uncertain_parts(o)?;
            Some((x, s, Unit::one(other.registry())))
        }
    }
}

/// `+ - * /` of quantities, and of a quantity and a number, as
/// `siquant::Quantity` does them, in `f64` and in the same order: the units
/// are worked out here, once, by siquant itself, and what is left for Polars
/// is the numbers. A unit with an offset (`°C`) or a scale (`k.`), a sum of
/// two dimensions, and a result with no dimension are the engine's.
fn quantity(op: BinOp, l: Out, r: Out, cx: &Cx) -> Option<Out> {
    let unit_of = |o: &Out| o.unit.clone();
    let reference = unit_of(&l).or_else(|| unit_of(&r))?;
    let (x, sx, ux) = quantity_parts(&l, &reference)?;
    let (y, sy, uy) = quantity_parts(&r, &reference)?;
    let plain = |u: &Unit| !u.is_affine() && !u.is_scale();
    if !plain(&ux) || !plain(&uy) {
        return None;
    }
    let hypot = |a: Expr, b: Expr| (a.clone() * a + b.clone() * b).sqrt();
    let convert = |value: Expr, from: &Unit, to: &Unit| {
        // `Unit::convert_value`: the same unit is the same number, with no
        // arithmetic on it.
        if from == to {
            value
        } else {
            (value + lit(from.offset())) * lit(from.factor()) / lit(to.factor()) - lit(to.offset())
        }
    };
    let (value, sigma, unit) = match op {
        BinOp::Add | BinOp::Sub => {
            // A number has no dimension to add to one.
            if l.unit.is_none() || r.unit.is_none() || ux.dims() != uy.dims() {
                return None;
            }
            let sign = if op == BinOp::Add { 1.0 } else { -1.0 };
            let ratio = uy.spread_ratio(&ux).ok()?;
            let (value, sigma) = (convert(y, &uy, &ux), sy * lit(ratio));
            (x + lit(sign) * value, hypot(sx, sigma), ux)
        }
        BinOp::Mul => (
            x.clone() * y.clone(),
            hypot(y * sx, x * sy),
            ux.mul(&uy).ok()?,
        ),
        BinOp::Div => {
            // A zero divisor is the engine's to answer.
            cx.risks.borrow_mut().push(y.clone().eq(lit(0.0)));
            (
                x.clone() / y.clone(),
                hypot(sx / y.clone(), x * sy / (y.clone() * y)),
                ux.div(&uy).ok()?,
            )
        }
        _ => return None,
    };
    // A result with no dimension is a number, a `Float` or a `Scientific` by
    // its uncertainty, which is not known until the row is.
    if unit.is_dimensionless() {
        return None;
    }
    // One over a hertz is in seconds, as the engine has it.
    let (value, sigma, unit) = match crate::quantity::seconds_for(&unit) {
        Some(s) => {
            let ratio = unit.spread_ratio(&s).ok()?;
            (convert(value, &unit, &s), sigma * lit(ratio), s)
        }
        None => (value, sigma, unit),
    };
    Some(Out {
        expr: as_struct(vec![
            value.alias("value"),
            sigma.alias("sigma"),
            lit(true).alias("quantity"),
        ]),
        dtype: quantity_dtype(),
        unit: Some(unit),
    })
}

/// A quantity result as the number it is in the unit of the column it is for:
/// `Quantity::convert`, which is what a column that declares a quantity type
/// holds its values as (`quantity::dress`). A result that is not a quantity
/// is as it was; a quantity for a column with no unit to hold it in, or of
/// another dimension, is the engine's, which says why.
pub fn in_unit(out: Out, target: Option<&Unit>) -> Option<Out> {
    let Some(unit) = &out.unit else {
        return Some(out);
    };
    let target = target?;
    if unit.dims() != target.dims() {
        return None;
    }
    let value = out.expr.clone().struct_().field_by_name("value");
    let sigma = out.expr.struct_().field_by_name("sigma");
    let (value, sigma) = if unit == target {
        (value, sigma)
    } else {
        let ratio = unit.spread_ratio(target).ok()?;
        (
            (value + lit(unit.offset())) * lit(unit.factor()) / lit(target.factor())
                - lit(target.offset()),
            sigma * lit(ratio),
        )
    };
    Out::new(
        as_struct(vec![value.alias("value"), sigma.alias("sigma")]),
        uncertain_dtype(),
    )
}

fn binary(op: BinOp, l: Out, r: Out, cx: &Cx) -> Option<Out> {
    // A value with an uncertainty is two numbers, each with a formula
    // (widen-polars-lowering D-W5).
    if l.unit.is_some() || r.unit.is_some() {
        return quantity(op, l, r, cx);
    }
    if is_uncertain(&l.dtype) || is_uncertain(&r.dtype) {
        return scientific(op, l, r, cx);
    }
    match op {
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => arith(op, l, r, cx),
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => compare(op, l, r),
        // `a // b` is `b` where `a` is nothing. Polars has no short-circuit,
        // so it calculates `b` for every row where the engine calculates it
        // for some; a failure in it then fails the whole group, which falls
        // back to the engine and is calculated exactly as before.
        BinOp::Fallback => {
            // The engine gives the left value as it is and the right one
            // where it is empty, so the column holds each as what it was.
            // Polars gives both one dtype, and a `Float` among exact numbers
            // makes that a `Float`, which cuts a `Decimal` or an `Integer`
            // to 16 digits. So a fallback between the two kinds is the
            // engine's.
            if is_float(&l.dtype) != is_float(&r.dtype) {
                return None;
            }
            let (l, r, dtype) = pair(l, r)?;
            Out::new(l.fill_null(r), dtype)
        }
        // Kleene's logic both sides now, so the two agree on an empty cell:
        // one that cannot change the answer does not decide it. Polars has
        // no short-circuit, so where the engine stops at a decisive left
        // operand this calculates both — the same answer, and the same
        // caveat as `//` above.
        BinOp::And | BinOp::Or => {
            if l.dtype != DataType::Boolean || r.dtype != DataType::Boolean {
                return None;
            }
            let expr = match op {
                BinOp::And => l.expr.and(r.expr),
                _ => l.expr.or(r.expr),
            };
            Out::new(expr, DataType::Boolean)
        }
        // Polars' `and`, `or` and `xor` of two integers are bitwise. The
        // shifts are left to the engine, which says where one goes too far.
        BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
            if l.dtype != DataType::Int64 || r.dtype != DataType::Int64 {
                return None;
            }
            let expr = match op {
                BinOp::BitAnd => l.expr.and(r.expr),
                BinOp::BitOr => l.expr.or(r.expr),
                _ => l.expr.xor(r.expr),
            };
            Out::new(expr, DataType::Int64)
        }
        _ => None,
    }
}

/// Arithmetic, where the two sides agree exactly with the engine's: `+`,
/// `-` and `*` on exact numbers held as a `Decimal(38, s)`, and the same
/// four on floating-point numbers.
fn arith(op: BinOp, l: Out, r: Out, cx: &Cx) -> Option<Out> {
    let apply = |l: Expr, r: Expr| match op {
        BinOp::Add => l + r,
        BinOp::Sub => l - r,
        BinOp::Mul => l * r,
        _ => l / r,
    };
    match (exact_scale(&l.dtype), exact_scale(&r.dtype)) {
        (Some(x), Some(y)) => {
            // The scale the engine would give, and the check D72 asks for:
            // a scale past the 38 digits a decimal holds is where `Dec`
            // gives up digits after the point and Polars does something
            // else, so the column is left on the engine.
            let scale = match op {
                BinOp::Add | BinOp::Sub => x.max(y),
                // A product needs as many digits as its two sides have
                // between them, and a `Decimal` column holds all 38 of them
                // whatever its scale, so the dtype cannot say that a
                // product of two of them fits. Polars answers one that does
                // not with nothing at all rather than an error, and that is
                // caught where the column comes back: a null none of the
                // columns it read accounts for is not believed, and the
                // engine calculates the column instead, giving up its guard
                // digits to keep the answer.
                BinOp::Mul => x + y,
                // A quotient cannot be had at the scale the engine gives
                // it: Polars offers at most 21 digits after the point and
                // `Dec` is equal to itself only down to 30 (D72).
                _ => return None,
            };
            if scale > MAX_PRECISION {
                return None;
            }
            // Each side widens to a decimal, an `Int64` included: a `Dec`
            // holds 38 digits where an `i64` holds 19, so a column of whole
            // numbers that overflows Polars' own addition still has an
            // answer on the engine.
            // A product is cast so as well: Polars 0.55 multiplies at the larger
            // of the two scales and rounds there, so both sides are brought to
            // the scale the product is wanted at, `x + y`, and it is exact.
            let (ld, rd) = (decimal(scale), decimal(scale));
            // Polars holds a decimal at 38 digits and wraps, or answers an
            // error, where it needs a 39th; the engine moves its point. So
            // the size of what Polars has to hold is estimated in floating
            // point, and a row that comes within a hundredth of the limit is
            // one the plan is not believed for: a float is good to a part in
            // 10^16, so that is margin enough, and a wider one would give up
            // a `Fraction` column at scale 38 whose sum plainly fits.
            //
            // What must fit, at the scale both sides were cast to, is each
            // side, and for `*` the product as well, which Polars multiplies
            // in 256 bits and rounds back to that scale.
            let (lf, rf) = (
                l.expr.clone().cast(DataType::Float64),
                r.expr.clone().cast(DataType::Float64),
            );
            let limit = 9.9e37 / 10f64.powi(scale as i32);
            let beyond = |size: Expr| size.clone().gt_eq(lit(limit)).or(size.lt_eq(lit(-limit)));
            match op {
                BinOp::Mul => {
                    cx.risks.borrow_mut().push(beyond(lf.clone()));
                    cx.risks.borrow_mut().push(beyond(rf.clone()));
                    cx.risks.borrow_mut().push(beyond(lf * rf));
                }
                BinOp::Add => cx.risks.borrow_mut().push(beyond(lf + rf)),
                _ => cx.risks.borrow_mut().push(beyond(lf - rf)),
            }
            let expr = apply(l.expr.strict_cast(ld), r.expr.strict_cast(rd));
            Out::new(expr, decimal(scale))
        }
        // A float beside an exact number with a fractional part is the
        // engine's. Both make an `f64` of the decimal as `unscaled /
        // 10^scale`, but Polars does it at the scale of the whole column and
        // the engine at the scale of the cell, and the two differ in the last
        // digit for some scales. Following Polars would make a cell's answer
        // depend on the other rows of its column, so it is not lowered. A
        // whole number is the same `f64` either way.
        (Some(s), _) | (_, Some(s)) if s > 0 && (is_float(&l.dtype) || is_float(&r.dtype)) => None,
        // A float on either side, and the other a number: both as `f64`,
        // which is what the engine does with the pair.
        (x, y) if (x.is_some() || is_float(&l.dtype)) && (y.is_some() || is_float(&r.dtype)) => {
            let expr = apply(
                l.expr.strict_cast(DataType::Float64),
                r.expr.strict_cast(DataType::Float64),
            );
            Out::new(expr, DataType::Float64)
        }
        _ => None,
    }
}

/// A comparison. Exact numbers are compared to 30 significant digits here
/// and to all 38 in Polars, which can only differ for a number holding more
/// than 30 — and the only operation that makes one is division, which is
/// not lowered. A `NaN` is greatest and equal to itself on both paths
/// (D56), and a comparison with nothing is nothing on both.
fn compare(op: BinOp, l: Out, r: Out) -> Option<Out> {
    let (l, r, _) = pair(l, r)?;
    let expr = match op {
        BinOp::Eq => l.eq(r),
        BinOp::Ne => l.neq(r),
        BinOp::Lt => l.lt(r),
        BinOp::Gt => l.gt(r),
        BinOp::Le => l.lt_eq(r),
        _ => l.gt_eq(r),
    };
    Out::new(expr, DataType::Boolean)
}

/// Two expressions at one dtype, for an operation that needs both sides to
/// be the same: the pair of them and the dtype they met at, or `None` where
/// they have no common dtype the engine would agree about.
fn pair(l: Out, r: Out) -> Option<(Expr, Expr, DataType)> {
    // Two quantities may be in two units, which a `when` would not keep.
    if l.unit.is_some() || r.unit.is_some() {
        return None;
    }
    let dtype = match (exact_scale(&l.dtype), exact_scale(&r.dtype)) {
        (Some(x), Some(y)) => decimal(x.max(y)),
        // For the reason `arith` gives: a decimal with a fractional part is
        // not made an `f64` the same way by the two paths.
        (Some(s), _) | (_, Some(s)) if s > 0 && (is_float(&l.dtype) || is_float(&r.dtype)) => {
            return None;
        }
        (x, y) if (x.is_some() || is_float(&l.dtype)) && (y.is_some() || is_float(&r.dtype)) => {
            DataType::Float64
        }
        // Text, a truth value, a date, a time of day, a date-time in the
        // file's own zone: the same dtype on both sides and nothing to
        // convert. A zone on the dtype is one column one zone (D70), which
        // waits for the column that carries it.
        _ if l.dtype == r.dtype && (holdable(&l.dtype) || zoned(&l.dtype)) => l.dtype.clone(),
        _ => return None,
    };
    Some((
        l.expr.strict_cast(dtype.clone()),
        r.expr.strict_cast(dtype.clone()),
        dtype,
    ))
}

/// The scale an exact number is held at, or `None` for a dtype that is not
/// one. A whole number is an exact number of scale nothing.
pub fn exact_scale(dtype: &DataType) -> Option<u32> {
    match dtype {
        DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::Int64
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32
        | DataType::UInt64 => Some(0),
        DataType::Decimal(_, scale) => Some(*scale as u32),
        _ => None,
    }
}

fn is_float(dtype: &DataType) -> bool {
    matches!(dtype, DataType::Float32 | DataType::Float64)
}

/// Whether a column holds a date, a time, a timestamp or a duration. An
/// extreme of one
/// is the extreme of the whole number it is held as, which is the order
/// `value::compare` puts two of them in, so `min` and `max` of such a
/// column are Polars' to take. A `Datetime` of another unit or in a zone is
/// not one a sheet holds and is left alone.
fn temporal(dtype: &DataType) -> bool {
    match dtype {
        DataType::Datetime(unit, zone) => *unit == TimeUnit::Microseconds && zone.is_none(),
        DataType::Date | DataType::Time => true,
        DataType::Duration(unit) => *unit == TimeUnit::Microseconds,
        _ => false,
    }
}

/// Whether a dtype is a date-time in microseconds in a zone: the instants
/// of a column that declares one, or that a Parquet file holds in one.
fn zoned(dtype: &DataType) -> bool {
    matches!(dtype, DataType::Datetime(TimeUnit::Microseconds, Some(_)))
}

/// Whether a dtype is one a sheet holds values of, with no conversion
/// either way: what [`crate::dtype::dtype`] names.
fn holdable(dtype: &DataType) -> bool {
    match dtype {
        DataType::Datetime(unit, zone) => *unit == TimeUnit::Microseconds && zone.is_none(),
        DataType::String | DataType::Boolean | DataType::Date | DataType::Time => true,
        DataType::Duration(unit) => *unit == TimeUnit::Microseconds,
        _ => false,
    }
}
