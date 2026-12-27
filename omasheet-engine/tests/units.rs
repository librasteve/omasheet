// Copyright (c) 2026 Stephen Roe

//! The scenarios of `openspec/changes/add-si-units`: a number with an SI unit,
//! written `5kg`, `10.5(3)e-3kg` or `9.81m.s^-2`, and a scale, `1k.`.

use omasheet_engine::{Options, eval, eval_with, lint, view};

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

/// The value, the uncertainty and the unit of a quantity, from its full text.
fn parts(expr: &str) -> (f64, f64, String) {
    quantity_parts(&full(expr))
}

/// The same from the full text of a quantity: `10.5 ± 0.3kg`.
fn quantity_parts(text: &str) -> (f64, f64, String) {
    // The unit starts at the first letter that is not an exponent's `e`.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let split = chars
        .iter()
        .enumerate()
        .find(|(i, (_, c))| {
            let exponent = matches!(c, 'e' | 'E')
                && chars
                    .get(i + 1)
                    .is_some_and(|(_, n)| n.is_ascii_digit() || matches!(n, '-' | '+'));
            (c.is_alphabetic() && !exponent) || *c == '°'
        })
        .map(|(_, (at, _))| *at)
        .unwrap_or_else(|| panic!("`{text}` is not a quantity"));
    let (number, unit) = text.split_at(split);
    let (v, s) = match number.split_once(" ± ") {
        Some((v, s)) => (v.parse().unwrap(), s.parse().unwrap()),
        None => (number.parse().unwrap(), 0.0),
    };
    (v, s, unit.to_string())
}

fn near(a: f64, b: f64) {
    assert!(
        a == b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs()),
        "{a} is not {b}"
    );
}

// ---- literals --------------------------------------------------------------

#[test]
fn a_unit_after_a_number() {
    assert_eq!(full("5kg"), "5kg");
    assert_eq!(full("300cm"), "300cm");
    assert_eq!(full("9.81m.s^-2"), "9.81m.s^-2");
    assert_eq!(full("5kg.m^2.s^-2"), "5kg.m^2.s^-2");
    assert_eq!(full("20°C"), "20°C");
    // A compound is written in its own order, whichever it was read in.
    assert_eq!(full("5s^-2.m.kg"), "5kg.m.s^-2");
    // A named unit stays as it is written.
    assert_eq!(full("2kPa"), "2kPa");
}

#[test]
fn with_an_uncertainty() {
    let (v, s, u) = parts("10.5(3)e-3kg");
    near(v, 0.0105);
    near(s, 0.0003);
    assert_eq!(u, "kg");
    let (v, s, u) = parts("10.5(3)g");
    assert_eq!((v, s, u.as_str()), (10.5, 0.3, "g"));
}

#[test]
fn what_is_not_a_unit_is_an_error() {
    for bad in ["5 kg", "5km/s", "5m2", "5xyz", "5pounds", "5kgx"] {
        let out = eval(None, "<expression>", bad);
        assert!(!out.ok(), "`{bad}` should fail, gave {}", out.output);
    }
}

#[test]
fn a_method_after_a_unit_is_a_method() {
    assert_eq!(full("5kg.abs()"), "5kg");
    assert_eq!(full("(-5kg).abs()"), "5kg");
}

// ---- scales ----------------------------------------------------------------

#[test]
fn a_scale_is_a_number() {
    assert_eq!(full("1k."), "1000");
    assert_eq!(full("1k. == 1000"), "true");
    assert_eq!(full("1.5k."), "1500");
    assert_eq!(full("1.5k. * 2"), "3000");
    assert_eq!(full("5m."), "0.005");
    assert_eq!(full("5m"), "5m");
    assert_eq!(full("2M. + 1k."), "2001000");
    assert_eq!(full("1T."), "1000000000000");
}

#[test]
fn a_scale_keeps_its_uncertainty() {
    assert_eq!(full("2.5(3)k."), "2500 ± 300");
}

// ---- arithmetic ------------------------------------------------------------

#[test]
fn units_convert_in_a_sum() {
    assert_eq!(full("5kg + 300g"), "5.3kg");
    assert_eq!(full("300g + 5kg"), "5300g");
    assert_eq!(full("5kg - 300g"), "4.7kg");
    assert_eq!(full("5m + 300cm == 8m"), "true");
    assert_eq!(full("5m + 300cm"), "8m");
}

#[test]
fn mismatched_dimensions_are_an_error() {
    let m = fails("5kg + 3m");
    assert!(
        m.contains("cannot add kg and m: they measure Mass and Length"),
        "{m}"
    );
    assert!(fails("5kg + 3").contains("cannot apply"));
    assert!(fails("5kg < 3m").contains("cannot compare kg and m"));
}

#[test]
fn products_and_quotients_combine_units() {
    assert_eq!(full("2m * 3m"), "6m^2");
    assert_eq!(full("2m * 3s"), "6m.s");
    assert_eq!(full("10m / 4s"), "2.5m.s^-1");
    assert_eq!(full("5kg * 2"), "10kg");
    assert_eq!(full("2 * 5kg"), "10kg");
    assert_eq!(full("10kg / 4"), "2.5kg");
    assert_eq!(full("1 / 4s"), "0.25s^-1");
    // Different prefixes of one unit stay apart; no rebasing.
    assert_eq!(full("5km * 2s"), "10km.s");
}

