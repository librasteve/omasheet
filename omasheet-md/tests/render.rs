// Copyright (c) 2026 Stephen Roe

//! The scenarios of the `markdown-integration` spec.

use omasheet_engine::Options;
use omasheet_md::{Format, render};

const SALES: &str = "\
const TotalRevenue = Sales.Revenue.sum()

=sheet Sales

Month | Revenue
Jan   | 100
Feb   | 120
Mar   | 150
\n=end sheet\n";

fn load(path: &str) -> Result<(String, String), String> {
    match path {
        "Sales.omx" => Ok((path.to_string(), SALES.to_string())),
        "Runs.omx" => Ok((
            path.to_string(),
            "=sheet Runs\n\nBurn : Time[s; .0f]\nLap : Time[h; .1f]\n\n| Burn | Lap |\n| - | - |\n| 139s | 90min |\n\n=end sheet\n"
                .to_string(),
        )),
        "London.omx" => Ok((
            path.to_string(),
            "zone Europe/London\nconst A = 1\n".to_string(),
        )),
        "Tokyo.omx" => Ok((
            path.to_string(),
            "zone Asia/Tokyo\nconst B = 2\n".to_string(),
        )),
        _ => Err("No such file".to_string()),
    }
}

fn markdown(text: &str) -> String {
    let out = render(
        "report.md",
        text,
        &load,
        Format::Markdown,
        Options::default(),
    );
    assert!(out.ok(), "{}", out.errors.join("\n"));
    out.output
}

fn errors(text: &str) -> String {
    let out = render(
        "report.md",
        text,
        &load,
        Format::Markdown,
        Options::default(),
    );
    assert!(!out.ok());
    assert_eq!(out.output, "");
    out.errors.join("\n")
}

const INLINE: &str = "\
# Report

```omx
=sheet Sales

Month | Revenue | Share
Jan   | 100     | *
Feb   | 120     | *
Mar   | 150     | *

Share := Revenue / Sales.Revenue.sum()
\n=end sheet\n```

Total revenue: {{ Sales.Revenue.sum() }}
";

#[test]
fn a_block_is_shown_as_its_sheets_and_prose_quotes_them() {
    assert_eq!(
        markdown(INLINE),
        "\
# Report

| Month | Revenue | Share |
| :---- | ------: | ----: |
| Jan   |     100 | 10/37 |
| Feb   |     120 | 12/37 |
| Mar   |     150 | 15/37 |

Total revenue: 370
"
    );
}

#[test]
fn a_report_over_a_separate_file() {
    let text = "---\ntitle: Q1\nfiles: [Sales.omx]\n---\nWe took {{ TotalRevenue }} in {{ Sales.Month.count() }} months.\n";
    assert_eq!(
        markdown(text),
        "---\ntitle: Q1\nfiles: [Sales.omx]\n---\nWe took 370 in 3 months.\n"
    );
    for front in [
        "files: Sales.omx",
        "files:\n  - \"Sales.omx\"",
        "file: 'Sales.omx'",
    ] {
        let text = format!("---\n{front}\n---\n{{{{ TotalRevenue }}}}\n");
        assert!(markdown(&text).ends_with("---\n370\n"), "{front}");
    }
}

#[test]
fn blocks_and_files_are_one_file() {
    let text = "\
---
files: [Sales.omx]
---
```omx
const Target = 400
```

```omx
=sheet Gap

Label | Short
Q1    | = Target - TotalRevenue
\n=end sheet\n```
";
    assert_eq!(
        markdown(text),
        "---\nfiles: [Sales.omx]\n---\n| Label | Short |\n| :---- | ----: |\n| Q1    |    30 |\n"
    );
}

#[test]
fn several_values_read_as_a_list() {
    let text = "---\nfiles: Sales.omx\n---\n{{ Sales[; Revenue > 100].Month }} beat {{ Sales[; Revenue == 100].Month }}.\n";
    assert!(markdown(text).ends_with("\nFeb, Mar beat Jan.\n"));
}

#[test]
fn code_is_left_alone() {
    let text = "Write `{{ 1 + 1 }}` to get {{ 1 + 1 }}, or \\{{ 1 + 1 }}.\n\n```\n{{ 2 + 2 }}\n```\n\n```python\nx = '{{ 3 }}'\n```\n";
    assert_eq!(
        markdown(text),
        "Write `{{ 1 + 1 }}` to get 2, or \\{{ 1 + 1 }}.\n\n```\n{{ 2 + 2 }}\n```\n\n```python\nx = '{{ 3 }}'\n```\n"
    );
}

