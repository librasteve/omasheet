// Copyright (c) 2026 Stephen Roe

//! The scenarios of the Phase 1 specs
//! (`openspec/changes/archive/add-omasheet-core`)
//! and of `align-polars-vocabulary`, one test per scenario where it can be
//! checked from the outside.

use omasheet_engine::eval::Attempt;
use omasheet_engine::omx::date::MICROS;
use omasheet_engine::omx::date::{Order, Style};
use omasheet_engine::omx::{compile, compile_expr};
use omasheet_engine::{Engine, Lowering, Options, eval, eval_with, lint, view, view_with};

const SALES: &str = "\
=sheet Sales

Month | Region | Revenue | Cost
Jan   | UK     | 100     | 60
Feb   | US     | 120     | 70
Mar   | UK     | 150     | 80
\n=end sheet\n";

/// Exact numbers in full: these tests are about values, not their display.
fn exact() -> Options {
    Options {
        exact: true,
        ..Options::default()
    }
}

/// `SALES` with formula columns, each `Name := expression` on a line of
/// `formulas`: the header row names them, with `*` for their cells.
fn sales_with(formulas: &str) -> String {
    let names: Vec<&str> = formulas
        .lines()
        .filter_map(|line| line.split_once(":=").map(|(name, _)| name.trim()))
        .collect();
    let mut file = String::new();
    for (i, line) in SALES.lines().filter(|l| *l != "=end sheet").enumerate() {
        file.push_str(line);
        if line.contains('|') {
            for name in &names {
                file.push_str(" | ");
                file.push_str(if i == 2 { name } else { "*" });
            }
        }
        file.push('\n');
    }
    format!("{file}\n{formulas}=end sheet\n")
}

/// Evaluate an expression with no file.
fn calc(expr: &str) -> String {
    let out = eval_with(None, "<expression>", expr, exact());
    assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
    out.output.trim_end().to_string()
}

/// Evaluate an expression against a file.
fn ask(file: &str, expr: &str) -> String {
    let out = eval_with(Some(("test.omx", file)), "<expression>", expr, exact());
    assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
    out.output.trim_end().to_string()
}

/// The first error from evaluating an expression.
fn calc_err(file: Option<&str>, expr: &str) -> String {
    let out = eval(file.map(|s| ("test.omx", s)), "<expression>", expr);
    assert!(!out.ok(), "`{expr}` should fail but gave {}", out.output);
    out.errors.join("\n")
}

fn shown(file: &str) -> String {
    let out = view_with("test.omx", file, exact());
    assert!(out.ok(), "view failed:\n{}", out.errors.join("\n"));
    out.output
}

fn lint_errors(file: &str) -> Vec<String> {
    lint("test.omx", file).errors
}

// ---- numerics ------------------------------------------------------------

#[test]
fn a_remainder_takes_the_sign_of_the_divisor() {
    assert_eq!(calc("7 % 3"), "1");
    assert_eq!(calc("(0 - 7) % 3"), "2");
    assert_eq!(calc("7 % (0 - 3)"), "-2");
    assert_eq!(calc("7.5 % 2"), "1.5");
    // It binds as `*` does, and is `NaN` by zero as `0/0` is.
    assert_eq!(calc("2 * 7 % 3"), "2");
    assert_eq!(calc("5 % 0"), "NaN");
    // Divisible by.
    assert_eq!(calc("9 % 3 == 0"), "true");
    assert_eq!(calc("10 % 3 == 0"), "false");
    // A percentage is still one, and is not a remainder.
    assert_eq!(calc("20% + 1"), "1.2");
}

#[test]
fn large_integers_keep_thirty_eight_digits_and_move_the_point() {
    // Past an `i64` a whole number is still exact, as a decimal.
    assert_eq!(calc("2 ** 64"), "18446744073709551616");
    let n = calc("10**37");
    assert_eq!(n.len(), 38);
    assert!(n.starts_with('1') && n[1..].chars().all(|c| c == '0'));
    // Past thirty-eight digits the point moves right of them, so a number
    // far larger than any Polars decimal is still an exact one, kept to the
    // digits it was given.
    let googol_cubed = calc("10**1000");
    // Held exactly, as the fraction it is, and written in full.
    assert!(googol_cubed.starts_with("1000") && googol_cubed.len() == 1001);
    // Past where the scale itself reaches there is nowhere to put it, and
    // that is said rather than wrapped or quietly rounded.
    assert!(calc_err(None, "10**2000000000 * 10**2000000000").contains("too large"));
}

#[test]
fn large_decimals_keep_every_digit_they_can() {
    // Thirty-eight digits in all, so a quotient this size has no room for
    // eighteen places, and stays the fraction it is.
    assert_eq!(calc("999999999999999999999 / 7"), "999999999999999999999/7");
}

#[test]
fn literals() {
    assert_eq!(calc("42.5 == 85/2"), "true");
    assert_eq!(calc("1_000_000.50 == 2000001/2"), "true");
    assert_eq!(calc("20% == 1/5"), "true");
    assert_eq!(calc("1e-100"), "1e-100");
}

#[test]
fn exact_arithmetic() {
    assert_eq!(calc("0.1 + 0.2"), "0.3");
    assert_eq!(calc("0.1 + 0.2 == 0.3"), "true");
    assert_eq!(calc("19.99 * 3 == 5997.0/100"), "true");
    // A decimal rounds at thirty-eight digits, and the last eight of those
    // are working room: they carry the rounding, and are neither compared
    // nor shown, so a third taken back out again is one.
    assert_eq!(calc("1.0 / 3 * 3"), "0.999999999999999999");
    // A quotient of whole numbers is exact, so it is one.
    assert_eq!(calc("1 / 3 * 3"), "1");
    // One that ends comes back exactly.
    assert_eq!(calc("1 / 8 * 8"), "1");
    // Two ways of reaching one number reach the same answer, which is what
    // the guard digits are for: without them these differ in their last
    // digit, since a seventh of one and a seventh of two round opposite ways.
    assert_eq!(calc("2.0/7 + 3.0/7 == 5.0/7"), "false");
    assert_eq!(calc("1.0/7 + 1.0/7 == 2.0/7"), "true");
    assert_eq!(calc("1.0/3 + 1.0/3 + 1.0/3 == 1"), "false");
    assert_eq!(calc("1.0/7 * 7 == 1"), "false");
    assert_eq!(calc("1.0/6 + 1.0/3 == 1.0/2"), "true");
}

#[test]
fn floating_point_is_asked_for_never_assumed() {
    assert_eq!(calc("(1.0/3).Float()"), "0.3333333333333333");
    assert_eq!(calc("(1/3).Float()"), "0.3333333333333333");
    assert_eq!(calc("Float(1) / 3"), "0.3333333333333333");
    // Exact arithmetic stays exact to the thirty digits it shows; it does
    // not fall back to floating point on its own.
    assert_eq!(
        calc("1.0/3 + 1/7 + 1/11 + 1/13 + 1/17"),
        "0.702846173434408728"
    );
    // A power is exact only for a whole exponent; any other is a Float.
    assert!(calc("2 ** 0.5").starts_with("1.41421"));
    assert!(calc_err(None, "approx(1/3)").contains("unknown function `approx`"));
}

/// A quotient that comes to a whole number goes where one is wanted.
#[test]
fn a_whole_quotient_is_a_whole_number() {
    assert_eq!(calc("[1, 2, 3][4/2]"), "3");
    assert_eq!(calc("[1, 2, 3, 4][0 .. 4/2]"), "[1, 2, 3]");
    assert_eq!(calc("round(3.14159, 4/2)"), "3.14");
    assert_eq!(calc("(10/5) +& 3"), "2");
    // One that does not is reported where it is used, not where it is typed.
    assert!(calc_err(None, "[1, 2, 3][5/2]").contains("whole number"));
    assert!(calc_err(None, "(10/4) +& 3").contains("whole number"));
    // `=1/1` is an Integer, so it fits an Integer column.
    let file = "=sheet T\n\nI : Integer\n\n| I |\n| - |\n| =1/1 |\n| =9/3 |\n\n=end sheet\n";
    assert!(lint_errors(file).is_empty(), "{:?}", lint_errors(file));
}

/// A division by zero is a `Float`: an exact column left to its cells takes
/// it, and a declared one says why it cannot.
#[test]
fn a_division_by_zero_makes_a_column_of_it_a_float() {
    let file = "=sheet T\n\n| U |\n| - |\n| =1/0 |\n| 2.5 |\n\n=end sheet\n";
    let view = shown(file);
    assert!(view.contains("Inf"), "{view}");
    let declared = "=sheet T\n\nU : Decimal\n\n| U |\n| - |\n| =1/0 |\n| 2.5 |\n\n=end sheet\n";
    let said = lint_errors(declared).join("\n");
    assert!(
        said.contains("`U` is `Decimal`, but this formula gives a `Float`"),
        "{said}"
    );
    assert!(said.contains("write `(...).Decimal()`"), "{said}");
    // And a `Float` column takes it, however it is written.
    let float =
        "=sheet T\n\nU : Float\n\n| U |\n| - |\n| =1/0 |\n| =0/0 |\n| =-1/0 |\n\n=end sheet\n";
    assert!(lint_errors(float).is_empty(), "{:?}", lint_errors(float));
    assert_eq!(ask(float, "T.U"), "[Inf, NaN, -Inf]");
}

/// A fraction is written in angle brackets in a formula.
#[test]
fn a_fraction_is_written_in_angle_brackets() {
    let show = |expr: &str| {
        let out = eval(None, "<expression>", expr);
        assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
        out.output.trim_end().to_string()
    };
    assert_eq!(calc("<1/10>"), "1/10");
    // In full a fraction is `n/d`; shown, it has its whole part.
    assert_eq!(calc("<2 3/4>"), "11/4");
    assert_eq!(show("<2 3/4>"), "11/4");
    assert_eq!(calc("-<3/4>"), "-3/4");
    assert_eq!(calc("<-2 3/4>"), "-11/4");
    assert_eq!(show("<-2 3/4>"), "-11/4");
    assert_eq!(calc("<1/10> + <1/10>"), "1/5");
    assert_eq!(calc("<1 1/2> * 2"), "3");
    // With a decimal it is a decimal; a bare quotient of whole numbers is a
    // fraction too, and one of decimals a decimal.
    assert_eq!(calc("<1/10> + 0.5"), "0.6");
    assert_eq!(calc("1/10 + 1/10"), "1/5");
    assert_eq!(calc("1.0/10 + 1.0/10"), "0.2");
    // A comparison is as it was.
    assert_eq!(calc("1 < 2"), "true");
    assert_eq!(calc("<1/10> < <1/5>"), "true");
    assert!(calc_err(None, "<1/0>").contains("denominator"));
    assert!(calc_err(None, "<1/10").contains("`>`"));
    // `+<` is a shift, and a sum with a fraction run into it says how to write one.
    for e in ["1+<1/10>", "<1/10>+<1/10>", "1+<2 3/4>"] {
        assert!(
            calc_err(None, e).contains("put a space after the `+`"),
            "{e}"
        );
    }
    assert_eq!(calc("<1/10> + <1/10>"), "1/5");
    assert_eq!(calc("1 +< 2"), "4");
}

/// `Decimal` is an exact number shown as a decimal, cut and marked where it
/// does not end.
#[test]
fn decimals() {
    // The literal says which: a decimal point or a fraction is a Decimal
    // and a `%` a Percent.
    for (expr, message) in [
        ("19.99 + true", "cannot apply `+` to Decimal and Boolean"),
        ("20% + true", "cannot apply `+` to Percent and Boolean"),
        // Sums, differences, products and quotients of decimals are
        // decimals, though a quotient need not end.
        (
            "19.99 * 3 - 0.5 + true",
            "cannot apply `+` to Decimal and Boolean",
        ),
        (
            "19.99 / 3 + true",
            "cannot apply `+` to Decimal and Boolean",
        ),
        (
            "19.99 + 1/7 + true",
            "cannot apply `+` to Decimal and Boolean",
        ),
    ] {
        let err = calc_err(None, expr);
        assert!(err.contains(message), "{expr}: {err}");
    }

    // A declared Decimal column takes decimals, and formulas that give
    // them, and nothing of another type.
    let prices = "=sheet P\n\nPrice : Decimal\n\nItem | Price | Half\n";
    assert!(
        lint_errors(&format!(
            "{prices}Tea | 4.50 | 1\nMug | 9.0 | 2\n\n=end sheet\n"
        ))
        .is_empty()
    );
    assert!(lint_errors(&format!("{prices}Tea | = Half * 1.5 | 1\n\n=end sheet\n")).is_empty());
    for other in ["9", "20%", "1/7", "= Half / 3"] {
        let errors = lint_errors(&format!("{prices}Tea | {other} | 1\n\n=end sheet\n"));
        assert!(!errors.is_empty(), "{other}");
    }

    // A power with a whole exponent written as it is keeps its base's type;
    // any other exponent may be negative, so a power of whole numbers is a Fraction.
    let powers = "=sheet W\n\nN : Int\nD : Decimal\n\nN | D\n";
    assert!(lint_errors(&format!("{powers}= 2 ** 64 | = 1.1 ** 2\n\n=end sheet\n")).is_empty());
    let errors = lint_errors(&format!("{powers}= 2 ** -1 | 1.0\n\n=end sheet\n"));
    assert!(
        errors[0].contains("`N` is `Integer`, but this formula gives a `Fraction`"),
        "{errors:?}"
    );
    assert!(lint_errors(&format!("{powers}2 | = 1.1 ** W[N; *]\n\n=end sheet\n")).is_empty());
    assert_eq!(calc("2 ** 64"), "18446744073709551616");

    // One that does not end is shown cut and marked.
    assert_eq!(calc("(1/8).Decimal()"), "0.125");
    assert_eq!(calc("(1.5e3).Decimal() + 0.5"), "1500.5");
    assert_eq!(calc("'20%'.Decimal()"), "0.2");
    let shown = |expr: &str| {
        let out = eval(None, "<expression>", expr);
        assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
        out.output.trim_end().to_string()
    };
    assert_eq!(shown("(1/3).Decimal()"), "0.333333333333333333");
    assert_eq!(shown("(1/3).Decimal() * 3"), "0.999999999999999999");
    let file = "=sheet P\n\nHalf : Decimal\n\nN | Half\n8 | = (1 / N).Decimal()\n3 | = (1 / N).Decimal()\n\n=end sheet\n";
    assert_eq!(ask(file, "P[Half; 0]"), "0.125");
    assert_eq!(ask(file, "P[Half; 1]"), "0.333333333333333333");

    // An average of decimals is a Decimal, as are their sum, least and
    // greatest.
    let file = "=sheet P\n\nPrice\n4.50\n9\n0.25\n\n=end sheet\n";
    assert!(calc_err(Some(file), "P.Price.sum() + true").contains("Decimal and Boolean"));
    assert!(calc_err(Some(file), "P.Price.max() + true").contains("Decimal and Boolean"));
    assert!(calc_err(Some(file), "P.Price.mean() + true").contains("Decimal and Boolean"));
    assert_eq!(ask(file, "P.Price.sum()"), "13.75");
}

/// A `Percent` is an exact number shown as so many in a hundred.
#[test]
fn percents() {
    assert_eq!(calc("20%"), "20%");
    assert_eq!(calc("-12.5%"), "-12.5%");
    assert_eq!(calc("20% == 0.2"), "true");

    // Two Percents give a Percent; anything else done with one gives the
    // plain number.
    assert_eq!(calc("20% + 5%"), "25%");
    assert_eq!(calc("20% - 5%"), "15%");
    assert_eq!(calc("-(20%)"), "-20%");
    assert_eq!(calc("abs(-20%)"), "20%");
    assert_eq!(calc("100 * 20%"), "20");
    assert_eq!(calc("20% * 50%"), "10%");
    assert_eq!(calc("20% * 0.5"), "0.1");
    assert_eq!(calc("1 + 20%"), "1.2");
    assert_eq!(calc("20% / 3"), "0.066666666666666667");
    assert_eq!(calc("[20%, 10%].sum()"), "30%");
    assert_eq!(calc("[20%, 10%, 10%].mean()"), "13.3333333333333333%");
    assert_eq!(calc("[20%, 10%].max()"), "20%");
    assert_eq!(calc("[20%, 1/3].sum()"), "0.533333333333333333");
    for (expr, message) in [
        ("20% + 5% + true", "cannot apply `+` to Percent and Boolean"),
        ("20% * 2 + true", "cannot apply `+` to Decimal and Boolean"),
        (
            "20% + 0.5 + true",
            "cannot apply `+` to Decimal and Boolean",
        ),
        (
            "20% + 1.5e0 + true",
            "cannot apply `+` to Float and Boolean",
        ),
    ] {
        let err = calc_err(None, expr);
        assert!(err.contains(message), "{expr}: {err}");
    }

    // `.Percent` takes any number. It is shown in full, as a `Decimal` is,
    // and `general` is what rounds it, to two places.
    let show = |expr: &str| {
        let out = eval(None, "<expression>", expr);
        assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
        out.output.trim_end().to_string()
    };
    assert_eq!(show("(5/12).Percent()"), "41.6666666666666667%");
    assert_eq!(show("(-5/12).Percent()"), "-41.6666666666666667%");
    assert_eq!(show("(1/3).Percent()"), "33.3333333333333333%");
    assert_eq!(show("(2/3).Percent()"), "66.6666666666666667%");
    assert_eq!(show("[20%, 10%, 10%].mean()"), "13.3333333333333333%");
    assert_eq!(show("(1/8).Percent()"), "12.5%");
    assert_eq!(show("0.12345%"), "0.12345%");
    assert_eq!(calc("0.12345%"), "0.12345%");
    assert_eq!(calc("(0.4).Percent()"), "40%");
    assert_eq!(calc("2.Percent()"), "200%");
    assert_eq!(calc("(1/8).Percent()"), "12.5%");
    assert_eq!(calc("(5/12).Percent()"), "41.6666666666666667%");
    // The last digit the twelfth left behind is a guard digit, so taking
    // the twelfth back out gives five.
    assert_eq!(calc("(5/12).Percent() * 12"), "5.000000000000000004");
    assert_eq!(calc("(5/12).Percent().String()"), "41.6666666666666667%");
    assert_eq!(calc("(1.5e-1).Percent()"), "15%");
    assert_eq!(calc("'20%'.Percent()"), "20%");
    assert_eq!(calc("20%.Decimal()"), "0.2");
    assert_eq!(calc("20%.Decimal()"), "0.2");
    assert_eq!(calc("150%.Int()"), "1");
    assert_eq!(calc("20%.Float()"), "0.2");

    // A Percent column takes any exact number, and shows it as a percentage.
    let file = "=sheet S\n\nMargin : Percent\nShare : Decimal\n\n\
                 Cost | Price | Rate | Margin | Share\n\
                 7 | 12 | 20% | * | 0.2\n3 | 5 | 0.5 | * | 0.3333333333\n\n\
                 Margin := ((Price - Cost) / Price).Percent()\n\n=end sheet\n";
    assert!(lint_errors(file).is_empty());
    assert_eq!(ask(file, "S.Margin"), "[41.6666666666666667%, 40%]");
    assert_eq!(ask(file, "S.Margin.mean()"), "40.8333333333333334%");
    // A column of percentages is a Percent column; one with a plain number
    // among them is a Decimal column.
    assert!(calc_err(Some(file), "S[Rate; 0] + true").contains("Decimal and Boolean"));
    assert_eq!(ask(file, "S.Rate"), "[20%, 0.5]");
    // In a Decimal column a percentage is the number it stands for.
    assert_eq!(ask(file, "S.Share"), "[0.2, 0.3333333333]");

    // What does not go in one.
    let rates = "=sheet R\n\nRate : Percent\nWhole : Int\nEnds : Decimal\n\nRate | Whole | Ends\n";
    assert!(
        lint_errors(&format!(
            "{rates}20% | 1 | 0.2\n40% | 2 | 0.5\n\n=end sheet\n"
        ))
        .is_empty()
    );
    let errors = lint_errors(&format!("{rates}hello | 1 | 1\n\n=end sheet\n"));
    assert!(
        errors[0].contains("`hello` is not a `Percent` literal"),
        "{errors:?}"
    );
    let errors = lint_errors(&format!("{rates}= 1.5e0 | 1 | 1\n\n=end sheet\n"));
    assert!(
        errors[0].contains("`Rate` is `Percent`, but this formula gives a `Float`"),
        "{errors:?}"
    );
    let errors = lint_errors(&format!("{rates}20% | 20% | 1\n\n=end sheet\n"));
    assert!(
        errors[0].contains("`20%` is a `Percent` literal, not an `Integer`"),
        "{errors:?}"
    );
    // In a Decimal column a percentage is the number it stands for.
    let file = format!("{rates}20% | 1 | = (Rate + 5%).Decimal()\n\n=end sheet\n");
    assert!(lint_errors(&file).is_empty());
}

/// A `Fraction` is an exact number shown as a fraction of whole numbers.
#[test]
fn fractions() {
    let show = |expr: &str| {
        let out = eval(None, "<expression>", expr);
        assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
        out.output.trim_end().to_string()
    };
    // A fraction is written <1/7> and is exact: shown as a fraction, with a
    // whole part where there is one; in full it is the fraction itself,
    // which is how a file writes one.
    assert_eq!(show("<1/7>"), "1/7");
    assert_eq!(show("<22/7>"), "22/7");
    assert_eq!(show("<-22/7>"), "-22/7");
    assert_eq!(show("(0.125).Fraction()"), "1/8");
    assert_eq!(show("(2.75).Fraction()"), "11/4");
    assert_eq!(show("3.Fraction()"), "3/1");
    assert_eq!(calc("<22/7>"), "22/7");
    assert_eq!(calc("(2.75).Fraction()"), "11/4");
    // Nothing is rounded, so what a seventh adds up to is exact, and a
    // seventh taken out again is whole.
    assert_eq!(show("<1/7> + <1/7>"), "2/7");
    assert_eq!(show("<2/7> + <3/7>"), "5/7");
    assert_eq!(show("<1/3> + <1/6>"), "1/2");
    assert_eq!(calc("<1/7> * 7 == 1"), "true");
    assert_eq!(calc("<1/3> + <1/3> + <1/3> == 1"), "true");
    // A quotient of decimals is rounded to its eighteen places, and a fraction
    // made of one is the fraction of what it came to.
    assert_eq!(
        calc("(1.0/7).Fraction()"),
        "142857142857142857/1000000000000000000"
    );
    assert_eq!(calc("(1/7).Fraction()"), "1/7");
    // Past the denominator it looks to, it is shown as a decimal.
    assert_eq!(show("<1/10000>"), "1/10000");
    assert_eq!(show("<1/10001>"), "1/10001");
    // A googol, and the reciprocal of a number past the atoms in the
    // universe: held exactly.
    assert_eq!(calc("<10> ** 100 * <1/10> ** 80"), "100000000000000000000");
    // A Fraction column shows its cells as fractions, whichever way they
    // were written, and two fractions give a fraction; a fraction with any
    // other number is a Decimal, declared a Fraction here to be shown as one.
    let file = "=sheet F\n\nYield : Fraction\nHalf : Fraction\n\nYield | Doubled | Half | Tripled\n\
                1/7 | * | * | *\n2 3/4 | * | * | *\n1/2 | * | * | *\n3/1 | * | * | *\n\
                Doubled := Yield + Yield\nHalf := Yield / 2\nTripled := Yield * 3\n\n=end sheet\n";
    assert!(lint_errors(file).is_empty(), "{:?}", lint_errors(file));
    assert_eq!(ask(file, "F.Yield"), "[1/7, 11/4, 1/2, 3]");
    assert_eq!(ask(file, "F.Doubled"), "[2/7, 11/2, 1, 6]");
    assert_eq!(ask(file, "F.Half"), "[1/14, 11/8, 1/4, 3/2]");
    assert_eq!(ask(file, "F.Tripled"), "[3/7, 33/4, 3/2, 9]");
    // It holds what a Decimal holds, so the two go either way.
    assert_eq!(calc("(1/7).Fraction() == 1/7"), "true");
    assert_eq!(calc("(1/7).Fraction().Decimal()"), "0.142857142857142857");
    assert!(
        !lint_errors("=sheet F\n\nA : Fraction\nB : Decimal\n\nA | B\n1/3 | 1/3\n\n=end sheet\n")
            .is_empty()
    );
    // What does not go in one.
    let errors = lint_errors("=sheet F\n\nA : Fraction\n\nA\nhello\n\n=end sheet\n");
    assert!(
        errors[0].contains("`hello` is not a `Fraction` literal"),
        "{errors:?}"
    );
}

#[test]
fn rationals_in_full() {
    assert_eq!(calc("175/4"), "175/4");
    assert_eq!(calc("1/3 + 1/3"), "2/3");
    assert_eq!(
        calc("333333333333333333333333333333/1000000000000000000000000000000"),
        "333333333333333333333333333333/1000000000000000000000000000000"
    );
    // A third taken back out again is a hundred: the nines it leaves are
    // all in the guard digits.
    assert_eq!(calc("100/3 * 3"), "100");
    assert_eq!(calc("100.0/3 * 3"), "99.999999999999999999");
    // A fraction of whole numbers is an exact `Decimal`, kept in lowest
    // terms, and one that is more than one is not split into parts.
    assert_eq!(
        calc("233333333333333333333333333333/100000000000000000000000000000"),
        "233333333333333333333333333333/100000000000000000000000000000"
    );
    // Thirty digits are shown, of the thirty-eight that are held, so a
    // literal written with more than thirty comes back to thirty.
    assert_eq!(
        calc("-157142857142857142857142857143/50000000000000000000000000000"),
        "-157142857142857142857142857143/50000000000000000000000000000"
    );
    assert_eq!(calc("10/6"), "5/3");
    assert_eq!(calc("10.0/6"), "1.666666666666666667");
    assert_eq!(calc("7/3 * 3"), "7");
    assert_eq!(calc("7.0/3 * 3"), "6.999999999999999999");
    assert_eq!(calc("(7/3).Int()"), "2");
    assert_eq!(calc("'22/7'.Decimal()"), "3.142857142857142857");
    // A whole number and a part may be written with a space, in a cell.
    assert_eq!(
        ask(
            "=sheet M\n\nA : Fraction\n\nA\n2 3/4\n\n=end sheet\n",
            "M[A; 0]"
        ),
        "11/4"
    );
    let file = "=sheet T\n\nA : Fraction\n\nA | Twice\n7/3 | *\n-22/7 | *\n9/3 | *\n\nTwice := A * 2\n\n=end sheet\n";
    assert!(lint_errors(file).is_empty());
    assert_eq!(ask(file, "T.A"), "[7/3, -22/7, 3]");
    assert_eq!(ask(file, "T.Twice"), "[14/3, -44/7, 6]");
    assert_eq!(ask(file, "T.A.sum()"), "46/21");
}

