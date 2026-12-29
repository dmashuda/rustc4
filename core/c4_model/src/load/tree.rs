//! The two trees: the elements of `model { }` and the nodes and instances
//! of `deployment { }`, with their relationships, built by the same code.

use crate::ast::{self, ElementDef, ModelItem, Ref};

use super::extend::{Extension, Owner};
use crate::model::{Element, Relation};
use crate::style::Arrow;

use super::{Builder, Scope, TreeKind, add_tags, article, extend_metadata, links, merged, tidy};
use crate::text::{Text, tidy_text};

impl Builder<'_> {
    /// The declarations another project can import.
    pub(super) fn logical_elements(&mut self, files: &[ast::File]) {
        // Elements before relationships, so a relationship can name an element
        // written later, or in another file.
        for file in files {
            self.elements(&file.model, Scope::ELEMENTS);
        }
        // `extend` once every file's elements are in: it may come before
        // what it extends, in the file or in the files read.
        for file in files {
            self.extend_elements(&file.model, Scope::ELEMENTS, Extension::Model);
        }
    }

    pub(super) fn logical_relations(&mut self, files: &[ast::File]) {
        for file in files {
            self.relations(&file.model, Scope::ELEMENTS);
        }
        for file in files {
            self.extend_relations(&file.model, Scope::ELEMENTS);
        }
    }

    pub(super) fn deployment(&mut self, files: &[ast::File]) {
        // The deployment model the same way, once the elements it deploys and
        // their relationships are all there.
        for file in files {
            self.elements(&file.deployment, Scope::DEPLOYMENT);
        }
        for file in files {
            self.extend_elements(&file.deployment, Scope::DEPLOYMENT, Extension::Model);
        }
        for file in files {
            self.relations(&file.deployment, Scope::DEPLOYMENT);
        }
        for file in files {
            self.extend_relations(&file.deployment, Scope::DEPLOYMENT);
        }
        self.derive();
    }

    /// The elements written in `items`, and those inside them; not what
    /// an `extend` adds, which `extend_elements` does.
    pub(super) fn elements(&mut self, items: &[ModelItem], scope: Scope) {
        for item in items {
            if let ModelItem::Element(def) = item {
                self.element(def, scope);
            }
        }
    }

    fn element(&mut self, def: &ElementDef, scope: Scope) {
        let (tree, parent) = (scope.tree, scope.inside);
        let fqn = self.model.tree(tree).name_in(parent, &def.name);
        if self.model.tree(tree).index_of(&fqn).is_some() {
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
        let (mut style, defaults, mut tags, mut all_links, mut metadata) = match specs.get(&def.kind) {
            Some(spec) => (
                spec.style.clone(),
                spec.words.clone(),
                spec.tags.clone(),
                spec.links.clone(),
                spec.metadata.clone(),
            ),
            None => {
                let known: Vec<_> = specs.keys().cloned().collect();
                // What it is called, and how its kind is specified.
                let (what, word) = (tree.noun(), tree.kind_word());
                let hint = if known.is_empty() {
                    format!("Add it: specification {{ {word} {} }}.", def.kind)
                } else {
                    format!("The kinds specified are: {}.", known.join(", "))
                };
                self.error(def.span, format!("Unknown {what} kind '{}'. {hint}", def.kind));
                Default::default()
            }
        };
        add_tags(&mut tags, &def.tags);
        all_links.extend(links(&def.links));
        metadata = merged(&metadata, &def.metadata);
        self.element_patch(&def.style).apply(&mut style);
        // Record only its own words so an extend can still replace a default.
        let mut own = def.words.clone();
        if own.description.is_none()
            && let Some((path, span)) = &def.description_file
        {
            own.description = self.description_file(path, *span);
        }
        let owner = Owner::Element(tree);
        let at = self.model.tree(tree).elements.len();
        self.said_by(owner, at, &own);
        let words = own.over(&defaults);
        let index = self.add(
            tree,
            def,
            Element {
                fqn,
                name: def.name.clone(),
                kind: def.kind.clone(),
                title: words
                    .title
                    .as_deref()
                    .map(tidy)
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| def.name.clone()),
                description: tidy_text(words.description.as_ref()),
                summary: tidy_text(words.summary.as_ref()),
                technology: tidy(words.technology.as_deref().unwrap_or_default()),
                notation: tidy(words.notation.as_deref().unwrap_or_default()),
                tags,
                links: all_links,
                metadata,
                parent,
                children: Vec::new(),
                style,
                origin: self.origin(def.span, def.end),
                instance_of: None,
            },
        );
        if tree == TreeKind::Logical {
            self.bindings.metadata(index, def);
        }
        // Its kind, as written, means what the specification defines.
        if self.specs(tree).contains_key(&def.kind) {
            self.note(def.kind_span, &def.kind, tree.kind_target(&def.kind));
        }
        self.elements(&def.items, scope.within(index));
    }

    /// What `def` put in the tree, inside `scope`: nothing for a duplicate,
    /// which was reported and dropped, and its body with it.
    pub(super) fn put_in(&self, def: &ElementDef, scope: Scope) -> Option<usize> {
        let tree = self.model.tree(scope.tree);
        let origin = self.origin(def.span, def.end);
        tree.child(scope.inside, &def.name).filter(|&i| tree.elements[i].origin == origin)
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
        self.note(def.span, &def.name, kind.target(index));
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
        let mut description = tidy_text(def.words.description.as_ref());
        if description.is_empty()
            && let Some((path, span)) = &def.description_file
            && let Some(text) = self.description_file(path, *span)
        {
            description = tidy_text(Some(&text));
        }
        let said = |own: &Option<String>, its: &str| match own.as_deref().map(tidy) {
            Some(text) if !text.is_empty() => text,
            _ => its.to_string(),
        };
        let mut tags = base.tags.clone();
        add_tags(&mut tags, &def.tags);
        let mut all_links = base.links.clone();
        all_links.extend(links(&def.links));
        // A name of its own is one more name; `instanceOf a.b` alone is
        // named where the element is, which already means the element.
        let named = of.spans.last() != Some(&def.span);
        // What it says itself; what the element says is not its own.
        // A description from its file counts if the file was read.
        let mut own = def.words.clone();
        if !description.is_empty() {
            own.description.get_or_insert_with(Text::default);
        }
        let at = self.model.deployment.elements.len();
        self.said_by(Owner::Element(TreeKind::Deployment), at, &own);
        let instance = Element {
            fqn,
            name: def.name.clone(),
            kind: base.kind.clone(),
            title: said(&def.words.title, &base.title),
            // What it says of itself is said instead of the element's
            // summary too.
            summary: match tidy_text(def.words.summary.as_ref()) {
                summary if summary.is_empty() && description.is_empty() => base.summary.clone(),
                summary => summary,
            },
            description: if description.is_empty() { base.description.clone() } else { description },
            technology: said(&def.words.technology, &base.technology),
            notation: said(&def.words.notation, &base.notation),
            tags,
            links: all_links,
            // A key of its own is instead of the element's.
            metadata: merged(&base.metadata, &def.metadata),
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
            // What is around each, the outermost first.
            let around = |i: usize| {
                let mut chain: Vec<usize> = deployment.ancestors(i).collect();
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

    pub(super) fn relations(&mut self, items: &[ModelItem], scope: Scope) {
        for item in items {
            match item {
                ModelItem::Element(def) => {
                    if let Some(i) = self.put_in(def, scope) {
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
                        Some(reference) => self.relation_end(reference, scope),
                        None => {
                            if scope.inside.is_none() {
                                self.error(
                                    def.span,
                                    "A relationship outside any element needs a source: a -> b.".into(),
                                );
                            }
                            scope.inside.map(|i| (i, None))
                        }
                    };
                    let target = self.relation_end(&def.target, scope);
                    let (Some((source, source_element)), Some((target, target_element))) = (source, target)
                    else {
                        continue;
                    };
                    if source == target {
                        self.error(def.span, "A relationship needs two different elements.".into());
                        continue;
                    }
                    // What its kind says of every relationship of that
                    // kind: said again here, it is this one's instead;
                    // tags and links are both.
                    let (mut style, kind_words, mut tags, mut all_links, kind_metadata) = match &def.kind {
                        None => Default::default(),
                        Some(kind) => match self.rel_kinds.get(kind) {
                            Some(spec) => (
                                spec.style.clone(),
                                spec.words.clone(),
                                spec.tags.clone(),
                                spec.links.clone(),
                                spec.metadata.clone(),
                            ),
                            None => {
                                self.error(
                                    def.span,
                                    format!(
                                        "Unknown relationship kind '{kind}'. Add it: specification {{ relationship {kind} }}."
                                    ),
                                );
                                Default::default()
                            }
                        },
                    };
                    add_tags(&mut tags, &def.tags);
                    all_links.extend(links(&def.links));
                    let mut own = def.words.clone();
                    if own.description.is_none()
                        && let Some((path, span)) = &def.description_file
                    {
                        own.description = self.description_file(path, *span);
                    }
                    let at = self.model.tree(scope.tree).relations.len();
                    self.said_by(Owner::Relation(scope.tree), at, &own);
                    let words = own.over(&kind_words);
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
                        source_element,
                        target_element,
                        kind: def.kind.clone(),
                        title_inherited: own.title.is_none() && kind_words.title.is_some(),
                        title: tidy(words.title.as_deref().unwrap_or_default()),
                        description: tidy_text(words.description.as_ref()),
                        technology: tidy(words.technology.as_deref().unwrap_or_default()),
                        notation: tidy(words.notation.as_deref().unwrap_or_default()),
                        tags,
                        metadata: merged(&kind_metadata, &def.metadata),
                        links: all_links,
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
                    if let Some(i) = self.put_in(def, scope) {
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
                    let source = def.source.as_ref().and_then(|r| self.relation_end(r, scope));
                    let target = self.relation_end(&def.target, scope);
                    let (Some((source, source_element)), Some((target, target_element))) = (source, target)
                    else {
                        continue;
                    };
                    // A title in its body is an error, and leaves which
                    // relationship is meant unclear: nothing is changed.
                    if def.said.iter().any(|(key, _)| key == "title") {
                        self.extend_relation_words(scope.tree, &[], def);
                        continue;
                    }
                    let title = def.named.as_deref().map(tidy);
                    let mut found = Vec::new();
                    for (r, rel) in self.model.tree_mut(scope.tree).relations.iter_mut().enumerate() {
                        if rel.source != source
                            || rel.target != target
                            || rel.source_element != source_element
                            || rel.target_element != target_element
                            || rel.kind != def.kind
                            || title.as_ref().is_some_and(|t| *t != rel.title)
                        {
                            continue;
                        }
                        found.push(r);
                        add_tags(&mut rel.tags, &def.tags);
                        let kind = rel.kind.as_ref().and_then(|k| self.rel_kinds.get(k));
                        extend_metadata(
                            &mut rel.metadata,
                            kind.map_or(&[][..], |k| &k.metadata),
                            &def.metadata,
                        );
                        rel.links.extend(links(&def.links));
                    }
                    if scope.tree == TreeKind::Logical && !found.is_empty() {
                        self.bindings.lines.push((def.span, found.clone()));
                    }
                    self.extend_relation_words(scope.tree, &found, def);
                    if found.is_empty() {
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
