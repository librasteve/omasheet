// Copyright (c) 2026 Stephen Roe

//! The scenarios of `openspec/changes/add-uncertainty`: a number with its
//! measurement uncertainty, written `10 ± 0.1` or `10.5(3)`.

use omasheet_engine::omx::compile;
use omasheet_engine::{Engine, Options, eval, eval_with, lint, view};

/// Evaluate an expression as the grid shows it.
fn shown(expr: &str) -> String {
    let out = eval(None, "<expression>", expr);
    assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
    out.output.trim_end().to_string()
}

/// Evaluate an expression with every number in full, as a file writes it.
fn full(expr: &str) -> String {
    let options = Options {
        exact: true,
        ..Options::default()
    };
    let out = eval_with(None, "<expression>", expr, options);
    assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
    out.output.trim_end().to_string()
}

fn fails(expr: &str) -> String {
    let out = eval(None, "<expression>", expr);
    assert!(!out.ok(), "`{expr}` should fail but gave {}", out.output);
    out.errors.join("\n")
}

/// The value and the uncertainty of an expression, as numbers.
fn parts(expr: &str) -> (f64, f64) {
    let text = full(expr);
    let (v, s) = text
        .split_once(" ± ")
        .unwrap_or_else(|| panic!("`{expr}` is {text}, not an uncertain value"));
    (v.parse().unwrap(), s.parse().unwrap())
}

fn near(got: (f64, f64), want: (f64, f64)) {
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs().max(1e-30);
    assert!(
        close(got.0, want.0) && close(got.1, want.1),
        "got {got:?}, wanted {want:?}"
    );
}

// ---- literals --------------------------------------------------------------

#[test]
fn the_plus_minus_literal() {
    assert_eq!(full("10 ± 0.1"), "10 ± 0.1");
    // `+-` is a sum and a negation, not an operator of its own.
    assert_eq!(full("10 +- 0.1"), "9.9");
    // `±` binds more tightly than anything, a power included.
    assert_eq!(full("10 ± 0.1 * 2"), "20 ± 0.2");
    assert_eq!(full("2 * 3 ± 0.1"), "6 ± 0.2");
    near(parts("10 ± 0.1 ** 2"), (100.0, 2.0));
    near(parts("2 ** 3 ± 0.1"), (8.0, 8.0 * 2f64.ln() * 0.1));
}

#[test]
fn a_negative_or_uncertain_uncertainty_is_refused() {
    assert!(fails("10 ± (0 - 1)").contains("negative"));
    assert!(fails("(10 ± 1) ± 1").contains("real numbers"));
}

#[test]
fn the_concise_literal() {
    assert_eq!(full("10.5(3)"), "10.5 ± 0.3");
    assert_eq!(full("10(3)"), "10 ± 3");
    assert_eq!(full("1.5(11)"), "1.5 ± 1.1");
    // An exponent scales both.
    near(parts("7.297_352_5643(11)e-3"), (7.2973525643e-3, 1.1e-12));
    // An uncertainty of zero is no uncertainty.
    assert_eq!(shown("10.5(0)"), "1.05e1");
    assert_eq!(full("-10.5(3)"), "-10.5 ± 0.3");
}

#[test]
fn only_digits_go_in_the_brackets() {
    assert!(!eval(None, "<expression>", "10.5(3.2)").ok());
    assert!(!eval(None, "<expression>", "10.5(x)").ok());
}

// ---- propagation -----------------------------------------------------------

#[test]
fn arithmetic_combines_in_quadrature() {
    near(parts("(10 ± 1) + (20 ± 2)"), (30.0, 5f64.sqrt()));
    near(parts("(10 ± 1) - (20 ± 2)"), (-10.0, 5f64.sqrt()));
    near(
        parts("(100 ± 2) * (0.2 ± 0.01)"),
        (20.0, 20.0 * (0.02f64.powi(2) + 0.05f64.powi(2)).sqrt()),
    );
    near(
        parts("(100 ± 2) / (50 ± 1)"),
        (2.0, 2.0 * (0.02f64.powi(2) + 0.02f64.powi(2)).sqrt()),
    );
}

#[test]
fn an_exact_operand_has_no_uncertainty() {
    assert_eq!(full("(10 ± 0.1) * 2"), "20 ± 0.2");
    assert_eq!(full("2 * (10 ± 0.1)"), "20 ± 0.2");
    assert_eq!(full("(10 ± 0.1) + 5"), "15 ± 0.1");
}

