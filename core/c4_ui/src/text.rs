//! What is said at length, for the panel: a description or a note as
//! blocks of text a front end lays out with its own type. What each piece
//! is, is decided here; a front end reads no Markdown.

use c4_markdown::{self as markdown, Inline};
use c4_model::{Linked, Model, Text, TreeKind};
use serde::Serialize;

use crate::Item;

/// A piece of a text that stands on its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Block {
    Paragraph {
        spans: Vec<Span>,
    },
    /// `level` from 1, the largest, to 6.
    Heading {
        level: u8,
        spans: Vec<Span>,
    },
    /// Numbered from `start` if `ordered`, else with bullets. An item is
    /// blocks of its own.
    List {
        ordered: bool,
        start: u32,
        items: Vec<Vec<Block>>,
    },
    Quote {
        blocks: Vec<Block>,
    },
    /// To show as written, every space of it, in type of one width.
    Code {
        text: String,
    },
    /// Each cell is a line of spans; a row may be shorter than the head.
    Table {
        head: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
    },
    /// A line across.
    Rule,
}

/// A piece of a line.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Span {
    Text {
        text: String,
    },
    Strong {
        spans: Vec<Span>,
    },
    Emphasis {
        spans: Vec<Span>,
    },
    Strike {
        spans: Vec<Span>,
    },
    Code {
        text: String,
    },
    /// Somewhere else to go: `url` is the web's, a letter's, or beside
    /// the page.
    Link {
        url: String,
        spans: Vec<Span>,
    },
    /// Something in the model, named in the text: tap it as any item.
    Tap {
        item: Item,
    },
    /// The line ends here.
    Break,
}

/// Turns what the model says into what the screen shows, where a
/// `[[name]]` is something to tap.
pub(crate) struct Reader<'a> {
    pub(crate) model: &'a Model,
    /// The tree the view showing is of: an element is selected only
    /// where elements are shown.
    pub(crate) tree: TreeKind,
}

impl Reader<'_> {
    pub(crate) fn blocks(&self, text: &Text) -> Vec<Block> {
        self.all(&text.blocks())
    }

    fn all(&self, blocks: &[markdown::Block]) -> Vec<Block> {
        blocks.iter().map(|block| self.block(block)).collect()
    }

    fn block(&self, block: &markdown::Block) -> Block {
        match block {
            markdown::Block::Paragraph(text) => Block::Paragraph { spans: self.spans(text) },
            markdown::Block::Heading { level, text } => {
                Block::Heading { level: *level, spans: self.spans(text) }
            }
            markdown::Block::List { start, items } => Block::List {
                ordered: start.is_some(),
                start: start.unwrap_or(1),
                items: items.iter().map(|item| self.all(item)).collect(),
            },
            markdown::Block::Quote(inside) => Block::Quote { blocks: self.all(inside) },
            markdown::Block::Code(text) => Block::Code { text: text.clone() },
            markdown::Block::Table { head, rows } => {
                let row = |cells: &Vec<Vec<Inline>>| cells.iter().map(|cell| self.spans(cell)).collect();
                Block::Table { head: row(head), rows: rows.iter().map(row).collect() }
            }
            markdown::Block::Rule => Block::Rule,
        }
    }

    fn spans(&self, inlines: &[Inline]) -> Vec<Span> {
        inlines.iter().map(|inline| self.span(inline)).collect()
    }

    fn span(&self, inline: &Inline) -> Span {
        match inline {
            Inline::Text(text) => Span::Text { text: text.clone() },
            Inline::Strong(inside) => Span::Strong { spans: self.spans(inside) },
            Inline::Emphasis(inside) => Span::Emphasis { spans: self.spans(inside) },
            Inline::Strike(inside) => Span::Strike { spans: self.spans(inside) },
            Inline::Code(text) => Span::Code { text: text.clone() },
            Inline::Link { url, text } => Span::Link { url: url.clone(), spans: self.spans(text) },
            Inline::Ref { to, label } => self.named(to, label),
            Inline::Break => Span::Break,
        }
    }

    /// `[[to]]`: the element or view of that name, to tap, saying its
    /// label or else its title. One that names nothing is shown as it
    /// is written.
    fn named(&self, to: &str, label: &str) -> Span {
        let said = |title: &str| if label.is_empty() { title.to_string() } else { label.to_string() };
        match self.model.linked(to) {
            Some(Linked::View(view)) => {
                let item = Item::new(format!("view.{}", view.id), said(&view.title));
                Span::Tap { item: item.hint(self.model.words(&view.description)) }
            }
            Some(Linked::Element(element)) if self.tree == TreeKind::Logical => {
                let item = Item::new(format!("node.{}", element.fqn), said(&element.title));
                Span::Tap { item: item.hint(format!("{} · {}", element.kind, element.fqn)) }
            }
            Some(Linked::Element(element)) => Span::Text { text: said(&element.title) },
            None if label.is_empty() => Span::Text { text: format!("[[{to}]]") },
            None => Span::Text { text: format!("[[{to}|{label}]]") },
        }
    }
}

#[cfg(test)]
#[path = "../tests/text.rs"]
mod tests;