#[test]
fn display_of_rationals() {
    let show = |expr: &str| {
        let out = eval(None, "<expression>", expr);
        assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
        out.output.trim_end().to_string()
    };
    // A Decimal that ends is shown as that decimal in full.
    assert_eq!(show("175.0/4"), "43.75");
    assert_eq!(show("1.0/100000"), "0.00001");
    assert_eq!(show("-1.0/64"), "-0.015625");
    assert_eq!(show("19.99 * 3"), "59.97");
    assert_eq!(show("100.0/3 * 3"), "99.999999999999999999");
    // One that was rounded at the widest scale is cut and marked.
    assert_eq!(
        show("0.333333333333333333333333333333"),
        "333333333333333333333333333333/1000000000000000000000000000000"
    );
    assert_eq!(show("2.0/6 + 1.0/3"), "0.666666666666666666");
    assert_eq!(show("-7.0/3"), "-2.333333333333333333");
    assert_eq!(show("[1.0/3, 0.5]"), "[0.333333333333333333, 0.5]");
    // A Num is never rounded: shown with the fewest digits that give the
    // same Num back.
    assert_eq!(show("4.Float()"), "4e0");
    assert_eq!(show("(1.0/3).Float()"), "3.333333333333333e-1");
    assert_eq!(show("sqrt(2)"), "1.4142135623730951e0");
    assert_eq!(show("sqrt(2) * 1e20"), "1.4142135623730951e20");
    assert_eq!(show("sqrt(2).String()"), "1.4142135623730951");
    // Only the display: the value is exact still.
    assert_eq!(show("1.0/3 * 3 == 1"), "false");
    assert_eq!(show("(1.0/3).String()"), "0.333333333333333333");
}

#[test]
fn conversions() {
    // Every type name converts to that type, written three ways.
    assert_eq!(calc("Int(19.99)"), "19");
    assert_eq!(calc("19.99.Int()"), "19");
    assert_eq!(calc("(-19.99).Int()"), "-19");
    assert_eq!(calc("(10/4).Int() + 1"), "3");
    assert_eq!(calc("Int(1.5e3)"), "1500");
    assert_eq!(calc("Int(true) + Int(false)"), "1");
    assert_eq!(calc("Decimal(1e-1)"), "0.1");
    assert_eq!(calc("Decimal(Float(1.0/3)) == 1.0/3"), "false");
    assert_eq!(calc("7.Decimal() / 2"), "3.5");
    assert_eq!(calc("(1/4).Float()"), "0.25");
    assert_eq!(calc("(1.0/3).String()"), "0.333333333333333333");
    assert_eq!(calc("String(2025-01-31)"), "2025-01-31");
    assert_eq!(calc("Boolean(0)"), "false");
    assert_eq!(calc("0.5.Boolean()"), "true");
    // Text is read the way a cell is.
    assert_eq!(calc("Int('42') + 1"), "43");
    assert_eq!(calc("'20%'.Decimal()"), "0.2");
    assert_eq!(calc("Date('2025-01-31') + 1"), "2025-02-01");
    assert_eq!(calc("Boolean('true')"), "true");
    assert!(calc_err(None, "Int('abc')").contains("`abc` is not an Int"));
    // Dates and times.
    assert_eq!(calc("2025-01-31T09:30.Date()"), "2025-01-31");
    assert_eq!(calc("2025-01-31T09:30.Clock()"), "09:30");
    assert_eq!(calc("2025-01-31.Datetime()"), "2025-01-31T00:00");
    // Each value of a vector, and empty stays empty.
    assert_eq!(ask(SALES, "(Sales.Revenue / 7).Int()"), "[14, 17, 21]");
    assert_eq!(ask(SALES, "Sales.Revenue.Float().sum()"), "370");
    assert_eq!(
        ask("=sheet T\n\nA | B\n1.5 |\n\n=end sheet\n", "T.B.Int()"),
        "[empty]"
    );
    // What cannot be converted is caught before anything is calculated.
    assert!(calc_err(None, "Int(2025-01-31)").contains("`Int` cannot be applied to Date"));
    assert!(calc_err(Some(SALES), "Sales.Int").contains("has no column `Int`"));
}

// ---- omx-expressions -------------------------------------------------------

#[test]
fn reference_forms() {
    assert_eq!(ask(SALES, "Sales.Revenue"), "[100, 120, 150]");
    let err = calc_err(Some(SALES), "Revenue");
    assert!(err.contains("unknown name `Revenue`"), "{err}");
    assert!(err.contains("Sales.Revenue"), "{err}");
}

#[test]
fn selection() {
    assert_eq!(ask(SALES, "Sales[Revenue; 1]"), "120");
    assert_eq!(ask(SALES, "Sales[; 1].Revenue"), "120");
    assert_eq!(ask(SALES, "Sales[Revenue]"), "[100, 120, 150]");
    assert_eq!(
        ask(SALES, "Sales[; 2]"),
        "Month | Region | Revenue | Cost\n------|--------|---------|-----\nMar   | UK     |     150 |   80"
    );
    assert_eq!(
        ask(SALES, "Sales[2..3; 1..2]"),
        "Revenue | Cost\n--------|-----\n    120 |   70\n    150 |   80"
    );
}

#[test]
fn positional_indexing() {
    assert_eq!(ask(SALES, "Sales.Revenue[0]"), "100");
    assert_eq!(ask(SALES, "Sales.Revenue[-1]"), "150");
}

#[test]
fn ranges() {
    assert_eq!(ask(SALES, "Sales[; 0..2].len()"), "3");
    assert_eq!(ask(SALES, "Sales[; 0..^2].len()"), "2");
    assert_eq!(ask(SALES, "Sales[; 0^..2].len()"), "2");
    assert_eq!(ask(SALES, "Sales[; 0^..^2].len()"), "1");
    assert_eq!(ask(SALES, "Sales[; ^2].len()"), "2");
    assert_eq!(calc("sum(0^..10)"), "55");
    assert_eq!(calc("sum(^5)"), "10");
    assert_eq!(
        calc("[0 in 0^..10, 10 in 0^..10, 0 in ^5, 5 in ^5]"),
        "[false, true, true, false]"
    );
    let file = format!("const Rows = 1..2\nconst Cols = 2..3\n\n{SALES}");
    assert_eq!(
        ask(&file, "Sales[Cols; Rows]"),
        ask(SALES, "Sales[2..3; 1..2]")
    );
}

#[test]
fn row_cursor() {
    let file = sales_with(
        "Prev := Sales[Revenue; *-1]\nGrowth := Revenue / Sales[Revenue; *-1] - 1\nRunning := Sales[Revenue; 0..*].sum()\nWindow := Sales[Revenue; *-1..*].mean()\n",
    );
    assert_eq!(ask(&file, "Sales.Prev"), "[empty, 100, 120]");
    assert_eq!(ask(&file, "Sales.Growth"), "[empty, 1/5, 1/4]");
    assert_eq!(ask(&file, "Sales.Running"), "[100, 220, 370]");
    assert_eq!(ask(&file, "Sales.Window"), "[100, 110, 135]");
}

#[test]
fn cursor_needs_a_row() {
    let err = calc_err(Some(SALES), "Sales[Revenue; *-1]");
    assert!(err.contains("`*-1` needs a current row"), "{err}");
    let err = calc_err(Some(SALES), "Sales[Revenue; *]");
    assert!(err.contains("`*` needs a current row"), "{err}");
}

#[test]
fn cursor_survives_row_insertion() {
    let file = "=sheet T\n\nV | Prev\n1 | *\n5 | *\n2 | *\n\nPrev := T[V; *-1]\n\n=end sheet\n";
    assert_eq!(ask(file, "T.Prev"), "[empty, 1, 5]");
}

#[test]
fn predicate_selection() {
    assert_eq!(ask(SALES, "Sales[; Region == 'UK'].Revenue.sum()"), "250");
    let dated = "=sheet Sales\n\nDate | Region | Revenue\n2024-12-31 | UK | 1\n2025-03-01 | UK | 10\n2025-06-01 | US | 100\n2026-01-01 | UK | 1000\n\n=end sheet\n";
    let expr = "Sales[;\n    Region == 'UK' and\n    Date >= 2025-01-01 and\n    Date < 2026-01-01\n].Revenue.sum()";
    assert_eq!(ask(dated, expr), "10");
}

#[test]
fn datetime_columns() {
    let file = "=sheet Log\n\nAt : Datetime\n\nAt | N\n2025-03-01T09:30 | 1\n2025-03-01T17:45:10 | 10\n2025-03-02T00:00 | 100\n\n=end sheet\n";
    assert_eq!(
        ask(
            file,
            "Log[; At >= 2025-03-01T12:00 and At < 2025-03-02T00:00].N.sum()"
        ),
        "10"
    );
    assert_eq!(ask(file, "Log.At.max()"), "2025-03-02T00:00");
    assert_eq!(ask(file, "Log[At; 1]"), "2025-03-01T17:45:10");
    // An undeclared column infers Datetime from its cells.
    let inferred = file.replace("At : Datetime\n\n", "");
    assert_eq!(ask(&inferred, "Log.At.min()"), "2025-03-01T09:30");
    // A Date is not a Datetime.
    let err = calc_err(Some(file), "Log[; At >= 2025-03-01].N.sum()");
    assert!(err.contains("cannot compare Datetime and Date"), "{err}");
    let bad = "=sheet Log\n\nAt : Datetime\n\nAt\n2025-03-01\n\n=end sheet\n";
    let errs = lint_errors(bad);
    assert!(errs[0].contains("is not a `Datetime` literal"), "{errs:?}");
}

#[test]
fn time_columns() {
    let file =
        "=sheet Log\n\nAt : Clock\n\nAt | N\n09:30 | 1\n17:45:10 | 10\n00:00 | 100\n\n=end sheet\n";
    assert_eq!(ask(file, "Log[; At >= 09:30 and At < 18:00].N.sum()"), "11");
    assert_eq!(ask(file, "Log.At.max()"), "17:45:10");
    assert_eq!(ask(file, "Log[At; 0]"), "09:30");
    // An undeclared column infers Clock from its cells.
    let inferred = file.replace("At : Clock\n\n", "");
    assert_eq!(ask(&inferred, "Log.At.min()"), "00:00");
    let err = calc_err(Some(file), "Log[; At >= 2025-03-01].N.sum()");
    assert!(err.contains("cannot compare Clock and Date"), "{err}");
    let errs = lint_errors("=sheet Log\n\nAt : Clock\n\nAt\n9.30\n\n=end sheet\n");
    assert!(errs[0].contains("is not a `Clock` literal"), "{errs:?}");
    assert!(errs[0].contains("such as `09:30`"), "{errs:?}");
    assert!(calc_err(None, "24:00").contains("is not a real time"));
}

#[test]
fn durations() {
    // Written as ISO 8601, and shown the same way.
    assert_eq!(calc("09:00 + PT1H30M"), "10:30");
    assert_eq!(calc("09:00 - 10:30"), "-PT1H30M");
    assert_eq!(calc("-PT30M"), "-PT30M");
    assert_eq!(calc("P2W"), "P14D");
    assert_eq!(calc("PT0.5S + PT0.25S"), "PT0.75S");
    assert_eq!(calc("2025-01-31T09:30 + P1DT6H"), "2025-02-01T15:30");
    // Beside a date only the whole days count.
    assert_eq!(calc("2025-01-31 + PT36H"), "2025-02-01");
    assert_eq!(calc("2025-01-31 - P1D"), "2025-01-30");
    // Scaled by a number, and added up.
    assert_eq!(calc("PT1H * 3"), "PT3H");
    assert_eq!(calc("2 * PT45M"), "PT1H30M");
    assert_eq!(calc("P1D / 4"), "PT6H");
    assert_eq!(calc("PT1H / 0.5"), "PT2H");
    assert_eq!(calc("sum([PT1H, PT30M, PT15M])"), "PT1H45M");
    assert_eq!(calc("mean([PT1H, PT2H])"), "PT1H30M");
    // A number out of one, exactly.
    assert_eq!(calc("PT1H30M.total_hours()"), "1.5");
    assert_eq!(calc("PT1H30M.total_minutes()"), "90");
    assert_eq!(calc("PT12H.total_days()"), "0.5");
    assert_eq!(calc("PT0.5S.total_seconds()"), "0.5");
    assert_eq!(calc("PT1H < PT90M"), "true");
    assert_eq!(calc("Duration('PT1H')"), "PT1H");
    // A year and a month are not a fixed length.
    for text in ["P1Y", "P1M", "P1Y2D"] {
        let err = calc_err(None, text);
        assert!(err.contains("a duration holds no calendar units"), "{err}");
    }
    assert!(calc_err(None, "PT1H + 1").contains("cannot apply `+` to Duration and Integer"));
    assert!(calc_err(None, "PT1H - 09:00").contains("cannot apply `-` to Duration and Clock"));
    assert!(calc_err(None, "09:00.total_hours()").contains("`total_hours` needs a Duration"));
    // A name shaped otherwise is still a name.
    assert!(calc_err(None, "P1").contains("P1"));
    // Read from a column declared one, and from one that is not.
    let file = "=sheet Log\n\nTook : Duration\n\nTook\nPT1H\nPT30M\n\n=end sheet\n";
    assert_eq!(ask(file, "Log.Took.sum()"), "PT1H30M");
    assert_eq!(
        ask(&file.replace("Took : Duration\n\n", ""), "Log.Took.max()"),
        "PT1H"
    );
    let errs = lint_errors("=sheet Log\n\nTook : Duration\n\nTook\n09:30\n\n=end sheet\n");
    assert!(errs[0].contains("is not a `Duration` literal"), "{errs:?}");
}

#[test]
fn date_and_time_arithmetic() {
    // A whole number is days next to a Date, seconds next to the others,
    // and two of a kind differ by a Duration.
    assert_eq!(calc("2025-01-31 + 1"), "2025-02-01");
    assert_eq!(calc("7 + 2024-02-23"), "2024-03-01");
    assert_eq!(calc("2025-03-01 - 1"), "2025-02-28");
    assert_eq!(calc("2025-03-01 - 2024-03-01"), "P365D");
    assert_eq!(calc("2025-01-31T23:59 + 60"), "2025-02-01T00:00");
    assert_eq!(calc("2025-01-31T09:30 - 2025-01-30T09:00"), "P1DT30M");
    assert_eq!(calc("17:05 - 09:00"), "PT8H5M");
    // A time of day goes round midnight.
    assert_eq!(calc("23:30 + 3600"), "00:30");
    assert_eq!(calc("00:15 - 1800"), "23:45");
    assert_eq!(calc("2025-01-31 + 09:30"), "2025-01-31T09:30");
    assert_eq!(calc("09:30 + 2025-01-31"), "2025-01-31T09:30");
    assert_eq!(
        calc("[2025-01-01, 2025-12-31] + 1"),
        "[2025-01-02, 2026-01-01]"
    );

    for (expr, message) in [
        ("2025-01-31 * 2", "cannot apply `*` to Date and Int"),
        (
            "2025-01-31 + 2025-01-31",
            "cannot apply `+` to Date and Date",
        ),
        ("1 - 2025-01-31", "cannot apply `-` to Integer and Date"),
        ("2025-01-31 + 1.5", "cannot apply `+` to Date and Decimal"),
        ("2025-01-31 - 09:30", "cannot apply `-` to Date and Clock"),
        (
            "2025-01-31T09:30 - 2025-01-31",
            "cannot apply `-` to Datetime and Date",
        ),
    ] {
        let err = calc_err(None, expr);
        assert!(err.contains(message), "{expr}: {err}");
    }

    let file = "=sheet Jobs\n\nDue : Date\n\nStart | Days | Due\n2025-01-30 | 3 | = Start + Days\n\n=end sheet\n";
    assert_eq!(ask(file, "Jobs[Due; 0]"), "2025-02-02");
    let bad = file.replace("Due : Date", "Due : Datetime");
    assert!(lint_errors(&bad)[0].contains("is `Datetime`, but this formula gives a `Date`"));
    // A conversion makes it fit.
    let fixed = bad.replace("= Start + Days", "= (Start + Days).Datetime()");
    assert_eq!(ask(&fixed, "Jobs[Due; 0]"), "2025-02-02T00:00");
}

#[test]
fn date_and_time_parts() {
    assert_eq!(calc("2026-10-08.year()"), "2026");
    assert_eq!(calc("2026-10-08.month()"), "10");
    assert_eq!(calc("2026-10-08.day()"), "8");
    // Monday is 1 and Sunday is 7.
    assert_eq!(calc("2026-10-08.weekday()"), "4");
    assert_eq!(calc("weekday(2026-10-11)"), "7");
    assert_eq!(calc("17:47:09.hour()"), "17");
    assert_eq!(calc("17:47:09.minute()"), "47");
    assert_eq!(calc("17:47:09.second()"), "9");
    assert_eq!(calc("2026-10-08T17:47.date()"), "2026-10-08");
    assert_eq!(calc("2026-10-08T17:47.time()"), "17:47");
    assert_eq!(calc("2026-10-08T17:47.year()"), "2026");
    assert_eq!(calc("2026-10-08T17:47.hour()"), "17");
    assert_eq!(calc("[2025-01-31, 2026-02-28].month()"), "[1, 2]");
    assert!(calc_err(None, "09:30.year()").contains("`year` needs a Date or a Datetime"));
    assert!(calc_err(None, "2026-10-08.hour()").contains("`hour` needs a Clock or a Datetime"));
    assert!(calc_err(None, "year(2026)").contains("but this is Int"));
}

#[test]
fn today_and_now_come_from_the_options() {
    let options = Options {
        now: Some((20_734 * 86_400 + 17 * 3600 + 47 * 60) * MICROS),
        ..Options::default()
    };
    let at = |expr: &str, options: &Options| {
        let options = options.clone();
        let out = eval_with(None, "<expression>", expr, options);
        assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
        out.output.trim_end().to_string()
    };
    assert_eq!(at("today()", &options), "2026-10-08");
    assert_eq!(at("now()", &options), "2026-10-08T17:47");
    assert_eq!(at("today() - 2026-01-01", &options), "P280D");
    assert_eq!(at("now() - (today() + 00:00)", &options), "PT17H47M");
    assert!(calc_err(None, "today(1)").contains("`today` takes 0 arguments"));
    // The clock of this machine otherwise.
    assert_eq!(calc("now().date() == today()"), "true");

    // The style changes how dates are shown, never how they are written.
    let gb = Options {
        style: Style::new(Order::Dmy, '/', false),
        ..options.clone()
    };
    let us = Options {
        style: Style::new(Order::Mdy, '/', true),
        ..options.clone()
    };
    assert_eq!(at("today()", &gb), "08/10/2026");
    assert_eq!(at("now()", &gb), "08/10/2026 17:47");
    assert_eq!(at("[today(), 2025-01-31]", &gb), "[08/10/2026, 31/01/2025]");
    assert_eq!(at("now()", &us), "10/08/2026 5:47 PM");
    assert_eq!(at("2026-10-08 + 00:00:05", &us), "10/08/2026 12:00:05 AM");
    let file = "const Start = 2025-01-31\n\n=sheet T\n\nAt\n09:30\n\n=end sheet\n";
    assert_eq!(
        view_with("test.omx", file, gb).output,
        "const Start = 31/01/2025\n\n=sheet T\n\nAt\n-----\n09:30\n\n=end sheet\n"
    );
    assert_eq!(
        shown(file),
        "const Start = 2025-01-31\n\n=sheet T\n\nAt\n-----\n09:30\n\n=end sheet\n"
    );
}

#[test]
fn index_with_no_sheet_name() {
    // In a sheet, `[...]` with a `;` or a row cursor is that sheet.
    let file = "=sheet T\n\nV | Prev | Run | Same | First | All | Row\n1 | * | * | * | * | * | *\n5 | * | * | * | * | * | *\n2 | * | * | * | * | * | *\n\nPrev := [V; *-1]\nRun := [V; 0..*].sum()\nSame := [V; *]\nFirst := [V; 0]\nAll := [V; ].sum()\nRow := [; *-1].V // 0\n\n=end sheet\n";
    assert_eq!(ask(file, "T.Prev"), "[empty, 1, 5]");
    assert_eq!(ask(file, "T.Run"), "[1, 6, 8]");
    assert_eq!(ask(file, "T.Same"), "[1, 5, 2]");
    assert_eq!(ask(file, "T.First"), "[1, 1, 1]");
    assert_eq!(ask(file, "T.All"), "[8, 8, 8]");
    assert_eq!(ask(file, "T.Row"), "[0, 1, 5]");
    // `*` as a column is the formula's own column, and counts from it.
    let grid = "=sheet G\n\nA | B | C\n1 | = [*-1; *] + 1 | = [*-1; *] * 10\n5 | = [*; *-1] + [A; *] | = [*+0; *-1]\n\n=end sheet\n";
    assert_eq!(ask(grid, "G.B"), "[2, 7]");
    assert_eq!(ask(grid, "G.C"), "[20, 20]");
    let off = lint_errors("=sheet G\n\nA | B\n= [*-1; *] | 2\n\n=end sheet\n");
    assert!(off[0].contains("no column 1 to the left"), "{off:?}");
    let err = calc_err(Some(grid), "G[*; 0]");
    assert!(err.contains("`*` as a column"), "{err}");
    // A vector literal is still a vector.
    assert_eq!(calc("[1, 2, 3].sum()"), "6");
    assert_eq!(calc("[4]"), "[4]");
    // Outside a sheet there is no sheet to mean.
    let err = calc_err(Some(file), "[V; 0]");
    assert!(err.contains("needs a current sheet"), "{err}");
}

#[test]
fn complex_numbers() {
    // Written with `i`, and built from parts.
    assert_eq!(calc("3+4i"), "3+4i");
    assert_eq!(calc("(1+2i) * (3-1i)"), "5+5i");
    assert_eq!(calc("2i * 2i"), "-4+0i");
    assert_eq!(calc("Complex(3, 4) == 3+4i"), "true");
    assert_eq!(calc("[re(3+4i), im(3+4i), abs(3+4i)]"), "[3, 4, 5]");
    assert_eq!(calc("conj(3+4i)"), "3-4i");
    assert_eq!(calc("degrees(arg(2i))"), "90");
    assert_eq!(calc("sqrt(-4+0i)"), "0+2i");
    assert_eq!(calc("ln(exp(1+1i))"), "1+1i");
    assert_eq!(calc("3.Complex()"), "3+0i");
    assert_eq!(calc("Complex(3, 4)"), "3+4i");
    assert_eq!(calc("sqrt(-2+0i)"), "0+1.4142135623730951i");
    // A Complex is above Float: any number beside one gives a Complex.
    assert_eq!(calc("1 + 1i"), "1+1i");
    assert_eq!(calc("0x10 + 1i"), "16+1i");
    assert_eq!(calc("1.0/3 + 1i"), "0.3333333333333333+1i");
    assert_eq!(calc("(1+1i) ** 2"), "0+2i");
    assert_eq!(calc("2i ** -2"), "-0.25-0i");
    assert_eq!(calc("[Inf\\i, 1+NaN\\i]"), "[0+Inf\\i, 1+NaN\\i]");
    // Real numbers have the same parts.
    assert_eq!(calc("[re(5/2), im(7), conj(3)]"), "[5/2, 0, 3]");
    assert_eq!(calc("sin(0+0i)"), "0+0i");
    assert!(calc_err(None, "round(1i)").contains("cannot be applied to Complex"));
    // No order, but equality, exactly (D198, D202).
    let e = calc_err(None, "1i < 2i");
    assert!(e.contains("no order"), "{e}");
    assert_eq!(calc("3+4i == 3+4i"), "true");
    assert_eq!(calc("3+4i != 3+5i"), "true");
    // Made a real number only where its imaginary part is zero (D201).
    assert_eq!(calc("(3+0i).Integer()"), "3");
    assert!(calc_err(None, "(3+1e-16i).Float()").contains("imaginary part not zero"));
    assert_eq!(calc("(3+0i).Float()"), "3");
    assert!(calc_err(None, "(3+4i).Float()").contains("imaginary part not zero"));
    assert!(calc_err(None, "(3+1e-15i).Float()").contains("imaginary part not zero"));
    // A column of them: literal cells, a real number, and a formula.
    let file = "=sheet Z\n\nV : Complex\n\nV | Size\n3+4i | *\n-2i | *\n5+0i | *\n-1.5-2i | *\n= [V; *-4] * 1i | *\n\nSize := abs(V)\n\n=end sheet\n";
    assert_eq!(ask(file, "Z.V"), "[3+4i, 0-2i, 5+0i, -1.5-2i, -4+3i]");
    assert_eq!(ask(file, "Z.Size"), "[5, 2, 5, 2.5, 5]");
    assert_eq!(ask(file, "Z.V.sum()"), "2.5+3i");
    // Undeclared, a column of them is still Complex.
    let inferred = file.replace("V : Complex\n\n", "");
    assert_eq!(ask(&inferred, "Z[V; 1]"), "0-2i");
    let bad = lint_errors("=sheet Z\n\nV : Complex\n\nV\nfour\n\n=end sheet\n");
    assert!(bad[0].contains("such as `3+4i`"), "{bad:?}");
    // A Complex is not a Float, even where its imaginary part is zero.
    let refused = lint_errors("=sheet Z\n\nV : Float\n\nV\n3+0i\n\n=end sheet\n");
    assert!(
        refused[0].contains("is a `Complex` literal, not a `Float`"),
        "{refused:?}"
    );
}

