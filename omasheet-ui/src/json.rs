// Copyright (c) 2026 Stephen Roe

//! The document snapshot as JSON, for the QML side to parse.

use omasheet_engine::doc::{CellSnap, FuncSnap, Snapshot, read_only_why};
use omasheet_engine::omx::funcs::FuncDoc;

pub fn string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// What the pane needs of a plot: its controls as written, and the names
/// of the columns of its data.
pub fn plot_info(
    controls: &[(String, String)],
    columns: &[String],
    drawn: &[String],
    numeric: &[String],
    unit_cols: &[String],
    color_cols: &[String],
    point_cols: &[String],
    altitude: &str,
    fit: &[(String, String)],
    origin_in: (bool, bool),
) -> String {
    let mut out = String::from("{\"controls\":{");
    for (i, (key, value)) in controls.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        field(&mut out, key, value);
    }
    out.push_str("},\"columns\":");
    out.push_str(&strings(columns));
    out.push_str(",\"drawn\":");
    out.push_str(&strings(drawn));
    out.push_str(",\"numeric\":");
    out.push_str(&strings(numeric));
    out.push_str(",\"unitCols\":");
    out.push_str(&strings(unit_cols));
    out.push_str(",\"colorCols\":");
    out.push_str(&strings(color_cols));
    out.push_str(",\"pointCols\":");
    out.push_str(&strings(point_cols));
    out.push_str(",\"altitude\":");
    string(&mut out, altitude);
    out.push_str(",\"fit\":{");
    for (i, (kind, why)) in fit.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        field(&mut out, kind, why);
    }
    out.push_str(&format!(
        "}},\"originIn\":{{\"x\":{},\"y\":{}}},\"palettes\":[",
        origin_in.0, origin_in.1
    ));
    for (i, (name, colors)) in omasheet_engine::plot::palettes().iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":");
        string(&mut out, name);
        out.push_str(",\"colors\":");
        out.push_str(&strings(colors));
        out.push('}');
    }
    out.push_str("]}");
    out
}

/// A list of strings.
pub fn strings(items: &[String]) -> String {
    let mut out = String::from("[");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        string(&mut out, item);
    }
    out.push(']');
    out
}

fn field(out: &mut String, name: &str, value: &str) {
    string(out, name);
    out.push(':');
    string(out, value);
}

fn list<T>(out: &mut String, items: &[T], mut each: impl FnMut(&mut String, &T)) {
    out.push('[');
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        each(out, item);
    }
    out.push(']');
}

/// Some rows of a paged sheet, as [`snapshot`] writes a sheet's rows.
pub fn rows(rows: &[Vec<CellSnap>]) -> String {
    let mut out = String::new();
    cell_rows(&mut out, rows);
    out
}