#[test]
fn powers_and_roots() {
    assert_eq!(full("2m ** 3"), "8m^3");
    assert_eq!(full("sqrt(4m^2 * 1)"), "2m");
    assert_eq!(full("sqrt(9 * 4m ** 2)"), "12m");
    assert!(fails("sqrt(4m)").contains("not divisible"));
    assert!(fails("2m ** 0.5").contains("whole power"));
}

#[test]
fn no_dimension_is_a_plain_number() {
    assert_eq!(full("6m / 3m"), "2");
    assert_eq!(full("6m / 3cm"), "200");
    assert_eq!(full("(6kg / 3kg) + 1"), "3");
    // With an uncertainty it is a Scientific.
    assert_eq!(full("6.0(1)m / 3m"), "2 ± 0.03333333333333333");
}

#[test]
fn a_temperature_keeps_its_unit_in_a_sum() {
    assert_eq!(full("20°C - 10°C"), "10°C");
    assert_eq!(full("10ºC - 5ºC"), "5°C");
    assert_eq!(full("10°C + 5K"), "15°C");
    assert_eq!(full("10°C - 5K"), "5°C");
    // A product goes through kelvin.
    let (v, _, u) = parts("20°C * 2m");
    near(v, 586.3);
    assert_eq!(u, "m.K");
}

#[test]
fn negation_keeps_the_unit() {
    assert_eq!(full("-5kg"), "-5kg");
    assert_eq!(full("-(5kg)"), "-5kg");
    assert_eq!(full("-5kg - 300g"), "-5.3kg");
    // A number is not a quantity, so it has no place in a sum with one.
    assert!(fails("0 - 5kg").contains("cannot apply"));
}

// ---- the uncertainty --------------------------------------------------------

#[test]
fn uncertainty_propagates() {
    // In quadrature for a sum, 0.3 and 0.4 together are 0.5.
    let (v, s, u) = parts("3.0(3)m + 4.0(4)m");
    near(v, 7.0);
    near(s, 0.5);
    assert_eq!(u, "m");
    // A product: the partial derivatives.
    let (v, s, u) = parts("2.0(1)m * 3.0(3)s");
    near(v, 6.0);
    near(s, 0.3f64.hypot(0.2 * 3.0));
    assert_eq!(u, "m.s");
    // A conversion scales it.
    let (v, s, u) = parts("(2.0(1)km).to('m')");
    near(v, 2000.0);
    near(s, 100.0);
    assert_eq!(u, "m");
}

#[test]
fn plus_minus_on_a_quantity() {
    let (v, s, u) = parts("5kg ± 100g");
    near(v, 5.0);
    near(s, 0.1);
    assert_eq!(u, "kg");
    let (v, s, u) = parts("5kg ± 0.2");
    near(v, 5.0);
    near(s, 0.2);
    assert_eq!(u, "kg");
    assert!(fails("5kg ± 3m").contains("they measure Mass and Length"));
    assert!(fails("5kg ± (-1kg)").contains("negative"));
    assert!(fails("5.0(1)kg ± 1kg").contains("no uncertainty of its own"));
}

#[test]
fn quantities_are_equal_within_their_uncertainties() {
    assert_eq!(shown("5.0(1)kg == 5.1kg"), "true");
    assert_eq!(shown("5kg == 5.1kg"), "false");
    assert_eq!(shown("5kg < 6kg"), "true");
    assert_eq!(shown("5kg < 6000g"), "true");
    assert_eq!(shown("5kg >= 5000g"), "true");
    assert_eq!(shown("100cm == 1m"), "true");
}

// ---- conversion -------------------------------------------------------------

#[test]
fn a_kind_makes_a_quantity_of_a_number_text_or_quantity() {
    assert_eq!(full("Length(2.5)"), "2.5m");
    assert_eq!(full("Length(2.5, 'km')"), "2.5km");
    assert_eq!(full("2.5.Length('km')"), "2.5km");
    assert_eq!(full("Length('5km')"), "5km");
    assert_eq!(full("5km.Length()"), "5km");
    assert_eq!(full("(5km).Length('m')"), "5000m");
    assert_eq!(full("Quantity(2.5, 'kg')"), "2.5kg");
    fails("Mass(5km)");
    fails("Length(2.5, 'kg')");
    fails("Quantity(2.5)");
}

#[test]
fn a_duration_is_made_of_a_number_or_a_quantity_of_time() {
    assert_eq!(full("Duration(2.5, 'ms')"), "PT0.0025S");
    assert_eq!(full("Duration(5)"), "PT5S");
    assert_eq!(full("(90min).Duration()"), "PT1H30M");
    fails("Duration(2.5, 'm')");
}

#[test]
fn type_names_the_type_of_a_value() {
    assert_eq!(full("5.type()"), "Integer");
    assert_eq!(full("Length(3).type()"), "Length");
    assert_eq!(full("(5J).type()"), "Energy/Torque");
}

#[test]
fn a_leading_dot_names_a_column_of_this_sheet() {
    let file = "=sheet T\n\nA : Integer\nB : Decimal\n\n| A | B |\n| - | - |\n| 1 | * |\n| 3 | * |\n\nB := (A + .A.sum()).Decimal()\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
}

#[test]
fn to_another_unit() {
    assert_eq!(full("5kg.to('g')"), "5000g");
    assert_eq!(full("to(5kg, 'g')"), "5000g");
    assert_eq!(full("1.5km.to('m')"), "1500m");
    assert_eq!(full("100cm.to('m')"), "1m");
    assert_eq!(full("1N.to('kg.m.s^-2')"), "1kg.m.s^-2");
    let (v, _, u) = parts("39°C.to('K')");
    near(v, 312.15);
    assert_eq!(u, "K");
    let (v, _, u) = parts("(312.15K).to('°C')");
    near(v, 39.0);
    assert_eq!(u, "°C");
}

