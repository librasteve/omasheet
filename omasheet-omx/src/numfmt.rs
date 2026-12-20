// Copyright (c) 2026 Stephen Roe

//! Number formats: how a column of numbers is shown, written as a C `printf`
//! conversion without its `%`, `'.2f`, after the column's type in brackets:
//! `Price : Decimal['.2f]`.

use std::fmt;

use crate::types::S;

/// The widest a width or a precision may be written: enough for any number
/// a sheet shows, and few enough that one cannot ask for a cell of a
/// million spaces.
pub const MAX_WIDTH: usize = 999;

/// The letter that ends a conversion, which says how the number is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv {
    /// `d` or `i`: a whole number in decimal.
    Dec,
    /// `x` or `X`: in hex, its letters in capitals when `upper`.
    Hex { upper: bool },
    /// `o`: in octal.
    Oct,
    /// `b` or `B`: in binary, as C23 has it.
    Bin { upper: bool },
    /// `f` or `F`: with a fixed number of places.
    Fixed { upper: bool },
    /// `e` or `E`: in e notation.
    Exp { upper: bool },
    /// `g` or `G`: fixed or e notation, whichever is the shorter.
    General { upper: bool },
}

impl Conv {
    fn from_letter(c: char) -> Option<Conv> {
        Some(match c {
            'd' | 'i' => Conv::Dec,
            'x' => Conv::Hex { upper: false },
            'X' => Conv::Hex { upper: true },
            'o' => Conv::Oct,
            'b' => Conv::Bin { upper: false },
            'B' => Conv::Bin { upper: true },
            'f' => Conv::Fixed { upper: false },
            'F' => Conv::Fixed { upper: true },
            'e' => Conv::Exp { upper: false },
            'E' => Conv::Exp { upper: true },
            'g' => Conv::General { upper: false },
            'G' => Conv::General { upper: true },
            _ => return None,
        })
    }

    /// A conversion of a whole number.
    pub fn is_integer(self) -> bool {
        matches!(
            self,
            Conv::Dec | Conv::Hex { .. } | Conv::Oct | Conv::Bin { .. }
        )
    }

    /// Hex, octal or binary, which show a negative number as its two's
    /// complement.
    pub fn is_radix(self) -> bool {
        self.is_integer() && self != Conv::Dec
    }
}

/// A number format, as read from between the brackets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumFormat {
    /// `-`: on the left of its width, rather than the right.
    pub left: bool,
    /// `+`: a sign on every number, `+` on one that is not negative.
    pub plus: bool,
    /// ` `: a space where a number that is not negative has no sign.
    pub space: bool,
    /// `0`: the width made up with zeros after the sign, not spaces before.
    pub zero: bool,
    /// `'`: the whole part grouped in threes by the locale's separator.
    pub group: bool,
    /// `#`: the point kept where no digit follows it, and `0x`, `0` or `0b`
    /// before hex, octal or binary.
    pub alt: bool,
    pub width: Option<usize>,
    pub precision: Option<usize>,
    pub conv: Conv,
    /// `e-3`: the power of ten after an `e`, the same for every cell.
    pub exponent: Option<i32>,
    /// `; ppm`: the number shown in a scale, as that many of it, then its
    /// word: `Decimal[.1f; ppm]` shows 0.000005 as `5.0ppm`.
    pub scale: Option<&'static siquant::Scale>,
    /// The format as it was written, to write it back the same.
    text: String,
}

/// Why a format does not read, and where in it, in characters from its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatError {
    pub at: usize,
    pub len: usize,
    pub message: String,
}

fn error(at: usize, len: usize, message: impl Into<String>) -> FormatError {
    FormatError {
        at,
        len,
        message: message.into(),
    }
}

impl NumFormat {
    /// Whether it is a scale and nothing else, `; ppm`.
    pub fn is_scale_alone(&self) -> bool {
        self.scale.is_some() && self.text.trim_start().starts_with(';')
    }

