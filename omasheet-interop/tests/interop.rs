// Copyright (c) 2026 Stephen Roe

//! The scenarios of the `csv-interop` and `xlsx-interop` specs.

use calamine::{Data, Reader, open_workbook_auto_from_rs};
use omasheet_engine::Options;
use omasheet_engine::omx::date::MICROS;
use omasheet_interop::{Datum, Exported, csv, json, parquet, xlsx};
use rust_xlsxwriter::{Format, Formula, Workbook};
use std::io::Cursor;

const BUDGET: &str = "\
const TaxRate = 20%

=sheet Sales

Month | Revenue | Cost | Profit | Share
Jan   | 10000   | 6000 | *      | *
Feb   | 12000   | 7000 | *      | *

Profit := Revenue - Cost
Share  := Profit / 3
\n=end sheet\n
=sheet Summary

Item    | Value
Revenue | = Sales.Revenue.sum()
\n=end sheet\n";

fn options() -> Options {
    Options {
        now: Some(1_750_000_000 * MICROS),
        ..Options::default()
    }
}

/// The options for a file read from `dir`, where a `view` finds the
/// Parquet it reads beside it. Exporting one without this cannot find its
/// rows, and says so rather than writing a sheet with none.
fn options_beside(dir: &str) -> Options {
    Options {
        base: Some(std::path::PathBuf::from(dir)),
        ..options()
    }
}

fn csv_of(text: &str, sheet: Option<&str>) -> Exported {
    csv::export("file.omx", text, sheet, options()).expect("the file exports")
}

fn text_of(exported: &Exported, file: usize) -> String {
    String::from_utf8(exported.files[file].bytes.clone()).unwrap()
}

/// The value of `expr` over a file, as `omasheet eval --exact` prints it.
fn eval(file: &str, expr: &str) -> String {
    let options = Options {
        exact: true,
        ..options()
    };
    let out = omasheet_engine::eval_with(Some(("file.omx", file)), "<expr>", expr, options);
    assert!(out.ok(), "{:?}\n{file}", out.errors);
    out.output.trim().to_string()
}

fn lints(source: &str) {
    let out = omasheet_engine::lint("imported.omx", source);
    assert!(out.ok(), "{}\n{source}", out.errors.join("\n"));
}

// ---- CSV export ----------------------------------------------------------

#[test]
fn csv_writes_a_file_for_each_sheet() {
    let out = csv_of(BUDGET, None);
    let sheets: Vec<_> = out.files.iter().map(|f| f.sheet.as_deref()).collect();
    assert_eq!(sheets, [Some("Sales"), Some("Summary")]);
    assert_eq!(text_of(&out, 1), "Item,Value\nRevenue,22000\n");
}

#[test]
fn csv_of_one_sheet_has_values_for_computed_columns() {
    let out = csv_of(BUDGET, Some("Sales"));
    assert_eq!(out.files.len(), 1);
    assert_eq!(out.files[0].sheet, None);
    assert_eq!(
        text_of(&out, 0),
        "Month,Revenue,Cost,Profit,Share\n\
         Jan,10000,6000,4000,4000/3\n\
         Feb,12000,7000,5000,5000/3\n"
    );
    assert!(out.notices.is_empty(), "{:?}", out.notices);
}

#[test]
fn csv_keeps_exact_what_ends() {
    let file = "=sheet T\n\nA\n19.99\n= 2 ** 100\n= 1/3\n= 1/1024\n\n=end sheet\n";
    let out = csv_of(file, None);
    assert_eq!(
        text_of(&out, 0),
        "A\n19.99\n1267650600228229401496703205376\n0.333333333333333333\n0.0009765625\n"
    );
    // Nothing is rounded to write it: a decimal holds every digit there
    // is of it, so there is nothing to report.
    assert!(out.notices.is_empty(), "{:?}", out.notices);
}

#[test]
fn csv_keeps_percentages() {
    let file = "=sheet T\n\nB : Percent\n\nA | B\n20% | = (2/5).Percent()\n12.5% | = (1/3).Percent()\n\n=end sheet\n";
    let out = csv_of(file, None);
    let text = text_of(&out, 0);
    assert!(
        text.starts_with("A,B\n20%,40%\n12.5%,33.3333333333333333%"),
        "{text}"
    );
    assert!(out.notices.is_empty(), "{:?}", out.notices);
    // And reads them back as percentages.
    let back = csv::import("t", text.as_bytes()).unwrap();
    lints(&back.source);
    assert_eq!(eval(&back.source, "t.A.sum()"), "32.5%");
}

#[test]
fn xlsx_writes_a_percentage_as_its_number() {
    let file = "=sheet T\n\nA | B\n25% | 0.5\n\n=end sheet\n";
    let out = xlsx::export("t.omx", file, None, options()).unwrap();
    let rows = cells(&out.files[0].bytes, "T");
    assert_eq!(rows[1][0], Data::Float(0.25));
    assert!(out.notices.is_empty(), "{:?}", out.notices);
}

#[test]
fn csv_writes_money_as_numbers_with_its_unit_in_the_head() {
    let file = "=sheet T\n\nPrice : Currency[EUR; $]\nWeight : Mass[g]\n\nItem | Price | Weight\ntea | €4.5 | 2kg\nmug | 8 | 300g\n\n=end sheet\n";
    let out = csv_of(file, None);
    let text = text_of(&out, 0);
    assert_eq!(
        text,
        "Item,Price [EUR],Weight [g]\ntea,4.5,2000\nmug,8,300\n"
    );
}

#[test]
fn xlsx_writes_money_as_numbers_a_workbook_can_add() {
    let file = "=sheet T\n\nPrice : Currency[EUR; $]\nSwiss : Currency[CHF]\n\nItem | Price | Swiss\ntea | €4.5 | 3CHF\nmug | 8 | 7.25CHF\n\n=end sheet\n";
    let out = xlsx::export("t.omx", file, None, options()).unwrap();
    let rows = cells(&out.files[0].bytes, "T");
    assert_eq!(rows[1][1], Data::Float(4.5));
    assert_eq!(rows[2][1], Data::Float(8.0));
    assert_eq!(rows[2][2], Data::Float(7.25));
    // Not written as text, so nothing is said of it.
    assert!(
        !out.notices.iter().any(|n| n.contains("as text")),
        "{:?}",
        out.notices
    );
}

#[test]
fn xlsx_writes_an_uncertain_value_as_its_value() {
    let file = "=sheet T\n\nLength : Scientific\n\nLength\n10 ± 0.1\n11.2(4)\n\n=end sheet\n";
    let out = xlsx::export("t.omx", file, None, options()).unwrap();
    let rows = cells(&out.files[0].bytes, "T");
    // One column, and the values alone.
    assert_eq!(rows[0].len(), 1);
    assert_eq!(rows[1][0], Data::Float(10.0));
    assert_eq!(rows[2][0], Data::Float(11.2));
    assert!(
        out.notices
            .iter()
            .any(|n| n.contains("uncertainties were dropped")),
        "{:?}",
        out.notices
    );
}

#[test]
fn csv_quotes_as_rfc_4180() {
    let file = "=sheet T\n\nWho : String\n\nWho\n\"Smith, J \\\"Jay\\\"\"\n\n=end sheet\n";
    assert_eq!(
        text_of(&csv_of(file, None), 0),
        "Who\n\"Smith, J \"\"Jay\"\"\"\n"
    );
}

#[test]
fn csv_leaves_a_failed_cell_empty_and_says_so() {
    let file = "=sheet T\n\nA | B\n1 | = Inf.Int()\n\n=end sheet\n";
    let out = csv_of(file, None);
    assert_eq!(text_of(&out, 0), "A,B\n1,\n");
    assert_eq!(
        out.notices,
        ["cells that could not be calculated were left empty: T.B"]
    );
}

#[test]
fn a_file_that_does_not_compile_is_not_exported() {
    let errors = csv::export(
        "bad.omx",
        "=sheet T\n\nA\n= Nope\n\n=end sheet\n",
        None,
        options(),
    )
    .unwrap_err();
    assert!(errors[0].starts_with("bad.omx:4:3: error:"), "{errors:?}");
    let errors = csv::export("s.omx", BUDGET, Some("Costs"), options()).unwrap_err();
    assert!(errors[0].contains("no sheet `Costs`"), "{errors:?}");
}

// ---- CSV import ----------------------------------------------------------

#[test]
fn csv_imports_a_sheet_named_after_the_file() {
    let out = csv::import("sales", b"Month,Revenue,Cost\nJan,100,60.5\nFeb,120,\n").unwrap();
    assert_eq!(
        out.source,
        "=sheet sales\n\nRevenue : Integer[general]\nCost    : Decimal[general]\n\n| Month | Revenue | Cost |\n| ----- | ------- | ---- |\n| Jan   | 100     | 60.5 |\n| Feb   | 120     |      |\n\n=end sheet\n"
    );
    assert!(out.notices.is_empty(), "{:?}", out.notices);
    lints(&out.source);
    assert_eq!(eval(&out.source, "sales.Revenue.sum()"), "220");
}

#[test]
fn csv_reads_every_digit() {
    let out = csv::import("t", b"A\n19.99\n0.12345678901234567890123\n").unwrap();
    // Every digit is read and kept: more than a `Decimal` has places for,
    // 23 of them are the exact `Fraction`, and multiplying out brings them back.
    // The cell that fits stays a `Decimal`.
    assert_eq!(eval(&out.source, "t[A; 0].type()"), "Decimal");
    assert_eq!(
        eval(&out.source, "t[A; 1] * 1000000000000000"),
        "12345678901234567890123/100000000"
    );
}

#[test]
fn csv_text_that_looks_like_a_formula_stays_text() {
    let out = csv::import("t", b"A,B\n=SUM(A1:A3),x\n").unwrap();
    lints(&out.source);
    assert_eq!(eval(&out.source, "t[A; 0]"), "=SUM(A1:A3)");
}

#[test]
fn csv_types_its_columns() {
    let data = "\u{feff}When,Ok,Mixed,At\n2025-01-31,true,12,09:30\n2025-02-01,false,n/a,17:05\n";
    let out = csv::import("log", data.as_bytes()).unwrap();
    assert!(
        out.source
            .contains("\n\nWhen : Date\nOk   : Boolean\nAt   : Clock\n\n"),
        "{}",
        out.source
    );
    assert_eq!(
        out.notices,
        ["`log.Mixed` holds values of more than one type, and has no type of its own"]
    );
    lints(&out.source);
    // Each cell of a mixed column is what it reads as.
    assert_eq!(eval(&out.source, "log[Mixed; 0] + 1"), "13");
    assert_eq!(eval(&out.source, "log[Mixed; 1]"), "n/a");
    assert_eq!(eval(&out.source, "log.When.max() - log.When.min()"), "P1D");
}

#[test]
fn csv_makes_names_identifiers() {
    let out = csv::import("2024 sales", b"Unit Price,Unit Price,,in\n1,2,3,4\n").unwrap();
    assert!(
        out.source.starts_with("=sheet _2024Sales\n"),
        "{}",
        out.source
    );
    assert!(
        out.source
            .contains("| UnitPrice | UnitPrice_2 | Column3 | in_ |\n"),
        "{}",
        out.source
    );
    assert_eq!(
        out.notices,
        [
            "`2024 sales` was renamed `_2024Sales`",
            "`Unit Price` was renamed `UnitPrice`",
            "`Unit Price` was renamed `UnitPrice_2`",
            "a column with no name was named `Column3`",
            "`in` was renamed `in_`",
        ]
    );
    lints(&out.source);
}

#[test]
fn csv_awkward_text_survives() {
    let data = "Note\na|b\n\"say \"\"hi\"\"\"\n# not a comment\n=sheet Sales\n---\n padded \n\"two\nlines\"\n=end sheet\n";
    let out = csv::import("t", data.as_bytes()).unwrap();
    lints(&out.source);
    let again = csv_of(&out.source, None);
    assert_eq!(text_of(&again, 0), data);
}

#[test]
fn csv_round_trips_the_examples() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "omx") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let first =
            csv::export("file.omx", &text, None, options_beside(dir)).expect("the file exports");
        for file in 0..first.files.len() {
            let name = first.files[file].sheet.as_deref().unwrap_or("T");
            let imported = csv::import(name, &first.files[file].bytes).unwrap();
            lints(&imported.source);
            let second = csv_of(&imported.source, None);
            let fields = |text: &str| -> Vec<String> {
                let mut reader = ::csv::ReaderBuilder::new()
                    .has_headers(false)
                    .from_reader(text.as_bytes());
                let records = reader.records().map(|r| r.unwrap());
                records
                    .flat_map(|r| r.iter().map(String::from).collect::<Vec<_>>())
                    .collect()
            };
            // CSV holds no types, so text that reads as a number is one once
            // it has been through: `1/3`, `20%` and `1.5e3` come back as
            // `0.3333333333333333`, `0.2` and `1500`. Everything else comes
            // back as it went.
            let (was, now) = (fields(&text_of(&first, file)), fields(&text_of(&second, 0)));
            assert_eq!(was.len(), now.len(), "{} sheet {name}", path.display());
            for (a, b) in was.iter().zip(&now) {
                assert!(
                    a == b || matches!(Datum::read(a), Datum::Lit(..)),
                    "{} sheet {name}: `{a}` came back `{b}`\n{}",
                    path.display(),
                    imported.source
                );
            }
            // And a second trip changes nothing.
            let again = csv::import(name, &second.files[0].bytes).unwrap();
            assert_eq!(
                text_of(&csv_of(&again.source, None), 0),
                text_of(&second, 0),
                "{} sheet {name}",
                path.display()
            );
            seen += 1;
        }
    }
    assert!(seen > 5, "only {seen} sheets");
}