#[test]
fn a_conversion_to_the_wrong_dimension_is_an_error() {
    assert!(fails("5kg.to('m')").contains("kg is a Mass and m a Length"));
    assert!(fails("5kg.to('furlong')").contains("not a unit"));
    assert!(fails("5.to('g')").contains("quantity"));
    assert!(fails("'abc'.to('g')").contains("quantity"));
}

// ---- types and text ---------------------------------------------------------

#[test]
fn a_quantity_as_text_and_number() {
    assert_eq!(full("String(5kg) == '5kg'"), "true");
    assert_eq!(full("(6kg / 3kg).Float()"), "2");
    assert!(fails("5kg.Float()").contains("not a number"));
}

#[test]
fn math_that_needs_a_number_refuses_a_unit() {
    assert!(fails("sin(5m)").contains("takes an angle"));
    assert_eq!(full("abs(-5m)"), "5m");
}

// ---- columns -----------------------------------------------------------------

const PANTRY: &str = "\
=sheet Pantry

Item   : String
Weight : Mass

| Item  | Weight  |
| ----- | ------- |
| flour | 5kg     |
| sugar | 300g    |
| salt  | 5       |
| yeast | 7.5(2)g |
\n=end sheet\n";

/// An expression against the pantry, in full.
fn pantry(expr: &str) -> String {
    let options = Options {
        exact: true,
        ..Options::default()
    };
    let out = eval_with(Some(("test.omx", PANTRY)), "<expression>", expr, options);
    assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
    out.output.trim_end().to_string()
}

fn errors(file: &str) -> Vec<String> {
    lint("test.omx", file).errors
}

#[test]
fn a_cell_is_held_in_the_columns_unit() {
    let out = view("test.omx", PANTRY);
    assert!(out.ok(), "{:?}", out.errors);
    // 300g is 0.3kg, and a bare 5 is 5kg: the cells are numbers, and the
    // head says the unit once.
    for shown in ["Weight [kg]", "3e-1", "7.50(20)e-3"] {
        assert!(out.output.contains(shown), "{shown} in\n{}", out.output);
    }
    assert!(!out.output.contains("300g"), "{}", out.output);
    assert_eq!(pantry("Pantry.Weight[1]"), "0.3kg");
    assert_eq!(pantry("Pantry.Weight[2]"), "5kg");
}

#[test]
fn a_cell_of_another_dimension_is_an_error() {
    let e = errors("=sheet S\n\nWeight : Mass\n\n| Weight |\n| --- |\n| 3m |\n\n=end sheet\n");
    assert!(
        e.iter()
            .any(|m| m.contains("not a `Mass`") && m.contains("Length")),
        "{e:?}"
    );
    // So is a formula that gives one, once it is worked out.
    let out = view(
        "test.omx",
        "=sheet S\n\nWeight : Mass\n\n| Weight |\n| --- |\n| = 3m |\n\n=end sheet\n",
    );
    assert!(!out.ok());
    let e = out.errors.join("\n");
    assert!(e.contains("Length") && e.contains("Mass"), "{e}");
    // A number from a formula is read in the column's unit, as a cell is.
    let out = view(
        "test.omx",
        "=sheet S\n\nWeight : Mass\n\n| Weight |\n| --- |\n| = 2 + 3 |\n\n=end sheet\n",
    );
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("Weight [kg]"), "{}", out.output);
    assert!(!out.output.contains("5kg"), "{}", out.output);
}

#[test]
fn a_column_adds_up_and_orders() {
    let (v, s, u) = quantity_parts(&pantry("Pantry.Weight.sum()"));
    near(v, 10.3075);
    near(s, 0.0002);
    assert_eq!(u, "kg");
    let (v, _, u) = quantity_parts(&pantry("Pantry.Weight.mean()"));
    near(v, 10.3075 / 4.0);
    assert_eq!(u, "kg");
    assert_eq!(pantry("Pantry.Weight.max()"), "5kg");
    let (v, s, _) = quantity_parts(&pantry("Pantry.Weight.min()"));
    near(v, 0.0075);
    near(s, 0.0002);
    assert_eq!(pantry("Pantry.Weight.median()"), "2.65kg");
    let (v, _, u) = quantity_parts(&pantry("Pantry.Weight.sum().to('g')"));
    near(v, 10307.5);
    assert_eq!(u, "g");
}

#[test]
fn a_spread_of_quantities_is_not_taken() {
    for f in ["std", "var"] {
        let e = fails_in(PANTRY, &format!("Pantry.Weight.{f}()"));
        assert!(e.contains(f) && e.contains("Mass"), "{e}");
    }
}

fn fails_in(file: &str, expr: &str) -> String {
    let out = eval_with(
        Some(("test.omx", file)),
        "<expression>",
        expr,
        Options::default(),
    );
    assert!(!out.ok(), "`{expr}` should fail but gave {}", out.output);
    out.errors.join("\n")
}