#[test]
fn math_functions() {
    // Exact numbers stay exact where they can.
    assert_eq!(calc("abs(-7/2)"), "7/2");
    assert_eq!(calc("abs(-7.0/2)"), "3.5");
    assert_eq!(
        calc("[round(5/2), round(-5/2), floor(-7/2), ceil(7/2)]"),
        "[2, -2, -4, 4]"
    );
    assert_eq!(calc("[sign(-3), sign(0), sign(1/2)]"), "[-1, 0, 1]");
    // A tie goes to the even number, as Polars rounds.
    assert_eq!(
        calc("[round(2.5e0), round(3.5e0), round(-2.5e0)]"),
        "[2, 4, -2]"
    );
    assert_eq!(calc("[round(2.5), round(3.5)]"), "[2, 4]");
    assert_eq!(calc("round(0.125e0, 2) == 0.12e0"), "true");
    assert_eq!(calc("round(<1/8>, 2) == <3/25>"), "true");
    assert_eq!(
        calc("[round_ties_away(5/2), round_ties_away(-5/2), round_ties_away(7)]"),
        "[3, -3, 7]"
    );
    assert_eq!(
        calc("[round_ties_away(2.5), round_ties_away(-2.5), round_ties_away(2.25)]"),
        "[3, -3, 2]"
    );
    assert_eq!(calc("round_ties_away(2.5e0)"), "3");
    // With a second argument, to that many decimal places, as Polars has
    // it. The number keeps its own type, and a Decimal's tie goes to the even digit.
    assert_eq!(calc("round(3.14159, 2)"), "3.14");
    assert_eq!(calc("round(19.74, 1)"), "19.7");
    assert_eq!(
        calc("round([1.234, 1.235, -1.235], 2)"),
        "[1.23, 1.24, -1.24]"
    );
    assert_eq!(calc("round(pi, 3)"), "3.142");
    assert_eq!(calc("(3.14159).round(3)"), "3.142");
    // A Decimal's tie goes to the even digit, as Polars rounds it; 2.785 as
    // a Float is a shade over its tie, so it goes up.
    assert_eq!(calc("round(2.785, 2)"), "2.78");
    assert_eq!(calc("round(2.795, 2)"), "2.8");
    assert_eq!(calc("round([2.5, 3.5, -2.5, 0.5])"), "[2, 4, -2, 0]");
    assert_eq!(calc("round(2.785e0, 2)"), "2.79");
    // A whole number has no places to lose, and an Inf none to round to.
    assert_eq!(calc("round(1234, 2)"), "1234");
    assert_eq!(calc("round(1/0, 2)"), "Inf");
    // The nearest hundred is said as the arithmetic it is.
    assert_eq!(calc("round(1250 / 100) * 100"), "1200");
    assert!(calc_err(None, "round(1, 2, 3)").contains("`round` takes 1 or 2 arguments"));
    assert!(calc_err(None, "round(1, 0.01)").contains("number of decimal places"));
    assert!(calc_err(None, "round(1, 'a')").contains("number of decimal places"));
    // The rest give a Num.
    assert_eq!(calc("sqrt(16)"), "4");
    assert_eq!(calc("exp(0)"), "1");
    assert_eq!(calc("ln(exp(2))"), "2");
    assert_eq!(calc("[log10(1000), log2(8)]"), "[3, 3]");
    assert_eq!(calc("sin(0) + cos(0)"), "1");
    assert_eq!(calc("degrees(pi)"), "180");
    assert_eq!(calc("e"), "2.718281828459045");
    assert_eq!(calc("ln(e)"), "1");
    assert_eq!(calc("e == exp(1)"), "true");
    assert_eq!(calc("round(sin(radians(30)) * 1000)"), "500");
    assert_eq!(calc("round(degrees(arctan(1)))"), "45");
    // Over a column, and as a method.
    assert_eq!(ask(SALES, "Sales.Revenue.sqrt().floor()"), "[10, 10, 12]");
    // Outside the domain, and on the wrong kind of value.
    // A real argument outside the domain gives the principal complex value
    // (D207); its edge stays real (D209).
    assert_eq!(calc("sqrt(-4)"), "0+2i");
    assert_eq!(calc("ln(-1)"), "0+3.141592653589793i");
    assert_eq!(calc("[ln(0), arctanh(1), sqrt(0)]"), "[-Inf, Inf, 0]");
    assert_eq!(calc("arccos(2)"), "0-1.3169578969248166i");
    assert_eq!(calc("arctanh(2)"), "0.5493061443340549+1.5707963267948966i");
    assert_eq!(calc("arccosh(0)"), "0+1.5707963267948966i");
    assert_eq!(calc("arcsinh(0)"), "0");
    assert_eq!(calc("sign(3+4i)"), "0.6+0.8i");
    assert_eq!(calc("sqrt(Complex(-4, 0)) == sqrt(-4)"), "true");
    assert!(calc_err(None, "(-8) ** 0.5 < 1").contains("no order"));
    assert!(calc_err(None, "floor(sqrt(-4))").contains("not defined for Complex"));
    assert!(calc_err(None, "sqrt(-4).Float()").contains("imaginary part not zero"));
    assert_eq!(calc("sqrt(NaN)"), "NaN");
    // A `Complex` result in a declared `Float` column is refused, and in an
    // undeclared one the column is `Complex`.
    let refused = view_with(
        "test.omx",
        "=sheet Z\n\nV : Float\n\nV\n= sqrt(-4)\n\n=end sheet\n",
        exact(),
    );
    assert!(
        refused
            .errors
            .iter()
            .any(|e| e.contains("declared `Float` but this is Complex")),
        "{:?}",
        refused.errors
    );
    assert_eq!(
        shown("=sheet Z\n\nV\n= sqrt(4)\n= sqrt(-4)\n\n=end sheet\n")
            .lines()
            .skip(3)
            .collect::<Vec<_>>(),
        ["----", "   2", "0+2i", "", "=end sheet"]
    );
    assert!(calc_err(None, "sin('x')").contains("`sin` cannot be applied to String"));
    // Whatever `.Float` takes is cast first.
    assert_eq!(calc("sin(true)"), calc("sin(1)"));
    assert_eq!(calc("ln('20')"), calc("ln(20)"));
    // A `Complex` is kept by the functions that take one, even a real-valued one.
    assert_eq!(calc("re(sin(3+0i))"), calc("sin(3)"));
    assert_eq!(calc("exp(3+0i)"), "20.085536923187668+0i");
    assert!(calc("sin(3+4i)").starts_with("3.853738037919377-27.0168132580039"));
    assert!(calc_err(None, "sin(2025-01-01)").contains("`sin` cannot be applied to Date"));
    assert!(calc_err(None, "ln(PT1H)").contains("`ln` cannot be applied to Duration"));
    assert!(calc_err(None, "sqr(4)").contains("did you mean `sqrt`?"));
    // Every function in the directory is one the checker knows. The
    // operators are listed there too, by their symbols, and are not called.
    let named = |f: &&omasheet_engine::omx::funcs::FuncDoc| f.name.starts_with(char::is_alphabetic);
    for f in omasheet_engine::omx::funcs::FUNCTIONS.iter().filter(named) {
        let out = eval(None, "<expression>", &format!("{}()", f.name));
        assert!(
            !out.errors.join("\n").contains("unknown function"),
            "{}",
            f.name
        );
    }
}

#[test]
fn time_zones() {
    use omasheet_engine::zone::Zone;
    // A machine in London, whatever this one is set to.
    let london = Options {
        zone: Zone::named("Europe/London"),
        ..Options::default()
    };
    let with = |options: &Options, file: Option<&str>, expr: &str| {
        let file = file.map(|s| ("test.omx", s));
        let out = eval_with(file, "<expression>", expr, options.clone());
        assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
        out.output.trim_end().to_string()
    };
    let at = |expr: &str| with(&london, None, expr);

    // The same instant on other clocks, with daylight saving.
    assert_eq!(
        at("2025-07-15T12:00.convert_time_zone('Asia/Tokyo')"),
        "2025-07-15T20:00+09:00"
    );
    assert_eq!(at("2025-07-15T12:00.utc()"), "2025-07-15T11:00+00:00");
    assert_eq!(at("2025-01-15T12:00.utc()"), "2025-01-15T12:00+00:00");
    assert_eq!(
        at("2025-07-15T12:00.convert_time_zone('America/St_Johns')"),
        "2025-07-15T08:30-02:30"
    );
    assert_eq!(at("2025-07-15T12:00.base_utc_offset()"), "3600");
    assert_eq!(at("2025-01-15T12:00.base_utc_offset()"), "0");
    assert_eq!(at("2025-07-15T12:00.time_zone()"), "Europe/London");
    assert_eq!(at("2025-07-15T12:00.utc().time_zone()"), "UTC");
    assert_eq!(at("2025-07-15T12:00.utc().base_utc_offset()"), "0");
    // Back to the file's own zone it is an ordinary date-time again.
    assert_eq!(
        at("2025-07-15T12:00.convert_time_zone('Asia/Tokyo').convert_time_zone('Europe/London')"),
        "2025-07-15T12:00"
    );
    assert_eq!(at("2025-07-15T12:00.utc().local()"), "2025-07-15T12:00");

    // The parts are those of the zone it is in.
    assert_eq!(
        at("2025-07-15T20:00.convert_time_zone('Asia/Tokyo').hour()"),
        "4"
    );
    assert_eq!(
        at("2025-07-15T20:00.convert_time_zone('Asia/Tokyo').date()"),
        "2025-07-16"
    );
    // Seconds are added on its own clocks.
    assert_eq!(
        at("2025-07-15T12:00.convert_time_zone('Asia/Tokyo') + 3600"),
        "2025-07-15T21:00+09:00"
    );
    // Across zones it is the instant that is compared and subtracted.
    assert_eq!(
        at("2025-07-15T12:00.convert_time_zone('Asia/Tokyo') == 2025-07-15T12:00"),
        "true"
    );
    assert_eq!(
        at("2025-07-15T12:00.utc() < 2025-07-15T12:00:01.convert_time_zone('Asia/Tokyo')"),
        "true"
    );
    assert_eq!(
        at("2025-07-15T13:00.convert_time_zone('Asia/Tokyo') - 2025-07-15T12:00.utc()"),
        "PT1H"
    );
    assert_eq!(at("2025-07-15T13:00 - 2025-07-15T12:00.utc()"), "PT1H");
    // In one zone the clocks are taken at their word: the night the clocks go
    // forward has 24 hours on the wall and 23 in fact.
    assert_eq!(at("2025-03-30T12:00 - 2025-03-29T12:00"), "P1D");
    assert_eq!(
        at("2025-03-30T12:00.utc() - 2025-03-29T12:00.utc()"),
        "PT23H"
    );
    assert_eq!(
        at("[2025-01-15T12:00, 2025-07-15T12:00].utc()"),
        "[2025-01-15T12:00+00:00, 2025-07-15T11:00+00:00]"
    );

    let out = eval_with(
        None,
        "<expression>",
        "2025-07-15T12:00.convert_time_zone('Mars/Base')",
        london.clone(),
    );
    assert!(out.errors[0].contains("there is no time zone `Mars/Base`"));
    assert!(calc_err(None, "2025-07-15.utc()").contains("`utc` needs a Datetime"));
    assert!(calc_err(None, "now().convert_time_zone(3)").contains("needs the name of a time zone"));

    // A file names the zone its date-times are in.
    let file = "zone America/New_York\n\n=sheet Calls\n\nAt | Tokyo\n2025-03-03T09:12 | *\n\n\
                 Tokyo := At.convert_time_zone('Asia/Tokyo')\n\n=end sheet\n";
    let ny = |expr: &str| with(&london, Some(file), expr);
    assert_eq!(ny("Calls[At; 0]"), "2025-03-03T09:12");
    assert_eq!(ny("Calls[At; 0].time_zone()"), "America/New_York");
    assert_eq!(ny("Calls[At; 0].base_utc_offset()"), "-18000");
    assert_eq!(ny("Calls[Tokyo; 0]"), "2025-03-03T23:12+09:00");
    assert_eq!(ny("Calls[At; 0].local()"), "2025-03-03T14:12+00:00");
    assert_eq!(ny("Calls[At; 0].utc() == Calls[At; 0]"), "true");
    // `now()` is on the file's clocks: five hours behind London in winter.
    assert_eq!(ny("now().time_zone()"), "America/New_York");
    assert_eq!(ny("now().local() == now()"), "true");
    let fixed = Options {
        now: Some(20_734 * 86_400 * MICROS),
        ..london.clone()
    };
    assert_eq!(with(&fixed, Some(file), "now()"), "2026-10-08T00:00");
    assert_eq!(
        with(&fixed, Some(file), "now().local()"),
        "2026-10-08T05:00+01:00"
    );

    // Shown on this machine's clocks only when that is asked for.
    let local = Options {
        local: true,
        ..london.clone()
    };
    assert_eq!(with(&local, Some(file), "Calls[At; 0]"), "2025-03-03T14:12");
    assert_eq!(with(&local, Some(file), "Calls.At"), "[2025-03-03T14:12]");
    assert_eq!(
        with(&local, Some(file), "Calls[Tokyo; 0]"),
        "2025-03-03T23:12+09:00"
    );
    assert_eq!(with(&local, Some(file), "Calls[At; 0].hour()"), "9");
    assert_eq!(
        view_with("test.omx", file, local).output,
        "=sheet Calls\n\nAt               | Tokyo\n-----------------|-----------------------\n\
         2025-03-03T14:12 | 2025-03-03T23:12+09:00\n\n=end sheet\n"
    );

    // The zone line is checked, and belongs before the first sheet.
    let errs = lint_errors("zone Mars/Base\n\n=sheet T\n\nA\n1\n\n=end sheet\n");
    assert!(
        errs[0].contains("test.omx:1:6: error: there is no time zone `Mars/Base`"),
        "{errs:?}"
    );
    assert!(
        !view(
            "test.omx",
            "zone Mars/Base\n\n=sheet T\n\nA\n1\n\n=end sheet\n"
        )
        .ok()
    );
    let errs = lint_errors("zone UTC\nzone Asia/Tokyo\n\n=sheet T\n\nA\n1\n\n=end sheet\n");
    assert!(
        errs[0].contains("the file already has a `zone`"),
        "{errs:?}"
    );
    assert!(lint_errors("zone UTC\n\n=sheet T\n\nA\n1\n\n=end sheet\n").is_empty());
    assert_eq!(
        ask("=sheet T\n\nA\nzone UTC\n\n=end sheet\n", "T[A; 0]"),
        "zone UTC"
    );
}

#[test]
fn one_slot_selects_columns() {
    assert_eq!(ask(SALES, "Sales[Revenue]"), ask(SALES, "Sales.Revenue"));
    assert_eq!(ask(SALES, "Sales[Revenue; ]"), "[100, 120, 150]");
    assert_eq!(ask(SALES, "Sales[2]"), "[100, 120, 150]");
    assert_eq!(ask(SALES, "Sales[Revenue; 1]"), "120");
    assert_eq!(ask(SALES, "Sales[2; -1]"), "150");
    assert_eq!(ask(SALES, "Sales[; 1].Revenue"), "120");
    assert_eq!(
        ask(SALES, "Sales[2..3; 0]"),
        "Revenue | Cost\n--------|-----\n    100 |   60"
    );
    // Rows alone need the `;`.
    let err = calc_err(Some(SALES), "Sales[Region == 'UK']");
    assert!(
        err.contains("a column selector must be a column name"),
        "{err}"
    );
    assert_eq!(ask(SALES, "Sales[; Region == 'UK'].Revenue.sum()"), "250");
    // A vector has one dimension, so its one slot is the element.
    assert_eq!(ask(SALES, "Sales.Revenue[1]"), "120");
    assert_eq!(ask(SALES, "Sales[Revenue][1]"), "120");
}

#[test]
fn lookup_from_another_sheet() {
    let file = "\
=sheet Customers

ID | Name
1  | Ada
2  | Grace
\n=end sheet\n
=sheet Sales

CustomerID | Amount | Customer
2          | 50     | *
7          | 20     | *
1          | 10     | *

Customer := Customers[; ID == CustomerID].Name // 'Unknown'
\n=end sheet\n";
    assert_eq!(ask(file, "Sales.Customer"), "['Grace', 'Unknown', 'Ada']");
}

#[test]
fn operators() {
    let file = sales_with("Prev := Sales[Revenue; *-1] // 0\nHome := Region in ['UK', 'IE']\n");
    assert_eq!(ask(&file, "Sales.Prev"), "[0, 100, 120]");
    assert_eq!(ask(&file, "Sales.Home"), "[true, false, true]");
    let err = calc_err(Some(SALES), "Sales[; Region = 'UK']");
    assert!(err.contains("=="), "{err}");
}

#[test]
fn conditional_expression() {
    let file = "=sheet T\n\nRevenue | Region | Net\n2000 | UK | *\n500 | UK | *\n\nNet :=\n  if Revenue > 1000 and Region in ['UK', 'US']\n  then Revenue * 90%\n  else Revenue\n\n=end sheet\n";
    assert_eq!(ask(file, "T.Net"), "[1800, 500]");
}

#[test]
fn value_shapes() {
    assert!(ask(SALES, "Sales[; Region == 'UK']").starts_with("Month | Region"));
    assert_eq!(ask(SALES, "Sales[; Region == 'UK'].Revenue"), "[100, 150]");
    assert_eq!(ask(SALES, "Sales[; Region == 'UK'].Revenue.sum()"), "250");
}

#[test]
fn aggregation_methods() {
    assert_eq!(ask(SALES, "Sales.Revenue.sum()"), "370");
    assert_eq!(ask(SALES, "Sales.Revenue.mean()"), "123.333333333333333333");
    assert_eq!(ask(SALES, "Sales.Revenue.min()"), "100");
    assert_eq!(ask(SALES, "Sales.Revenue.max()"), "150");
    assert_eq!(ask(SALES, "Sales.Revenue.count()"), "3");
}

#[test]
fn broadcasting() {
    assert_eq!(calc("[100, 200, 300] * 20%"), "[20, 40, 60]");
    assert_eq!(ask(SALES, "Sales.Revenue - Sales.Cost"), "[40, 50, 70]");
    assert_eq!(
        ask(SALES, "Sales[; Sales.Revenue > 110].Month"),
        "['Feb', 'Mar']"
    );
    let err = calc_err(None, "[1, 2, 3] + [1, 2, 3, 4]");
    assert!(err.contains("different lengths"), "{err}");
}

#[test]
fn pipe_operator() {
    let piped = "Sales\n  |> filter(Region == 'UK')\n  |> select(Revenue)\n  |> sum()";
    assert_eq!(
        ask(SALES, piped),
        ask(SALES, "Sales[; Region == 'UK'].Revenue.sum()")
    );
}

/// A sheet whose keys tie and whose last Revenue is missing, which is
/// where the two sort questions are asked.
const TIES: &str = "\
=sheet Sales

Month | Region | Revenue
Jan   | UK     | 120
Feb   | US     | 100
Mar   | UK     | 120
Apr   | UK     |
\n=end sheet\n";

#[test]
fn sort_orders_a_sheet_by_a_column() {
    // Ascending by default, descending on the bare word, and the sheet
    // keeps every column and every row either way.
    assert_eq!(
        ask(SALES, "(Sales |> sort(Cost)).Month"),
        "['Jan', 'Feb', 'Mar']"
    );
    assert_eq!(
        ask(SALES, "Sales |> sort(Cost, desc) |> select(Month, Cost)"),
        "Month | Cost\n------|-----\nMar   |   80\nFeb   |   70\nJan   |   60"
    );
    assert_eq!(
        ask(SALES, "(Sales |> sort(Revenue, asc)).Revenue"),
        "[100, 120, 150]"
    );
    assert_eq!(ask(SALES, "Sales |> sort(Month) |> len()"), "3");
}

#[test]
fn sort_orders_a_column_by_its_own_values() {
    assert_eq!(ask(SALES, "Sales.Cost |> sort()"), "[60, 70, 80]");
    assert_eq!(ask(SALES, "Sales.Cost |> sort(desc)"), "[80, 70, 60]");
    assert_eq!(calc("[3, 1, 2] |> sort()"), "[1, 2, 3]");
    // A NaN is greatest, by D56, so it sorts last and an empty cell first.
    assert_eq!(calc("[1, NaN, 3] |> sort()"), "[1, 3, NaN]");
}

#[test]
fn sort_is_stable_and_takes_more_than_one_key() {
    // Jan and Mar tie on Revenue and keep the order they came in.
    assert_eq!(
        ask(TIES, "(Sales |> sort(Revenue)).Month"),
        "['Apr', 'Feb', 'Jan', 'Mar']"
    );
    // Two keys, the second breaking the first's ties.
    assert_eq!(
        ask(TIES, "(Sales |> sort(Region, Revenue)).Month"),
        "['Apr', 'Jan', 'Mar', 'Feb']"
    );
    // Two sorts compose into what a reader expects, the first key the
    // weaker one.
    assert_eq!(
        ask(TIES, "(Sales |> sort(Month) |> sort(Region)).Month"),
        "['Apr', 'Jan', 'Mar', 'Feb']"
    );
}

#[test]
fn an_empty_cell_sorts_first() {
    // Smallest, as Polars orders a null: first ascending, last descending.
    assert_eq!(
        ask(TIES, "(Sales |> sort(Revenue)).Revenue"),
        "[empty, 100, 120, 120]"
    );
    assert_eq!(
        ask(TIES, "(Sales |> sort(Revenue, desc)).Month"),
        "['Jan', 'Mar', 'Feb', 'Apr']"
    );
}

#[test]
fn sort_says_what_it_needs() {
    assert!(
        calc_err(Some(SALES), "Sales |> sort()").contains("needs a column to order a sheet by")
    );
    assert!(calc_err(Some(SALES), "Sales |> sort(Profit)").contains("has no column `Profit`"));
    assert!(calc_err(Some(SALES), "Sales.Cost |> sort(Cost)").contains("takes no column name"));
    assert!(calc_err(Some(SALES), "3 |> sort()").contains("needs a sheet or a column"));
}

/// Orders whose regions repeat, whose last region is missing and whose
/// dates fall in two months, to group by each.
const ORDERS: &str = "\
=sheet Orders

Placed : Date

Region | Placed     | Qty | Price | Net
UK     | 2025-01-31 | 3   | 4.50  | *
US     | 2025-02-01 | 2   | 7.25  | *
UK     | 2025-02-03 | 6   | 9     | *
       | 2025-02-03 | 1   | 2     | *

Net := Qty * Price
\n=end sheet\n";

/// The cells of sheet `name` as shown, from its header down.
fn sheet_of(file: &str, name: &str) -> String {
    let out = shown(file);
    let start = out
        .find(&format!("=sheet {name}\n"))
        .expect("no such sheet");
    let rest = &out[start..];
    let end = rest[1..].find("\n=sheet ").map_or(rest.len(), |e| e + 1);
    rest[..end].trim_end().to_string()
}

#[test]
fn group_by_makes_a_row_a_group() {
    let file = format!(
        "{ORDERS}\n\n=sheet ByRegion := Orders |> group_by(Region) |> agg(Qty.sum(), Net.mean(), Orders := Qty.len())\n"
    );
    // The keys first, then an aggregate a column named for its expression
    // or by `:=`. The groups are in the order of their keys, the empty one
    // first, and the computed `Net` is aggregated as any column is.
    assert_eq!(
        sheet_of(&file, "ByRegion"),
        "=sheet ByRegion\n\n\
Region | Qty_sum | Net_mean | Orders
-------|---------|----------|-------
       |       1 |        2 |      1
UK     |       9 |    33.75 |      2
US     |       2 |     14.5 |      1\n\n=end sheet"
    );
}

#[test]
fn group_by_takes_more_than_one_key_and_a_computed_one() {
    let file = format!(
        "{ORDERS}\n\n=sheet ByDay := Orders |> filter(not is_null(Region)) |> group_by(Placed, Region) |> agg(Net.sum())\n\n=sheet ByNet := Orders |> group_by(Net) |> agg(Qty.max())\n"
    );
    assert_eq!(
        sheet_of(&file, "ByDay"),
        "=sheet ByDay\n\n\
Placed     | Region | Net_sum
-----------|--------|--------
2025-01-31 | UK     |    13.5
2025-02-01 | US     |    14.5
2025-02-03 | UK     |      54\n\n=end sheet"
    );
    assert!(sheet_of(&file, "ByNet").contains("13.5 |       3"));
}

#[test]
fn a_grouped_sheet_is_a_sheet_like_any_other() {
    let file = format!(
        "{ORDERS}\n\n=sheet ByRegion := Orders |> group_by(Region) |> agg(Net.sum())\n\n=sheet Best := ByRegion |> sort(Net_sum, desc) |> head(1)\n"
    );
    assert!(sheet_of(&file, "Best").contains("UK     |    67.5"));
    assert_eq!(ask(&file, "ByRegion.Net_sum.sum()"), "84");
    assert_eq!(ask(&file, "ByRegion |> len()"), "3");
}

#[test]
fn agg_says_what_it_needs() {
    let with = |stage: &str| {
        lint_errors(&format!("{ORDERS}\n\n=sheet G := Orders |> {stage}\n")).join("\n")
    };
    assert!(with("group_by(Region) |> agg(Qty)").contains("so it needs an aggregate"));
    assert!(
        with("group_by(Region) |> agg((Qty * 2).sum())").contains("needs a name for its column")
    );
    assert!(
        with("group_by(Region) |> agg(Qty.sum(), Qty.sum())")
            .contains("two columns named `Qty_sum`")
    );
    assert!(with("group_by(Country) |> agg(Qty.sum())").contains("has no column `Country`"));
    assert!(
        with("group_by(Region) |> agg(Qty.sum()) |> head(1)").contains("ends a sheet's formula")
    );
    assert!(
        calc_err(Some(ORDERS), "Orders |> group_by(Region)").contains("ends a sheet's formula")
    );
    assert!(calc_err(Some(ORDERS), "sum(X := 1)").contains("only inside `agg`"));
}

/// Targets for some of the months of `ORDERS`-like sales: one month twice,
/// one month there are no sales for, and one with no month at all.
const TARGETS: &str = "\
=sheet Sales

| Month | Revenue |
| ----- | ------- |
| Jan   | 100     |
| Feb   | 120     |
| Mar   | 150     |
|       | 90      |
\n=end sheet\n
=sheet Targets

| Month | Revenue | Owner |
| ----- | ------- | ----- |
| Feb   | 110     | Bob   |
| Jan   | 95      | Ann   |
| Feb   | 130     | Cy    |
| Apr   | 140     | Ann   |
|       | 1       | Nil   |
\n=end sheet\n";

#[test]
fn join_pairs_the_rows_whose_keys_are_equal() {
    let file = format!("{TARGETS}\n\n=sheet Both := Sales |> join(Targets, Month)\n");
    // A row for every match, Feb's two among them, in the left sheet's
    // order and then the right's; a name both have takes `_right`; and an
    // empty key matches nothing, not even another empty key.
    assert_eq!(
        sheet_of(&file, "Both"),
        "=sheet Both\n\n\
Month | Revenue | Revenue_right | Owner
------|---------|---------------|------
Jan   |     100 |            95 | Ann
Feb   |     120 |           110 | Bob
Feb   |     120 |           130 | Cy\n\n=end sheet"
    );
}