// ---- XLSX ----------------------------------------------------------------

fn cells(bytes: &[u8], worksheet: &str) -> Vec<Vec<Data>> {
    let mut book = open_workbook_auto_from_rs(Cursor::new(bytes)).unwrap();
    let range = book.worksheet_range(worksheet).unwrap();
    range.rows().map(|r| r.to_vec()).collect()
}

#[test]
fn xlsx_has_a_worksheet_for_each_sheet() {
    let out = xlsx::export("budget.omx", BUDGET, None, options()).unwrap();
    assert_eq!(out.files.len(), 1);
    let bytes = &out.files[0].bytes;
    let book = open_workbook_auto_from_rs(Cursor::new(bytes)).unwrap();
    assert_eq!(book.sheet_names(), ["Sales", "Summary"]);
    let sales = cells(bytes, "Sales");
    assert_eq!(sales[0][3], Data::String("Profit".into()));
    assert_eq!(sales[1][0], Data::String("Jan".into()));
    assert_eq!(sales[1][3], Data::Float(4000.0));
    assert_eq!(
        out.notices,
        [
            "constants are not exported: TaxRate",
            "5 formulas written",
            "exact rationals were written as floating point: Sales.Share",
        ]
    );
}

/// The formulas of a worksheet, by cell: `B2` and what is written there.
fn formulas(bytes: &[u8], worksheet: &str) -> Vec<(String, String)> {
    let mut book = open_workbook_auto_from_rs(Cursor::new(bytes)).unwrap();
    let found = book.worksheet_formula(worksheet).unwrap();
    let (top, left) = found.start().unwrap_or((0, 0));
    found
        .used_cells()
        .filter(|(_, _, f)| !f.is_empty())
        .map(|(r, c, f)| {
            let column = (b'A' + (c as u32 + left) as u8) as char;
            (format!("{column}{}", r as u32 + top + 1), f.clone())
        })
        .collect()
}

fn formula_at(bytes: &[u8], worksheet: &str, cell: &str) -> String {
    let all = formulas(bytes, worksheet);
    let found = all.iter().find(|(at, _)| at == cell);
    found.map_or(String::new(), |(_, f)| f.clone())
}

#[test]
fn xlsx_writes_formulas() {
    let out = xlsx::export("budget.omx", BUDGET, None, options()).unwrap();
    let bytes = &out.files[0].bytes;
    // A computed column is written on each row, for that row.
    assert_eq!(formula_at(bytes, "Sales", "D2"), "B2-C2");
    assert_eq!(formula_at(bytes, "Sales", "D3"), "B3-C3");
    assert_eq!(formula_at(bytes, "Sales", "E3"), "D3/3");
    // A cell that is not a formula holds its value alone.
    assert_eq!(formula_at(bytes, "Sales", "B2"), "");
    // Another sheet is another worksheet, and a whole column is all its rows.
    assert_eq!(formula_at(bytes, "Summary", "B2"), "SUM('Sales'!$B$2:$B$3)");
    // The value is there too, for a reader that does not work it out.
    assert_eq!(cells(bytes, "Sales")[1][3], Data::Float(4000.0));
    assert_eq!(cells(bytes, "Summary")[1][1], Data::Float(22000.0));
}

#[test]
fn xlsx_formulas_read_rows_and_sheets() {
    let file = "\
const Rate = 20%

=sheet Rates

Code | Fee
a    | 5
b    | 7.5
\n=end sheet\n
=sheet T

On : Date
At : Clock

Code | On         | At    | N  | Prev | Run | Fee | Net | First | Next | Late | Hits | Paid | Odd
a    | 2025-01-31 | 09:00 | 10 | *    | *   | *   | *   | *     | *    | *    | *    | *    | *
b    | 2025-02-01 | 17:30 | 20 | *    | *   | *   | *   | *     | *    | *    | *    | *    | *
c    | 2025-02-03 | 08:15 | 30 | *    | *   | *   | *   | *     | *    | *    | *    | *    | *

Prev  := [N; *-1] // 0
Run   := sum([N; 0..*])
Fee   := Rates[Fee; Code == T[Code; *]] // 1
Net   := N * (1 - Rate) + Fee
First := [N; 0] + [N; -1]
Next  := On + 7
Late  := At - 09:00
Hits  := len(Rates[; Code == T[Code; *]])
Paid  := sum(Rates[Fee; Code == T[Code; *]])
Odd   := [N; *] in [10, 30]
\n=end sheet\n";
    let out = xlsx::export("t.omx", file, None, options()).unwrap();
    let bytes = &out.files[0].bytes;
    let at = |cell: &str| formula_at(bytes, "T", cell);
    // The row before the first is nothing, so `//` gives what it falls back to.
    assert_eq!(at("E2"), "0");
    assert_eq!(at("E3"), "IF(ISBLANK(D2),0,D2)");
    // A range from a fixed row to this one.
    assert_eq!(at("F4"), "SUM($D$2:D4)");
    // A row found by a condition, and what to give when there is none.
    assert_eq!(
        at("G2"),
        "IFERROR(INDEX('Rates'!$B$2:$B$3,MATCH(A2,'Rates'!$A$2:$A$3,0)),1)"
    );
    // A constant is written as what it is.
    assert_eq!(at("H2"), "D2*(1-0.2)+G2");
    // Rows by number, from the start and from the end.
    assert_eq!(at("I3"), "$D$2+$D$4");
    // A workbook counts dates in days, as a file does, and times and the
    // durations between them in days too.
    assert_eq!(at("J2"), "B2+7");
    assert_eq!(at("K3"), "C3-TIME(9,0,0)");
    let took = &cells(bytes, "T")[2][10];
    assert!(
        matches!(took, Data::DateTime(t) if t.is_duration() && t.as_f64() == 30_600.0 / 86_400.0),
        "{took:?}"
    );
    assert_eq!(at("L2"), "COUNTIFS('Rates'!$A$2:$A$3,A2)");
    assert_eq!(at("M2"), "SUMIFS('Rates'!$B$2:$B$3,'Rates'!$A$2:$A$3,A2)");
    // What a workbook cannot say is written as its value, and reported.
    assert_eq!(at("N2"), "");
    assert_eq!(cells(bytes, "T")[1][13], Data::Bool(true));
    assert!(
        out.notices.contains(
            &"values were written in place of formulas that use `in` or a range: T.Odd".to_string()
        ),
        "{:?}",
        out.notices
    );

    // A sheet exported alone cannot read another: its values are written.
    let alone = xlsx::export("t.omx", file, Some("T"), options()).unwrap();
    assert_eq!(formula_at(&alone.files[0].bytes, "T", "G2"), "");
    assert_eq!(formula_at(&alone.files[0].bytes, "T", "J2"), "B2+7");
    assert!(
        alone.notices.iter().any(|n| n.starts_with(
            "values were written in place of formulas that read a sheet that is not exported: T.Fee"
        )),
        "{:?}",
        alone.notices
    );
}

#[test]
fn xlsx_writes_a_number_past_a_double_in_full_as_text() {
    // A workbook holds its numbers as doubles, and a number whose point
    // sits past where a double reaches is no double at all. Rather than
    // put an infinity in the cell, the write spells the exact number out:
    // a whole number in its digits, a fraction as `n/d`. Neither is
    // rounded to the nearest double, which would be infinity or zero.
    let file = "=sheet T\n\nA | B | C\n= 10**1000 | = 1/10**2000 | 2.5\n\n=end sheet\n";
    let out = xlsx::export("t.omx", file, None, options()).unwrap();
    let rows = cells(&out.files[0].bytes, "T");
    assert_eq!(rows[1][0], Data::String(format!("1{}", "0".repeat(1000))));
    assert_eq!(rows[1][1], Data::String(format!("1/1{}", "0".repeat(2000))));
    assert_eq!(rows[1][2], Data::Float(2.5));
    assert!(
        out.notices.contains(
            &"values a workbook has no type for were written as text: T.A, T.B".to_string()
        ),
        "{:?}",
        out.notices
    );
}

#[test]
fn xlsx_writes_one_third_as_the_nearest_double() {
    let file = "=sheet T\n\nA | B | C | D\n= 1/3 | 0.5 | true | 2025-01-31\n\n=end sheet\n";
    let out = xlsx::export("t.omx", file, None, options()).unwrap();
    let rows = cells(&out.files[0].bytes, "T");
    assert_eq!(rows[1][0], Data::Float(1.0 / 3.0));
    assert_eq!(rows[1][1], Data::Float(0.5));
    assert_eq!(rows[1][2], Data::Bool(true));
    assert!(
        matches!(&rows[1][3], Data::DateTime(t) if t.as_f64() == 45_688.0),
        "{:?}",
        rows[1][3]
    );
    assert_eq!(
        out.notices,
        [
            "1 formula written",
            "exact rationals were written as floating point: T.A"
        ]
    );
}

fn workbook() -> Vec<u8> {
    let mut book = Workbook::new();
    let date = Format::new().set_num_format("yyyy-mm-dd");
    let stamp = Format::new().set_num_format("yyyy-mm-dd hh:mm");
    let sales = book.add_worksheet();
    sales.set_name("Sales").unwrap();
    for (c, name) in ["Month", "Revenue", "Unit Cost", "Closed", "Total"]
        .iter()
        .enumerate()
    {
        sales.write_string(0, c as u16, *name).unwrap();
    }
    sales.write_string(1, 0, "Jan").unwrap();
    sales.write_number(1, 1, 19.99).unwrap();
    sales.write_number(1, 2, 6000.0).unwrap();
    sales
        .write_number_with_format(1, 3, 45_688.0, &date)
        .unwrap();
    sales
        .write_formula(1, 4, Formula::new("=B2+C2").set_result("6019.99"))
        .unwrap();
    sales.write_string(2, 0, "Feb").unwrap();
    sales.write_number(2, 1, 0.1).unwrap();
    // A workbook takes the empty cell for nothing, and OMX leaves it empty.
    sales
        .write_formula(2, 4, Formula::new("=B3+C3").set_result("0.1"))
        .unwrap();
    sales
        .write_number_with_format(2, 3, 45_689.5, &stamp)
        .unwrap();
    book.add_worksheet().set_name("Blank").unwrap();
    let people = book.add_worksheet();
    people.set_name("Customers").unwrap();
    people.write_string(0, 0, "Name").unwrap();
    people.write_string(1, 0, "42").unwrap();
    people.write_boolean(1, 1, true).unwrap();
    book.save_to_buffer().unwrap()
}

#[test]
fn xlsx_imports_a_sheet_for_each_worksheet() {
    let out = xlsx::import(&workbook(), options()).unwrap();
    assert_eq!(
        out.source,
        "=sheet Sales\n\nRevenue  : Decimal[general]\nUnitCost : Integer[general]\nClosed   : Datetime\n\n| Month | Revenue | UnitCost | Closed           | Total                |\n| ----- | ------- | -------- | ---------------- | -------------------- |\n| Jan   | 19.99   | 6000     | 2025-01-31T00:00 | = Revenue + UnitCost |\n| Feb   | 0.1     |          | 2025-02-01T12:00 | 0.1                  |\n\n=end sheet\n\n=sheet Customers\n\nColumn2 : Boolean\n\n| Name | Column2 |\n| ---- | ------- |\n| \"42\" | true    |\n\n=end sheet\n"
    );
    assert_eq!(
        out.notices,
        [
            "worksheet `Blank` is empty and was left out",
            "`Unit Cost` was renamed `UnitCost`",
            "a column with no name was named `Column2`",
            "worksheet `Sales`: 1 formula was translated",
            "worksheet `Sales`: values were imported in place of formulas, as its translation \
             gives another value than the workbook holds: E3",
        ]
    );
    assert_eq!(eval(&out.source, "Sales[Total; 0]"), "6019.99");
    lints(&out.source);
    assert_eq!(eval(&out.source, "Sales[Revenue; 0] * 100"), "1999");
    assert_eq!(eval(&out.source, "Sales[Revenue; 1] * 10"), "1");
    assert!(!out.source.contains("B2"));
}

