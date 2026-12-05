//! The two trees: the elements of `model { }` and the nodes and instances
//! of `deployment { }`, with their relationships, built by the same code.

use crate::ast::{self, ElementDef, ModelItem, Ref};
use crate::model::{Element, Reference, Relation};
use crate::style::{Arrow, ElementStyle, RelationStyle};

use super::{Builder, Scope, TreeKind, article, tidy};

impl Builder<'_> {
    /// Both trees, each from every file.
    pub(super) fn trees(&mut self, files: &[ast::File]) {
        // Elements before relationships, so a relationship can name an element
        // written later, or in another file.
        for file in files {
            self.elements(&file.model, Scope::ELEMENTS);
        }
        for file in files {
            self.relations(&file.model, Scope::ELEMENTS);
        }
        for file in files {
            self.extend_relations(&file.model, Scope::ELEMENTS);
        }
        // The deployment model the same way, once the elements it deploys and
        // their relationships are all there.
        for file in files {
            self.elements(&file.deployment, Scope::DEPLOYMENT);
        }
        for file in files {
            self.relations(&file.deployment, Scope::DEPLOYMENT);
        }
        for file in files {
            self.extend_relations(&file.deployment, Scope::DEPLOYMENT);
        }
        self.derive();
    }

    /// What a file imports has to be in the model already.
    pub(super) fn imports(&mut self, files: &[ast::File]) {
        for file in files {
            for name in &file.imports {
                if self.resolve(name, Scope::ELEMENTS).is_none() {
                    self.error(
                        name.span,
                        format!(
                            "There is no element '{}' to import: read the files that define it along with these.",
                            name.text()
                        ),
                    );
                }
            }
        }
    }

    fn elements(&mut self, items: &[ModelItem], scope: Scope) {
        for item in items {
            match item {
                ModelItem::Element(def) => self.element(def, scope),
                ModelItem::Extend { .. } | ModelItem::Relation(_) | ModelItem::ExtendRelation(_) => {}
            }
        }
        // `extend` after the elements beside it, so it can come first in
        // the file.
        for item in items {
            if let ModelItem::Extend { target, more } = item {
                match self.resolve(target, scope) {
                    Some(i) => {
                        // More of the same element: its tags once each,
                        // its metadata and links added to.
                        let el = &mut self.model.tree_mut(scope.tree).elements[i];
                        for tag in &more.tags {
                            if !el.tags.contains(tag) {
                                el.tags.push(tag.clone());
                            }
                        }
                        el.metadata.extend(more.metadata.iter().cloned());
                        el.links.extend(
                            more.links
                                .iter()
                                .map(|(url, title)| (url.clone(), title.clone().unwrap_or_default())),
                        );
                        self.elements(&more.items, scope.within(i));
                    }
                    None => {
                        let what = scope.tree.noun();
                        self.error(target.span, format!("There is no {what} '{}' to extend.", target.text()))
                    }
                }
            }
        }
    }

    fn element(&mut self, def: &ElementDef, scope: Scope) {
        let (tree, parent) = (scope.tree, scope.inside);
        let fqn = match parent {
            Some(p) => format!("{}.{}", self.model.tree(tree).elements[p].fqn, def.name),
            None => def.name.clone(),
        };
        if self.model.tree(tree).by_fqn.contains_key(&fqn) {
            let what = tree.noun();
            let hint = match &def.instance_of {
                Some(of) if of.spans.last() == Some(&def.span) => {
                    format!(
                        " Give this instance a name of its own: {}2 = instanceOf {}.",
                        def.name,
                        of.text()
                    )
                }
                _ => String::new(),
            };
            self.error(def.span, format!("There is already {} {what} '{fqn}'.{hint}", article(what)));
            return;
        }
        if let Some(of) = &def.instance_of {
            self.instance(def, of, parent, fqn);
            return;
        }
        let specs = self.specs(tree);
        let mut tags = specs.get(&def.kind).map(|spec| spec.tags.clone()).unwrap_or_default();
        tags.extend(def.tags.iter().filter(|t| !tags.contains(t)).cloned().collect::<Vec<_>>());
        let (mut style, kind_technology, kind_notation) = match specs.get(&def.kind) {
            Some(spec) => (spec.style.clone(), spec.technology.clone(), spec.notation.clone()),
            None => {
                let known: Vec<_> = specs.keys().cloned().collect();
                // What it is called, and how its kind is specified.
                let (what, word) = match tree {
                    TreeKind::Logical => (tree.noun(), "element"),
                    TreeKind::Deployment => (tree.noun(), "deploymentNode"),
                };
                let hint = if known.is_empty() {
                    format!("Add it: specification {{ {word} {} }}.", def.kind)
                } else {
                    format!("The kinds specified are: {}.", known.join(", "))
                };
                self.error(def.span, format!("Unknown {what} kind '{}'. {hint}", def.kind));
                (ElementStyle::default(), None, None)
            }
        };
        self.element_patch(&def.style).apply(&mut style);
        let mut description = tidy(def.description.as_deref().unwrap_or_default());
        if description.is_empty()
            && let Some((path, span)) = &def.description_file
            && let Some(text) = self.description_file(path, *span)
        {
            description = tidy(&text);
        }
        let index = self.add(
            tree,
            def,
            Element {
                fqn,
                name: def.name.clone(),
                kind: def.kind.clone(),
                title: def
                    .title
                    .as_deref()
                    .map(tidy)
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| def.name.clone()),
                description,
                summary: tidy(def.summary.as_deref().unwrap_or_default()),
                technology: tidy(
                    def.technology.as_deref().or(kind_technology.as_deref()).unwrap_or_default(),
                ),
                notation: tidy(def.notation.as_deref().or(kind_notation.as_deref()).unwrap_or_default()),
                tags,
                links: def
                    .links
                    .iter()
                    .map(|(url, title)| (url.clone(), title.clone().unwrap_or_default()))
                    .collect(),
                metadata: def.metadata.clone(),
                parent,
                children: Vec::new(),
                style,
                origin: self.origin(def.span, def.end),
                instance_of: None,
            },
        );
        // Its kind, as written, means what the specification defines.
        if self.specs(tree).contains_key(&def.kind) {
            self.references.push(Reference {
                file: self.file_name(def.span),
                line: def.kind_span.line,
                col: def.kind_span.col,
                len: def.kind.chars().count() as u32,
                to: tree.kind_target(&def.kind),
            });
        }
        self.elements(&def.items, scope.within(index));
    }

    /// Puts an element in a tree, under its parent, and notes that its
    /// name, as written, means it.
    fn add(&mut self, kind: TreeKind, def: &ElementDef, element: Element) -> usize {
        let parent = element.parent;
        let fqn = element.fqn.clone();
        let tree = self.model.tree_mut(kind);
        let index = tree.elements.len();
        tree.elements.push(element);
        tree.by_fqn.insert(fqn, index);
        if let Some(p) = parent {
            tree.elements[p].children.push(index);
        }
        self.references.push(Reference {
            file: self.file_name(def.span),
            line: def.span.line,
            col: def.span.col,
            len: def.name.chars().count() as u32,
            to: kind.target(index),
        });
        index
    }

    /// `instanceOf a.b`, in a deployment node: that element, deployed
    /// there. It is what the element is, except where it says otherwise.
    fn instance(&mut self, def: &ElementDef, of: &Ref, parent: Option<usize>, fqn: String) {
        // The element is one of the model's, wherever this is written.
        let Some(element) = self.find(of, Scope::ELEMENTS) else { return };
        if parent.is_none() {
            self.error(
                def.span,
                format!(
                    "An instance is deployed to a node: write 'instanceOf {}' inside a deployment node.",
                    of.text()
                ),
            );
            return;
        }
        let base = self.model.logical.elements[element].clone();
        let mut style = base.style.clone();
        self.element_patch(&def.style).apply(&mut style);
        let mut description = tidy(def.description.as_deref().unwrap_or_default());
        if description.is_empty()
            && let Some((path, span)) = &def.description_file
            && let Some(text) = self.description_file(path, *span)
        {
            description = tidy(&text);
        }
        let said = |own: &Option<String>, its: &str| match own.as_deref().map(tidy) {
            Some(text) if !text.is_empty() => text,
            _ => its.to_string(),
        };
        let mut tags = base.tags.clone();
        tags.extend(def.tags.iter().filter(|t| !base.tags.contains(t)).cloned());
        let mut links = base.links.clone();
        links.extend(def.links.iter().map(|(url, title)| (url.clone(), title.clone().unwrap_or_default())));
        // A name of its own is one more name; `instanceOf a.b` alone is
        // named where the element is, which already means the element.
        let named = of.spans.last() != Some(&def.span);
        let instance = Element {
            fqn,
            name: def.name.clone(),
            kind: base.kind.clone(),
            title: said(&def.title, &base.title),
            // What it says of itself is said instead of the element's
            // summary too.
            summary: if description.is_empty() {
                said(&def.summary, &base.summary)
            } else {
                tidy(def.summary.as_deref().unwrap_or_default())
            },
            description: if description.is_empty() { base.description.clone() } else { description },
            technology: said(&def.technology, &base.technology),
            notation: said(&def.notation, &base.notation),
            tags,
            links,
            // Metadata of its own is instead of the element's.
            metadata: if def.metadata.is_empty() { base.metadata.clone() } else { def.metadata.clone() },
            parent,
            children: Vec::new(),
            style,
            origin: self.origin(def.span, def.end),
            instance_of: Some(element),
        };
        if named {
            self.add(TreeKind::Deployment, def, instance);
        } else {
            let tree = &mut self.model.deployment;
            let index = tree.elements.len();
            tree.by_fqn.insert(instance.fqn.clone(), index);
            tree.elements.push(instance);
            if let Some(p) = parent {
                tree.elements[p].children.push(index);
            }
        }
        if let Some(inside) = def.items.iter().find_map(|item| match item {
            ModelItem::Element(inner) => Some(inner.span),
            ModelItem::Extend { target, .. } => Some(target.span),
            _ => None,
        }) {
            self.error(
                inside,
                "A deployed instance has nothing inside it: what is inside the element comes with it. Deploy a part on its own with its own 'instanceOf'.".into(),
            );
        }
    }

    /// The relationships the model has between elements, between their
    /// instances: one from each instance of the source (or of something
    /// around it) to each of the target. Where an element is deployed more
    /// than once, an instance is joined to the nearest of the other's (the
    /// one in the same node, rather than one in another zone).
    fn derive(&mut self) {
        let (logical, deployment) = (&self.model.logical, &self.model.deployment);
        let instances: Vec<(usize, usize)> = deployment
            .elements
            .iter()
            .enumerate()
            .filter_map(|(i, e)| e.instance_of.map(|of| (i, of)))
            .collect();
        // How deep the innermost node around both is.
        let together = |a: usize, b: usize| {
            let around = |mut i: usize| {
                let mut chain = Vec::new();
                while let Some(p) = deployment.elements[i].parent {
                    chain.push(p);
                    i = p;
                }
                chain.reverse();
                chain
            };
            around(a).iter().zip(&around(b)).take_while(|(x, y)| x == y).count()
        };
        let mut derived = Vec::new();
        for rel in &logical.relations {
            // An instance of something that holds both ends has the
            // relationship inside it.
            let ends = |end: usize, other: usize| -> Vec<usize> {
                instances
                    .iter()
                    .filter(|(_, of)| {
                        logical.is_ancestor_or_self(*of, end) && !logical.is_ancestor_or_self(*of, other)
                    })
                    .map(|(i, _)| *i)
                    .collect()
            };
            let (from, to) = (ends(rel.source, rel.target), ends(rel.target, rel.source));
            let mut pairs = Vec::new();
            for &a in &from {
                for &b in &to {
                    pairs.push((a, b, together(a, b)));
                }
            }
            for &(a, b, depth) in &pairs {
                let nearest = |same: &dyn Fn(&(usize, usize, usize)) -> bool| {
                    pairs.iter().filter(|p| same(p)).map(|p| p.2).max() == Some(depth)
                };
                if nearest(&|p| p.0 == a) && nearest(&|p| p.1 == b) {
                    derived.push(Relation { source: a, target: b, ..rel.clone() });
                }
            }
        }
        self.model.deployment.relations.extend(derived);
    }

    fn relations(&mut self, items: &[ModelItem], scope: Scope) {
        for item in items {
            match item {
                ModelItem::Element(def) => {
                    let fqn = match scope.inside {
                        Some(p) => format!("{}.{}", self.model.tree(scope.tree).elements[p].fqn, def.name),
                        None => def.name.clone(),
                    };
                    // A duplicate was reported and dropped, and its body with it.
                    if let Some(&i) = self.model.tree(scope.tree).by_fqn.get(&fqn) {
                        self.relations(&def.items, scope.within(i));
                    }
                }
                ModelItem::Extend { target, more } => {
                    if let Some(i) = self.model.tree(scope.tree).resolve(&target.parts, scope.inside) {
                        self.relations(&more.items, scope.within(i));
                    }
                }
                // After every relationship is in: see `extend_relations`.
                ModelItem::ExtendRelation(_) => {}
                ModelItem::Relation(def) => {
                    let source = match &def.source {
                        Some(reference) => self.find(reference, scope),
                        None => {
                            if scope.inside.is_none() {
                                self.error(
                                    def.span,
                                    "A relationship outside any element needs a source: a -> b.".into(),
                                );
                            }
                            scope.inside
                        }
                    };
                    let target = self.find(&def.target, scope);
                    let (Some(source), Some(target)) = (source, target) else { continue };
                    if source == target {
                        self.error(def.span, "A relationship needs two different elements.".into());
                        continue;
                    }
                    // What its kind says of every relationship of that
                    // kind: said again here, it is this one's instead;
                    // tags are both.
                    let of_kind = def.kind.as_ref().and_then(|kind| self.rel_kinds.get(kind));
                    let kind_title = of_kind.and_then(|spec| spec.title.clone());
                    let kind_description = of_kind.and_then(|spec| spec.description.clone());
                    let mut tags = of_kind.map(|spec| spec.tags.clone()).unwrap_or_default();
                    tags.extend(def.tags.iter().filter(|t| !tags.contains(t)).cloned().collect::<Vec<_>>());
                    let (mut style, kind_technology, kind_notation) = match &def.kind {
                        None => (RelationStyle::default(), None, None),
                        Some(kind) => match self.rel_kinds.get(kind) {
                            Some(spec) => {
                                (spec.style.clone(), spec.technology.clone(), spec.notation.clone())
                            }
                            None => {
                                self.error(
                                    def.span,
                                    format!(
                                        "Unknown relationship kind '{kind}'. Add it: specification {{ relationship {kind} }}."
                                    ),
                                );
                                (RelationStyle::default(), None, None)
                            }
                        },
                    };
                    self.relation_patch(&def.style).apply(&mut style);
                    let navigate_to = self.goes_to(&def.style);
                    // Both ways: the same mark at each end, unless it says.
                    if def.both && style.tail == Arrow::None {
                        style.tail = style.head;
                    }
                    let origin = self.origin(def.span, def.span.line);
                    self.model.tree_mut(scope.tree).relations.push(Relation {
                        source,
                        target,
                        kind: def.kind.clone(),
                        title: tidy(def.title.as_deref().or(kind_title.as_deref()).unwrap_or_default()),
                        description: tidy(
                            def.description.as_deref().or(kind_description.as_deref()).unwrap_or_default(),
                        ),
                        technology: tidy(
                            def.technology.as_deref().or(kind_technology.as_deref()).unwrap_or_default(),
                        ),
                        notation: tidy(
                            def.notation.as_deref().or(kind_notation.as_deref()).unwrap_or_default(),
                        ),
                        tags,
                        metadata: def.metadata.clone(),
                        links: def
                            .links
                            .iter()
                            .map(|(url, title)| (url.clone(), title.clone().unwrap_or_default()))
                            .collect(),
                        both: def.both,
                        style,
                        navigate_to,
                        origin,
                    });
                }
            }
        }
    }

    /// `extend a -> b 'title' { ... }`: more tags and metadata for the
    /// relationship between those two, of that kind, and with that title
    /// if one is given.
    fn extend_relations(&mut self, items: &[ModelItem], scope: Scope) {
        for item in items {
            match item {
                ModelItem::Element(def) => {
                    let fqn = match scope.inside {
                        Some(p) => format!("{}.{}", self.model.tree(scope.tree).elements[p].fqn, def.name),
                        None => def.name.clone(),
                    };
                    if let Some(&i) = self.model.tree(scope.tree).by_fqn.get(&fqn) {
                        self.extend_relations(&def.items, scope.within(i));
                    }
                }
                ModelItem::Extend { target, more } => {
                    if let Some(i) = self.model.tree(scope.tree).resolve(&target.parts, scope.inside) {
                        self.extend_relations(&more.items, scope.within(i));
                    }
                }
                ModelItem::Relation(_) => {}
                ModelItem::ExtendRelation(def) => {
                    let source = def.source.as_ref().and_then(|r| self.find(r, scope));
                    let target = self.find(&def.target, scope);
                    let (Some(source), Some(target)) = (source, target) else { continue };
                    let title = def.title.as_deref().map(tidy);
                    let mut found = false;
                    for rel in &mut self.model.tree_mut(scope.tree).relations {
                        if rel.source != source
                            || rel.target != target
                            || rel.kind != def.kind
                            || title.as_ref().is_some_and(|t| *t != rel.title)
                        {
                            continue;
                        }
                        found = true;
                        for tag in &def.tags {
                            if !rel.tags.contains(tag) {
                                rel.tags.push(tag.clone());
                            }
                        }
                        rel.metadata.extend(def.metadata.iter().cloned());
                        rel.links.extend(
                            def.links
                                .iter()
                                .map(|(url, title)| (url.clone(), title.clone().unwrap_or_default())),
                        );
                    }
                    if !found {
                        self.error(
                            def.span,
                            "There is no such relationship to extend: name the same two elements, the same kind and the same title as where it is written.".into(),
                        );
                    }
                }
            }
        }
    }
}
