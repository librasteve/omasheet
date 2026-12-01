// Copyright (c) 2026 Stephen Roe

//! Static types and shapes.

use std::fmt;
use std::rc::Rc;

/// Which quantity type a column or an expression has (add-si-units D232).
/// `QId::ANY` is a `Quantity`, of any dimension; any other id is one of
/// siquant's named types, `Length`, `Mass`, `Force`, ..., a `Quantity` whose
/// unit has that dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QId(pub u16);

impl QId {
    /// A quantity of any dimension.
    pub const ANY: QId = QId(0);

    /// The quantity type called `name`: `Quantity`, or a named dimension.
    pub fn from_name(name: &str) -> Option<QId> {
        if name == "Quantity" {
            return Some(QId::ANY);
        }
        let t = siquant::Registry::builtin().quantity_type(name)?;
        // A column of no dimension is a number, not a `Quantity`.
        (t.name() != "Dimensionless").then(|| QId(t.id() + 1))
    }

    /// The named type, `None` for `QId::ANY`.
    pub fn named(self) -> Option<siquant::QuantityType> {
        let index = self.0.checked_sub(1)?;
        siquant::Registry::builtin().quantity_type_by_id(index)
    }

    /// The name a column declares it by.
    pub fn name(self) -> String {
        self.named()
            .map_or_else(|| "Quantity".to_string(), |t| t.name().to_string())
    }

    /// Every name a column can be declared with, `Quantity` first.
    pub fn names() -> Vec<String> {
        let mut out = vec!["Quantity".to_string()];
        out.extend(
            siquant::Registry::builtin()
                .quantity_types()
                .map(|t| t.name().to_string())
                .filter(|n| n != "Dimensionless"),
        );
        out
    }
}

/// The scale of a bare `Decimal`: sixteen places. A `Decimal(38, 16)` holds up
/// to about 10^22.
pub const DEFAULT_SCALE: u8 = 16;

/// The most places a `Decimal` can keep: a `Decimal128` holds 38 digits.
pub const MAX_DECIMAL_SCALE: u8 = 38;

/// The type of a single value. `Any` is "not known until evaluation".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum S {
    Any,
    Int,
    /// A whole number shown in base 16: `0xff`. It holds whatever an `Int`
    /// does.
    Hex,
    /// A whole number shown in base 8: `0o17`. It holds whatever an `Int`
    /// does.
    Octal,
    /// A whole number shown in base 2: `0b101`. It holds whatever an `Int`
    /// does.
    Binary,
    /// An exact number that ends when written as a decimal: `19.99`. Every
    /// `Int` is one.
    Decimal(u8),
    /// An exact number shown as a fraction of whole numbers: `1/7`, and
    /// `2 3/4` for `2.75`. It holds whatever a `Decimal` does.
    Fraction,
    /// An exact number shown as so many in a hundred: `20%` is `1/5`. It
    /// holds whatever a `Decimal` does.
    Percent,
    Float,
    /// A number with a measurement uncertainty, `10.5(3)` or `10.5 ± 0.3`: a
    /// value and a standard deviation, each a `Float`. Above `Float` in the
    /// lattice.
    Scientific,
    /// A real and an imaginary part, each a `Float`: `3+4i`. Above `Float`
    /// in the lattice, with no order; stored in Parquet as a struct of two
    /// `Float64`s, `re` and `im`.
    Complex,
    /// A number with an SI unit, `5kg`: a value and an uncertainty, each a
    /// `Float`, and a unit. The id says which dimension a column holds; see
    /// [`QId`].
    Quantity(QId),
    String,
    Boolean,
    Date,
    Time,
    Datetime,
    /// A length of time, in microseconds: `PT1H30M`.
    Duration,
    /// Text that reads as a web address: a scheme, then the rest of the
    /// address. It holds whatever a `String` does.
    Url,
    /// Text that reads as an email address: one `@`, with a name before it
    /// and a domain after. It holds whatever a `String` does.
    Email,
    /// Text that reads as a UUID: `7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f`.
    /// It holds whatever a `String` does.
    Uuid,
}

impl S {
    /// A `Decimal` of the default scale.
    pub const DECIMAL: S = S::Decimal(DEFAULT_SCALE);

    /// A `Decimal` of any scale.
    pub fn is_decimal(self) -> bool {
        matches!(self, S::Decimal(_))
    }

