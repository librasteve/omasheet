# Proposal: Template strings

## Why

OMX could not build text from values: there is no string `+`, no `replace` and no `concat`, and `++` joins vectors. A column such as a map link, `https://www.openstreetmap.org/?mlat=51.5&mlon=-0.1`, had to be typed out by hand beside the coordinates it repeats, and `hi I am {Name}` could not be written at all.

## What Changes

- **omx-expressions**: ADDED. A template string, written in backticks: `` `hi I am {Name}` ``. `{expr}` writes the value of any expression into the text. A text goes in as it is, and any other value as `String()` writes it.
- **omx-expressions**: ADDED. `concat(a, b, …)`, the function a template is: its arguments written as text and joined.

A single-quoted string is not changed: `{` in it is still only a brace, so `'a{2}'` as a pattern and every existing file read as before.

## Impact

- `omasheet-omx`: `Tok::Template` and `TPart` in `lexer.rs`; the parser makes `concat(…)` of the text and the parsed expressions, each with its own place in the file for errors; `check.rs` types it, `Func::Interpolate` in `ir.rs`; `funcs.rs` documents `concat`
- `omasheet-engine`: `Func::Interpolate` in `eval.rs`. It is the engine's, never lowered: an exact number cannot be written by Polars
- `docs/expressions.md`, `docs/reference.md`, `skill/omasheet/SKILL.md`
- `examples/strings.omx` (new), `examples/gps.omx` (the `Map` column is a template)
- Tests: `omasheet-engine/tests/templates.rs`, and the lexer's own

## Out of Scope

- A format inside the braces, `{Price:.2f}`: `fmt` does it
- A bare number of an angle, `.degrees()`: `{Where.lat() / 1°}` does it
- Lowering a template of text columns to Polars `concat_str`
- Another quote or a prefix, `f'…'`