#[test]
fn operands_are_independent_even_when_they_are_the_same() {
    near(parts("(10 ± 1) - (10 ± 1)"), (0.0, 2f64.sqrt()));
    // Even the one cell, twice.
    let file = "=sheet S\n\nX | Y\n--|--\n10 ± 1 | *\n\nY := X - X\n\n=end sheet\n";
    let options = Options {
        exact: true,
        ..Options::default()
    };
    let out = omasheet_engine::view_with("test.omx", file, options);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(
        out.output.contains("0 ± 1.4142135623730951"),
        "{}",
        out.output
    );
}

#[test]
fn functions_propagate_to_first_order() {
    near(
        parts("sin(0.5 ± 0.01)"),
        (0.5f64.sin(), 0.5f64.cos() * 0.01),
    );
    near(parts("ln(100 ± 1)"), (100f64.ln(), 0.01));
    near(parts("sqrt(4 ± 0.4)"), (2.0, 0.1));
    near(parts("exp(1 ± 0.1)"), (1f64.exp(), 1f64.exp() * 0.1));
    near(parts("(3 ± 0.1) ** 2"), (9.0, 0.6));
    near(parts("2 ** (3 ± 0.1)"), (8.0, 8.0 * 2f64.ln() * 0.1));
    // An exact argument stays exact.
    assert!(!full("sin(0.5)").contains('±'));
}

/// Every function of one number, whatever the directory holds, carries the
/// uncertainty by its own slope: checked against the slope found by
/// differences of the function itself.
#[test]
fn every_math_function_carries_its_slope() {
    use omasheet_engine::omx::funcs::FUNCTIONS;
    let (s, h) = (1e-3_f64, 1e-6_f64);
    let mut seen = 0;
    for doc in FUNCTIONS.iter().filter(|f| f.math.is_some()) {
        // Real only from 1 up: below it the result is a complex number.
        let x = if doc.name == "arccosh" {
            1.3_f64
        } else {
            0.3_f64
        };
        // The inverse trigonometric functions give an angle, `0.3047rad`.
        let bare = |text: String| text.trim_end_matches("rad").to_string();
        let at = |t: f64| -> f64 {
            let text = bare(full(&format!("{}({t:?})", doc.name)));
            text.parse()
                .unwrap_or_else(|_| panic!("{}({t:?}) gave `{text}`", doc.name))
        };
        let slope = (at(x + h) - at(x - h)) / (2.0 * h);
        let got = bare(full(&format!("{}({x:?} ± {s:?})", doc.name)));
        let (value, sigma) = match got.split_once(" ± ") {
            Some((v, e)) => (v.parse::<f64>().unwrap(), e.parse::<f64>().unwrap()),
            // No uncertainty left, as for a step or a part of a real number.
            None => (got.parse::<f64>().unwrap(), 0.0),
        };
        let want = slope.abs() * s;
        assert!(
            (value - at(x)).abs() <= 1e-12 * at(x).abs().max(1.0),
            "{}: the value is {value}, not {}",
            doc.name,
            at(x)
        );
        assert!(
            (sigma - want).abs() <= 1e-5 * want.max(1e-12),
            "{}: the uncertainty is {sigma}, not {want}",
            doc.name
        );
        seen += 1;
    }
    // All of them: the directory is the one list.
    assert!(seen >= 25, "only {seen} functions were checked");
}

#[test]
fn a_comparison_uses_the_values() {
    assert_eq!(shown("(10 ± 1) > 8"), "true");
    assert_eq!(shown("(10 ± 1) == 10"), "true");
    // Equal when they differ by no more than their uncertainties together,
    // so 9 is as far from `10 ± 1` as it is uncertain, and is not below it.
    assert_eq!(shown("(10 ± 1) > 9"), "false");
    assert_eq!(shown("(10 ± 1) >= 9"), "true");
}

// ---- aggregation -----------------------------------------------------------

const LENGTHS: &str = "\
=sheet Lengths

Length : Scientific

Length
-----------
10 ± 0.1
11 ± 0.2
12 ± 0.1
\n=end sheet\n";

fn lengths(expr: &str) -> String {
    let options = Options {
        exact: true,
        ..Options::default()
    };
    let out = eval_with(Some(("test.omx", LENGTHS)), "<expression>", expr, options);
    assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
    out.output.trim_end().to_string()
}

#[test]
fn a_mean_and_a_sum_propagate() {
    let (v, s) = {
        let text = lengths("Lengths.Length.mean()");
        let (v, s) = text.split_once(" ± ").unwrap();
        (v.parse::<f64>().unwrap(), s.parse::<f64>().unwrap())
    };
    near((v, s), (11.0, 0.06f64.sqrt() / 3.0));
    let text = lengths("Lengths.Length.sum()");
    let (v, s) = text.split_once(" ± ").unwrap();
    near(
        (v.parse().unwrap(), s.parse().unwrap()),
        (33.0, 0.06f64.sqrt()),
    );
}