#[test]
fn a_computed_column_of_a_named_type_is_held_in_its_unit() {
    let file = "\
=sheet Boxes

Width  : Length
Height : Length
Area   : Area

| Width | Height | Area |
| ----- | ------ | ---- |
| 20cm  | 30cm   | *    |
| 2m    | 150cm  | *    |

Area := Width * Height
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("Area [m²]"), "{}", out.output);
    assert!(out.output.contains("6e-2"), "{}", out.output);
    assert!(!out.output.contains("6e-2m"), "{}", out.output);
}

#[test]
fn a_quantity_column_holds_what_it_is_given() {
    let file = "\
=sheet S

Reading : Quantity

| Reading |
| ------- |
| 5kg     |
| 300cm   |
| 9.81m.s^-2 |
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    for shown in ["5e0kg", "3e2cm", "9.81e0m.s^-2"] {
        assert!(out.output.contains(shown), "{shown} in\n{}", out.output);
    }
}

#[test]
fn a_column_without_a_type_keeps_its_units() {
    let file = "\
=sheet S

| Reading |
| ------- |
| 5kg     |
| 300g    |
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("3e2g"), "{}", out.output);
}

#[test]
fn the_names_of_the_types() {
    for name in [
        "Quantity", "Length", "Mass", "Force", "Energy", "Torque", "Pressure",
    ] {
        let file = format!("=sheet S\n\nX : {name}\n\n| X |\n| --- |\n| |\n\n=end sheet\n");
        assert!(errors(&file).is_empty(), "{name}: {:?}", errors(&file));
    }
    // A number with no dimension is a number, and a typo is not a type.
    for name in ["Dimensionless", "Mess", "quantity"] {
        let file = format!("=sheet S\n\nX : {name}\n\n| X |\n| --- |\n| 1 |\n\n=end sheet\n");
        assert!(
            errors(&file).iter().any(|e| e.contains("unknown type")),
            "{name}: {:?}",
            errors(&file)
        );
    }
}

// ---- the display unit ---------------------------------------------------------

#[test]
fn a_column_is_shown_in_the_unit_of_its_format() {
    let file = "\
=sheet S

Grams  : Mass[g]
Metres : Length[cm]

| Grams | Metres  |
| ----- | ------- |
| 5kg   | 2m      |
| 300g  | 150     |
| 5     | 3.5(2)m |
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    // Converted on entry, and a bare number is read in the column's unit.
    for shown in [
        "Grams [g]",
        "Metres [cm]",
        "5e3",
        "3e2",
        "2e2",
        "1.5e2",
        "3.50(20)e2",
    ] {
        assert!(out.output.contains(shown), "{shown} in\n{}", out.output);
    }
}

#[test]
fn the_unit_of_a_format_is_of_the_columns_dimension() {
    let e = errors("=sheet S\n\nA : Mass[m]\n\n| A |\n| --- |\n| 1 |\n\n=end sheet\n");
    assert!(
        e.iter().any(|m| m.contains("must be a unit of Mass")),
        "{e:?}"
    );
    let e = errors("=sheet S\n\nA : Mass[foo]\n\n| A |\n| --- |\n| 1 |\n\n=end sheet\n");
    assert!(e.iter().any(|m| m.contains("`foo` is not a unit")), "{e:?}");
    let e = errors("=sheet S\n\nA : Mass[]\n\n| A |\n| --- |\n| 1 |\n\n=end sheet\n");
    assert!(e.iter().any(|m| m.contains("needs a unit")), "{e:?}");
    let e = errors("=sheet S\n\nA : Mass[g;x]\n\n| A |\n| --- |\n| 1 |\n\n=end sheet\n");
    assert!(e.iter().any(|m| m.contains("'f'")), "{e:?}");
    // A unit of a `Quantity` column may be any.
    let e = errors("=sheet S\n\nA : Quantity[g]\n\n| A |\n| --- |\n| 1 |\n\n=end sheet\n");
    assert!(e.is_empty(), "{e:?}");
}

#[test]
fn a_number_format_follows_the_unit() {
    let file = "\
=sheet S

Weight : Mass[g; .1f]

| Weight |
| ------ |
| 5kg    |
| 7.5(2)g |
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("Weight [g]"), "{}", out.output);
    assert!(out.output.contains("5000.0"), "{}", out.output);
    assert!(out.output.contains("7.5(2)"), "{}", out.output);
    // `v` puts the unit back in each row.
    let down = file.replace("[g; .1f]", "[g; v.1f]");
    let out = view("test.omx", &down);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("5000.0g"), "{}", out.output);
    assert!(out.output.contains("7.5(2)g"), "{}", out.output);
    assert!(!out.output.contains("[g]"), "{}", out.output);
}

#[test]
fn a_display_unit_applies_to_a_formula_too() {
    let file = "\
=sheet S

Weight : Mass[g]

| Weight   |
| -------- |
| = 2kg + 500g |
\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("Weight [g]"), "{}", out.output);
    assert!(out.output.contains("2.5e3"), "{}", out.output);
}

#[test]
fn data_units_take_the_binary_and_si_prefixes() {
    assert_eq!(shown("4GiB + 512MiB"), "4.5e0GiB");
    assert_eq!(shown("1kB + 1KiB"), "2.024e0kB");
    assert_eq!(shown("1KiB.to('B')"), "1.024e3B");
    assert_eq!(shown("1kB.to('b')"), "8e3b");
    assert_eq!(shown("8b == 1B"), "true");
    assert_eq!(shown("1kB < 1KiB"), "true");
    // A rate over a time.
    assert_eq!(shown("10MB.s^-1 * 3s"), "3e1MB");
    assert_eq!(shown("1GiB.to('MiB') / 50MiB.s^-1"), "2.048e1s");
    assert!(fails("5B + 3m").contains("Data"));
}

