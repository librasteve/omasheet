// Copyright (c) 2026 Stephen Roe

//! The functions of OMX: what each is called, and what a person browsing
//! them is told. The checker and the function directory both read this.

use crate::types::S;

/// A function of one number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathFn {
    Abs,
    Sign,
    Round,
    RoundTiesAway,
    Floor,
    Ceil,
    Sqrt,
    Exp,
    Ln,
    Log10,
    Log2,
    Sin,
    Cos,
    Tan,
    Arcsin,
    Arccos,
    Arctan,
    Sinh,
    Cosh,
    Tanh,
    Arcsinh,
    Arccosh,
    Arctanh,
    Radians,
    Degrees,
    /// The real part of a complex number.
    Re,
    /// The imaginary part.
    Im,
    /// The complex conjugate.
    Conj,
    /// The angle of a complex number, in radians.
    Arg,
}

impl MathFn {
    /// The function directory is the one name table: an entry made with
    /// [`math_doc`] carries the `MathFn` it names.
    pub fn from_name(name: &str) -> Option<MathFn> {
        FUNCTIONS.iter().find(|f| f.name == name)?.math
    }

    pub fn name(self) -> &'static str {
        FUNCTIONS
            .iter()
            .find(|f| f.math == Some(self))
            .map_or("", |f| f.name)
    }

    /// Whether an exact number gives an exact result.
    pub fn is_exact(self) -> bool {
        matches!(
            self,
            MathFn::Abs
                | MathFn::Sign
                | MathFn::Round
                | MathFn::RoundTiesAway
                | MathFn::Floor
                | MathFn::Ceil
                | MathFn::Re
                | MathFn::Im
                | MathFn::Conj
        )
    }

    /// Whether the result is always a whole number, given an exact one.
    pub fn is_whole(self) -> bool {
        self.is_exact() && !matches!(self, MathFn::Abs | MathFn::Re | MathFn::Conj)
    }

    /// Whether the result of a real argument is an angle in radians: the
    /// inverse trigonometric functions, which `sin`, `cos` and `tan` take
    /// back.
    pub fn gives_angle(self) -> bool {
        matches!(self, MathFn::Arcsin | MathFn::Arccos | MathFn::Arctan)
    }

    /// Whether the argument is cast to `Float` first, as `x.Float()` does:
    /// the exponential, logarithmic and trigonometric functions, which
    /// give a `Float` whatever they are given.
    pub fn casts_to_float(self) -> bool {
        matches!(
            self,
            MathFn::Exp
                | MathFn::Ln
                | MathFn::Log10
                | MathFn::Log2
                | MathFn::Sin
                | MathFn::Cos
                | MathFn::Tan
                | MathFn::Arcsin
                | MathFn::Arccos
                | MathFn::Arctan
                | MathFn::Sinh
                | MathFn::Cosh
                | MathFn::Tanh
                | MathFn::Arcsinh
                | MathFn::Arccosh
                | MathFn::Arctanh
        )
    }

    /// Whether some real argument is outside the function's real domain,
    /// so that the result of a real number may be a `Complex`.
    pub fn may_leave_domain(self) -> bool {
        matches!(
            self,
            MathFn::Sqrt
                | MathFn::Ln
                | MathFn::Log10
                | MathFn::Log2
                | MathFn::Arcsin
                | MathFn::Arccos
                | MathFn::Arctanh
                | MathFn::Arccosh
        )
    }

    /// Whether a real argument is outside the function's real domain, where
    /// the principal value is a complex number. The boundary is inside (`ln(0)`
    /// is `-Inf`), and a `NaN` is outside nothing.
    pub fn leaves_domain(self, x: f64) -> bool {
        match self {
            MathFn::Sqrt | MathFn::Ln | MathFn::Log10 | MathFn::Log2 => x < 0.0,
            MathFn::Arcsin | MathFn::Arccos | MathFn::Arctanh => x.abs() > 1.0,
            MathFn::Arccosh => x < 1.0,
            _ => false,
        }
    }

    /// The type of the result for a complex number, or `None` if the
    /// function does not take one.
    pub fn of_complex(self) -> Option<S> {
        match self {
            MathFn::Abs | MathFn::Re | MathFn::Im | MathFn::Arg => Some(S::Float),
            MathFn::Round
            | MathFn::RoundTiesAway
            | MathFn::Floor
            | MathFn::Ceil
            | MathFn::Radians
            | MathFn::Degrees => None,
            _ => Some(S::Complex),
        }
    }

    /// The slope of the function at `x`, which is how far an uncertainty in
    /// `x` carries to the result, to first order.
    pub fn slope(self, x: f64) -> f64 {
        use std::f64::consts::{LN_2, LN_10, PI};
        match self {
            MathFn::Abs if x == 0.0 => 0.0,
            MathFn::Abs => x.signum(),
            MathFn::Sign
            | MathFn::Round
            | MathFn::RoundTiesAway
            | MathFn::Floor
            | MathFn::Ceil
            | MathFn::Im
            | MathFn::Arg => 0.0,
            MathFn::Re | MathFn::Conj => 1.0,
            MathFn::Sqrt => 0.5 / x.sqrt(),
            MathFn::Exp => x.exp(),
            MathFn::Ln => 1.0 / x,
            MathFn::Log10 => 1.0 / (x * LN_10),
            MathFn::Log2 => 1.0 / (x * LN_2),
            MathFn::Sin => x.cos(),
            MathFn::Cos => -x.sin(),
            MathFn::Tan => 1.0 / (x.cos() * x.cos()),
            MathFn::Arcsin => 1.0 / (1.0 - x * x).sqrt(),
            MathFn::Arccos => -1.0 / (1.0 - x * x).sqrt(),
            MathFn::Arctan => 1.0 / (1.0 + x * x),
            MathFn::Sinh => x.cosh(),
            MathFn::Cosh => x.sinh(),
            MathFn::Tanh => 1.0 - x.tanh() * x.tanh(),
            MathFn::Arcsinh => 1.0 / (x * x + 1.0).sqrt(),
            MathFn::Arccosh => 1.0 / (x * x - 1.0).sqrt(),
            MathFn::Arctanh => 1.0 / (1.0 - x * x),
            MathFn::Radians => PI / 180.0,
            MathFn::Degrees => 180.0 / PI,
        }
    }

    pub fn apply(self, x: f64) -> f64 {
        match self {
            MathFn::Abs => x.abs(),
            MathFn::Sign if x == 0.0 => 0.0,
            MathFn::Sign => x.signum(),
            MathFn::Round => x.round_ties_even(),
            MathFn::RoundTiesAway => x.round(),
            MathFn::Floor => x.floor(),
            MathFn::Ceil => x.ceil(),
            MathFn::Sqrt => x.sqrt(),
            MathFn::Exp => x.exp(),
            MathFn::Ln => x.ln(),
            MathFn::Log10 => x.log10(),
            MathFn::Log2 => x.log2(),
            MathFn::Sin => x.sin(),
            MathFn::Cos => x.cos(),
            MathFn::Tan => x.tan(),
            MathFn::Arcsin => x.asin(),
            MathFn::Arccos => x.acos(),
            MathFn::Arctan => x.atan(),
            MathFn::Sinh => x.sinh(),
            MathFn::Cosh => x.cosh(),
            MathFn::Tanh => x.tanh(),
            MathFn::Arcsinh => x.asinh(),
            MathFn::Arccosh => x.acosh(),
            MathFn::Arctanh => x.atanh(),
            MathFn::Radians => x.to_radians(),
            MathFn::Degrees => x.to_degrees(),
            MathFn::Re | MathFn::Conj => x,
            MathFn::Im => 0.0,
            MathFn::Arg if x < 0.0 => std::f64::consts::PI,
            MathFn::Arg => 0.0,
        }
    }
}

