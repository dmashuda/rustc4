//! The `specification`: its colors, and what each kind of element,
//! deployment node and relationship is given.

use std::collections::BTreeMap;

use crate::ast::{self, SpecItem, Words};
use crate::model::Kind;
use crate::style::{ElementStyle, RelationStyle};

use super::look::parse_color;
use super::{Builder, TreeKind, links, tidy};
use crate::lexer::Span;

/// What a kind of element or node gives every one of its kind: each is
/// theirs unless they say otherwise. Tags, links and metadata are added to
/// theirs, a key of metadata they give replacing the kind's.
#[derive(PartialEq)]
pub(super) struct KindSpec {
    pub(super) style: ElementStyle,
    pub(super) words: Words,
    pub(super) tags: Vec<String>,
    pub(super) links: Vec<(String, String)>,
    pub(super) metadata: Vec<(String, String)>,
}

#[derive(PartialEq)]
pub(super) struct RelKindSpec {
    pub(super) style: RelationStyle,
    pub(super) words: Words,
    pub(super) tags: Vec<String>,
    pub(super) links: Vec<(String, String)>,
    pub(super) metadata: Vec<(String, String)>,
}

impl Builder<'_> {
    /// Colors first: kinds refer to them.
    pub(super) fn colors(&mut self, files: &[ast::File]) {
        for file in files {
            for spec in &file.specs {
                if let SpecItem::Color { name, value, span } = spec {
                    match parse_color(value) {
                        Some((hex, solid)) => {
                            if !solid {
                                self.warn(*span, format!(
                                        "A see-through color ('{value}') is not supported yet; it is drawn solid."
                                    ),
                                );
                            }
                            self.model.colors.insert(name.clone(), hex);
                        }
                        None => self.error(
                            *span,
                            format!("'{value}' is not a color: write it as #rrggbb, or rgb(r, g, b)."),
                        ),
                    }
                }
            }
        }
    }

    pub(super) fn kinds(&mut self, files: &[ast::File]) {
        for file in files {
            for spec in &file.specs {
                match spec {
                    SpecItem::Element(def) => self.element_kind(def, TreeKind::Logical),
                    SpecItem::Node(def) => self.element_kind(def, TreeKind::Deployment),
                    SpecItem::Relationship(def) => self.relation_kind(def),
                    SpecItem::Tag { name, color: Some((value, span)) } => self.tag_color(name, value, *span),
                    SpecItem::Tag { .. } | SpecItem::Color { .. } => {}
                }
            }
        }
        self.model.relation_kinds = self.rel_kinds.keys().cloned().collect();
    }

    /// The color a tag is shown in: one named, or one written out.
    fn tag_color(&mut self, name: &str, value: &str, span: Span) {
        // As `color_value` leaves one written out: `#f00`, `rgb(255,0,0)`.
        let color = if value.starts_with('#') || value.starts_with("rgb(") || value.starts_with("rgba(") {
            match parse_color(value) {
                Some((hex, solid)) => {
                    if !solid {
                        self.warn(
                            span,
                            format!(
                                "A see-through color ('{value}') is not supported yet; it is drawn solid."
                            ),
                        );
                    }
                    Some(hex)
                }
                None => {
                    self.error(
                        span,
                        format!("'{value}' is not a color: write it as #rrggbb, or rgb(r, g, b)."),
                    );
                    None
                }
            }
        } else {
            self.color(value, span)
        };
        let Some(color) = color else { return };
        match self.model.tag_colors.get(name) {
            Some(known) if *known != color => {
                self.error(span, format!("The tag '{name}' is given two colors, '{known}' and '{color}': give it one, the same in every specification that declares it."));
            }
            _ => {
                self.model.tag_colors.insert(name.to_string(), color);
            }
        }
    }

    /// A kind of what `tree` holds.
    fn element_kind(&mut self, def: &ast::KindDef, tree: TreeKind) {
        let mut resolved = ElementStyle::default();
        self.element_patch(&def.style).apply(&mut resolved);
        // The same kind, specified the same way, in more than
        // one file is fine: repositories gathered into one
        // model each carry the specification they were
        // checked against. Two that disagree is a problem.
        // Only what it gives its elements is compared, and kept: its
        // title, description and summary say what the kind is, and are
        // not given to them (a file its description is kept in is not
        // read).
        let spec = KindSpec {
            style: resolved,
            words: Words {
                technology: def.words.technology.clone(),
                notation: def.words.notation.clone(),
                ..Words::default()
            },
            tags: def.tags.clone(),
            links: links(&def.links).collect(),
            metadata: def.metadata.clone(),
        };
        let what = tree.noun();
        match self.specs(tree).get(&def.name) {
            Some(known) if *known == spec => {}
            Some(_) => self.error(
                def.span,
                format!("The {what} kind '{}' is specified twice, and differently.", def.name),
            ),
            None => {
                let kind = Kind {
                    notation: tidy(def.words.notation.as_deref().unwrap_or_default()),
                    technology: def.words.technology.clone().unwrap_or_default(),
                    tags: def.tags.clone(),
                    origin: self.origin(def.span, def.span.line),
                };
                self.model.kinds_of_mut(tree).insert(def.name.clone(), kind);
                self.specs_mut(tree).insert(def.name.clone(), spec);
            }
        }
        self.note(def.span, &def.name, tree.kind_target(&def.name));
    }

    fn relation_kind(&mut self, def: &ast::KindDef) {
        let mut resolved = RelationStyle::default();
        self.relation_patch(&def.style).apply(&mut resolved);
        if let Some((.., span)) = def.style.0.iter().find(|(key, ..)| key == "navigateTo") {
            self.error(
                *span,
                "A relationship kind cannot go to a view: write 'navigateTo' on the relationships themselves.".into(),
            );
        }
        let spec = RelKindSpec {
            style: resolved,
            words: self.kind_words(def),
            tags: def.tags.clone(),
            links: links(&def.links).collect(),
            metadata: def.metadata.clone(),
        };
        match self.rel_kinds.get(&def.name) {
            Some(known) if *known == spec => {}
            Some(_) => self.error(
                def.span,
                format!("The relationship kind '{}' is specified twice, and differently.", def.name),
            ),
            None => {
                self.rel_kinds.insert(def.name.clone(), spec);
            }
        }
    }

    /// What a relationship kind says in words, its description read from
    /// its file if it is kept in one.
    fn kind_words(&mut self, def: &ast::KindDef) -> Words {
        let mut words = def.words.clone();
        if words.description.is_none()
            && let Some((path, span)) = &def.description_file
        {
            words.description = self.description_file(path, *span);
        }
        words
    }

    /// What the specification says of each kind of what a tree holds.
    pub(super) fn specs(&self, tree: TreeKind) -> &BTreeMap<String, KindSpec> {
        match tree {
            TreeKind::Logical => &self.kinds,
            TreeKind::Deployment => &self.node_kinds,
        }
    }

    fn specs_mut(&mut self, tree: TreeKind) -> &mut BTreeMap<String, KindSpec> {
        match tree {
            TreeKind::Logical => &mut self.kinds,
            TreeKind::Deployment => &mut self.node_kinds,
        }
    }
}