    /// Read a format, as C reads one after its `%`: flags, a width, a
    /// precision and a conversion. What C leaves undefined is refused, as
    /// are the parts that have no meaning for the one number a cell holds:
    /// `*`, a length (`l`, `h`) and a position (`1$`).
    pub fn parse(whole: &str) -> Result<NumFormat, FormatError> {
        // A scale alone, `; ppm`, shows the number in full, as that many of it.
        if let Some((spec, word)) = whole.split_once(';')
            && spec.trim().is_empty()
        {
            let mut f = NumFormat::parse(&format!(".20g;{word}")).map_err(|mut e| {
                // The words are where they were written.
                e.at = e.at.saturating_sub(".20g".len() - spec.len());
                e
            })?;
            f.text = whole.to_string();
            return Ok(f);
        }
        let (text, scale) = match whole.split_once(';') {
            Some((spec, word)) => {
                let word = word.trim();
                let Some(sc) = siquant::scale_word(word) else {
                    return Err(error(
                        spec.len() + 1,
                        word.len().max(1),
                        format!("`{word}` is not a scale, as `ppm` is"),
                    ));
                };
                (spec, Some(sc))
            }
            None => (whole, None),
        };
        let bytes = text.as_bytes();
        let mut k = 0;
        let mut f = NumFormat {
            left: false,
            plus: false,
            space: false,
            zero: false,
            group: false,
            alt: false,
            width: None,
            precision: None,
            conv: Conv::Dec,
            exponent: None,
            scale,
            text: whole.to_string(),
        };
        if text.is_empty() {
            return Err(error(0, 0, "empty"));
        }
        while let Some(&b) = bytes.get(k) {
            match b {
                b'-' => f.left = true,
                b'+' => f.plus = true,
                b' ' => f.space = true,
                b'0' => f.zero = true,
                b'\'' => f.group = true,
                b'#' => f.alt = true,
                _ => break,
            }
            k += 1;
        }
        let number = |k: &mut usize| -> Result<Option<usize>, FormatError> {
            let start = *k;
            while bytes.get(*k).is_some_and(u8::is_ascii_digit) {
                *k += 1;
            }
            if *k == start {
                return Ok(None);
            }
            match text[start..*k].parse::<usize>() {
                Ok(n) if n <= MAX_WIDTH => Ok(Some(n)),
                _ => Err(error(
                    start,
                    *k - start,
                    format!("width or precision at most {MAX_WIDTH}"),
                )),
            }
        };
        f.width = number(&mut k)?;
        if bytes.get(k) == Some(&b'$') {
            return Err(error(k, 1, "no position: there is one number"));
        }
        if bytes.get(k) == Some(&b'.') {
            k += 1;
            // `.` alone is a precision of nought, as C has it.
            f.precision = Some(number(&mut k)?.unwrap_or(0));
        }
        let Some(c) = text[k..].chars().next() else {
            return Err(error(k, 0, "must end in a conversion, as 'd' or 'f'"));
        };
        let mut rest = k + c.len_utf8();
        match c {
            '*' => return Err(error(k, 1, "a width is a number, not `*`")),
            'h' | 'l' | 'L' | 'j' | 'z' | 't' => {
                return Err(error(k, 1, "no length: the type is the column's"));
            }
            _ => {}
        }
        f.conv = Conv::from_letter(c)
            .ok_or_else(|| error(k, c.len_utf8(), format!("`{c}` is not a conversion")))?;
        if matches!(f.conv, Conv::Exp { .. }) {
            let sign = usize::from(matches!(bytes.get(rest), Some(b'-' | b'+')));
            let digits = text[rest + sign..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            if digits > 0 {
                let end = rest + sign + digits;
                match text[rest..end].parse::<i32>() {
                    Ok(n) if n.abs() <= 300 => f.exponent = Some(n),
                    _ => return Err(error(rest, end - rest, "exponent at most 300")),
                }
                rest = end;
            }
        }
        if rest < text.len() {
            return Err(error(
                rest,
                text.len() - rest,
                "nothing after the conversion",
            ));
        }
        // Undefined in C, and so refused rather than given a meaning.
        if f.scale.is_some() && f.conv.is_integer() {
            return Err(error(0, k, "a scale needs a number with places, as `.1f`"));
        }
        if f.precision.is_some() && f.conv.is_integer() {
            return Err(error(
                0,
                k,
                format!("`{c}` is for whole numbers and takes no places: drop the `.`"),
            ));
        }
        if f.alt && f.conv == Conv::Dec {
            return Err(error(0, k, "`#` means nothing for `d` or `i`"));
        }
        if f.group && (f.conv.is_radix() || matches!(f.conv, Conv::Exp { .. })) {
            return Err(error(0, k, format!("`'` does not group `{c}`")));
        }
        Ok(f)
    }

    /// Whether a column of type `ty` takes this format: an `Integer` takes a
    /// conversion of a whole number, and a `Decimal`, a `Fraction` or a
    /// `Float` one of a number with places.
    pub fn takes(&self, ty: S) -> bool {
        match ty {
            // A type with a base of its own takes only that base.
            S::Hex | S::Rgb => matches!(self.conv, Conv::Hex { .. }),
            S::Octal => self.conv == Conv::Oct,
            S::Binary => matches!(self.conv, Conv::Bin { .. }),
            s if s.is_int() => self.conv.is_integer(),
            // Both parts of a `Complex` are shown by it, so no scale.
            S::Percent | S::Complex => !self.conv.is_integer() && self.scale.is_none(),
            S::Decimal | S::Fraction | S::Float => !self.conv.is_integer(),
            _ => false,
        }
    }

    /// The conversions a column of type `ty` takes, for a diagnostic, or
    /// `None` for a type that takes no format.
    pub fn conversions_of(ty: S) -> Option<&'static str> {
        match ty {
            S::Hex | S::Rgb => Some("`x` or `X`"),
            S::Octal => Some("`o`"),
            S::Binary => Some("`b` or `B`"),
            s if s.is_int() => Some("`d`, `i`, `x`, `X`, `o`, `b` or `B`"),
            S::Decimal | S::Fraction | S::Float | S::Percent | S::Complex => {
                Some("`f`, `F`, `e`, `E`, `g` or `G`")
            }
            _ => None,
        }
    }
}