/// A workbook with formulas: a column filled down, a running total, a
/// total under the rows, and a worksheet that reads another.
fn ledger() -> Vec<u8> {
    let mut book = Workbook::new();
    let sales = book.add_worksheet();
    sales.set_name("Sales").unwrap();
    let headers = [
        "Month", "Revenue", "Cost", "Profit", "Running", "Margin", "Note",
    ];
    for (c, name) in headers.iter().enumerate() {
        sales.write_string(0, c as u16, *name).unwrap();
    }
    let rows = [
        ("Jan", 10_000.0_f64, 6_000.0_f64),
        ("Feb", 12_000.0, 7_000.0),
        ("Mar", 13_200.0, 7_500.0),
    ];
    let mut running = 0.0;
    for (i, (month, revenue, cost)) in rows.iter().enumerate() {
        let (r, n) = (i as u32 + 1, i + 2);
        running += revenue - cost;
        let formula = |f: String, result: String| Formula::new(f).set_result(result);
        sales.write_string(r, 0, *month).unwrap();
        sales.write_number(r, 1, *revenue).unwrap();
        sales.write_number(r, 2, *cost).unwrap();
        sales
            .write_formula(
                r,
                3,
                formula(format!("=B{n}-C{n}"), (revenue - cost).to_string()),
            )
            .unwrap();
        sales
            .write_formula(
                r,
                4,
                formula(format!("=SUM(D$2:D{n})"), running.to_string()),
            )
            .unwrap();
        let margin = (revenue - cost) / revenue;
        sales
            .write_formula(
                r,
                5,
                formula(
                    format!("=ROUND(D{n}/B{n},4)"),
                    ((margin * 1e4).round() / 1e4).to_string(),
                ),
            )
            .unwrap();
        sales
            .write_formula(r, 6, formula(format!("=A{n}&\"!\""), format!("{month}!")))
            .unwrap();
    }
    let summary = book.add_worksheet();
    summary.set_name("Year End").unwrap();
    summary.write_string(0, 0, "Item").unwrap();
    summary.write_string(0, 1, "Value").unwrap();
    let lines = [
        ("Revenue", "=SUM(Sales!B2:B4)", "35200"),
        ("Profit", "=SUM(Sales!D:D)", "14700"),
        ("Best", "=MAX(Sales!D2:D4)", "5700"),
        ("First two", "=Sales!D2+Sales!D3", "9000"),
        ("Share", "=B3/B2", "0.4176136363636364"),
        ("Good", "=IF(B3>10000,\"yes\",\"no\")", "yes"),
        ("Looked up", "=VLOOKUP(\"Feb\",Sales!A2:D4,4,FALSE)", "5000"),
        ("Wrong", "=B2*2", "1"),
    ];
    for (i, (item, formula, result)) in lines.iter().enumerate() {
        summary.write_string(i as u32 + 1, 0, *item).unwrap();
        summary
            .write_formula(i as u32 + 1, 1, Formula::new(*formula).set_result(*result))
            .unwrap();
    }
    book.save_to_buffer().unwrap()
}

#[test]
fn xlsx_round_to_a_number_of_places() {
    let file = "\
=sheet T

X     | Cents | Whole | Hundreds
1.005 | *     | *     | *
-1250 | *     | *     | *

Cents    := round(X, 2)
Whole    := round(X)
Hundreds := round(X / 100) * 100
\n=end sheet\n";
    let out = xlsx::export("t.omx", file, None, options()).unwrap();
    let bytes = &out.files[0].bytes;
    let at = |cell: &str| formula_at(bytes, "T", cell);
    // A count of places goes out as the count it is.
    assert_eq!(at("B2"), "ROUND(A2,2)");
    assert_eq!(at("C2"), "ROUND(A2,0)");
    // The nearest hundred is arithmetic in OMX, and goes out as arithmetic.
    assert!(at("D2").starts_with("ROUND(A2/100,0)*"), "{}", at("D2"));
    // And back again.
    let back = xlsx::import(bytes, options()).unwrap().source;
    assert!(back.contains("round(X, 2)"), "{back}");
}

#[test]
fn xlsx_imports_formulas() {
    let out = xlsx::import(&ledger(), options()).unwrap();
    assert_eq!(
        out.source,
        "=sheet Sales\n\nRevenue : Integer[general]\nCost    : Integer[general]\n\n| Month | Revenue | Cost | Profit | Running | Margin | Note |\n| ----- | ------- | ---- | ------ | ------- | ------ | ---- |\n| Jan   | 10000   | 6000 | *      | *       | *      | Jan! |\n| Feb   | 12000   | 7000 | *      | *       | *      | Feb! |\n| Mar   | 13200   | 7500 | *      | *       | *      | Mar! |\n\nProfit  := Revenue - Cost\nRunning := [Profit; 0..*].sum()\nMargin  := round(Profit / Revenue, 4)\n\n=end sheet\n\n=sheet YearEnd\n\n| Item      | Value                                          |\n| --------- | ---------------------------------------------- |\n| Revenue   | = Sales.Revenue.sum()                          |\n| Profit    | = Sales.Profit.sum()                           |\n| Best      | = Sales.Profit.max()                           |\n| First two | = Sales[Profit; 0] + Sales[Profit; 1]          |\n| Share     | = [Value; *-3] / [Value; *-4]                  |\n| Good      | = if [Value; *-4] > 10000 then 'yes' else 'no' |\n| Looked up | 5000                                           |\n| Wrong     | 1                                              |\n\n=end sheet\n"
    );
    assert_eq!(
        out.notices,
        [
            "`Year End` was renamed `YearEnd`",
            "worksheet `Sales`: 9 formulas were translated",
            "worksheet `Sales`: values were imported in place of formulas, as it joins text \
             with `&`: G2, G3, G4",
            "worksheet `Year End`: 6 formulas were translated",
            "worksheet `Year End`: values were imported in place of formulas, as `VLOOKUP` has \
             no equivalent: B8",
            "worksheet `Year End`: values were imported in place of formulas, as its \
             translation gives another value than the workbook holds: B9",
        ]
    );
    lints(&out.source);
    // The file works out what the workbook held.
    assert_eq!(eval(&out.source, "Sales.Running"), "[4000, 9000, 14700]");
    assert_eq!(
        eval(&out.source, "Sales.Margin"),
        "[2/5, 4167/10000, 2159/5000]"
    );
    assert_eq!(eval(&out.source, "YearEnd[Value; 4]"), "147/352");
    assert_eq!(eval(&out.source, "YearEnd[Value; 5]"), "yes");
}

#[test]
fn xlsx_writes_a_complex_as_text_and_says_so() {
    let text = "=sheet T\n\nZ : Complex\n\nZ\n3+4i\n2+0i\n\n=end sheet\n";
    let out = xlsx::export("t.omx", text, None, options()).unwrap();
    assert!(!out.notices.is_empty(), "a workbook has no complex cell");
    let back = xlsx::import(&out.files[0].bytes, options()).unwrap();
    assert!(back.source.contains("3+4i"), "{}", back.source);
}

#[test]
fn xlsx_round_trips_values() {
    let out = xlsx::export("budget.omx", BUDGET, None, options()).unwrap();
    let back = xlsx::import(&out.files[0].bytes, options()).unwrap();
    lints(&back.source);
    assert_eq!(eval(&back.source, "Sales.Profit.sum()"), "9000");
    assert_eq!(eval(&back.source, "Summary[Value; 0]"), "22000");
}

#[test]
fn not_a_workbook() {
    assert!(
        xlsx::import(b"hello", options())
            .unwrap_err()
            .starts_with("it is not a workbook")
    );
    assert_eq!(csv::import("t", b"").unwrap_err(), "it has no header row");
}

// ---- JSON ------------------------------------------------------------------

const KINDS: &str = "\
=sheet T

N : Float
F : Decimal

Name | Count | Price | Rate | N    | F   | On    | Day        | At    | Gap | Bad
a    | 7     | 19.99 | 20%  | 1e20 | 0.3333333333 | true  | 2025-01-31 | 09:30 |     | = Inf.Int()
\"42\" | -3    | 0.125 | -5%  | Inf  | 0.125 | false | 2025-02-01 | 17:05 | x   | 1
\n=end sheet\n";

fn json_of(text: &str, sheet: Option<&str>) -> Exported {
    json::export("file.omx", text, sheet, options()).expect("the file exports")
}

#[test]
fn json_holds_every_sheet_as_rows_by_column_name() {
    let out = json_of(BUDGET, None);
    assert_eq!(out.files.len(), 1);
    assert_eq!(
        text_of(&out, 0),
        "{\n  \"Sales\": [\n    \
         {\"Month\": \"Jan\", \"Revenue\": 10000, \"Cost\": 6000, \"Profit\": 4000, \"Share\": \"4000/3\"},\n    \
         {\"Month\": \"Feb\", \"Revenue\": 12000, \"Cost\": 7000, \"Profit\": 5000, \"Share\": \"5000/3\"}\n  ],\n  \
         \"Summary\": [\n    {\"Item\": \"Revenue\", \"Value\": 22000}\n  ]\n}\n"
    );
    assert!(out.notices.is_empty(), "{:?}", out.notices);
    // A sheet that is named is its rows alone.
    assert_eq!(
        text_of(&json_of(BUDGET, Some("Summary")), 0),
        "[\n  {\"Item\": \"Revenue\", \"Value\": 22000}\n]\n"
    );
}

#[test]
fn json_writes_each_kind_of_value() {
    let out = json_of(KINDS, Some("T"));
    assert_eq!(
        text_of(&out, 0),
        "[\n  \
         {\"Name\": \"a\", \"Count\": 7, \"Price\": 19.99, \"Rate\": 0.2, \"N\": 1e20, \"F\": 0.3333333333, \
         \"On\": true, \"Day\": \"2025-01-31\", \"At\": \"09:30\", \"Gap\": null, \"Bad\": null},\n  \
         {\"Name\": \"42\", \"Count\": -3, \"Price\": 0.125, \"Rate\": -0.05, \"N\": \"Inf\", \"F\": 0.125, \
         \"On\": false, \"Day\": \"2025-02-01\", \"At\": \"17:05\", \"Gap\": \"x\", \"Bad\": 1}\n]\n"
    );
    assert_eq!(
        out.notices,
        ["cells that could not be calculated were left empty: T.Bad"]
    );
}

#[test]
fn json_comes_back_as_the_values_it_was_written_from() {
    let written = text_of(&json_of(KINDS, None), 0);
    let back = json::import("kinds", written.as_bytes()).unwrap();
    lints(&back.source);
    assert_eq!(eval(&back.source, "T.Count"), "[7, -3]");
    assert_eq!(eval(&back.source, "T.Price.sum()"), "20.115");
    assert_eq!(eval(&back.source, "T.N"), "[1e20, Inf]");
    assert_eq!(eval(&back.source, "T.On"), "[true, false]");
    assert_eq!(eval(&back.source, "T[Day; 1] - T[Day; 0]"), "P1D");
    assert_eq!(eval(&back.source, "T.At"), "[09:30, 17:05]");
    // A number in quotes is text, and null is empty.
    assert_eq!(eval(&back.source, "T.Name"), "['a', '42']");
    assert_eq!(eval(&back.source, "T.Gap"), "[empty, 'x']");
}

#[test]
fn json_reads_a_list_of_rows_as_one_sheet() {
    let rows = r#"[
        {"Unit Price": 19.99, "Qty": 2},
        {"Qty": 10000000000000000000000, "Note": "late", "Tags": ["a", 1]},
        ["not", "a", "row"]
    ]"#;
    let why = json::import("orders", rows.as_bytes()).unwrap_err();
    assert_eq!(
        why,
        "row 3 of `orders` is not an object of values by column name"
    );

    let rows = rows.replace(",\n        [\"not\", \"a\", \"row\"]", "");
    let back = json::import("orders", rows.as_bytes()).unwrap();
    lints(&back.source);
    assert!(
        back.source.starts_with("=sheet orders\n"),
        "{}",
        back.source
    );
    // Columns are in the order they are first met; one a row lacks is empty.
    assert_eq!(eval(&back.source, "orders.UnitPrice"), "[19.99, empty]");
    assert_eq!(
        eval(&back.source, "orders[Qty; 1] + 1"),
        "10000000000000000000001"
    );
    assert_eq!(eval(&back.source, "orders.Tags"), "[empty, '[\"a\",1]']");
    assert_eq!(
        back.notices,
        [
            "`orders`: lists and objects inside a row were kept as text",
            "`Unit Price` was renamed `UnitPrice`"
        ]
    );

    // Rows as lists: the first is the names.
    let lists = r#"[["Item", "Cost"], ["tea", 1.5e3], ["milk", null]]"#;
    let back = json::import("shop", lists.as_bytes()).unwrap();
    lints(&back.source);
    assert_eq!(eval(&back.source, "shop.Cost"), "[1500, empty]");

    for bad in ["{", "42", "{}", "[]", r#"{"T": 1}"#] {
        assert!(json::import("x", bad.as_bytes()).is_err(), "{bad}");
    }
}

// ---- Parquet ---------------------------------------------------------------

fn parquet_of(text: &str, sheet: Option<&str>) -> Exported {
    parquet::export("file.omx", text, sheet, options()).expect("the file exports")
}

#[test]
fn parquet_writes_a_file_for_each_sheet() {
    let out = parquet_of(BUDGET, None);
    assert_eq!(out.files.len(), 2);
    assert_eq!(out.files[0].sheet.as_deref(), Some("Sales"));
    assert_eq!(out.files[1].sheet.as_deref(), Some("Summary"));
    // Parquet files begin and end with its magic.
    for file in &out.files {
        assert_eq!(&file.bytes[..4], b"PAR1", "not a Parquet file");
        assert_eq!(&file.bytes[file.bytes.len() - 4..], b"PAR1");
    }
}

