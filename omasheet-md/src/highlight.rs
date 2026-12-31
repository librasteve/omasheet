// Copyright (c) 2026 Stephen Roe

//! Highlighting of fenced code in a note: comments, strings, numbers and
//! keywords, by the language the fence names. It reads no more of a language
//! than that, so as to need no grammar files.

/// What tells one language's comments, strings and words from another's.
struct Lang {
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static str,
    keywords: &'static str,
    /// Keywords match in either case, as SQL's do.
    any_case: bool,
}

const C_LIKE: Lang = Lang {
    line: &["//"],
    block: Some(("/*", "*/")),
    quotes: "\"'",
    keywords: "",
    any_case: false,
};

const HASH: Lang = Lang {
    line: &["#"],
    block: None,
    quotes: "\"'",
    keywords: "",
    any_case: false,
};

fn lang(name: &str) -> Option<Lang> {
    let c = |keywords| Lang { keywords, ..C_LIKE };
    let h = |keywords| Lang { keywords, ..HASH };
    Some(match name {
        "omx" | "omasheet" => Lang {
            quotes: "\"'`",
            ..c(
                "const fn zone if then else and or xor nand nor not in by xx true false sheet view plot note prompt end",
            )
        },
        "rust" | "rs" => c(
            "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while",
        ),
        "c" | "h" | "cpp" | "c++" | "cc" | "hpp" => c(
            "auto bool break case catch char class const constexpr continue default delete do double else enum extern false float for if inline int long namespace new nullptr private protected public return short signed sizeof static struct switch template this throw true try typedef typename union unsigned using virtual void volatile while",
        ),
        "java" | "kotlin" | "kt" | "cs" | "csharp" => c(
            "abstract as boolean break byte case catch char class const continue data default do double else enum extends false final finally float for fun if implements import in instanceof int interface is long namespace new null object override package private protected public return short static string super switch this throw throws true try using val var void when while",
        ),
        "swift" => c(
            "as break case catch class continue default defer do else enum extension false for func guard if import in init let nil protocol return self static struct switch throw throws true try var where while",
        ),
        "go" | "golang" => Lang {
            quotes: "\"'`",
            ..c(
                "break case chan const continue default defer else fallthrough false for func go goto if import interface map nil package range return select struct switch true type var",
            )
        },
        "js" | "javascript" | "jsx" | "ts" | "typescript" | "tsx" | "qml" => Lang {
            quotes: "\"'`",
            ..c(
                "as async await break case catch class const continue default delete do else enum export extends false finally for from function if import in instanceof interface let new null of property readonly return signal static super switch this throw true try type typeof undefined var void while yield",
            )
        },
        "json" | "json5" | "jsonc" => c("true false null"),
        "css" | "scss" => Lang {
            line: &[],
            ..c("important")
        },
        "sql" => Lang {
            line: &["--"],
            any_case: true,
            ..c(
                "add all alter and as asc between by case create cross delete desc distinct drop else end exists false from full group having in index inner insert into is join key left like limit not null offset on or order outer over partition primary right select set table then true union update values view when where with",
            )
        },
        "python" | "py" => h(
            "False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda match case nonlocal not or pass raise return try while with yield",
        ),
        "sh" | "bash" | "zsh" | "shell" => h(
            "case do done elif else esac exit export fi for function if in local return set then until while",
        ),
        "ruby" | "rb" => h(
            "alias and begin break case class def do else elsif end ensure false for if in module next nil not or redo rescue retry return self super then true undef unless until when while yield",
        ),
        "raku" | "rakudo" | "perl" => h(
            "class constant do else elsif enum for gather given grammar has if last loop make method module multi my next our proto regex repeat return role rule say sub subset take token unit unless until use when while with",
        ),
        "yaml" | "yml" => h("true false null yes no"),
        "toml" => h("true false"),
        "html" | "xml" | "svg" => Lang {
            line: &[],
            block: Some(("<!--", "-->")),
            quotes: "\"'",
            keywords: "",
            any_case: false,
        },
        _ => return None,
    })
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

/// How long the string opening `rest` is, if one does.
fn string(rest: &str, quotes: &str) -> Option<usize> {
    let q = rest.chars().next().filter(|c| quotes.contains(*c))?;
    let triple: String = std::iter::repeat_n(q, 3).collect();
    if rest.starts_with(&triple) {
        return Some(rest[3..].find(&triple).map_or(rest.len(), |at| at + 6));
    }
    let mut escaped = false;
    for (at, c) in rest.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == q {
            return Some(at + 1);
        } else if c == '\n' && q != '`' {
            break;
        }
    }
    // A quote left open is only itself: an apostrophe, a Rust lifetime.
    None
}