#[test]
fn a_binary_scale_is_a_power_of_two() {
    assert_eq!(full("1Ki."), "1024");
    assert_eq!(full("1.5Mi."), "1572864");
    assert_eq!(full("2Gi. / 1Ki."), "2097152");
    // The decimal prefixes are as before.
    assert_eq!(full("1k."), "1000");
    // A byte is not a scale, and a scale is not a unit.
    assert_eq!(full("5B"), "5B");
}

#[test]
fn a_byte_or_a_bit_does_not_clash_with_a_base_prefix() {
    // `0b101` is a binary number; `0B` is no bytes; `5b` is five bits.
    assert_eq!(shown("0b101"), "0b101");
    assert_eq!(shown("0B"), "0e0B");
    assert_eq!(shown("5b"), "5e0b");
    assert_eq!(shown("0xB"), "0xb");
}

#[test]
fn a_column_of_data_is_held_in_its_unit() {
    let src = "=sheet D\n\nSize : Data[GiB]\n\n| Size |\n| ---- |\n| 2TiB |\n| 512MiB |\n| 4 |\n\n=end sheet\n";
    let out = view("test.omx", src);
    assert!(out.ok(), "{:?}", out.errors);
    for shown in ["Size [GiB]", "2.048e3", "5e-1"] {
        assert!(out.output.contains(shown), "{shown} in\n{}", out.output);
    }
}

#[test]
fn a_date_or_a_clock_is_moved_by_a_duration_and_not_by_a_time() {
    assert_eq!(shown("17:05:00 + PT10S"), "17:05:10");
    assert_eq!(shown("17:05:00 - PT10S"), "17:04:50");
    assert_eq!(shown("PT10S + 17:05:00"), "17:05:10");
    assert_eq!(shown("23:59:55 + PT10S"), "00:00:05");
    assert_eq!(shown("17:05:00 + PT1.5S"), "17:05:01.5");
    assert_eq!(shown("2025-01-31 + PT24H"), "2025-02-01");
    assert_eq!(shown("2025-01-31T17:05:00 + PT1H"), "2025-01-31T18:05");
    assert_eq!(shown("PT1H + PT30S"), "PT1H30S");
    assert_eq!(shown("17:05:00 + PT1H30M - PT10M"), "18:25");
    // A quantity of time is cast first.
    assert_eq!(shown("17:05:00 + (10s).Duration()"), "17:05:10");
    let said = fails("17:05:00 + 10s");
    assert!(said.contains("`.Duration()`"), "{said}");
    assert!(fails("17:05:00 + 5kg").contains("cannot apply"));
}

#[test]
fn a_distance_over_a_time_is_a_speed() {
    assert_eq!(shown("(7200km / 2h).to('m.s^-1')"), "1e3m.s^-1");
    assert_eq!(shown("(36km / PT1H.Time()).to('m.s^-1')"), "1e1m.s^-1");
    let said = fails("36km / PT1H");
    assert!(said.contains("`.Time()`"), "{said}");
}

#[test]
fn a_duration_and_a_time_are_cast_one_to_the_other() {
    // `Quantity` is not a cast of a duration; `.Time()` is.
    assert!(fails("PT90M.Quantity()").contains("cannot be applied"));
    assert_eq!(shown("PT90M.Time()"), "5.4e3s");
    assert_eq!(shown("5400s.Duration()"), "PT1H30M");
    assert_eq!(shown("PT1H + (30min).Duration()"), "PT1H30M");
    assert_eq!(shown("PT90M - PT1H"), "PT30M");
    // Two durations over each other are a number.
    assert_eq!(shown("PT1H / PT30M"), "2e0");
    // The signed colon form is a `Time`, and so is cast like one.
    assert_eq!(shown("+11:30.type()"), "Time");
    assert_eq!(shown("+11:30.Duration()"), "PT11H30M");
    assert_eq!(shown("-0:00:30.5.Duration()"), "-PT30.5S");
    assert_eq!(shown("+128:04:15.Duration()"), "P5DT8H4M15S");
    assert_eq!(shown("09:00 + (+01:30).Duration()"), "10:30");
    assert_eq!(shown("2025-03-01 - 2024-03-01"), "P365D");
    assert!(fails("+11:75").contains("below 60"));
}

#[test]
fn a_time_may_have_an_uncertainty_and_a_duration_may_not() {
    let file = "=sheet S\n\nT : Time[s; ±.1f]\nU : Time[s; ±.1f]\n\n| T | U |\n| - | - |\n| 10.5(3)s | * |\n| 1min | * |\n\nU := T + 10s\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(
        out.output.contains("10.5 ± 0.3") && out.output.contains("20.5 ± 0.3"),
        "{}",
        out.output
    );
    // An exact duration stays a whole number of microseconds.
    assert_eq!(shown("PT1M * 2"), "PT2M");
    assert!(fails("(10.5(3)s).Duration()").contains("exact"));
    assert!(fails("PT1H + 5kg").contains("cannot"));
}

#[test]
fn a_bare_number_in_a_time_column_is_in_its_unit() {
    let file = "=sheet S\n\nM : Time[min]\nH : Time[h]\nU : Time[min; ±.1f]\n\n| M | H | U |\n| - | - | - |\n| 90 | 1.5 | 2(1) |\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    // `1.5` hours is 90 minutes, and `2(1)` is 2 minutes, plus or minus 1.
    assert!(
        out.output.contains("9e1") && out.output.contains("1.5e0"),
        "{}",
        out.output
    );
}