/// One entry of the function directory.
#[derive(Clone, Copy, Debug)]
pub struct FuncDoc {
    pub name: &'static str,
    pub category: &'static str,
    /// How it is written, such as `Sheet.Column.sum()`.
    pub usage: &'static str,
    pub summary: &'static str,
    /// The function of one real number this is the name of, where it is one.
    pub math: Option<MathFn>,
}

const fn doc(
    category: &'static str,
    name: &'static str,
    usage: &'static str,
    summary: &'static str,
) -> FuncDoc {
    FuncDoc {
        name,
        category,
        usage,
        summary,
        math: None,
    }
}

/// One entry for a function of one real number, which is also how
/// [`MathFn::from_name`] finds it.
const fn math_doc(
    category: &'static str,
    name: &'static str,
    usage: &'static str,
    summary: &'static str,
    math: MathFn,
) -> FuncDoc {
    FuncDoc {
        name,
        category,
        usage,
        summary,
        math: Some(math),
    }
}

const AGG: &str = "Aggregate";
const PIPE: &str = "Pipe";
const CONVERT: &str = "Convert";
const MATH: &str = "Math";
const LOG: &str = "Log & Exp";
const TRIG: &str = "Trigonometry";
const COMPLEX: &str = "Complex";
const TIME: &str = "Time & Date";
const UNITS: &str = "Units";
const BITWISE: &str = "Bitwise";
const LOGIC: &str = "Logic";
const COMPARE: &str = "Compare";
const TEXT: &str = "Text";
const WINDOW: &str = "Window";
const GEO: &str = "GPS";
const COLOR: &str = "Color";

/// What the function directory says first: how a function is written.
pub const INTRO: &str = "Functions are written =sum(x), many can also be used a method applied to an object e.g. \
     =x.sum().";