/// What a language writes beyond the comments, strings and keywords.
struct Marks {
    /// The sigils that start a variable's name.
    sigils: &'static str,
    /// `@name` is a decorator or an annotation.
    decorators: bool,
    /// A name may hold `-`, as CSS's and Raku's do.
    hyphens: bool,
    /// What follows the name of a key, `name:` or `name =`.
    key: &'static str,
}

fn marks(name: &str) -> Marks {
    Marks {
        sigils: match name {
            "sh" | "bash" | "zsh" | "shell" => "$",
            "raku" | "rakudo" | "perl" => "$@%",
            "ruby" | "rb" => "$@",
            _ => "",
        },
        decorators: matches!(
            name,
            "python"
                | "py"
                | "java"
                | "kotlin"
                | "kt"
                | "js"
                | "javascript"
                | "jsx"
                | "ts"
                | "typescript"
                | "tsx"
                | "swift"
        ),
        hyphens: matches!(
            name,
            "css" | "scss" | "yaml" | "yml" | "toml" | "raku" | "rakudo" | "html" | "xml" | "svg"
        ),
        key: match name {
            "json" | "json5" | "jsonc" | "yaml" | "yml" | "css" | "scss" => ":",
            "toml" | "html" | "xml" | "svg" => "=",
            _ => "",
        },
    }
}

const CONSTANTS: &str = "true false null nil None True False undefined NULL Nil NaN Inf";
const TYPES: &str = "bool char str u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64 int float double long short void string number boolean byte rune uint dict list set tuple bytes object";
/// The words the name of a function or a type follows.
const DEFINES_FN: &str = "fn def func fun function sub method";
const DEFINES_TYPE: &str = "class struct enum trait interface impl type role grammar module";

fn among(words: &str, word: &str) -> bool {
    words.split(' ').any(|w| w == word)
}

fn word_len(rest: &str, hyphens: bool) -> usize {
    rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || (hyphens && c == '-')))
        .unwrap_or(rest.len())
}

/// How long the variable opening `rest` is, sigil and all, if one does.
fn variable(rest: &str, sigils: &str) -> Option<usize> {
    let sigil = rest.chars().next().filter(|c| sigils.contains(*c))?;
    let after = &rest[1..];
    if sigil == '$' && after.starts_with(['{', '(']) {
        // `${name}` is one name; `$(` opens a command, its `$` alone.
        return Some(if after.starts_with('{') {
            after.find('}').map_or(1, |i| i + 2)
        } else {
            1
        });
    }
    // Raku's twigils: `$!name`, `@*ARGS`, `$.name`.
    let twigil = usize::from(after.starts_with(['!', '*', '.', '?']));
    let len = word_len(&after[twigil..], true);
    if len > 0 {
        Some(1 + twigil + len)
    } else {
        // `$#`, `$?`, `$_`.
        (sigil == '$' && after.starts_with(['#', '?', '@', '*', '!'])).then_some(2)
    }
}

