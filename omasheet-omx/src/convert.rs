// Copyright (c) 2026 Stephen Roe

//! Conversions between the types: what `Integer(x)`, `Decimal(x)` and the rest
//! do.

use crate::ast::Lit;
use crate::decimal::Dec;
use crate::lexer::{Tok, lex};
use crate::rational::Rat;
use crate::types::{Base, QId, S};
use std::sync::Arc;

/// A whole number and a part written on their own, `2 3/4` or `-2 3/4`, as
/// the exact number they come to, `2.75`. The part may be more than one:
/// `5 7/3` is `7 1/3`. `None` if the text is anything else.
pub fn parse_mixed(text: &str) -> Option<Rat> {
    let toks = lex(text, 0, 0).ok()?;
    let toks: Vec<&Tok> = toks.iter().map(|t| &t.tok).collect();
    let (negative, rest) = match toks.as_slice() {
        [Tok::Minus, rest @ ..] => (true, rest),
        rest => (false, rest),
    };
    let [
        Tok::Int(whole, Base::Dec),
        Tok::Int(n, Base::Dec),
        Tok::Slash,
        Tok::Int(d, Base::Dec),
        Tok::Eof,
    ] = rest
    else {
        return None;
    };
    let part = Rat::new(*n as i128, *d as i128)?;
    let r = Rat::from_i64(*whole).add(&part);
    Some(if negative { r.neg() } else { r })
}

/// A fraction of two whole numbers written out, `-7/2`, either of which
/// may be as long as it likes: the form a `Fraction` is written in, so that
/// one too big for a token reads back to the digit. `None` unless the text is
/// just that, and one whose parts fit the lexer's own whole numbers is left to
/// it.
pub fn parse_big_fraction(text: &str) -> Option<Rat> {
    let (n, d) = text.split_once('/')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(n.strip_prefix('-').unwrap_or(n)) || !digits(d) {
        return None;
    }
    if n.parse::<i64>().is_ok() && d.parse::<i64>().is_ok() {
        return None;
    }
    let n = num_bigint::BigInt::parse_bytes(n.as_bytes(), 10)?;
    let d = num_bigint::BigInt::parse_bytes(d.as_bytes(), 10)?;
    Rat::from_big(n, d)
}

/// A `Complex` as it is written, `3+4i`, for a message.
pub fn complex_text(re: f64, im: f64) -> String {
    let sign = if im.is_sign_negative() && !im.is_nan() {
        '-'
    } else {
        '+'
    };
    let i = if im.is_finite() { "i" } else { "\\i" };
    format!("{re}{sign}{}{i}", im.abs())
}

/// A point as it is written, `-0.1278,51.5074`.
pub fn gps_text(g: &crate::gps::Gps) -> String {
    g.text()
}

/// A value written on its own, such as `42`, `-1/7`, `2 3/4`, `3+4i` or
/// `2025-01-31`. `None` if the text is anything else.
///
/// A number is not read with a unit or a scale after it (`5kg`, `1k.`): what
/// is imported stays text (add-si-units D236). A cell of an `.omx` file reads
/// them with [`parse_literal_with`].
pub fn parse_literal(text: &str) -> Option<Lit> {
    parse_literal_with(text, false)
}

