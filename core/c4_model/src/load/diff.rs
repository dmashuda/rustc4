//! Each proposal starts with the same resolved logical tree. Resolve removals
//! there, then build the deployment and views with the proposed tree.

use super::{Builder, Scope, ast, tidy};
use crate::ast::{DiffDef, Removal};
use crate::model::{Diff, Tree};
use crate::text::tidy_text;
use std::collections::{BTreeMap, BTreeSet};

impl Builder<'_> {
    pub(super) fn diffs(&mut self, files: &[ast::File]) -> BTreeMap<String, Diff> {
        let mut groups = BTreeMap::<String, Vec<&DiffDef>>::new();
        for part in files.iter().flat_map(|f| &f.diffs) {
            groups.entry(part.id.clone()).or_default().push(part);
        }
        groups.into_iter().map(|(id, parts)| (id, self.proposal(files, &parts))).collect()
    }

    fn proposal(&mut self, files: &[ast::File], parts: &[&DiffDef]) -> Diff {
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
        for def in parts.iter().flat_map(|d| &d.views) {
            if let Some(at) = fork.view(def, "", 0, "") {
                fork.view_rules(at, def, &[]);
            }
        }
        fork.generated_views();
        fork.check_goes_to();
        self.diagnostics.extend(fork.diagnostics);
        for path in fork.wanted {
            self.request(&path);
        }
        Diff {
            title: parts.iter().find_map(|d| d.words.title.as_deref()).map(tidy).unwrap_or_default(),
            description: tidy_text(parts.iter().find_map(|d| d.words.description.as_ref())),
            model: fork.model,
        }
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
