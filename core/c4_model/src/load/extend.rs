//! What an `extend` may say in words: a description, summary or
//! technology the element or relationship does not say itself, and never
//! its title. As LikeC4 has it, so that the same sources mean the same
//! thing.

use crate::ast::{ElementDef, ModelItem, RelationDef, Words};
use crate::lexer::Span;
use crate::model::TreeKind;
use crate::style::words;
use crate::text::{Text, tidy_text};

use super::{Builder, Scope, add_tags, extend_metadata, links, tidy};

/// Whose words: an element or node of a tree, or a relationship of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Owner {
    Element(TreeKind),
    Relation(TreeKind),
}

words! {
    /// The words an `extend` may give, where what it extends says none.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    Given {
        Description = "description",
        Summary = "summary",
        Technology = "technology",
    }
}

impl Given {
    const ALL: [Given; 3] = [Given::Description, Given::Summary, Given::Technology];

    /// What `words` say of this one.
    fn of(self, words: &Words) -> Option<Text> {
        match self {
            Given::Description => words.description.clone(),
            Given::Summary => words.summary.clone(),
            Given::Technology => words.technology.clone().map(Text::plain),
        }
    }
}

/// One word an `extend` says, where, and what: `Err` with the word as
/// written for one it may not say.
struct Said<'a> {
    span: Span,
    given: Result<(Given, Text), &'a str>,
}

