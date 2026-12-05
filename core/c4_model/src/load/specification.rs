//! The `specification`: its colors, and what each kind of element,
//! deployment node and relationship is given.

use std::collections::BTreeMap;

use crate::ast::{self, SpecItem};
use crate::model::{Kind, Reference, Severity};
use crate::style::{ElementStyle, RelationStyle};

use super::look::parse_color;
use super::{Builder, TreeKind, tidy};

#[derive(PartialEq)]
pub(super) struct KindSpec {
    pub(super) style: ElementStyle,
    pub(super) technology: Option<String>,
    pub(super) notation: Option<String>,
    pub(super) tags: Vec<String>,
}

#[derive(PartialEq)]
pub(super) struct RelKindSpec {
    pub(super) style: RelationStyle,
    pub(super) title: Option<String>,
    pub(super) description: Option<String>,
    pub(super) technology: Option<String>,
    pub(super) notation: Option<String>,
    pub(super) tags: Vec<String>,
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
                                self.report(
                                    *span,
                                    Severity::Warning,
                                    format!(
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
                    SpecItem::Tag | SpecItem::Color { .. } => {}
                }
            }
        }
        self.model.relation_kinds = self.rel_kinds.keys().cloned().collect();
    }

    /// A kind of what `tree` holds.
    fn element_kind(&mut self, def: &ast::KindDef, tree: TreeKind) {
        let mut resolved = ElementStyle::default();
        self.element_patch(&def.style).apply(&mut resolved);
        // The same kind, specified the same way, in more than
        // one file is fine: repositories gathered into one
        // model each carry the specification they were
        // checked against. Two that disagree is a problem.
        let spec = KindSpec {
            style: resolved,
            technology: def.technology.clone(),
            notation: def.notation.clone(),
            tags: def.tags.clone(),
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
                    notation: tidy(def.notation.as_deref().unwrap_or_default()),
                    technology: def.technology.clone().unwrap_or_default(),
                    tags: def.tags.clone(),
                    origin: self.origin(def.span, def.span.line),
                };
                match tree {
                    TreeKind::Logical => {
                        self.model.kinds.insert(def.name.clone(), kind);
                        self.kinds.insert(def.name.clone(), spec);
                    }
                    TreeKind::Deployment => {
                        self.model.node_kinds.insert(def.name.clone(), kind);
                        self.node_kinds.insert(def.name.clone(), spec);
                    }
                }
            }
        }
        self.references.push(Reference {
            file: self.file_name(def.span),
            line: def.span.line,
            col: def.span.col,
            len: def.name.chars().count() as u32,
            to: tree.kind_target(&def.name),
        });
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
            title: def.title.clone(),
            description: def.description.clone(),
            technology: def.technology.clone(),
            notation: def.notation.clone(),
            tags: def.tags.clone(),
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

    /// What the specification says of each kind of what a tree holds.
    pub(super) fn specs(&self, tree: TreeKind) -> &BTreeMap<String, KindSpec> {
        match tree {
            TreeKind::Logical => &self.kinds,
            TreeKind::Deployment => &self.node_kinds,
        }
    }
}