#[test]
fn a_left_join_keeps_a_row_that_matches_nothing() {
    let file = format!("{TARGETS}\n\n=sheet Both := Sales |> join(Targets, Month, left)\n");
    assert_eq!(
        sheet_of(&file, "Both"),
        "=sheet Both\n\n\
Month | Revenue | Revenue_right | Owner
------|---------|---------------|------
Jan   |     100 |            95 | Ann
Feb   |     120 |           110 | Bob
Feb   |     120 |           130 | Cy
Mar   |     150 |               |
      |      90 |               |\n\n=end sheet"
    );
    // A joined sheet is a sheet like any other, by its name.
    assert_eq!(ask(&file, "Both.Revenue_right.sum()"), "335");
    assert_eq!(ask(&file, "Both |> len()"), "5");
}

#[test]
fn join_says_what_it_needs() {
    let with = |stage: &str| {
        lint_errors(&format!("{TARGETS}\n\n=sheet J := Sales |> {stage}\n")).join("\n")
    };
    assert!(
        with("join(Targets)").contains("needs a sheet, a sheet to join it to and a key column")
    );
    assert!(with("join(Targets, left)").contains("needs a key column"));
    assert!(with("join(Targets, Owner)").contains("sheet `Sales` has no column `Owner`"));
    assert!(with("join(Targets.Owner, Month)").contains("joins a sheet to a sheet"));
    assert!(with("join(Targets, Month) |> head(1)").contains("ends a sheet's formula"));
}

/// Sales of two regions taking turns, and two with no region at all.
const REGIONS: &str = "\
=sheet Sales

| Month | Region | Revenue | Before | After | Running |
| ----- | ------ | ------- | ------ | ----- | ------- |
| Jan   | UK     | 100     | *      | *     | *       |
| Jan   | US     | 80      | *      | *     | *       |
| Feb   | UK     | 120     | *      | *     | *       |
| Feb   |        | 5       | *      | *     | *       |
| Mar   | US     | 90      | *      | *     | *       |
| Mar   | UK     | 150     | *      | *     | *       |
| Apr   |        | 7       | *      | *     | *       |

Before  := [Revenue; *-1 by Region]
After   := [Revenue; *+1 by Region]
Running := Revenue + ([Running; *-1 by Region] // 0)
\n=end sheet\n";

#[test]
fn a_cursor_offset_counts_within_its_partition() {
    // The row before and after among the rows of the same region, empty
    // past either end of it, and a running total per region made of the
    // one before. Rows with no region are a partition of their own, as an
    // empty key is a group of its own.
    assert_eq!(
        ask(REGIONS, "Sales.Before"),
        "[empty, empty, 100, empty, 80, 120, 5]"
    );
    assert_eq!(
        ask(REGIONS, "Sales.After"),
        "[120, 90, 150, 7, empty, empty, empty]"
    );
    assert_eq!(
        ask(REGIONS, "Sales.Running"),
        "[100, 80, 220, 5, 170, 370, 12]"
    );
    // Two keys at once: no region has two rows in a month, so nothing is
    // before anything. And the sheet named before the index.
    let two = REGIONS.replace(
        "[Revenue; *-1 by Region]",
        "[Revenue; *-1 by Region, Month]",
    );
    assert_eq!(ask(&two, "Sales.Before.count()"), "0");
    let named = REGIONS.replace("[Revenue; *-1 by Region]", "Sales[Revenue; *-1 by Region]");
    assert_eq!(
        ask(&named, "Sales.Before"),
        "[empty, empty, 100, empty, 80, 120, 5]"
    );
}

#[test]
fn by_says_what_it_needs() {
    let with = |formula: &str| {
        lint_errors(&REGIONS.replace("Before  := [Revenue; *-1 by Region]", formula)).join("\n")
    };
    assert!(with("Before := [Revenue; 0..* by Region].sum()").contains("counts a cursor offset"));
    assert!(with("Before := [Revenue; *-1 by Country]").contains("has no column `Country`"));
    assert!(
        calc_err(Some(REGIONS), "Sales[Revenue; *-1 by Region]").contains("needs a current row")
    );
}

// ---- file-format ----------------------------------------------------------

#[test]
fn minimal_sheet_and_optional_separator() {
    let plain = "=sheet Sales\n\nMonth | Revenue | Cost\nJan   | 10000   | 6000\nFeb   | 12000   | 7000\n\n=end sheet\n";
    let ruled = "=sheet Sales\n\nMonth | Revenue | Cost\n------|---------|-----\nJan   | 10000   | 6000\nFeb   | 12000   | 7000\n\n=end sheet\n";
    assert_eq!(shown(plain), shown(ruled));
    assert_eq!(ask(plain, "Sales.len()"), "2");
}

#[test]
fn ragged_row() {
    let errors = lint_errors("=sheet Sales\n\nMonth | Revenue\nJan | 1 | 2\n\n=end sheet\n");
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("test.omx:4:1:"), "{}", errors[0]);
    assert!(errors[0].contains("sheet `Sales`"), "{}", errors[0]);
}

#[test]
fn multiple_sheets() {
    let file = format!(
        "{SALES}\n\n=sheet Summary\n\nLabel | Value\nTotal | = Sales.Revenue.sum()\n\n=end sheet\n"
    );
    assert_eq!(ask(&file, "Summary[Value; 0]"), "370");
    let errors =
        lint_errors("=sheet Sales\n\nA\n1\n\n=end sheet\n\n=sheet Sales\n\nA\n2\n\n=end sheet\n");
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("test.omx:8:"), "{}", errors[0]);
}

#[test]
fn column_schema() {
    let file = "=sheet Items\n\nQty   : Int\nPrice : Decimal\n\nQty | Price\n2   | 19.99\n5   | 0.50\n\n=end sheet\n";
    assert_eq!(ask(file, "Items[Price; 0] == 1999/100"), "true");
    assert_eq!(ask(file, "Items[Qty; 0] * Items[Price; 0]"), "39.98");
    let errors =
        lint_errors("=sheet Items\n\nPrise : Decimal\n\nQty | Price\n2 | 1\n\n=end sheet\n");
    assert!(errors[0].contains("no column `Prise`"), "{}", errors[0]);
}

#[test]
fn a_sheet_may_be_formulas_alone() {
    // Written as `:=` lines with no table of its own, a sheet has no cells
    // to write: its columns are those lines, in the order they are written,
    // and its length is the length of the sheets its formulas pick a row of
    // with `*`.
    let margin = format!(
        "{SALES}\n\n=sheet Margin\n\nTake := Sales[Revenue; *] - Sales[Cost; *]\nOver := Take > 50\n\n=end sheet\n"
    );
    assert_eq!(lint_errors(&margin), Vec::<String>::new());
    assert_eq!(ask(&margin, "Margin.Take"), "[40, 50, 70]");
    assert_eq!(ask(&margin, "Margin.Over"), "[false, false, true]");
    assert_eq!(
        shown(&margin).split("=sheet Margin\n").nth(1).unwrap(),
        "\nTake | Over\n-----|------\n  40 | false\n  50 | false\n  70 | true\n\n=end sheet\n"
    );
    // A row of the longest, where several are read; a row past the end of a
    // shorter one is empty, as any row outside a sheet is.
    let both = format!(
        "{SALES}\n\n=sheet Two\n\nA | B\n1 | 2\n\n=end sheet\n\n=sheet Both\n\nPair := Sales[Revenue; *] + (Two[A; *] // 0)\n\n=end sheet\n"
    );
    assert_eq!(ask(&both, "Both.Pair"), "[101, 120, 150]");
    // An aggregate reads a whole column rather than a row, so a sheet of
    // aggregates is one row long.
    let summary =
        format!("{SALES}\n\n=sheet Summary\n\nTotal := Sales.Revenue.sum()\n\n=end sheet\n");
    assert_eq!(
        shown(&summary).split("=sheet Summary\n").nth(1).unwrap(),
        "\nTotal\n-----\n  370\n\n=end sheet\n"
    );
    // The sheet is a sheet: what reads it selects and aggregates as ever.
    assert_eq!(ask(&margin, "Margin.Take.sum()"), "160");
    assert_eq!(ask(&margin, "Margin[Take; -1]"), "70");
}

#[test]
fn computed_columns() {
    let file = sales_with("Profit := Revenue - Cost\n");
    assert_eq!(ask(&file, "Sales.Profit"), "[40, 50, 70]");
    // The header row may name a formula column, to say where it goes among
    // the others. Its cells are written `*`.
    let among = "=sheet T\n\nA | Twice | B | Sum\n1 | * | 10 | *\n2 | * | 20 | *\n\nTwice := A * 2\nSum := Twice + B\n\n=end sheet\n";
    assert_eq!(lint_errors(among), Vec::<String>::new());
    assert_eq!(
        shown(among),
        "=sheet T\n\nA | Twice | B  | Sum\n--|-------|----|----\n1 |     2 | 10 |  12\n2 |     4 | 20 |  24\n\n=end sheet\n"
    );
    // Counting columns counts it where it is.
    assert_eq!(ask(among, "T[1; 1]"), "4");
    let errors = lint_errors("=sheet T\n\nA | Profit\n1 | 2\n\nProfit := A\n\n=end sheet\n");
    assert!(
        errors[0].contains("`Profit` is a formula column: its cells are written `*`"),
        "{}",
        errors[0]
    );
    // The header row has to name it.
    let unnamed = lint_errors("=sheet T\n\nA\n1\n\nP := A\n\n=end sheet\n");
    assert!(
        unnamed[0].contains("formula column `P` is not in the header row of sheet `T`"),
        "{}",
        unnamed[0]
    );
    assert!(
        unnamed[0].contains("write `*` in its cells"),
        "{}",
        unnamed[0]
    );
    let twice = lint_errors("=sheet T\n\nA | P\n1 | *\n\nP := A\nP := A + 1\n\n=end sheet\n");
    assert!(
        twice[0].contains("computed column `P` is defined twice"),
        "{}",
        twice[0]
    );
}

#[test]
fn cell_content() {
    // Text in an undeclared column.
    assert_eq!(ask(SALES, "Sales[Month; 0]"), "Jan");
    // A marked formula in a typed column.
    let file = "const TaxRate = 20%\n\n=sheet T\n\nTax : Decimal\n\nRevenue | Tax\n100 | = Revenue * TaxRate\n\n=end sheet\n";
    assert_eq!(ask(file, "T[Tax; 0]"), "20");
    // A fraction of two whole numbers is a Decimal literal, declared or not.
    let thirds =
        "=sheet T\n\nA : Fraction\n\nA | B\n1/7 | 2/3\n-3/6 | 1/3\n4/2 | x\n\n=end sheet\n";
    assert_eq!(ask(thirds, "T.A"), "[1/7, -1/2, 2]");
    assert_eq!(ask(thirds, "T[B; 0..1].sum()"), "1");
    assert!(
        lint_errors("=sheet T\n\nA : Decimal\n\nA\n1/0\n\n=end sheet\n")[0]
            .contains("is not a `Decimal` literal")
    );
    assert_eq!(ask("=sheet T\n\nA\n1/0\n\n=end sheet\n", "T[A; 0]"), "1/0");
    // An exact number over zero is a Num: `Inf`, `-Inf`, or `NaN` for zero.
    assert_eq!(
        calc("[1/0, -1/0, 0/0, 1.5/0, 0 ** -1]"),
        "[Inf, -Inf, NaN, Inf, Inf]"
    );
    // They are written as they are shown, and text of the same is in quotes.
    assert_eq!(calc("[Inf, -Inf, NaN]"), "[Inf, -Inf, NaN]");
    assert_eq!(calc("['Inf', 'NaN']"), "['Inf', 'NaN']");
    assert_eq!(calc("[Inf - Inf, 1 / Inf, Inf + 1]"), "[NaN, 0, Inf]");
    assert_eq!(
        calc("[Inf == Inf, 1 < Inf, -Inf < 1]"),
        "[true, true, true]"
    );
    // A NaN is greatest and equal to itself, as Polars orders it.
    assert_eq!(
        calc("[NaN == NaN, NaN != NaN, NaN < 1, 1 <= NaN]"),
        "[true, false, false, true]"
    );
    assert_eq!(calc("[[1, NaN, 3].max(), [1, Inf, 3].max()]"), "[NaN, Inf]");
    // Least is the least of the numbers, since a NaN is greatest.
    assert_eq!(calc("[1, NaN, 3].min()"), "1");
    assert!(calc_err(None, "Inf.Int()").contains("Inf has no exact value"));
    let cells = "=sheet T\n\nN : Float\nT : String\n\nN | T | Any | Quoted\nInf | Inf | -Inf | \"NaN\"\nNaN | NaN | NaN | \"Inf\"\n\n=end sheet\n";
    assert_eq!(ask(cells, "T.N"), "[Inf, NaN]");
    assert_eq!(
        ask(cells, "[T[Any; 0] < 0, T[Any; 1] != T[Any; 1]]"),
        "[true, false]"
    );
    assert_eq!(ask(cells, "T.T"), "['Inf', 'NaN']");
    assert_eq!(ask(cells, "T.Quoted"), "['NaN', 'Inf']");
    // An unmarked expression in a typed column is an error.
    let errors = lint_errors(
        "=sheet T\n\nTax : Decimal\n\nRevenue | Tax\n100 | Revenue * 2\n\n=end sheet\n",
    );
    assert!(
        errors[0].contains("is not a `Decimal` literal"),
        "{}",
        errors[0]
    );
    // An unmarked expression in a text column is text.
    let file = "=sheet T\n\nNote : String\n\nRevenue | Note\n100 | Revenue - Cost\n200 | \"= see appendix\"\n\n=end sheet\n";
    assert_eq!(ask(file, "T.Note"), "['Revenue - Cost', '= see appendix']");
    // An empty cell.
    assert_eq!(
        ask("=sheet T\n\nA | B\n1 |\n\n=end sheet\n", "T[B; 0]"),
        "empty"
    );
}

#[test]
fn constants() {
    let file = "const TaxRate = 20%\n\n=sheet Sales\n\nRevenue | Tax\n100 | *\n250 | *\n\nTax := Revenue * TaxRate\n\n=end sheet\n";
    assert_eq!(ask(file, "Sales.Tax"), "[20, 50]");
    assert_eq!(ask(file, "TaxRate == 1/5"), "true");
}

#[test]
fn a1_reference_is_not_special() {
    let errors = lint_errors("=sheet T\n\nA | B\n1 | *\n\nB := B2\n\n=end sheet\n");
    assert!(errors[0].contains("unknown name `B2`"), "{}", errors[0]);
}

// ---- evaluation ------------------------------------------------------------

#[test]
fn unresolved_name_is_a_compile_error() {
    let errors = lint_errors(
        "=sheet Sales\n\nRevenue | Cost | Profit\n1 | 2 | *\n\nProfit := Revnue - Cost\n\n=end sheet\n",
    );
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("test.omx:6:11:"), "{}", errors[0]);
    assert!(
        errors[0].contains("did you mean `Revenue`?"),
        "{}",
        errors[0]
    );
}

#[test]
fn one_type_error_blocks_execution() {
    let file = "=sheet Sales\n\nMonth | Revenue | Double | Bad\nJan | 100 | * | *\n\nDouble := Revenue * 2\nBad := Revenue + Month\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert_eq!(out.errors.len(), 1);
    assert!(
        out.errors[0].contains("cannot apply `+` to Integer and String"),
        "{}",
        out.errors[0]
    );
    assert!(
        out.output.is_empty(),
        "nothing may be calculated: {}",
        out.output
    );
}

#[test]
fn all_errors_reported_together() {
    let file = "=sheet T\n\nName | N | A | B | C\nx | 1 | * | * | *\n\nA := N + Name\nB := Name * 2\nC := not N\n\n=end sheet\n";
    assert_eq!(lint_errors(file).len(), 3);
}

#[test]
fn declaration_order_does_not_matter() {
    let file = "=sheet T\n\nRevenue | Cost | Margin | Profit\n100 | 60 | * | *\n\nMargin := Profit / Revenue\nProfit := Revenue - Cost\n\n=end sheet\n";
    assert_eq!(ask(file, "T.Margin"), "[2/5]");
}

#[test]
fn row_wise_self_reference() {
    let file = "=sheet Ledger\n\nAmount | Balance\n10 | *\n-3 | *\n5 | *\n\nBalance := (Ledger[Balance; *-1] // 0) + Amount\n\n=end sheet\n";
    assert_eq!(ask(file, "Ledger.Balance"), "[10, 7, 12]");
}

#[test]
fn cycle_detection() {
    let errors =
        lint_errors("=sheet T\n\nX | A | B\n1 | * | *\n\nA := B + 1\nB := A + 1\n\n=end sheet\n");
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("A → B → A"), "{}", errors[0]);
}

// ---- cli (the parts that do not need a process) ----------------------------

#[test]
fn view_shows_computed_values() {
    let file = sales_with("Profit := Revenue - Cost\n");
    assert_eq!(
        shown(&file),
        "\
=sheet Sales

Month | Region | Revenue | Cost | Profit
------|--------|---------|------|-------
Jan   | UK     |     100 |   60 |     40
Feb   | US     |     120 |   70 |     50
Mar   | UK     |     150 |   80 |     70
\n=end sheet\n"
    );
}

#[test]
fn lint_clean_and_type_error() {
    assert!(lint_errors(SALES).is_empty());
    let errors = lint_errors(&sales_with("Bad := Revenue + Month\n"));
    assert_eq!(errors.len(), 1);
}

#[test]
fn diagnostics_are_located() {
    let file =
        "=sheet T\n\nName | N | Bad\nx | 1 | *\n\n\n\n\n\n\n\n\n\nBad := N + Name\n\n=end sheet\n";
    let errors = lint_errors(file);
    assert!(
        errors[0].starts_with("test.omx:14:8: error:"),
        "{}",
        errors[0]
    );
    assert!(errors[0].contains("14 | Bad := N + Name"), "{}", errors[0]);
    assert!(errors[0].contains("^^^^^^^^"), "{}", errors[0]);
}

// ---- custom functions ----------------------------------------------------

const FUNCS: &str = "\
const Rate = 20%

fn Margin(revenue, cost) = (revenue - cost) / revenue
fn WithTax(x) = x * (1 + Rate)
fn Twice(x) = WithTax(WithTax(x))
fn Total(t) = t.Revenue.sum()
fn NameOf(id) = Customers[; ID == id].Name // 'Unknown'

=sheet Customers

ID | Name
1  | Ada
2  | Grace
\n=end sheet\n
=sheet Sales

Month | Revenue | Cost | Who | Margin | Gross | Twice | Buyer
Jan   | 100     | 60   | 1   | *      | *     | *     | *
Feb   | 120     | 90   | 9   | *      | *     | *     | *

Margin  := Margin(Revenue, Cost)
Gross   := Revenue.WithTax()
Twice   := Revenue |> Twice()
Buyer   := NameOf(Who)
\n=end sheet\n";

#[test]
fn custom_function_in_a_computed_column() {
    assert_eq!(ask(FUNCS, "Sales.Margin"), "[2/5, 1/4]");
    assert_eq!(ask(FUNCS, "Sales.Buyer"), "['Ada', 'Unknown']");
}

#[test]
fn custom_function_as_method_and_pipe_stage() {
    assert_eq!(ask(FUNCS, "Sales.Gross"), "[120, 144]");
    assert_eq!(ask(FUNCS, "Sales.Twice"), "[144, 172.8]");
    assert_eq!(ask(FUNCS, "100.WithTax()"), ask(FUNCS, "WithTax(100)"));
}

#[test]
fn custom_function_takes_sheets_and_vectors() {
    assert_eq!(ask(FUNCS, "Total(Sales)"), "220");
    assert_eq!(ask(FUNCS, "Total(Sales |> filter(Cost > 60))"), "120");
    assert_eq!(ask(FUNCS, "WithTax(Sales.Revenue)"), "[120, 144]");
}

#[test]
fn custom_function_does_not_see_the_callers_row() {
    let file = "fn Bad(x) = x + Cost\n\n=sheet T\n\nRevenue | Cost | A\n1 | 2 | *\n\nA := Bad(Revenue)\n\n=end sheet\n";
    let errors = lint_errors(file).join("\n");
    assert!(errors.contains("unknown name `Cost`"), "{errors}");
}

#[test]
fn custom_function_is_checked_for_each_call() {
    let err = calc_err(Some(FUNCS), "WithTax('ten')");
    assert!(
        err.contains("in `WithTax`: cannot apply `*` to String"),
        "{err}"
    );
    let err = calc_err(Some(FUNCS), "Margin(1)");
    assert!(err.contains("`Margin` takes 2 arguments, found 1"), "{err}");
    assert!(err.contains("Margin(revenue, cost)"), "{err}");
    let err = calc_err(Some(FUNCS), "Margin('ten', 1)");
    assert!(
        err.contains("in `Margin`: cannot apply `-` to String"),
        "{err}"
    );
    // Nothing is a tenth of nothing, and that is a value, not an error.
    assert_eq!(ask(FUNCS, "Margin(0, 1)"), "-Inf");
}

#[test]
fn custom_function_definitions_are_checked() {
    let errors = lint_errors("fn sum(x) = x\n").join("\n");
    assert!(errors.contains("`sum` is a built-in function"), "{errors}");
    let errors = lint_errors("fn F(x) = x\nfn F(y) = y\n").join("\n");
    assert!(
        errors.contains("function `F` is already defined"),
        "{errors}"
    );
    let errors = lint_errors("fn F(x, x) = x\n").join("\n");
    assert!(errors.contains("two parameters named `x`"), "{errors}");
    let errors = lint_errors("fn F(x) = F(x) + 1\n").join("\n");
    assert!(errors.contains("function `F` calls itself"), "{errors}");
    let errors = lint_errors("fn A(x) = B(x)\nfn B(x) = A(x)\n").join("\n");
    assert!(errors.contains("calls itself"), "{errors}");
    let errors = lint_errors("fn F(x) = x + Nope\n").join("\n");
    assert!(errors.contains("unknown name `Nope`"), "{errors}");
    assert!(lint_errors("fn F(t, n) = t[; n].Revenue + t[; Revenue > n].Cost.sum()\n").is_empty());
}

#[test]
fn a_time_finer_than_a_microsecond_is_not_a_duration() {
    let src =
        "=sheet S\n\nA : Time[*s]\n\n| A | B |\n| - | - |\n| 54ps | =(1.5ns) |\n\n=end sheet\n";
    let doc = omasheet_engine::doc::Document::from_text(src);
    let out = doc.snapshot();
    assert!(out.problems.is_empty(), "{:?}", out.problems);
    assert_eq!(out.sheets[0].rows[0][0].display, "54ps");
    // A `Duration` is exact to the microsecond.
    assert!(calc_err(None, "(1.5ns).Duration()").contains("exact to the microsecond"));
    assert!(calc_err(None, "(10.5(3)s).Duration()").contains("exact"));
    // It cannot move a date, and a `Time` does not without the cast.
    let said = calc_err(None, "2025-01-01T00:00 + 54ps");
    assert!(said.contains("`.Duration()`"), "{said}");
    assert_eq!(calc("(1h).Duration()"), "PT1H");
}

#[test]
fn cells_reading_rows_by_offset_are_not_circular() {
    // `A` reads `B` two rows up, and `B` reads `A` a row down: no cell of
    // either leads back to itself.
    let src = "=sheet S\n\n| A | B |\n| - | - |\n| 1 | =[A; *+1] |\n| 2 | |\n| =[B; *-2] | |\n\n=end sheet\n";
    let doc = omasheet_engine::doc::Document::from_text(src);
    let out = doc.snapshot();
    assert!(out.problems.is_empty(), "{:?}", out.problems);
    assert_eq!(out.sheets[0].rows[2][0].display, "2");
}

#[test]
fn a_column_range_counts_from_the_formulas_own_column() {
    let file = "=sheet T\n\nN | A | B   | C | D | E | F\n\
                 x | 1 | 2   | 3 | 4 | = sum([*-4..*-1; *])     | = [*-5..^*-2; *].max()\n\
                 y | 1 | 2.5 | 3 | 4 | = sum([1..*-1; *])       | = mean([*-5..-4; *])\n\
                 z | 1 | 2   | 3 | 4 | = [*-4..*-1; *].count()  | = min([*-3..*-2; *])\n\n=end sheet\n";
    assert_eq!(ask(file, "T.E"), "[10, 10.5, 4]");
    assert_eq!(ask(file, "T.F"), "[3, 2.166666666666666667, 3]");

    let errors = |cell: &str| {
        lint_errors(&format!(
            "=sheet T\n\nN | A | B | C\nx | 1 | 2 | {cell}\n\n=end sheet\n"
        ))
        .join("\n")
    };
    assert!(errors("= sum([*-9..*-1; *])").contains("runs past the first column"));
    assert!(errors("= sum([*-1..*+1; *])").contains("runs past the last column"));
    assert!(errors("= sum([*-3..*-1; *])").contains("the columns of this row differ"));
    assert!(errors("= sum([*-1..*; *])").contains("circular reference"));
}

#[test]
fn aggregates_take_several_vectors_and_blocks_together() {
    assert_eq!(
        ask(SALES, "sum(Sales[Revenue; 0..1], Sales[Revenue; 2])"),
        "370"
    );
    assert_eq!(
        ask(SALES, "mean(Sales.Revenue, Sales.Cost)"),
        "96.666666666666666667"
    );
    assert_eq!(ask(SALES, "max(Sales[Cost; 0..1], 75)"), "75");
    assert_eq!(ask(SALES, "count(Sales.Revenue, Sales[Cost; 0])"), "4");
    // A block of cells, every one of them.
    assert_eq!(ask(SALES, "sum(Sales[2..3; 0..1])"), "350");
    assert_eq!(
        ask(SALES, "min(Sales[Revenue; 2], Sales[2..3; 0..1])"),
        "60"
    );

    let errors =
        lint_errors(&SALES.replace("=end sheet\n", "\nT := sum(Revenue, Month)\n\n=end sheet\n"))
            .join("\n");
    assert!(errors.contains("needs values of one type"), "{errors}");
    let errors = lint_errors(&SALES.replace(
        "=end sheet\n",
        "\nT := sum(Sales[1..2; 0..1])\n\n=end sheet\n",
    ))
    .join("\n");
    assert!(
        errors.contains("the columns of this block differ"),
        "{errors}"
    );
}

// The scenarios of `align-polars-vocabulary`: the names are Polars' names.

/// A sheet whose `Note` is empty in one row, for counting and for emptiness.
const NOTES: &str = "\
=sheet T

Note | N
a    | 1
     | 2
c    | 3
d    | 4
\n=end sheet\n";