/// What the functions of each category are applied to, said under its heading.
pub const ABOUT: &[(&str, &str)] = &[
    (
        AGG,
        "Object: any collection - Sheet, Column, vector or cell block. For several: sum(A, B). \
         Empty(null) cells usually skipped.",
    ),
    (
        PIPE,
        "Left-hand side of pipe operator(|>): a Sheet or Column.",
    ),
    (
        MATH,
        "Object: any - a single cell, Sheet, Column, vector or a cell block. Usually must contain \
         a number.",
    ),
    (CONVERT, "Object: a Value."),
    (
        TEXT,
        "Object: text, a single cell or a Column. Strings in a formula are in 'single quotes'.",
    ),
    (LOG, "Takes: a number."),
    (TRIG, "Takes: a number as an angle in radians."),
    (
        COMPLEX,
        "Takes: a complex number such as 3+4i, or a real one, which has no imaginary part.",
    ),
    (
        GEO,
        "Object: a GPS point such as -0.1278,51.5074: longitude then latitude, in decimal degrees, with an altitude and a measure for GPS_PointXYZ and GPS_PointXYZM.",
    ),
    (
        COLOR,
        "Object: a Color such as #ff8800, oklch(70% 0.15 30) or <red>.",
    ),
    (TIME, "Object: Date, Clock, Datetime or Duration."),
    (
        WINDOW,
        "Object: a Column. A value for every row, read from the rows around it: in file order, or \
         in the order of a key, and within each partition: Amount.cum_sum(Date by Account).",
    ),
    (
        BITWISE,
        "Operators, not functions: written between two whole numbers, or before one. and, or \
         and not stay Boolean.",
    ),
    (
        COMPARE,
        "Operators, not functions: written between two numbers or two quantities.",
    ),
];

