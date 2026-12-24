// Copyright (c) 2026 Stephen Roe

//! A product of two `Decimal`s rounded once to 18 places, a tie to the even
//! digit, which Polars does in one step and the engine in another: the
//! answers have to be the same to the digit.

use omasheet_engine::eval::Attempt;
use omasheet_engine::omx::compile;
use omasheet_engine::{Engine, Lowering, Options, table, view_with};

fn run(text: &str, lowering: Lowering) -> (String, Vec<Attempt>) {
    let options = || Options {
        lowering,
        exact: true,
        ..Options::default()
    };
    let out = view_with("p.omx", text, options());
    assert!(out.ok(), "{text}\n{}", out.errors.join("\n"));
    let (mut program, mut diags) = compile(text, 0);
    assert!(diags.is_empty(), "{diags:?}");
    let tables = table::read(&mut program, std::path::Path::new("."), &mut diags);
    let engine = Engine::with_tables(&program, options(), tables);
    engine.run();
    (out.output, engine.attempts().iter().map(|a| a.2).collect())
}

fn sheet(rows: &[(&str, &str)], formula: &str) -> String {
    let mut text = String::from("=sheet P\n\nA : Decimal\nB : Decimal\n\n| A | B | R |\n");
    for (a, b) in rows {
        text.push_str(&format!("| {a} | {b} | * |\n"));
    }
    text.push_str(&format!("\nR := {formula}\n\n=end sheet\n"));
    text
}

fn agree(rows: &[(&str, &str)], formula: &str, lowered: bool) -> String {
    let text = sheet(rows, formula);
    let (engine, _) = run(&text, Lowering::Never);
    let (polars, attempts) = run(&text, Lowering::Always);
    assert_eq!(polars, engine, "`{formula}` differs:\n{text}");
    let want = if lowered {
        Attempt::Lowered
    } else {
        Attempt::Refused
    };
    assert_eq!(
        attempts.first().copied(),
        Some(want),
        "`{formula}` was {attempts:?}"
    );
    polars
}

#[test]
fn a_product_of_long_decimals_is_polars_and_rounded_once() {
    let rows = [
        ("1.5", "1.5"),
        ("12345.123456789012345678", "98765.987654321098765432"),
        ("99999999999.5", "99999.5"),
        ("1.000000000000000001", "1.000000000000000001"),
        ("-12345.123456789012345678", "98765.987654321098765432"),
        ("-0.333333333333333333", "-0.333333333333333333"),
        ("0.000000000000000001", "0.000000000000000001"),
    ];
    let shown = agree(&rows, "A * B", true);
    assert!(shown.contains("1219278310.924293399717167504"), "{shown}");
    assert!(shown.contains("9999949999950000.25"), "{shown}");
    // A product of a product is rounded at each step, as the engine does.
    let rows = [rows[0], rows[3], rows[5], rows[6]];
    agree(&rows, "A * B * B", true);
    agree(&rows, "A * A - B * B", true);
    // A product that overflows what Polars holds falls back to the engine,
    // which has the answer.
    let big = [("99999999999.5", "99999.5"), ("1.5", "1.5")];
    let (engine, _) = run(&sheet(&big, "A * B * B"), Lowering::Never);
    let (polars, _) = run(&sheet(&big, "A * B * B"), Lowering::Always);
    assert_eq!(polars, engine);
}

#[test]
fn a_tie_goes_to_the_even_digit_either_way() {
    // Exactly half way at the eighteenth place: 1.5e-18 and 2.5e-18, and
    // their negatives, round to 2e-18 and -2e-18.
    let rows = [
        ("0.000000000000000003", "0.5"),
        ("0.000000000000000005", "0.5"),
        ("-0.000000000000000003", "0.5"),
        ("-0.000000000000000005", "0.5"),
        ("0.000000000000000007", "0.5"),
    ];
    let shown = agree(&rows, "A * B", true);
    assert!(shown.contains("0.000000000000000002"), "{shown}");
}

#[test]
fn a_product_with_no_room_is_the_same_either_way() {
    // Past twenty digits before the point a `Decimal` has no room, and the
    // answer is the exact `Fraction`, which Polars is not asked for.
    let rows = [("99999999999.5", "99999999999.5")];
    let text = sheet(&rows, "A * B");
    let (engine, _) = run(&text, Lowering::Never);
    let (polars, _) = run(&text, Lowering::Always);
    assert_eq!(polars, engine);
    assert!(engine.contains("39999999999600000000001/4"), "{engine}");
}