#[test]
fn parquet_keeps_a_division_by_zero_in_a_column_left_to_its_cells() {
    // A column with no type line is as wide as its cells: `1/0` is `Inf`, a
    // `Float`, so the column is one, and every value comes back.
    let file = "=sheet T\n\n| U | V |\n| --- | --- |\n\
                | =1/0 | 1.5 |\n| 2.5 | =0/0 |\n| 3 | =-1/0 |\n\n=end sheet\n";
    let out = parquet_of(file, None);
    assert!(out.notices.is_empty(), "{:?}", out.notices);
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert!(back.source.contains("U : Float"), "{}", back.source);
    assert_eq!(eval(&back.source, "t[U; 0]"), "Inf");
    assert_eq!(eval(&back.source, "t[U; 1]"), "2.5");
    assert_eq!(eval(&back.source, "t[V; 1]"), "NaN");
    assert_eq!(eval(&back.source, "t[V; 2]"), "-Inf");
}

#[test]
fn parquet_takes_each_column_type_from_the_schema() {
    let file = "=sheet T\n\n\
                N : Int\nP : Decimal\nR : Percent\nF : Float\nS : String\n\
                B : Boolean\nD : Date\nA : Clock\nW : Datetime\n\n\
                N | P | R | F | S | B | D | A | W\n\
                7 | 19.99 | 20% | 1.5e3 | hi | true | 2025-01-31 | 09:30 | 2025-01-31T09:30\n\
                -3 | 0.125 | 12.5% | Inf | \"42\" | false | 2025-02-01 | 17:05 | 2025-02-01T17:05\n\n=end sheet\n";
    let out = parquet_of(file, None);
    assert_eq!(out.files.len(), 1);
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    // A schema line is written where re-reading the text would give
    // something else: a `Float`, a `Boolean` and the dates and times. A
    // whole number and a decimal need none, since their text reads back as
    // what they are.
    for line in [
        "F : Float",
        "B : Boolean",
        "D : Date",
        "A : Clock",
        "W : Datetime",
    ] {
        assert!(
            back.source.contains(line),
            "{line} missing:\n{}",
            back.source
        );
    }
    // And the values with them.
    assert_eq!(eval(&back.source, "t[N; 0]"), "7");
    assert_eq!(eval(&back.source, "t[P; 0]"), "19.99");
    assert_eq!(eval(&back.source, "t[D; 1]"), "2025-02-01");
    assert_eq!(eval(&back.source, "t[A; 0]"), "09:30");
    assert_eq!(eval(&back.source, "t[W; 1]"), "2025-02-01T17:05");
    assert_eq!(eval(&back.source, "t[B; 0]"), "true");
}

#[test]
fn parquet_meta_brings_the_formulas_back() {
    let file = "zone Europe/London\n\n\
                const Rate = 20%\n\
                fn Twice(x) = x * 2\n\n\
                =sheet Sales\n\n\
                Revenue : Decimal['.2f]\n\
                Code    : Hex\n\n\
                | Month | Revenue | Code | Tax | Double |\n\
                | ----- | ------- | ---- | --- | ------ |\n\
                | Jan   | 100.0   | 0xff | *   | *      |\n\
                | Feb   | 120.5   | 0x10 | *   | *      |\n\n\
                Tax    := Revenue * Rate\n\
                Double := Twice(Revenue)\n\n=end sheet\n";
    let out = parquet::export_meta("file.omx", file, None, options()).expect("the file exports");
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    // The computed columns are formulas again, with the constant, the
    // function, the zone and the column types they were written with.
    for line in [
        "zone Europe/London",
        "const Rate = 20%",
        "fn Twice(x) = x * 2",
        "=sheet Sales",
        "Revenue : Decimal['.2f]",
        "Code    : Hex",
        "Tax    := Revenue * Rate",
        "Double := Twice(Revenue)",
        "| Feb   | 120.5   | 0x10 | *   | *      |",
    ] {
        assert!(
            back.source.contains(line),
            "{line} missing:\n{}",
            back.source
        );
    }
    assert_eq!(eval(&back.source, "Sales[Tax; 1]"), "24.1");
    assert_eq!(eval(&back.source, "Sales[Code; 0]"), "0xff");
    // Without `--meta` it is the values, as before.
    let plain = parquet::import("t", &parquet_of(file, None).files[0].bytes).expect("imports");
    assert!(!plain.source.contains(":="), "{}", plain.source);
}

#[test]
fn parquet_holds_a_scientific_column_as_a_struct() {
    let file = "=sheet T\n\nLength : Scientific\n\n| Length |\n| --- |\n\
                | 10 ± 0.1 |\n| 7.297_352_5643(11)e-3 |\n| 5(0) |\n|  |\n\n=end sheet\n";
    let out = parquet_of(file, None);
    // A struct of two, so nothing is written as text and nothing is lost.
    assert!(
        !out.notices.iter().any(|n| n.contains("no one type")),
        "{:?}",
        out.notices
    );
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert!(
        back.source.contains("Length : Scientific"),
        "{}",
        back.source
    );
    // The value and its uncertainty, exactly, and what has none and what
    // is empty as they were.
    assert_eq!(eval(&back.source, "t[Length; 0]"), "10 ± 0.1");
    assert_eq!(
        eval(&back.source, "t[Length; 1]"),
        "0.0072973525643 ± 1.1e-12"
    );
    assert_eq!(eval(&back.source, "t[Length; 2]"), "5 ± 0");
    assert_eq!(eval(&back.source, "t[Length; 0] * 2"), "20 ± 0.2");
    let again = parquet::import("t", &parquet_of(&back.source, None).files[0].bytes).unwrap();
    assert_eq!(back.source, again.source);
}

#[test]
fn parquet_holds_a_named_quantity_as_numbers_and_a_plain_one_as_text() {
    use polars::prelude::*;
    let file = "=sheet T\n\nWeight : Mass[g]\nPlain : Mass\nAny : Quantity\n\n\
                | Weight | Plain | Any |\n| --- | --- | --- |\n\
                | 5kg | 2kg | 3m |\n| 300g | 4kg | = 10.5kg ± 0.3kg |\n| 5 | 6kg | 20°C |\n|  |  |  |\n\n=end sheet\n";
    let out = parquet_of(file, None);
    let bytes = &out.files[0].bytes;
    let df = ParquetReader::new(std::io::Cursor::new(bytes.clone()))
        .finish()
        .expect("reads");
    // A named kind is the numbers in the column's unit, a `double` where no
    // cell has an uncertainty; a plain `Quantity` is text.
    assert_eq!(df.column("Weight").unwrap().dtype(), &DataType::Float64);
    assert_eq!(df.column("Plain").unwrap().dtype(), &DataType::Float64);
    assert_eq!(df.column("Any").unwrap().dtype(), &DataType::String);
    let weight = df.column("Weight").unwrap().f64().unwrap();
    assert_eq!(weight.get(0), Some(5000.0));
    assert_eq!(weight.get(1), Some(300.0));
    // And the kind of each is in the file's metadata, with no `--meta`.
    let mut reader = ParquetReader::new(std::io::Cursor::new(bytes.clone()));
    let md = reader.get_metadata().expect("metadata");
    let kv = |key: &str| {
        md.key_value_metadata()
            .iter()
            .flatten()
            .find(|kv| kv.key == key)
            .and_then(|kv| kv.value.clone())
    };
    assert_eq!(kv("omasheet.kind.Weight").as_deref(), Some("Mass[g]"));
    assert_eq!(kv("omasheet.kind.Plain").as_deref(), Some("Mass"));
    assert_eq!(kv("omasheet.kind.Any").as_deref(), Some("Quantity"));
    assert!(kv("omasheet").is_none());

    let back = parquet::import("t", bytes).expect("imports");
    lints(&back.source);
    assert!(back.source.contains("Weight : Mass[g]"), "{}", back.source);
    assert!(back.source.contains("Any    : Quantity"), "{}", back.source);
    assert_eq!(eval(&back.source, "t[Weight; 0]"), "5000g");
    assert_eq!(eval(&back.source, "t[Plain; 1]"), "4kg");
    assert_eq!(eval(&back.source, "t[Any; 0]"), "3m");
    assert_eq!(eval(&back.source, "t[Any; 1]"), "10.5 ± 0.3kg");
    assert_eq!(eval(&back.source, "t[Any; 2]"), "20°C");
    assert_eq!(eval(&back.source, "t[Any; 0] * 2"), "6m");
    // The same with `--meta`.
    let meta = parquet::export_meta("file.omx", file, None, options()).expect("exports");
    let kept = parquet::import("t", &meta.files[0].bytes).expect("imports");
    assert!(kept.source.contains("Weight : Mass[g]"), "{}", kept.source);
    assert_eq!(eval(&kept.source, "T[Any; 1]"), "10.5 ± 0.3kg");
}

#[test]
fn parquet_holds_a_quantity_uncertainty_as_a_struct() {
    use polars::prelude::*;
    let file = "=sheet T\n\nLength : Length\n\n| Length |\n| --- |\n| 5m |\n| 10.5(3)e-3m |\n|  |\n\n=end sheet\n";
    let out = parquet_of(file, None);
    let df = ParquetReader::new(std::io::Cursor::new(out.files[0].bytes.clone()))
        .finish()
        .expect("reads");
    assert_eq!(
        df.column("Length").unwrap().dtype(),
        &DataType::Struct(vec![
            Field::new("value".into(), DataType::Float64),
            Field::new("sigma".into(), DataType::Float64),
        ])
    );
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert!(back.source.contains("Length : Length"), "{}", back.source);
    assert_eq!(eval(&back.source, "t[Length; 1]"), "0.0105 ± 0.0003m");
}

#[test]
fn parquet_holds_a_time_as_a_struct_and_a_duration_as_a_duration() {
    use polars::prelude::*;
    // A `Time` is a quantity: the numbers of its unit and a `sigma`. A
    // `Duration` is a Parquet duration, exact to the microsecond.
    let file = "=sheet T\n\nRun : Time[s; ±.1f]\nSpan : Duration\n\n| Run | Span |\n| --- | ---- |\n| 10.5(3)s | PT1H30M |\n| 1min | PT2H |\n\n=end sheet\n";
    let out = parquet_of(file, None);
    let df = ParquetReader::new(std::io::Cursor::new(out.files[0].bytes.clone()))
        .finish()
        .expect("reads");
    assert_eq!(
        df.column("Run").unwrap().dtype(),
        &DataType::Struct(vec![
            Field::new("value".into(), DataType::Float64),
            Field::new("sigma".into(), DataType::Float64),
        ])
    );
    assert_eq!(
        df.column("Span").unwrap().dtype(),
        &DataType::Duration(TimeUnit::Microseconds)
    );
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert!(back.source.contains("Run  : Time"), "{}", back.source);
    assert!(back.source.contains("Span : Duration"), "{}", back.source);
    assert_eq!(eval(&back.source, "t[Run; 0]"), "10.5 ± 0.3s");
}

#[test]
fn parquet_keeps_a_decimal_exact() {
    // A decimal column is written as a Parquet decimal, so every digit of it
    // survives the trip: this is what CSV cannot do.
    let file =
        "=sheet T\n\nA : Decimal\n\nA\n19.99\n0.0009765625\n= (1/3).Decimal()\n\n=end sheet\n";
    let out = parquet_of(file, None);
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert_eq!(eval(&back.source, "t[A; 0]"), "19.99");
    assert_eq!(eval(&back.source, "t[A; 1]"), "0.0009765625");
    // A `Decimal` column has its scale, eighteen places, and a Parquet decimal
    // is written at it: a third is `0.333333333333333333`, every digit of it.
    assert!(back.source.contains("0.3333333333"), "{}", back.source);
    assert_eq!(eval(&back.source, "t[A; 2]"), "0.333333333333333333");
}

#[test]
fn parquet_leaves_a_failed_cell_empty() {
    let file = "=sheet T\n\nA\n= Inf.Int()\n1\n\n=end sheet\n";
    let out = parquet_of(file, None);
    assert_eq!(
        out.notices,
        ["cells that could not be calculated were left empty: T.A"]
    );
}

#[test]
fn parquet_leaves_a_value_wider_than_the_column_type_empty() {
    // A number past the digits Polars can name has nowhere to sit in a
    // `Decimal(38, s)`, so the cell cannot be calculated and is written
    // null, and the write says so. The rest of the column is untouched:
    // `2.5` keeps its point rather than being dragged to the one scale the
    // monster would allow.
    let file = "=sheet T\n\nA : Decimal\n\nA\n= (10**1000).Decimal()\n2.5\n\n=end sheet\n";
    let out = parquet_of(file, None);
    assert_eq!(
        out.notices,
        ["cells that could not be calculated were left empty: T.A"]
    );
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert_eq!(eval(&back.source, "t[A; 0]"), "empty");
    assert_eq!(eval(&back.source, "t[A; 1]"), "2.5");
}

