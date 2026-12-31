// Copyright (c) 2026 Stephen Roe

//! The fenced code kept in a file's notes, for `omasheet code`: a file may
//! carry the script that fills it, split across its notes.

use omasheet_engine::omx::file::{NoteTarget, parse_file};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};

/// The code of the fenced blocks in the notes of the `.omx` text, joined in
/// file order with nothing added. `target` keeps the notes with those
/// brackets alone, and `lang` the blocks of that language. Nothing is run.
pub fn extract(text: &str, target: Option<&str>, lang: Option<&str>) -> Result<String, String> {
    let mut diags = Vec::new();
    let notes = parse_file(text, 0, &mut diags).notes;
    // Its code would be left out, and what is left would look whole.
    if diags
        .iter()
        .any(|d| d.message == "this note is never closed")
    {
        return Err("a note is never closed: end it with a line `=end note`".into());
    }
    let squeeze = |s: &str| s.split_whitespace().collect::<String>();
    let wanted = target.map(squeeze);
    let notes: Vec<_> = notes
        .iter()
        .filter(|n| wanted.as_ref().is_none_or(|t| squeeze(&n.target) == *t))
        .collect();
    if let (Some(target), true) = (target, notes.is_empty()) {
        return Err(format!("there is no note on `{target}`"));
    }
    // The lines as written: the parsed text of a note has its line ends
    // trimmed, and code is to come back as it went in.
    let blocks: Vec<(String, String)> = notes
        .iter()
        .flat_map(|n| fences(body(&text[n.span.start as usize..n.span.end as usize])))
        .filter(|(l, _)| lang.is_none_or(|want| l == want))
        .collect();
    if blocks.is_empty() {
        let kind = lang.map(|l| format!("{l} ")).unwrap_or_default();
        return Err(format!("there is no {kind}code in the notes"));
    }
    let mut langs: Vec<&str> = blocks.iter().map(|(l, _)| l.as_str()).collect();
    langs.sort_unstable();
    langs.dedup();
    if langs.len() > 1 {
        let named: Vec<&str> = langs
            .iter()
            .map(|l| if l.is_empty() { "(none)" } else { l })
            .collect();
        return Err(format!(
            "the notes hold code in more than one language: {}; choose one with --lang",
            named.join(", ")
        ));
    }
    Ok(blocks.into_iter().map(|(_, code)| code).collect())
}

/// The prompts of the `.omx` text, for `omasheet prompts`, in the order to
/// apply them: the file's, then the sheets' in file order. `target` keeps
/// one sheet's alone. Each is its sheet, empty for the file, and its text.
pub fn prompts(text: &str, target: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let mut diags = Vec::new();
    let found = parse_file(text, 0, &mut diags).prompts;
    if diags.iter().any(|d| d.message.ends_with("is never closed")) {
        return Err("a note or a prompt is never closed".into());
    }
    let mut kept = Vec::new();
    for p in found {
        let at = match NoteTarget::parse(&p.target) {
            Some(NoteTarget::File) => String::new(),
            Some(NoteTarget::Sheet(s)) => s,
            _ => return Err(format!("`{}` is not what a prompt can be about", p.target)),
        };
        if target.is_none_or(|t| t.trim() == at) {
            kept.push((at, p.text));
        }
    }
    if kept.is_empty() {
        return Err(match target {
            Some(t) => format!("there is no prompt for `{t}`"),
            None => "there is no prompt in the file".into(),
        });
    }
    // The file's first; the sort keeps the rest as written.
    kept.sort_by_key(|(at, _)| !at.is_empty());
    Ok(kept)
}

/// A note less its `=note` and `=end note` lines; a one-liner has no body.
fn body(note: &str) -> &str {
    let Some((_, rest)) = note.split_once('\n') else {
        return "";
    };
    rest.rfind('\n').map_or("", |end| &rest[..=end])
}

/// Each fenced block of some Markdown: its language and its code.
fn fences(markdown: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut inside = false;
    for event in Parser::new_ext(markdown, crate::extensions()) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let lang = info.split([' ', ',']).next().unwrap_or_default();
                out.push((lang.to_string(), String::new()));
                inside = true;
            }
            Event::End(TagEnd::CodeBlock) => inside = false,
            Event::Text(t) if inside => {
                if let Some((_, code)) = out.last_mut() {
                    code.push_str(&t);
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "=note\n\n```python\nimport sys\n\n```\n\n=end note\n\n=note[Sales]\n\nRun it.\n\n```python\nif True:\n    x = 1  \n=sheet inside a string\n```\n\n=end note\n\n=sheet Sales\n\n| A |\n| - |\n| 1 |\n\n=end sheet\n";

    #[test]
    fn blocks_are_joined_as_written() {
        let got = extract(FILE, None, None).unwrap();
        assert_eq!(
            got,
            "import sys\n\nif True:\n    x = 1  \n=sheet inside a string\n"
        );
    }

    #[test]
    fn a_target_or_language_narrows_them() {
        let got = extract(FILE, Some("Sales"), Some("python")).unwrap();
        assert!(got.starts_with("if True:"));
        assert!(
            extract(FILE, Some("Costs"), None)
                .unwrap_err()
                .contains("no note on")
        );
        assert!(
            extract(FILE, None, Some("sh"))
                .unwrap_err()
                .contains("no sh code")
        );
    }

    #[test]
    fn mixed_languages_and_unclosed_notes_are_errors() {
        let mixed = format!("{FILE}\n=note\n\n```sh\nls\n```\n\n=end note\n");
        assert!(
            extract(&mixed, None, None)
                .unwrap_err()
                .contains("python, sh")
        );
        assert_eq!(extract(&mixed, None, Some("sh")).unwrap(), "ls\n");
        let open = format!("{FILE}\n=note\n\n```python\nmore\n```\n");
        assert!(
            extract(&open, None, None)
                .unwrap_err()
                .contains("never closed")
        );
    }
}