/// Every function, grouped by category in the order the directory shows them.
pub const FUNCTIONS: &[FuncDoc] = &[
    doc(AGG, "sum", ".sum()", "The total."),
    doc(AGG, "mean", ".mean()", "The average."),
    doc(
        AGG,
        "min",
        ".min()",
        "The smallest. Works on numbers, text order, dates and times.",
    ),
    doc(
        AGG,
        "max",
        ".max()",
        "The largest. Works on numbers, text order, dates and times.",
    ),
    doc(AGG, "count", ".count()", "Cells in a column or cell block."),
    doc(
        AGG,
        "len",
        ".len()",
        "Rows in a sheet, or cells in a column: empty ones included.",
    ),
    doc(
        AGG,
        "median",
        ".median()",
        "The middle value, or the mean of the two middle ones.",
    ),
    doc(
        AGG,
        "product",
        ".product()",
        "Every value multiplied together.",
    ),
    doc(AGG, "first", ".first()", "The first value, empty or not."),
    doc(AGG, "last", ".last()", "The last value, empty or not."),
    doc(
        AGG,
        "std",
        ".std()",
        "The standard deviation, of a sample. std(x, 0) is of a whole population.",
    ),
    doc(
        AGG,
        "var",
        ".var()",
        "The variance, of a sample. var(x, 0) is of a whole population.",
    ),
    doc(
        AGG,
        "quantile",
        ".quantile(0.9)",
        "The value a fraction of the way through the values in order: quantile(x, 0.5) is the \
         median.",
    ),
    doc(
        PIPE,
        "filter",
        "|> filter(Column == value)",
        "The rows for which a condition holds.",
    ),
    doc(
        PIPE,
        "select",
        "|> select(Column1, Column2)",
        "A sheet with only the named columns.",
    ),
    doc(
        PIPE,
        "head",
        "|> head(5)",
        "The first rows of a sheet, or cells of a column.",
    ),
    doc(
        PIPE,
        "tail",
        "|> tail(5)",
        "The last rows of a sheet, or cells of a column.",
    ),
    doc(
        PIPE,
        "shift",
        ".shift(1)",
        "The value a number of rows back, empty where there is no such row.",
    ),
    doc(
        PIPE,
        "sort",
        "|> sort(Column, desc)",
        "The rows of a sheet in the order of one or more columns, or the cells of a column in \
         their own order. Ascending unless the last word is desc; an empty cell comes first.",
    ),
    doc(
        PIPE,
        "group_by",
        "=sheet ByRegion := Sales |> group_by(Region) |> agg(Revenue.sum())",
        "The rows of a sheet in groups, one for each value of the key columns, for agg to work \
         out. It ends a sheet's formula, with agg after it.",
    ),
    doc(
        PIPE,
        "rollup",
        "=sheet ByPlace := Sales |> rollup(Region, City) |> agg(Revenue.sum())",
        "Like group_by, with the groups laid out as blocks: a head row for each group of the outer \
         keys, the rows of the groups inside it, and a summary row of the same aggregates at its \
         foot. It ends a sheet's formula, with agg after it.",
    ),
    doc(
        PIPE,
        "join",
        "=sheet Both := Sales |> join(Targets, Month, left)",
        "The rows of two sheets paired where their key columns are equal, a row for every pair. \
         Inner unless the last word is left, which keeps a row that matches none. An empty key \
         matches nothing. With a type name first, join('GPS', lon, lat), it makes a value of that \
         type from its parts, as split() gives them: a point, a Complex, a Datetime, a Fraction, a \
         Quantity (value, uncertainty, unit), a Color (lightness, chroma, alpha, hue) or a String \
         (delimiter, pieces).",
    ),
    doc(
        PIPE,
        "agg",
        "Sales |> group_by(Region) |> agg(Revenue.sum(), Orders := Item.len())",
        "A row for each group: the key columns, then an aggregate of each group's rows. \
         Revenue.sum() makes the column Revenue_sum, and Name := names it. The groups are in the \
         order of their keys.",
    ),
    doc(
        PIPE,
        "apply",
        "Orders |> group_by(Region) |> apply(Worth)",
        "A row for each group: the key columns, then what a function gives for the group's rows, \
         which it takes as a sheet. The column is named for the function, and Name := apply(Fn) \
         names it. The groups are in the order of their keys.",
    ),
    doc(MATH, "is_null", ".is_null()", "Whether a cell is empty."),
    doc(
        MATH,
        "is_not_null",
        ".is_not_null()",
        "Whether a cell holds a value.",
    ),
    doc(
        MATH,
        "is_nan",
        ".is_nan()",
        "Whether a cell holds NaN (Not a Number).",
    ),
    doc(
        MATH,
        "is_not_nan",
        ".is_not_nan()",
        "Whether a cell is not a NaN.",
    ),
    doc(
        LOGIC,
        "xor",
        "A xor B",
        "True when exactly one of two is true. Empty if either is.",
    ),
    doc(
        LOGIC,
        "nand",
        "A nand B",
        "Not both: the same as not (A and B).",
    ),
    doc(
        LOGIC,
        "nor",
        "A nor B",
        "Neither: the same as not (A or B).",
    ),
    doc(
        LOGIC,
        "all",
        ".all()",
        "True when every value in a column of Booleans is true. Empty values are left out, as for sum and count.",
    ),
    doc(
        LOGIC,
        "any",
        ".any()",
        "True when at least one value in a column of Booleans is true.",
    ),
    doc(
        LOGIC,
        "none",
        ".none()",
        "True when no value in a column of Booleans is true.",
    ),
    doc(
        MATH,
        "fill_null",
        "fill_null(x, 0)",
        "The value, or something else where it is empty. The same as x // 0.",
    ),
    doc(
        MATH,
        "is_in",
        "is_in(x, [1, 2, 3])",
        "Whether a value is one of several. The same as x in [1, 2, 3].",
    ),
    doc(
        MATH,
        "is_finite",
        ".is_finite()",
        "Whether a number is neither infinite nor NaN. An exact number always is.",
    ),
    doc(
        MATH,
        "is_infinite",
        ".is_infinite()",
        "Whether a number is Inf or -Inf.",
    ),
    doc(
        MATH,
        "is_unique",
        "Name.is_unique()",
        "Whether a value is the only one of its kind in its column.",
    ),
    doc(
        MATH,
        "is_duplicated",
        "Name.is_duplicated()",
        "Whether a value is in its column more than once.",
    ),
    doc(
        MATH,
        "is_first_distinct",
        "Name.is_first_distinct()",
        "Whether a value is the first of its kind in its column, going down.",
    ),
    doc(
        MATH,
        "is_last_distinct",
        "Name.is_last_distinct()",
        "Whether a value is the last of its kind in its column, going down.",
    ),
    doc(
        MATH,
        "succ",
        "succ(x)",
        "The next value: a number plus one, or the text in alphabetical order, AZ to BA.",
    ),
    doc(
        MATH,
        "factorial",
        "factorial(n)",
        "The product of the whole numbers from 1 to n, also written n!: 5! is 120.",
    ),
    math_doc(
        MATH,
        "abs",
        "abs(x)",
        "The size of a number without its sign, or the modulus of a complex number.",
        MathFn::Abs,
    ),
    math_doc(
        MATH,
        "sign",
        "sign(x)",
        "-1, 0 or 1 according to the sign of a number.",
        MathFn::Sign,
    ),
    math_doc(
        MATH,
        "round",
        "round(x, 2)",
        "The nearest whole number, or the nearest at count decimal places. A half goes to the even \
         digit, as Polars rounds: `round(2.5)` is 2, `round(3.5)` is 4 and `round(0.125, 2)` is \
         0.12.",
        MathFn::Round,
    ),
    math_doc(
        MATH,
        "round_ties_away",
        "round_ties_away(x)",
        "The nearest whole number, a half away from zero: `round_ties_away(2.5)` is 3 and \
         `round_ties_away(-2.5)` is -3.",
        MathFn::RoundTiesAway,
    ),
    math_doc(
        MATH,
        "floor",
        "floor(x)",
        "The largest whole number not above x.",
        MathFn::Floor,
    ),
    math_doc(
        MATH,
        "ceil",
        "ceil(x)",
        "The smallest whole number not below x.",
        MathFn::Ceil,
    ),
    math_doc(
        MATH,
        "sqrt",
        "sqrt(x)",
        "The square root, as a Float. A negative x gives a complex number: sqrt(-4) is 0+2i.",
        MathFn::Sqrt,
    ),
    doc(
        CONVERT,
        "fmt",
        "Price.fmt('.2f')",
        "A value, or each value of a column, as text in a format written as a column's is: \
         Price.fmt('.2f') shows 3.5 as 3.50, and Count.fmt('x') shows 255 as ff. The format \
         must suit the type.",
    ),
    doc(
        MATH,
        "rand",
        "rand()",
        "A random Float from 0 up to, but not including, 1: Raku's rand. rand() * 6 is from 0 up to 6.",
    ),
    doc(
        MATH,
        "roll",
        "Name.roll(3)",
        "Values taken at random from a column, one with no count, or a vector of that many. Each \
         is put back, so it may come again, as a die rolls: (1..6).roll(2).",
    ),
    doc(
        MATH,
        "pick",
        "Name.pick(3)",
        "Values taken at random from a column, one with no count, or a vector of that many. None \
         comes twice, and no more come than the column holds, as a hand is dealt: Name.pick(Name.len()) \
         shuffles it.",
    ),
    doc(
        CONVERT,
        "Integer",
        ".Integer()",
        "A whole number: truncates.",
    ),
    doc(
        CONVERT,
        "Hex",
        ".Hex()",
        "A whole number shown in hex, as Integer(x) gives it: 255 gives 0xff. Also written \
         Hex(x).",
    ),
    doc(
        CONVERT,
        "Rgb",
        ".Rgb()",
        "A whole number shown in hex with six digits at least, as CSS writes a color: \
         <blue>.Rgb() gives 0x0000ff, and 0x0000ff.Color() goes back. Also written Rgb(x).",
    ),
    doc(
        CONVERT,
        "Octal",
        ".Octal()",
        "A whole number shown in octal, as Integer(x) gives it: 15 gives 0o17. Also written \
         Octal(x).",
    ),
    doc(
        CONVERT,
        "Binary",
        ".Binary()",
        "A whole number shown in binary, as Integer(x) gives it: 5 gives 0b101. Also written \
         Binary(x).",
    ),
    doc(
        CONVERT,
        "Decimal",
        ".Decimal()",
        "An exact number shown as a decimal.",
    ),
    doc(
        CONVERT,
        "Fraction",
        ".Fraction()",
        "A Decimal shown as a fraction.",
    ),
    doc(
        CONVERT,
        "Percent",
        ".Percent()",
        "A Decimal shown as a percentage (%).",
    ),
    doc(CONVERT, "Float", ".Float()", "A floating-point number."),
    doc(CONVERT, "String", ".String()", "Any value as text."),
    doc(
        CONVERT,
        "Boolean",
        ".Boolean()",
        "true for a number that is not zero, false for zero.",
    ),
    doc(
        CONVERT,
        "Date",
        ".Date()",
        "The Date of a Datetime, or of text such as '2025-01-31'.",
    ),
    doc(
        CONVERT,
        "Clock",
        ".Clock()",
        "The Clock (time of day) of a Datetime, or of text such as '09:30'.",
    ),
    doc(
        CONVERT,
        "Duration",
        ".Duration()",
        "A Time, or a number of seconds, as an exact Duration: (90min).Duration() is PT1H30M.",
    ),
    doc(
        CONVERT,
        "Time",
        ".Time()",
        "A Duration as a Time of seconds, or a number given a unit of time: PT1H.Time() is 3600s.",
    ),
    doc(
        CONVERT,
        "Datetime",
        ".Datetime()",
        "A Date at midnight, or text such as '2025-01-31T09:30'.",
    ),
    doc(
        CONVERT,
        "cast",
        "cast(x, Int)",
        "A value as another type: the same as Int(x) and x.Int().",
    ),
    math_doc(
        LOG,
        "exp",
        "exp(x)",
        "e raised to the power x.",
        MathFn::Exp,
    ),
    math_doc(
        LOG,
        "ln",
        "ln(x)",
        "The natural logarithm. A negative x gives a complex number.",
        MathFn::Ln,
    ),
    math_doc(
        LOG,
        "log10",
        "log10(x)",
        "The logarithm to base 10. A negative x gives a complex number.",
        MathFn::Log10,
    ),
    math_doc(
        LOG,
        "log2",
        "log2(x)",
        "The logarithm to base 2. A negative x gives a complex number.",
        MathFn::Log2,
    ),
    math_doc(TRIG, "sin", "sin(x)", "The sine.", MathFn::Sin),
    math_doc(
        TRIG,
        "cos",
        "cos(x)",
        "The cosine of an angle in radians.",
        MathFn::Cos,
    ),
    math_doc(
        TRIG,
        "tan",
        "tan(x)",
        "The tangent of an angle in radians.",
        MathFn::Tan,
    ),
    math_doc(
        TRIG,
        "arcsin",
        "arcsin(x)",
        "The angle in radians whose sine is x. A real x beyond -1 to 1 gives a complex number. It is a quantity in rad, so .to('°') gives degrees.",
        MathFn::Arcsin,
    ),
    math_doc(
        TRIG,
        "arccos",
        "arccos(x)",
        "The angle in radians whose cosine is x. A real x beyond -1 to 1 gives a complex number. It is a quantity in rad, so .to('°') gives degrees.",
        MathFn::Arccos,
    ),
    math_doc(
        TRIG,
        "arctan",
        "arctan(x)",
        "The angle whose tangent is x, a quantity in rad: arctan(1).to('°') gives 45°.",
        MathFn::Arctan,
    ),
    math_doc(
        TRIG,
        "sinh",
        "sinh(x)",
        "The hyperbolic sine.",
        MathFn::Sinh,
    ),
    math_doc(
        TRIG,
        "cosh",
        "cosh(x)",
        "The hyperbolic cosine.",
        MathFn::Cosh,
    ),
    math_doc(
        TRIG,
        "tanh",
        "tanh(x)",
        "The hyperbolic tangent.",
        MathFn::Tanh,
    ),
    math_doc(
        TRIG,
        "arcsinh",
        "arcsinh(x)",
        "The inverse hyperbolic sine.",
        MathFn::Arcsinh,
    ),
    math_doc(
        TRIG,
        "arccosh",
        "arccosh(x)",
        "The inverse hyperbolic cosine. A real x below 1 gives a complex number.",
        MathFn::Arccosh,
    ),
    math_doc(
        TRIG,
        "arctanh",
        "arctanh(x)",
        "The inverse hyperbolic tangent. A real x beyond -1 to 1 gives a complex number.",
        MathFn::Arctanh,
    ),
    math_doc(
        TRIG,
        "radians",
        "radians(180)",
        "An angle in degrees, in radians.",
        MathFn::Radians,
    ),
    math_doc(
        TRIG,
        "degrees",
        "degrees(pi)",
        "An angle in radians, in degrees.",
        MathFn::Degrees,
    ),
    doc(
        COMPLEX,
        "Complex",
        "Complex(re, im)",
        "A complex number from its real and imaginary parts, or from a real number: x.Complex(). \
         Also written 3+4i.",
    ),
    math_doc(
        COMPLEX,
        "re",
        "re(z)",
        "The real part of a complex number.",
        MathFn::Re,
    ),
    math_doc(
        COMPLEX,
        "im",
        "im(z)",
        "The imaginary part of a complex number.",
        MathFn::Im,
    ),
    math_doc(
        COMPLEX,
        "conj",
        "conj(z)",
        "The complex conjugate: the imaginary part with its sign changed.",
        MathFn::Conj,
    ),
    math_doc(
        COMPLEX,
        "arg",
        "arg(z)",
        "The angle of a complex number, in radians from -pi to pi.",
        MathFn::Arg,
    ),
    doc(
        GEO,
        "GPS",
        "GPS(lon, lat)",
        "A point from its longitude and latitude in decimal degrees, as GeoParquet has them, or from text: x.GPS(). With a third part, an altitude in metres, it is a GPS_PointXYZ, and with a fourth, a measure, a GPS_PointXYZM.",
    ),
    doc(
        GEO,
        "lat",
        "Here.lat()",
        "The latitude of a point, in degrees.",
    ),
    doc(
        GEO,
        "lon",
        "Here.lon()",
        "The longitude of a point, in degrees.",
    ),
    doc(
        GEO,
        "split",
        "Value.split()",
        "The parts of a point, a complex number, a date-time, a fraction, a quantity or a color as a vector, in the order the type lists them; of a String, split(delimiter) gives its pieces.",
    ),
    doc(
        GEO,
        "alt",
        "Here.alt()",
        "The altitude of a GPS_PointXYZ or GPS_PointXYZM, a Length in metres.",
    ),
    doc(
        GEO,
        "measure",
        "Here.measure()",
        "The measure of a GPS_PointXYZM, a number.",
    ),
    doc(
        GEO,
        "distance",
        "Here.distance(There)",
        "The great-circle distance between two points, as a length (haversine, on a sphere of \
         radius 6371.0088 km). Of two colors, their difference in OKLab (ΔE OK).",
    ),
    doc(
        GEO,
        "bearing",
        "Here.bearing(There)",
        "The initial bearing from one point to another, an Angle in degrees from north, 0 to 360.",
    ),
    doc(
        COLOR,
        "Color",
        "Color('#ff8800')",
        "A color from CSS text: hex, rgb(), hsl(), lab(), lch(), oklab(), oklch() or a name; also x.Color().",
    ),
    doc(
        COLOR,
        "oklch",
        "oklch(0.7, 0.15, 30)",
        "A color from its lightness (0 to 1), chroma, hue in degrees and, if given, alpha.",
    ),
    doc(
        COLOR,
        "lightness",
        "Tint.lightness()",
        "The OKLCH lightness, 0 to 1.",
    ),
    doc(
        COLOR,
        "chroma",
        "Tint.chroma()",
        "The OKLCH chroma: 0 is grey.",
    ),
    doc(
        COLOR,
        "hue",
        "Tint.hue()",
        "The OKLCH hue, an Angle in degrees, 0 to 360.",
    ),
    doc(COLOR, "alpha", "Tint.alpha()", "The opacity, 0 to 1."),
    doc(
        COLOR,
        "mix",
        "Tint.mix(<white>, 0.5)",
        "A share of another color mixed in, in OKLab.",
    ),
    doc(
        TEXT,
        "starts_with",
        "Name.starts_with('A')",
        "Whether text starts with another. Name.starts_with('A'..'C') takes a range of first \
         letters.",
    ),
    doc(
        TEXT,
        "ends_with",
        "Name.ends_with('son')",
        "Whether text ends with another.",
    ),
    doc(
        TEXT,
        "contains",
        "Name.contains('an')",
        "Whether text holds another anywhere in it, exactly as written.",
    ),
    doc(
        TEXT,
        "matches",
        "Name.matches('^A.*n$')",
        "Whether text matches a regular expression anywhere in it.",
    ),
    doc(
        TEXT,
        "contains_any",
        "Name.contains_any(['an', 'en'])",
        "Whether text holds any of several others.",
    ),
    doc(
        TEXT,
        "len_chars",
        "Name.len_chars()",
        "The number of characters in text.",
    ),
    doc(
        TEXT,
        "to_lowercase",
        "Name.to_lowercase()",
        "Text in lower case: Name.to_lowercase().starts_with('a') ignores case.",
    ),
    doc(
        TEXT,
        "concat",
        "concat('a', x)",
        "Its arguments written as text and joined, a text as it is and any other value as String() writes it: concat('n=', 5) gives n=5. A template string, `n={5}`, is this.",
    ),
    doc(
        TEXT,
        "to_uppercase",
        "Name.to_uppercase()",
        "Text in upper case.",
    ),
    doc(
        TIME,
        "today",
        "today()",
        "The date now, in the file's time zone.",
    ),
    doc(
        TIME,
        "now",
        "now()",
        "The date and time now, in the file's time zone.",
    ),
    doc(TIME, "year", ".year()", "The year of a Date or Datetime."),
    doc(
        TIME,
        "is_leap_year",
        ".is_leap_year()",
        "Whether a Date or Datetime falls in a leap year.",
    ),
    doc(TIME, "month", ".month()", "The month, 1 to 12."),
    doc(TIME, "day", ".day()", "The day."),
    doc(
        TIME,
        "add_months",
        "add_months(x, n)",
        "A date n months on, keeping the day of the month, or the last day of a month too short. \
         Write it as x + n.month(), and x + n.year() for years.",
    ),
    doc(
        TIME,
        "month_end",
        "month_end(x)",
        "The last day of the month a date is in.",
    ),
    doc(
        TIME,
        "month_start",
        "month_start(x)",
        "The first day of the month a date is in.",
    ),
    doc(
        TIME,
        "quarter",
        ".quarter()",
        "The quarter of the year, 1 to 4.",
    ),
    doc(
        TIME,
        "week",
        ".week()",
        "The ISO week of the year, 1 to 53. A week belongs to the year its Thursday is in.",
    ),
    doc(
        TIME,
        "ordinal_day",
        ".ordinal_day()",
        "The day of the year, 1 to 366.",
    ),
    doc(
        TIME,
        "weekday",
        ".weekday()",
        "The day of the week, 1 for Monday to 7 for Sunday.",
    ),
    doc(TIME, "hour", ".hour()", "The hour, 0 to 23."),
    doc(TIME, "minute", ".minute()", "The minute."),
    doc(TIME, "second", ".second()", "The second."),
    doc(
        TIME,
        "millisecond",
        ".millisecond()",
        "The milliseconds left over after the second: 500 of 09:30:00.5.",
    ),
    doc(
        TIME,
        "microsecond",
        ".microsecond()",
        "The microseconds left over after the second: 500000 of 09:30:00.5.",
    ),
    doc(
        TIME,
        "nanosecond",
        ".nanosecond()",
        "The nanoseconds left over after the second of a Time: 500000000 of 09:30:00.5. A Datetime \
         is held to the microsecond, ends in 000.",
    ),
    doc(
        TIME,
        "total_days",
        ".total_days()",
        "A Duration in days, exactly: 0.5 of PT12H.",
    ),
    doc(
        TIME,
        "total_hours",
        ".total_hours()",
        "A Duration in hours, exactly: 1.5 of PT1H30M.",
    ),
    doc(
        TIME,
        "total_minutes",
        ".total_minutes()",
        "A Duration in minutes, exactly: 90 of PT1H30M.",
    ),
    doc(
        TIME,
        "total_seconds",
        ".total_seconds()",
        "A Duration in seconds, exactly: 0.5 of PT0.5S.",
    ),
    doc(TIME, "date", ".date()", "The Date part of a Datetime."),
    doc(TIME, "time", ".time()", "The Time partf of a Datetime."),
    doc(
        TIME,
        "convert_time_zone",
        ".convert_time_zone('Australia/Adelaide')",
        "The same instant on the clocks of a named time zone.",
    ),
    doc(
        UNITS,
        "to",
        ".to('g')",
        "A quantity in another unit of its dimension: 5kg.to('g') gives 5000g.",
    ),
    doc(
        UNITS,
        "unit",
        ".unit()",
        "The unit of a quantity as text: 5kg.unit() gives kg.",
    ),
    doc(
        UNITS,
        "value",
        ".value()",
        "The number of a quantity in its own unit, or of a plain number, without uncertainty: 10.5(3)kg.value() gives 10.5.",
    ),
    doc(
        UNITS,
        "uncertainty",
        ".uncertainty()",
        "The uncertainty of a quantity or a Scientific as a Float, in the unit value gives, and zero for a number with none: 10.5(3)kg.uncertainty() gives 0.3.",
    ),
    doc(
        UNITS,
        "dB",
        ".dB('amplitude')",
        "A ratio as a level in decibels, 10 log10 of a power ratio, or 20 log10 with 'amplitude' for a voltage or pressure ratio: 100.dB() gives 20dB.",
    ),
    doc(
        UNITS,
        "Bel",
        ".Bel('amplitude')",
        "A ratio as a level in bels, log10 of a power ratio, or twice that with 'amplitude': 100.Bel() gives 2Bel.",
    ),
    doc(
        UNITS,
        "ratio",
        ".ratio('amplitude')",
        "The ratio a level in dB or Bel stands for, of powers or with 'amplitude' of amplitudes: 20dB.ratio() gives 100.",
    ),
    doc(
        UNITS,
        "dms",
        ".dms(2)",
        "An angle as text in degrees, minutes and seconds, the seconds to the places given (none if left off): 45.5°.dms() gives 45°30′0″.",
    ),
    doc(
        TIME,
        "utc",
        ".utc()",
        "The same instant on the clocks of UTC.",
    ),
    doc(
        TIME,
        "local",
        ".local()",
        "The same instant on the clocks of this machine.",
    ),
    doc(
        TIME,
        "base_utc_offset",
        ".base_utc_offset()",
        "The seconds a Datetime is ahead of UTC.",
    ),
    doc(
        TIME,
        "time_zone",
        ".time_zone()",
        "The name of a Datetime's time zone.",
    ),
    // Operators, listed by their symbols, which no function can be named.
    doc(
        BITWISE,
        "+&",
        "a +& b",
        "Bitwise and: the bits set in both.",
    ),
    doc(
        BITWISE,
        "+|",
        "a +| b",
        "Bitwise or: the bits set in either.",
    ),
    doc(
        BITWISE,
        "+^",
        "a +^ b",
        "Bitwise xor: the bits set in one but not both.",
    ),
    doc(
        BITWISE,
        "+^a",
        "+^a",
        "The complement: every bit flipped, so +^0xff gives 0xffffffffffffff00.",
    ),
    doc(BITWISE, "+<", "a +< n", "Shift left by n bits, 0 to 63."),
    doc(
        BITWISE,
        "+>",
        "a +> n",
        "Shift right by n bits, keeping the sign: -16 +> 2 gives -4.",
    ),
    doc(
        COMPARE,
        "=~=",
        "a =~= b",
        "Equal to within 1e-15 of the larger, or of 1 where one is zero, as Raku's =~= is: sin(pi) =~= 0 is true where == is not. Uncertainties are ignored.",
    ),
    doc(
        WINDOW,
        "cum_sum",
        "Amount.cum_sum(Date by Account)",
        "The running total. An empty cell stays empty and is skipped.",
    ),
    doc(
        WINDOW,
        "cum_min",
        "Amount.cum_min(Date)",
        "The smallest so far.",
    ),
    doc(
        WINDOW,
        "cum_max",
        "Amount.cum_max(Date)",
        "The largest so far.",
    ),
    doc(
        WINDOW,
        "cum_prod",
        "Amount.cum_prod(Date)",
        "The running product.",
    ),
    doc(
        WINDOW,
        "cum_count",
        "Amount.cum_count(Date)",
        "How many values so far are not empty.",
    ),
    doc(
        WINDOW,
        "diff",
        "Amount.diff(1, Date)",
        "The change from the row n back (1 by default), empty where there is none.",
    ),
    doc(
        WINDOW,
        "pct_change",
        "Amount.pct_change(1, Date)",
        "The change from the row n back as a share of it, as a Float.",
    ),
    doc(
        WINDOW,
        "rank",
        "Score.rank(min, desc by Region)",
        "Each value's place in order. Ties: average (the default), min, max, dense or ordinal; desc ranks from the largest.",
    ),
    doc(
        WINDOW,
        "forward_fill",
        "Price.forward_fill(Date)",
        "Each empty cell takes the last value above it.",
    ),
    doc(
        WINDOW,
        "backward_fill",
        "Price.backward_fill(Date)",
        "Each empty cell takes the next value below it.",
    ),
    doc(
        WINDOW,
        "rolling_sum",
        "Amount.rolling_sum(3, Date)",
        "The total of the last n rows; empty until n rows are there.",
    ),
    doc(
        WINDOW,
        "rolling_mean",
        "Amount.rolling_mean(3, Date)",
        "The average of the last n rows.",
    ),
    doc(
        WINDOW,
        "rolling_min",
        "Amount.rolling_min(3, Date)",
        "The smallest of the last n rows.",
    ),
    doc(
        WINDOW,
        "rolling_max",
        "Amount.rolling_max(3, Date)",
        "The largest of the last n rows.",
    ),
    doc(
        WINDOW,
        "rolling_std",
        "Amount.rolling_std(3, Date)",
        "The standard deviation of the last n rows, of a sample.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_math_is_listed() {
        for (i, f) in FUNCTIONS.iter().enumerate() {
            assert!(
                !FUNCTIONS[..i].iter().any(|g| g.name == f.name),
                "{}",
                f.name
            );
            assert!(f.usage.contains(f.name), "{}", f.name);
        }
        // One table: a `MathFn` is found by the name it is listed under,
        // and is listed exactly once.
        for f in FUNCTIONS {
            if let Some(m) = f.math {
                assert_eq!(MathFn::from_name(f.name), Some(m), "{}", f.name);
                assert_eq!(m.name(), f.name);
            }
        }
        for m in [MathFn::Abs, MathFn::Round, MathFn::Arcsin, MathFn::Degrees] {
            assert!(!m.name().is_empty());
        }
    }
}