#[test]
fn a_time_column_shows_its_unit_in_the_head_and_a_duration_column_its_form() {
    let file = "=sheet S\n\nA : Time\nB : Time[h; .2f]\nC : Time[%H:%M:%S]\nD : Duration[iso]\nE : Time[min; v.1f]\n\n| A | B | C | D | E |\n| - | - | - | - | - |\n| 5400s | 5400s | +128:04:15 | -PT30M | 139s |\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    let o = &out.output;
    assert!(o.contains("A [s]") && o.contains("5.4e3"), "{o}");
    assert!(o.contains("B [h]") && o.contains("1.50"), "{o}");
    assert!(o.contains("+128:04:15") && o.contains("-PT30M"), "{o}");
    // `v` puts the unit in each row.
    assert!(o.contains("2.3min"), "{o}");
}

// ---- angles (add-angles) ----

#[test]
fn an_angle_is_written_in_degrees_minutes_and_seconds() {
    assert_eq!(shown("45°30′30″.to('″')"), "1.6383e5″");
    assert_eq!(shown("45°30′ == 45.5°"), "true");
    assert_eq!(shown("45º30'30\" == 45°30′30″"), "true");
    assert_eq!(shown("-12°30′ + 12.5°"), "0°");
    assert_eq!(shown("90° + 1°"), "91°");
    assert_eq!(shown("1000mrad == 1rad"), "true");
}

#[test]
fn a_degree_is_not_degrees_celsius() {
    assert_eq!(shown("20°C"), "2e1°C");
    assert_eq!(shown("20°"), "20°");
    assert!(fails("20° + 20°C").contains("cannot add"));
}

#[test]
fn trigonometry_takes_an_angle() {
    assert_eq!(shown("sin(90°)"), "1e0");
    assert_eq!(shown("cos(180°)"), "-1e0");
    assert_eq!(shown("sin(30°30′) > 0.5"), "true");
    // The uncertainty goes through the slope.
    assert!(shown("cos(3.0(1)rad)").contains("-9.90(14)e-1"));
    assert!(fails("sin(5m)").contains("takes an angle"));
}

#[test]
fn an_angle_is_shown_as_degrees_minutes_seconds() {
    assert_eq!(shown("45.5°.dms()"), "45°30′0″");
    assert_eq!(shown("dms(45°30′30.25″, 2)"), "45°30′30.25″");
    assert_eq!(shown("dms(1rad)"), "57°17′45″");
    assert_eq!(shown("(-0.5°).dms()"), "-0°30′0″");
    assert!(fails("dms(5m)").contains("needs an angle"));
    assert!(fails("dms(5)").contains("needs an angle"));
}

#[test]
fn a_column_of_angles_keeps_its_unit() {
    let file = "=sheet Sights\n\nBearing : Angle[°]\nRadians : Angle\n\n| Bearing | Radians |\n| ------- | ------- |\n| 90° | * |\n| 45°30′ | * |\n| 0.5rad | * |\n\nRadians := Bearing.to('rad')\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("Bearing [°]"), "{}", out.output);
    assert!(out.output.contains("45.5"), "{}", out.output);
    assert!(out.output.contains("28.64788975654116"), "{}", out.output);
}

#[test]
fn approximately_equal_has_a_tolerance_and_equal_has_none() {
    assert_eq!(shown("0.1.Float() + 0.2.Float() == 0.3.Float()"), "false");
    assert_eq!(shown("pi * 1rad =~= 180°"), "true");
    assert_eq!(shown("sin(pi) == 0"), "false");
    assert_eq!(shown("sin(pi) =~= 0"), "true");
    assert_eq!(shown("5kg =~= 5000g"), "true");
    assert_eq!(shown("5kg =~= 5001g"), "false");
    assert_eq!(shown("0.1.Float() + 0.2.Float() =~= 0.3.Float()"), "true");
    assert_eq!(shown("1 =~= 1.0000001"), "false");
    assert_eq!(shown("(1+2i) =~= (1+2i)"), "true");
    assert!(fails("'a' =~= 'b'").contains("needs numbers"));
    assert!(fails("5kg =~= 5m").contains("cannot compare"));
}

#[test]
fn the_inverse_trig_functions_give_an_angle() {
    // The last digit of a `Float` is the platform's maths library's, so the
    // values are compared to a tolerance and the unit as it is.
    assert_eq!(shown("arcsin(0.5).unit()"), "rad");
    assert_eq!(shown("arcsin(0.5) =~= pi / 6 * 1rad"), "true");
    assert_eq!(shown("arcsin(0.5).to('°') =~= 30°"), "true");
    assert_eq!(shown("arccos(0.5) =~= 60°"), "true");
    assert_eq!(shown("arctan(1) =~= pi / 4 * 1rad"), "true");
    assert_eq!(shown("sin(arcsin(0.5)) =~= 0.5"), "true");
    assert_eq!(shown("degrees(arctan(1))"), "4.5e1");
    assert_eq!(shown("arcsin(0.5 ± 0.01)"), "5.24(12)e-1rad");
    // Beyond its real domain it is a complex number, which has no unit.
    assert_eq!(shown("re(arcsin(2)) =~= pi / 2"), "true");
    assert_eq!(shown("im(arcsin(2)) =~= 1.3169578969248166e0"), "true");
    assert!(fails("arcsin(0.5rad)").contains("no unit"));
}