#[test]
fn counting_values_and_counting_rows() {
    assert_eq!(ask(NOTES, "T.Note.count()"), "3");
    assert_eq!(ask(NOTES, "T.Note.len()"), "4");
    assert_eq!(ask(NOTES, "T.len()"), "4");
    assert_eq!(ask(NOTES, "T[; N > 2].len()"), "2");
    // One name asked two questions; now each has its own.
    let errors = calc_err(Some(NOTES), "T.count()");
    assert!(
        errors.contains("for the rows of a sheet, write `len`"),
        "{errors}"
    );
}

#[test]
fn the_spread_and_the_middle() {
    assert_eq!(calc("[1, 3, 2, 4].median()"), "2.5");
    assert_eq!(calc("[1, 3, 2].median()"), "2");
    assert_eq!(calc("[2, 3, 4].product()"), "24");
    assert_eq!(calc("[5, 6, 7].first()"), "5");
    assert_eq!(calc("[5, 6, 7].last()"), "7");
    // The textbook set: a population deviation of 2, and a sample's above it.
    let set = "[2, 4, 4, 4, 5, 5, 7, 9]";
    assert_eq!(calc(&format!("{set}.std(0)")), "2");
    assert_eq!(calc(&format!("{set}.var(0)")), "4");
    assert_eq!(calc(&format!("{set}.std()")), "2.138089935299395");
    // A quantile is taken at the nearest value, as Polars takes it, so it is
    // one of the values and keeps their type.
    assert_eq!(calc("[1, 2, 3, 4].quantile(0)"), "1");
    assert_eq!(calc("[1, 2, 3, 4].quantile(0.5)"), "3");
    assert_eq!(calc("[1, 2, 3, 4].quantile(1)"), "4");
    let errors = calc_err(None, "[1, 2].quantile(2)");
    assert!(errors.contains("from 0 to 1"), "{errors}");
}

#[test]
fn the_first_rows_the_last_and_the_one_before() {
    // Each is the selection it is equivalent to, for a sheet and a column.
    assert_eq!(ask(SALES, "(Sales |> head(2)).Month"), "['Jan', 'Feb']");
    assert_eq!(ask(SALES, "(Sales |> tail(2)).Month"), "['Feb', 'Mar']");
    assert_eq!(
        ask(SALES, "Sales |> head(2) |> select(Revenue) |> sum()"),
        "220"
    );
    assert_eq!(ask(SALES, "Sales.Revenue.head(2)"), "[100, 120]");
    assert_eq!(ask(SALES, "Sales.Revenue.tail(2)"), "[120, 150]");
    assert_eq!(
        ask(SALES, "Sales[Revenue; ^2]"),
        ask(SALES, "Sales.Revenue.head(2)")
    );
    // A shift is the cursor offset written as a function, so the row before
    // the first is empty.
    let file = sales_with("Prev := Sales.Revenue.shift(1)\nSame := Sales[Revenue; *-1]\n");
    assert_eq!(ask(&file, "Sales.Prev"), "[empty, 100, 120]");
    assert_eq!(ask(&file, "Sales.Prev"), ask(&file, "Sales.Same"));
    // It reads the cursor, so like `*` it belongs in a sheet's own formula.
    let errors = calc_err(Some(SALES), "Sales.Revenue.shift(1)");
    assert!(errors.contains("needs a current row"), "{errors}");
}

#[test]
fn empty_or_not() {
    assert_eq!(
        ask(NOTES, "T.Note.is_null()"),
        "[false, true, false, false]"
    );
    assert_eq!(
        ask(NOTES, "T.Note.is_not_null()"),
        "[true, false, true, true]"
    );
    // The function and the operator it stands for are the same thing, and
    // each takes one value.
    assert_eq!(ask(NOTES, "fill_null(T[Note; 1], 'none')"), "none");
    assert_eq!(
        ask(NOTES, "T[Note; 1] // 'none'"),
        ask(NOTES, "fill_null(T[Note; 1], 'none')")
    );
    assert_eq!(
        ask(NOTES, "is_in(T[N; 0], [1, 2])"),
        ask(NOTES, "T[N; 0] in [1, 2]")
    );
}

#[test]
fn a_nan_and_a_missing_value_are_different_absences() {
    // A NaN is a Float; an empty cell is a missing value. So `is_nan` of an
    // empty cell has no answer, where `is_null` of it has one.
    assert_eq!(calc("[is_nan(0/0), is_null(0/0)]"), "[true, false]");
    assert_eq!(calc("[is_nan(1), is_not_nan(1)]"), "[false, true]");
    // An infinity is a number, however large.
    assert_eq!(calc("[is_nan(1/0), is_not_nan(1/0)]"), "[false, true]");
    assert_eq!(ask(NOTES, "is_nan(T[Note; 1])"), "empty");
    assert_eq!(ask(NOTES, "is_null(T[Note; 1])"), "true");
    // Over a column, each cell in turn.
    assert_eq!(
        ask(NOTES, "T.Note.is_nan()"),
        "[false, empty, false, false]"
    );
}

#[test]
fn casting_is_converting() {
    // Four spellings of one conversion.
    assert_eq!(calc("cast(19.99, Integer)"), "19");
    assert_eq!(calc("Integer(19.99)"), "19");
    assert_eq!(calc("(19.99).Integer()"), "19");
    assert_eq!(calc("(19.99).Integer()"), "19");
    // `Int` is what this type was called before, and is still read.
    assert_eq!(calc("(19.99).Int()"), "19");
    assert_eq!(calc("cast(19.99, Int)"), "19");
    let errors = calc_err(None, "cast(1, Nope)");
    assert!(errors.contains("unknown type `Nope`"), "{errors}");
}

// ---- the kinds of text ---------------------------------------------------

#[test]
fn text_is_read_as_a_narrower_kind_of_text() {
    // The same four spellings a number's conversion has.
    let address = "name@example.com";
    assert_eq!(calc(&format!("cast('{address}', Email)")), address);
    assert_eq!(calc(&format!("Email('{address}')")), address);
    assert_eq!(calc(&format!("'{address}'.Email()")), address);
    assert_eq!(calc(&format!("'{address}'.Email()")), address);
    assert_eq!(calc("'https://example.com'.Url()"), "https://example.com");
    let uuid = "7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f";
    assert_eq!(calc(&format!("'{uuid}'.Uuid()")), uuid);
    // Any of them is text, and goes where text is asked for.
    assert_eq!(calc(&format!("'{address}'.Email().String()")), address);
}

#[test]
fn text_that_does_not_read_as_one_says_so() {
    let errors = calc_err(None, "Email('nope')");
    assert!(errors.contains("`nope` is not an Email"), "{errors}");
    let errors = calc_err(None, "Url('example.com')");
    assert!(errors.contains("`example.com` is not a Url"), "{errors}");
    // One kind of text is not another, and a number is none of them.
    assert!(calc_err(None, "Uuid('https://example.com')").contains("not a Uuid"));
    let errors = calc_err(None, "Email(42)");
    assert!(errors.contains("cannot be applied"), "{errors}");
}

/// The declared route: a cell that does not read as the column's kind of
/// text is a problem in the text, found before anything is calculated.
#[test]
fn a_column_declared_a_kind_of_text_takes_only_text_that_reads_as_one() {
    let file = |contact: &str| {
        format!(
            "=sheet Contacts\n\nContact : Email\n\n| Contact |\n| ------- |\n| {contact} |\n\n=end sheet\n"
        )
    };
    assert!(shown(&file("name@example.com")).contains("name@example.com"));
    for bad in ["nope", "42"] {
        let errors = lint_errors(&file(bad));
        assert!(
            errors
                .iter()
                .any(|e| e.contains(&format!("`{bad}` is not an `Email` literal"))),
            "{bad}: {errors:?}"
        );
    }
    // A `String` column still takes anything, as it always has.
    let text =
        "=sheet Contacts\n\nContact : String\n\n| Contact |\n| ------- |\n| nope |\n\n=end sheet\n";
    assert!(shown(text).contains("nope"));
}

/// The converting route, which is how a column of text that came in from a
/// file is cleaned: the cell that does not read says so and the rest of the
/// file is still calculated and still written out. The declared route above
/// stops the file instead, so these two are not the same thing.
#[test]
fn a_conversion_that_fails_marks_its_own_cell_and_leaves_the_file_calculating() {
    let file = "=sheet Contacts\n\n| Written          | Checked |\n| ---------------- | ------- |\n| name@example.com | *       |\n| nope             | *       |\n\nChecked := Written.Email()\n\n=end sheet\n";
    let out = view_with("test.omx", file, exact());
    // The good row is calculated, the bad one is an error where it is.
    assert!(out.output.contains("name@example.com"), "{}", out.output);
    assert!(out.output.contains("#ERROR"), "{}", out.output);
    // And the failure is reported, without taking the file's output away.
    assert!(
        out.errors
            .iter()
            .any(|e| e.contains("`nope` is not an Email")),
        "{:?}",
        out.errors
    );
}

#[test]
fn a_fraction_of_a_second_is_written_and_read_back() {
    // A time keeps nine digits of a second, and shows the digits it holds
    // rather than the nine it could.
    assert_eq!(calc("09:30:00.5"), "09:30:00.5");
    assert_eq!(calc("09:30:00.123456789"), "09:30:00.123456789");
    assert_eq!(calc("00:00:00.000000001"), "00:00:00.000000001");
    // A date-time keeps six, that being the unit it is held in (D68).
    assert_eq!(calc("2025-01-31T09:30:00.5"), "2025-01-31T09:30:00.5");
    assert_eq!(
        calc("2025-01-31T09:30:00.123456"),
        "2025-01-31T09:30:00.123456"
    );
    // Without a fraction nothing changes: the seconds are shown only when
    // they are not zero, as before.
    assert_eq!(calc("09:30:00"), "09:30");
    assert_eq!(calc("2025-01-31T09:30:00"), "2025-01-31T09:30");
}

#[test]
fn a_second_past_what_the_unit_keeps_is_reported() {
    // A seventh digit on a date-time is said, not silently dropped.
    let errors = calc_err(None, "2025-01-31T09:30:00.0000001");
    assert!(errors.contains("a date-time holds 6 digits"), "{errors}");
    let errors = calc_err(None, "09:30:00.0000000001");
    assert!(errors.contains("a time holds 9 digits"), "{errors}");
}

#[test]
fn the_parts_of_a_second() {
    // Each is what is left after the second, in its own unit.
    assert_eq!(calc("09:30:00.5.millisecond()"), "500");
    assert_eq!(calc("09:30:00.5.microsecond()"), "500000");
    assert_eq!(calc("09:30:00.5.nanosecond()"), "500000000");
    assert_eq!(calc("09:30:00.123456789.nanosecond()"), "123456789");
    // The second itself is unchanged by the fraction beside it.
    assert_eq!(calc("09:30:15.5.second()"), "15");
    // A date-time answers too, to the microsecond it holds.
    assert_eq!(calc("2025-01-31T09:30:00.25.millisecond()"), "250");
    assert_eq!(calc("2025-01-31T09:30:00.25.microsecond()"), "250000");
    // Nothing after the second is zero, not empty.
    assert_eq!(calc("09:30:15.millisecond()"), "0");
}

const ROWS: &str =
    "=sheet Sales\n\nMonth | Revenue\nJan | 100\nFeb | 120\nMar | 150\nApr | 90\n\n=end sheet\n";

#[test]
fn a_sheet_may_be_calculated_from_another() {
    let file = format!("{ROWS}\n\n=sheet Top := Sales |> head(3)\n");
    let out = shown(&file);
    // Its columns are the source's, and its rows are the ones kept.
    assert!(out.contains("=sheet Top\n"), "{out}");
    let top = out.split("=sheet Top\n").nth(1).unwrap();
    assert!(top.contains("Month | Revenue"), "{top}");
    assert!(top.contains("Jan"), "{top}");
    assert!(top.contains("Mar"), "{top}");
    assert!(!top.contains("Apr"), "{top}");
}

#[test]
fn a_calculated_sheet_takes_the_columns_its_expression_keeps() {
    let file = format!("{ROWS}\n\n=sheet Big := Sales |> filter(Revenue > 100) |> select(Month)\n");
    let out = shown(&file);
    let big = out.split("=sheet Big\n").nth(1).unwrap();
    // `select` says which columns, and the filter which rows: neither is
    // known from the text of this sheet, there being none.
    assert!(big.contains("Month"), "{big}");
    assert!(!big.contains("Revenue"), "{big}");
    assert!(big.contains("Feb") && big.contains("Mar"), "{big}");
    assert!(!big.contains("Jan"), "{big}");
}

#[test]
fn a_calculated_sheet_may_be_calculated_from_one() {
    let file =
        format!("{ROWS}\n\n=sheet Top := Sales |> head(3)\n\n=sheet One := Top |> head(1)\n");
    let out = shown(&file);
    let one = out.split("=sheet One\n").nth(1).unwrap();
    assert!(one.contains("Jan"), "{one}");
    assert!(!one.contains("Feb"), "{one}");
}

#[test]
fn a_sheet_calculated_from_itself_is_reported() {
    let file = "=sheet A := B |> head(1)\n\n=sheet B := A |> head(1)\n";
    let out = view_with("test.omx", file, exact());
    assert!(
        out.errors.iter().any(|e| e.contains("itself")),
        "{:?}",
        out.errors
    );
}

#[test]
fn a_sheet_calculated_from_what_is_not_a_sheet_is_reported() {
    let file = format!("{ROWS}\n\n=sheet Bad := Sales.Revenue\n");
    let errors = lint_errors(&file);
    assert!(
        errors.iter().any(|e| e.contains("a sheet needs a sheet")),
        "{errors:?}"
    );
}

#[test]
fn the_parts_of_a_year() {
    assert_eq!(calc("month_start(2025-02-10)"), "2025-02-01");
    assert_eq!(calc("month_end(2025-02-10)"), "2025-02-28");
    assert_eq!(calc("[2025-02-10, 2025-12-31].quarter()"), "[1, 4]");
    assert_eq!(calc("[2025-01-01, 2025-12-31].ordinal_day()"), "[1, 365]");
    // The ISO week belongs to the year its Thursday is in, so the last days
    // of 2025 are week 1 of 2026, and the first day of 2027 is week 53.
    assert_eq!(calc("2025-01-01.week()"), "1");
    assert_eq!(calc("2025-12-29.week()"), "1");
    assert_eq!(calc("2027-01-01.week()"), "53");
}

// ---- a columnar core: the two gates ---------------------------------------

/// A file whose columns are lowered or not for a reason each.
const GATES: &str = "\
const Rate = 20%

=sheet Sales

| Month | Revenue | Cost | Profit | Tax | Share | Running | Big   |
| ----- | ------- | ---- | ------ | --- | ----- | ------- | ----- |
| Jan   | 100     | 60   | *      | *   | *     | *       | *     |
| Feb   | 120     | 70   | *      | *   | *     | *       | *     |
| Mar   | 150     | 80   | *      | *   | *     | *       | *     |

Profit  := Revenue - Cost
Tax     := Profit * Rate
Share   := Revenue / 7.0
Running := Profit + [Running; *-1] // 0
Big     := Revenue > Cost
\n=end sheet\n";

/// A file calculated one way or the other, as an engine of its own: what
/// became of each column it could have lowered, and every cell of it as it
/// is shown.
fn calculated(file: &str, lowering: Lowering) -> (Vec<(String, Attempt)>, Vec<String>) {
    let (program, diags) = compile(file, 0);
    assert!(diags.is_empty(), "{diags:?}");
    let options = Options {
        lowering,
        exact: true,
        ..Options::default()
    };
    let engine = Engine::with_options(&program, options);
    engine.run();
    let attempts = engine
        .attempts()
        .into_iter()
        .map(|(t, c, a)| (program.sheets[t].cols[c].name.clone(), a))
        .collect();
    let mut shown = Vec::new();
    for (t, sheet) in program.sheets.iter().enumerate() {
        for c in 0..sheet.cols.len() {
            for r in 0..sheet.nrows {
                shown.push(engine.show(&engine.cell_shown(t, c, r), true));
            }
        }
    }
    (attempts, shown)
}

/// What became of one column, with lowering forced.
fn attempt(file: &str, name: &str) -> Option<Attempt> {
    calculated(file, Lowering::Always)
        .0
        .into_iter()
        .find(|(col, _)| col == name)
        .map(|(_, a)| a)
}

#[test]
fn an_elementwise_column_is_computed_in_one_step() {
    assert_eq!(attempt(GATES, "Profit"), Some(Attempt::Lowered));
    // And the values are the engine's, to the digit.
    assert_eq!(ask(GATES, "Sales.Profit"), "[40, 50, 70]");
}

#[test]
fn a_row_recursive_column_stays_on_the_engine() {
    // It reads the row before it, so the first gate never offers it.
    assert_eq!(attempt(GATES, "Running"), None);
    assert_eq!(ask(GATES, "Sales.Running"), "[0, 50, 120]");
}

#[test]
fn a_quotient_stays_on_the_engine_and_is_rounded_to_its_scale() {
    // Polars 0.55 rounds a decimal quotient at the larger scale of its sides,
    // so the engine gives it, to the eighteen places the type gives the quotient.
    assert_eq!(attempt(GATES, "Share"), Some(Attempt::Refused));
    assert_eq!(
        ask(GATES, "Sales.Share"),
        "[14.285714285714285714, 17.142857142857142857, 21.428571428571428571]"
    );
}

#[test]
fn a_percentage_or_a_fraction_column_of_the_text_is_held_as_a_decimal() {
    // D69's dress is display, and `cell_of` puts it back on from the
    // column's own type, so such a column is held as the `Decimal(38, s)`
    // its values already are. `column_of` used to decline the pair, and
    // every aggregate over one was refused for want of a column to take.
    let file = "\
=sheet T

Share : Percent
Part  : Fraction

| Item | Share | Part |
| ---- | ----- | ---- |
| a    | 20%   | 1/2  |
| b    | 10%   | 1/4  |
| c    | 30%   | 1/8  |
\n=end sheet\n";
    // A `Percent` column is a decimal in a dress, and is lowered. A `Fraction`
    // is an exact rational, which no dataframe holds, so its column is the
    // engine's, and so is every aggregate of it.
    for expr in ["T.Share.sum()", "T.Share.mean()", "T.Share.max()"] {
        let ran = both_ways(file, expr, None);
        assert_eq!(ran.aggregates, [Attempt::Lowered], "{expr}");
    }
    for expr in ["T.Part.sum()", "T.Part.mean()", "T.Part.min()"] {
        let ran = both_ways(file, expr, None);
        assert_ne!(ran.aggregates, [Attempt::Lowered], "{expr}");
    }
}

/// A column lowers by its type, declared or inferred from all its cells
/// (widen-polars-lowering D-W1, D-W2): a `Fraction` and an `Any` never do.
#[test]
fn a_plan_is_over_columns_of_one_known_type() {
    // Inferred, with nothing declared: whole numbers are `Integer`.
    let inferred = "\
=sheet T

| A | B | C |
| - | - | - |
| 1 | 2 | * |
| 3 | 4 | * |

C := A + B
\n=end sheet\n";
    assert_eq!(attempt(inferred, "C"), Some(Attempt::Lowered));
    assert_eq!(ask(inferred, "T.C"), "[3, 7]");
    // A column of fractions is the engine's, however it is written.
    let fractions = "\
=sheet T

A : Fraction

| A   | B | C |
| --- | - | - |
| 1/3 | 2 | * |
| 1/6 | 4 | * |

C := A + B
\n=end sheet\n";
    assert_ne!(attempt(fractions, "C"), Some(Attempt::Lowered));
    assert_eq!(ask(fractions, "T.C"), "[7/3, 25/6]");
    // One that mixes types has no one type, so it is the engine's too.
    let mixed = "\
=sheet T

| A     | B | C |
| ----- | - | - |
| 1     | 2 | * |
| apple | 4 | * |

C := A == B
\n=end sheet\n";
    assert_ne!(attempt(mixed, "C"), Some(Attempt::Lowered));
}

/// A percentage in an expression is the `Decimal` it holds, and the dress of
/// the result is the checker's (widen-polars-lowering D-W3): two percentages
/// a percentage, any other mix the plain number. Both paths agree, to the
/// digit and in the dress.
#[test]
fn a_percentage_in_an_expression_is_lowered() {
    let file = "\
const TaxRate = 20%

=sheet T

Rate : Percent

| N   | Rate | Plus | Scaled | Both | Whole | Mixed | Fixed | Tax | Cut |
| --- | ---- | ---- | ------ | ---- | ----- | ----- | ----- | --- | --- |
| 100 | 5%   | *    | *      | *    | *     | *     | *     | *   | *   |
| 250 | 12.5%| *    | *      | *    | *     | *     | *     | *   | *   |

Plus   := Rate + 2%
Scaled := N * 5%
Both   := 5% + 3%
Whole  := 1 + 2
Mixed  := Rate * 2
Fixed  := Rate + 5%
Tax    := N * TaxRate
Cut    := N - N * 10%
\n=end sheet\n";
    let (lowered, shown) = calculated(file, Lowering::Always);
    let (_, engine) = calculated(file, Lowering::Never);
    assert_eq!(shown, engine);
    // An expression that reads no column has nothing to lower over, a whole
    // number sum as much as a sum of percentages.
    let attempt = |name: &str| lowered.iter().find(|(col, _)| col == name).map(|(_, a)| *a);
    assert_eq!(attempt("Both"), attempt("Whole"));
    for name in ["Plus", "Scaled", "Mixed", "Fixed", "Tax", "Cut"] {
        assert_eq!(attempt(name), Some(Attempt::Lowered), "{name}");
    }
}

/// `examples/budget.omx`: `Tax := Profit * TaxRate`, where the constant is a
/// percentage, is money, which is exact, so it is the engine's and is not
/// lowered, and it gives the same answer whether lowering is asked for or not.
#[test]
fn money_in_the_budget_is_not_lowered() {
    let file = include_str!("../../examples/budget.omx");
    let (lowered, shown) = calculated(file, Lowering::Always);
    let (_, engine) = calculated(file, Lowering::Never);
    assert_eq!(shown, engine);
    let tax = lowered
        .iter()
        .find(|(col, _)| col == "Tax")
        .map(|(_, a)| *a);
    assert_eq!(tax, Some(Attempt::Refused));
}

/// `+ - * /` of values with an uncertainty are two `Float64` expressions, the
/// value and the sigma (widen-polars-lowering D-W5). The two paths agree on
/// the value to the bit, and on the sigma to the digit shown here.
#[test]
fn an_uncertain_operation_is_lowered() {
    let file = "\
=sheet T

V : Scientific
S : Scientific

| V        | S       | N | Sum | Diff | Prod | Quot | Scale | Price | Tiny | Whole | Mix | Chain |
| -------- | ------- | - | --- | ---- | ---- | ---- | ----- | ----- | ---- | ----- | --- | ----- |
| 10 ± 0.1 | 20.5(3) | 4 | *   | *    | *    | *    | *     | *     | *    | *     | *   | *     |
| 7.5(2)   | 0.5(1)  | 2 | *   | *    | *    | *    | *     | *     | *    | *     | *   | *     |
| 3 ± 0    | 2 ± 0.5 | 5 | *   | *    | *    | *    | *     | *     | *    | *     | *   | *     |
| 0.1(1)   | 19.99(1)| 7 | *   | *    | *    | *    | *     | *     | *    | *     | *   | *     |
|          | 2 ± 0.5 | 3 | *   | *    | *    | *    | *     | *    | *     | *     | *   | *     |

Sum   := V + S
Diff  := V - S
Prod  := V * S
Quot  := V / S
Scale := V * 1.5
Price := V * 19.99
Tiny  := V + 0.1
Whole := N * V
Mix   := V / N
Chain := (V + S) * V / S
\n=end sheet\n";
    let (lowered, shown) = calculated(file, Lowering::Always);
    let (_, engine) = calculated(file, Lowering::Never);
    // An uncertainty is a `Float`, which two paths (and two platforms' maths
    // libraries) agree on to the last digit or two, not always the last.
    assert_eq!(shown.len(), engine.len());
    for (a, b) in shown.iter().zip(&engine) {
        let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
        assert_eq!(a.len(), b.len(), "{a:?} {b:?}");
        for (x, y) in a.iter().zip(&b) {
            match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(x), Ok(y)) => assert!((x - y).abs() <= 1e-13 * x.abs().max(y.abs()), "{x} {y}"),
                _ => assert_eq!(x, y),
            }
        }
    }
    for name in [
        "Sum", "Diff", "Prod", "Quot", "Scale", "Price", "Tiny", "Whole", "Mix", "Chain",
    ] {
        let attempt = lowered.iter().find(|(col, _)| col == name).map(|(_, a)| *a);
        assert_eq!(attempt, Some(Attempt::Lowered), "{name}");
    }
}

/// `+ - * /` of quantities, and of a quantity and a number, are the numbers
/// in the unit of the column they are for (widen-polars-lowering D-W4): the
/// units are worked out once, a sum converts its right side to the left's,
/// and a product or a quotient of two dimensions is held in the unit of the
/// column that declares it. Both paths agree, to the digit.
#[test]
fn a_quantity_operation_is_lowered() {
    let file = "\
=sheet Q

Width  : Length
Height : Length
Depth  : Length[mm]
Area   : Area
Volume : Volume
Girth  : Length
Gap    : Length[cm]
Half   : Length
Cut    : Length
Kilos  : Mass
Grams  : Mass[g]
Total  : Mass
Less   : Mass[g]
Scaled : Mass[g]

| Width | Height | Depth | Area | Volume | Girth | Gap | Half | Cut | Kilos  | Grams | Total | Less | Scaled |
| ----- | ------ | ----- | ---- | ------ | ----- | --- | ---- | --- | ------ | ----- | ----- | ---- | ------ |
| 20cm  | 30cm   | 5mm   | *    | *      | *     | *   | *    | *   | 5kg    | 300g  | *     | *    | *      |
| 2m    | 150cm  | 12mm  | *    | *      | *     | *   | *    | *   | 7.5(2)kg | 5g  | *     | *    | *      |
| 0.1m  | 3(1)cm | 7mm   | *    | *      | *     | *   | *    | *   | 0.3kg  | 2.5kg | *     | *    | *      |
|       | 40cm   | 1mm   | *    | *      | *     | *   | *    | *   |        | 1kg   | *     | *    | *      |

Area   := Width * Height
Volume := Width * Height * Depth
Girth  := 2 * (Width + Height)
Gap    := Width - Height
Half   := Width / 2
Cut    := Width * 0.75
Total  := Kilos + Grams
Less   := Kilos - Grams
Scaled := Kilos * 1.5
\n=end sheet\n";
    let (lowered, shown) = calculated(file, Lowering::Always);
    let (_, engine) = calculated(file, Lowering::Never);
    assert_eq!(shown, engine);
    assert_eq!(ask(file, "Q.Area")[..11].to_string(), "[0.06m^2, 3");
    for name in [
        "Area", "Volume", "Girth", "Gap", "Half", "Cut", "Total", "Less", "Scaled",
    ] {
        let attempt = lowered.iter().find(|(col, _)| col == name).map(|(_, a)| *a);
        assert_eq!(attempt, Some(Attempt::Lowered), "{name}");
    }
}