#[test]
fn a_sheet_in_the_text_is_a_table() {
    let text = "---\nfiles: Sales.omx\n---\nThe good months:\n{{ Sales[; Revenue > 100] }}\n";
    assert_eq!(
        markdown(text),
        "---\nfiles: Sales.omx\n---\nThe good months:\n\n| Month | Revenue |\n| :---- | ------: |\n| Feb   |     120 |\n| Mar   |     150 |\n"
    );
}

#[test]
fn an_error_in_an_interpolation_points_into_the_document() {
    let text = "---\nfiles: Sales.omx\n---\nTotal: {{ Sales.Revenu.sum() }}\n";
    let shown = errors(text);
    assert!(shown.starts_with("report.md:4:17: error:"), "{shown}");
    assert!(
        shown.contains("4 | Total: {{ Sales.Revenu.sum() }}\n"),
        "{shown}"
    );
    assert!(shown.contains("                ^^^^^^\n"), "{shown}");
}

#[test]
fn an_error_in_a_block_points_into_the_document() {
    let text = "Intro.\n\n```omx\n=sheet T\n\nA\n= Nope + 1\n\n=end sheet\n```\n";
    let shown = errors(text);
    assert!(shown.starts_with("report.md:7:3: error:"), "{shown}");
    assert!(shown.contains("7 | = Nope + 1\n"), "{shown}");
}

#[test]
fn an_error_in_a_linked_file_points_into_that_file() {
    let text = "---\nfiles: [Sales.omx]\n---\n```omx\n=sheet Sales\n\nA\n1\n\n=end sheet\n```\n";
    let shown = errors(text);
    assert!(
        shown.contains("sheet `Sales` is already defined"),
        "{shown}"
    );
    let shown = errors("---\nfiles: [Missing.omx]\n---\nHello\n");
    assert!(
        shown.starts_with("report.md:2:9: error: cannot read `Missing.omx`: No such file"),
        "{shown}"
    );
    let shown = errors("{{ 1 + 'a' }}\n");
    assert!(shown.starts_with("report.md:1:4: error:"), "{shown}");
}

#[test]
fn files_share_a_zone() {
    let text = "---\nfiles: [Sales.omx, London.omx]\n---\n{{ A }}\n";
    assert!(markdown(text).ends_with("\n1\n"));
    let shown = errors("---\nfiles: [London.omx, Tokyo.omx]\n---\n{{ A + B }}\n");
    assert!(
        shown.starts_with(
            "Tokyo.omx:1:6: error: the document is already in the zone `Europe/London`"
        ),
        "{shown}"
    );
}

#[test]
fn html() {
    let out = render("report.md", INLINE, &load, Format::Html, Options::default());
    assert!(out.ok(), "{:?}", out.errors);
    let html = out.output;
    assert!(html.starts_with("<!doctype html>"), "{html}");
    assert!(html.contains("<title>Report</title>"), "{html}");
    assert!(
        html.contains("<th style=\"text-align: right\">Revenue</th>"),
        "{html}"
    );
    assert!(
        html.contains("<td style=\"text-align: right\">100</td>"),
        "{html}"
    );
    assert!(html.contains("<p>Total revenue: 370</p>"), "{html}");
    assert!(!html.contains("{{"), "{html}");
    assert!(!html.contains("=sheet Sales\n\n=end sheet"), "{html}");

    let text = "---\ntitle: Q1 <draft>\n---\n```omx\n=sheet T\n\nA\n\"*not* <b>bold</b>\"\n\n=end sheet\n```\n\n{{ T[A; 0] }}\n";
    let html = render("r.md", text, &load, Format::Html, Options::default()).output;
    assert!(html.contains("<title>Q1 &lt;draft&gt;</title>"), "{html}");
    assert!(
        html.contains("<p>*not* &lt;b&gt;bold&lt;/b&gt;</p>"),
        "{html}"
    );
    assert!(
        html.contains("<td style=\"text-align: left\">*not* &lt;b&gt;bold&lt;/b&gt;</td>"),
        "{html}"
    );
    assert!(!html.contains("files"), "{html}");
}