#[test]
fn a_maximum_keeps_its_uncertainty_and_a_spread_has_none() {
    assert_eq!(lengths("Lengths.Length.max()"), "12 ± 0.1");
    assert_eq!(lengths("Lengths.Length.min()"), "10 ± 0.1");
    assert!(!lengths("Lengths.Length.std()").contains('±'));
}

#[test]
fn a_group_sum_propagates() {
    let file = "\
=sheet Items

Mass : Scientific

Group | Mass
------|-----
a     | 10 ± 0.3
a     | 20 ± 0.4
b     | 5 ± 0.1
\n=end sheet\n
=sheet Totals := Items |> group_by(Group) |> agg(Total := Mass.sum())
";
    let options = Options {
        exact: true,
        ..Options::default()
    };
    let out = omasheet_engine::view_with("test.omx", file, options);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("a     | 30 ± 0.5"), "{}", out.output);
    assert!(out.output.contains("b     |  5 ± 0.1"), "{}", out.output);
}

// ---- complex ---------------------------------------------------------------

/// A file of one cell calculated, and the warning the engine holds for it.
fn cell_with_warning(formula: &str) -> (String, Option<&'static str>) {
    let file = format!("=sheet S\n\nV\n-\n= {formula}\n\n=end sheet\n");
    let (program, diags) = compile(&file, 0);
    assert!(diags.is_empty(), "{diags:?}");
    let engine = Engine::with_options(&program, Options::default());
    engine.run();
    let value = engine.show(&engine.cell_shown(0, 0, 0), false);
    (value, engine.warning(0, 0, 0))
}

#[test]
fn an_uncertain_value_beside_a_complex_becomes_a_float() {
    let (value, warning) = cell_with_warning("(10 ± 1) + 3i");
    assert_eq!(value, "1e1+3e0i");
    assert_eq!(warning, Some("uncertain complex not supported"));
    // The same where a `Complex` is asked for.
    let (value, warning) = cell_with_warning("Complex(1 ± 0.1, 2)");
    assert_eq!(value, "1e0+2e0i");
    assert_eq!(warning, Some("uncertain complex not supported"));
    let (value, warning) = cell_with_warning("(1 ± 0.1).Complex()");
    assert_eq!(value, "1e0+0e0i");
    assert_eq!(warning, Some("uncertain complex not supported"));
    // A real function of a negative number is `NaN`, as it is for a `Float`.
    let (value, warning) = cell_with_warning("sqrt(-4 ± 0.4)");
    assert_eq!(value, "NaN ± NaN");
    assert_eq!(warning, None);
    let (_, warning) = cell_with_warning("(10 ± 1) * 2");
    assert_eq!(warning, None);
    let (_, warning) = cell_with_warning("2i * 3");
    assert_eq!(warning, None);
}

#[test]
fn the_warning_belongs_to_the_cell_that_degraded() {
    // A cell that reads the degraded one is not itself warned.
    let file = "=sheet S\n\nA | B\n--|--\n= (10 ± 1) + 3i | = A.re()\n\n=end sheet\n";
    let (program, diags) = compile(file, 0);
    assert!(diags.is_empty(), "{diags:?}");
    let engine = Engine::with_options(&program, Options::default());
    engine.run();
    let _ = engine.cell_shown(0, 1, 0);
    assert!(engine.warning(0, 0, 0).is_some());
    assert!(engine.warning(0, 1, 0).is_none());
}

// ---- display ---------------------------------------------------------------

#[test]
fn the_default_display_is_the_concise_form() {
    // Two digits of uncertainty, and the value cut at the same place.
    assert_eq!(shown("(10 ± 0.1) + (1 ± 0.2)"), "1.100(22)e1");
    assert_eq!(shown("11 ± 0.0816"), "1.1000(82)e1");
    assert_eq!(shown("7.2973525643e-3 ± 1.1e-12"), "7.2973525643(11)e-3");
    // No fallback to plus-minus when the uncertainty is the larger.
    assert_eq!(shown("0.5 ± 0.8"), "5.0(80)e-1");
    // An uncertainty coarser than the units needs an exponent.
    assert_eq!(shown("1000 ± 200"), "1.00(20)e3");
    // No uncertainty is a plain number.
    assert_eq!(shown("10 ± 0"), "1e1");
}

#[test]
fn the_plus_minus_format_shows_value_plus_or_minus_uncertainty() {
    let file = "=sheet S\n\nLength : Scientific[±]\n\nLength\n------\n11 ± 0.0816\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("11.000 ± 0.082"), "{}", out.output);
}