/// What stays on the engine, with the same answer either way: an offset unit,
/// a quantity of no declared kind, a result with no dimension, two dimensions
/// added, and a divisor of nought (widen-polars-lowering D-W4, 3.5).
#[test]
fn a_quantity_the_plan_cannot_hold_is_the_engines() {
    let file = "\
=sheet Q

Width  : Length
Height : Length
Kilos  : Mass
Warm   : Temperature
Free   : Quantity

| Width | Height | Kilos | N | Warm | Free | Pure | Bad | Part | Next | Twice |
| ----- | ------ | ----- | - | ---- | ---- | ---- | --- | ---- | ---- | ----- |
| 20cm  | 30cm   | 5kg   | 2 | 20°C | 5kg  | *    | *   | *    | *    | *     |
| 2m    | 150cm  | 7kg   | 0 | 25°C | 2m   | *    | *   | *    | *    | *     |

Pure  := Width / Height
Bad   := Width + Kilos
Part  := Kilos / N
Next  := Warm + 5K
Twice := Free * 2
\n=end sheet\n";
    let (lowered, shown) = calculated(file, Lowering::Always);
    let (_, engine) = calculated(file, Lowering::Never);
    assert_eq!(shown, engine);
    for name in ["Pure", "Bad", "Part", "Next", "Twice"] {
        let attempt = lowered.iter().find(|(col, _)| col == name).map(|(_, a)| *a);
        assert_ne!(attempt, Some(Attempt::Lowered), "{name}");
    }
}

const APPLY_ORDERS: &str = "\
=sheet Orders

| Region | Qty | Price |
| ------ | --- | ----- |
| North  | 2   | 10    |
| South  | 1   | 5.5   |
| North  | 3   | 4     |
| South  | 4   | 2     |
| East   | 1   | 100   |
\n=end sheet\n
=sheet Targets

| Region | Goal |
| ------ | ---- |
| South  | 70   |
| North  | 50   |
| North  | 60   |
\n=end sheet\n
fn GoalsOf(rows) = Targets[; Region == rows[Region; 0]] |> select(Goal)
fn Worth(orders) = (orders.Qty * orders.Price).sum()
fn Biggest(rows) = rows.Qty.max()
fn Top2(rows) = rows |> sort(Qty, desc) |> head(2) |> select(Qty, Price)
fn Whole(rows) = rows
fn Only(rows) = rows.Qty

=sheet Goals := Orders |> group_by(Region) |> apply(GoalsOf)
\n=sheet Biggest := Goals |> sort(Goal, desc) |> head(1)
\n=sheet BestTwo := Orders |> group_by(Region) |> apply(Top2)
\n=sheet Dearest := RegionWorth |> sort(Worth, desc) |> head(2)
\n=sheet Smallest := BestTwo |> sort(Price) |> head(2)
\n=sheet Onlys := Orders |> group_by(Region) |> apply(Only)
\n=sheet RegionWorth := Orders |> group_by(Region) |> apply(Worth)
\n=sheet Named := Orders |> group_by(Region) |> apply(Total := Worth)
";

/// `apply(Fn)` after `group_by` calls the function once on the rows of each
/// group, as a sheet, and a row for each group has the keys and what the
/// function gave (add-group-apply).
#[test]
fn apply_calls_a_function_on_each_group() {
    assert_eq!(
        ask(APPLY_ORDERS, "RegionWorth.Region"),
        "['East', 'North', 'South']"
    );
    assert_eq!(ask(APPLY_ORDERS, "RegionWorth.Worth"), "[100, 32, 13.5]");
    // The same as the aggregate it stands for, in the same order.
    assert_eq!(ask(APPLY_ORDERS, "Named.Total"), "[100, 32, 13.5]");
}

/// A function that gives rows of the sheet makes a row for each of them, with
/// the keys of its group, in the order of the groups.
#[test]
fn apply_of_a_sheet_makes_the_rows_of_each_group() {
    let f = APPLY_ORDERS;
    assert_eq!(
        ask(f, "BestTwo.Region"),
        "['East', 'North', 'North', 'South', 'South']"
    );
    assert_eq!(ask(f, "BestTwo.Qty"), "[1, 3, 2, 4, 1]");
    assert_eq!(ask(f, "BestTwo.Price"), "[100, 4, 10, 2, 5.5]");
    // A column the keys also name is the function's to leave out.
    let clash = lint_errors(&format!(
        "{f}\n\n=sheet G := Orders |> group_by(Region) |> apply(Whole)\n"
    ))
    .join("\n");
    assert!(clash.contains("also a key"), "{clash}");
}

/// What `apply` makes is an ordinary calculated sheet: later stages read it.
#[test]
fn what_apply_makes_is_read_by_later_stages() {
    let f = APPLY_ORDERS;
    assert_eq!(ask(f, "Dearest.Region"), "['East', 'North']");
    assert_eq!(ask(f, "Smallest.Region"), "['South', 'North']");
    assert_eq!(ask(f, "Smallest.Price"), "[2, 4]");
}

/// A function that gives rows of another sheet makes a row for each of them,
/// with the keys of its group: a group it gives none for has no rows.
#[test]
fn apply_of_another_sheets_rows_pairs_them_with_the_group() {
    let f = APPLY_ORDERS;
    assert_eq!(ask(f, "Goals.Region"), "['North', 'North', 'South']");
    assert_eq!(ask(f, "Goals.Goal"), "[50, 60, 70]");
    // And what it makes is read by a later stage as any sheet is.
    assert_eq!(ask(f, "Biggest.Region"), "['South']");
    assert_eq!(ask(f, "Biggest.Goal"), "[70]");
}

/// A group the function fails on is an error in its own row, and the other
/// groups are worked out.
#[test]
fn apply_fails_a_group_in_its_own_row() {
    let f = APPLY_ORDERS;
    // A column of one row is its one value, as a cell's is; a column of two
    // is an error in that group's row, and East is still worked out.
    assert_eq!(ask(f, "Onlys[Only; 0]"), "1");
    let why = calc_err(Some(f), "Onlys[Only; 1]");
    assert!(why.contains("a cell holds one value"), "{why}");
}

/// `apply` and `agg` make the same groups in the same order, an empty key
/// first as a group of its own, and a group the function gives no rows for
/// has none.
#[test]
fn apply_makes_the_groups_agg_makes() {
    let f = "\
=sheet T

| K | V |
| - | - |
| b | 1 |
|   | 2 |
| a | 3 |
| b | 4 |
\n=end sheet\n
fn Sum(rows) = rows.V.sum()
fn Big(rows) = rows |> sort(V, desc) |> head(1) |> select(V)
fn None(rows) = rows[; V > 100] |> select(V)

=sheet ByApply := T |> group_by(K) |> apply(Sum)
\n=sheet ByAgg := T |> group_by(K) |> agg(Sum := V.sum())
\n=sheet Tops := T |> group_by(K) |> apply(Big)
\n=sheet Nothing := T |> group_by(K) |> apply(None)
";
    assert_eq!(ask(f, "ByApply.K"), ask(f, "ByAgg.K"));
    assert_eq!(ask(f, "ByApply.Sum"), ask(f, "ByAgg.Sum"));
    assert_eq!(ask(f, "ByApply.Sum"), "[2, 3, 5]");
    assert_eq!(ask(f, "Tops.V"), "[2, 3, 4]");
    assert_eq!(ask(f, "Nothing.V"), "[]");
}

/// A function that gives a value, over an expression of the group's columns,
/// is calculated by Polars for every group at once, and gives what the engine
/// gives (add-group-apply D-A6); one it cannot calculate there is the engine's.
#[test]
fn apply_of_a_value_is_lowered_with_its_body() {
    let f = format!(
        "{APPLY_ORDERS}\nfn Hi(rows) = rows.Qty.max()\n\
         \n=sheet Peak := Orders |> group_by(Region) |> apply(Hi)\n"
    );
    for expr in [
        "RegionWorth.Worth",
        "RegionWorth.Region",
        "Peak.Hi",
        "Named.Total",
    ] {
        both_ways(&f, expr, None);
    }
    // The aggregate of an expression, and of a column, each taken by Polars.
    for expr in ["RegionWorth.Worth", "Peak.Hi"] {
        let ran = both_ways(&f, expr, None);
        assert!(!ran.aggregates.is_empty(), "{expr}");
        assert!(
            ran.aggregates.iter().all(|a| *a == Attempt::Lowered),
            "{expr}"
        );
    }
}

/// A function that gives the group's own rows, by `sort`, `head`, `tail` and
/// a row condition, is taken by Polars for every group at once and gives the
/// rows the engine gives, in the same order, ties and empty cells included.
#[test]
fn apply_of_rows_is_lowered_with_its_steps() {
    let f = "\
=sheet T

| K | V | W |
| - | - | - |
| b | 3 | 1 |
|   | 2 | 9 |
| a | 3 | 2 |
| b | 3 | 3 |
| a |   | 4 |
| b | 7 | 5 |
| a | 1 | 6 |
|   | 5 | 7 |
\n=end sheet\n
fn Best(rows) = rows |> sort(V, desc) |> head(2) |> select(V, W)
fn Low(rows) = rows |> sort(V) |> head(2) |> select(W)
fn Last(rows) = rows |> tail(2) |> select(W)
fn Big(rows) = rows[; V > 2] |> sort(W, desc) |> select(V, W)
fn Both(rows) = rows[; W > 1] |> sort(V, W) |> head(1) |> select(W)
fn Twice(rows) = rows |> sort(V) |> head(2) |> tail(1) |> select(W)
fn Every(rows) = rows |> select(V)

=sheet Best := T |> group_by(K) |> apply(Best)
\n=sheet Low := T |> group_by(K) |> apply(Low)
\n=sheet Last := T |> group_by(K) |> apply(Last)
\n=sheet Big := T |> group_by(K) |> apply(Big)
\n=sheet Both := T |> group_by(K) |> apply(Both)
\n=sheet Twice := T |> group_by(K) |> apply(Twice)
\n=sheet Every := T |> group_by(K) |> apply(Every)
";
    for expr in [
        "Best.K", "Best.V", "Best.W", "Low.W", "Last.K", "Last.W", "Big.K", "Big.W", "Both.K",
        "Both.W", "Twice.W", "Every.V",
    ] {
        let ran = both_ways(f, expr, None);
        assert!(ran.filters.contains(&Attempt::Lowered), "{expr}");
    }
    assert_eq!(ask(f, "Best.W"), "[7, 9, 2, 6, 5, 1]");
}

/// A function that gives rows of another sheet picked by what the group's
/// first row holds is a join, taken by Polars, and gives the pairs the engine
/// gives, a group it finds nothing for having no rows and an empty key none.
#[test]
fn apply_of_another_sheets_rows_is_lowered_as_a_join() {
    let f = format!(
        "{APPLY_ORDERS}\n\
         fn Both(rows) = Targets[; Region == rows[Region; 0] and Goal > 0] |> select(Goal)\n\
         \n=sheet Both := Orders |> group_by(Region) |> apply(Both)\n"
    );
    for expr in ["Goals.Region", "Goals.Goal", "Biggest.Goal"] {
        let ran = both_ways(&f, expr, None);
        assert!(ran.filters.contains(&Attempt::Lowered), "{expr}");
    }
    assert_eq!(ask(&f, "Goals.Goal"), "[50, 60, 70]");
    // A condition that is not a lookup by the group is the engine's.
    both_ways(&f, "Both.Goal", None);
}

/// `apply` is refused where it does not go, and a function it cannot call is
/// said so.
#[test]
fn apply_says_where_it_goes_and_what_it_takes() {
    let errors = |stage: &str| lint_errors(&format!("{APPLY_ORDERS}\n{stage}\n")).join("\n");
    let elsewhere = errors("=sheet G := Orders |> apply(Worth)");
    assert!(elsewhere.contains("ends a sheet's formula"), "{elsewhere}");
    let unknown = errors("=sheet G := Orders |> group_by(Region) |> apply(Nothing)");
    assert!(unknown.contains("no `Nothing`"), "{unknown}");
    let arity = errors("fn Two(a, b) = a\n\n=sheet G := Orders |> group_by(Region) |> apply(Two)");
    assert!(arity.contains("takes one argument, not 2"), "{arity}");
    let many = errors("=sheet G := Orders |> group_by(Region) |> apply(Worth, Biggest)");
    assert!(many.contains("one function"), "{many}");
}

/// A column of a percentage and a bare number is a `Decimal` (`S::wider`), so
/// it lowers, and its numbers are the engine's.
#[test]
fn a_column_of_a_percentage_and_a_number_is_a_decimal() {
    let file = "\
=sheet T

| Base | Rate | Fee |
| ---- | ---- | --- |
| 100  | 20%  | *   |
| 200  | 0.5  | *   |

Fee := Base * Rate
\n=end sheet\n";
    assert_eq!(attempt(file, "Fee"), Some(Attempt::Lowered));
    assert_eq!(ask(file, "T.Fee"), "[20, 100]");
    // Each cell keeps the dress it was written in; only the plan reads them
    // as the plain numbers they hold.
    assert_eq!(ask(file, "T.Rate"), "[20%, 0.5]");
}

#[test]
fn a_column_reading_a_percentage_column_is_lowered() {
    // The win is not the aggregate: a column of the text declared `Percent`
    // or `Fraction` is now a column any lowered expression can read, and
    // before this one it was a wall.
    let file = "\
=sheet T

Rate : Percent

| Base | Rate | Fee |
| ---- | ---- | --- |
| 100  | 20%  | *   |
| 200  | 10%  | *   |

Fee := Base * Rate
\n=end sheet\n";
    assert_eq!(attempt(file, "Fee"), Some(Attempt::Lowered));
    assert_eq!(ask(file, "T.Fee"), "[20, 20]");
}

#[test]
fn a_percentage_in_a_formula_is_lowered() {
    // `Rate` is `20%`, a `Decimal` in a dress (D69, widen-polars-lowering
    // D-W3). The dress a column wears is put back on as a value is read out
    // of the dataframe, exactly as the row path puts it on, and the answer is
    // the engine's.
    assert_eq!(attempt(GATES, "Tax"), Some(Attempt::Lowered));
    assert_eq!(ask(GATES, "Sales.Tax"), "[8, 10, 14]");
}

#[test]
fn a_comparison_is_lowered() {
    assert_eq!(attempt(GATES, "Big"), Some(Attempt::Lowered));
    assert_eq!(ask(GATES, "Sales.Big"), "[true, true, true]");
}

#[test]
fn a_file_calculates_the_same_either_way() {
    let rows = calculated(GATES, Lowering::Never).1;
    let columns = calculated(GATES, Lowering::Always).1;
    assert_eq!(rows, columns);
}