#[test]
fn bare_text_is_markdown() {
    let text = "```omx\n=sheet T\n\nID | Note\n1 | **bold**, [a link](there.md)\n2 | \"**as it is**\"\n3 | <b>a & b</b>\n4 | `x < y`\n\n=end sheet\n\n=sheet U\n\nID | Note | Made\n1 | * | *\n2 | * | *\n\nNote := T[; ID == U[ID; *]].Note\nMade := '_made_'\n\n=end sheet\n```\n\n{{ T[Note; 0] }} and {{ T[Note; 1] }}\n";
    let shown = markdown(text);
    assert!(
        shown.contains("| **bold**, [a link](there.md) |"),
        "{shown}"
    );
    // Text in quotes is as it is, and so is text a formula makes.
    assert!(shown.contains(r"| \*\*as it is\*\*"), "{shown}");
    assert!(shown.contains(r"| \_made\_"), "{shown}");
    assert!(
        shown.ends_with("**bold**, [a link](there.md) and \\*\\*as it is\\*\\*\n"),
        "{shown}"
    );

    let out = render("report.md", text, &load, Format::Html, Options::default());
    assert!(out.ok(), "{:?}", out.errors);
    let html = out.output;
    let bold = "<strong>bold</strong>, <a href=\"there.md\">a link</a>";
    // A value read from a cell is Markdown as the cell is: twice in sheets,
    // and once in the text.
    assert_eq!(html.matches(bold).count(), 3, "{html}");
    assert_eq!(html.matches("**as it is**").count(), 3, "{html}");
    assert!(
        html.contains("<td style=\"text-align: left\">_made_</td>"),
        "{html}"
    );
    // HTML in a value is text, not markup; in a code span it is as written.
    assert!(html.contains("&lt;b&gt;a &amp; b&lt;/b&gt;"), "{html}");
    assert!(html.contains("<code>x &lt; y</code>"), "{html}");
}

#[test]
fn a_line_of_markdown_as_html() {
    use omasheet_md::inline_html;
    assert_eq!(
        inline_html("a **slow** _start_, [see](there.md) `a|b`"),
        "a <strong>slow</strong> <em>start</em>, <a href=\"there.md\">see</a> <code>a|b</code>"
    );
    assert_eq!(inline_html("# not a heading"), "# not a heading");
    assert_eq!(inline_html("<b>a & b</b>"), "&lt;b&gt;a &amp; b&lt;/b&gt;");
    assert_eq!(inline_html("plain"), "plain");
}

#[test]
fn text_with_no_markup_is_plain() {
    use omasheet_md::is_plain;
    assert!(is_plain("Opening deposit, 2 * 3 & snake_case"));
    assert!(!is_plain("a **slow** start"));
    assert!(!is_plain("see https://example.com/[x](y)"));
    assert!(!is_plain("a \\* b"));
}

#[test]
fn a_cell_of_a_formatted_column_is_shown_by_its_format() {
    let text = "```omx\n=sheet T\n\nTotal : Decimal['.2f]\nId    : Integer[#x]\n\nTotal     | Id\n12345.678 | 255\n3.5       | 16\n\n=end sheet\n```\n\n\
                {{ T.Total[0] }}; {{ T.Id }}; {{ T.Total.sum() }}\n";
    let out = render(
        "report.md",
        text,
        &load,
        Format::Markdown,
        Options {
            numbers: Some(('.', ',')),
            ..Options::default()
        },
    );
    assert!(out.ok(), "{}", out.errors.join("\n"));
    // A cell, and a whole column, by the format; a sum is not a cell.
    assert!(
        out.output.contains("12,345.68; 0xff, 0x10; 12349.178"),
        "{}",
        out.output
    );
    // A sheet placed in the document shows its columns by their formats.
    assert!(out.output.contains("| 12,345.68 |"), "{}", out.output);
}

#[test]
fn a_cell_of_a_date_column_is_shown_by_its_format() {
    let text = "```omx\n=sheet Invoices\n\nDue : Date[%e %B %Y]\n\nDue\n2025-01-05\n2025-02-14\n\n=end sheet\n```\n\n\
                {{ Invoices.Due[0] }}; {{ Invoices.Due }}\n";
    let out = render(
        "report.md",
        text,
        &load,
        Format::Markdown,
        Options::default(),
    );
    assert!(out.ok(), "{}", out.errors.join("\n"));
    assert!(
        out.output
            .contains(" 5 January 2025;  5 January 2025, 14 February 2025"),
        "{}",
        out.output
    );
    assert!(
        out.output.contains("| 14 February 2025 |"),
        "{}",
        out.output
    );
}

