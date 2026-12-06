//! Markdown, read: what a description written in it says, as blocks of
//! text for whoever shows it, and as words alone for a box.
//!
//! The usual of it: paragraphs, `#` headings, lists inside lists, quotes,
//! fenced code, tables, rules; **strong**, *emphasis*, ~~struck~~, `code`,
//! [links](https://example.com) and `<https://example.com>`; and LikeC4's
//! `[[cloud.api]]` and `[[view:index|the big picture]]`, which name
//! something in the model. HTML is text like any other. Nothing here fails:
//! what is not Markdown is what it says.
//!
//! Nothing here knows what a model is: a name in two brackets is given
//! as it is written, for whoever knows what it names.

mod blocks;
mod inlines;

/// A piece of a text that stands on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    /// `level` from 1, the largest, to 6.
    Heading {
        level: u8,
        text: Vec<Inline>,
    },
    /// Numbered from `start` if it has one, else with bullets.
    List {
        start: Option<u32>,
        items: Vec<Vec<Block>>,
    },
    Quote(Vec<Block>),
    /// Text to show as written, every space of it.
    Code(String),
    Table {
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

/// A piece of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Strong(Vec<Inline>),
    Emphasis(Vec<Inline>),
    Strike(Vec<Inline>),
    Code(String),
    Link {
        url: String,
        text: Vec<Inline>,
    },
    /// `[[to]]` or `[[to|label]]`: something in the model, by name. The
    /// label is empty where none is written.
    Ref {
        to: String,
        label: String,
    },
    /// The line ends here.
    Break,
}

/// A text in Markdown as its blocks.
pub fn parse(text: &str) -> Vec<Block> {
    let lines: Vec<String> = text.lines().map(|l| l.replace('\t', "    ")).collect();
    blocks::blocks(&lines)
}

/// A text that is not Markdown, as the one paragraph it is: its line
/// breaks kept.
pub fn verbatim(text: &str) -> Vec<Block> {
    let mut line = Vec::new();
    for (i, words) in text.lines().enumerate() {
        if i > 0 {
            line.push(Inline::Break);
        }
        if !words.is_empty() {
            line.push(Inline::Text(words.to_string()));
        }
    }
    if line.is_empty() { Vec::new() } else { vec![Block::Paragraph(line)] }
}

/// Blocks as words alone, a line for each paragraph, item and row.
/// `named` says what a `[[name]]` with no label reads as, if it names
/// anything.
pub fn plain(blocks: &[Block], named: &dyn Fn(&str) -> Option<String>) -> String {
    let mut lines = Vec::new();
    plain_blocks(blocks, named, &mut lines);
    lines.join("\n")
}

fn plain_blocks(blocks: &[Block], named: &dyn Fn(&str) -> Option<String>, lines: &mut Vec<String>) {
    let words = |inlines: &[Inline]| {
        let mut out = String::new();
        plain_inlines(inlines, named, &mut out);
        out
    };
    for block in blocks {
        match block {
            Block::Paragraph(text) | Block::Heading { text, .. } => lines.push(words(text)),
            Block::List { start, items } => {
                for (i, item) in items.iter().enumerate() {
                    let mark = match start {
                        Some(n) => format!("{}. ", *n as usize + i),
                        None => "• ".to_string(),
                    };
                    let mut inside = Vec::new();
                    plain_blocks(item, named, &mut inside);
                    let inside = inside.join("\n");
                    for (k, line) in inside.lines().enumerate() {
                        lines.push(format!("{}{line}", if k == 0 { mark.as_str() } else { "  " }));
                    }
                }
            }
            Block::Quote(inside) => plain_blocks(inside, named, lines),
            Block::Code(text) => lines.push(text.clone()),
            Block::Table { head, rows } => {
                for row in std::iter::once(head).chain(rows) {
                    lines.push(row.iter().map(|cell| words(cell)).collect::<Vec<_>>().join(" | "));
                }
            }
            Block::Rule => {}
        }
    }
}

fn plain_inlines(inlines: &[Inline], named: &dyn Fn(&str) -> Option<String>, out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(text) | Inline::Code(text) => out.push_str(text),
            Inline::Strong(inside)
            | Inline::Emphasis(inside)
            | Inline::Strike(inside)
            | Inline::Link { text: inside, .. } => plain_inlines(inside, named, out),
            Inline::Ref { to, label } if label.is_empty() => {
                out.push_str(&named(to).unwrap_or_else(|| to.clone()));
            }
            Inline::Ref { label, .. } => out.push_str(label),
            Inline::Break => out.push('\n'),
        }
    }
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
