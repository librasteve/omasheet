// Copyright (c) 2026 Stephen Roe

//! The `omasheet` binary, end to end: the `cli` spec scenarios and the
//! `examples/` corpus compared with its expected output.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// The `omasheet` program. It belongs to another package, the app, so it is
/// built here before the first test that runs it, and cargo says where it put
/// it: the test's own directory is no guide, as newer cargos keep test
/// executables apart from the binaries.
fn program() -> PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let mut cargo = Command::new(env!("CARGO"));
            cargo.args([
                "build",
                "--quiet",
                "--package",
                "omasheet-ui",
                "--message-format=json",
            ]);
            if !cfg!(debug_assertions) {
                cargo.arg("--release");
            }
            let built = cargo.current_dir(root()).output().unwrap();
            assert!(built.status.success(), "could not build omasheet");
            let name = format!("omasheet{}", std::env::consts::EXE_SUFFIX);
            String::from_utf8_lossy(&built.stdout)
                .lines()
                .filter_map(|line| {
                    let rest = line.split("\"executable\":\"").nth(1)?;
                    let path = rest.split('"').next()?.replace("\\\\", "\\");
                    let path = PathBuf::from(path);
                    (path.file_name()? == name.as_str()).then_some(path)
                })
                .next_back()
                .expect("cargo built no omasheet")
        })
        .clone()
}