/// What an `extend` says in words, one by one: those of `may` with their
/// values, the rest as written.
fn said<'a>(said: &'a [(String, Span)], words: &Words, may: &[Given]) -> Vec<Said<'a>> {
    said.iter()
        .map(|(key, span)| {
            let given = Given::parse(key)
                .filter(|g| may.contains(g))
                .and_then(|g| g.of(words).map(|value| (g, value)))
                .ok_or(key.as_str());
            Said { span: *span, given }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Extension {
    Model,
    Proposal,
}

impl Builder<'_> {
    /// Each `extend` in `items`, and in what is inside them, once every
    /// element is in: more tags, links and metadata, the words it may give,
    /// and the elements it adds inside.
    pub(super) fn extend_elements(&mut self, items: &[ModelItem], scope: Scope, mode: Extension) {
        for item in items {
            match item {
                // Only inside what was put in: a duplicate was reported and
                // dropped, and its body with it, and an instance has nothing
                // inside it.
                ModelItem::Element(def) if def.instance_of.is_none() => {
                    if let Some(i) = self.put_in(def, scope) {
                        self.extend_elements(&def.items, scope.within(i), mode);
                    }
                }
                ModelItem::Extend { target, more } => match self.resolve(target, scope) {
                    Some(i) => self.extend_element(scope, i, more, mode),
                    None => {
                        let what = scope.tree.noun();
                        self.error(target.span, format!("There is no {what} '{}' to extend.", target.text()))
                    }
                },
                ModelItem::ExtendRelation(rel) if mode == Extension::Proposal => {
                    self.error(
                        rel.span,
                        "A diff cannot extend a relationship. Remove it and add its replacement.".into(),
                    );
                }
                ModelItem::Element(_) | ModelItem::Relation(_) | ModelItem::ExtendRelation(_) => {}
            }
        }
    }

    /// One `extend` of the element at `index`.
    fn extend_element(&mut self, scope: Scope, index: usize, more: &ElementDef, mode: Extension) {
        if scope.tree == TreeKind::Logical {
            self.bindings.elements.push((more.span, index));
            self.bindings.metadata(index, more);
        }
        let el = &mut self.model.tree_mut(scope.tree).elements[index];
        add_tags(&mut el.tags, &more.tags);
        el.links.extend(links(&more.links));
        match mode {
            Extension::Proposal => {
                // A diff can replace a key, including one the element set itself.
                el.metadata = super::merged(&el.metadata, &more.metadata);
                for span in more
                    .said
                    .iter()
                    .map(|(_, span)| span)
                    .chain(more.description_file.iter().map(|(_, span)| span))
                {
                    self.error(*span, "Inside a diff, extend can only add tags, links and metadata.".into());
                }
            }
            Extension::Model => {
                // An instance's kind is its element's, of the elements.
                let kinds = if el.instance_of.is_some() { TreeKind::Logical } else { scope.tree };
                let kind = el.kind.clone();
                let kind_metadata = self.specs(kinds).get(&kind).map(|k| k.metadata.clone());
                let el = &mut self.model.tree_mut(scope.tree).elements[index];
                extend_metadata(
                    &mut el.metadata,
                    kind_metadata.as_deref().unwrap_or_default(),
                    &more.metadata,
                );
                self.extend_element_words(scope.tree, index, more);
            }
        }
        self.elements(&more.items, scope.within(index));
        self.extend_elements(&more.items, scope.within(index), mode);
    }

    /// Notes which of the words an extend may give the thing at `index`
    /// says itself. What its kind says is not its own: an extend may say
    /// otherwise.
    pub(super) fn said_by(&mut self, owner: Owner, index: usize, own: &Words) {
        for given in Given::ALL.into_iter().filter(|g| g.of(own).is_some()) {
            self.said.insert((owner, index, given));
        }
    }

    /// An `extend` of the element at `index` of `tree`: a description,
    /// summary or technology it does not say, nor another extend of it.
    fn extend_element_words(&mut self, tree: TreeKind, index: usize, more: &ElementDef) {
        let owner = Owner::Element(tree);
        let what = match self.model.tree(tree).elements[index].instance_of {
            Some(_) => "deployed instance",
            None => tree.noun(),
        };
        for one in said(&more.said, &more.words, &Given::ALL) {
            let (given, value) = match one.given {
                Ok(given) => given,
                Err(key) => {
                    self.error(
                        one.span,
                        format!("An extend cannot set the {key}: write it where the {what} is."),
                    );
                    continue;
                }
            };
            if !self.said.insert((owner, index, given)) {
                self.already(one.span, what, given);
                continue;
            }
            match given {
                Given::Description => self.describe(tree, index, &value),
                Given::Summary => self.model.tree_mut(tree).elements[index].summary = tidy_text(Some(&value)),
                Given::Technology => self.model.tree_mut(tree).elements[index].technology = tidy(&value),
            }
        }
        // A description kept in a file, as one written out, if it is read.
        if let Some((path, span)) = &more.description_file {
            if self.said.contains(&(owner, index, Given::Description)) {
                self.already(*span, what, Given::Description);
            } else if let Some(text) = self.description_file(path, *span) {
                self.said.insert((owner, index, Given::Description));
                self.describe(tree, index, &text);
            }
        }
    }

    /// Gives what is at `index` the description an extend says. An
    /// instance's own description is said instead of its element's
    /// summary too, unless it says a summary itself, as where it is written.
    fn describe(&mut self, tree: TreeKind, index: usize, text: &Text) {
        let own_summary = self.said.contains(&(Owner::Element(tree), index, Given::Summary));
        let element = &mut self.model.tree_mut(tree).elements[index];
        element.description = tidy_text(Some(text));
        if element.instance_of.is_some() && !own_summary {
            element.summary = Text::default();
        }
    }

    /// An `extend` of the relationships at `found`: a description or
    /// technology none of them says. If one does, none is changed.
    pub(super) fn extend_relation_words(&mut self, tree: TreeKind, found: &[usize], def: &RelationDef) {
        const MAY: [Given; 2] = [Given::Description, Given::Technology];
        let owner = Owner::Relation(tree);
        // After the title, `extend a -> b 'title' 'description'` says what
        // LikeC4 does not read: only the title says which it is.
        let written = |given: Given| def.said.iter().any(|(k, _)| k == given.name());
        for given in MAY.into_iter().filter(|&g| g.of(&def.words).is_some() && !written(g)) {
            let key = given.name();
            self.error(
                def.span,
                format!("An extend names a relationship by its title alone: give its {key} in '{{ }}', as in extend a -> b 'title' {{ {key} '...' }}."),
            );
        }
        for one in said(&def.said, &def.words, &MAY) {
            let (given, value) = match one.given {
                Ok(given) => given,
                Err(key) => {
                    let why = if key == "title" {
                        "the title after its target says which relationship is meant. Nothing in this extend is applied"
                    } else {
                        "write it where the relationship is"
                    };
                    self.error(one.span, format!("An extend cannot set the {key}: {why}."));
                    continue;
                }
            };
            if found.iter().any(|&r| self.said.contains(&(owner, r, given))) {
                self.already(one.span, "relationship", given);
                continue;
            }
            self.describe_relations(tree, found, given, &value);
        }
        // A description kept in a file, as one written out, if it is read.
        if let Some((path, span)) = &def.description_file {
            if found.iter().any(|&r| self.said.contains(&(owner, r, Given::Description))) {
                self.already(*span, "relationship", Given::Description);
            } else if let Some(text) = self.description_file(path, *span) {
                self.describe_relations(tree, found, Given::Description, &text);
            }
        }
    }

    /// Gives each relationship at `found` what an extend says.
    fn describe_relations(&mut self, tree: TreeKind, found: &[usize], given: Given, value: &Text) {
        for &r in found {
            self.said.insert((Owner::Relation(tree), r, given));
            let rel = &mut self.model.tree_mut(tree).relations[r];
            match given {
                Given::Technology => rel.technology = tidy(value),
                Given::Description | Given::Summary => rel.description = tidy_text(Some(value)),
            }
        }
    }

    fn already(&mut self, span: Span, what: &str, given: Given) {
        let key = given.name();
        self.error(
            span,
            format!(
                "The {what} already has a {key}: an extend can set it only when it is missing. Change it where it is written."
            ),
        );
    }
}