    /// A type that can be written in a column schema.
    pub fn from_name(name: &str) -> Option<S> {
        // `Decimal[2]`: a decimal and the places it keeps.
        if let Some(n) = name
            .strip_prefix("Decimal[")
            .and_then(|r| r.strip_suffix(']'))
            .and_then(|n| n.trim().parse::<u8>().ok())
            && n <= MAX_DECIMAL_SCALE
        {
            return Some(S::Decimal(n));
        }
        Some(match name {
            "Integer" => S::Int,
            // `Int` is what this type was called before, and is still read
            // so that a file written then still opens. It is not written.
            "Int" => S::Int,
            "Hex" => S::Hex,
            "Octal" => S::Octal,
            "Binary" => S::Binary,
            "Decimal" => S::DECIMAL,
            "Fraction" => S::Fraction,
            "Percent" => S::Percent,
            "Float" => S::Float,
            "Scientific" => S::Scientific,
            "Complex" => S::Complex,
            "String" => S::String,
            "Date" => S::Date,
            "Time" => S::Time,
            "Datetime" => S::Datetime,
            "Duration" => S::Duration,
            "Boolean" => S::Boolean,
            "Url" => S::Url,
            "Email" => S::Email,
            "Uuid" => S::Uuid,
            _ => return QId::from_name(name).map(S::Quantity),
        })
    }

    pub fn is_numeric(self) -> bool {
        matches!(
            self,
            S::Any
                | S::Int
                | S::Hex
                | S::Octal
                | S::Binary
                | S::Decimal(_)
                | S::Fraction
                | S::Percent
                | S::Float
                | S::Scientific
                | S::Complex
        )
    }

    /// A number with a unit, of whichever dimension.
    pub fn is_quantity(self) -> bool {
        matches!(self, S::Quantity(_))
    }

    /// A whole number, in whichever base it is shown.
    pub fn is_int(self) -> bool {
        matches!(self, S::Int | S::Hex | S::Octal | S::Binary)
    }

    /// An exact number: a whole number, `Decimal`, `Fraction` or `Percent`.
    pub fn is_exact(self) -> bool {
        self.is_int() || matches!(self, S::Decimal(_) | S::Fraction | S::Percent)
    }

    /// A date, a time of day, or both.
    pub fn is_temporal(self) -> bool {
        matches!(self, S::Date | S::Time | S::Datetime)
    }

    /// Text, or one of the kinds of text that read as something narrower.
    pub fn is_text(self) -> bool {
        matches!(self, S::String | S::Url | S::Email | S::Uuid)
    }

    /// The type of `self + other`, or of `self - other` when `minus`, where
    /// at least one side is a date, a time or a duration. A whole number
    /// counts days next to a `Date` and seconds next to a `Time` or
    /// `Datetime`; two of a kind differ by a `Duration`. `None` if the two
    /// cannot be combined.
    pub fn shift(self, minus: bool, other: S) -> Option<S> {
        let timed = |t: S| t.is_temporal() || t == S::Duration;
        Some(match (self, other) {
            (S::Any, t) | (t, S::Any) if timed(t) => S::Any,
            (t, i) if t.is_temporal() && i.is_int() => t,
            (i, t) if t.is_temporal() && i.is_int() && !minus => t,
            (S::Date, S::Time) | (S::Time, S::Date) if !minus => S::Datetime,
            (a, b) if a == b && a.is_temporal() && minus => S::Duration,
            (t, S::Duration) if timed(t) => t,
            (S::Duration, t) if t.is_temporal() && !minus => t,
            _ => return None,
        })
    }

    fn rank(self) -> u8 {
        match self {
            S::Int | S::Hex | S::Octal | S::Binary | S::Decimal(_) | S::Fraction | S::Percent => 0,
            S::Float => 1,
            S::Scientific => 2,
            S::Complex => 3,
            _ => 4,
        }
    }

