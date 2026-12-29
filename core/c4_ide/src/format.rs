//! Format the spaces between tokens, keeping the author's line breaks.
//! The lexer knows which braces are in comments, URLs and quoted text.

use c4_model::{Lexeme, LexemeKind, lexemes};

#[derive(Clone, Copy, Default)]
pub struct FormatOptions {
    pub trim_trailing_whitespace: bool,
    pub trim_final_newlines: bool,
    pub insert_final_newline: bool,
}

#[derive(Default)]
struct Layout {
    blocks: Vec<char>,
    hanging: bool,
    selector: bool,
}

impl Layout {
    fn indent(&self, word: &str, kind: &LexemeKind) -> usize {
        // Parentheses and arrays already give their contents an extra level.
        let extra = self.blocks.last() == Some(&'{')
            && !matches!(word, "}" | "]" | ")")
            && (self.hanging || matches!(kind, LexemeKind::Str) || word == ",");
        self.blocks.len() + usize::from(extra)
    }

    fn advance(&mut self, word: &str, kind: &LexemeKind) {
        if matches!(kind, LexemeKind::Comment) {
            return;
        }
        if matches!(word, "{" | "(" | "[") {
            self.blocks.push(word.as_bytes()[0] as char);
        }
        // An arrow can finish an include/exclude selector (e.g. "a ->").
        // A comma keeps the list going, even across a comment or blank line.
        if matches!(word, "include" | "exclude") {
            self.selector = true;
        }
        self.hanging = matches!(word, "include" | "exclude" | "," | "=")
            || (!self.selector && matches!(word, "->" | "<-" | "<->" | "]->"));
    }
}

/// Reindent a document one `indent` per level. Keep the contents of
/// multiline tokens verbatim, including the indent of a closing quote.
pub fn format_document(text: &str, indent: &str, options: FormatOptions) -> String {
    let tokens = lexemes(text);
    let mut rest = tokens.as_slice();
    let mut layout = Layout::default();
    let mut through = 0;
    let mut out = String::with_capacity(text.len());
    for (i, raw) in text.split_inclusive('\n').enumerate() {
        let row = i as u32 + 1;
        let n = rest.partition_point(|t| t.start.0 == row);
        let (here, later) = rest.split_at(n);
        rest = later;
        let line = raw.trim_end_matches(['\r', '\n']);
        let ending = &raw[line.len()..];
        let continuation = row <= through;
        if let Some(last) = here.last() {
            through = last.end.0;
        }
        let start = out.len();
        format_line(line, here, continuation, &mut layout, indent, &mut out);
        if options.trim_trailing_whitespace && row >= through && !continuation {
            out.truncate(start + out[start..].trim_end_matches([' ', '\t']).len());
        }
        out.push_str(ending);
    }
    let newline =
        if text.split_once('\n').is_some_and(|(line, _)| line.ends_with('\r')) { "\r\n" } else { "\n" };
    if options.trim_final_newlines && out.ends_with('\n') {
        out.truncate(out.trim_end_matches(['\r', '\n']).len());
        if !out.is_empty() {
            out.push_str(newline);
        }
    }
    if options.insert_final_newline && !out.is_empty() && !out.ends_with('\n') {
        out.push_str(newline);
    }
    out
}

fn format_line(
    line: &str,
    tokens: &[Lexeme],
    continuation: bool,
    layout: &mut Layout,
    indent: &str,
    out: &mut String,
) {
    if tokens.is_empty() {
        out.push_str(line);
        return;
    }
    // Lexer columns count characters. Convert each boundary once per line.
    let offsets: Vec<_> = line.char_indices().map(|(i, _)| i).chain([line.len()]).collect();
    let mut cursor = 0;
    let mut previous = "";
    for (index, token) in tokens.iter().enumerate() {
        let start = offsets[token.start.1 as usize - 1];
        let end = if token.end.0 == token.start.0 {
            offsets.get(token.end.1 as usize - 1).copied().unwrap_or(line.len())
        } else {
            line.len()
        };
        let word = &line[start..end];
        let gap = &line[cursor..start];
        if matches!(word, "}" | ")" | "]") {
            layout.blocks.pop();
        }
        if !gap.trim_matches([' ', '\t']).is_empty() || (index == 0 && continuation) {
            // Never discard unrecognized input, even in an incomplete buffer.
            out.push_str(gap);
        } else if index == 0 {
            for _ in 0..layout.indent(word, &token.kind) {
                out.push_str(indent);
            }
        } else if previous == "{" && word == "}" {
            // Empty blocks stay compact.
        } else if spaced(previous)
            || spaced(word)
            || matches!(previous, "{" | "," | ";" | "]->")
            || matches!(word, "{" | "}" | "-[")
        {
            out.push(' ');
        } else {
            out.push_str(gap);
        }
        out.push_str(word);
        layout.advance(word, &token.kind);
        cursor = end;
        previous = word;
    }
    layout.selector &= layout.hanging;
    out.push_str(&line[cursor..]);
}

fn spaced(word: &str) -> bool {
    matches!(word, "=" | "==" | "!=" | "!==" | "->" | "<-" | "<->")
}

#[cfg(test)]
#[path = "../tests/format.rs"]
mod tests;