fn omasheet(args: &[&str]) -> Output {
    // No cache of rates: an example's money is worked out at the rates
    // bundled in the program, which are the same on every machine.
    Command::new(program())
        .args(args)
        .env("XDG_CACHE_HOME", root().join("target/no-rates-cache"))
        .current_dir(root())
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn version() {
    let out = omasheet(&["--version"]);
    assert!(out.status.success());
    assert!(stdout(&out).starts_with("omasheet "));
}

#[test]
fn examples_match_their_expected_output() {
    let dir = root().join("examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "omx") {
            continue;
        }
        let before = std::fs::read(&path).unwrap();
        // A column's format shows its numbers as the locale writes them:
        // the `C` locale writes them as the expected output does.
        let out = Command::new(program())
            .args(["print", "--seed", "1", path.to_str().unwrap()])
            .current_dir(root())
            .env("LC_ALL", "C")
            // And the rates bundled in the program, not a cache of later ones.
            .env("XDG_CACHE_HOME", root().join("target/no-rates-cache"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{}: {}", path.display(), stderr(&out));
        let expected = std::fs::read_to_string(path.with_extension("expected")).unwrap();
        assert_eq!(stdout(&out), expected, "{}", path.display());
        // Viewing a file never modifies it.
        assert_eq!(std::fs::read(&path).unwrap(), before);
        seen += 1;
    }
    assert!(seen >= 3);
}

#[test]
fn eval_pure_arithmetic() {
    let out = omasheet(&["eval", "1.0/3 + 1.0/3"]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), "0.666666666666666666\n");
    let out = omasheet(&["eval", "1/3 + 1/3"]);
    assert_eq!(stdout(&out), "2/3\n");
    let out = omasheet(&["eval", "0.1 + 0.2"]);
    assert_eq!(stdout(&out), "0.3\n");
    // A Num is cut to three places and marked; a large Integer is shown in e
    // notation, unless it is asked for in full.
    let out = omasheet(&["eval", "sqrt(2)"]);
    assert_eq!(stdout(&out), "1.4142135623730951e0\n");
    let out = omasheet(&["eval", "2 ** 64"]);
    assert_eq!(stdout(&out), "18446744073709551616/1\n");
    let out = omasheet(&["eval", "--exact", "2 ** 64"]);
    assert_eq!(stdout(&out), "18446744073709551616\n");
}

#[test]
fn arcsin_and_arccos_beyond_one_are_complex() {
    let ty = |e: &str| stdout(&omasheet(&["eval", e])).trim().to_string();
    assert_eq!(ty("arcsin(2).type()"), "Complex");
    assert_eq!(ty("arccos(-4).type()"), "Complex");
    assert_eq!(ty("arcsin(0.5).type()"), "Angle");
    assert_eq!(ty("arccos(1).type()"), "Angle");
    assert_eq!(ty("arctan(2).type()"), "Angle");
}

#[test]
fn eval_against_a_file() {
    let expr = "Orders[Total; Region == 'US'].sum()";
    let flag = omasheet(&["eval", "--file", "examples/orders.omx", expr]);
    let positional = omasheet(&["eval", "examples/orders.omx", expr]);
    assert_eq!(stdout(&flag), "74.47USD\n");
    assert_eq!(stdout(&positional), "74.47USD\n");
}

#[test]
fn eval_from_standard_input() {
    let mut child = Command::new(program())
        .args(["eval", "--file", "examples/budget.omx"])
        .current_dir(root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Sales.Revenue.mean()\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(stdout(&out), "11733.33USD\n");
}

#[test]
fn lint_clean_file() {
    let out = omasheet(&["lint", "examples/budget.omx"]);
    assert!(out.status.success());
    assert!(stdout(&out).is_empty() && stderr(&out).is_empty());
}

#[test]
fn lint_reports_a_located_type_error() {
    let path = std::env::temp_dir().join(format!("omasheet-lint-{}.omx", std::process::id()));
    std::fs::write(
        &path,
        "=sheet Sales\n\nMonth | Revenue | Bad\nJan | 100 | *\n\nBad := Revenue + Month\n\n=end sheet\n",
    )
    .unwrap();
    let out = omasheet(&["lint", path.to_str().unwrap()]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(
        err.contains(".omx:6:8: error: cannot apply `+` to Integer and String"),
        "{err}"
    );
    assert!(err.contains("6 | Bad := Revenue + Month"), "{err}");
}

#[test]
fn a_command_needs_no_display() {
    let out = Command::new(program())
        .args(["eval", "1/3 + 1/6"])
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "1/2\n");
}

#[test]
fn missing_file_is_a_usage_error() {
    let out = omasheet(&["print", "no-such-file.omx"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn now_can_be_given() {
    let out = omasheet(&["eval", "--now", "2026-10-08T17:47", "now() + 60"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "2026-10-08T17:48\n");
    let out = omasheet(&["eval", "--now", "2026-10-08", "today().weekday()"]);
    assert_eq!(stdout(&out), "4\n");
    let out = omasheet(&["eval", "--now", "tomorrow", "today()"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("is not a date-time"));
}

#[test]
fn dates_are_iso_unless_the_locale_is_asked_for() {
    let run = |locale: &str, args: &[&str]| {
        let out = Command::new(program())
            .args(args)
            .env("LC_ALL", locale)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        stdout(&out)
    };
    let expr = "2026-10-08 + 17:47";
    assert_eq!(run("en_US.UTF-8", &["eval", expr]), "2026-10-08T17:47\n");
    // The C locale has no style of its own.
    assert_eq!(run("C", &["eval", "--locale", expr]), "2026-10-08T17:47\n");
    // Other locales are only there if the machine has them installed.
    let shown = run("en_GB.UTF-8", &["eval", "--locale", expr]);
    assert!(
        ["08/10/2026 17:47\n", "2026-10-08T17:47\n"].contains(&shown.as_str()),
        "{shown}"
    );
}

#[test]
fn time_zones_can_be_given() {
    let expr = "2025-07-15T12:00.convert_time_zone('Asia/Tokyo')";
    let out = omasheet(&["eval", "--zone", "Europe/London", expr]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "2025-07-15T20:00+09:00\n");
    let out = omasheet(&["eval", "--zone", "America/New_York", expr]);
    assert_eq!(stdout(&out), "2025-07-16T01:00+09:00\n");
    let out = omasheet(&["eval", "--zone", "Mars/Base", "1"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("there is no time zone `Mars/Base`"));
}

// ---- import, export, render ------------------------------------------------

/// A directory of its own for a test to write in.
fn scratch(name: &str) -> PathBuf {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn path(dir: &std::path::Path, file: &str) -> String {
    dir.join(file).to_string_lossy().into_owned()
}

#[test]
fn export_writes_beside_the_file_and_leaves_it_alone() {
    let dir = scratch("export");
    let file = path(&dir, "budget.omx");
    // A budget of plain numbers: a workbook has no type for money, which it
    // holds as text.
    std::fs::copy(root().join("omasheet-cli/tests/fixtures/budget.omx"), &file).unwrap();
    let before = std::fs::read(&file).unwrap();

    let out = omasheet(&["export", &file, "--xlsx"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(dir.join("budget.xlsx").exists());
    // A margin is a quotient to eighteen places, more than a workbook's
    // double holds, and the note says so.
    assert!(stderr(&out).contains("exact rationals"), "{}", stderr(&out));

    let out = omasheet(&["export", &file, "--csv"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(dir.join("budget.Sales.csv").exists());
    assert!(dir.join("budget.Summary.csv").exists());

    let out = omasheet(&["export", &file, "--csv", "--sheet", "Sales"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let csv = std::fs::read_to_string(dir.join("budget.csv")).unwrap();
    assert!(
        csv.starts_with(
            "Month,Closed,Revenue,Cost,Profit,Tax,Margin,Growth\nJan,2025-02-03T17:30,10000,"
        ),
        "{csv}"
    );

    // JSON holds every sheet in the one file, and comes back as a file.
    let out = omasheet(&["export", &file, "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let json = std::fs::read_to_string(dir.join("budget.json")).unwrap();
    assert!(
        json.starts_with("{\n  \"Sales\": [\n    {\"Month\": \"Jan\", \"Closed\": \"2025-02-03T17:30\", \"Revenue\": 10000,"),
        "{json}"
    );
    let out = omasheet(&["import", &path(&dir, "budget.json")]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out)
            .starts_with("=sheet Sales\n\nClosed  : Datetime\nRevenue : Integer[general]\n"),
        "{}",
        stdout(&out)
    );
    assert!(
        stdout(&out).contains("\n=sheet Summary\n"),
        "{}",
        stdout(&out)
    );
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn export_needs_a_format_and_a_file_that_compiles() {
    let out = omasheet(&["export", "examples/budget.omx"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("--xlsx, --csv, --json or --parquet"),
        "{}",
        stderr(&out)
    );

    let out = omasheet(&["export", "examples/budget.omx", "--csv", "--sheet", "Costs"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("no sheet `Costs`"),
        "{}",
        stderr(&out)
    );

    let dir = scratch("export-bad");
    let file = path(&dir, "bad.omx");
    std::fs::write(&file, "=sheet T\n\nA\n= Nope\n\n=end sheet\n").unwrap();
    let out = omasheet(&["export", &file, "--xlsx"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("bad.omx:4:3: error:"),
        "{}",
        stderr(&out)
    );
    assert!(!dir.join("bad.xlsx").exists());
}

#[test]
fn import_reads_what_export_wrote() {
    let dir = scratch("import");
    let file = path(&dir, "budget.omx");
    // A budget of plain numbers: a workbook has no type for money, which it
    // holds as text.
    std::fs::copy(root().join("omasheet-cli/tests/fixtures/budget.omx"), &file).unwrap();
    assert!(omasheet(&["export", &file, "--xlsx"]).status.success());

    let back = path(&dir, "back.omx");
    let out = omasheet(&["import", &path(&dir, "budget.xlsx"), "-o", &back]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "");
    assert!(omasheet(&["lint", &back]).status.success());
    let total = omasheet(&["eval", &back, "Sales.Profit.sum()"]);
    assert_eq!(stdout(&total), "14700.0\n");

    let csv = path(&dir, "sales.csv");
    std::fs::write(&csv, "Month,Unit Price\nJan,19.99\n").unwrap();
    let out = omasheet(&["import", &csv]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "=sheet sales\n\nUnitPrice : Decimal[general]\n\n| Month | UnitPrice |\n| ----- | --------- |\n| Jan   | 19.99     |\n\n=end sheet\n"
    );
    assert_eq!(stderr(&out), "note: `Unit Price` was renamed `UnitPrice`\n");
}

#[test]
fn import_of_a_big_json_prints_a_table_for_each_sheet_and_they_read_through_copies() {
    let dir = scratch("import-big-json");
    let mut rows = String::new();
    let mut n = 0u64;
    while rows.len() <= 4 * 1024 * 1024 {
        if n > 0 {
            rows.push(',');
        }
        rows.push_str(&format!("{{\"N\": {n}, \"Name\": \"row {n}\"}}"));
        n += 1;
    }
    let big = path(&dir, "big.json");
    std::fs::write(
        &big,
        format!("{{\"Rows\": [{rows}], \"Other sheet\": [{{\"A\": 1}}, {{\"A\": 2}}]}}"),
    )
    .unwrap();

    // Refused, with a line for each sheet, which a source names by `#`.
    let out = omasheet(&["import", &big]);
    assert!(!out.status.success());
    let lines = stdout(&out);
    let full = std::fs::canonicalize(&big).unwrap();
    assert_eq!(
        lines,
        format!(
            "=view Rows := dataframe['{0}#Rows']\n\n=view OtherSheet := dataframe['{0}#Other sheet']\n\n",
            full.display()
        )
    );
    assert!(
        stderr(&out).contains("too big to import"),
        "{}",
        stderr(&out)
    );

    // And the lines read each sheet through a copy in the cache.
    let file = path(&dir, "big.omx");
    std::fs::write(&file, &lines).unwrap();
    for (expr, expect) in [
        ("Rows.N.count()", n.to_string()),
        ("OtherSheet.A.sum()", "3".into()),
    ] {
        let out = Command::new(program())
            .args(["eval", "--file", &file, expr])
            .env("OMASHEET_CACHE", dir.join("cache"))
            .current_dir(root())
            .output()
            .unwrap();
        assert!(out.status.success(), "{expr}: {}", stderr(&out));
        assert_eq!(stdout(&out).trim(), expect, "{expr}");
    }

    // A bare list is one table, named by the file alone.
    let list = path(&dir, "list.json");
    let mut text = String::from("[");
    let mut m = 0u64;
    while text.len() <= 4 * 1024 * 1024 {
        if m > 0 {
            text.push(',');
        }
        text.push_str(&format!("{{\"N\": {m}}}"));
        m += 1;
    }
    text.push(']');
    std::fs::write(&list, text).unwrap();
    let out = omasheet(&["import", &list]);
    assert!(!out.status.success());
    let full = std::fs::canonicalize(&list).unwrap();
    assert_eq!(
        stdout(&out),
        format!("=view list := dataframe['{}']\n\n", full.display())
    );

    // A small JSON file is imported as text, as before.
    let small = path(&dir, "small.json");
    std::fs::write(&small, r#"[{"N": 1}]"#).unwrap();
    let out = omasheet(&["import", &small]);
    assert!(out.status.success(), "{}", stderr(&out));
}

/// A workbook over the size at which one is read as tables, of text that
/// does not compress: a few cells of a great many characters, so that it is
/// big without being slow to make.
fn big_workbook(file: &str) {
    use rust_xlsxwriter::Workbook;
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("Data").unwrap();
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    // Printable characters but for the three XML has a use for.
    let alphabet: Vec<char> = (33u8..127)
        .map(char::from)
        .filter(|c| !matches!(c, '&' | '<' | '>' | '"' | '\'' | '=' | '#' | '|' | '`'))
        .collect();
    let mut text = || {
        (0..1_000)
            .map(|_| {
                x = x
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                alphabet[(x >> 33) as usize % alphabet.len()]
            })
            .collect::<String>()
    };
    sheet.write_string(0, 0, "Text").unwrap();
    for r in 1..=6_000 {
        sheet.write_string(r, 0, text()).unwrap();
    }
    book.save(file).unwrap();
}

#[test]
fn import_of_a_big_workbook_of_values_prints_a_table_for_each_sheet() {
    let dir = scratch("import-big-xlsx");
    let values = path(&dir, "values.xlsx");
    big_workbook(&values);
    assert!(std::fs::metadata(&values).unwrap().len() > 4 * 1024 * 1024);

    // Values only: refused, with the line to paste, and it reads.
    let out = omasheet(&["import", &values]);
    assert!(!out.status.success());
    let full = std::fs::canonicalize(&values).unwrap();
    assert_eq!(
        stdout(&out),
        format!("=view Data := dataframe['{}#Data']\n\n", full.display())
    );
    assert!(
        stderr(&out).contains("too big to import"),
        "{}",
        stderr(&out)
    );
    let file = path(&dir, "values.omx");
    std::fs::write(&file, stdout(&out)).unwrap();
    let out = Command::new(program())
        .args(["eval", "--file", &file, "Data.Text.count()"])
        .env("OMASHEET_CACHE", dir.join("cache"))
        .current_dir(root())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out).trim(), "6000");

    // A workbook with a formula in it is imported and not refused, since a
    // table would lose the formula: `table_source` says so for it, and it is
    // tested there (`table_source_names_each_sheet_of_a_workbook...`). It is
    // not done here, where importing a workbook over the size takes a minute
    // in a build with no optimisation.
}

#[test]
fn a_csv_view_keeps_every_digit_of_a_long_decimal() {
    let dir = scratch("view-long-decimal");
    let csv = path(&dir, "t.csv");
    std::fs::write(&csv, "A,B\n19.99,1.5\n0.12345678901234567890123,2.5\n").unwrap();
    let file = path(&dir, "v.omx");
    std::fs::write(&file, format!("=view T := dataframe['{csv}']\n")).unwrap();
    let run = |expr: &str| {
        let out = Command::new(program())
            .args(["eval", "--file", &file, expr])
            .env("OMASHEET_CACHE", dir.join("cache"))
            .current_dir(root())
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        stdout(&out).trim().to_string()
    };
    // More than 18 places is text, which drops nothing; a float would.
    assert_eq!(run("T[A; 1]"), "0.12345678901234567890123");
    assert_eq!(run("T[A; 1].type()"), "String");
    // The column that fits is a `Decimal`.
    assert_eq!(run("T[B; 0].type()"), "Decimal");
}

#[test]
fn import_of_a_big_csv_prints_the_table_that_reads_it_instead() {
    let dir = scratch("import-big");
    let mut csv = String::from("N,Name\n");
    let mut n = 0u64;
    while csv.len() <= 4 * 1024 * 1024 {
        csv.push_str(&format!("{n},row {n}\n"));
        n += 1;
    }
    let big = path(&dir, "big.csv");
    std::fs::write(&big, &csv).unwrap();

    // Refused, with the line to paste and why.
    let out = omasheet(&["import", &big]);
    assert!(!out.status.success());
    let line = stdout(&out);
    let full = std::fs::canonicalize(&big).unwrap();
    assert_eq!(
        line,
        format!("=view big := dataframe['{}']\n\n", full.display())
    );
    assert!(
        stderr(&out).contains("too big to import"),
        "{}",
        stderr(&out)
    );

    // And the line reads every row of it, through a copy in the cache.
    let file = path(&dir, "big.omx");
    std::fs::write(&file, &line).unwrap();
    let out = Command::new(program())
        .args(["eval", "--file", &file, "big.N.count()"])
        .env("OMASHEET_CACHE", dir.join("cache"))
        .current_dir(root())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out).trim(), n.to_string());

    // A small CSV is imported as text, as before.
    let small = path(&dir, "small.csv");
    std::fs::write(&small, "N,Name\n1,one\n").unwrap();
    let out = omasheet(&["import", &small]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("=sheet small"), "{}", stdout(&out));
}

#[test]
fn import_says_what_it_can_read() {
    let out = omasheet(&["import", "README.md"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("(.xlsx), a CSV file (.csv), JSON (.json) or Parquet (.parquet)"),
        "{}",
        stderr(&out)
    );

    let dir = scratch("import-bad");
    let book = path(&dir, "not.xlsx");
    std::fs::write(&book, "hello").unwrap();
    let out = omasheet(&["import", &book]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("it is not a workbook"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn render_matches_the_expected_report() {
    let out = omasheet(&["render", "examples/report.md"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let expected = std::fs::read_to_string(root().join("examples/report.expected")).unwrap();
    assert_eq!(stdout(&out), expected);
    assert!(!expected.contains("{{ S"), "{expected}");
}

#[test]
fn render_writes_html() {
    let dir = scratch("render");
    let page = path(&dir, "report.html");
    let out = omasheet(&["render", "examples/report.md", "--html", "-o", &page]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "");
    let html = std::fs::read_to_string(&page).unwrap();
    assert!(html.contains("<title>First quarter</title>"), "{html}");
    assert!(
        html.contains("Revenue for the quarter was $35200.00"),
        "{html}"
    );
    // Money keeps its format, in the text and in each row of a table: its sign,
    // to two places.
    assert!(
        html.contains("<td style=\"text-align: right\">$5700.00</td>"),
        "{html}"
    );
}

/// The same gap on the way out to a file: `export` did not set the base
/// either, so a table's rows were looked for in the working directory.
#[test]
fn export_writes_the_rows_a_table_reads() {
    let dir = scratch("export_table");
    std::fs::write(
        path(&dir, "rows.omx"),
        "=sheet Sales\n\nMonth | Revenue | Cost\nJan | 10000 | 6000\nFeb | 12000 | 7000\n\n=end sheet\n",
    )
    .unwrap();
    let out = omasheet(&[
        "export",
        "--parquet",
        &path(&dir, "rows.omx"),
        "-o",
        &path(&dir, "sales.parquet"),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    std::fs::write(
        path(&dir, "table.omx"),
        "=view Sales := dataframe['sales.parquet']\n\n\
         Month   : String\nRevenue : Integer\nCost    : Integer\n\n\
         Profit := Revenue - Cost\n\n=end view\n",
    )
    .unwrap();
    let csv = path(&dir, "out.csv");
    let out = omasheet(&["export", "--csv", &path(&dir, "table.omx"), "-o", &csv]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = std::fs::read_to_string(&csv).unwrap();
    assert!(text.contains("Jan,10000,6000,4000"), "{text}");
    assert!(text.contains("Feb,12000,7000,5000"), "{text}");
}

/// D62: the render path builds an engine of its own, and built one that
/// had not read a table's rows, so a document showed a table as empty.
#[test]
fn render_shows_the_rows_a_table_reads() {
    let dir = scratch("render_table");
    // A sheet of rows, written out as the Parquet a table reads.
    std::fs::write(
        path(&dir, "rows.omx"),
        "=sheet Sales\n\nMonth | Revenue | Cost\nJan | 10000 | 6000\nFeb | 12000 | 7000\n\n=end sheet\n",
    )
    .unwrap();
    let out = omasheet(&[
        "export",
        "--parquet",
        &path(&dir, "rows.omx"),
        "-o",
        &path(&dir, "sales.parquet"),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));

    // A table over it, with a formula, and a document that asks for both.
    std::fs::write(
        path(&dir, "table.omx"),
        "=view Sales := dataframe['sales.parquet']\n\n\
         Month   : String\nRevenue : Integer\nCost    : Integer\n\n\
         Profit := Revenue - Cost\n\n=end view\n",
    )
    .unwrap();
    std::fs::write(
        path(&dir, "doc.md"),
        "---\nfiles: [table.omx]\n---\n\n\
         Profit was {{ Sales.Profit.sum() }} over {{ Sales.Month.count() }} months.\n",
    )
    .unwrap();

    let out = omasheet(&["render", &path(&dir, "doc.md")]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Profit was 9000 over 2 months."), "{text}");
}

#[test]
fn render_reports_where_in_the_document() {
    let dir = scratch("render-bad");
    let doc = path(&dir, "bad.md");
    std::fs::write(&doc, "---\nfiles: [missing.omx]\n---\nHello\n").unwrap();
    let out = omasheet(&["render", &doc]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("bad.md:2:9: error: cannot read `missing.omx`"),
        "{}",
        stderr(&out)
    );

    std::fs::write(&doc, "Total: {{ Sales.Revenue.sum() }}\n").unwrap();
    let out = omasheet(&["render", &doc]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout(&out), "");
    assert!(
        stderr(&out).contains("bad.md:1:11: error:"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn render_matches_the_expected_plots() {
    let out = omasheet(&["render", "examples/plots-report.md"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let expected = std::fs::read_to_string(root().join("examples/plots-report.expected")).unwrap();
    assert_eq!(stdout(&out), expected);
    assert_eq!(expected.matches("<svg").count(), 18);
}

#[test]
fn code_in_notes_is_extracted_and_never_over_the_file() {
    let dir = scratch("code");
    let file = path(&dir, "tool.omx");
    let text = "=note\n\n```python\nprint('hi')\n```\n\n=end note\n";
    std::fs::write(&file, text).unwrap();

    let out = omasheet(&["code", &file]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "print('hi')\n");

    let script = path(&dir, "tool.py");
    std::fs::write(&script, "kept").unwrap();
    let out = omasheet(&["code", &file, "--lang", "sh", "-o", &script]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(std::fs::read_to_string(&script).unwrap(), "kept");

    let out = omasheet(&["code", &file, "-o", &script]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(std::fs::read_to_string(&script).unwrap(), "print('hi')\n");

    let out = omasheet(&["code", &file, "-o", &file]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}