#[test]
fn a_format_fixes_places_and_exponent() {
    let file = "\
=sheet S

Same  : Scientific[e-3]
Align : Scientific[.4f]
Both  : Scientific[.3e-3]
All   : Scientific[±.3e-3]

| Plain      | Same | Align | Both | All |
| ---------- | ---- | ----- | ---- | --- |
| 0.0121(3)  | *    | *     | *    | *   |
| 0.0007(12) | *    | *     | *    | *   |
| 0.0155     | *    | *     | *    | *   |

Same  := Plain
Align := Plain
Both  := Plain
All   := Plain
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    for shown in [
        "12.10(30)e-3",
        "0.0121(3)",
        "12.100(300)e-3",
        "(12.100 ± 0.300)e-3",
        // Larger than the number: no fallback, as ever.
        "0.7(12)e-3",
        "0.0007(12)",
        "0.700(1200)e-3",
        // No uncertainty: every digit, and an uncertainty of nothing.
        "15.5(0)e-3",
        "0.0155(0)",
        "15.500(0)e-3",
    ] {
        assert!(out.output.contains(shown), "{shown} in\n{}", out.output);
    }
}

#[test]
fn an_unknown_format_is_refused() {
    let errors = lint(
        "test.omx",
        "=sheet S\n\nLength : Scientific[x]\n\nLength\n------\n1\n\n=end sheet\n",
    )
    .errors;
    assert!(errors.iter().any(|e| e.contains("'f'")), "{errors:?}");
}

// ---- columns ---------------------------------------------------------------

#[test]
fn a_formula_in_a_declared_column_is_held_to_the_type() {
    let file = "\
=sheet S

Length : Scientific

| Length          | Double          |
| --------------- | --------------- |
| = 10 ± 0.1      | *               |
| = sin(0.5 ± 0.01) | *             |
| 5(0)            | *               |

Double := Length * 2
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("1.000(10)e1"), "{}", out.output);
    assert!(out.output.contains("4.794(88)e-1"), "{}", out.output);
    assert!(out.output.contains("2.000(20)e1"), "{}", out.output);
    // A plain number from a formula is not one: it is said how to make it so.
    let errors = lint(
        "test.omx",
        "=sheet S\n\nLength : Scientific\n\n| Length |\n| --- |\n| = 1.5 |\n\n=end sheet\n",
    )
    .errors;
    assert!(
        errors
            .iter()
            .any(|e| e.contains("write `(...).Scientific()`")),
        "{errors:?}"
    );
}

#[test]
fn an_uncertain_column_takes_the_three_spellings_and_exact_numbers() {
    let file = "\
=sheet S

Length : Scientific

Length
----------
10(0)
10 ± 0.1
10.5(3)
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("1.000(10)e1"), "{}", out.output);
    assert!(out.output.contains("1.050(30)e1"), "{}", out.output);
}

#[test]
fn a_format_is_a_number_format_with_plus_minus() {
    // 0.01213 ± 0.00034, and 12345.678 ± 0.5, by each format.
    let table = |format: &str| {
        let file = format!(
            "=sheet S\n\nL : Scientific[{format}]\n\n| L |\n| - |\n| 0.01213 ± 0.00034 |\n| 12345.678 ± 0.5 |\n| -0.01213 ± 0.00034 |\n| 7(0) |\n\n=end sheet\n"
        );
        let out = view("test.omx", &file);
        assert!(out.ok(), "{format}: {:?}", out.errors);
        out.output
    };
    for (format, shown) in [
        ("±", vec!["0.01213 ± 0.00034", "12345.68 ± 0.50"]),
        (".4f", vec!["0.0121(3)", "12345.6780(5000)", "7.0000(0)"]),
        ("+.5f", vec!["+0.01213(34)", "-0.01213(34)"]),
        ("e", vec!["1.213(34)e-2", "1.234568(50)e4", "-1.213(34)e-2"]),
        (".2e", vec!["1.21(3)e-2", "-1.21(3)e-2"]),
        ("±.2e", vec!["(1.21 ± 0.03)e-2", "(-1.21 ± 0.03)e-2"]),
        ("E-3", vec!["12.13(34)E-3"]),
        ("g", vec!["0.01213(34)", "12345.68(50)"]),
        ("14.2f", vec!["  12345.68(50)"]),
        ("+014.3f", vec!["+000000.012(0)", "-000000.012(0)"]),
    ] {
        let out = table(format);
        for shown in shown {
            assert!(out.contains(shown), "[{format}] {shown} in\n{out}");
        }
    }
}
