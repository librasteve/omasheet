# Tasks: Template strings

## 1. The lexer and parser
- [x] 1.1 `Tok::Template(Vec<TPart>)`: its text and the source of each `{}` with the byte it starts at, a string, a quote or a pair of braces in it skipped over
- [x] 1.2 `\{`, `\}`, `` \` ``, `\\`, `\n` and `\t`; a `{` or a `}` unclosed or alone, and any other escape, are errors with a place and a help line
- [x] 1.3 The parser reads each part where it stands and makes `concat(…)` of them

## 2. The checker and the engine
- [x] 2.1 `concat` of one or more values: a `String`, or a vector of them where any part is a vector
- [x] 2.2 `Func::Interpolate`: a text as it is, an empty value as none, any other as `String()`; a scalar beside a vector is repeated

## 3. Docs, examples and tests
- [x] 3.1 `docs/expressions.md`, `docs/reference.md`, the skill, the function directory
- [x] 3.2 `examples/strings.omx`; the `Map` column of `examples/gps.omx`
- [x] 3.3 Lexer and engine tests