/// Every kind of text goes out as the text it holds, in each format, and
/// comes back as text: no format but `.omx` says what the text was read as.
#[test]
fn a_kind_of_text_goes_out_as_the_text_it_holds() {
    const UUID: &str = "7b4e2c10-5f8a-4c3e-9d21-0a1b2c3d4e5f";
    let file = format!(
        "=sheet T\n\nSite : Url\nContact : Email\nRef : Uuid\n\n\
         Site | Contact | Ref\n\
         https://example.com | name@example.com | {UUID}\n\n=end sheet\n"
    );
    lints(&file);

    assert_eq!(
        text_of(&csv_of(&file, None), 0),
        format!("Site,Contact,Ref\nhttps://example.com,name@example.com,{UUID}\n")
    );

    let book = xlsx::export("t.omx", &file, None, options()).unwrap();
    let back = xlsx::import(&book.files[0].bytes, options()).unwrap();
    lints(&back.source);
    assert_eq!(eval(&back.source, "T[Contact; 0]"), "name@example.com");

    let written = text_of(&json_of(&file, None), 0);
    let back = json::import("t", written.as_bytes()).unwrap();
    lints(&back.source);
    assert_eq!(eval(&back.source, "T[Ref; 0]"), UUID);

    // Parquet holds it as the String column it is, so nothing goes out as
    // text that was not text already and no loss is reported.
    let out = parquet_of(&file, None);
    assert!(out.notices.is_empty(), "{:?}", out.notices);
    let back = parquet::import("t", &out.files[0].bytes).unwrap();
    lints(&back.source);
    assert_eq!(eval(&back.source, "t[Site; 0]"), "https://example.com");
    // And no schema line comes back: text reads back as text, and the
    // narrower reading is not Parquet's to hold.
    assert!(!back.source.contains(": Email"), "{}", back.source);
}

#[test]
fn parquet_round_trips_the_examples() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "omx") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let first = parquet::export("file.omx", &text, None, options_beside(dir))
            .expect("the file exports");
        for file in &first.files {
            let name = file.sheet.as_deref().unwrap_or("T");
            let imported = parquet::import(name, &file.bytes)
                .unwrap_or_else(|e| panic!("{} sheet {name}: {e}", path.display()));
            lints(&imported.source);
            // A second trip changes nothing: the types are carried, so there
            // is nothing left to read differently.
            let second = parquet_of(&imported.source, None);
            let again = parquet::import(name, &second.files[0].bytes).unwrap();
            assert_eq!(
                imported.source,
                again.source,
                "{} sheet {name} is not a fixed point",
                path.display()
            );
            seen += 1;
        }
    }
    assert!(seen > 5, "only {seen} sheets seen");
}

// The scenarios of the `file-format` spec for a dataframe-backed table: a
// sheet whose rows live in Parquet files rather than in its own text.

/// Three columns and two rows, to be written out as the file a table reads.
const ROWS: &str = "\
=sheet Sales

Month | Revenue | Cost
Jan   | 10000   | 6000
Feb   | 12000   | 7000
\n=end sheet\n";

/// A table over those three columns, with a formula over two of them.
const TABLE: &str = "\
=view Sales := dataframe['sales.parquet']

Month   : String
Revenue : Int
Cost    : Int

Profit := Revenue - Cost
\n=end view\n";

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "{}-{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `ROWS` as a Parquet file in `dir`, under `name`.
fn parquet_file(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let exported = parquet_of(ROWS, Some("Sales"));
    let path = dir.join(name);
    std::fs::write(&path, &exported.files[0].bytes).unwrap();
    path
}

/// A file read with its tables filled in from `dir`.
fn with_tables(dir: &std::path::Path, text: &str) -> omasheet_engine::Outcome {
    let options = omasheet_engine::Options {
        base: Some(dir.to_path_buf()),
        ..options()
    };
    omasheet_engine::view_with("file.omx", text, options)
}

#[test]
fn a_table_is_declared_and_read() {
    let dir = scratch("table");
    parquet_file(&dir, "sales.parquet");
    let out = with_tables(&dir, TABLE);
    assert!(out.ok(), "{:?}", out.errors);
    // The rows came from the file, and the formula ran over them.
    assert!(out.output.contains("Jan"), "{}", out.output);
    assert!(out.output.contains("4000"), "{}", out.output);
    assert!(out.output.contains("5000"), "{}", out.output);
}

/// D62: every path that builds an engine reads a table's rows, not just
/// `view_with`. The export path built one without them, so a table went
/// out as a sheet with no rows at all.
#[test]
fn a_table_is_exported_with_the_rows_it_reads() {
    let dir = scratch("table_export");
    parquet_file(&dir, "sales.parquet");
    let options = Options {
        base: Some(dir.to_path_buf()),
        ..options()
    };
    let out = csv::export("file.omx", TABLE, None, options).expect("the table exports");
    let text = text_of(&out, 0);
    // The rows the table reads, and the formula over them.
    assert!(text.contains("Month,Revenue,Cost,Profit"), "{text}");
    assert!(text.contains("Jan,10000,6000,4000"), "{text}");
    assert!(text.contains("Feb,12000,7000,5000"), "{text}");
}

#[test]
fn a_sheet_of_formulas_alone_is_as_long_as_the_table_it_reads() {
    let dir = scratch("table_rowless");
    parquet_file(&dir, "sales.parquet");
    // A table's own length is not known until its file is read, so a sheet
    // that holds no rows of its own takes its length from the table only
    // then.
    let text = format!(
        "{TABLE}\n\n=sheet Margin\n\nTake := Sales[Revenue; *] - Sales[Cost; *]\nAll := Sales.Revenue.sum()\n\n=end sheet\n"
    );
    let out = with_tables(&dir, &text);
    assert!(out.ok(), "{:?}", out.errors);
    let margin = out.output.split("=sheet Margin\n").nth(1).unwrap();
    assert_eq!(
        margin, "\nTake | All\n-----|------\n4000 | 22000\n5000 | 22000\n\n=end sheet\n",
        "{margin}"
    );
}

#[test]
fn a_computed_column_over_a_table_reads_its_columns() {
    let dir = scratch("table-sum");
    parquet_file(&dir, "sales.parquet");
    // An aggregate reads the whole column, so the row count must be the
    // file's and not the text's.
    let text = format!("{TABLE}\nconst Total = Sales.Revenue.sum()\n");
    let out = with_tables(&dir, &text);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("22000"), "{}", out.output);
}

#[test]
fn a_missing_source_is_reported() {
    let dir = scratch("table-missing");
    let out = with_tables(&dir, TABLE);
    assert!(!out.ok());
    assert!(
        out.errors.iter().any(|e| e.contains("sales.parquet")),
        "{:?}",
        out.errors
    );
}

#[test]
fn a_changed_source_is_reported() {
    let dir = scratch("table-changed");
    parquet_file(&dir, "sales.parquet");
    // The file has a `Cost` the schema does not mention.
    let text = TABLE
        .replace("Cost    : Int\n", "")
        .replace("Profit := Revenue - Cost\n", "");
    let out = with_tables(&dir, &text);
    assert!(!out.ok());
    assert!(
        out.errors.iter().any(|e| e.contains("Cost")),
        "{:?}",
        out.errors
    );
}

#[test]
fn a_declared_type_the_file_does_not_hold_is_reported() {
    let dir = scratch("table-type");
    parquet_file(&dir, "sales.parquet");
    let text = TABLE.replace("Revenue : Int", "Revenue : String");
    let out = with_tables(&dir, &text);
    assert!(!out.ok());
    assert!(
        out.errors
            .iter()
            .any(|e| e.contains("Revenue") && e.contains("String")),
        "{:?}",
        out.errors
    );
}

#[test]
fn a_table_with_rows_of_its_own_is_reported() {
    let dir = scratch("table-rows");
    parquet_file(&dir, "sales.parquet");
    let text = TABLE.replace(
        "=end view\n",
        "\nMonth | Revenue | Cost\nMar   | 1       | 2\n\n=end view\n",
    );
    let out = with_tables(&dir, &text);
    assert!(!out.ok());
    assert!(
        out.errors.iter().any(|e| e.contains("rows of its own")),
        "{:?}",
        out.errors
    );
}

#[test]
fn a_source_that_is_not_a_dataframe_is_reported() {
    let dir = scratch("table-source");
    let out = with_tables(&dir, "=view Sales := 1 + 1\n");
    assert!(!out.ok());
    assert!(
        out.errors
            .iter()
            .any(|e| e.contains("does not say what to read")),
        "{:?}",
        out.errors
    );
}

/// A document over `text`, reading its tables from `dir`, as the app does.
fn document(dir: &std::path::Path, text: &str) -> omasheet_engine::Document {
    let mut doc = omasheet_engine::Document::from_text(text);
    doc.set_base(dir);
    doc
}

#[test]
fn a_document_shows_a_table_and_takes_no_edit() {
    let dir = scratch("table-doc");
    parquet_file(&dir, "sales.parquet");
    let mut doc = document(&dir, TABLE);

    // The rows of the file are there to look at, formula and all.
    let sheet = &doc.snapshot().sheets[0];
    assert_eq!(sheet.source.as_deref(), Some("sales.parquet"));
    assert_eq!(sheet.rows.len(), 2);
    assert_eq!(sheet.rows[0][0].display, "Jan");
    assert_eq!(sheet.rows[0][3].display, "4000");

    // Nothing of it can be edited, and the text is left as it was.
    let before = doc.text().to_string();
    let why = "`Sales` is read-only: import to edit";
    assert!(!doc.set_cell(0, 0, 0, "Mar"));
    assert!(!doc.insert_rows(0, 0, 1));
    assert!(!doc.delete_rows(0, 0, 1));
    assert!(!doc.set_column_types(0, &[1], Some("Float")));
    assert_eq!(doc.add_column(0, "Extra").unwrap_err(), why);
    assert_eq!(doc.insert_column(0, 0, "Extra").unwrap_err(), why);
    assert_eq!(doc.rename_column(0, 0, "When").unwrap_err(), why);
    // A formula column of a view can be deleted and moved, so these two say
    // that it is only those.
    assert_eq!(
        doc.delete_columns(0, 0, 1).unwrap_err(),
        "view `Sales` is read-only: only its formula columns can be deleted"
    );
    assert_eq!(doc.move_rows(0, 0, 1, 1).unwrap_err(), why);
    assert_eq!(
        doc.move_columns(0, 0, 1, 1).unwrap_err(),
        "view `Sales` is read-only: only its formula columns can be moved"
    );
    assert_eq!(doc.text(), before);

    // A formula column is the one thing it takes: a decorator, a line after
    // the file's columns.
    doc.add_computed(0, "Twice", "Revenue * 2").unwrap();
    assert!(
        doc.text().contains("Twice := Revenue * 2\n"),
        "{}",
        doc.text()
    );
    assert!(doc.undo());

    // A formula column appended to the view, a decorator, is the file's own
    // text and takes a formula; the columns of the Parquet file do not
    // (paste-as-reference D207).
    assert_eq!(doc.read_only_cell(0, 0).as_deref(), Some(why));
    assert_eq!(doc.read_only_cell(0, 3), None);
    assert!(doc.set_column_formula(0, 3, "Revenue"));
    assert!(doc.text().contains("Profit := Revenue\n"), "{}", doc.text());
}

#[test]
fn a_sheet_of_its_own_rows_is_edited_as_before() {
    let dir = scratch("table-own");
    let mut doc = document(&dir, ROWS);
    assert_eq!(doc.snapshot().sheets[0].source, None);
    assert!(doc.set_cell(0, 0, 0, "Mar"));
    assert!(doc.text().contains("Mar"), "{}", doc.text());
}

/// A Parquet file holding a column under a name no formula could write.
fn odd_named_file(dir: &std::path::Path) -> std::path::PathBuf {
    use polars::prelude::*;
    let mut df = df![
        "Month" => ["Jan", "Feb"],
        "Units/Boxes Sold" => [3i64, 4],
    ]
    .unwrap();
    let path = dir.join("odd.parquet");
    let mut file = std::fs::File::create(&path).unwrap();
    ParquetWriter::new(&mut file).finish(&mut df).unwrap();
    path
}

#[test]
fn a_column_is_read_under_the_name_the_file_holds_it_by() {
    let dir = scratch("table-from");
    odd_named_file(&dir);
    let text = "\
=view Sales := dataframe['odd.parquet']

Month : String
Units : Int from 'Units/Boxes Sold'

Double := Units * 2
\n=end view\n
const Total = Sales.Units.sum()
";
    let out = with_tables(&dir, text);
    assert!(out.ok(), "{:?}", out.errors);
    // The column is there under its own name, and the formula reads it.
    assert!(out.output.contains("Units"), "{}", out.output);
    assert!(out.output.contains("const Total = 7"), "{}", out.output);
    assert!(
        out.output.contains("Jan   |     3 |      6"),
        "{}",
        out.output
    );
}

