// Copyright (c) 2026 Stephen Roe

//! The scenarios of the `notes` spec: `=note` blocks and one-liners, what
//! they name, and what is refused.

use omasheet_omx::compile;
use omasheet_omx::file::{NoteTarget, parse_file};

const SHEET: &str = "=sheet Orders\n\n| Qty |\n| --- |\n| 3   |\n| 4   |\n\n=end sheet\n";

fn notes(text: &str) -> Vec<(String, String)> {
    let ast = parse_file(text, 0, &mut Vec::new());
    ast.notes.into_iter().map(|n| (n.target, n.text)).collect()
}

fn problems(text: &str) -> Vec<String> {
    compile(text, 0).1.into_iter().map(|d| d.message).collect()
}

#[test]
fn a_block_is_a_note_of_its_sheet() {
    let text = format!("=note[Orders]\n\nOrders for a **small** shop.\n\n=end note\n\n{SHEET}");
    assert_eq!(
        notes(&text),
        [("Orders".into(), "Orders for a **small** shop.".into())]
    );
    assert!(problems(&text).is_empty());
}

#[test]
fn a_one_liner_takes_no_end() {
    let text = format!("=note[Orders.Qty] Units sold\n\n=note Here is a note\n\n{SHEET}");
    assert_eq!(
        notes(&text),
        [
            ("Orders.Qty".into(), "Units sold".into()),
            ("".into(), "Here is a note".into())
        ]
    );
    assert!(problems(&text).is_empty());
}

#[test]
fn blank_lines_may_lie_between_a_note_and_its_sheet() {
    let text = format!("=note[Orders] Gap\n\n\n\n{SHEET}");
    assert_eq!(notes(&text).len(), 1);
    assert!(problems(&text).is_empty());
}

#[test]
fn every_target_form_is_read() {
    let forms = [
        ("", NoteTarget::File),
        ("Orders", NoteTarget::Sheet("Orders".into())),
        (
            "Orders.Qty",
            NoteTarget::Column("Orders".into(), "Qty".into()),
        ),
        ("Orders[;3]", NoteTarget::Row("Orders".into(), 3)),
        (
            "Orders[Qty;3]",
            NoteTarget::Cell("Orders".into(), "Qty".into(), 3),
        ),
    ];
    for (text, form) in forms {
        assert_eq!(NoteTarget::parse(text), Some(form.clone()), "{text}");
        assert_eq!(form.text(), text);
    }
    assert_eq!(NoteTarget::parse("Orders[Qty]"), None);
    assert_eq!(NoteTarget::parse("1x"), None);
}

#[test]
fn a_block_never_closed_is_an_error() {
    let text = format!("=note[Orders]\n\nno end\n{SHEET}");
    assert!(problems(&text).iter().any(|m| m.contains("never closed")));
}

#[test]
fn a_note_must_name_what_the_file_has() {
    let text = format!(
        "=note[Orders[Qty;1]] ok\n\n=note[Orders[;5]] row\n\n=note[Orders.Qy] column\n\n=note[Ordrs] sheet\n\n{SHEET}"
    );
    let found = problems(&text);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().any(|m| m.contains("no row 5")));
    assert!(found.iter().any(|m| m.contains("no column `Qy`")));
    assert!(found.iter().any(|m| m.contains("no sheet `Ordrs`")));
}

#[test]
fn a_sheet_of_notes_alone_has_no_table() {
    let text = "=note[About]\n\nHello.\n\n=end note\n\n=sheet About\n\n=end sheet\n";
    assert!(problems(text).is_empty());
    assert_eq!(notes(text).len(), 1);
}

#[test]
fn a_comment_stays_a_comment() {
    let text = format!("// Kept\nconst K = 1\n\n{SHEET}");
    assert!(notes(&text).is_empty());
    assert!(problems(&text).is_empty());
}

#[test]
fn a_note_may_stand_among_the_formula_lines_of_a_sheet() {
    let text = "=sheet T\n\n| A | B | C |\n| - | - | - |\n| 1 | * | * |\n\n=note[T.B] Double it\n\nB := A * 2\n\n=note[T.C]\n\nTriple it.\n\n=end note\n\nC := A * 3\n\n=end sheet\n";
    assert_eq!(
        notes(text),
        [
            ("T.B".into(), "Double it".into()),
            ("T.C".into(), "Triple it.".into())
        ]
    );
    assert!(problems(text).is_empty(), "{:?}", problems(text));
}

#[test]
fn a_note_cannot_name_a_constant_or_a_plot() {
    let text = format!("=note[Rate] A rate\n\nconst Rate = 2\n\n{SHEET}");
    assert_eq!(problems(&text).len(), 1);
}

fn messages(text: &str) -> Vec<String> {
    compile(text, 0).1.into_iter().map(|d| d.message).collect()
}

#[test]
fn two_notes_about_one_thing_are_refused() {
    let text = format!("=note[Orders] One\n\n=note[ Orders ] Two\n\n{SHEET}");
    assert_eq!(messages(&text), ["there is already a note about `Orders`"]);
    // A bare note is about no one thing, and may be written again.
    let text = format!("=note One\n\n=note Two\n\n{SHEET}");
    assert!(messages(&text).is_empty());
}

#[test]
fn a_sheet_is_written_with_an_equals_and_an_end() {
    assert!(messages(SHEET).is_empty());
    // The brackets are the same as a space.
    let text = SHEET.replace("=sheet Orders", "=sheet[Orders]");
    assert!(messages(&text).is_empty());
    // The bare keyword is not read at all.
    let old = SHEET.replace("=sheet", "sheet").replace("=end sheet\n", "");
    assert!(
        messages(&old)
            .iter()
            .any(|m| m.contains("expected `=sheet"))
    );
    // A sheet with no end is not closed.
    let open = SHEET.replace("=end sheet\n", "");
    assert!(messages(&open).iter().any(|m| m.contains("never closed")));
    // An end with nothing to close.
    let stray = format!("{SHEET}=end sheet\n");
    assert!(
        messages(&stray)
            .iter()
            .any(|m| m.contains("closes nothing"))
    );
}

#[test]
fn a_head_alone_needs_no_end() {
    let text = format!("{SHEET}\n\n=sheet Top := Orders |> head(1)\n");
    assert!(messages(&text).is_empty());
    let plot = format!("{SHEET}\n\n=plot P\n\ntype: line\ndata: Orders\n");
    assert!(messages(&plot).iter().any(|m| m.contains("never closed")));
}
