//! What is said at length: a description, a summary, a view's notes.
//! Each knows whether it is Markdown, which `c4_markdown` reads, and the
//! model says what a name in one names.

use c4_markdown::Block;

use crate::load::tidy;
use crate::model::{Element, Model, View};

/// Words someone wrote at length, a description or a note, and whether
/// they are Markdown: a string in three quotes is (`'''**so**'''`), as
/// is a `descriptionFile` that is not `.txt`; a string in one says what
/// it says. As a `str` it is the words as written.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Text {
    said: String,
    markdown: bool,
}

impl Text {
    /// Words that say what they say.
    pub fn plain(said: impl Into<String>) -> Text {
        Text { said: said.into(), markdown: false }
    }

    /// Words in Markdown.
    pub fn markdown(said: impl Into<String>) -> Text {
        Text { said: said.into(), markdown: true }
    }

    pub fn is_empty(&self) -> bool {
        self.said.is_empty()
    }

    pub fn is_markdown(&self) -> bool {
        self.markdown
    }

    /// The words as written.
    pub fn as_str(&self) -> &str {
        &self.said
    }

    /// The same kind of text, saying what `words` makes of it.
    fn map(&self, words: impl Fn(&str) -> String) -> Text {
        Text { said: words(&self.said), markdown: self.markdown }
    }

    /// What it says, a block at a time.
    pub fn blocks(&self) -> Vec<Block> {
        if self.markdown { c4_markdown::parse(&self.said) } else { c4_markdown::verbatim(&self.said) }
    }

    /// What it says in words alone, as a box has room for. `named` says
    /// what a `[[name]]` with no label reads as, if it names anything.
    pub fn words(&self, named: &dyn Fn(&str) -> Option<String>) -> String {
        if self.markdown { c4_markdown::plain(&self.blocks(), named) } else { self.said.clone() }
    }
}

impl std::ops::Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        &self.said
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.said)
    }
}

impl PartialEq<str> for Text {
    fn eq(&self, other: &str) -> bool {
        self.said == other
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        self.said == *other
    }
}

/// Markdown as it was meant: without the indentation all its lines
/// share, which is the source's, and the empty lines around it. How much
/// further in a line is, is Markdown's to read.
fn outdent(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    let last = lines.iter().rposition(|l| !l.is_empty()).map_or(first, |i| i + 1);
    let lines = &lines[first..last];
    let indent = |l: &&str| l.len() - l.trim_start().len();
    let shared = lines.iter().filter(|l| !l.is_empty()).map(indent).min().unwrap_or(0);
    lines.iter().map(|l| l.get(shared..).unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

/// What is said at length, tidied as what it is; nothing, if nothing is.
pub(crate) fn tidy_text(text: Option<&Text>) -> Text {
    match text {
        Some(text) if text.is_markdown() => text.map(outdent),
        Some(text) => text.map(tidy),
        None => Text::default(),
    }
}

/// What a `[[name]]` in a text names.
#[derive(Debug, Clone, Copy)]
pub enum Linked<'a> {
    Element(&'a Element),
    View(&'a View),
}

impl Model {
    /// What a `[[name]]` in a text names: an element by its full name,
    /// or with `view:` before it a view by its id.
    pub fn linked(&self, name: &str) -> Option<Linked<'_>> {
        match name.split_once(':') {
            Some(("view", id)) => self.view_def(id).map(Linked::View),
            Some(_) => None,
            None => self.logical.element(name).map(Linked::Element),
        }
    }

    /// What a text says in words alone, as a box or a tooltip has room
    /// for: Markdown without its marks, and what a `[[name]]` names by
    /// its title.
    pub fn words(&self, text: &Text) -> String {
        text.words(&|name| {
            self.linked(name).map(|linked| match linked {
                Linked::Element(element) => element.title.clone(),
                Linked::View(view) => view.title.clone(),
            })
        })
    }
}

#[cfg(test)]
#[path = "../tests/text.rs"]
mod tests;