    /// The wider of two numeric types. `Hex`, `Octal` and `Binary` are
    /// `Integer`s, and `Percent` is a `Decimal`, shown another way: two of one
    /// type stay it, and two different members of a family are the family's
    /// own type. Exactness runs `Integer`, `Fraction`, `Decimal`: a `Fraction`
    /// beside a whole number is a `Fraction`, but beside a `Decimal` or a
    /// `Percent` it is a `Decimal`, exact only to its places. A `Float` beside
    /// any of them is a `Float`, and a `Complex` beside any number is a
    /// `Complex`.
    pub fn wider(self, other: S) -> S {
        if self == other {
            self
        } else if self.is_exact() && other.is_exact() {
            if self.is_int() && other.is_int() {
                S::Int
            } else if (self == S::Fraction && other.is_int())
                || (other == S::Fraction && self.is_int())
            {
                // A rational beside a whole number is a rational.
                S::Fraction
            } else {
                // Two decimals keep the places of the finer; a whole number
                // adds none; a fraction counts as a decimal of the default
                // scale.
                let places = |t: S| match t {
                    S::Decimal(n) => n,
                    t if t.is_int() => 0,
                    _ => DEFAULT_SCALE,
                };
                S::Decimal(places(self).max(places(other)))
            }
        } else if self.rank() >= other.rank() {
            self
        } else {
            other
        }
    }

    /// The common type of two values, or `None` if they cannot be mixed.
    pub fn join(self, other: S) -> Option<S> {
        if self == other {
            Some(self)
        } else if self == S::Any || other == S::Any {
            Some(S::Any)
        } else if self.is_numeric() && other.is_numeric() {
            Some(self.wider(other))
        } else if self.is_quantity() && other.is_quantity() {
            // Two named types, or a named one and a `Quantity`: the dimension
            // is checked when the values are.
            Some(S::Quantity(QId::ANY))
        } else if self.is_text() && other.is_text() {
            // Two kinds of text together are text, which both of them are.
            Some(S::String)
        } else {
            None
        }
    }

    /// Whether the conversion named `to` takes a value of type `self`. Text
    /// is read as whatever is asked for, and anything can be written as text.
    pub fn converts_to(self, to: S) -> bool {
        let number = self.is_exact() || matches!(self, S::Float | S::Scientific | S::Complex);
        let quantity = self.is_quantity();
        self == to
            || self == S::Any
            || self.is_text()
            || match to {
                S::Any | S::String => true,
                // Only text reads as one of these, and text is taken above.
                S::Url | S::Email | S::Uuid => false,
                S::Int
                | S::Hex
                | S::Octal
                | S::Binary
                | S::Decimal(_)
                | S::Fraction
                | S::Float
                | S::Scientific
                | S::Complex => {
                    // A quantity with no dimension is a number, which the
                    // value says when it is converted.
                    number
                        || self == S::Boolean
                        || (quantity && matches!(to, S::Float | S::Scientific))
                }
                // A number takes the kind's unit, or the one given: `Length(2.5)`,
                // `Length(2.5, 'km')`.
                S::Quantity(_) => quantity || number,
                S::Percent | S::Boolean => number,
                S::Date | S::Time => self == S::Datetime,
                S::Datetime => self == S::Date,
                // A quantity of time, or a number of the unit given (seconds
                // by default).
                S::Duration => quantity || number,
            }
    }

    /// Whether a value of type `self` may be stored where `to` is declared:
    /// only a value of that type, with no conversion that was not asked for.
    pub fn assignable_to(self, to: S) -> bool {
        self == to
            || self == S::Any
            || to == S::Any
            // The places a `Decimal` keeps do not make it another type.
            || matches!((self, to), (S::Decimal(_), S::Decimal(_)))
            // A `Length` is a `Quantity`, and a `Quantity` may be a `Length`:
            // the dimension is checked when the value is.
            || (self.is_quantity() && to.is_quantity())
            // A quantity of time may be a `Duration`, which holds it as
            // seconds where it has an uncertainty: its dimension is checked
            // when the value is.
            || (self.is_quantity() && to == S::Duration)
    }

    /// Whether data a file holds as `self` may be read into a column declared
    /// `to`: the declaration says how the data is to be read.
    pub fn reads_as(self, to: S) -> bool {
        self.assignable_to(to)
            || (self.is_exact() && to.is_exact() && (!to.is_int() || self.is_int()))
            || (self.is_text() && to == S::String)
    }
}

impl fmt::Display for S {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let S::Quantity(q) = self {
            return f.write_str(&q.name());
        }
        // A scale other than the default is part of the name.
        if let S::Decimal(n) = self
            && *n != DEFAULT_SCALE
        {
            return write!(f, "Decimal[{n}]");
        }
        f.write_str(match self {
            S::Any => "Any",
            S::Int => "Integer",
            S::Hex => "Hex",
            S::Octal => "Octal",
            S::Binary => "Binary",
            S::Decimal(_) => "Decimal",
            S::Fraction => "Fraction",
            S::Percent => "Percent",
            S::Float => "Float",
            S::Scientific => "Scientific",
            S::Complex => "Complex",
            S::Quantity(_) => unreachable!("written above"),
            S::String => "String",
            S::Boolean => "Boolean",
            S::Date => "Date",
            S::Time => "Time",
            S::Datetime => "Datetime",
            S::Duration => "Duration",
            S::Url => "Url",
            S::Email => "Email",
            S::Uuid => "Uuid",
        })
    }
}