#[test]
fn a_column_the_schema_does_not_name_says_how_to_name_it() {
    let dir = scratch("table-from-missing");
    odd_named_file(&dir);
    let text = "=view Sales := dataframe['odd.parquet']\n\nMonth : String\n\n=end view\n";
    let out = with_tables(&dir, text);
    assert!(!out.ok());
    // The help offers the one form that can name it, under a name made
    // from the file's own rather than a placeholder.
    assert!(
        out.errors
            .iter()
            .any(|e| e.contains("UnitsBoxesSold : Integer from 'Units/Boxes Sold'")),
        "{:?}",
        out.errors
    );
}

#[test]
fn a_from_on_a_sheet_of_its_own_rows_is_reported() {
    let dir = scratch("table-from-sheet");
    let text = "=sheet Sales\n\nUnits : Int from 'Units/Boxes Sold'\n\nUnits\n3\n\n=end sheet\n";
    let out = with_tables(&dir, text);
    assert!(!out.ok());
    assert!(
        out.errors.iter().any(|e| e.contains("reads no file")),
        "{:?}",
        out.errors
    );
}

#[test]
fn parquet_imports_a_null_column_as_empty_cells() {
    // Parquet names a whole column `null` where it has no type of its own.
    // There is no type line to write for it, so the cells are left empty.
    let dir = scratch("import-null");
    let path = null_column_file(&dir);
    let bytes = std::fs::read(path).unwrap();
    let back = parquet::import("t", &bytes).expect("imports");
    lints(&back.source);
    assert!(back.source.contains("| Month | Note |"), "{}", back.source);
    // No type line: there is no type the column could be given.
    assert!(!back.source.contains(" : "), "{}", back.source);
    for row in ["| Jan   |      |", "| Feb   |      |"] {
        assert!(back.source.contains(row), "{row} missing:\n{}", back.source);
    }
}

/// A Parquet file holding a column of nothing but nulls: the dtype Polars
/// gives a column that has no type of its own.
fn null_column_file(dir: &std::path::Path) -> std::path::PathBuf {
    use polars::prelude::*;
    let mut df = DataFrame::new_infer_height(vec![
        Series::new("Month".into(), ["Jan", "Feb"]).into_column(),
        Series::new_null("Note".into(), 2).into_column(),
    ])
    .unwrap();
    let path = dir.join("null.parquet");
    let mut file = std::fs::File::create(&path).unwrap();
    ParquetWriter::new(&mut file).finish(&mut df).unwrap();
    path
}

#[test]
fn a_column_of_nulls_fits_the_declared_type() {
    let dir = scratch("table-null");
    null_column_file(&dir);
    // The file holds nothing in `Note`, so it contradicts no declaration:
    // the type is the text's to say.
    let text = "\
=view Sales := dataframe['null.parquet']

Month : String
Note  : String
\n=end view\n";
    let out = with_tables(&dir, text);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("Note"), "{}", out.output);
    assert!(out.output.contains("Jan"), "{}", out.output);
}

#[test]
fn a_column_of_nulls_the_schema_does_not_name_is_said_without_a_type() {
    let dir = scratch("table-null-missing");
    null_column_file(&dir);
    let text = "=view Sales := dataframe['null.parquet']\n\nMonth : String\n\n=end view\n";
    let out = with_tables(&dir, text);
    assert!(!out.ok());
    // There is no type to offer, and `Any` is not one that can be written.
    assert!(
        out.errors
            .iter()
            .any(|e| e.contains("add `Note`") && e.contains("the type the file will hold")),
        "{:?}",
        out.errors
    );
    assert!(
        !out.errors.iter().any(|e| e.contains("Any")),
        "{:?}",
        out.errors
    );
}

#[test]
fn a_declared_type_the_file_fits_is_read_as_declared() {
    let dir = scratch("table-wider");
    parquet_file(&dir, "sales.parquet");
    // The file holds `Revenue` as an integer, and a `Decimal` holds every
    // integer: the declaration stands, and the column is read as one.
    let text = TABLE.replace("Revenue : Int", "Revenue : Decimal");
    let out = with_tables(&dir, &text);
    assert!(out.ok(), "{:?}", out.errors);
    assert!(out.output.contains("4000"), "{}", out.output);
}

#[test]
fn a_declared_type_narrower_than_the_file_is_reported() {
    let dir = scratch("table-narrower");
    // A decimal is not held by an `Integer`, so the narrower declaration is a
    // mismatch where the wider one was not.
    let exported = parquet_of(
        "=sheet Prices\n\nMonth | Price\nJan   | 19.99\n\n=end sheet\n",
        Some("Prices"),
    );
    std::fs::write(dir.join("price.parquet"), &exported.files[0].bytes).unwrap();
    let text = "\
=view Prices := dataframe['price.parquet']

Month : String
Price : Int
\n=end view\n";
    let out = with_tables(&dir, text);
    assert!(!out.ok());
    assert!(
        out.errors
            .iter()
            .any(|e| e.contains("Price") && e.contains("Decimal")),
        "{:?}",
        out.errors
    );
}

#[test]
fn parquet_says_when_a_uint64_is_past_an_int() {
    use polars::prelude::*;
    let write = |values: [u64; 2]| {
        let mut df =
            DataFrame::new_infer_height(vec![Series::new("Big".into(), values).into_column()])
                .unwrap();
        let mut bytes = Cursor::new(Vec::new());
        ParquetWriter::new(&mut bytes).finish(&mut df).unwrap();
        bytes.into_inner()
    };
    // Past an `i64` the values are read as exact decimals, and it is said.
    let wide = parquet::import("t", &write([1, u64::MAX])).expect("imports");
    assert!(
        wide.source.contains("18446744073709551615"),
        "{}",
        wide.source
    );
    assert!(
        wide.notices
            .iter()
            .any(|n| n.contains("`Big`") && n.contains("UInt64")),
        "{:?}",
        wide.notices
    );
    // Within an `i64` there is nothing to say.
    let small = parquet::import("t", &write([1, 2])).expect("imports");
    assert!(small.notices.is_empty(), "{:?}", small.notices);
}

#[test]
fn parquet_round_trips_a_complex_column_as_a_struct() {
    use polars::prelude::*;
    let text = "=sheet T\n\nZ : Complex\n\nZ\n3+4i\n-1.5-2i\n5+0i\n\n=end sheet\n\n";
    let out = parquet_of(text, None);
    // The column is a struct of two `Float64`s, `re` then `im` (D195).
    let df = ParquetReader::new(Cursor::new(out.files[0].bytes.clone()))
        .finish()
        .expect("reads");
    let dtype = df.column("Z").unwrap().dtype().clone();
    assert!(omasheet_engine::dtype::is_complex(&dtype), "{dtype:?}");
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert!(back.source.contains(" : Complex"), "{}", back.source);
    assert_eq!(eval(&back.source, "t.Z"), "[3+4i, -1.5-2i, 5+0i]");
    assert_eq!(eval(&back.source, "t.Z.sum()"), "6.5+2i");
}

#[test]
fn parquet_drops_a_struct_that_is_not_a_complex() {
    use polars::prelude::*;
    let pair = |a: &str, b: &str| {
        StructChunked::from_series(
            "S".into(),
            2,
            [
                Series::new(a.into(), [1.0, 2.0]),
                Series::new(b.into(), [3.0, 4.0]),
            ]
            .iter(),
        )
        .unwrap()
        .into_series()
    };
    for (a, b, kept) in [("re", "im", true), ("a", "b", false), ("im", "re", false)] {
        let mut df = DataFrame::new_infer_height(vec![
            Series::new("N".into(), [1i64, 2]).into_column(),
            pair(a, b).into_column(),
        ])
        .unwrap();
        let mut bytes = Vec::new();
        ParquetWriter::new(&mut bytes).finish(&mut df).unwrap();
        let back = parquet::import("t", &bytes).expect("imports");
        assert_eq!(
            back.source.contains(": Complex"),
            kept,
            "{a},{b}:\n{}",
            back.source
        );
        assert_eq!(back.notices.is_empty(), kept, "{a},{b}: {:?}", back.notices);
    }
}

#[test]
fn json_writes_a_complex_as_text_and_reads_it_back() {
    let text = "=sheet T\n\nZ : Complex\n\nZ\n3+4i\n2+0i\n\n=end sheet\n";
    let out = json_of(text, None);
    assert!(
        text_of(&out, 0).contains("\"3+4i\""),
        "{}",
        text_of(&out, 0)
    );
    let back = json::import("t", &out.files[0].bytes).expect("imports");
    assert_eq!(eval(&back.source, "T.Z"), "[3+4i, 2+0i]");
}

#[test]
fn parquet_round_trips_a_duration() {
    let text = "=sheet T\n\nLen : Duration\n\nLen\nPT1H30M\nP1DT6H\n-PT30M\n\n=end sheet\n\n";
    let out = parquet_of(text, None);
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert!(back.source.contains(" : Duration"), "{}", back.source);
    for d in ["PT1H30M", "P1DT6H", "-PT30M"] {
        assert!(back.source.contains(d), "{d} missing:\n{}", back.source);
    }
}

#[test]
fn parquet_writes_a_tables_integers_at_their_width_and_sign() {
    use polars::prelude::*;
    let dir = scratch("widths");
    let mut df = DataFrame::new_infer_height(vec![
        Series::new("Small".into(), [1i64, 200])
            .cast(&DataType::UInt8)
            .unwrap()
            .into_column(),
        Series::new("Mid".into(), [-5i64, 70_000])
            .cast(&DataType::Int32)
            .unwrap()
            .into_column(),
        Series::new("Big".into(), [1i64, 2]).into_column(),
    ])
    .unwrap();
    let mut file = std::fs::File::create(dir.join("w.parquet")).unwrap();
    ParquetWriter::new(&mut file).finish(&mut df).unwrap();
    let options = omasheet_engine::Options {
        base: Some(dir.clone()),
        ..options()
    };
    let text = "=view T := dataframe['w.parquet']\n";
    let out = parquet::export("file.omx", text, None, options).expect("exports");
    let back = ParquetReader::new(Cursor::new(out.files[0].bytes.clone()))
        .finish()
        .unwrap();
    let dtype = |n: &str| back.column(n).unwrap().dtype().clone();
    assert_eq!(dtype("Small"), DataType::UInt8);
    assert_eq!(dtype("Mid"), DataType::Int32);
    assert_eq!(dtype("Big"), DataType::Int64);
    assert_eq!(
        back.column("Small").unwrap().u8().unwrap().get(1),
        Some(200)
    );
}

#[test]
fn parquet_keeps_a_datetimes_zone() {
    use polars::prelude::*;
    let text = "=sheet T\n\nLogged : Datetime(\"Europe/London\")\n\n\
                Logged\n2025-03-01T09:30\n2025-07-01T09:30\n\n=end sheet\n";
    let out = parquet_of(text, None);
    // Written as instants in the zone: 09:30 in July in London is 08:30 UTC.
    let df = ParquetReader::new(Cursor::new(out.files[0].bytes.clone()))
        .finish()
        .unwrap();
    let col = df.column("Logged").unwrap();
    assert!(
        matches!(col.dtype(), DataType::Datetime(TimeUnit::Microseconds, Some(tz)) if tz.as_str() == "Europe/London"),
        "{:?}",
        col.dtype()
    );
    let us = col.datetime().unwrap().phys.get(1).unwrap();
    assert_eq!(us, 1_751_358_600_000_000); // 2025-07-01T08:30:00Z
    // Read back, the zone is declared again and the cells are the wall clock.
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert!(
        back.source.contains("Datetime(\"Europe/London\")"),
        "{}",
        back.source
    );
    assert!(back.source.contains("2025-07-01T09:30"), "{}", back.source);
    assert!(back.source.contains("2025-03-01T09:30"), "{}", back.source);
}

#[test]
fn a_table_shows_a_zoned_column_on_its_own_clocks() {
    let dir = scratch("table-zoned");
    let text = "=sheet T\n\nLogged : Datetime(\"Europe/London\")\n\n\
                Logged\n2025-03-01T09:30\n2025-07-01T09:30\n\n=end sheet\n";
    let out = parquet_of(text, None);
    std::fs::write(dir.join("z.parquet"), &out.files[0].bytes).unwrap();
    let table = "=view Logs := dataframe['z.parquet']\n\nLogged : Datetime\n\n=end view\n";
    let shown = with_tables(&dir, table);
    assert!(shown.ok(), "{:?}", shown.errors);
    // The file holds the instants; the sheet shows them on the zone's clocks,
    // with the offset that zone had on each day.
    assert!(
        shown.output.contains("2025-03-01T09:30+00:00"),
        "{}",
        shown.output
    );
    assert!(
        shown.output.contains("2025-07-01T09:30+01:00"),
        "{}",
        shown.output
    );
    // The same instant is one on another zone's clocks, and compares equal.
    let eq = format!(
        "{table}\n\n=sheet C := Logs |> select(Logged)\n\nconst Gap = Logs.Logged.max() - Logs.Logged.min()\n"
    );
    let shown = with_tables(&dir, &eq);
    assert!(shown.ok(), "{:?}", shown.errors);
    assert!(shown.output.contains("P121DT23H"), "{}", shown.output);
    // Written again, the zone is kept.
    let again = parquet::export(
        "file.omx",
        table,
        None,
        omasheet_engine::Options {
            base: Some(dir.clone()),
            ..options()
        },
    )
    .expect("exports");
    let back = parquet::import("t", &again.files[0].bytes).expect("imports");
    assert!(
        back.source.contains("Datetime(\"Europe/London\")"),
        "{}",
        back.source
    );
}