#[test]
fn a_quantity_gives_its_unit_and_its_value() {
    assert_eq!(shown("5kg.unit()"), "kg");
    assert_eq!(shown("unit(9.81m.s^-2)"), "m.s^-2");
    assert_eq!(shown("5kg.value()"), "5e0");
    assert_eq!(shown("(5kg).to('g').value()"), "5e3");
    // The uncertainty is left behind.
    assert_eq!(full("(10.5(3)kg).value()"), "10.5");
    assert_eq!(full("(10.5(3)).value()"), "10.5");
    // And the uncertainty is what it left behind, in the same unit.
    assert_eq!(shown("(10.5(3)kg).uncertainty()"), "3e-1");
    assert_eq!(shown("(10.5(3)e-3kg).uncertainty()"), "3e-4");
    assert_eq!(shown("(5kg).uncertainty()"), "0e0");
    assert_eq!(shown("10.5(3).uncertainty()"), "3e-1");
    assert_eq!(shown("2.uncertainty()"), "0e0");
    assert_eq!(shown("[10.5(3), 2(1)].uncertainty()"), "[3e-1, 1e0]");
    // A plain number is its own value.
    assert_eq!(shown("3.value()"), "3");
    assert_eq!(shown("(1/3).value() * 3"), "1/1");
    // And the number is one to calculate with.
    assert_eq!(shown("(5kg).value() * 2"), "1e1");
    assert!(fails("3.unit()").contains("needs a quantity"));
    assert!(fails("'kg'.value()").contains("needs a number or a quantity"));
}

#[test]
fn the_metric_non_si_units_are_exact_multiples() {
    assert_eq!(shown("(5l).to('m^3')"), "5e-3m^3");
    assert_eq!(shown("5L"), "5e0l");
    assert_eq!(shown("(1L).to('ml')"), "1.0000000000000001e3ml");
    assert_eq!(shown("(2t).to('kg')"), "2e3kg");
    assert_eq!(shown("(1ha).to('m^2')"), "1e4m^2");
    assert_eq!(shown("(1bar).to('Pa')"), "1e5Pa");
    assert_eq!(shown("(1kcal).to('J')"), "4.184e3J");
    assert_eq!(shown("(1kWh).to('MJ')"), "3.6e0MJ");
    assert_eq!(shown("(1keV).to('eV')"), "1e3eV");
    // The electronvolt and the dalton are tiny: check them by ratio.
    assert_eq!(shown("1eV / 1.602176634e-19J"), "1e0");
    assert_eq!(
        shown("(1Da / 1.66053906892e-27kg).Float()"),
        "1.0000000000000002e0"
    );
    // `u` is the micro prefix, and shown as `μ`.
    assert_eq!(shown("5um"), "5e0μm");
    assert_eq!(shown("5um == 5µm"), "true");
    // `u` is no unit of its own.
    assert!(fails("5xyz").contains("not a number"));
    assert!(fails("5u").contains("not a number"));
}

#[test]
fn a_unit_after_a_constant_multiplies_it() {
    assert_eq!(shown("pi rad =~= 180°"), "true");
    assert_eq!(shown("pi/2 rad =~= 90°"), "true");
    assert_eq!(shown("tau rad =~= 360°"), "true");
    // The unit multiplies the whole quotient, not the 2.
    assert_eq!(shown("pi/2 rad == pi / 2 * 1rad"), "true");
    // A compound unit, with a power.
    assert_eq!(shown("tau rad.s^-1 == tau * 1rad.s^-1"), "true");
    assert_eq!(shown("2 * gn s^2 =~= 19.6133m"), "true");
    // A number then a unit still wants them together.
    for bad in ["5 kg", "10/2 kg"] {
        assert!(!eval(None, "<expression>", bad).ok(), "`{bad}`");
    }
    // A function call is not a unit, and a constant of the file wins.
    assert!(!eval(None, "<expression>", "pi min(1, 2)").ok());
}

#[test]
fn units_of_time_are_units() {
    assert_eq!(shown("90s + 1min"), "1.5e2s");
    assert_eq!(shown("(2h).to('min')"), "1.2e2min");
    assert_eq!(shown("1d.to('h')"), "2.4e1h");
    assert_eq!(shown("1wk.to('d')"), "7e0d");
    // `h` and `d` are still the prefixes before another unit.
    assert_eq!(shown("1hPa.to('Pa')"), "1e2Pa");
    assert_eq!(shown("1dm.to('cm')"), "1e1cm");
    // A call with brackets is a call, not a unit.
    assert_eq!(shown("[1min, 2min].min()"), "1e0min");
}

#[test]
fn a_result_is_the_inferred_type_and_a_column_may_declare_another() {
    // Force times Length is Energy, which a Torque column or a Quantity
    // column takes as well; the unit is the operands', or the column's.
    let file = "=sheet W\n\nF : Force[N]\nD : Length[m]\nT : Torque[N.m]\nE : Energy[kWh]\n\n\
                | F | D | T | E |\n| - | - | - | - |\n| 10N | 3m | * | * |\n\nT := F * D\nE := F * D\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("3e1"), "{}", out.output);
    // A dimension no type has is a plain quantity, and still calculates.
    assert_eq!(shown("2kg * 3m^5"), "6e0kg.m^5");
    // The error names the one inferred type, not every type of the dimension.
    assert!(
        fails("5J + 3kg").contains("Energy and Mass"),
        "{}",
        fails("5J + 3kg")
    );
}