/// As [`parse_literal`]; where `units` is true a number may be followed by an
/// SI unit or a scale: `5kg` is a quantity and `1k.` is 1000.
pub fn parse_literal_with(text: &str, units: bool) -> Option<Lit> {
    if let Some(c) = crate::color::inferred(text) {
        return Some(Lit::Color(Arc::new(c)));
    }
    // A point, `-0.1278,51.5074`: the longitude and the latitude have a
    // decimal point, so that `1,000` and `3,4` stay what they were.
    if let Some(g) = crate::gps::parse_inferred(text.trim()) {
        return Some(Lit::Gps(g));
    }
    if let Some(r) = parse_big_fraction(text) {
        return Some(Lit::Fraction(Arc::new(r)));
    }
    if let Some(r) = parse_mixed(text) {
        return Some(Lit::Fraction(Arc::new(r)));
    }
    let toks = crate::lexer::lex_with(text, 0, 0, units).ok()?;
    let toks: Vec<&Tok> = toks.iter().map(|t| &t.tok).collect();
    // A fraction of two whole numbers, `1/7`, is an exact number.
    let fraction =
        |n: i64, d: i64| Rat::new(n as i128, d as i128).map(|r| Lit::Fraction(Arc::new(r)));
    // A complex number: `4i`, `3+4i`, `-1.5-2i`.
    let real = |t: &Tok| match t {
        Tok::Int(n, _) => Some(*n as f64),
        // Read as the nearest `f64`, as the imaginary part is, so that a
        // part written from a `Float` reads back as that `Float`.
        Tok::Decimal(r) | Tok::Percent(r) => r.to_plain_string().parse().ok(),
        Tok::Float(f) => Some(*f),
        _ => None,
    };
    let (negative, rest) = match toks.as_slice() {
        [Tok::Minus, rest @ ..] => (true, rest),
        rest => (false, rest),
    };
    let sign = if negative { -1.0 } else { 1.0 };
    match rest {
        [Tok::Scientific(v, s), Tok::Eof] => return Some(Lit::Scientific(sign * v, *s)),
        [Tok::Quantity(v, s, u), Tok::Eof] => {
            return Some(Lit::Quantity(sign * v, *s, u.clone()));
        }
        // A quantity and its uncertainty: `90° ± 1°`, `5kg ± 300g`, and with
        // the unit on one side only, `90 ± 1°` or `90° ± 1`.
        [
            Tok::Quantity(v, v_s, u),
            Tok::PlusMinus,
            Tok::Quantity(s, s_s, su),
            Tok::Eof,
        ] => {
            // Money is not converted here: it takes the one currency.
            let money = siquant::Registry::builtin().rate(&u.to_string()).is_some();
            if *v_s != 0.0 || *s_s != 0.0 || u.dims() != su.dims() || (money && u != su) {
                return None;
            }
            let s = if u == su {
                *s
            } else {
                s * su.factor() / u.factor()
            };
            return (s >= 0.0).then(|| Lit::Quantity(sign * v, s, u.clone()));
        }
        [v, Tok::PlusMinus, Tok::Quantity(s, s_s, u), Tok::Eof] => {
            let v = real(v)?;
            return (*s_s == 0.0 && *s >= 0.0).then(|| Lit::Quantity(sign * v, *s, u.clone()));
        }
        [Tok::Quantity(v, v_s, u), Tok::PlusMinus, s, Tok::Eof] => {
            let s = real(s)?;
            return (*v_s == 0.0 && s >= 0.0).then(|| Lit::Quantity(sign * v, s, u.clone()));
        }
        [v, Tok::PlusMinus, s, Tok::Eof] => {
            let s = real(s)?;
            return (s >= 0.0)
                .then(|| Lit::Scientific(sign * real(v).unwrap_or(f64::NAN), s))
                .filter(|l| matches!(l, Lit::Scientific(v, _) if !v.is_nan()));
        }
        [Tok::Imag(im), Tok::Eof] => return Some(Lit::Complex(0.0, sign * im)),
        [re, op @ (Tok::Plus | Tok::Minus), Tok::Imag(im), Tok::Eof] => {
            let im = if **op == Tok::Minus { -im } else { *im };
            return Some(Lit::Complex(sign * real(re)?, im));
        }
        _ => {}
    }
    Some(match toks.as_slice() {
        [
            Tok::Int(n, Base::Dec),
            Tok::Slash,
            Tok::Int(d, Base::Dec),
            Tok::Eof,
        ] => fraction(*n, *d)?,
        [
            Tok::Minus,
            Tok::Int(n, Base::Dec),
            Tok::Slash,
            Tok::Int(d, Base::Dec),
            Tok::Eof,
        ] => fraction(-*n, *d)?,
        [Tok::Int(n, b), Tok::Eof] => Lit::Int(*n, *b),
        [Tok::Decimal(r), Tok::Eof] => Lit::Decimal(*r),
        [Tok::Percent(r), Tok::Eof] => Lit::Percent(*r),
        [Tok::Float(f), Tok::Eof] => Lit::Float(*f),
        [Tok::Minus, Tok::Int(n, b), Tok::Eof] => Lit::Int(-*n, *b),
        [Tok::Minus, Tok::Decimal(r), Tok::Eof] => Lit::Decimal(r.checked_neg()?),
        [Tok::Minus, Tok::Percent(r), Tok::Eof] => Lit::Percent(r.checked_neg()?),
        [Tok::Minus, Tok::Float(f), Tok::Eof] => Lit::Float(-*f),
        // A cell quotes its text with `"`; `'x'` in a cell is the text
        // with its apostrophes, as it is written (D168).
        [Tok::Text(s), Tok::Eof] => Lit::String(s.clone()),
        [Tok::Date(d), Tok::Eof] => Lit::Date(*d),
        [Tok::Clock(t), Tok::Eof] => Lit::Clock(*t),
        [Tok::Datetime(t), Tok::Eof] => Lit::Datetime(*t),
        [Tok::Duration(t), Tok::Eof] => Lit::Duration(*t),
        [Tok::Minus, Tok::Duration(t), Tok::Eof] => Lit::Duration(t.checked_neg()?),
        [Tok::True, Tok::Eof] => Lit::Boolean(true),
        [Tok::False, Tok::Eof] => Lit::Boolean(false),
        _ => return None,
    })
}

