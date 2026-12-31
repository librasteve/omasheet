// Copyright (c) 2026 Stephen Roe

//! The `omasheet` command: its commands, and what it is given to open in
//! the app when there is none.

pub mod filetypes;

use clap::{Args, Parser, Subcommand};
use omasheet_engine::omx::date::{self, Style};
use omasheet_engine::zone::Zone;
use omasheet_engine::{Options, Outcome, locale};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "omasheet",
    version,
    about = "A text-native spreadsheet: open a file in the app, or print, evaluate, check, import, export and render .omx files, or print the code in their notes",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// An .omx file, XLSX Workbook, CSV file or Parquet file to open in the
    /// app; a new file if none is given
    file: Option<PathBuf>,
}

#[derive(Args)]
struct Env {
    /// Show dates and times the way this machine's locale writes them,
    /// rather than as the file does (2025-01-31, 17:05), and date-times on
    /// this machine's clocks rather than those of the file's time zone
    #[arg(long)]
    locale: bool,

    /// What `today()` and `now()` give, in place of the clock
    #[arg(long, value_name = "DATETIME")]
    now: Option<String>,

    /// What seeds `rand`, `roll` and `pick`, in place of the clock, so that a
    /// run can be repeated
    #[arg(long, value_name = "NUMBER")]
    seed: Option<u64>,

    /// The time zone of this machine, in place of the one it is set to; it
    /// is also the zone of a file that names none
    #[arg(long, value_name = "ZONE")]
    zone: Option<String>,

    /// Show every floating-point number in full (1.4142135623730951),
    /// rather than cut to three digits after the decimal point
    /// (1.414·); exact numbers are always in full (19.99, 1/3)
    #[arg(long)]
    exact: bool,
}

impl Env {
    fn options(&self) -> Result<Options, ExitCode> {
        let mut options = Options {
            exact: self.exact,
            // A column's format shows its numbers as the locale writes
            // them, with or without `--locale`.
            numbers: Some(locale::os_numbers()),
            // And its dates with the names of days and months it has.
            names: locale::os_names(),
            ..Options::default()
        };
        if self.locale {
            options.style = locale::os_style();
            options.local = true;
        }
        if let Some(name) = &self.zone {
            options.zone = Some(Zone::named(name).ok_or_else(|| {
                eprintln!(
                    "omasheet: there is no time zone `{name}`; use a name such as Europe/London"
                );
                ExitCode::from(2)
            })?);
        }
        options.seed = self.seed;
        if let Some(text) = &self.now {
            let iso = Style::ISO;
            let day = || Some(iso.parse_date(text)? as i64 * date::DAY_MICROS);
            options.now = Some(iso.parse_datetime(text).or_else(day).ok_or_else(|| {
                eprintln!("omasheet: `{text}` is not a date-time; write it like 2025-01-31T17:05");
                ExitCode::from(2)
            })?);
        }
        Ok(options)
    }
}

