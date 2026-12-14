//! What an `extend` may say in words: a description, summary or
//! technology the element or relationship does not have, and never its
//! title. As LikeC4 has it, so that the same sources mean the same thing.

use crate::ast::{ElementDef, RelationDef};
use crate::lexer::Span;
use crate::model::TreeKind;
use crate::text::{Text, tidy_text};

use super::{Builder, tidy};

/// The words an `extend` may give, as read from it, and whether what it
/// extends already has each.
struct Said<'a> {
    key: &'a str,
    span: Span,
    /// What it says, `None` for a word it may not say.
    value: Option<Text>,
}

/// What `more` says in words, one by one: what it may set is given its
/// value, the rest none.
fn said<'a>(said: &'a [(String, Span)], words: &crate::ast::Words, may: &[&str]) -> Vec<Said<'a>> {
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
    /// An `extend` of the element at `index` of `tree`: a description,
    /// summary or technology it has none of, its own or another extend's.
    pub(super) fn extend_element_words(&mut self, tree: TreeKind, index: usize, more: &ElementDef) {
        for one in said(&more.said, &more.words, &["description", "summary", "technology"]) {
            let Some(value) = one.value else {
                self.error(one.span, format!("An extend cannot set the {}.", one.key));
                continue;
            };
            let element = &self.model.tree(tree).elements[index];
            // What its kind gives it is not its own: an extend may say otherwise.
            let kind = self.specs(tree).get(&element.kind).map(|spec| &spec.words);
            let (has, of_kind) = match one.key {
                "description" => (
                    element.description.as_str().to_string(),
                    kind.and_then(|w| w.description.as_ref()).map(|t| tidy_text(Some(t)).to_string()),
                ),
                "summary" => (
                    element.summary.as_str().to_string(),
                    kind.and_then(|w| w.summary.as_ref()).map(|t| tidy_text(Some(t)).to_string()),
                ),
                _ => (element.technology.clone(), kind.and_then(|w| w.technology.as_deref()).map(tidy)),
            };
            if !has.is_empty() && Some(&has) != of_kind.as_ref() {
                self.already(one.span, tree.noun(), one.key);
                continue;
            }
            let element = &mut self.model.tree_mut(tree).elements[index];
            match one.key {
                "description" => element.description = tidy_text(Some(&value)),
                "summary" => element.summary = tidy_text(Some(&value)),
                _ => element.technology = tidy(&value),
            }
        }
    }

    /// An `extend` of the relationships at `found`: a description or
    /// technology they have none of.
    pub(super) fn extend_relation_words(&mut self, tree: TreeKind, found: &[usize], def: &RelationDef) {
        for one in said(&def.said, &def.words, &["description", "technology"]) {
            let Some(value) = one.value else {
                let why =
                    if one.key == "title" { ": it is what says which relationship is meant" } else { "" };
                self.error(one.span, format!("An extend cannot set the {}{why}.", one.key));
                continue;
            };
            for &r in found {
                let rel = &self.model.tree(tree).relations[r];
                let kind = rel.kind.as_ref().and_then(|k| self.rel_kinds.get(k)).map(|spec| &spec.words);
                let (has, of_kind) = match one.key {
                    "description" => (
                        rel.description.as_str().to_string(),
                        kind.and_then(|w| w.description.as_ref()).map(|t| tidy_text(Some(t)).to_string()),
                    ),
                    _ => (rel.technology.clone(), kind.and_then(|w| w.technology.as_deref()).map(tidy)),
                };
                if !has.is_empty() && Some(&has) != of_kind.as_ref() {
                    self.already(one.span, "relationship", one.key);
                    break;
                }
                let rel = &mut self.model.tree_mut(tree).relations[r];
                match one.key {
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