/// The dimension of money: the dollar to the first power.
fn money() -> siquant::Dim {
    siquant::Dim::of(siquant::Base::Currency)
}

pub fn lit_type(l: &Lit) -> S {
    match l {
        Lit::Int(_, b) => b.ty(),
        Lit::Decimal(_) => S::Decimal,
        Lit::Fraction(_) => S::Fraction,
        Lit::Percent(_) => S::Percent,
        Lit::Float(_) => S::Float,
        Lit::Scientific(..) => S::Scientific,
        Lit::Complex(..) => S::Complex,
        Lit::Gps(g) => S::gps_of(g.dims()).unwrap_or(S::Gps),
        Lit::Color(_) => S::Color,
        // Money has a type of its own, as a duration does; the rest are
        // a `Quantity`, whatever their kind.
        Lit::Quantity(_, _, unit) if unit.dims() == money() => {
            QId::from_name("Currency").map_or(S::Quantity(QId::ANY), S::Quantity)
        }
        Lit::Quantity(..) => S::Quantity(QId::ANY),
        Lit::String(_) => S::String,
        Lit::Boolean(_) => S::Boolean,
        Lit::Date(_) => S::Date,
        Lit::Clock(_) => S::Clock,
        Lit::Datetime(_) => S::Datetime,
        Lit::Duration(_) => S::Duration,
    }
}

/// How many digits a `Decimal` has room for before the point.
const WHOLE_DIGITS: i32 = 38 - crate::types::DEFAULT_SCALE as i32;

/// Why a number a `Decimal` has no room for before the point is refused.
fn too_large(said: &str) -> String {
    format!("{said} is too large for a Decimal, which holds {WHOLE_DIGITS} digits before the point")
}

/// Whether the number `d`, written `text`, fits a `Decimal`: it is held
/// exactly or it is refused, with why and what would hold it. This is the
/// gate for a cell; a conversion rounds instead.
pub fn fits(d: &Dec, text: &str) -> Result<(), (String, String)> {
    let scale = i32::from(crate::types::DEFAULT_SCALE);
    match d.rescale(scale) {
        None => Err((
            format!(
                "`{text}` is too large for `Decimal`, which holds {WHOLE_DIGITS} digits before the point"
            ),
            "use `Fraction`".to_string(),
        )),
        Some(r) if r.cmp_dec(*d) != std::cmp::Ordering::Equal => Err((
            format!("`{text}` has more places than `Decimal` keeps, which is {scale}"),
            "use `Fraction`".to_string(),
        )),
        Some(_) => Ok(()),
    }
}

/// The most places a decimal literal keeps as a `Decimal`: one with more is
/// the exact `Fraction` it comes to (decimal-and-fraction T11).
pub const MAX_INFERRED_SCALE: i32 = crate::types::DEFAULT_SCALE as i32;