/// The base a whole number is written and shown in. Every base holds the
/// same numbers; it is the type that says which one a column shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Base {
    #[default]
    Dec,
    Hex,
    Oct,
    Bin,
}

impl Base {
    /// The base a type shows its whole numbers in: decimal for any but the
    /// three subtypes.
    pub fn of(s: S) -> Base {
        match s {
            S::Hex => Base::Hex,
            S::Octal => Base::Oct,
            S::Binary => Base::Bin,
            _ => Base::Dec,
        }
    }

    /// The type of a whole number written in this base.
    pub fn ty(self) -> S {
        match self {
            Base::Dec => S::Int,
            Base::Hex => S::Hex,
            Base::Oct => S::Octal,
            Base::Bin => S::Binary,
        }
    }

    pub fn radix(self) -> u32 {
        match self {
            Base::Dec => 10,
            Base::Hex => 16,
            Base::Oct => 8,
            Base::Bin => 2,
        }
    }

    /// What a number in this base is written after: `0x`, `0o` or `0b`,
    /// and nothing for decimal.
    pub fn prefix(self) -> &'static str {
        match self {
            Base::Dec => "",
            Base::Hex => "0x",
            Base::Oct => "0o",
            Base::Bin => "0b",
        }
    }

    /// `n` as it is written in this base, `-0xff` for -255. This reads back
    /// as the same number, where the two's complement it is shown as would
    /// not fit (D132).
    pub fn write(self, n: i64) -> String {
        let sign = if n < 0 { "-" } else { "" };
        let m = n.unsigned_abs();
        let digits = match self {
            Base::Dec => m.to_string(),
            Base::Hex => format!("{m:x}"),
            Base::Oct => format!("{m:o}"),
            Base::Bin => format!("{m:b}"),
        };
        format!("{sign}{}{digits}", self.prefix())
    }

    /// `n` as it is shown in this base: a negative one as its 64-bit two's
    /// complement, `0xffffffffffffff01` for -255 (D126).
    pub fn show(self, n: i64) -> String {
        match self {
            Base::Dec => n.to_string(),
            Base::Hex => format!("0x{n:x}"),
            Base::Oct => format!("0o{n:o}"),
            Base::Bin => format!("0b{n:b}"),
        }
    }
}

/// How a reference reaches the column it reads, relative to the row that
/// contains the reference. Drives cycle detection and calculation order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepKind {
    /// The same row.
    Same,
    /// Only rows strictly before the current row.
    Back,
    /// Only rows strictly after the current row.
    Fwd,
    /// One row fixed by number, such as `[B; 0]`. It can only be a cycle
    /// through that cell reading itself, which is found when it is
    /// calculated and is then named by its row.
    Fixed,
    /// Any rows.
    Whole,
    /// Any rows of a column of the same sheet, read by a window function
    /// (`cum_sum`, `diff`, `rank`...). It orders and finds cycles as `Whole`
    /// does; it differs in that a column that reads nothing else is still
    /// one Polars can calculate whole, in a frame of the sheet's columns.
    Frame,
}

/// A selection of rows and columns from one sheet of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetTy {
    pub sheet: usize,
    pub cols: Rc<Vec<usize>>,
    pub rows: Option<usize>,
    pub kind: DepKind,
}

/// The shape and type of an expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Any,
    Scalar(S),
    Vector(S, Option<usize>),
    Range,
    Sheet(SheetTy),
    Row(SheetTy),
}