#[derive(Subcommand)]
enum Command {
    /// Calculate a file and print its sheets
    Print {
        /// The file to print
        file: PathBuf,

        /// Print the file's notes (`=note[Target]` blocks) after its sheets
        #[arg(long)]
        notes: bool,

        #[command(flatten)]
        env: Env,
    },
    /// Evaluate one OMX expression and print its value
    ///
    /// The expression is read from standard input when it is not given.
    Eval {
        /// A file whose sheets and constants the expression may use
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,

        /// [FILE] EXPRESSION
        #[arg(value_name = "ARGS", num_args = 0..=2)]
        args: Vec<String>,

        #[command(flatten)]
        env: Env,
    },
    /// Show the exchange rates in use, or fetch the latest
    ///
    /// `omasheet rates` says what date they are as of and where they came
    /// from; `omasheet rates update` fetches the latest from currency-api and
    /// keeps a copy for when there is no network. A file is never calculated
    /// on a fetch it did not ask for.
    Rates {
        /// `update` to fetch the latest rates
        #[arg(value_parser = ["update"])]
        action: Option<String>,
    },
    /// Check a file without evaluating it
    Lint {
        /// The file to check
        file: PathBuf,
    },
    /// Write an XLSX Workbook, a CSV file, JSON or Parquet as an .omx file
    ///
    /// The file is printed, and anything that was changed or left behind
    /// is reported.
    Import {
        /// The XLSX Workbook, CSV, JSON or Parquet file to read
        file: PathBuf,

        /// Write the file to this file rather than printing it
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,

        #[command(flatten)]
        env: Env,
    },
    /// Write the calculated sheets of a file as an XLSX Workbook, CSV, JSON
    /// or Parquet
    ///
    /// The file is written beside the file: budget.omx as budget.xlsx,
    /// budget.csv, budget.json or budget.parquet. CSV and Parquet hold one
    /// sheet, so a file with several is written as budget.Sales.csv,
    /// budget.Summary.csv.
    Export {
        /// The file to export
        file: PathBuf,

        /// Write an XLSX Workbook, with a worksheet for each sheet
        #[arg(long, conflicts_with_all = ["csv", "json", "parquet"])]
        xlsx: bool,

        /// Write CSV, a file for each sheet
        #[arg(long, conflicts_with_all = ["json", "parquet"])]
        csv: bool,

        /// Write JSON: the values of each sheet as a list of rows by
        /// column name, and of a sheet given with --sheet as that list alone
        #[arg(long, conflicts_with = "parquet")]
        json: bool,

        /// Write Parquet, a file for each sheet, with each column as the
        /// Parquet type its own type names
        #[arg(long)]
        parquet: bool,

        /// With --parquet: keep the file's zone, constants and functions,
        /// and each column's type and formula, in the Parquet's metadata,
        /// so that importing it gives back the formulas
        #[arg(long, requires = "parquet")]
        meta: bool,

        /// With --parquet: write a Fraction column as the nearest Float64
        /// rather than as an exact {num, den} struct, and say so
        #[arg(long, requires = "parquet")]
        decimal: bool,

        /// Export this sheet alone
        #[arg(long, value_name = "NAME")]
        sheet: Option<String>,

        /// Write to this file rather than beside the file
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,

        #[command(flatten)]
        env: Env,
    },
    /// Render the report in an .omx file, or a Markdown document
    ///
    /// `omasheet render budget.omx` renders the file's own `=report`, so no
    /// Markdown file is needed. In a Markdown document a fenced `omx` block
    /// is shown as its sheets, {{ expression }} as its value, and `files:
    /// [budget.omx]` in the front matter names files to read as well. The
    /// result is printed as Markdown, or as HTML.
    Render {
        /// An .omx file with a `=report`, or a Markdown document
        file: PathBuf,

        /// Write an HTML page
        #[arg(long)]
        html: bool,

        /// Write to this file rather than printing
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,

        #[command(flatten)]
        env: Env,
    },