#[test]
fn a_cell_of_a_time_column_is_shown_in_its_unit() {
    let out = markdown(
        "---\nfiles: [Runs.omx]\n---\n\nBurn {{ Runs[Burn; 0] }}, lap {{ Runs[Lap; 0] }}.\n",
    );
    assert!(out.contains("Burn 139s, lap 1.5h."), "{out}");
}

// -- plots (add-plot-declarations) -------------------------------------------

const PLOTS: &str = "\
---
files: [Sales.omx]
---

# Sales

```omx
=plot Rev
\ntype: line
data: Sales
title: Revenue
\n=end plot\n```

After.
";

fn page_of(text: &str) -> String {
    let out = render("report.md", text, &load, Format::Html, Options::default());
    assert!(out.ok(), "{}", out.errors.join("\n"));
    out.output
}

#[test]
fn a_plot_in_a_block_is_drawn_in_its_place() {
    let md = markdown(PLOTS);
    assert!(md.contains("<svg"), "{md}");
    assert!(md.contains(">Revenue<"));
    assert!(!md.contains("=plot Rev\n\n=end plot"));
    assert!(md.contains("</svg>\n\nAfter."), "{md}");
}

#[test]
fn a_plot_is_an_html_block_in_a_page() {
    let page = page_of(PLOTS);
    assert!(page.contains("<svg"), "{page}");
    // Not wrapped as text, and the paragraph after it is still a paragraph.
    assert!(!page.contains("&lt;svg"), "{page}");
    assert!(page.contains("<p>After.</p>"), "{page}");
}

#[test]
fn a_block_shows_its_sheet_and_its_plot() {
    let md = markdown(
        "# Sales\n\n```omx\n=sheet Sales\n\nMonth | Revenue\nJan   | 100\nFeb   | 120\n\n=end sheet\n\n=plot Rev\n\ntype: bar\ndata: Sales\n\n=end plot\n```\n\nAfter.\n",
    );
    assert!(md.contains("| Jan"), "{md}");
    assert!(md.contains("<rect"), "{md}");
    assert!(md.find("| Jan").unwrap() < md.find("<svg").unwrap());
    let page = page_of(
        "```omx\n=sheet Sales\n\nMonth | Revenue\nJan   | 100\n\n=end sheet\n\n=plot Rev\n\ntype: bar\ndata: Sales\n\n=end plot\n```\n\nAfter.\n",
    );
    assert!(page.contains("<table") && page.contains("<svg"), "{page}");
}

#[test]
fn a_plot_by_name_is_drawn_where_it_is_written() {
    let md = markdown(
        "---\nfiles: [Sales.omx]\n---\n\n```omx\n=plot Rev\n\ntype: pie\ndata: Sales\n\n=end plot\n```\n\nThe split:\n\n{{ Rev }}\n\nAfter.\n",
    );
    // Once, where it is written; the block draws it too.
    assert_eq!(md.matches("<svg").count(), 2, "{md}");
    assert_eq!(md.matches("<path").count(), 6, "{md}");
}

#[test]
fn a_plot_takes_what_a_pipeline_gives() {
    let md = markdown(
        "---\nfiles: [Sales.omx]\n---\n\n```omx\n=plot Rev\n\ntype: bar\ndata: Sales |> filter(Revenue > 100)\nx: Month\ny: Revenue\n\n=end plot\n```\n",
    );
    assert_eq!(md.matches("<rect").count(), 2, "{md}");
}

#[test]
fn a_plot_with_a_mistake_is_reported_where_it_is() {
    let e = errors(&PLOTS.replace("type: line", "type: radar"));
    assert!(
        e.contains("`radar` is not a kind of plot") && e.contains("report.md:10"),
        "{e}"
    );
    let e = errors(&PLOTS.replace("title: Revenue", "glow: red"));
    assert!(e.contains("`glow` is not a control"), "{e}");
    let e = errors(&PLOTS.replace("data: Sales", "data: Sales\ny: Cost"));
    assert!(
        e.contains("no column `Cost`") && e.contains("Month, Revenue"),
        "{e}"
    );
    let e = errors(&PLOTS.replace("data: Sales", "data: Sales\ny: Month"));
    assert!(e.contains("cannot be plotted"), "{e}");
}