/// A literal as the type it is inferred to be: a decimal a `Decimal` has no
/// room for, with more places than it keeps or more digits before the point,
/// is a `Fraction`, exactly; anything else is itself.
pub fn inferred(l: Lit) -> Lit {
    match l {
        Lit::Decimal(d) if fits(&d, "").is_err() => Lit::Fraction(Arc::new(Rat::from_dec(d))),
        other => other,
    }
}

/// The name of a type with `a` or `an` before it.
fn a(to: S) -> String {
    let article = if matches!(to, S::Int | S::Octal | S::Email) {
        "an"
    } else {
        "a"
    };
    format!("{article} {to}")
}

/// A value as the type `to`, as the conversion of that name gives it. A
/// fraction loses its fractional part as an `Integer`; text is read the way a
/// cell is. The error says why it cannot be done. Writing a value as `Text`
/// is not done here: how it is written is the engine's business.
pub fn convert(lit: &Lit, to: S) -> Result<Lit, String> {
    let from = lit_type(lit);
    let no = || Err(format!("{from} cannot be made {}", a(to)));
    let real = |l: &Lit| match l {
        Lit::Int(n, _) => Some(*n as f64),
        Lit::Decimal(r) | Lit::Percent(r) => Some(r.to_f64()),
        Lit::Fraction(r) => Some(r.to_f64()),
        Lit::Float(f) => Some(*f),
        Lit::Boolean(b) => Some(*b as u8 as f64),
        _ => None,
    };
    // A conversion to a `Decimal` rounds to its places, a tie to even. (A
    // cell of a `Decimal` column is refused more places instead: see
    // [`fits`].)
    let scale = i32::from(crate::types::DEFAULT_SCALE);
    if let (Lit::Decimal(d), S::Decimal) = (lit, to) {
        return d
            .rescale(scale)
            .map(Lit::Decimal)
            .ok_or_else(|| too_large(&d.to_plain_string()) + "; use Fraction");
    }
    if let (Lit::Int(n, _), S::Decimal) = (lit, to) {
        return Dec::from_i64(*n)
            .rescale(scale)
            .map(|_| lit.clone())
            .ok_or_else(|| too_large(&n.to_string()) + "; use Fraction");
    }
    if from == to || to == S::Any {
        return Ok(lit.clone());
    }
    // An uncertain value made a `Float` keeps its value and loses its
    // uncertainty.
    if let (Lit::Scientific(v, _), S::Float) = (lit, to) {
        return Ok(Lit::Float(*v));
    }
    // A `Complex` is a real number when its imaginary part is zero, and is
    // otherwise refused.
    if let Lit::Complex(re, im) = lit {
        if to == S::Boolean {
            return Ok(Lit::Boolean(*re != 0.0 || *im != 0.0));
        }
        if to.is_exact() || to == S::Float {
            return if *im == 0.0 {
                if to == S::Float {
                    Ok(Lit::Float(*re))
                } else {
                    // An exact number is made from the real part's value.
                    convert(&Lit::Float(*re), S::Decimal).and_then(|d| convert(&d, to))
                }
            } else {
                Err(format!(
                    "Cannot convert {} to {to}: imaginary part not zero",
                    complex_text(*re, *im)
                ))
            };
        }
    }
    // A fraction is the exact number it stands for, shown as a fraction, so it
    // is converted as that number is; and any exact number may be one.
    if to == S::Fraction {
        return match lit {
            Lit::Int(n, _) => Ok(Lit::Fraction(Arc::new(Rat::from_i64(*n)))),
            Lit::Decimal(r) | Lit::Percent(r) => Ok(Lit::Fraction(Arc::new(Rat::from_dec(*r)))),
            Lit::String(s) => parse_literal(s.trim())
                .filter(|l| !matches!(l, Lit::String(_)))
                .and_then(|l| convert(&l, to).ok())
                .ok_or_else(|| format!("`{s}` is not {}", a(to))),
            _ => no(),
        };
    }
    // A fraction as another type: whole numbers drop the part, a `Decimal`
    // rounds to its places, a `Float` is the nearest double, and anything
    // else is made from the nearest decimal.
    if let Lit::Fraction(r) = lit {
        let plain = match to {
            S::Float => Lit::Float(r.to_f64()),
            S::Int | S::Hex | S::Rgb | S::Octal | S::Binary => match r.trunc().to_i64() {
                Some(n) => Lit::Int(n, Base::Dec),
                None => return Err("the number is too large for an Integer".to_string()),
            },
            S::Decimal => {
                return r
                    .to_dec(i32::from(crate::types::DEFAULT_SCALE))
                    .map(Lit::Decimal)
                    .ok_or_else(|| too_large(&r.to_string()) + "; use Fraction");
            }
            S::Boolean => Lit::Boolean(!r.is_zero()),
            _ => match r.to_i64() {
                Some(n) => Lit::Int(n, Base::Dec),
                None => match r.to_dec(i32::from(crate::types::DEFAULT_SCALE)) {
                    Some(d) => Lit::Decimal(d),
                    None => return Err(format!("{r} is too large for a Decimal; use Fraction")),
                },
            },
        };
        return convert(&plain, to);
    }
    // The bases hold the same whole numbers, so a number goes through
    // decimal to be shown in another one.
    if let Lit::Int(n, b) = lit
        && *b != Base::Dec
    {
        return convert(&Lit::Int(*n, Base::Dec), to);
    }
    // A color as a number is its sRGB, `0xrrggbb`, with no alpha.
    if let (Lit::Color(c), S::Int | S::Hex | S::Rgb) = (lit, to) {
        let [r, g, b] = c.to_srgb().map(i64::from);
        return Ok(Lit::Int(r << 16 | g << 8 | b, Base::of(to)));
    }
    let base = Base::of(to);
    if base != Base::Dec {
        return match convert(lit, S::Int)? {
            Lit::Int(n, _) => Ok(Lit::Int(n, base)),
            _ => no(),
        };
    }
    Ok(match (lit, to) {
        // A narrower kind of text is the text itself, once it reads as one.
        // Surrounding space goes, as it does when text is read as a number.
        (Lit::String(s), S::Gps | S::GpsZ | S::GpsZm) => {
            match crate::text::parse_gps(s.trim()).filter(|g| g.dims() == to.gps_dims()) {
                Some(g) => Lit::Gps(g),
                None => return Err(format!("`{}` is not {}", s.trim(), a(to))),
            }
        }
        (Lit::Gps(g), S::String) => Lit::String(gps_text(g)),
        (Lit::String(s), S::Color) => match crate::color::read(s) {
            Some(Ok(c)) => Lit::Color(Arc::new(c)),
            Some(Err(why)) => return Err(format!("`{}` is not a Color: {why}", s.trim())),
            None => return Err(format!("`{}` is not a Color", s.trim())),
        },
        (Lit::Color(c), S::String) => Lit::String(c.text()),
        (Lit::Int(n, _), S::Color) => {
            if !(0..=0xff_ffff).contains(n) {
                return Err(format!("a Color is from 0x000000 to 0xffffff, found {n}"));
            }
            match crate::color::parse(&format!("#{n:06x}")) {
                Some(Ok(c)) => Lit::Color(Arc::new(c)),
                _ => return no(),
            }
        }
        (Lit::String(s), S::Url | S::Email | S::Uuid) => {
            let s = s.trim();
            let reads = match to {
                S::Url => crate::text::is_url(s),
                S::Email => crate::text::is_email(s),
                _ => crate::text::is_uuid(s),
            };
            if !reads {
                return Err(format!("`{s}` is not {}", a(to)));
            }
            Lit::String(s.to_string())
        }
        (Lit::String(s), _) => {
            let read = parse_literal(s.trim()).filter(|l| !matches!(l, Lit::String(_)));
            return read
                .and_then(|l| convert(&l, to).ok())
                .ok_or_else(|| format!("`{s}` is not {}", a(to)));
        }
        // A `Percent` is the number it stands for: `20%` is `0.2`.
        (Lit::Percent(r), S::Int | S::Decimal | S::Boolean) => {
            let plain = match r.to_i64() {
                Some(n) => Lit::Int(n, Base::Dec),
                None => Lit::Decimal(*r),
            };
            return convert(&plain, to);
        }
        (Lit::Int(n, _), S::Percent) => Lit::Percent(Dec::from_i64(*n)),
        (Lit::Decimal(r), S::Percent) => Lit::Percent(*r),
        (Lit::Int(n, _), S::Decimal) => Lit::Int(*n, Base::Dec),
        (Lit::Decimal(r), S::Int) => match r.trunc().to_i64() {
            Some(n) => Lit::Int(n, Base::Dec),
            None => return Err("the number is too large for an Integer".to_string()),
        },
        (Lit::Float(f), S::Int | S::Decimal | S::Percent) => match Dec::from_f64(*f) {
            Some(r) if to == S::Percent => Lit::Percent(r),
            Some(r) if to == S::Int => match r.trunc().to_i64() {
                Some(n) => Lit::Int(n, Base::Dec),
                None => return Err("the number is too large for an Integer".to_string()),
            },
            Some(r) => match r.to_i64() {
                Some(n) => Lit::Int(n, Base::Dec),
                None => Lit::Decimal(r),
            },
            None => {
                let name = match f {
                    f if f.is_nan() => "NaN",
                    f if *f > 0.0 => "Inf",
                    _ => "-Inf",
                };
                return Err(format!("{name} has no exact value"));
            }
        },
        (Lit::Boolean(b), S::Int | S::Decimal) => Lit::Int(*b as i64, Base::Dec),
        (Lit::Int(..) | Lit::Decimal(_) | Lit::Percent(_) | Lit::Boolean(_), S::Float) => {
            match real(lit) {
                Some(f) => Lit::Float(f),
                None => return no(),
            }
        }
        (
            Lit::Int(..) | Lit::Decimal(_) | Lit::Percent(_) | Lit::Boolean(_) | Lit::Float(_),
            S::Scientific,
        ) => match real(lit) {
            Some(f) => Lit::Scientific(f, 0.0),
            None => return no(),
        },
        (
            Lit::Int(..) | Lit::Decimal(_) | Lit::Percent(_) | Lit::Boolean(_) | Lit::Float(_),
            S::Complex,
        ) => match real(lit) {
            Some(f) => Lit::Complex(f, 0.0),
            None => return no(),
        },
        (Lit::Int(n, _), S::Boolean) => Lit::Boolean(*n != 0),
        (Lit::Decimal(r), S::Boolean) => Lit::Boolean(!r.is_zero()),
        (Lit::Float(f), S::Boolean) => Lit::Boolean(*f != 0.0),
        (Lit::Datetime(t), S::Date) => Lit::Date(crate::date::split_datetime(*t).0),
        (Lit::Datetime(t), S::Clock) => Lit::Clock(crate::date::split_datetime(*t).1),
        (Lit::Date(d), S::Datetime) => Lit::Datetime(*d as i64 * crate::date::DAY_MICROS),
        _ => return no(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_quantity_takes_a_plus_minus() {
        let read = |t| super::parse_literal_with(t, true);
        let want = read("90(1)°");
        assert!(want.is_some());
        for text in ["90° ± 1°", "90°± 1º", "90±1°", "90 ± 1°", "90° ± 1"] {
            assert_eq!(read(text), want, "{text}");
        }
        assert_eq!(read("5kg ± 1000g"), read("5kg ± 1kg"));
        assert!(read("5kg ± 1kg").is_some());
        assert!(!matches!(read("5kg ± 1m"), Some(super::Lit::Quantity(..))));
    }

    use super::*;

    #[test]
    fn a_cell_quotes_its_text_with_double_quotes() {
        assert_eq!(
            parse_literal("\"2 * 3\""),
            Some(Lit::String("2 * 3".into()))
        );
        // A cell in single quotes is that text, apostrophes and all (D168).
        assert_eq!(parse_literal("'x'"), None);
    }

    const TYPES: [S; 21] = [
        S::Int,
        S::Hex,
        S::Rgb,
        S::Octal,
        S::Binary,
        S::Decimal,
        S::Percent,
        S::Float,
        S::Complex,
        S::String,
        S::Boolean,
        S::Date,
        S::Clock,
        S::Datetime,
        S::Url,
        S::Email,
        S::Uuid,
        S::Gps,
        S::GpsZ,
        S::GpsZm,
        S::Color,
    ];

    fn lit(text: &str) -> Lit {
        parse_literal(text).unwrap()
    }

    #[test]
    fn converts_numbers() {
        assert_eq!(convert(&lit("19.99"), S::Int), Ok(lit("19")));
        assert_eq!(convert(&lit("-19.99"), S::Int), Ok(lit("-19")));
        assert_eq!(convert(&lit("1e-1"), S::Decimal), Ok(lit("0.1")));
        assert_eq!(convert(&lit("1/8"), S::Decimal), Ok(lit("0.125")));
        // A fraction is the number it stands for, as a `Decimal` or a `Fraction`.
        assert_eq!(
            convert(&lit("1/3"), S::Decimal),
            Ok(Lit::Decimal(Dec::parse("0.333333333333333333").unwrap()))
        );
        // It rounds a tie to even, where a cell would be refused.
        let fine = Dec::parse("0.1234567890123456785").unwrap();
        assert_eq!(
            convert(&Lit::Decimal(fine), S::Decimal),
            Ok(Lit::Decimal(Dec::parse("0.123456789012345678").unwrap()))
        );
        assert!(fits(&fine, "0.1234567890123456785").is_err());
        assert!(fits(&Dec::parse("0.125").unwrap(), "0.125").is_ok());
        // Past twenty digits before the point there is no room.
        assert!(fits(&Dec::parse("99999999999999999999").unwrap(), "").is_ok());
        assert!(fits(&Dec::parse("100000000000000000000").unwrap(), "").is_err());
        assert_eq!(convert(&lit("0.125"), S::Fraction), Ok(lit("1/8")));
        assert_eq!(
            convert(&lit("3"), S::Fraction),
            Ok(Lit::Fraction(Arc::new(Rat::from_i64(3))))
        );
        // A fraction of whole numbers is the exact number it stands for,
        // written as a fraction.
        assert_eq!(lit("7/3"), Lit::Fraction(Arc::new(Rat::new(7, 3).unwrap())));
        assert_eq!(convert(&lit("-22/7"), S::Int), Ok(lit("-3")));
        // A whole number and a part is the fraction they come to.
        assert_eq!(lit("2 3/4"), lit("11/4"));
        assert_eq!(lit("-2 3/4"), lit("-11/4"));
        assert_eq!(lit("0 1/3"), lit("1/3"));
        assert_eq!(lit("1_000 1/3"), lit("3001/3"));
        assert_eq!(lit("2 7/4"), lit("15/4"));
        assert_eq!(lit("5 7/3"), lit("22/3"));
        assert_eq!(lit("-5 7/3"), lit("-22/3"));
        assert_eq!(parse_literal("2 3/0"), None);
        assert_eq!(parse_literal("2 3"), None);
        assert_eq!(parse_literal("1 2 3/4"), None);
        assert_eq!(convert(&lit("1.5e3"), S::Int), Ok(lit("1500")));
        assert_eq!(convert(&lit("1/4"), S::Float), Ok(Lit::Float(0.25)));
        assert_eq!(convert(&lit("3"), S::Complex), Ok(Lit::Complex(3.0, 0.0)));
        // A Complex is a real number only when its imaginary part is zero.
        assert_eq!(convert(&lit("3+0i"), S::Int), Ok(lit("3")));
        assert!(convert(&lit("3+1e-16i"), S::Float).is_err());
        assert_eq!(
            convert(&lit("3+4i"), S::Float),
            Err("Cannot convert 3+4i to Float: imaginary part not zero".to_string())
        );
        assert_eq!(convert(&lit("3+4i"), S::Boolean), Ok(lit("true")));
        assert_eq!(convert(&lit("true"), S::Int), Ok(lit("1")));
        assert_eq!(convert(&lit("0.5"), S::Boolean), Ok(lit("true")));
        assert!(convert(&Lit::Float(f64::NAN), S::Int).is_err());
        // The bases hold the same whole numbers.
        assert_eq!(convert(&lit("255"), S::Hex), Ok(Lit::Int(255, Base::Hex)));
        // `Rgb` is hex with six digits at least, as CSS writes a color.
        assert_eq!(convert(&lit("255"), S::Rgb), Ok(Lit::Int(255, Base::Rgb)));
        assert_eq!(convert(&lit("0xff"), S::Rgb), Ok(Lit::Int(255, Base::Rgb)));
        assert_eq!(Base::Rgb.write(255), "0x0000ff");
        assert_eq!(Base::Rgb.write(0x1a1b26), "0x1a1b26");
        assert_eq!(Base::Hex.write(255), "0xff");
        assert_eq!(convert(&lit("0xff"), S::Int), Ok(lit("255")));
        assert_eq!(convert(&lit("0xff"), S::Binary), Ok(lit("0b11111111")));
        assert_eq!(convert(&lit("19.99"), S::Octal), Ok(lit("0o23")));
        assert_eq!(lit("-0xff"), Lit::Int(-255, Base::Hex));
        assert_eq!(lit_type(&lit("0b101")), S::Binary);
    }

    #[test]
    fn reads_text() {
        let text = |s: &str| Lit::String(s.to_string());
        assert_eq!(convert(&text(" 42 "), S::Int), Ok(lit("42")));
        assert_eq!(convert(&text("19.99"), S::Int), Ok(lit("19")));
        assert_eq!(convert(&text("20%"), S::Decimal), Ok(lit("0.2")));
        assert_eq!(convert(&text("20%"), S::Fraction), Ok(lit("1/5")));
        assert_eq!(convert(&text("16:10"), S::Clock), Ok(lit("16:10")));
        assert_eq!(convert(&text("2025-01-31"), S::Date), Ok(lit("2025-01-31")));
        assert_eq!(
            convert(&text("abc"), S::Int),
            Err("`abc` is not an Integer".to_string())
        );
        assert!(convert(&text("2025-01-31"), S::Int).is_err());
    }

    #[test]
    fn reads_the_narrower_kinds_of_text() {
        let text = |s: &str| Lit::String(s.to_string());
        let same = |s: &str, to| convert(&text(s), to) == Ok(text(s));
        assert!(same("https://example.com", S::Url));
        assert!(same("name@example.com", S::Email));
        assert!(same("7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f", S::Uuid));
        // Surrounding space goes, as it does when text is read as a number.
        assert_eq!(
            convert(&text(" name@example.com "), S::Email),
            Ok(text("name@example.com"))
        );
        assert_eq!(
            convert(&text("name"), S::Email),
            Err("`name` is not an Email".to_string())
        );
        assert_eq!(
            convert(&text("example.com"), S::Url),
            Err("`example.com` is not a Url".to_string())
        );
        // One kind of text is not another, and a number is none of them.
        assert!(convert(&text("https://example.com"), S::Email).is_err());
        assert!(convert(&lit("42"), S::Email).is_err());
        // Any of them is text, which is the engine's to write.
        assert_eq!(
            convert(&text("name@example.com"), S::String),
            Ok(text("name@example.com"))
        );
    }

    #[test]
    fn dates_and_times() {
        let moment = lit("2025-01-31T09:30");
        assert_eq!(convert(&moment, S::Date), Ok(lit("2025-01-31")));
        assert_eq!(convert(&moment, S::Clock), Ok(lit("09:30")));
        assert_eq!(
            convert(&lit("2025-01-31"), S::Datetime),
            Ok(lit("2025-01-31T00:00"))
        );
        assert_eq!(
            convert(&lit("09:30"), S::Date),
            Err("Clock cannot be made a Date".to_string())
        );
    }

    /// The checker and the conversion agree on what can be converted.
    #[test]
    fn agrees_with_the_types() {
        let samples = [
            lit("7"),
            lit("0xff"),
            lit("0.5"),
            // A fraction that ends: whether a `Fraction` is a `Decimal` depends
            // on the number, as whether text is a number depends on the text.
            lit("1/4"),
            lit("12.5%"),
            lit("1e-1"),
            lit("true"),
            lit("2025-01-31"),
            lit("09:30"),
            lit("2025-01-31T09:30"),
        ];
        for sample in &samples {
            let from = lit_type(sample);
            for to in TYPES {
                // Text is another matter: it depends on what the text says.
                if to == S::String {
                    continue;
                }
                assert_eq!(
                    convert(sample, to).is_ok(),
                    from.converts_to(to),
                    "{from} to {to}"
                );
            }
        }
    }
}