/// `code` as HTML, each part of it in a `span` of a class: `c` a comment,
/// `s` a string, `n` a number or a constant, `k` a keyword, `f` a function's
/// name, `t` a type's, `v` a variable, `p` a key or a property, `a` an
/// attribute or a decorator, `o` an operator. In a language it does not know
/// it is only escaped.
pub fn highlight(info: &str, code: &str) -> String {
    let name = info
        .split(|c: char| c.is_whitespace() || c == ',' || c == '{')
        .find(|s| !s.is_empty())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut out = String::new();
    let Some(lang) = lang(&name) else {
        escape(code, &mut out);
        return out;
    };
    let marks = marks(&name);
    let markup = matches!(name.as_str(), "html" | "xml" | "svg");
    let rust = matches!(name.as_str(), "rust" | "rs");
    let mut at = 0;
    let mut before = ' ';
    let mut last_word = "";
    while at < code.len() {
        let rest = &code[at..];
        let c = rest.chars().next().unwrap_or(' ');
        let (class, len) = if let Some((open, close)) =
            lang.block.filter(|(open, _)| rest.starts_with(open))
        {
            let end = rest[open.len()..]
                .find(close)
                .map_or(rest.len(), |i| open.len() + i + close.len());
            ("c", end)
        } else if lang.line.iter().any(|m| {
            // `$#` and `a#b` are no comment.
            rest.starts_with(m) && (*m != "#" || before.is_whitespace())
        }) {
            ("c", rest.find('\n').unwrap_or(rest.len()))
        } else if rust && (rest.starts_with("#[") || rest.starts_with("#![")) {
            ("a", rest.find(']').map_or(rest.len(), |i| i + 1))
        } else if let Some(len) = string(rest, lang.quotes)
            // A lifetime, `<'a, 'b>`, is no string.
            .filter(|&len| !(c == '\'' && rust && len > 4))
        {
            let next = rest[len..].trim_start_matches([' ', '\t']);
            let key = marks.key == ":" && next.starts_with(':');
            (if key { "p" } else { "s" }, len)
        } else if let Some(len) = variable(rest, marks.sigils) {
            ("v", len)
        } else if marks.decorators && c == '@' && word_len(&rest[1..], false) > 0 {
            ("a", 1 + word_len(&rest[1..], false))
        } else if c.is_alphanumeric() || c == '_' {
            let digit = c.is_ascii_digit();
            let len = if digit {
                rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
                    .unwrap_or(rest.len())
            } else {
                word_len(rest, marks.hyphens)
            };
            let word = &rest[..len];
            let keyword = lang.keywords.split(' ').any(|k| {
                if lang.any_case {
                    k.eq_ignore_ascii_case(word)
                } else {
                    k == word
                }
            });
            let after = &rest[len..];
            let next = after.trim_start_matches([' ', '\t']);
            // A key opens its line, or follows a brace or a comma; a tag's
            // attribute stands anywhere.
            let opens = code[..at]
                .trim_end_matches([' ', '\t', '-'])
                .chars()
                .next_back()
                .is_none_or(|c| "\n{;,[".contains(c));
            let shouted = word.len() > 1
                && word.chars().any(|c| c.is_ascii_uppercase())
                && !word.chars().any(|c| c.is_lowercase());
            let class = if digit || among(CONSTANTS, word) {
                "n"
            } else if markup && (before == '<' || before == '/') {
                "k"
            } else if !marks.key.is_empty() && next.starts_with(marks.key) && (markup || opens) {
                "p"
            } else if keyword {
                "k"
            } else if matches!(name.as_str(), "python" | "py")
                && next.starts_with('=')
                && !next.starts_with("==")
                && code[..at].trim_end().ends_with(['(', ','])
            {
                // An argument named in a call.
                "p"
            } else if among(DEFINES_FN, last_word)
                || next.starts_with('(')
                || (rust && after.starts_with('!') && !after.starts_with("!="))
            {
                "f"
            } else if shouted && !lang.any_case {
                "n"
            } else if among(TYPES, word)
                || among(DEFINES_TYPE, last_word)
                || (word.starts_with(char::is_uppercase) && word.chars().any(char::is_lowercase))
            {
                "t"
            } else {
                ""
            };
            last_word = word;
            (class, len)
        } else if "+-*/%=<>!&|^~?:".contains(c) && !markup {
            ("o", c.len_utf8())
        } else {
            ("", c.len_utf8())
        };
        if class.is_empty() {
            escape(&rest[..len], &mut out);
        } else {
            out.push_str(&format!("<span class=\"{class}\">"));
            escape(&rest[..len], &mut out);
            out.push_str("</span>");
        }
        before = rest[..len].chars().next_back().unwrap_or(' ');
        at += len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_the_parts() {
        assert_eq!(
            highlight("py", "if x < 2: # no"),
            "<span class=\"k\">if</span> x <span class=\"o\">&lt;</span> <span class=\"n\">2</span><span class=\"o\">:</span> <span class=\"c\"># no</span>"
        );
        assert_eq!(
            highlight("sh", "echo $HOME"),
            "echo <span class=\"v\">$HOME</span>"
        );
        assert_eq!(highlight("", "a<b"), "a&lt;b");
    }
}