#[test]
fn a_quantity_takes_a_power_to_four_and_a_root_to_four() {
    // Powers and roots keep the unit, whole, and the uncertainty goes through.
    assert_eq!(shown("3m ** 2"), "9e0m^2");
    assert_eq!(shown("2m ** 4"), "1.6e1m^4");
    assert_eq!(shown("9m^2 ** (1/2)"), "3e0m");
    assert_eq!(shown("8m^3 ** (1/3)"), "2e0m");
    assert_eq!(shown("16m^4 ** (1/4)"), "2e0m");
    assert_eq!(shown("sqrt(9m^2)"), "3e0m");
    let (v, s, u) = parts("4(2)m^2 ** (1/2)");
    assert_eq!((v, u.as_str()), (2.0, "m"));
    assert!((s - 0.5).abs() < 1e-9, "{s}");
    // A root the unit does not divide, or one beyond four, is refused.
    assert!(
        fails("5m ** (1/2)").contains("not divisible"),
        "{}",
        fails("5m ** (1/2)")
    );
    assert!(fails("32m^5 ** (1/5)").contains("whole power or a root"));
    // A column of a kind takes the typed result, and the checker refuses
    // a root of a kind that has none before any value is known.
    let file = "=sheet G\n\nA : Area[m^2]\nL : Length[m]\nV : Volume[m^3]\nR : Length[m]\nS : Area[m^2]\n\n\
                | A | L | V | R | S |\n| - | - | - | - | - |\n| 9m^2 | 4m | 8m^3 | * | * |\n\nR := A ** (1/2)\nS := L ** 2\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(
        out.output.contains("3e0") && out.output.contains("1.6e1"),
        "{}",
        out.output
    );
    let bad = view(
        "test.omx",
        "=sheet G\n\nL : Length[m]\nR : Length[m]\n\n| L | R |\n| - | - |\n| 4m | * |\n\nR := L ** (1/2)\n\n=end sheet\n",
    );
    assert!(
        bad.errors.join("\n").contains("no root of 2"),
        "{:?}",
        bad.errors
    );
}

#[test]
fn a_duration_compares_with_a_duration_and_a_time_with_a_time() {
    assert_eq!(shown("PT90M > PT1H"), "true");
    assert_eq!(shown("PT90M == PT1H30M"), "true");
    assert_eq!(shown("90min > 1h"), "true");
    assert_eq!(shown("PT90M.Time() == 5400s"), "true");
    assert_eq!(shown("PT90M.Time() =~= 1.5h"), "true");
    // A duration is not compared with a time until one is cast.
    assert!(fails("PT90M > 1h").contains("cannot compare"));
    assert!(fails("PT90M > 5kg").contains("cannot compare"));
    // As a column test, which is what a filter is.
    let file = "=sheet L\n\nTook : Time[h; .2f]\nSlow : Boolean\n\n| Took | Slow |\n| - | - |\n| 30min | * |\n| 90min | * |\n| 2h | * |\n\nSlow := Took > 1h\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert_eq!(out.output.matches("true").count(), 2, "{}", out.output);
}

#[test]
fn durations_total_and_run() {
    assert_eq!(shown("PT1H30M.total_minutes()"), "90.0");
    assert_eq!(shown("PT36H.total_days()"), "1.5");
    assert_eq!(shown("PT90S.total_seconds()"), "90.0");
    assert_eq!(
        shown("[PT1H, PT30M, PT10M].cum_sum()"),
        "[PT1H, PT1H30M, PT1H40M]"
    );
    assert_eq!(shown("[PT1H, PT30M].sum()"), "PT1H30M");
    // A running total of a column in another unit shows in the column's.
    let file = "=sheet L\n\nTook : Time[min]\nSoFar : Time[min]\n\n| Took | SoFar |\n| - | - |\n| 30min | * |\n| 45min | * |\n\nSoFar := Took.cum_sum()\n\n=end sheet\n";
    let out = view("test.omx", file);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(
        out.output.contains("3e1") && out.output.contains("7.5e1"),
        "{}",
        out.output
    );
}

#[test]
fn a_level_is_added_and_converted() {
    assert_eq!(shown("3dB + 3dB"), "6e0dB");
    assert_eq!(shown("(5dB).to('Bel')"), "5e-1Bel");
    assert_eq!(shown("1.5Bel + 5dB"), "2e0Bel");
    assert_eq!(shown("(5dB).type()"), "Level");
    // `B` is the byte, and the byte takes no prefix below kilo.
    assert_eq!(shown("(1kB).to('B')"), "1e3B");
    assert!(fails("5mB").contains("unit"));
}

#[test]
fn a_ratio_is_a_level_and_back() {
    assert_eq!(shown("100.dB()"), "2e1dB");
    assert_eq!(shown("100.Bel()"), "2e0Bel");
    assert_eq!(shown("10.dB('amplitude')"), "2e1dB");
    assert_eq!(shown("20dB.ratio()"), "1e2");
    assert_eq!(shown("20dB.ratio('amplitude')"), "1e1");
    assert_eq!(shown("2Bel.ratio()"), "1e2");
    assert!(fails("0.dB()").contains("above zero"));
    assert!(fails("5.ratio()").contains("needs a level"));
    assert!(fails("5m.dB()").contains("needs a ratio"));
    assert!(fails("10.dB('volts')").contains("'power' or 'amplitude'"));
}