#[test]
fn table_source_names_each_sheet_of_a_json_object_and_the_file_alone_for_a_list() {
    let dir = std::env::temp_dir().join(format!("omasheet-table-source-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let book = dir.join("book.json");
    std::fs::write(
        &book,
        r#"{"Sales": [{"n": 1}], "Q1 costs": [{"n": 2}], "q1_costs": [{"n": 3}], "skip": 4}"#,
    )
    .unwrap();
    let full = std::fs::canonicalize(&book).unwrap();
    // One line for each list, named as an identifier, and kept apart when
    // two come to the same name.
    assert_eq!(
        omasheet_interop::table_source(&book).unwrap(),
        format!(
            "=view Sales := dataframe['{0}#Sales']\n\n=view Q1Costs := dataframe['{0}#Q1 costs']\n\
             \n=view q1_costs := dataframe['{0}#q1_costs']\n\n",
            full.display()
        )
    );
    let list = dir.join("my rows.json");
    std::fs::write(&list, r#"[{"n": 1}]"#).unwrap();
    let full = std::fs::canonicalize(&list).unwrap();
    assert_eq!(
        omasheet_interop::table_source(&list).unwrap(),
        format!("=view myRows := dataframe['{}']\n\n", full.display())
    );
    // Another kind of file is one table, named by the file.
    let csv = dir.join("data.csv");
    std::fs::write(&csv, "a\n1\n").unwrap();
    let full = std::fs::canonicalize(&csv).unwrap();
    assert_eq!(
        omasheet_interop::table_source(&csv).unwrap(),
        format!("=view data := dataframe['{}']\n\n", full.display())
    );
    // A JSON file that is not rows is said so.
    let bad = dir.join("bad.json");
    std::fs::write(&bad, "42").unwrap();
    assert!(omasheet_interop::table_source(&bad).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

fn xlsx_cache() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("omasheet-xlsx-copies-{}", std::process::id()));
        // SAFETY: once, before any workbook is read as a table.
        unsafe { std::env::set_var("OMASHEET_CACHE", dir) };
    });
}

/// The rows of a sheet of a document as the grid shows them.
fn shown_rows(doc: &omasheet_engine::Document, sheet: usize) -> Vec<Vec<String>> {
    let n = doc.row_count(sheet);
    doc.rows(sheet, 0, n)
        .into_iter()
        .map(|row| row.into_iter().map(|c| c.display).collect())
        .collect()
}

/// The view `view` as the app first declares it: each column it reads, with
/// `general` on its numbers, as an import has them.
fn declared_as_first_read(
    view: &str,
    table: &omasheet_engine::Document,
    dir: &str,
) -> omasheet_engine::Document {
    let lines: String = table.snapshot().sheets[0]
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            // A name that is no identifier is tied to one with `from`.
            let ty = omasheet_engine::doc::general_type(&c.ty);
            if c.name
                .chars()
                .all(|x| x.is_ascii_alphanumeric() || x == '_')
            {
                format!("{} : {ty}\n", c.name)
            } else {
                format!("C{i} : {ty} from '{}'\n", c.name)
            }
        })
        .collect();
    let mut doc = omasheet_engine::Document::from_text(&format!("{view}\n{lines}=end view\n"));
    doc.set_base(dir);
    assert!(
        doc.snapshot().problems.is_empty(),
        "{:?}",
        doc.snapshot().problems
    );
    doc
}

#[test]
fn a_workbook_sheet_as_a_table_shows_what_an_import_of_it_shows() {
    xlsx_cache();
    // Workbooks of values only, as another program writes them: an export
    // of the budget from before it held money, and a sample from Microsoft.
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    for (file, sheet) in [
        ("budget.xlsx", "Sales"),
        ("budget.xlsx", "Summary"),
        ("financial-sample.xlsx", "Sheet1"),
    ] {
        let bytes = std::fs::read(format!("{fixtures}/{file}")).unwrap();
        let imported = xlsx::import(&bytes, Options::default()).unwrap();
        let mut imp = omasheet_engine::Document::from_text(&imported.source);
        imp.set_base(fixtures);
        let mut table = omasheet_engine::Document::from_text(&format!(
            "=view T := dataframe['{file}#{sheet}']\n"
        ));
        table.set_base(fixtures);
        assert!(table.snapshot().problems.is_empty(), "{file}#{sheet}");
        let at = imp
            .snapshot()
            .sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(sheet))
            .expect("the sheet");
        assert_eq!(
            imp.row_count(at),
            table.row_count(0),
            "{file}#{sheet}: rows"
        );
        assert_eq!(
            imp.snapshot().sheets[at].columns.len(),
            table.snapshot().sheets[0].columns.len(),
            "{file}#{sheet}: columns"
        );
        // Every cell of every row, as it is shown.
        // A number in a column of mixed types is text in the table, so it is
        // whole there, where the import holds a number and shows it cut and
        // marked: the same digits as far as it goes.
        let view = format!("=view T := dataframe['{file}#{sheet}']\n");
        let read = declared_as_first_read(&view, &table, fixtures);
        let (imported, tabled) = (shown_rows(&imp, at), shown_rows(&read, 0));
        assert_eq!(imported.len(), tabled.len(), "{file}#{sheet}");
        for (a, b) in imported.iter().flatten().zip(tabled.iter().flatten()) {
            let same = match a.strip_suffix(omasheet_engine::value::MORE) {
                // A noise-only zero is not shown, where the text has it.
                Some(head) => {
                    b.starts_with(head.trim_end_matches('0'))
                        // Both cut, to fewer places where the whole part is
                        // long: a `Float` that is a hair over a tie rounds up
                        // where its text rounds to the even digit, so they may
                        // be a place apart.
                        || b.strip_suffix(omasheet_engine::value::MORE).is_some_and(|other| {
                            let places = head.split_once('.').map_or(0, |(_, f)| f.len());
                            match (head.parse::<f64>(), other.parse::<f64>()) {
                                (Ok(x), Ok(y)) => (x - y).abs() <= 1.0001 * 10f64.powi(-(places as i32)),
                                _ => false,
                            }
                        })
                }
                None => a == b,
            };
            assert!(same, "{file}#{sheet}: {a} is not {b}");
        }
    }
}

