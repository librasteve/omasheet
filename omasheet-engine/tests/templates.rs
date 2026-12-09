// Copyright (c) 2026 Stephen Roe

//! The scenarios of `openspec/changes/add-string-interpolation`: a template
//! string in backticks, `{}` writing the value of an expression into it.

use omasheet_engine::eval;

fn shown(expr: &str) -> String {
    let out = eval(None, "<expression>", expr);
    assert!(out.ok(), "`{expr}` failed:\n{}", out.errors.join("\n"));
    out.output.trim_end().to_string()
}

fn error(expr: &str) -> String {
    let out = eval(None, "<expression>", expr);
    assert!(!out.ok(), "`{expr}` should fail");
    out.errors.join("\n")
}

#[test]
fn an_expression_is_written_into_the_text() {
    assert_eq!(shown("`hi I am {6 * 7}`"), "hi I am 42");
    assert_eq!(shown("`{1}{2}{3}`"), "123");
    assert_eq!(shown("``"), "");
}

#[test]
fn a_value_is_written_as_string_writes_it() {
    assert_eq!(
        shown("`{5kg} {1/3} {0.10} {<1.5,2.5>} {true}`"),
        "5kg 1/3 0.1 1.5,2.5 true"
    );
    assert_eq!(shown("`{(51.5074°) / 1°}`"), "51.5074");
    // A text goes in as it is, not quoted, and a format is asked for.
    assert_eq!(shown("`<{'a b'}>`"), "<a b>");
    assert_eq!(shown("`{3.14159.fmt('.2f')}`"), "3.14");
}

#[test]
fn braces_and_a_backtick_are_escaped() {
    assert_eq!(shown("`\\{a\\} \\``"), "{a} `");
}

#[test]
fn a_template_nests_and_is_concat() {
    assert_eq!(shown("`n={`inner {1}`}`"), "n=inner 1");
    assert_eq!(shown("concat('a', 1, 'b')"), "a1b");
    assert_eq!(shown("`{'x'}`.len_chars()"), "1");
}

#[test]
fn a_vector_makes_a_vector_of_text() {
    assert_eq!(shown("`{[1, 2, 3]}!`"), "['1!', '2!', '3!']");
    assert_eq!(shown("`{[1, 2]}-{[3, 4]}`"), "['1-3', '2-4']");
}

#[test]
fn a_mistake_is_said_where_it_is() {
    let missing = error("`a {1`");
    assert!(
        missing.contains("never closed") && missing.contains("1:4"),
        "{missing}"
    );
    assert!(error("`a } b`").contains("no `{`"));
    assert!(error("`{}`").contains("expected an expression"));
    assert!(error("`{1 +}`").contains("1:6"));
    assert!(error("`\\q`").contains("unknown escape"));
}

#[test]
fn a_line_break_in_a_template_is_layout() {
    assert_eq!(shown("`a={1}\n      &b={2}`"), "a=1&b=2");
    assert_eq!(shown("`a\\nb`"), "a\nb");
}
