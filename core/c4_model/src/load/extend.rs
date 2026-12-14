//! What an `extend` may say in words: a description, summary or
//! technology the element or relationship does not say itself, and never
//! its title. As LikeC4 has it, so that the same sources mean the same
//! thing.

use crate::ast::{ElementDef, RelationDef, Words};
use crate::lexer::Span;
use crate::model::TreeKind;
use crate::text::{Text, tidy_text};

use super::{Builder, tidy};

/// Whose words: an element or node of a tree, or a relationship of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Owner {
    Element(TreeKind),
    Relation(TreeKind),
}

/// The words an `extend` may give, the only ones it is asked about.
const MAY: [&str; 3] = ["description", "summary", "technology"];

/// One word an `extend` says, where, and what: `None` for one it may not
/// say.
struct Said<'a> {
    key: &'a str,
    span: Span,
    value: Option<Text>,
}

/// What an `extend` says in words, one by one: what it may set is given
/// its value, the rest none.
fn said<'a>(said: &'a [(String, Span)], words: &Words, may: &[&str]) -> Vec<Said<'a>> {
    said.iter()
        .map(|(key, span)| {
            let value = match key.as_str() {
                _ if !may.contains(&key.as_str()) => None,
                "description" => words.description.clone(),
                "summary" => words.summary.clone(),
                "technology" => words.technology.clone().map(Text::plain),
                _ => None,
            };
            Said { key, span: *span, value }
        })
        .collect()
}

impl Builder<'_> {
    /// Notes which of the words an extend may give the thing at `index`
    /// says itself. What its kind says is not its own: an extend may say
    /// otherwise.
    pub(super) fn said_by(&mut self, owner: Owner, index: usize, own: &Words) {
        let says = [own.description.is_some(), own.summary.is_some(), own.technology.is_some()];
        for (key, says) in MAY.into_iter().zip(says) {
            if says {
                self.said.insert((owner, index, key));
            }
        }
    }

    /// An `extend` of the element at `index` of `tree`: a description,
    /// summary or technology it does not say, nor another extend of it.
    pub(super) fn extend_element_words(&mut self, tree: TreeKind, index: usize, more: &ElementDef) {
        let owner = Owner::Element(tree);
        for one in said(&more.said, &more.words, &MAY) {
            let Some(value) = one.value else {
                self.error(one.span, format!("An extend cannot set the {}.", one.key));
                continue;
            };
            let key = MAY.into_iter().find(|k| *k == one.key).expect("one of those it may say");
            if !self.said.insert((owner, index, key)) {
                self.already(one.span, tree.noun(), key);
                continue;
            }
            let element = &mut self.model.tree_mut(tree).elements[index];
            match key {
                "description" => element.description = tidy_text(Some(&value)),
                "summary" => element.summary = tidy_text(Some(&value)),
                _ => element.technology = tidy(&value),
            }
        }
        // A description kept in a file, as one written out.
        if let Some((path, span)) = &more.description_file {
            if !self.said.insert((owner, index, "description")) {
                self.already(*span, tree.noun(), "description");
            } else if let Some(text) = self.description_file(path, *span) {
                self.model.tree_mut(tree).elements[index].description = tidy_text(Some(&text));
            }
        }
    }

    /// An `extend` of the relationships at `found`: a description or
    /// technology none of them says. If one does, none is changed.
    pub(super) fn extend_relation_words(&mut self, tree: TreeKind, found: &[usize], def: &RelationDef) {
        let owner = Owner::Relation(tree);
        // After the title, `extend a -> b 'title' 'description'` says what
        // LikeC4 does not read: only the title says which it is.
        let written = |key: &str| def.said.iter().any(|(k, _)| k == key);
        let inline = [
            ("description", def.words.description.is_some()),
            ("technology", def.words.technology.is_some()),
        ];
        for (key, _) in inline.into_iter().filter(|(key, there)| *there && !written(key)) {
            self.error(
                def.span,
                format!("An extend names a relationship by its title alone: give its {key} in '{{ }}', as in extend a -> b 'title' {{ {key} '...' }}."),
            );
        }
        for one in said(&def.said, &def.words, &["description", "technology"]) {
            let Some(value) = one.value else {
                let why = if one.key == "title" {
                    ": the title after its target says which relationship is meant. Nothing in this extend is applied"
                } else {
                    ""
                };
                self.error(one.span, format!("An extend cannot set the {}{why}.", one.key));
                continue;
            };
            let key = MAY.into_iter().find(|k| *k == one.key).expect("one of those it may say");
            if found.iter().any(|&r| self.said.contains(&(owner, r, key))) {
                self.already(one.span, "relationship", key);
                continue;
            }
            for &r in found {
                self.said.insert((owner, r, key));
                let rel = &mut self.model.tree_mut(tree).relations[r];
                match key {
                    "description" => rel.description = tidy_text(Some(&value)),
                    _ => rel.technology = tidy(&value),
                }
            }
        }
    }

    fn already(&mut self, span: Span, what: &str, key: &str) {
        self.error(
            span,
            format!(
                "The {what} already has a {key}: an extend can set it only when it is missing. Change it where it is written."
            ),
        );
    }
}
