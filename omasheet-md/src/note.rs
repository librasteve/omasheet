// Copyright (c) 2026 Stephen Roe

//! A note's Markdown cut into what the notes pane draws apart: its headings,
//! which fold what is under them, its fenced code, which is highlighted, and
//! the Markdown between.

use crate::highlight::highlight;
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};

/// A piece of a note, in the order written.
#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    /// Markdown with no heading or fence of its own.
    Text(String),
    /// A heading, as written, and its level from 1.
    Heading(u8, String),
    /// The inside of a fenced block, as HTML with a `span` of a class for
    /// each comment, string, number and keyword.
    Code(String),
}

/// The blocks of `note`. A heading or fence inside a list or a quote stays in
/// the Markdown around it.
pub fn blocks(note: &str) -> Vec<Block> {
    let parser = Parser::new_ext(note, crate::extensions());
    // Each piece of Markdown takes the definitions its links may name.
    let mut links: Vec<String> = parser
        .reference_definitions()
        .iter()
        .map(|(label, def)| format!("[{label}]: <{}>", def.dest))
        .collect();
    links.sort();
    let text = |from: usize, to: usize, out: &mut Vec<Block>| {
        let part = note[from..to].trim_matches('\n');
        if part.trim().is_empty() {
            return;
        }
        let mut part = part.to_string();
        if !links.is_empty() {
            part.push_str("\n\n");
            part.push_str(&links.join("\n"));
        }
        out.push(Block::Text(part));
    };
    let mut out = Vec::new();
    let (mut depth, mut done) = (0usize, 0);
    for (event, range) in parser.into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    let block = match tag {
                        Tag::Heading { level, .. } => Some(Block::Heading(
                            level as u8,
                            note[range.clone()].trim_end().to_string(),
                        )),
                        Tag::CodeBlock(CodeBlockKind::Fenced(info)) => {
                            Some(Block::Code(highlight(&info, &fenced(&note[range.clone()]))))
                        }
                        _ => None,
                    };
                    if let Some(block) = block {
                        text(done, range.start, &mut out);
                        out.push(block);
                        done = range.end;
                    }
                }
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    text(done, note.len(), &mut out);
    out
}

/// The lines inside a fenced block, less the indent of the fence.
fn fenced(block: &str) -> String {
    let mut out = String::new();
    for event in Parser::new(block) {
        if let Event::Text(t) = event {
            out.push_str(&t);
        }
    }
    out.truncate(out.trim_end_matches('\n').len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_and_fences_are_cut_out() {
        let note = "intro\n\n## Two\n\nbody\n\n```rust\nlet a = 1;\n```\n- # in a list";
        let got = blocks(note);
        assert_eq!(got.len(), 5);
        assert_eq!(got[0], Block::Text("intro".into()));
        assert_eq!(got[1], Block::Heading(2, "## Two".into()));
        assert!(matches!(&got[3], Block::Code(html) if html.contains("class=\"k\">let<")));
        assert_eq!(got[4], Block::Text("- # in a list".into()));
    }
}
