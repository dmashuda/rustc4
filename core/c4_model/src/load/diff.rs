//! Each proposal starts with the same resolved logical tree. Resolve removals
//! there, then build the deployment and views with the proposed tree.

use super::{Builder, Scope, ast, tidy};
use crate::ast::{DiffDef, Removal};
use crate::edit::Plan;
use crate::model::{Diff, Tree};
use crate::text::tidy_text;
use std::collections::{BTreeMap, BTreeSet};

impl Builder<'_> {
    pub(super) fn diffs(&mut self, files: &[ast::File]) -> BTreeMap<String, Diff> {
        let mut groups = BTreeMap::<String, Vec<&DiffDef>>::new();
        for part in files.iter().flat_map(|f| &f.diffs) {
            groups.entry(part.id.clone()).or_default().push(part);
        }
        let mut diffs = BTreeMap::new();
        let mut footprints = Vec::new();
        for (id, parts) in groups {
            let (diff, footprint) = self.proposal(files, &parts);
            footprints.push((id.clone(), parts[0].span, footprint));
            diffs.insert(id, diff);
        }
        for (id, span, footprint) in &footprints {
            for (other, _, theirs) in &footprints {
                if id == other {
                    continue;
                }
                if let Some(reason) = footprint.conflict(theirs) {
                    let message = format!("Diff '{id}' overlaps with '{other}': {reason}.");
                    self.warn(*span, message.clone());
                    diffs.get_mut(id).unwrap().overlaps.push(message);
                }
            }
        }
        diffs
    }

    fn proposal(&mut self, files: &[ast::File], parts: &[&DiffDef]) -> (Diff, Footprint) {
        let mut fork = Builder::new(self.sources, self.config);
        fork.model = self.model.clone();
        fork.kinds.clone_from(&self.kinds);
        fork.node_kinds.clone_from(&self.node_kinds);
        fork.rel_kinds.clone_from(&self.rel_kinds);
        if parts.iter().all(|d| d.add.is_empty() && d.remove.is_empty() && d.views.is_empty()) {
            self.warn(parts[0].span, format!("Diff '{}' has no changes.", parts[0].id));
        }
        let mut elements = BTreeSet::new();
        let mut relations = BTreeSet::new();
        for removal in parts.iter().flat_map(|d| &d.remove) {
            self.removal(removal, &mut elements, &mut relations);
        }
        for d in parts {
            fork.elements(&d.add, Scope::ELEMENTS);
        }
        for d in parts {
            fork.extend_elements(&d.add, Scope::ELEMENTS, super::extend::Extension::Proposal);
        }
        for d in parts {
            fork.relations(&d.add, Scope::ELEMENTS);
        }
        let plan = Plan::new(
            self.sources,
            files,
            parts,
            &self.model,
            &elements,
            &relations,
            (&self.bindings, &fork.bindings),
        );
        let mut footprint = Footprint::new(&self.model, &fork, &elements, &relations);
        fork.model.logical.remove(&elements, &relations);

        // Base views can deliberately name something the proposal removes.
        // Validate them once, on the base. Only report diagnostics from the
        // proposal itself here. Its indices must not enter the base IDE index.
        let diagnostics = std::mem::take(&mut fork.diagnostics);
        let goes_to = std::mem::take(&mut fork.goes_to);
        fork.deployment(files);
        fork.globals(files);
        fork.views(files);
        fork.diagnostics = diagnostics;
        fork.goes_to = goes_to;
        fork.references.clear();
        for def in parts.iter().flat_map(|d| &d.views) {
            if let Some(id) = &def.id {
                footprint.views.insert(id.clone());
            }
            if let Some(at) = fork.view(def, "", 0, "") {
                fork.view_rules(at, def, &[]);
            }
        }
        footprint.record_uses(&fork);
        fork.generated_views();
        fork.check_goes_to();
        self.diagnostics.extend(fork.diagnostics);
        for path in fork.wanted {
            self.request(&path);
        }
        (
            Diff {
                plan,
                overlaps: Vec::new(),
                title: parts.iter().find_map(|d| d.words.title.as_deref()).map(tidy).unwrap_or_default(),
                description: tidy_text(parts.iter().find_map(|d| d.words.description.as_ref())),
                model: fork.model,
            },
            footprint,
        )
    }

    fn removal(
        &mut self,
        removal: &Removal,
        elements: &mut BTreeSet<usize>,
        relations: &mut BTreeSet<usize>,
    ) {
        match removal {
            Removal::Element(name) => {
                if let Some(i) = self.find(name, Scope::ELEMENTS) {
                    elements.insert(i);
                }
            }
            Removal::Relation { source, target, kind, both, title } => {
                let a = self.find(source, Scope::ELEMENTS);
                let b = self.find(target, Scope::ELEMENTS);
                let (Some(a), Some(b)) = (a, b) else { return };
                let title = tidy(title);
                let mut found = false;
                for (i, r) in self.model.relations.iter().enumerate() {
                    let ends = (r.source, r.target);
                    let written = if r.title_inherited { "" } else { &r.title };
                    if (ends == (a, b) || *both && ends == (b, a))
                        && r.both == *both
                        && r.kind == *kind
                        && written == title
                    {
                        relations.insert(i);
                        found = true;
                    }
                }
                if !found {
                    self.error(source.span, "No relationship matches this removal. Check the endpoints, direction, kind and title.".into());
                }
            }
        }
    }
}