/// Every `examples/*.omx`, in the order their names sort in.
fn corpus() -> Vec<std::path::PathBuf> {
    let dir = std::path::Path::new("../examples");
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .expect("the example corpus is beside the crates")
        .filter_map(|entry| {
            let path = entry.expect("a readable directory entry").path();
            (path.extension()? == "omx").then_some(path)
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no examples found");
    files
}

/// How a file in the corpus is viewed: beside itself, so a `table` finds
/// its source, and otherwise as the `print` command views it.
fn as_printed(lowering: Lowering) -> Options {
    Options {
        base: Some(std::path::PathBuf::from("../examples")),
        lowering,
        // `analysis.omx` draws a random sample.
        seed: Some(1),
        ..Options::default()
    }
}

#[test]
fn every_example_calculates_the_same_either_way() {
    for path in corpus() {
        let text = std::fs::read_to_string(&path).expect("a readable example");
        let name = path.file_name().expect("a file name").to_string_lossy();
        let never = view_with(&name, &text, as_printed(Lowering::Never));
        let always = view_with(&name, &text, as_printed(Lowering::Always));
        assert_eq!(never.output, always.output, "{name}");
        assert_eq!(never.errors, always.errors, "{name}");
    }
}

/// The committed `.expected` is the third party to that agreement. The
/// CLI's own golden test reads it under `Auto`, which for a sheet of ten
/// rows is the row path, so without this the lowered answer is only ever
/// compared with the other calculation and never with what is written
/// down.
#[test]
fn every_example_matches_its_expected_output_either_way() {
    for path in corpus() {
        let text = std::fs::read_to_string(&path).expect("a readable example");
        let name = path.file_name().expect("a file name").to_string_lossy();
        let expected = std::fs::read_to_string(path.with_extension("expected"))
            .expect("an example has its expected output beside it");
        for lowering in [Lowering::Never, Lowering::Auto, Lowering::Always] {
            let out = view_with(&name, &text, as_printed(lowering));
            assert!(
                out.errors.is_empty(),
                "{name} under {lowering:?}: {:?}",
                out.errors
            );
            assert_eq!(out.output, expected, "{name} under {lowering:?}");
        }
    }
}

// ---- a columnar core: aggregates ------------------------------------------

/// What one expression came to: what it answers, and what became of every
/// aggregate it took and every condition it picked rows with.
struct Ran {
    shown: String,
    aggregates: Vec<Attempt>,
    filters: Vec<Attempt>,
}

/// One expression asked of a file, with lowering as given. `dir` is where
/// the file's sources are read from, for a `table`.
fn asked(file: &str, expr: &str, lowering: Lowering, dir: Option<&str>) -> Ran {
    let (mut program, mut diags) = compile(file, 0);
    assert!(diags.is_empty(), "{diags:?}");
    let base = dir.map(std::path::PathBuf::from);
    let tables = match &base {
        Some(dir) => omasheet_engine::table::read(&mut program, dir, &mut diags),
        None => Default::default(),
    };
    assert!(diags.is_empty(), "{diags:?}");
    let options = Options {
        base,
        lowering,
        exact: true,
        ..Options::default()
    };
    // A sheet calculated from an expression has its rows counted first,
    // as a file opened anywhere else does.
    let tables = omasheet_engine::resolve_views(&mut program, &options, tables);
    let program = program;
    let engine = Engine::with_tables(&program, options, tables);
    engine.run();
    let (node, _) = compile_expr(&program, expr, 1).expect("the expression checks");
    let shown = match engine.eval_top(&node) {
        Some(v) => engine.show(&v, true),
        None => "<error>".to_string(),
    };
    Ran {
        shown,
        aggregates: engine.aggregates().into_iter().map(|a| a.2).collect(),
        filters: engine.filters().into_iter().map(|f| f.1).collect(),
    }
}

/// The same expression both ways: it must answer the same, and what comes
/// back is what became of it when lowering was forced.
fn both_ways(file: &str, expr: &str, dir: Option<&str>) -> Ran {
    let rows = asked(file, expr, Lowering::Never, dir);
    let columns = asked(file, expr, Lowering::Always, dir);
    assert_eq!(
        rows.shown, columns.shown,
        "`{expr}` differs between the two paths"
    );
    columns
}

/// The titanic table of `examples/analysis.omx`, whose 887 rows are in a
/// Parquet file.
const TABLE: &str = "\
=view Passengers := dataframe['titanic.parquet']

Survived : Int
Pclass   : Int
Name     : String
Sex      : String
Age      : Float
Fare     : Float
Siblings : Int from 'Siblings/Spouses Aboard'
Parents  : Int from 'Parents/Children Aboard'
\n=end view\n";

#[test]
fn an_aggregate_over_a_frame_column_is_taken_by_polars() {
    let dir = Some("../examples");
    for (expr, answer) in [
        ("Passengers.Survived.sum()", "342"),
        ("Passengers.Survived.count()", "887"),
        ("Passengers.Survived.len()", "887"),
        ("Passengers.Age.max()", "80"),
        ("Passengers.Age.min()", "0.42"),
    ] {
        let ran = both_ways(TABLE, expr, dir);
        assert_eq!(ran.shown, answer, "{expr}");
        assert_eq!(ran.aggregates, [Attempt::Lowered], "{expr}");
    }
}

#[test]
fn a_mean_of_decimals_is_exact() {
    // D72: a Polars `mean` over a decimal column is an `f64` where the
    // engine answers exactly, so the `mean` itself is never lowered — but
    // the `sum` and the `count` it is made of both are, and the division
    // between them is the engine's own. `both_ways` is what says the two
    // paths agree to the digit.
    let dir = Some("../examples");
    let survived = both_ways(TABLE, "Passengers.Survived.mean()", dir);
    assert_eq!(survived.aggregates, [Attempt::Lowered]);
    // Over a floating-point column it stays on the engine, the sum half of
    // it being the one addition order matters to.
    let fare = both_ways(TABLE, "Passengers.Fare.mean()", dir);
    assert_eq!(fare.aggregates, [Attempt::Refused]);
}

#[test]
fn a_mean_of_a_column_of_nothing_is_nothing() {
    // The row path divides by the values that are not empty, so a column
    // with none has no mean. Polars sums such a column to zero rather than
    // to null, so it is the count that has to say so.
    let file = "\
=sheet T

N : Decimal

| X | N |
| - | - |
| 1 |   |
| 2 |   |
\n=end sheet\n";
    let empty = both_ways(file, "T.N.mean()", None);
    assert_eq!(empty.shown, "");
    assert_eq!(empty.aggregates, [Attempt::Lowered]);
}

#[test]
fn the_dress_a_column_wears_survives_a_lowered_mean() {
    // A division takes a percentage off, here as on the row path, so the
    // mean of a `Percent` column has it put back on afterwards. A fraction
    // needs no such thing: anything done with one gives one.
    let dir = Some("../examples");
    let percent = TABLE.replace("Survived : Int", "Survived : Percent");
    let ran = both_ways(&percent, "Passengers.Survived.mean()", dir);
    assert_eq!(ran.aggregates, [Attempt::Lowered]);

    let fraction = TABLE.replace("Survived : Int", "Survived : Fraction");
    let ran = both_ways(&fraction, "Passengers.Survived.mean()", dir);
    assert_eq!(ran.aggregates, [Attempt::Lowered]);
}

#[test]
fn an_extreme_of_a_date_or_a_time_is_taken_by_polars() {
    // An extreme of a temporal column is the extreme of the whole number it
    // is held as, which is the order the engine compares two of them in, so
    // there is nothing in the way of lowering it.
    let file = "\
=sheet Stamps

Day   : Date
Clock : Clock
When  : Datetime

| Day        | Clock    | When                |
| ---------- | -------- | ------------------- |
| 2024-03-01 | 09:30:00 | 2024-03-01T09:30:00 |
| 2023-12-25 | 23:59:00 | 2023-12-25T23:59:00 |
| 2025-01-15 | 00:01:00 | 2025-01-15T00:01:00 |
\n=end sheet\n";
    for (expr, answer) in [
        ("Stamps.Day.max()", "2025-01-15"),
        ("Stamps.Day.min()", "2023-12-25"),
        ("Stamps.Clock.max()", "23:59"),
        ("Stamps.Clock.min()", "00:01"),
        ("Stamps.When.max()", "2025-01-15T00:01"),
        ("Stamps.When.min()", "2023-12-25T23:59"),
    ] {
        let ran = both_ways(file, expr, None);
        assert_eq!(ran.shown, answer, "{expr}");
        assert_eq!(ran.aggregates, [Attempt::Lowered], "{expr}");
    }
}

#[test]
fn a_sum_of_floats_stays_on_the_engine() {
    // Addition of floating-point numbers is not associative, so a sum
    // collected in parallel and a sum folded from the left are not the same
    // number. `max` and `min` do not care in which order they look.
    let dir = Some("../examples");
    assert_eq!(
        both_ways(TABLE, "Passengers.Fare.sum()", dir).aggregates,
        [Attempt::Refused]
    );
    assert_eq!(
        both_ways(TABLE, "Passengers.Fare.max()", dir).aggregates,
        [Attempt::Lowered]
    );
}

#[test]
fn the_dress_a_column_wears_survives_a_lowered_aggregate() {
    // D69: a Polars aggregate answers a bare number, and the wrapper is put
    // back on from the column's own type. `Survived` holds 0 and 1, and the
    // file's dtype is the same either way.
    let dir = Some("../examples");
    let percent = TABLE.replace("Survived : Int", "Survived : Percent");
    let ran = both_ways(&percent, "Passengers.Survived.sum()", dir);
    assert_eq!(ran.shown, "34200%");
    assert_eq!(ran.aggregates, [Attempt::Lowered]);

    let fraction = TABLE.replace("Survived : Int", "Survived : Fraction");
    let ran = both_ways(&fraction, "Passengers.Survived.sum()", dir);
    assert_eq!(ran.shown, "342");
    assert_eq!(ran.aggregates, [Attempt::Lowered]);
}

#[test]
fn the_least_of_a_column_of_nothing_but_nans_is_the_nan() {
    // D71a, the one case where Polars and omasheet disagree: its `min` over
    // a floating-point column holding no number is null, and omasheet
    // answers the `NaN`. So `min` is handed back and `max`, which is
    // Polars' `nan_max`, is not.
    let file = "\
=sheet T

N : Float

| X | N |
| - | - |
| 1 | * |
| 2 | * |
| 3 | * |

N := (0/0).Float()
\n=end sheet\n";
    let least = both_ways(file, "T.N.min()", None);
    assert_eq!(least.shown, "NaN");
    assert_eq!(least.aggregates, [Attempt::Refused]);
    let most = both_ways(file, "T.N.max()", None);
    assert_eq!(most.shown, "NaN");
    assert_eq!(most.aggregates, [Attempt::Lowered]);
}

#[test]
fn an_aggregate_over_a_selection_is_taken_by_polars() {
    // The rows a selection keeps are gathered from the column and the plan
    // is the whole column's (hold-less task 2.3): the same answer as the
    // engine's, from a plan and not from a vector of values.
    let dir = Some("../examples");
    let oldest = both_ways(TABLE, "Passengers[; Survived == 1].Age.max()", dir);
    assert_eq!(oldest.shown, "80");
    assert_eq!(oldest.aggregates, [Attempt::Lowered]);
    for expr in [
        "Passengers[; Pclass == 1].Survived.sum()",
        "Passengers[; Pclass == 3].Survived.sum()",
        "Passengers[; Pclass == 1].Survived.mean()",
        "Passengers[; Age > 60].Age.min()",
        "Passengers[; Age > 60].Fare.max()",
        "Passengers[; Sex == 'female'].Pclass.max()",
        "Passengers[; Pclass == 2].Age.count()",
        "Passengers[; Pclass == 9].Survived.sum()",
        "Passengers[; Pclass == 9].Age.max()",
    ] {
        // Whatever it comes to, the engine's own answer is the same.
        both_ways(TABLE, expr, dir);
    }
    let kept = both_ways(TABLE, "Passengers[; Pclass == 1].Survived.sum()", dir);
    assert_eq!(kept.aggregates, [Attempt::Lowered]);
    // The selection is real: 342 of the 887 rows survived. A count of the
    // rows kept asks for no column at all.
    let survivors = both_ways(TABLE, "Passengers[; Survived == 1].Age.len()", dir);
    assert_eq!(survivors.shown, "342");
    assert!(survivors.aggregates.is_empty());
}

// ---- a columnar core: selections ------------------------------------------

#[test]
fn a_condition_picks_rows_in_one_pass() {
    let dir = Some("../examples");
    for (expr, answer) in [
        ("Passengers[; Survived == 1].Age.len()", "342"),
        ("Passengers[; Pclass == 1].Name.len()", "216"),
        ("Passengers[; Age > 60].Age.len()", "26"),
        ("Passengers[; Sex == 'female'].Age.len()", "314"),
    ] {
        let ran = both_ways(TABLE, expr, dir);
        assert_eq!(ran.shown, answer, "{expr}");
        assert_eq!(ran.filters, [Attempt::Lowered], "{expr}");
    }
}

#[test]
fn a_sort_is_lowered_and_lands_the_rows_where_the_engine_does() {
    let dir = Some("../examples");
    // The dearest fare aboard, reached by a sort rather than by `max`.
    let ran = both_ways(TABLE, "(Passengers |> sort(Fare, desc)).Fare[0]", dir);
    assert_eq!(ran.shown, "512.3292");
    assert_eq!(ran.filters, [Attempt::Lowered]);
    // Three passengers tie at that fare and both paths keep the order they
    // came in, which is what `maintain_order` is for.
    let ties = both_ways(
        TABLE,
        "(Passengers |> sort(Fare, desc) |> head(3)).Name",
        dir,
    );
    assert_eq!(
        ties.shown,
        "['Miss. Anna Ward', 'Mr. Thomas Drake Martinez Cardeza', 'Mr. Gustave J Lesurer']"
    );
    assert_eq!(ties.filters, [Attempt::Lowered]);
    // More than one key, and the sheet's own order where they both tie.
    let two = both_ways(TABLE, "(Passengers |> sort(Pclass, Fare)).Name[0]", dir);
    assert_eq!(two.shown, "'Mr. William Harrison'");
    assert_eq!(two.filters, [Attempt::Lowered]);
}

/// D95 on both paths: Polars places a null first only while the order is
/// ascending, so the lowered sort asks for `nulls_last` where the engine's
/// reversed comparison puts an empty cell last.
#[test]
fn an_empty_cell_sorts_first_on_both_paths() {
    let up = both_ways(TIES, "(Sales |> sort(Revenue)).Month", None);
    assert_eq!(up.shown, "['Apr', 'Feb', 'Jan', 'Mar']");
    assert_eq!(up.filters, [Attempt::Lowered]);
    let down = both_ways(TIES, "(Sales |> sort(Revenue, desc)).Month", None);
    assert_eq!(down.shown, "['Jan', 'Mar', 'Feb', 'Apr']");
    assert_eq!(down.filters, [Attempt::Lowered]);
}

#[test]
fn the_rows_a_condition_keeps_stay_in_their_order() {
    // A selection answers positions, so what follows it — `head`, a column
    // read, another selection — sees the sheet's own order either way.
    let dir = Some("../examples");
    let ran = both_ways(
        TABLE,
        "Passengers |> filter(Survived == 1) |> head(3) |> select(Name) |> len()",
        dir,
    );
    assert_eq!(ran.shown, "3");
    assert_eq!(ran.filters, [Attempt::Lowered]);
    let first = both_ways(TABLE, "Passengers[Name; Survived == 1][0]", dir);
    assert_eq!(
        first.shown,
        "'Mrs. John Bradley (Florence Briggs Thayer) Cumings'"
    );
}

/// Every column of grouped sheet `sheet` both ways, as `both_ways` asks
/// of one expression, its cells joined a column a line; and what became
/// of the grouping and its aggregates when lowering was forced.
fn grouped_both_ways(file: &str, sheet: &str, cols: &[&str], dir: Option<&str>) -> Ran {
    let mut shown = Vec::new();
    let mut first = None;
    for c in cols {
        let ran = both_ways(file, &format!("{sheet}.{c}"), dir);
        shown.push(format!("{c}: {}", ran.shown));
        first.get_or_insert(ran);
    }
    let first = first.expect("a column");
    Ran {
        shown: shown.join("\n"),
        ..first
    }
}

#[test]
fn the_titanic_groups_alike_on_both_paths() {
    // The groups and every aggregate of them, the same to the digit, and
    // which of them Polars took: the grouping, and each aggregate but the
    // mean of a floating-point column, whose sum D72 keeps on the engine.
    let file = format!(
        "{TABLE}\n\n=sheet G := Passengers |> group_by(Pclass, Sex) |> agg(Survived.sum(), Survived.mean(), Age.max(), Age.min(), Name.len(), Age.count(), Fare.mean(), Age.median())\n"
    );
    let cols = [
        "Pclass",
        "Sex",
        "Survived_sum",
        "Survived_mean",
        "Age_max",
        "Age_min",
        "Name_len",
        "Age_count",
        "Fare_mean",
        "Age_median",
    ];
    let ran = grouped_both_ways(&file, "G", &cols, Some("../examples"));
    assert!(
        ran.shown.contains("Survived_sum: [91, 45, 70, 17, 72, 47]"),
        "{}",
        ran.shown
    );
    assert_eq!(ran.filters, [Attempt::Lowered]);
    assert_eq!(
        ran.aggregates,
        [
            Attempt::Lowered,
            Attempt::Lowered,
            Attempt::Lowered,
            Attempt::Lowered,
            Attempt::Lowered,
            Attempt::Lowered,
        ]
    );
    // A computed key, the stages over the grouped sheet by name, and an
    // aggregate of an aggregate.
    let table = TABLE.replace(
        "=end view\n",
        "\nFamily := Siblings + Parents\n\n=end view\n",
    );
    let file = format!(
        "{table}\n\n=sheet F := Passengers |> group_by(Family) |> agg(Survived.sum())\n\n=sheet Top := F |> sort(Survived_sum, desc) |> head(3)\n"
    );
    let ran = grouped_both_ways(
        &file,
        "Top",
        &["Family", "Survived_sum"],
        Some("../examples"),
    );
    assert!(ran.shown.starts_with("Family: [0, 1, 2]"), "{}", ran.shown);
    both_ways(&file, "F.Survived_sum.sum()", Some("../examples"));
}

/// Keys of every kind that a group could be made or broken by: an empty
/// one, a `NaN`, a zero of either sign, decimals and dates.
const KEYS: &str = "\
=sheet K

Day  : Date
Real : Float

| Name | Text | Whole | Real | Exact | Day        | N |
| ---- | ---- | ----- | ---- | ----- | ---------- | - |
| a    | x    | 2     | 1.5e0 | 0.10 | 2025-01-02 | 1 |
| b    |      | 1     | NaN  | 0.1   | 2025-01-01 | 2 |
| c    | y    |       | 0e0  | 2.25  |            | 3 |
| d    | x    | 2     | -0e0 |       | 2025-01-02 | 4 |
| e    |      | 1     | NaN  | 2.250 | 2025-01-01 | 5 |
| f    | y    |       |      | 0.1   |            | 6 |
\n=end sheet\n";

#[test]
fn every_kind_of_key_groups_alike_on_both_paths() {
    for key in [
        "Text",
        "Whole",
        "Real",
        "Exact",
        "Day",
        "Text, Whole",
        "Day, Real",
    ] {
        let file = format!(
            "{KEYS}\n\n=sheet G := K |> group_by({key}) |> agg(N.sum(), N.len(), N.min(), N.max(), N.mean())\n"
        );
        let mut cols: Vec<&str> = key.split(", ").collect();
        cols.extend(["N_sum", "N_len", "N_min", "N_max", "N_mean"]);
        let ran = grouped_both_ways(&file, "G", &cols, None);
        assert_eq!(ran.filters, [Attempt::Lowered], "{key}");
        assert!(
            ran.aggregates.iter().all(|a| *a == Attempt::Lowered),
            "{key}: {:?}",
            ran.aggregates
        );
    }
}

#[test]
fn a_join_pairs_alike_on_both_paths() {
    for kind in ["", ", left"] {
        let file = format!("{TARGETS}\n\n=sheet Both := Sales |> join(Targets, Month{kind})\n");
        let cols = ["Month", "Revenue", "Revenue_right", "Owner"];
        let ran = grouped_both_ways(&file, "Both", &cols, None);
        assert_eq!(ran.filters, [Attempt::Lowered], "{kind}");
    }
    // Keys of every kind, each joined to itself, which is where a `NaN`, a
    // zero of either sign and decimals of different scales meet their
    // like; and two keys at once.
    for key in ["Text", "Whole", "Real", "Exact", "Day", "Text, Whole"] {
        let file = format!(
            "{KEYS}\n\n=sheet J := K |> select({key}, N) |> join(K |> select({key}, Name), {key}, left)\n"
        );
        let mut cols: Vec<&str> = key.split(", ").collect();
        cols.extend(["N", "Name"]);
        let ran = grouped_both_ways(&file, "J", &cols, None);
        assert_eq!(ran.filters, [Attempt::Lowered], "{key}");
    }
    // The titanic, each passenger with the name of their class.
    let file = format!(
        "{TABLE}\n\n=sheet Classes\n\n| Pclass | Class  |\n| ------ | ------ |\n| 1      | First  |\n| 2      | Second |\n| 3      | Third  |\n\n=end sheet\n\n=sheet Named := Passengers |> select(Name, Pclass) |> join(Classes, Pclass)\n"
    );
    let ran = grouped_both_ways(&file, "Named", &["Name", "Class"], Some("../examples"));
    assert_eq!(ran.filters, [Attempt::Lowered]);
}

/// A sheet of every pairing of `true`, `false` and an empty cell.
const LOGIC: &str = "\
=sheet T

A : Boolean
B : Boolean

| A     | B     |
| ----- | ----- |
| false |       |
|       | false |
| true  |       |
|       | true  |
|       |       |
\n=end sheet\n";

#[test]
fn an_empty_cell_in_a_condition_is_an_unknown() {
    // Kleene's rule, which is Polars' and SQL's: an unknown that cannot
    // change the answer does not decide it, so `false and` is false and
    // `true or` is true whichever side the empty cell falls on. It used to
    // be the left side only, by the short-circuit in `eval`, which made
    // `and` read differently each way round.
    assert_eq!(ask(LOGIC, "T[A; 0] and T[B; 0]"), "false");
    assert_eq!(ask(LOGIC, "T[A; 1] and T[B; 1]"), "false");
    assert_eq!(ask(LOGIC, "T[A; 2] or T[B; 2]"), "true");
    assert_eq!(ask(LOGIC, "T[A; 3] or T[B; 3]"), "true");
    // An unknown that could still change it stays unknown, and `not` of one
    // was always this.
    assert_eq!(ask(LOGIC, "T[A; 2] and T[B; 2]"), "empty");
    assert_eq!(ask(LOGIC, "T[A; 0] or T[B; 0]"), "empty");
    assert_eq!(ask(LOGIC, "T[A; 4] and T[B; 4]"), "empty");
    assert_eq!(ask(LOGIC, "not T[A; 4]"), "empty");
}

#[test]
fn the_two_paths_agree_on_an_unknown() {
    // The whole reason for the change: a column of `and` is now one Polars
    // expression, and it answers what the row loop answers.
    let file = LOGIC
        .replace(
            "=end sheet\n",
            "\nBoth := A and B\nEither := A or B\n\n=end sheet\n",
        )
        .replace("| A     | B     |", "| A     | B     | Both | Either |")
        .replace("| ----- | ----- |", "| ----- | ----- | ---- | ------ |")
        .replace("| false |       |", "| false |       | *    | *      |")
        .replace("|       | false |", "|       | false | *    | *      |")
        .replace("| true  |       |", "| true  |       | *    | *      |")
        .replace("|       | true  |", "|       | true  | *    | *      |")
        .replace("|       |       |", "|       |       | *    | *      |");
    assert_eq!(attempt(&file, "Both"), Some(Attempt::Lowered));
    assert_eq!(attempt(&file, "Either"), Some(Attempt::Lowered));
    // `both_ways` is the check: it asks each column both ways and fails if
    // the two do not show the same thing.
    for expr in ["T.Both", "T.Either"] {
        both_ways(&file, expr, None);
    }
}

/// Dates chosen for the parts that are easy to get wrong: an ISO week that
/// belongs to the year before, one that belongs to the year after, a leap
/// day, and a date before the epoch, whose day number is negative.
const PARTS: &str = "\
=sheet Stamps

Day   : Date
Clock : Clock
When  : Datetime

| Day        | Clock    | When                |
| ---------- | -------- | ------------------- |
| 2021-01-01 | 00:00:00 | 2021-01-01T00:00:00 |
| 2020-02-29 | 23:59:59 | 2020-02-29T23:59:59 |
| 2024-12-31 | 12:34:56 | 2024-12-31T12:34:56 |
| 1969-07-20 | 20:17:40 | 1969-07-20T20:17:40 |
| 2025-03-09 | 06:30:00 | 2025-03-09T06:30:00 |
\n=end sheet\n";

#[test]
fn a_part_of_a_date_or_a_time_is_lowered() {
    // Polars counts the days of the week from Monday as `date::weekday`
    // does, and its week is the ISO week the engine works out from each
    // Thursday. The dates above are what says so.
    let parts = [
        ("Y", "year", "Day"),
        ("M", "month", "Day"),
        ("D", "day", "Day"),
        ("W", "weekday", "Day"),
        ("Q", "quarter", "Day"),
        ("Wk", "week", "Day"),
        ("O", "ordinal_day", "Day"),
        ("H", "hour", "Clock"),
        ("Mi", "minute", "Clock"),
        ("S", "second", "Clock"),
        ("ZY", "year", "When"),
        ("ZW", "week", "When"),
        ("ZH", "hour", "When"),
        ("ZS", "second", "When"),
        ("ZD", "date", "When"),
        ("ZT", "time", "When"),
    ];
    let mut file = PARTS.replace("=end sheet\n", "").replace(
        "| Day        | Clock    | When                |",
        &format!(
            "| Day        | Clock    | When                |{}",
            parts
                .iter()
                .map(|(n, ..)| format!(" {n} |"))
                .collect::<String>()
        ),
    );
    file = file.replace(
        "| ---------- | -------- | ------------------- |",
        &format!(
            "| ---------- | -------- | ------------------- |{}",
            parts.iter().map(|_| " - |").collect::<String>()
        ),
    );
    let cells: String = parts.iter().map(|_| " * |").collect();
    for row in [
        "| 2021-01-01 | 00:00:00 | 2021-01-01T00:00:00 |",
        "| 2020-02-29 | 23:59:59 | 2020-02-29T23:59:59 |",
        "| 2024-12-31 | 12:34:56 | 2024-12-31T12:34:56 |",
        "| 1969-07-20 | 20:17:40 | 1969-07-20T20:17:40 |",
        "| 2025-03-09 | 06:30:00 | 2025-03-09T06:30:00 |",
    ] {
        file = file.replace(row, &format!("{row}{cells}"));
    }
    for (name, call, column) in parts {
        file.push_str(&format!("{name} := {column}.{call}()\n"));
    }
    file.push_str("=end sheet\n");
    for (name, call, column) in parts {
        assert_eq!(
            attempt(&file, name),
            Some(Attempt::Lowered),
            "{column}.{call}()"
        );
    }
    // And each one answers what the row loop answers.
    for (name, ..) in parts {
        both_ways(&file, &format!("Stamps.{name}"), None);
    }
    // A `Date` has no hour and a `Clock` no month. The checker refuses the
    // pairing before lowering is asked — "`hour` needs a Time or a
    // Datetime, but this is Date" — so `lower::part` gates on the dtype
    // only because it has to be total on its own, not because anything
    // reaches it.
    // The ISO weeks the dates were picked for: 2021-01-01 is week 53 of the
    // year before and 2024-12-31 is week 1 of the year after.
    assert_eq!(ask(&file, "Stamps.Wk"), "[53, 9, 1, 29, 10]");
    assert_eq!(ask(&file, "Stamps.W"), "[5, 6, 2, 7, 7]");
    // The day and the time of a date-time, which before the epoch is a
    // division that has to floor rather than truncate.
    assert_eq!(
        ask(&file, "Stamps.ZD"),
        "[2021-01-01, 2020-02-29, 2024-12-31, 1969-07-20, 2025-03-09]"
    );
    assert_eq!(
        ask(&file, "Stamps.ZT"),
        "[00:00, 23:59:59, 12:34:56, 20:17:40, 06:30]"
    );
}

#[test]
fn asking_whether_a_cell_is_empty_is_lowered() {
    // The one call that asks about the absence rather than the value, so
    // every dtype answers it and the answer is never itself empty.
    let dir = Some("../examples");
    let ran = both_ways(TABLE, "Passengers[; is_null(Age)].Age.len()", dir);
    assert_eq!(ran.shown, "0");
    assert_eq!(ran.filters, [Attempt::Lowered]);
    let some = both_ways(TABLE, "Passengers[; is_not_null(Age)].Age.len()", dir);
    assert_eq!(some.shown, "887");
    assert_eq!(some.filters, [Attempt::Lowered]);
}

#[test]
fn asking_whether_a_cell_is_a_nan_is_lowered_over_floats_alone() {
    // A `NaN` is a thing only a floating-point column holds. Over any other
    // the engine answers `false` for every value it has and Polars has no
    // answer at all, so it is left alone.
    let file = "\
=sheet T

F : Float
N : Int

| F     | N | Bad | Fine |
| ----- | - | --- | ---- |
| 1.5e0 | 1 | *   | *    |
| 0e0   | 2 | *   | *    |
|       | 3 | *   | *    |

Bad  := is_nan(N)
Fine := is_nan(F)
\n=end sheet\n";
    assert_eq!(attempt(file, "Fine"), Some(Attempt::Lowered));
    assert_eq!(attempt(file, "Bad"), Some(Attempt::Refused));
    both_ways(file, "T.Fine", None);
    both_ways(file, "T.Bad", None);
}

#[test]
fn two_conditions_written_together_are_lowered() {
    // `and` and `or` are Kleene's on both paths now, so the commonest
    // condition of all is one Polars pass rather than a row walk.
    let dir = Some("../examples");
    for (expr, answer) in [
        (
            "Passengers[; Survived == 1 and Pclass == 1].Age.len()",
            "136",
        ),
        ("Passengers[; Pclass == 1 or Pclass == 2].Age.len()", "400"),
        (
            "Passengers[; Survived == 1 and Pclass == 1 and Sex == 'female'].Age.len()",
            "91",
        ),
    ] {
        let ran = both_ways(TABLE, expr, dir);
        assert_eq!(ran.shown, answer, "{expr}");
        assert_eq!(ran.filters, [Attempt::Lowered], "{expr}");
    }
}

#[test]
fn a_condition_over_a_selection_already_made_stays_on_the_engine() {
    // The first condition is over the whole sheet and is lowered. The
    // second is over the rows the first kept, which would have to be
    // gathered into a frame of their own first, so it is never offered to
    // the gate at all — one `Lowered` and nothing beside it.
    let dir = Some("../examples");
    let ran = both_ways(
        TABLE,
        "Passengers[; Survived == 1][; Age > 60].Age.len()",
        dir,
    );
    assert_eq!(ran.shown, "5");
    assert_eq!(ran.filters, [Attempt::Lowered]);
}

#[test]
fn a_copy_made_for_a_plan_is_never_read_back_as_the_column() {
    // Text written bare in a cell is Markdown where a file is shown as a
    // document, and no Polars string carries that. So a copy of a column,
    // made only so that something else could be lowered over it, must not
    // become what the column's own cells are read from.
    let file = "\
=sheet T

| N | Note       | Same |
| - | ---------- | ---- |
| 1 | **bold**   | *    |
| 2 | plain text | *    |

Same := Note == 'x'
\n=end sheet\n";
    for lowering in [Lowering::Never, Lowering::Always] {
        let (program, diags) = compile(file, 0);
        assert!(diags.is_empty(), "{diags:?}");
        let engine = Engine::with_options(
            &program,
            Options {
                lowering,
                ..Options::default()
            },
        );
        engine.run();
        // `Same` is lowered over `Note`, so `Note` is copied into a frame.
        if lowering == Lowering::Always {
            assert_eq!(engine.attempts(), [(0, 2, Attempt::Lowered)]);
        }
        let markdown: Vec<bool> = (0..2)
            .map(|r| engine.cell_shown(0, 1, r).is_markdown())
            .collect();
        assert_eq!(markdown, [true, true], "{lowering:?}");
    }
}

/// `len` of a column of a selection is the rows the selection keeps, and the
/// same count whether or not the column's values are read to be counted.
#[test]
fn len_of_a_selected_column_is_the_rows_kept() {
    let dir = Some("../examples");
    for (expr, answer) in [
        ("Passengers[; Pclass == 1].Name.len()", "216"),
        ("Passengers[; Pclass == 3].Age.len()", "487"),
        ("Passengers[; Pclass == 9].Name.len()", "0"),
        ("Passengers[; Age > 60].Fare.len()", "26"),
        ("Passengers.Name.len()", "887"),
    ] {
        let ran = both_ways(TABLE, expr, dir);
        assert_eq!(ran.shown, answer, "{expr}");
    }
    // Against the count that does read the values, which has no empty cells
    // to differ by in these columns.
    for (counted, read) in [
        (
            "Passengers[; Age > 60].Fare.len()",
            "Passengers[; Age > 60].Fare.count()",
        ),
        (
            "Passengers[; Pclass == 3].Age.len()",
            "Passengers[; Pclass == 3].Name.count()",
        ),
    ] {
        assert_eq!(
            both_ways(TABLE, counted, dir).shown,
            both_ways(TABLE, read, dir).shown,
            "{counted}"
        );
    }
}

#[test]
fn unselected_columns_are_not_read() {
    // A `table`'s columns are a plan each, and nothing of the file is read
    // until a cell or a calculation asks for one.
    let dir = std::path::Path::new("../examples");
    let open = |expr: Option<&str>| {
        let (mut program, mut diags) = compile(TABLE, 0);
        let tables = omasheet_engine::table::read(&mut program, dir, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        let program = program;
        let engine = Engine::with_tables(
            &program,
            Options {
                base: Some(dir.to_path_buf()),
                lowering: Lowering::Always,
                ..Options::default()
            },
            tables,
        );
        engine.run();
        if let Some(expr) = expr {
            let (node, _) = compile_expr(&program, expr, 1).expect("the expression checks");
            engine.eval_top(&node).expect("a value");
        }
        engine.reads()
    };
    // Opened and calculated, with nothing asked of it: the schema and the
    // row count come from the footer, so no column is read at all.
    assert_eq!(open(None), [], "opened and calculated, nothing asked");
    // One column summed: that column, and none of the other seven.
    assert_eq!(open(Some("Passengers.Fare.sum()")), [(0, 5)]);
    // A condition over one column and a count of another: only the one the
    // condition reads. The rows kept are counted, and `Name`'s values, which
    // `len` would only count, are not read (hold-less task 2.2).
    assert_eq!(open(Some("Passengers[; Pclass == 1].Name.len()")), [(0, 1)]);
}

#[test]
fn an_aggregate_walks_a_whole_column_as_it_would_its_values() {
    // A whole column the dataframe holds is walked where it is (D79); the
    // same rows taken by a selection are a vector of values. Every
    // aggregate over every type of column answers the same both ways, and
    // fails the same way where it fails, under each lowering.
    let dir = std::path::Path::new("../examples");
    let (mut program, mut diags) = compile(TABLE, 0);
    let tables = omasheet_engine::table::read(&mut program, dir, &mut diags);
    assert!(diags.is_empty(), "{diags:?}");
    let program = program;
    let mut answered = 0;
    for lowering in [Lowering::Never, Lowering::Auto, Lowering::Always] {
        let answer = |expr: &str| {
            // A fresh engine each time, so that one answer's reads and
            // memoised cells cannot stand in for another's.
            let tables =
                omasheet_engine::table::read(&mut compile(TABLE, 0).0, dir, &mut Vec::new());
            let engine = Engine::with_tables(
                &program,
                Options {
                    base: Some(dir.to_path_buf()),
                    lowering,
                    ..Options::default()
                },
                tables,
            );
            engine.run();
            // Refused by the checker: the same refusal either way.
            let node = match compile_expr(&program, expr, 1) {
                Ok((node, _)) => node,
                Err(diags) => {
                    return (None, diags.into_iter().map(|d| d.message).collect());
                }
            };
            let value = engine.eval_top(&node);
            let diags: Vec<String> = engine.take_diags().into_iter().map(|d| d.message).collect();
            (value.map(|v| engine.render_value(&v)), diags)
        };
        for col in [
            "Survived", "Pclass", "Name", "Sex", "Age", "Fare", "Siblings",
        ] {
            for func in [
                "sum", "mean", "min", "max", "count", "len", "median", "product", "first", "last",
            ] {
                let whole = answer(&format!("Passengers.{col}.{func}()"));
                let values = answer(&format!("Passengers[; Pclass > 0].{col}.{func}()"));
                assert_eq!(whole, values, "{col}.{func}() under {lowering:?}");
                answered += usize::from(whole.0.is_some());
            }
            // Two arguments: the column and a vector beside it.
            let whole = answer(&format!("max(Passengers.{col}, Passengers.{col})"));
            let values = answer(&format!(
                "max(Passengers[; Pclass > 0].{col}, Passengers[; Pclass > 0].{col})"
            ));
            assert_eq!(whole, values, "max of two {col} under {lowering:?}");
        }
    }
    drop(tables);
    // Most of them are answers rather than refusals: a `sum` of names is
    // refused both ways, a `mean` of ages is not.
    assert!(answered > 150, "{answered} of 210 answered");
}

// ---- the snapshot (D75) ---------------------------------------------------

/// Values as their `Debug`, which is the strictest comparison there is of
/// them: `Value` has no `PartialEq`, and what is shown would hide the very
/// differences worth catching — the Markdown flag on a string, a `Zoned`
/// where a `Datetime` was expected, an `Integer` where a `Decimal` was.
fn debugged(values: &[omasheet_engine::Value]) -> Vec<String> {
    values.iter().map(|v| format!("{v:?}")).collect()
}

/// Every column of every example, walked column-wise and read cell by cell,
/// has to come to the same values: the snapshot is the one place a wrong
/// value would be seen and the engine would not know it (D75, task 7.1).
#[test]
fn a_column_walked_at_once_holds_what_its_cells_hold() {
    let dir = std::path::Path::new("../examples");
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .expect("the example corpus is beside the crates")
        .filter_map(|entry| {
            let path = entry.expect("a readable directory entry").path();
            (path.extension()? == "omx").then_some(path)
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no examples found");
    let mut taken = 0;
    for path in &files {
        let text = std::fs::read_to_string(path).expect("a readable example");
        let name = path.file_name().expect("a file name").to_string_lossy();
        for lowering in [Lowering::Never, Lowering::Always] {
            let (mut program, mut diags) = compile(&text, 0);
            if !diags.is_empty() {
                continue;
            }
            let tables = omasheet_engine::table::read(&mut program, dir, &mut diags);
            let program = program;
            let engine = Engine::with_tables(
                &program,
                Options {
                    base: Some(dir.to_path_buf()),
                    lowering,
                    ..Options::default()
                },
                tables,
            );
            engine.run();
            for (t, sheet) in program.sheets.iter().enumerate() {
                for c in 0..sheet.cols.len() {
                    // The column first, so that the walk is reading the
                    // dataframe rather than slots the cells have filled.
                    let Some(walked) = engine.column_shown(t, c) else {
                        continue;
                    };
                    taken += 1;
                    let asked: Vec<_> = (0..sheet.nrows)
                        .map(|r| engine.cell_shown(t, c, r))
                        .collect();
                    assert_eq!(
                        walked.len(),
                        sheet.nrows,
                        "{name}: {}.{} is not {} rows",
                        sheet.name,
                        sheet.cols[c].name,
                        sheet.nrows
                    );
                    assert_eq!(
                        debugged(&walked),
                        debugged(&asked),
                        "{name} {lowering:?}: {}.{}",
                        sheet.name,
                        sheet.cols[c].name
                    );
                }
            }
        }
    }
    // Lest the whole thing pass by checking nothing. Sixteen of the
    // corpus's columns come from a file, eight in `analysis.omx` and eight
    // in `ccp.omx`, and those are taken at once whichever way the rest is
    // calculated, which is 32 of the 64. The other thirty-two are the
    // columns lowering forced calculates in one step, and 8.3 is where that
    // number is read. The ledger of `budget.omx` adds five: the window functions of whole
    // numbers, which Polars runs down the column, and a percentage in a
    // formula adds two (widen-polars-lowering D-W3), and an uncertain
    // operation five more (D-W5) and a quantity operation three (D-W4),
    // and `units.omx`'s four columns of durations shown four ways. The money
    // of the budget, the ledger, the orders and the rest is `Currency`, a
    // quantity, which is worked out a cell at a time: two fewer, and one more
    // for the filled rate of the ledger, and one more for the column of
    // `blocks.omx` that reads a whole column, and one more for the net of
    // `styles.omx`, a whole number times a decimal, and one more for the
    // running total of `plots.omx`, and one fewer for the quotient of the gates,
    // which is the engine's now that Polars rounds a quotient.
    // Two more since declared columns are strict: formulas of the examples
    // that convert with `.Percent`. Fifteen fewer since money is exact: a
    // column of `Currency` is a `Dec` of the engine's, which Polars would
    // add up in floating point, so no formula that reads one is lowered.
    // Four fewer, 74 to 70, with no change of ours to account for: the count
    // was already 70 at the commit before the angle and GPS work. One more
    // for the `general` column of durations in `units.omx`. Two fewer with
    // the `Duration` and the `Time` apart: the three durations of `units.omx`
    // are made from a `Time` by `.Duration()`, which the engine works out.
    // One more for the `Period` and weeks of the totals in `datetimes.omx`.
    // Four more for the Natural Earth view and `World` sheet of `gps.omx`.
    // One more for the net of `notes.omx`.
    assert_eq!(taken, 75, "the columns taken at once");
}

/// The other order: the cells first, then the column. A value already read
/// is the value the walk gives back, so a `table`'s column read one cell at
/// a time cannot then be shown as something else.
#[test]
fn a_column_walked_after_its_cells_gives_back_what_they_gave() {
    let (mut program, mut diags) = compile(TABLE, 0);
    assert!(diags.is_empty(), "{diags:?}");
    let dir = std::path::Path::new("../examples");
    let tables = omasheet_engine::table::read(&mut program, dir, &mut diags);
    assert!(diags.is_empty(), "{diags:?}");
    let program = program;
    let engine = Engine::with_tables(&program, Options::default(), tables);
    engine.run();
    let sheet = &program.sheets[0];
    for c in 0..sheet.cols.len() {
        let asked: Vec<_> = (0..sheet.nrows)
            .map(|r| engine.cell_shown(0, c, r))
            .collect();
        let walked = engine.column_shown(0, c).expect("a column of the file");
        assert_eq!(
            debugged(&walked),
            debugged(&asked),
            "{}",
            sheet.cols[c].name
        );
    }
}

/// The tests Polars has that give a boolean, and the text functions they
/// are written with (filter-by-expression D174): each the same on both
/// paths, and each lowered but the four that ask about a value among its
/// column's, which read the whole column.
#[test]
fn the_polars_tests_answer_alike_on_both_paths() {
    let file = "\
=sheet T

F : Float

| Name  | N | F    | Day        | Starts | Ends | Has | Re | AnyOf | Len | Low | Up | Fin | Infin | Leap | Uniq | Dup | First | Last | Range | Member |
| ----- | - | ---- | ---------- | ------ | ---- | --- | -- | --- | --- | --- | -- | --- | ----- | ---- | ---- | --- | ----- | ---- | ----- | ------ |
| Alice | 1 | 1.5e0 | 2024-02-29 | *      | *    | *   | *  | *   | *   | *   | *  | *   | *   | *    | *    | *   | *     | *    | *     | *  |
| bob   | 2 | Inf  | 2023-03-01 | *      | *    | *   | *  | *   | *   | *   | *  | *   | *   | *    | *    | *   | *     | *    | *     | *  |
| Cara  | 2 | NaN  | 1900-01-01 | *      | *    | *   | *  | *   | *   | *   | *  | *   | *   | *    | *    | *   | *     | *    | *     | *  |
|       | 3 |      |            | *      | *    | *   | *  | *   | *   | *   | *  | *   | *   | *    | *    | *   | *     | *    | *     | *  |
| a.b   | 2 | -Inf | 2000-06-01 | *      | *    | *   | *  | *   | *   | *   | *  | *   | *   | *    | *    | *   | *     | *    | *     | *  |

Starts := Name.starts_with('A')
Ends   := Name.ends_with('a')
Has    := Name.contains('.')
Re     := Name.matches('^[A-C]')
AnyOf  := Name.contains_any(['li', 'ob'])
Len    := Name.len_chars()
Low    := Name.to_lowercase()
Up     := Name.to_uppercase()
Fin    := F.is_finite()
Infin  := F.is_infinite()
Leap   := Day.is_leap_year()
Uniq   := N.is_unique()
Dup    := N.is_duplicated()
First  := N.is_first_distinct()
Last   := N.is_last_distinct()
Range  := Name.starts_with('A'..'C')
Member := N.is_in([1, 3])
\n=end sheet\n";
    for name in [
        "Starts", "Ends", "Has", "Re", "AnyOf", "Len", "Low", "Up", "Fin", "Infin", "Leap",
        "Range", "Member",
    ] {
        assert_eq!(attempt(file, name), Some(Attempt::Lowered), "{name}");
    }
    let expect = [
        ("Starts", "[true, false, false, empty, false]"),
        ("Ends", "[false, false, true, empty, false]"),
        ("Has", "[false, false, false, empty, true]"),
        ("Re", "[true, false, true, empty, false]"),
        ("AnyOf", "[true, true, false, empty, false]"),
        ("Len", "[5, 3, 4, empty, 3]"),
        ("Low", "['alice', 'bob', 'cara', empty, 'a.b']"),
        ("Up", "['ALICE', 'BOB', 'CARA', empty, 'A.B']"),
        ("Fin", "[true, false, false, empty, false]"),
        ("Infin", "[false, true, false, empty, true]"),
        ("Leap", "[true, false, false, empty, true]"),
        ("Uniq", "[true, false, false, true, false]"),
        ("Dup", "[false, true, true, false, true]"),
        ("First", "[true, true, false, true, false]"),
        ("Last", "[true, false, false, true, true]"),
        // `'a.b'` is lower case, after every capital.
        ("Range", "[true, false, true, empty, false]"),
        ("Member", "[true, false, false, true, false]"),
    ];
    for (name, answer) in expect {
        let ran = both_ways(file, &format!("T.{name}"), None);
        assert_eq!(ran.shown, answer, "{name}");
    }
}

#[test]
fn a_condition_written_with_a_polars_test_is_lowered() {
    let dir = Some("../examples");
    for (expr, answer) in [
        ("Passengers[; Pclass in [1, 2]].Age.len()", "400"),
        ("Passengers[; Pclass.is_in([1, 2])].Age.len()", "400"),
        ("Passengers[; Pclass in 1..2].Age.len()", "400"),
        ("Passengers[; Pclass in 2^..3].Age.len()", "487"),
        ("Passengers[; 1 <= Pclass < 3].Age.len()", "400"),
        ("Passengers[; Name.starts_with('Mr. ')].Age.len()", "513"),
        (
            "Passengers[; Name.contains('Mrs.') and Sex == 'female'].Age.len()",
            "125",
        ),
        ("Passengers[; Name.matches('^Miss')].Age.len()", "182"),
        ("Passengers[; Name.starts_with('A'..'C')].Age.len()", "3"),
    ] {
        let ran = both_ways(TABLE, expr, dir);
        assert_eq!(ran.shown, answer, "{expr}");
        assert_eq!(ran.filters, [Attempt::Lowered], "{expr}");
    }
}

#[test]
fn the_polars_tests_say_what_is_wrong_before_any_row_is_read() {
    let said = |expr: &str| calc_err(None, expr);
    assert!(said("'ab'.matches('(')").contains("this is not a regex"));
    assert!(said("'ab'.starts_with('Aa'..'C')").contains("single letters"));
    assert!(said("1.is_unique()").contains("takes a column"));
    assert!(said("12.starts_with('1')").contains("`starts_with` needs text"));
    assert!(said("'a'.contains(1)").contains("looks for text"));
    assert!(said("'a'.contains_any('a')").contains("a vector of texts"));
    assert!(said("'a'.is_leap_year()").contains("a Date or a Datetime"));
    // A value alone is answered as one.
    assert_eq!(calc("[1, 2, 2].is_unique()"), "[true, false, false]");
    assert_eq!(calc("[1, 2, 2].is_first_distinct()"), "[true, true, false]");
    assert_eq!(calc("'Bob'.starts_with('A'..'C')"), "true");
    assert_eq!(calc("'Dan'.starts_with('A'..'C')"), "false");
    assert_eq!(calc("'a.b'.contains('.')"), "true");
    assert_eq!(calc("'ab'.contains('.')"), "false");
    assert_eq!(calc("'ab'.matches('^a.$')"), "true");
    assert_eq!(calc("0 < 5 <= 10"), "true");
    assert_eq!(calc("0 < 5 <= 4"), "false");
}

#[test]
fn a_column_declares_its_zone() {
    let file = "=sheet Log\n\nLogged : Datetime(\"Europe/London\")\n\n\
                Logged | N\n2025-03-01T09:30 | 1\n2025-07-01T09:30 | 2\n\n=end sheet\n";
    // Shown with the offset of the zone's own daylight saving.
    assert_eq!(ask(file, "Log[Logged; 0]"), "2025-03-01T09:30+00:00");
    assert_eq!(ask(file, "Log[Logged; 1]"), "2025-07-01T09:30+01:00");
    // Subtracted on the instant: an hour short of 122 days, for the clocks
    // going forward between the two.
    assert_eq!(
        ask(file, "Log.Logged.max() - Log.Logged.min()"),
        "P121DT23H"
    );
    // Only a Datetime declares one, and the zone has to exist.
    let bad = file.replace("Datetime(", "Date(");
    assert!(lint_errors(&bad)[0].contains("does not take a zone"));
    let bad = file.replace("Europe/London", "Mars/Base");
    assert!(lint_errors(&bad)[0].contains("there is no time zone"));
}

#[test]
fn a_constant_names_a_list_of_columns() {
    let file = "const Keys = [Region, Month]\nconst Shown = [Region, Revenue]\n\n\
        =sheet Sales\n\n| Region | Month | Revenue |\n| - | - | - |\n\
        | N | Jan | 10 |\n| N | Jan | 5 |\n| S | Jan | 3 |\n\n=end sheet\n\n\
        =sheet ByKeys := Sales |> group_by(Keys) |> agg(Total := Revenue.sum())\n\n\
        =sheet Picked := Sales |> select(Shown)\n\n\
        =sheet Sorted := Sales |> sort(Keys, desc)\n";
    let out = shown(file);
    // The list is shown as it was written, and group_by, select and sort take it.
    assert!(out.contains("const Keys = [Region, Month]"), "{out}");
    assert!(out.contains("N      | Jan   |    15"), "{out}");
    assert!(out.contains("Region | Revenue"), "{out}");
    // The sheet the list is used on has to have the columns.
    let bad = file.replace("select(Shown)", "select(Keys, Nope)");
    assert!(
        lint_errors(&bad)[0].contains("no column `Nope`"),
        "{:?}",
        lint_errors(&bad)
    );
    // It is not a value.
    let bad = format!("{file}\n\n=sheet X := Keys\n");
    assert!(lint_errors(&bad)[0].contains("is a list of columns"));
    // A list of constants is still an ordinary list.
    let plain = "const A = 1\nconst B = 2\nconst Both = [A, B]\n";
    assert!(
        shown(plain).contains("const Both = [1, 2]"),
        "{}",
        shown(plain)
    );
}

/// A cell may read a row of its own column by number, and is circular only
/// if that cell reads itself, which names its row (D227).
#[test]
fn a_fixed_row_of_its_own_column_is_circular_only_through_itself() {
    let head = "=sheet T\n\n| A | B |\n| - | - |\n";
    let seeded = format!("{head}| 1 | 100 |\n| 2 | =[B; 0]*A |\n| 3 | =[B; 0]*A |\n\n=end sheet\n");
    let out = view_with("t.omx", &seeded, as_printed(Lowering::Never));
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert!(out.output.contains("300"), "{}", out.output);
    let itself = format!("{head}| 1 | 100 |\n| 2 | 5 |\n| 3 | =[B; 2]+1 |\n\n=end sheet\n");
    let out = view_with("t.omx", &itself, as_printed(Lowering::Never));
    let said = format!("{:?}", out.errors);
    assert!(
        said.contains("circular reference in column `B` at row 2"),
        "{said}"
    );
}

const FLAGS: &str = "\
=sheet T

A     | B     | C
true  | false | true
true  | true  | true
false | false | true
      | true  | true
\n=end sheet\n";

#[test]
fn boolean_gates_and_aggregates() {
    // Each gate is written between two values, and out in `and`, `or` and `not`.
    assert_eq!(ask(FLAGS, "true xor false"), "true");
    assert_eq!(ask(FLAGS, "true xor true"), "false");
    assert_eq!(ask(FLAGS, "true nand true"), "false");
    assert_eq!(ask(FLAGS, "true nand false"), "true");
    assert_eq!(ask(FLAGS, "false nor false"), "true");
    assert_eq!(ask(FLAGS, "true nor false"), "false");
    // They work down a column, and an empty value gives an empty one.
    assert_eq!(ask(FLAGS, "T.A xor T.B"), "[true, false, false, empty]");
    // And between two values: `or` and `nor` bind loosest, `and` and `nand`
    // tightest.
    assert_eq!(ask(FLAGS, "true xor false"), "true");
    assert_eq!(ask(FLAGS, "true nand true"), "false");
    assert_eq!(ask(FLAGS, "false nor false"), "true");
    assert_eq!(ask(FLAGS, "true or true xor true"), "true");
    assert_eq!(ask(FLAGS, "true xor true and true"), "false");
    assert_eq!(ask(FLAGS, "true xor true nor true"), "false");
    // `all`, `any` and `none` leave the empty ones out.
    assert_eq!(ask(FLAGS, "T.A.all()"), "false");
    assert_eq!(ask(FLAGS, "T.C.all()"), "true");
    assert_eq!(ask(FLAGS, "T.A.any()"), "true");
    assert_eq!(ask(FLAGS, "T.B.none()"), "false");
    assert_eq!(ask(FLAGS, "T[; false].C.none()"), "true");
}

#[test]
fn random_numbers_and_choices() {
    let seeded = |seed: u64| Options {
        seed: Some(seed),
        ..exact()
    };
    let with = |seed: u64, expr: &str| {
        let out = eval_with(None, "<expression>", expr, seeded(seed));
        assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
        out.output.trim_end().to_string()
    };
    // The same seed gives the same numbers, another seed others.
    assert_eq!(with(7, "rand()"), with(7, "rand()"));
    assert_ne!(with(7, "rand()"), with(8, "rand()"));
    assert_eq!(with(7, "[1, 2, 3].roll(5)"), with(7, "[1, 2, 3].roll(5)"));
    // `rand` is from 0 up to, not including, 1.
    for seed in 0..50 {
        assert_eq!(with(seed, "rand() >= 0 and rand() < 1"), "true");
    }
    // `roll` puts each back, so a count may pass the column's length.
    assert_eq!(with(1, "[1, 2, 3].roll(9).len()"), "9");
    assert_eq!(with(1, "[1, 2, 3].roll(0).len()"), "0");
    // `pick` does not, so it deals each once and no more than there are.
    assert_eq!(with(1, "[1, 2, 3, 4].pick(4).sum()"), "10");
    assert_eq!(with(1, "[1, 2, 3, 4].pick(9).len()"), "4");
    assert_eq!(with(1, "[1, 2, 3, 4].pick(4).min()"), "1");
    // One at a time, from the column; a die from a range.
    for seed in 0..20 {
        assert_eq!(with(seed, "[1, 2, 3].pick() in [1, 2, 3]"), "true");
        assert_eq!(with(seed, "(1..6).roll() in [1, 2, 3, 4, 5, 6]"), "true");
    }
}

#[test]
fn a_duration_is_scaled_and_divided_but_not_multiplied_by_itself() {
    assert_eq!(calc("PT1M * 3"), "PT3M");
    assert_eq!(calc("PT1M / 2"), "PT30S");
    // A duration over a duration is a number.
    assert_eq!(calc("PT1M / PT30S"), "2");
    // Powers and products are of a `Time`, which `.Time()` makes of one.
    assert!(calc_err(None, "PT1M * PT1M").contains("cannot apply `*`"));
    assert!(calc_err(None, "PT1M ** 2").contains("cannot apply `**`"));
    assert_eq!(calc("PT1M.Time() * PT1M.Time()"), "3600s^2");
    assert_eq!(calc("(PT1M.Time() ** 2) ** (1/2)"), "60s");
}

#[test]
fn one_over_a_hertz_is_in_seconds() {
    assert_eq!(calc("1 / 5Hz"), "0.2s");
    assert_eq!(calc("1 / 5kHz"), "0.0002s");
    assert_eq!(calc("(5Hz) ** -1"), "0.2s");
    assert_eq!(calc("1 / 5Hz + 1s"), "1.2s");
    // Beside another unit it is as the operands give it.
    assert_eq!(calc("10m / 5Hz"), "2m.Hz^-1");
}

#[test]
fn a_number_over_a_time_is_a_rate_and_over_a_duration_is_an_error() {
    assert_eq!(calc("10 / 2s"), "5s^-1");
    assert_eq!(calc("2.5 / 2s"), "1.25s^-1");
    assert_eq!(calc("(10 / 2s).to('Hz')"), "5Hz");
    assert_eq!(calc("(10 / 2s).type()"), "Frequency/Radioactivity");
    // What is known only from the value is named from it.
    assert_eq!(calc("(10m / 2s).type()"), "Speed");
    assert!(calc_err(None, "10 / PT2S").contains("cannot apply `/`"));
}

/// Money is exact: its amount is a `Decimal`, which adds, takes away, and
/// multiplies and divides by an exact number as a `Decimal` does, in a
/// column as in an expression, and it takes no uncertainty.
#[test]
fn money_is_an_exact_decimal() {
    assert_eq!(calc("$0.1 + $0.2"), "0.3USD");
    assert_eq!(calc("$0.1 + $0.2 == $0.3"), "true");
    assert_eq!(calc("$12000 * 1.1"), "13200USD");
    assert_eq!(calc("$10 / 3"), "3.333333333333333333USD");
    assert_eq!(calc("-$0.1 - $0.2"), "-0.3USD");
    assert_eq!(calc("$5 / $4"), "1.25");
    let file = "=sheet T\n\nPrice : Currency[USD]\n\n| Price |\n| ----- |\n| 0.1   |\n| 0.2   |\n| 0.7   |\n\n=end sheet\n";
    assert_eq!(ask(file, "T.Price.sum()"), "1USD");
    assert!(calc_err(None, "£3.5(2)").contains("exact"));
    assert!(calc_err(None, "$5 ± 1").contains("exact"));
}

/// A column's formula that gives a whole vector, reading no row of its
/// own, fills the column from the top, worked out once.
#[test]
fn a_vector_fills_its_column() {
    let f = "\
=sheet T

| A | B | C | D | E | F |
| - | - | - | - | - | - |
| * | * | * | * | * | * | xx 4

A := [1, 2] xx 2
B := 1..4
C := ['x', 'y']
D := T[; B == A].C
E := T.A.sum()
F := rand() xx 4
\n=end sheet\n";
    assert_eq!(ask(f, "T.A"), "[1, 2, 1, 2]");
    assert_eq!(ask(f, "T.B"), "[1, 2, 3, 4]");
    // Shorter than the sheet, the rest is empty.
    assert_eq!(ask(f, "T.C.count()"), "2");
    // A formula that reads its own row is one value a row, as before.
    assert_eq!(ask(f, "T.D"), "['x', 'y', empty, empty]");
    // One value is every row's.
    assert_eq!(ask(f, "T.E"), "[6, 6, 6, 6]");
    // Worked out once, so four draws down the column, not one a row.
    assert_eq!(ask(f, "T.F.is_unique().all()"), "true");
    // Longer than the sheet is an error.
    let long = "=sheet T\n\n| A |\n| - |\n| * | xx 2\n\nA := 1 xx 3\n\n=end sheet\n";
    let why = calc_err(Some(long), "T.A.sum()");
    assert!(
        why.contains("gives 3 values, but sheet `T` has 2 rows"),
        "{why}"
    );
}

#[test]
fn rgb_is_hex_with_six_digits() {
    // `.Rgb()` writes a color's number as CSS does; `.Hex()` stays plain.
    assert_eq!(calc("<blue>.Rgb()"), "0x0000ff");
    assert_eq!(calc("<blue>.Hex()"), "0xff");
    assert_eq!(calc("Rgb(255)"), "0x0000ff");
    assert_eq!(calc("0x0000ff.Rgb().Color()"), "#0000ff");
    // An `Rgb` column takes a hex cell, and shows it with six digits.
    let file = "=sheet S\n\nC : Rgb\n\n| C    |\n| ---- |\n| 0xff |\n\n=end sheet\n";
    assert!(shown(file).contains("0x0000ff"));
    // A decimal cell is refused, with the hex to write instead.
    let bad = "=sheet S\n\nC : Rgb\n\n| C   |\n| --- |\n| 255 |\n\n=end sheet\n";
    let errors = lint_errors(bad).join("\n");
    assert!(errors.contains("not an `Rgb`"), "{errors}");
    assert!(errors.contains("`0x0000ff`"), "{errors}");
}

#[test]
fn split_and_join_take_a_value_apart_and_put_it_back() {
    // A point, by its parts and its type.
    assert_eq!(
        calc("<-0.1278,51.5074,35.2>.split()"),
        "[-0.1278, 51.5074, 35.2]"
    );
    assert_eq!(calc("join('GPS', -0.1278, 51.5074)"), "-0.1278,51.5074");
    assert_eq!(
        calc("join('GPS_PointXYZM', 1.0, 2.0, 3.0, 4.0).split()[3]"),
        "4"
    );
    assert_eq!(calc("<1.5,2.5,3.5>.alt()"), "3.5m");
    assert_eq!(calc("<1.5,2.5,3.5,9>.measure()"), "9");
    // The others that list parts.
    assert_eq!(calc("(3+4i).split()"), "[3, 4]");
    assert_eq!(calc("join('Complex', 3.0, 4.0)"), "3+4i");
    assert_eq!(calc("(2/3).split()"), "[2, 3]");
    assert_eq!(calc("join('Fraction', 4, 6)"), "2/3");
    assert_eq!(
        calc("join('Datetime', 2025-01-31, 09:30).split()"),
        "[2025-01-31, 09:30]"
    );
    assert_eq!(calc("(10.5(3)kg).split()"), "[10.5, 0.3, 'kg']");
    assert_eq!(calc("'a,b,c'.split(',')"), "['a', 'b', 'c']");
    assert_eq!(calc("join('String', '-', 'a', 'b')"), "a-b");
    assert_eq!(calc("join('String', ',', 'a,b,c'.split(','))"), "a,b,c");
    assert_eq!(calc("join('String', '-', 'a,b'.split(','), 'c')"), "a-b-c");
    // What cannot be split or joined is refused before it runs.
    for (expr, said) in [
        ("true.split()", "a `Boolean` has no parts"),
        ("(3+4i).split(',')", "only a `String` takes a delimiter"),
        (
            "join('Fraction', 1, 2, 3)",
            "a `Fraction` has 2 parts, found 3",
        ),
        ("join('GPS', 0, 91)", "within 90"),
        ("join('Boolean', 1)", "has no parts to join"),
        ("<0,91>", "within 90"),
        ("<1,2,3,4,5>", "two to four parts"),
        ("<1.5,2.5>.alt()", "has no altitude"),
    ] {
        assert!(calc_err(None, expr).contains(said), "{expr}");
    }
}