#[test]
fn a_workbook_sheet_with_offsets_gaps_and_every_kind_of_cell_reads_as_an_import_does() {
    use rust_xlsxwriter::ExcelDateTime;
    xlsx_cache();
    let dir = std::env::temp_dir().join(format!("omasheet-xlsx-mix-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut book = Workbook::new();
    // Nothing in the first sheet, which is not a table.
    book.add_worksheet().set_name("Empty").unwrap();
    let sheet = book.add_worksheet();
    sheet.set_name("Mix").unwrap();
    let date = Format::new().set_num_format("yyyy-mm-dd");
    let stamp = Format::new().set_num_format("yyyy-mm-dd hh:mm");
    let clock = Format::new().set_num_format("hh:mm");
    let span = Format::new().set_num_format("[h]:mm:ss");
    // The names start at C3, with two empty rows and two empty columns
    // before them.
    for (c, name) in ["Name", "When", "Clock", "Span", "Flag", "N"]
        .iter()
        .enumerate()
    {
        sheet.write_string(2, 2 + c as u16, *name).unwrap();
    }
    let day = |d: u8, h: u8, m: u8| {
        ExcelDateTime::from_ymd(2024, 3, d)
            .unwrap()
            .and_hms(u16::from(h), m, 0)
            .unwrap()
    };
    // A row of a date, a time, a duration, a flag and a whole number
    // written as a float.
    sheet.write_string(3, 2, "a").unwrap();
    sheet
        .write_datetime_with_format(3, 3, ExcelDateTime::from_ymd(2024, 3, 5).unwrap(), &date)
        .unwrap();
    sheet
        .write_datetime_with_format(3, 4, ExcelDateTime::from_hms(10, 30, 0).unwrap(), &clock)
        .unwrap();
    sheet.write_number_with_format(3, 5, 0.0625, &span).unwrap();
    sheet.write_boolean(3, 6, true).unwrap();
    sheet.write_number(3, 7, 3.0).unwrap();
    // Row 5 (index 4) is left empty.
    sheet.write_string(5, 2, "b").unwrap();
    sheet
        .write_datetime_with_format(5, 3, day(6, 12, 0), &stamp)
        .unwrap();
    sheet
        .write_datetime_with_format(5, 4, ExcelDateTime::from_hms(0, 15, 0).unwrap(), &clock)
        .unwrap();
    sheet.write_number_with_format(5, 5, 0.5, &span).unwrap();
    sheet.write_boolean(5, 6, false).unwrap();
    sheet.write_number(5, 7, 2.5).unwrap();
    // Whitespace is nothing, and cells can be missing.
    sheet.write_string(6, 2, "   ").unwrap();
    sheet
        .write_datetime_with_format(6, 3, ExcelDateTime::from_ymd(2024, 3, 7).unwrap(), &date)
        .unwrap();
    sheet.write_number(6, 7, 4.0).unwrap();
    let file = dir.join("mix.xlsx");
    book.save(&file).unwrap();

    let bytes = std::fs::read(&file).unwrap();
    let imported = xlsx::import(&bytes, Options::default()).unwrap();
    let mut imp = omasheet_engine::Document::from_text(&imported.source);
    imp.set_base(&dir);
    let mut table = omasheet_engine::Document::from_text("=view T := dataframe['mix.xlsx#Mix']\n");
    table.set_base(&dir);
    assert!(
        table.snapshot().problems.is_empty(),
        "{:?}",
        table.snapshot().problems
    );
    // The empty sheet is not one.
    assert_eq!(omasheet_engine::xlsxcopy::sheets(&file).unwrap(), ["Mix"]);
    // Bare, the first with anything in it.
    let mut bare = omasheet_engine::Document::from_text("=view T := dataframe['mix.xlsx']\n");
    bare.set_base(&dir);
    assert_eq!(shown_rows(&bare, 0), shown_rows(&table, 0));

    let at = imp
        .snapshot()
        .sheets
        .iter()
        .position(|s| s.name == "Mix")
        .expect("the sheet");
    let types: Vec<String> = table.snapshot().sheets[0]
        .columns
        .iter()
        .map(|c| c.ty.clone())
        .collect();
    // A column with a time on one of its dates is a column of date-times; a
    // 2.5 among whole numbers makes the column a decimal, as it does an
    // import.
    assert_eq!(
        types,
        [
            "String", "Datetime", "Clock", "Duration", "Boolean", "Decimal"
        ]
    );
    let read = declared_as_first_read(
        "=view T := dataframe['mix.xlsx#Mix']\n",
        &table,
        dir.to_str().expect("a path"),
    );
    let rows = shown_rows(&read, 0);
    assert_eq!(rows.len(), 4, "the empty row between is a row");
    assert_eq!(
        rows[0],
        ["a", "2024-03-05T00:00", "10:30", "PT1H30M", "true", "3"]
    );
    assert_eq!(rows[1], ["", "", "", "", "", ""]);
    assert_eq!(
        rows[2],
        ["b", "2024-03-06T12:00", "00:15", "PT12H", "false", "2.5"]
    );
    assert_eq!(rows[3], ["", "2024-03-07T00:00", "", "", "", "4"]);
    // And an import of it is the same, cell for cell.
    assert_eq!(shown_rows(&imp, at), rows);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn table_source_names_each_sheet_of_a_workbook_that_has_something_in_it_and_no_formula() {
    let dir = std::env::temp_dir().join(format!("omasheet-book-source-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut book = Workbook::new();
    book.add_worksheet().set_name("Empty").unwrap();
    for name in ["Sales", "Costs"] {
        let sheet = book.add_worksheet();
        sheet.set_name(name).unwrap();
        sheet.write_string(0, 0, "n").unwrap();
        sheet.write_number(1, 0, 1.0).unwrap();
    }
    let file = dir.join("values.xlsx");
    book.save(&file).unwrap();
    let full = std::fs::canonicalize(&file).unwrap();
    assert_eq!(
        omasheet_interop::table_source(&file).unwrap(),
        format!(
            "=view Sales := dataframe['{0}#Sales']\n\n=view Costs := dataframe['{0}#Costs']\n\n",
            full.display()
        )
    );
    // One formula, in one cell of a sheet, is not one filled down a column,
    // and a table has values and no formulas.
    let mut book = Workbook::new();
    let data = book.add_worksheet();
    data.set_name("Data").unwrap();
    data.write_string(0, 0, "n").unwrap();
    for r in 1..=50 {
        data.write_number(r, 0, f64::from(r)).unwrap();
    }
    let sums = book.add_worksheet();
    sums.set_name("Sums").unwrap();
    sums.write_string(0, 0, "total").unwrap();
    sums.write_formula(1, 0, Formula::new("=SUM(Data!A2:A51)"))
        .unwrap();
    let with = dir.join("formula.xlsx");
    book.save(&with).unwrap();
    let why = omasheet_interop::table_source(&with).unwrap_err();
    assert!(why.contains("`Sums.total`"), "{why}");
    // A workbook of values only is a table.
    let budget = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/budget.xlsx"
    ));
    assert!(omasheet_interop::table_source(budget).is_ok());
    // A formula only in the last row of a long sheet is found as well as one
    // in the first: a total at the foot of a column is a formula.
    let mut book = Workbook::new();
    let long = book.add_worksheet();
    long.set_name("Long").unwrap();
    long.write_string(0, 0, "n").unwrap();
    for r in 1..=5_000 {
        long.write_number(r, 0, f64::from(r)).unwrap();
    }
    long.write_formula(5_001, 0, Formula::new("=SUM(A2:A5001)"))
        .unwrap();
    let foot = dir.join("foot.xlsx");
    book.save(&foot).unwrap();
    assert!(omasheet_engine::xlsxcopy::has_formulas(&foot, "Long").unwrap());
    assert!(omasheet_interop::table_source(&foot).is_err());
    // Not a workbook is said so.
    let bad = dir.join("bad.xlsx");
    std::fs::write(&bad, "not a zip").unwrap();
    assert!(omasheet_interop::table_source(&bad).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A workbook of `rows` rows of Month, Revenue and Cost, and a Profit and a
/// Double that are formulas filled down, with what Excel would hold for
/// each. `tweak` may change a cell afterwards.
fn sales_workbook(
    file: &std::path::Path,
    rows: u32,
    tweak: impl FnOnce(&mut rust_xlsxwriter::Worksheet, u32),
) {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("Sales").unwrap();
    for (c, name) in ["Month", "Revenue", "Cost", "Profit", "Double"]
        .iter()
        .enumerate()
    {
        sheet.write_string(0, c as u16, *name).unwrap();
    }
    for i in 0..rows {
        let r = i + 1;
        let (revenue, cost) = (1000.0 + 100.0 * f64::from(i), 600.0 + 50.0 * f64::from(i));
        let profit = revenue - cost;
        sheet.write_string(r, 0, format!("m{i}")).unwrap();
        sheet.write_number(r, 1, revenue).unwrap();
        sheet.write_number(r, 2, cost).unwrap();
        sheet
            .write_formula(
                r,
                3,
                Formula::new(format!("=B{0}-C{0}", r + 1)).set_result(profit.to_string()),
            )
            .unwrap();
        sheet
            .write_formula(
                r,
                4,
                Formula::new(format!("=D{0}*2", r + 1)).set_result((profit * 2.0).to_string()),
            )
            .unwrap();
    }
    tweak(sheet, rows);
    book.save(file).unwrap();
}

#[test]
fn a_workbook_whose_formulas_are_filled_down_its_columns_is_tables_with_calculated_columns() {
    xlsx_cache();
    let dir = std::env::temp_dir().join(format!("omasheet-fills-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sales.xlsx");
    sales_workbook(&file, 30, |_, _| {});
    let full = std::fs::canonicalize(&file).unwrap();

    let text = omasheet_interop::table_source(&file).unwrap();
    assert_eq!(
        text,
        format!(
            "=view Sales := dataframe['{}#Sales']\n\n\
             Month   : String\n\
             Revenue : Integer[general]\n\
             Cost    : Integer[general]\n\
             Profit  := Revenue - Cost\n\
             Double  := Profit * 2\n\n=end view\n",
            full.display()
        )
    );

    // It is a document that shows what the workbook shows: the columns it
    // declares and calculates, and no more, and every row.
    let mut doc = omasheet_engine::Document::from_text(&text);
    doc.set_base(&dir);
    assert!(
        doc.snapshot().problems.is_empty(),
        "{:?}",
        doc.snapshot().problems
    );
    let columns: Vec<_> = doc.snapshot().sheets[0]
        .columns
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(columns, ["Month", "Revenue", "Cost", "Profit", "Double"]);
    let rows = shown_rows(&doc, 0);
    assert_eq!(rows.len(), 30);
    assert_eq!(rows[0], ["m0", "1000", "600", "400", "800"]);
    assert_eq!(rows[29], ["m29", "3900", "2050", "1850", "3700"]);
    // A formula in one cell, held to nothing, is not that.
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_workbook_with_a_formula_that_is_not_filled_down_a_column_is_imported_not_read_as_tables() {
    xlsx_cache();
    let dir = std::env::temp_dir().join(format!("omasheet-not-fills-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let why = |name: &str, rows, tweak: &dyn Fn(&mut rust_xlsxwriter::Worksheet, u32)| {
        let file = dir.join(name);
        sales_workbook(&file, rows, |sheet, n| tweak(sheet, n));
        omasheet_interop::table_source(&file).unwrap_err()
    };
    // A total at the foot of a column: a formula in one row of it.
    let e = why("total.xlsx", 30, &|sheet, n| {
        sheet
            .write_formula(
                n + 1,
                1,
                Formula::new(format!("=SUM(B2:B{})", n + 1)).set_result("0"),
            )
            .unwrap();
    });
    assert!(e.contains("not one formula down every row"), "{e}");
    // A column that changes its formula part way down.
    let e = why("changes.xlsx", 30, &|sheet, _| {
        sheet
            .write_formula(15, 3, Formula::new("=B16+C16").set_result("0"))
            .unwrap();
    });
    assert!(e.contains("not one formula down every row"), "{e}");
    // A formula a table cannot hold to what the workbook has: Excel says
    // 400 for the first row and the translation gives 400, but this row it
    // holds something else.
    let e = why("differs.xlsx", 30, &|sheet, _| {
        sheet
            .write_formula(10, 3, Formula::new("=B11-C11").set_result("12345"))
            .unwrap();
    });
    assert!(e.contains("does not give what the workbook holds"), "{e}");
    // A formula with no translation, the same on every row.
    let e = why("untranslated.xlsx", 30, &|sheet, _| {
        for r in 1..=30 {
            sheet
                .write_formula(
                    r,
                    4,
                    Formula::new(format!("=ISFORMULA(B{})", r + 1)).set_result("FALSE"),
                )
                .unwrap();
        }
    });
    assert!(e.contains("no translation"), "{e}");
    // (A quotient used to be the formula Polars would not calculate whole;
    // it is lowered now, rounded to eighteen places, and so is held to the workbook.)
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn parquet_keeps_a_fraction_exact_as_num_and_den() {
    // A `Fraction` is a struct of two strings, so a googol and its
    // reciprocal come back to the digit (decimal-and-fraction T13).
    let file = "=sheet T\n\nF : Fraction\n\n| F |\n| --- |\n| 1/3 |\n| = (10**100).Fraction() |\n| = 1/10**100 |\n| -7/2 |\n\n=end sheet\n";
    let out = parquet_of(file, None);
    assert!(out.notices.is_empty(), "{:?}", out.notices);
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    lints(&back.source);
    assert!(back.source.contains("F : Fraction"), "{}", back.source);
    assert_eq!(eval(&back.source, "t[F; 0]"), "1/3");
    assert_eq!(
        eval(&back.source, "t[F; 1]"),
        format!("1{}", "0".repeat(100))
    );
    assert_eq!(eval(&back.source, "t[F; 2] * t[F; 1]"), "1");
    assert_eq!(eval(&back.source, "t[F; 3]"), "-7/2");
}

#[test]
fn parquet_decimal_flag_writes_a_fraction_as_a_float_and_says_so() {
    let file = "=sheet T\n\nF : Fraction\n\n| F |\n| --- |\n| 1/3 |\n\n=end sheet\n";
    let out = parquet::export_with("file.omx", file, None, options(), false, true).unwrap();
    assert_eq!(out.notices.len(), 1, "{:?}", out.notices);
    let back = parquet::import("t", &out.files[0].bytes).expect("imports");
    assert!(back.source.contains("F : Float"), "{}", back.source);
}

#[test]
fn a_point_column_is_written_as_geoparquet_and_read_back() {
    let text = "=sheet T\n\nA : GPS\nB : GPS_PointXYZ\nC : GPS_PointXYZM\n\n\
        | A | B | C |\n| - | - | - |\n\
        | -0.1278,51.5074 | -0.1278,51.5074,35.2 | -0.1278,51.5074,35.2,12.0 |\n\
        |  |  |  |\n\n=end sheet\n";
    let out = parquet_of(text, None);
    let bytes = &out.files[0].bytes;
    // The file's `geo` metadata names each as a point of its own geometry type.
    let raw = String::from_utf8_lossy(bytes);
    for want in [
        r#""primary_column":"A""#,
        r#""A":{"encoding":"point","geometry_types":["Point"]}"#,
        r#""B":{"encoding":"point","geometry_types":["Point Z"]}"#,
        r#""C":{"encoding":"WKB","geometry_types":["Point ZM"]}"#,
    ] {
        assert!(raw.contains(want), "no {want} in the geo metadata");
    }
    // And it comes back as the same types and the same points, the empty
    // row empty.
    let back = parquet::import("t", bytes).expect("imports");
    for want in [": GPS", ": GPS_PointXYZ", ": GPS_PointXYZM"] {
        assert!(back.source.contains(want), "{want}:\n{}", back.source);
    }
    assert!(
        back.source.contains("-0.1278,51.5074,35.2,12.0"),
        "{}",
        back.source
    );
    assert!(back.notices.is_empty(), "{:?}", back.notices);
}

#[test]
fn geoparquet_of_another_tool_is_read_by_its_geo_metadata() {
    use omasheet_engine::geoparquet::point_wkb;
    use polars::prelude::*;
    // Two points of well-known binary, in either byte order, as GeoPandas
    // writes them, and a column of polygons that is not read.
    let big_endian: Vec<u8> = {
        let mut b = vec![0u8, 0, 0, 0, 1];
        b.extend(2.3522f64.to_be_bytes());
        b.extend(48.8566f64.to_be_bytes());
        b
    };
    let little = point_wkb(&omasheet_engine::omx::Gps::xy(-0.1278, 51.5074).unwrap());
    let rows: Vec<Option<&[u8]>> = vec![Some(&little), Some(&big_endian)];
    let geometry: BinaryChunked = rows.into_iter().collect_ca("geometry".into());
    let shape: BinaryChunked = vec![Some(&b"not a point"[..]), None]
        .into_iter()
        .collect_ca("shape".into());
    let mut df = DataFrame::new_infer_height(vec![
        geometry.into_series().into_column(),
        shape.into_series().into_column(),
    ])
    .unwrap();
    let geo = r#"{"version":"1.1.0","primary_column":"geometry","columns":{"geometry":{"encoding":"WKB","geometry_types":["Point"],"crs":null},"shape":{"encoding":"WKB","geometry_types":["Polygon"]}}}"#;
    let mut bytes = Vec::new();
    ParquetWriter::new(&mut bytes)
        .with_key_value_metadata(Some(KeyValueMetadata::from_static(vec![(
            "geo".to_string(),
            geo.to_string(),
        )])))
        .finish(&mut df)
        .unwrap();
    let back = parquet::import("t", &bytes).expect("imports");
    assert!(back.source.contains("geometry : GPS"), "{}", back.source);
    assert!(back.source.contains("-0.1278,51.5074"), "{}", back.source);
    assert!(back.source.contains("2.3522,48.8566"), "{}", back.source);
    assert!(
        back.notices
            .iter()
            .any(|n| n.contains("only GeoParquet points") && n.contains("shape")),
        "{:?}",
        back.notices
    );
}

#[test]
fn geopandas_geoparquet_points_are_read_in_both_encodings() {
    // Written by GeoPandas (its test data, GeoParquet 1.1.0): Well-Known
    // Binary and the native encoding, with `POINT EMPTY` and null rows.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    for file in [
        "geopandas-points-wkb.parquet",
        "geopandas-points-native.parquet",
    ] {
        let bytes = std::fs::read(format!("{dir}/{file}")).unwrap();
        let back = parquet::import("t", &bytes).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(
            back.source.contains("geometry : GPS"),
            "{file}:\n{}",
            back.source
        );
        assert!(
            back.source.contains("30.0,10.0"),
            "{file}:\n{}",
            back.source
        );
        assert!(
            back.source.contains("40.0,40.0"),
            "{file}:\n{}",
            back.source
        );
        assert!(back.notices.is_empty(), "{file}: {:?}", back.notices);
    }
}

#[test]
fn native_points_as_polars_writes_them_are_read() {
    // Written by GeoPolars 0.1.0 through Polars: GeoParquet 1.1's native
    // `point`, the struct marked with GeoArrow's extension type.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let bytes = std::fs::read(format!("{dir}/polars-points-native.parquet")).unwrap();
    let back = parquet::import("t", &bytes).expect("imports");
    assert!(back.source.contains(": GPS_PointXYZ"), "{}", back.source);
    assert!(
        back.source.contains("-4.2202,56.5452,1214.0"),
        "{}",
        back.source
    );
    assert!(back.notices.is_empty(), "{:?}", back.notices);
}