fn cell_rows(out: &mut String, rows: &[Vec<CellSnap>]) {
    list(out, rows, |out, row| {
        list(out, row, |out, cell| {
            out.push('{');
            field(out, "d", &cell.display);
            if let Some(unit) = &cell.unit {
                out.push(',');
                field(out, "u", unit);
            }
            if let Some(lead) = &cell.unit_lead {
                out.push(',');
                field(out, "ul", lead);
            }
            out.push(',');
            field(out, "s", &cell.source);
            out.push(',');
            field(out, "e", cell.error.as_deref().unwrap_or(""));
            // The swatch of a color, as Qt writes one: alpha first.
            if let omasheet_engine::Value::Color(c) = &cell.value {
                let [r, g, b] = c.to_srgb();
                let a = (c.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                out.push(',');
                field(out, "c", &format!("#{a:02x}{r:02x}{g:02x}{b:02x}"));
            }
            if let Some(warning) = &cell.warning {
                out.push(',');
                field(out, "w", warning);
            }
            out.push(',');
            // A decimal that does not end is given to more places.
            let long = omasheet_engine::value::long_decimal(&cell.value);
            let full = long
                .as_deref()
                .or(cell.exact.as_deref().filter(|_| cell.shortened));
            field(out, "x", full.unwrap_or(""));
            if cell.value.is_markdown() {
                out.push(',');
                // The grid draws `<i>`, and has no `<em>`.
                let html = omasheet_md::inline_html(&cell.display)
                    .replace("<em>", "<i>")
                    .replace("</em>", "</i>");
                field(out, "h", &html);
            }
            // What a number is, said in the footer once the cell has one.
            if cell.numeric {
                out.push(',');
                let kind = match &cell.value {
                    omasheet_engine::value::Value::Quantity(q) => {
                        omasheet_engine::quantity::type_name(q)
                    }
                    other => other.kind().to_string(),
                };
                field(out, "t", &kind);
            }
            out.push_str(&format!(",\"n\":{},\"f\":{}}}", cell.numeric, cell.formula));
        });
    });
}

/// Cells are `{d: display, s: source, t: the type of a number, n: numeric, f: formula, e: error,
/// w: a warning, where the value is not quite what was asked for, x: the value in full when the display is shortened, h: text that is
/// Markdown as HTML}`.
pub fn snapshot(snap: &Snapshot) -> String {
    let mut out = String::from("{\"sheets\":");
    list(&mut out, &snap.sheets, |out, t| {
        out.push('{');
        field(out, "name", &t.name);
        out.push(',');
        // What a sheet's rows come from, where they are not its own: the
        // expression of a sheet calculated from one, or a table's file.
        field(out, "view", t.view.as_deref().unwrap_or(""));
        out.push(',');
        field(out, "from", t.source.as_deref().unwrap_or(""));
        out.push(',');
        // Why its data cells take no edit, where they take none; a formula
        // column on a view still does (D207).
        field(out, "why", &read_only_why(t).unwrap_or_default());
        out.push_str(",\"columns\":");
        list(out, &t.columns, |out, c| {
            out.push('{');
            field(out, "name", &c.name);
            out.push(',');
            field(out, "type", &c.ty);
            out.push(',');
            field(out, "formula", c.formula.as_deref().unwrap_or(""));
            out.push(',');
            field(out, "format", c.format.as_deref().unwrap_or(""));
            out.push(',');
            field(out, "unit", &c.unit);
            out.push(',');
            field(out, "inferred", &c.inferred_unit);
            out.push(',');
            field(out, "align", c.style.align_letter());
            out.push_str(&format!(",\"width\":{}", c.style.width));
            out.push_str(&format!(",\"style\":{}", c.style.bits()));
            out.push_str(&format!(",\"lifted\":{}", c.lifted));
            out.push_str(&format!(
                ",\"computed\":{},\"declared\":{}}}",
                c.formula.is_some(),
                c.declared
            ));
        });
        out.push_str(&format!(
            ",\"nrows\":{},\"paged\":{},\"sampled\":{},\"tree\":{}",
            t.nrows, t.paged, t.sampled, t.tree
        ));
        for (key, blocks) in [("rowBlocks", &t.row_outline), ("colBlocks", &t.col_outline)] {
            out.push_str(&format!(",\"{key}\":"));
            list(out, blocks, |out, b| {
                out.push_str(&format!("[{},{},{}]", b.head, b.end, b.depth))
            });
        }
        // The block each summary row or column closes, by its head, or -1.
        for (key, owners) in [("rowOwners", &t.row_owner), ("colOwners", &t.col_owner)] {
            out.push_str(&format!(",\"{key}\":"));
            list(out, owners, |out, o| {
                out.push_str(&o.map_or(-1, |h| h as i64).to_string())
            });
        }
        out.push_str(",\"rowStyles\":");
        list(out, &t.row_styles, |out, s| {
            out.push_str(&s.bits().to_string())
        });
        out.push_str(",\"rows\":");
        cell_rows(out, &t.rows);
        out.push('}');
    });
    out.push_str(",\"consts\":");
    list(&mut out, &snap.consts, |out, c| {
        out.push('{');
        field(out, "name", &c.name);
        out.push(',');
        field(out, "source", &c.source);
        out.push(',');
        field(out, "display", &c.display);
        out.push(',');
        field(out, "exact", c.exact.as_deref().unwrap_or(""));
        out.push(',');
        field(out, "error", c.error.as_deref().unwrap_or(""));
        out.push_str(&format!(",\"numeric\":{}", c.numeric));
        out.push_str(&format!(",\"builtin\":{}", c.builtin));
        out.push('}');
    });
    out.push_str(",\"problems\":");
    list(&mut out, &snap.problems, |out, p| {
        out.push_str(&format!("{{\"line\":{},\"column\":{},", p.line, p.column));
        field(out, "message", &p.message);
        // Where to go to reach it, or -1 where no cell holds it.
        let (sheet, row, col) = match p.cell {
            Some((t, r, c)) => (t as i64, r as i64, c as i64),
            None => (-1, -1, -1),
        };
        out.push_str(&format!(",\"sheet\":{sheet},\"row\":{row},\"col\":{col}}}"));
    });
    out.push('}');
    out
}

/// The function directory: `[{name, category, about, usage, summary, code}]`.
/// The functions the file defines come first, under `Custom`, each with the
/// expression it stands for as its `code`. `about` is what the functions of
/// the category are applied to, from `about`.
pub fn functions(custom: &[FuncSnap], docs: &[FuncDoc], about: &[(&str, &str)]) -> String {
    let mut entries: Vec<[String; 6]> = Vec::new();
    for f in custom {
        let code = format!("= {}", f.source);
        entries.push([
            f.name.clone(),
            "Custom".into(),
            String::new(),
            f.usage.clone(),
            f.doc.clone(),
            code,
        ]);
    }
    for f in docs {
        let note = about
            .iter()
            .find(|(c, _)| *c == f.category)
            .map_or("", |(_, a)| a);
        entries.push([f.name, f.category, note, f.usage, f.summary, ""].map(String::from));
    }
    let mut out = String::new();
    list(
        &mut out,
        &entries,
        |out, [name, category, about, usage, summary, code]| {
            out.push('{');
            field(out, "name", name);
            out.push(',');
            field(out, "category", category);
            out.push(',');
            field(out, "about", about);
            out.push(',');
            field(out, "usage", usage);
            out.push(',');
            field(out, "summary", summary);
            out.push(',');
            field(out, "code", code);
            out.push('}');
        },
    );
    out
}

#[cfg(test)]
mod tests {
    use omasheet_engine::Document;

    #[test]
    fn escapes_and_structure() {
        let doc = Document::from_text(
            "=sheet T\n\nA | B | C\n\"say \\\"hi\\\"\" | 2 | *\n\nC := B * 2\n\n=end sheet\n",
        );
        let json = super::snapshot(doc.snapshot());
        // A sheet says what its rows come from before its columns: the
        // expression of one calculated from an expression, or a table's
        // file, then why its data takes no edit. All empty for a sheet whose
        // rows are its own.
        assert!(json.starts_with(
            "{\"sheets\":[{\"name\":\"T\",\"view\":\"\",\"from\":\"\",\"why\":\"\",\"columns\":[{\"name\":\"A\""
        ));
        assert!(json.contains("\"d\":\"say \\\"hi\\\"\""), "{json}");
        assert!(json.contains(
            "\"formula\":\"B * 2\",\"format\":\"\",\"unit\":\"\",\"inferred\":\"\",\"align\":\"\",\"width\":0,\"style\":0,\"lifted\":false,\"computed\":true,\"declared\":false"
        ));
        assert!(json.contains("\"d\":\"4\""));
        // The built-in constants are listed, none of them the file's own.
        assert!(json.ends_with("],\"problems\":[]}"));
        assert!(!json.contains("\"consts\":[]"));
    }

    #[test]
    fn a_calculated_sheet_says_what_it_is_calculated_from() {
        let doc = Document::from_text(
            "=sheet T\n\nA | B\n1 | 2\n3 | 4\n\n=end sheet\n\n=sheet Top := T |> head(1)\n",
        );
        let json = super::snapshot(doc.snapshot());
        // The tab marks it and the bar says it, both from this one field.
        assert!(
            json.contains("\"name\":\"Top\",\"view\":\"T |> head(1)\""),
            "{json}"
        );
        // And it holds the row the view keeps, no more.
        let top = json.split("\"name\":\"Top\"").nth(1).unwrap();
        assert!(top.contains("\"d\":\"1\""), "{top}");
        assert!(!top.contains("\"d\":\"3\""), "{top}");
    }

    #[test]
    fn the_files_own_functions_lead_the_directory() {
        let doc = Document::from_text("// Twice over.\nfn Twice(x) = x * 2\nfn Half(x) = x / 2\n");
        let json = super::functions(
            &doc.snapshot().funcs,
            omasheet_engine::omx::funcs::FUNCTIONS,
            omasheet_engine::omx::funcs::ABOUT,
        );
        assert!(json.starts_with(
            "[{\"name\":\"Twice\",\"category\":\"Custom\",\"about\":\"\",\"usage\":\"Twice(x)\",\"summary\":\"Twice over.\",\"code\":\"= x * 2\"},"
        ));
        // The code is there with or without a comment, and only for these.
        assert!(json.contains(
            "\"usage\":\"Half(x)\",\"summary\":\"\",\"code\":\"= x / 2\"},{\"name\":\"sum\""
        ));
        assert!(json.contains("\"name\":\"sum\",\"category\":\"Aggregate\",\"about\":\"Object:"));
        assert!(json.ends_with("\"code\":\"\"}]"));
    }
}

#[cfg(test)]
mod big_table_tests {
    use omasheet_engine::Document;
    use omasheet_engine::datefmt::Names;
    use omasheet_engine::omx::date::Style;

    /// A formula that fails in every row of a table of millions listed a
    /// problem for each, a snapshot of hundreds of megabytes that the app's
    /// JSON parser could not hold: the list stops at a few hundred.
    #[test]
    fn a_formula_failing_in_every_row_leaves_a_small_snapshot() {
        let dir = std::env::temp_dir().join(format!("omasheet-json-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: this test is the only one in the binary that reads it.
        unsafe { std::env::set_var("OMASHEET_CACHE", dir.join("cache")) };
        let csv = dir.join("t.csv");
        let mut text = String::from("a,b\n");
        for i in 0..5000 {
            text.push_str(&format!("{i},{}.5\n", i));
        }
        std::fs::write(&csv, text).unwrap();
        let source = format!(
            "=view T := dataframe[{}]\n",
            omasheet_engine::omx::lexer::quoted(&csv.to_string_lossy())
        );
        let mut doc = Document::on_screen(&source, Style::ISO, Names::default());
        omasheet_engine::table::convert(&csv).unwrap();
        assert!(doc.converted(&csv));
        doc.insert_computed(0, 2, "Twice", "b * 10.0 ** 40")
            .unwrap();
        assert!(doc.set_column_types(0, &[2], Some("Decimal")));
        let problems = &doc.snapshot().problems;
        assert_eq!(problems.len(), 201, "{}", problems.len());
        assert!(
            problems[200].message.contains("more like these"),
            "{}",
            problems[200].message
        );
        let json = super::snapshot(doc.snapshot());
        assert_eq!(json.matches("\"problems\"").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