impl Tree {
    /// Compact the tree once, dropping descendants and incident lines. This
    /// happens before any deployment instance or view has saved an index.
    fn remove(&mut self, elements: &BTreeSet<usize>, relations: &BTreeSet<usize>) {
        if elements.is_empty() && relations.is_empty() {
            return;
        }
        let mut kept = Tree::default();
        let mut new = vec![None; self.elements.len()];
        for (old, mut el) in self.elements.drain(..).enumerate() {
            if elements.contains(&old) || el.parent.is_some_and(|p| new[p].is_none()) {
                continue;
            }
            let i = kept.elements.len();
            new[old] = Some(i);
            el.children.clear();
            el.parent = el.parent.and_then(|p| new[p]);
            if let Some(parent) = el.parent {
                kept.elements[parent].children.push(i);
            }
            kept.by_fqn.insert(el.fqn.clone(), i);
            kept.elements.push(el);
        }
        for (old, mut r) in self.relations.drain(..).enumerate() {
            if !relations.contains(&old)
                && let (Some(a), Some(b)) = (new[r.source], new[r.target])
            {
                r.source = a;
                r.target = b;
                kept.relations.push(r);
            }
        }
        *self = kept;
    }
}

#[cfg(test)]
#[path = "../../tests/load/diff.rs"]
mod tests;

/// Resolved identities, before the proposal's tree is compacted. Two
/// independent routes through the same service are not a conflict.
#[derive(Default)]
struct Footprint {
    removed: BTreeSet<String>,
    added: BTreeSet<String>,
    used: BTreeSet<String>,
    removed_lines: BTreeSet<usize>,
    added_lines: BTreeSet<(String, String, Option<String>, String, bool)>,
    metadata: BTreeMap<(String, String), Vec<String>>,
    views: BTreeSet<String>,
}

impl Footprint {
    fn new(
        base: &crate::Model,
        fork: &Builder<'_>,
        elements: &BTreeSet<usize>,
        relations: &BTreeSet<usize>,
    ) -> Self {
        let mut plan = Self::default();
        let tree = &fork.model.logical;
        for (i, el) in tree.elements.iter().enumerate() {
            if i >= base.elements.len() {
                plan.added.insert(el.fqn.clone());
                if let Some(p) = el.parent {
                    plan.used.insert(tree.elements[p].fqn.clone());
                }
            } else if elements.iter().any(|&parent| base.is_ancestor_or_self(parent, i)) {
                plan.removed.insert(el.fqn.clone());
            }
        }
        // Replacing a list with a subset still writes the whole key.
        for (i, key) in fork.bindings.metadata.keys() {
            let el = &tree.elements[*i];
            let values = el.metadata.iter().filter(|(k, _)| k == key).map(|(_, v)| v.clone()).collect();
            plan.metadata.insert((el.fqn.clone(), key.clone()), values);
        }
        for (i, r) in tree.relations.iter().enumerate() {
            let mut a = tree.elements[r.source].fqn.clone();
            let mut b = tree.elements[r.target].fqn.clone();
            if i >= base.relations.len() {
                if r.both && a > b {
                    std::mem::swap(&mut a, &mut b);
                }
                plan.used.extend([a.clone(), b.clone()]);
                plan.added_lines.insert((a, b, r.kind.clone(), r.title.clone(), r.both));
            } else if relations.contains(&i) || plan.removed.contains(&a) || plan.removed.contains(&b) {
                plan.removed_lines.insert(i);
            }
        }
        plan.record_uses(fork);
        plan
    }

    fn record_uses(&mut self, fork: &Builder<'_>) {
        for reference in &fork.references {
            if let crate::Target::Element(i) = reference.to {
                self.used.insert(fork.model.elements[i].fqn.clone());
            }
        }
    }

    fn conflict(&self, other: &Self) -> Option<String> {
        if let Some(name) = self.removed.intersection(&other.removed).next() {
            return Some(format!("both remove '{name}'"));
        }
        if let Some(name) = self.added.intersection(&other.added).next() {
            return Some(format!("both add '{name}'"));
        }
        if let Some(name) = self.views.intersection(&other.views).next() {
            return Some(format!("both add view '{name}'"));
        }
        if let Some(name) = self
            .removed
            .intersection(&other.used)
            .next()
            .or_else(|| other.removed.intersection(&self.used).next())
        {
            return Some(format!("one removes '{name}' and the other uses it"));
        }
        if !self.removed_lines.is_disjoint(&other.removed_lines) {
            return Some("both remove the same relationship".into());
        }
        if let Some((a, b, ..)) = self.added_lines.intersection(&other.added_lines).next() {
            return Some(format!("both add the same relationship between '{a}' and '{b}'"));
        }
        for (key, value) in &self.metadata {
            if other.metadata.get(key).is_some_and(|v| v != value) {
                return Some(format!("both change metadata '{}' on '{}'", key.1, key.0));
            }
        }
        None
    }
}