    /// Draw one plot of a file as an SVG
    ///
    /// The plot is the `plot Name` declared in the file. The SVG is printed,
    /// or written to a file; its ink is the page's text color on a clear
    /// background, as it is in a report.
    Plot {
        /// The .omx file that declares the plot
        file: PathBuf,

        /// The name of the plot
        name: String,

        /// Write to this file rather than printing
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,

        #[command(flatten)]
        env: Env,
    },
    /// Print the code kept in a file's notes
    ///
    /// The fenced blocks of the `=note`s, joined in file order with nothing
    /// added, so a script split across notes comes back whole. Nothing is
    /// run: read the code before you run it.
    Code {
        /// The .omx file with the notes
        file: PathBuf,

        /// Only the note with these brackets, as `Sales`
        target: Option<String>,

        /// Only the blocks of this language, as `python`
        #[arg(long)]
        lang: Option<String>,

        /// Write to this file rather than printing
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Print the `=prompt`s of a file, for an LLM to apply
    ///
    /// They come in the order to apply them: the file's, then the sheets'.
    /// Nothing is run or changed: the LLM reading
    /// them does the building.
    Prompts {
        /// The .omx file with the prompts
        file: PathBuf,

        /// Only the prompt of this sheet, as `Orders`
        target: Option<String>,
    },
    /// Read the Omarchy theme in use as a sheet, or make a sheet a new theme
    ///
    /// `omasheet theme load` prints a sheet of the theme's colors, one row
    /// a role, from its colors.toml. `omasheet theme apply FILE --name NAME`
    /// makes a new theme of the user's from a sheet with a `Role` and a
    /// `Color` column, the theme in use giving the colors it leaves out,
    /// and puts it in use. A stock theme is never changed.
    Theme {
        #[command(subcommand)]
        action: ThemeAction,
    },
    /// On Linux, say which files open with Omasheet, or make them open with it
    ///
    /// `omasheet filetypes` says whether the desktop knows the .omx type, which
    /// launcher entry runs Omasheet, and what .omx and .parquet files open
    /// with. `omasheet filetypes register` registers the .omx type for this
    /// user, makes the launcher entry open files, and makes Omasheet the
    /// default for .omx files; with `--parquet`, for .parquet files as well.
    /// The app does the first of these itself when it starts, if they are
    /// needed; it never takes Parquet files unless asked.
    Filetypes {
        /// `register` to make files open with Omasheet
        #[arg(value_parser = ["register"])]
        action: Option<String>,

        /// With `register`: open .parquet files with Omasheet too
        #[arg(long, requires = "action")]
        parquet: bool,
    },
}

#[derive(Subcommand)]
enum ThemeAction {
    /// Print the colors of the theme in use as a sheet
    Load {
        /// What the sheet is called
        #[arg(long, default_value = "Theme")]
        sheet: String,

        /// Write to this file rather than printing
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Make a sheet's colors a new theme, and put it in use
    Apply {
        /// The .omx file with the sheet
        file: PathBuf,

        /// The name of the new theme, as `tokyo-dusk`
        #[arg(long)]
        name: String,

        /// The sheet of colors
        #[arg(long, default_value = "Theme")]
        sheet: String,
    },
}

fn theme(action: ThemeAction) -> Result<ExitCode, ExitCode> {
    use omasheet_interop::omarchy;
    if !omarchy::available() {
        eprintln!("omasheet: themes are Omarchy's, and there is no Omarchy theme in use here");
        return Ok(ExitCode::FAILURE);
    }
    match action {
        ThemeAction::Load { sheet, output } => {
            let made =
                omarchy::current().and_then(|(name, toml)| omarchy::sheet(&sheet, &name, &toml));
            let text = match made {
                Ok(text) => text,
                Err(why) => {
                    eprintln!("omasheet: {why}");
                    return Ok(ExitCode::FAILURE);
                }
            };
            match output {
                Some(path) => std::fs::write(&path, text).map_err(|e| {
                    eprintln!("omasheet: cannot write {}: {e}", path.display());
                    ExitCode::from(2)
                })?,
                None => print!("{text}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        ThemeAction::Apply { file, name, sheet } => {
            let text = read(&file)?;
            let shown = file.to_string_lossy();
            match omarchy::apply(&shown, &text, &sheet, &name) {
                Ok(notices) => {
                    for n in notices {
                        eprintln!("omasheet: {n}");
                    }
                    Ok(ExitCode::SUCCESS)
                }
                Err(errors) => {
                    for e in errors {
                        eprint!(
                            "{}",
                            if e.ends_with('\n') {
                                e
                            } else {
                                format!("omasheet: {e}\n")
                            }
                        );
                    }
                    Ok(ExitCode::FAILURE)
                }
            }
        }
    }
}

fn read(path: &Path) -> Result<String, ExitCode> {
    std::fs::read_to_string(path).map_err(|e| {
        eprintln!("omasheet: cannot read {}: {e}", path.display());
        ExitCode::from(2)
    })
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), ExitCode> {
    std::fs::write(path, bytes).map_err(|e| {
        eprintln!("omasheet: cannot write {}: {e}", path.display());
        ExitCode::from(2)
    })
}

fn usage<T>(message: &str) -> Result<T, ExitCode> {
    eprintln!("omasheet: {message}");
    Err(ExitCode::from(2))
}

fn note(notices: &[String]) {
    for notice in notices {
        eprintln!("note: {notice}");
    }
}

fn extension(path: &Path) -> String {
    let ext = path.extension().unwrap_or_default();
    ext.to_string_lossy().to_ascii_lowercase()
}

/// Refuse to import `file`, which is too big to write as text, and print
/// the `view` lines that read it where it is, ready to paste into a file.
fn too_big(file: &Path, lines: &str) -> ExitCode {
    print!("{lines}");
    eprintln!(
        "omasheet: {} is too big to import as text (over {} MB): a view reads it where it \
         is, read-only, as the line printed says; open the file in the app, or paste the line \
         into an .omx file",
        file.display(),
        omasheet_engine::table::BIG_FILE / (1024 * 1024)
    );
    ExitCode::FAILURE
}

fn import(file: &Path, output: Option<&Path>, options: Options) -> Result<ExitCode, ExitCode> {
    let kind = extension(file);
    if !matches!(kind.as_str(), "xlsx" | "csv" | "json" | "parquet") {
        return usage(&format!(
            "cannot import {}: give an XLSX Workbook (.xlsx), a CSV file (.csv), JSON (.json) or Parquet (.parquet)",
            file.display()
        ));
    }
    // A big CSV, JSON, XLSX or Parquet file would be millions of rows of text:
    // what is printed instead is the line that reads it where it is (D146).
    let big = std::fs::metadata(file).is_ok_and(|m| m.len() > omasheet_engine::table::BIG_FILE);
    if big && matches!(kind.as_str(), "csv" | "json" | "parquet" | "xlsx") {
        match omasheet_interop::table_source(file) {
            Ok(lines) => return Ok(too_big(file, &lines)),
            // A workbook with a formula in it is imported, which keeps them;
            // a table has values and no formulas.
            Err(_) if kind == "xlsx" => {}
            Err(why) => {
                eprintln!("omasheet: cannot read {}: {why}", file.display());
                return Ok(ExitCode::FAILURE);
            }
        }
    }
    let bytes = std::fs::read(file).map_err(|e| {
        eprintln!("omasheet: cannot read {}: {e}", file.display());
        ExitCode::from(2)
    })?;
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let imported = match kind.as_str() {
        "xlsx" => omasheet_interop::xlsx::import(&bytes, options),
        "json" => omasheet_interop::json::import(&stem, &bytes),
        "parquet" => omasheet_interop::parquet::import(&stem, &bytes),
        _ => omasheet_interop::csv::import(&stem, &bytes),
    };
    let imported = match imported {
        Ok(imported) => imported,
        Err(why) => {
            eprintln!("omasheet: cannot import {}: {why}", file.display());
            return Ok(ExitCode::FAILURE);
        }
    };
    match output {
        Some(path) => write(path, imported.source.as_bytes())?,
        None => print!("{}", imported.source),
    }
    note(&imported.notices);
    Ok(ExitCode::SUCCESS)
}

fn export(
    file: &Path,
    ext: &str,
    meta: bool,
    decimal: bool,
    sheet: Option<&str>,
    output: Option<&Path>,
    options: Options,
) -> Result<ExitCode, ExitCode> {
    let text = read(file)?;
    let name = file.to_string_lossy();
    let exported = match ext {
        "xlsx" => omasheet_interop::xlsx::export(&name, &text, sheet, options),
        "json" => omasheet_interop::json::export(&name, &text, sheet, options),
        "parquet" => {
            omasheet_interop::parquet::export_with(&name, &text, sheet, options, meta, decimal)
        }
        _ => omasheet_interop::csv::export(&name, &text, sheet, options),
    };
    let exported = match exported {
        Ok(exported) => exported,
        Err(errors) => {
            return Ok(finish(Outcome {
                errors,
                ..Outcome::default()
            }));
        }
    };
    if output.is_some() && exported.files.len() > 1 {
        return usage("the file has several sheets: give one with --sheet to write it to --output");
    }
    for out in &exported.files {
        let path = match (output, &out.sheet) {
            (Some(path), _) => path.to_path_buf(),
            (None, Some(sheet)) => file.with_extension(format!("{sheet}.{ext}")),
            (None, None) => file.with_extension(ext),
        };
        write(&path, &out.bytes)?;
        eprintln!("wrote {}", path.display());
    }
    let mut notices = exported.notices.clone();
    if ext != "xlsx" {
        let found = omasheet_omx::file::parse_file(&text, 0, &mut Vec::new()).notes;
        if !found.is_empty() {
            notices.push(format!(
                "the file's {} note(s) are left out: {ext} holds values only",
                found.len()
            ));
        }
    }
    note(&notices);
    Ok(ExitCode::SUCCESS)
}

fn render(
    file: &Path,
    html: bool,
    output: Option<&Path>,
    options: Options,
) -> Result<ExitCode, ExitCode> {
    let text = read(file)?;
    // A file is named from where the document is.
    let load = |path: &str| {
        let path = file.parent().unwrap_or(Path::new("")).join(path);
        std::fs::read_to_string(&path)
            .map(|text| (path.to_string_lossy().into_owned(), text))
            .map_err(|e| e.to_string())
    };
    let format = if html {
        omasheet_md::Format::Html
    } else {
        omasheet_md::Format::Markdown
    };
    let name = file.to_string_lossy();
    let omx = file.extension().is_some_and(|e| e == "omx");
    let mut outcome = if omx {
        omasheet_md::render_report(&name, &text, format, options)
    } else {
        omasheet_md::render(&name, &text, &load, format, options)
    };
    if let Some(path) = output.filter(|_| outcome.ok()) {
        write(path, std::mem::take(&mut outcome.output).as_bytes())?;
    }
    Ok(finish(outcome))
}

/// The SVG of one plot of a file: a report of the one plot, less its front
/// matter.
fn plot(
    file: &Path,
    name: &str,
    output: Option<&Path>,
    options: Options,
) -> Result<ExitCode, ExitCode> {
    let text = read(file)?;
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        eprintln!("omasheet: {name:?} is not the name of a plot");
        return Err(ExitCode::from(2));
    }
    let shown = file.to_string_lossy().into_owned();
    let load = |_: &str| Ok((shown.clone(), text.clone()));
    let document = format!("---\nfiles: [plot.omx]\n---\n\n{{{{ {name} }}}}\n");
    let mut outcome = omasheet_md::render(
        "plot.md",
        &document,
        &load,
        omasheet_md::Format::Markdown,
        options,
    );
    if outcome.ok() {
        let svg = outcome.output.trim();
        let svg = svg.find("<svg").map(|i| &svg[i..]).unwrap_or(svg);
        if !svg.starts_with("<svg") {
            eprintln!("omasheet: {shown} declares no plot named {name}");
            return Err(ExitCode::FAILURE);
        }
        outcome.output = format!("{svg}\n");
    }
    if let Some(path) = output.filter(|_| outcome.ok()) {
        write(path, std::mem::take(&mut outcome.output).as_bytes())?
    }
    Ok(finish(outcome))
}

fn code(
    file: &Path,
    target: Option<&str>,
    lang: Option<&str>,
    output: Option<&Path>,
) -> Result<ExitCode, ExitCode> {
    let text = read(file)?;
    let found = match omasheet_md::code::extract(&text, target, lang) {
        Ok(found) => found,
        Err(why) => {
            eprintln!("omasheet: {}: {why}", file.display());
            return Ok(ExitCode::FAILURE);
        }
    };
    match output {
        Some(path) => {
            let same = |p: &Path| p.canonicalize().ok();
            if same(path).is_some() && same(path) == same(file) {
                return usage("the code cannot be written over the file it comes from");
            }
            write(path, found.as_bytes())?;
        }
        None => print!("{found}"),
    }
    Ok(ExitCode::SUCCESS)
}

/// The file's prompts, one block each, as `print_notes` writes the notes.
fn prompts(file: &Path, target: Option<&str>) -> Result<ExitCode, ExitCode> {
    let text = read(file)?;
    let found = match omasheet_md::code::prompts(&text, target) {
        Ok(found) => found,
        Err(why) => {
            eprintln!("omasheet: {why}");
            return Err(ExitCode::FAILURE);
        }
    };
    for (target, text) in found {
        let target = if target.is_empty() { "(file)" } else { &target };
        println!("\nprompt {target}");
        for line in text.lines() {
            println!("  {line}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The file's notes, one block each: the target, then the text indented.
fn print_notes(text: &str) {
    let ast = omasheet_omx::file::parse_file(text, 0, &mut Vec::new());
    for note in &ast.notes {
        let target = if note.target.is_empty() {
            "(file)"
        } else {
            &note.target
        };
        println!("\nnote {target}");
        for line in note.text.lines() {
            println!("  {line}");
        }
    }
}

fn finish(outcome: Outcome) -> ExitCode {
    print!("{}", outcome.output);
    for warning in &outcome.warnings {
        eprint!("{warning}");
    }
    for (i, error) in outcome.errors.iter().enumerate() {
        if i > 0 {
            eprintln!();
        }
        eprint!("{error}");
    }
    if outcome.ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run(cli: Cli, open: impl FnOnce(Option<&Path>) -> ExitCode) -> Result<ExitCode, ExitCode> {
    match cli.command {
        Some(Command::Rates { action }) => {
            if action.is_some() {
                match omasheet_engine::rates::update() {
                    Ok(status) => println!("{}", status.describe()),
                    Err(e) => {
                        eprintln!("error: no rates fetched: {e}");
                        return Err(ExitCode::FAILURE);
                    }
                }
            } else {
                println!("{}", omasheet_engine::rates::status().describe());
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::Lint { file }) => {
            let text = read(&file)?;
            Ok(finish(omasheet_engine::lint(
                &file.to_string_lossy(),
                &text,
            )))
        }
        Some(Command::Eval {
            file,
            mut args,
            env,
        }) => {
            let mut options = env.options()?;
            // `eval FILE EXPR` is the same as `eval --file FILE EXPR`.
            let file = match (file, args.len()) {
                (None, 2) => Some(PathBuf::from(args.remove(0))),
                (Some(_), 2) => {
                    eprintln!(
                        "omasheet: give the file once, either as --file or before the expression"
                    );
                    return Err(ExitCode::from(2));
                }
                (file, _) => file,
            };
            let (expr_name, expr) = match args.pop() {
                Some(expr) => ("<expression>", expr),
                None => {
                    let mut buffer = String::new();
                    std::io::stdin().read_to_string(&mut buffer).map_err(|e| {
                        eprintln!("omasheet: cannot read standard input: {e}");
                        ExitCode::from(2)
                    })?;
                    ("<stdin>", buffer)
                }
            };
            let loaded = match &file {
                Some(path) => {
                    options.base = Some(beside(path));
                    Some((path.to_string_lossy().into_owned(), read(path)?))
                }
                None => None,
            };
            let file_ref = loaded.as_ref().map(|(n, t)| (n.as_str(), t.as_str()));
            Ok(finish(omasheet_engine::eval_with(
                file_ref, expr_name, &expr, options,
            )))
        }
        Some(Command::Import { file, output, env }) => {
            import(&file, output.as_deref(), env.options()?)
        }
        Some(Command::Export {
            file,
            xlsx,
            csv,
            json,
            parquet,
            meta,
            decimal,
            sheet,
            output,
            env,
        }) => {
            let ext = match (xlsx, csv, json, parquet) {
                (true, ..) => "xlsx",
                (_, true, ..) => "csv",
                (_, _, true, _) => "json",
                (.., true) => "parquet",
                _ => {
                    return usage("say what to export as: --xlsx, --csv, --json or --parquet");
                }
            };
            let mut options = env.options()?;
            // As for `print` and `render`: a `view` reads its rows from
            // beside the file, so the file's own directory is the base.
            options.base = Some(beside(&file));
            export(
                &file,
                ext,
                meta,
                decimal,
                sheet.as_deref(),
                output.as_deref(),
                options,
            )
        }
        Some(Command::Render {
            file,
            html,
            output,
            env,
        }) => {
            let mut options = env.options()?;
            // A `view` reads its rows from beside the document, as it does
            // from beside a file: before the render path read a table at all
            // this went unnoticed, the base being used for nothing here.
            options.base = Some(beside(&file));
            render(&file, html, output.as_deref(), options)
        }
        Some(Command::Plot {
            file,
            name,
            output,
            env,
        }) => {
            let mut options = env.options()?;
            options.base = Some(beside(&file));
            plot(&file, &name, output.as_deref(), options)
        }
        Some(Command::Code {
            file,
            target,
            lang,
            output,
        }) => code(&file, target.as_deref(), lang.as_deref(), output.as_deref()),
        Some(Command::Prompts { file, target }) => prompts(&file, target.as_deref()),
        Some(Command::Theme { action }) => theme(action),
        Some(Command::Filetypes { action, parquet }) => filetypes(action.is_some(), parquet),
        None => Ok(open(cli.file.as_deref())),
        Some(Command::Print { file, notes, env }) => {
            let mut options = env.options()?;
            let text = read(&file)?;
            // A `view` reads its rows from beside the file, so the file's
            // own directory is what its source is relative to.
            options.base = Some(beside(&file));
            let outcome = omasheet_engine::view_with(&file.to_string_lossy(), &text, options);
            let shown = finish(outcome);
            if notes {
                print_notes(&text);
            }
            Ok(shown)
        }
    }
}

fn filetypes(register: bool, parquet: bool) -> Result<ExitCode, ExitCode> {
    if !cfg!(target_os = "linux") {
        return usage("file types are registered by the installer on macOS and Windows");
    }
    let (Some(dirs), Ok(exe)) = (filetypes::Dirs::from_env(), std::env::current_exe()) else {
        return usage("cannot tell where this user's desktop files are: HOME is not set");
    };
    if !register {
        print!("{}", filetypes::status(&dirs, &exe));
        return Ok(ExitCode::SUCCESS);
    }
    match filetypes::register(&dirs, &exe, parquet, false) {
        Ok(done) if done.is_empty() => println!("nothing to do: files already open with Omasheet"),
        Ok(done) => done.iter().for_each(|line| println!("{line}")),
        Err(why) => {
            eprintln!("omasheet: {why}");
            return Ok(ExitCode::FAILURE);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The directory a file's own sources are read relative to.
fn beside(file: &Path) -> PathBuf {
    file.parent().unwrap_or(Path::new(".")).to_path_buf()
}

/// Run the command line this program was started with. With no command,
/// `open` is called to open the app, on the file given if there was one.
pub fn main(open: impl FnOnce(Option<&Path>) -> ExitCode) -> ExitCode {
    // A copy of a big file is made in a process of its own, this program
    // started again, so the memory it takes goes back when it is done.
    if let Some(code) = omasheet_engine::table::run_child() {
        return ExitCode::from(code as u8);
    }
    omasheet_engine::table::copy_in_children();
    // The rates kept from the last fetch, if later than the bundled ones.
    omasheet_engine::rates::load_cache();
    match run(Cli::parse(), open) {
        Ok(code) | Err(code) => code,
    }
}