impl fmt::Display for NumFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> NumFormat {
        NumFormat::parse(text).unwrap_or_else(|e| panic!("{text}: {e:?}"))
    }

    fn refused(text: &str) -> String {
        NumFormat::parse(text).expect_err(text).message
    }

    #[test]
    fn an_e_takes_a_fixed_exponent() {
        assert_eq!(read(".0e-2").exponent, Some(-2));
        assert_eq!(read("e3").exponent, Some(3));
        assert_eq!(read(".3e").exponent, None);
        assert!(NumFormat::parse(".2f-3").is_err());
        assert!(NumFormat::parse("e-").is_err());
        assert!(NumFormat::parse("e-999").is_err());
    }

    #[test]
    fn a_scale_follows_a_semicolon() {
        let f = read(".1f; ppm");
        assert_eq!(f.scale.map(|s| s.symbol.as_str()), Some("ppm"));
        assert_eq!(f.to_string(), ".1f; ppm");
        assert!(refused(".1f; foo").contains("not a scale"));
        assert!(refused("d; ppm").contains("places"));
        // A scale alone shows the number in full.
        let f = read("; ppm");
        assert_eq!(f.scale.map(|s| s.symbol.as_str()), Some("ppm"));
        assert_eq!(f.to_string(), "; ppm");
        assert!(refused("; foo").contains("not a scale"));
        assert!(!read(".1f; ppm").takes(S::Percent));
    }

    #[test]
    fn reads_flags_width_precision_and_conversion() {
        let f = read("+'015.2f");
        assert!(f.plus && f.group && f.zero && !f.left && !f.space && !f.alt);
        assert_eq!((f.width, f.precision), (Some(15), Some(2)));
        assert_eq!(f.conv, Conv::Fixed { upper: false });
        assert_eq!(f.to_string(), "+'015.2f");
        let f = read("-#8X");
        assert!(f.left && f.alt);
        assert_eq!(
            (f.width, f.precision, f.conv),
            (Some(8), None, Conv::Hex { upper: true })
        );
        assert_eq!(read(".f").precision, Some(0));
        assert_eq!(read("#b").conv, Conv::Bin { upper: false });
        assert_eq!(read("i").conv, Conv::Dec);
        assert_eq!(read(" G").conv, Conv::General { upper: true });
    }

    #[test]
    fn refuses_what_c_would_not_read() {
        assert!(refused("").contains("empty"));
        assert!(refused("8").contains("conversion"));
        assert!(refused(".2q").contains("`q`"));
        assert!(refused("s").contains("`s`"));
        assert!(refused("n").contains("`n`"));
        assert!(refused("*d").contains("`*`"));
        assert!(refused("ld").contains("length"));
        assert!(refused("1$d").contains("position"));
        assert!(refused("dd").contains("nothing after"));
        assert!(refused("1000d").contains("999"));
        assert!(refused("#d").contains("`#`"));
        assert!(refused("'x").contains("`'`"));
        assert!(refused("'e").contains("`'`"));
    }

    #[test]
    fn says_which_types_take_it() {
        assert!(read("x").takes(S::Int));
        // A type with a base of its own takes only that base.
        assert!(read("08X").takes(S::Hex));
        assert!(read("08b").takes(S::Binary));
        assert!(read("#o").takes(S::Octal));
        for (format, ty) in [
            ("d", S::Binary),
            ("x", S::Binary),
            ("b", S::Octal),
            ("o", S::Hex),
        ] {
            assert!(!read(format).takes(ty), "{format}");
        }
        assert!(!read(".2f").takes(S::Binary));
        assert!(!read("x").takes(S::Float));
        assert!(read(".2f").takes(S::Decimal));
        assert!(read("g").takes(S::Float));
        assert!(!read(".2f").takes(S::Int));
        assert!(!read("d").takes(S::String));
        assert!(!read("d").takes(S::Percent));
    }
}