impl Ty {
    /// A whole number, or what may turn out to be one.
    pub fn is_whole(&self) -> bool {
        match self {
            Ty::Any | Ty::Scalar(S::Any) => true,
            Ty::Scalar(s) => s.is_int(),
            _ => false,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Ty::Any => "a value of unknown type".into(),
            Ty::Scalar(S::Any) => "a single value".into(),
            Ty::Scalar(s) => format!("{s}"),
            Ty::Vector(S::Any, _) => "a vector".into(),
            Ty::Vector(s, _) => format!("a vector of {s}"),
            Ty::Range => "a range".into(),
            Ty::Sheet(_) => "a sheet".into(),
            Ty::Row(_) => "a row".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::S::*;
    use super::{DEFAULT_SCALE, S};

    /// A bare `Decimal`, which the glob above would make a constructor.
    #[allow(non_upper_case_globals)]
    const Decimal: S = S::Decimal(DEFAULT_SCALE);

    /// The tables of the type lattice: the number types, then each family.
    #[test]
    fn the_number_types_join_by_family() {
        // Integer, Decimal, Float: the more infectious wins.
        assert_eq!(Int.join(Decimal), Some(Decimal));
        assert_eq!(Int.join(Float), Some(Float));
        assert_eq!(Decimal.join(Float), Some(Float));
        // The radix types are Integers shown another way.
        assert_eq!(Hex.join(Hex), Some(Hex));
        for (a, b) in [
            (Hex, Octal),
            (Octal, Binary),
            (Binary, Hex),
            (Hex, Int),
            (Int, Octal),
        ] {
            assert_eq!(a.join(b), Some(Int), "{a} with {b}");
            assert_eq!(b.join(a), Some(Int), "{b} with {a}");
        }
        // A Percent is a Decimal shown another way; a Fraction is the exact
        // rational, which a whole number beside it leaves exact, and a
        // Decimal or Percent makes a Decimal.
        assert_eq!(Fraction.join(Fraction), Some(Fraction));
        assert_eq!(Percent.join(Percent), Some(Percent));
        for (a, b) in [(Fraction, Int), (Fraction, Hex)] {
            assert_eq!(a.join(b), Some(Fraction), "{a} with {b}");
            assert_eq!(b.join(a), Some(Fraction), "{b} with {a}");
        }
        for (a, b) in [
            (Fraction, Percent),
            (Fraction, Decimal),
            (Percent, Decimal),
            (Percent, Int),
        ] {
            assert_eq!(a.join(b), Some(Decimal), "{a} with {b}");
            assert_eq!(b.join(a), Some(Decimal), "{b} with {a}");
        }
        // A Float beside any of them is a Float.
        for a in [Fraction, Percent, Hex, Int, Decimal] {
            assert_eq!(a.join(Float), Some(Float), "{a} with Float");
        }
        // A Scientific beside any real number is a Scientific.
        for a in [
            Int, Hex, Octal, Binary, Decimal, Fraction, Percent, Float, Scientific,
        ] {
            assert_eq!(a.join(Scientific), Some(Scientific), "{a} with Scientific");
            assert_eq!(Scientific.join(a), Some(Scientific), "Scientific with {a}");
        }
        // A Complex beside any number is a Complex, and a family member
        // joins as its parent would.
        for a in [
            Int, Hex, Octal, Binary, Decimal, Fraction, Percent, Float, Scientific, Complex,
        ] {
            assert_eq!(a.join(Complex), Some(Complex), "{a} with Complex");
            assert_eq!(Complex.join(a), Some(Complex), "Complex with {a}");
        }
        assert_eq!(Complex.join(String), None);
        assert_eq!(Scientific.join(String), None);
        assert_eq!(Complex.join(Any), Some(Any));
        // A number with text is not a type of either: `Any` for a column.
        assert_eq!(Int.join(String), None);
        assert_eq!(String.join(String), Some(String));
        assert_eq!(Any.join(Fraction), Some(Any));
    }
}

#[cfg(test)]
mod scale_tests {
    use super::*;

    #[test]
    fn decimals_join_at_the_finer_scale() {
        assert_eq!(S::Decimal(2).join(S::Decimal(4)), Some(S::Decimal(4)));
        assert_eq!(S::Decimal(4).join(S::Decimal(2)), Some(S::Decimal(4)));
        assert_eq!(S::Int.join(S::Decimal(2)), Some(S::Decimal(2)));
        assert_eq!(S::Decimal(2).join(S::Float), Some(S::Float));
        assert_eq!(S::Decimal(2).join(S::Decimal(2)), Some(S::Decimal(2)));
    }

    #[test]
    fn a_scale_is_part_of_the_name_unless_it_is_the_default() {
        assert_eq!(S::DECIMAL.to_string(), "Decimal");
        assert_eq!(S::Decimal(2).to_string(), "Decimal[2]");
        assert_eq!(S::from_name("Decimal"), Some(S::DECIMAL));
    }
}
