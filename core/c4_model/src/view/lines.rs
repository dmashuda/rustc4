//! How the selected relationships of an element or deployment view
//! become lines between the boxes it shows.

use std::collections::BTreeMap;
use std::fmt::Write;

use super::{Computing, Connection, ViewEdge, said};
use crate::model::Relation;
use crate::style::Arrow;

/// Like `extend`, identify a relationship by its declared ends, kind and
/// title. Only identical keys need an ordinal. Count them in the whole tree
/// so that filtering one out of a view cannot renumber the others.
fn occurrences(relations: &[Relation]) -> Vec<usize> {
    let mut counts = BTreeMap::new();
    relations
        .iter()
        .map(|rel| {
            let key = (rel.source, rel.source_element, rel.target, rel.target_element, &rel.kind, &rel.title);
            let count = counts.entry(key).or_insert(0);
            *count += 1;
            *count
        })
        .collect()
}

/// Keep short titles readable and escape separators and whitespace so the
/// id can also be used as a review subject. `~` stands for an empty title.
fn title_id(title: &str) -> String {
    if title.is_empty() {
        return "~".into();
    }
    let mut id = String::new();
    for byte in title.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
            id.push(char::from(byte));
        } else {
            write!(id, "%{byte:02X}").unwrap();
        }
    }
    id
}

impl Computing<'_> {
    /// Project selected relationships onto visible endpoints before merging
    /// labels, styles and links. Stop at an explicitly excluded boundary.
    pub(super) fn lifted(&self) -> Vec<ViewEdge> {
        let tree = self.model;
        let mut by_ends: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (r, selection) in self.selected.iter().enumerate() {
            let Some(Connection { source, target }) = *selection else { continue };
            if self.excluded[r]
                || !self.visible[source]
                || !self.visible[target]
                || tree.is_ancestor_or_self(source, target)
                || tree.is_ancestor(target, source)
            {
                continue;
            }
            by_ends.entry((source, target)).or_default().push(r);
        }
        if !self.deployment {
            // An isolated child or a link between siblings does not replace
            // the container's external links. Only a line across its border
            // exposes detail, and declarations on the container itself stay.
            let mut expanded = vec![false; self.visible.len()];
            for &(a, b) in by_ends.keys() {
                for (end, other) in [(a, b), (b, a)] {
                    for p in self.boundaries(end, other) {
                        expanded[p] = true;
                    }
                }
            }
            by_ends.retain(|&(a, b), relations| {
                relations.retain(|&r| {
                    let rel = &tree.relations[r];
                    (!expanded[a] || a == rel.source) && (!expanded[b] || b == rel.target)
                });
                !relations.is_empty()
            });
            // A more specific connection replaces summaries in the same direction.
            let lineage = |i| std::iter::once(i).chain(tree.ancestors(i));
            for (a, b) in by_ends.keys().copied().collect::<Vec<_>>() {
                for s in lineage(a) {
                    for t in lineage(b) {
                        if (s, t) != (a, b) {
                            by_ends.remove(&(s, t));
                        }
                    }
                }
            }
        }
        self.lines(by_ends)
    }

    /// A matching `multiple false` vetoes expansion, even if another rule
    /// or the relationship kind asks for a separate line.
    fn separate(&self, rel: &Relation) -> bool {
        let mut separate = rel.style.multiple;
        for (filter, cond, with) in &self.restyled {
            if let Some(multiple) = with.look.multiple
                && self.filter_takes(filter, cond.as_ref(), rel)
            {
                if !multiple {
                    return false;
                }
                separate = true;
            }
        }
        separate
    }

    /// The view may collapse several different sources or targets onto
    /// the same box. Keep their original names in the id in that case.
    fn split_id(&self, pair: &str, ends: (usize, usize), rel: &Relation, occurrence: usize) -> String {
        let mut id = format!("{pair}#{}", title_id(&rel.title));
        if let Some(kind) = &rel.kind {
            write!(id, ":{kind}").unwrap();
        }
        if let Some((a, b)) = self.whole.deployed_ends(rel) {
            write!(id, "@{a}:{b}").unwrap();
        } else if ends != (rel.source, rel.target) {
            let elements = &self.model.elements;
            write!(id, "@{}:{}", elements[rel.source].fqn, elements[rel.target].fqn).unwrap();
        }
        if occurrence > 1 {
            write!(id, "~{occurrence}").unwrap();
        }
        id
    }

    fn lines(&self, by_ends: BTreeMap<(usize, usize), Vec<usize>>) -> Vec<ViewEdge> {
        let mut links: Vec<ViewEdge> = Vec::with_capacity(by_ends.len());
        let mut forward = BTreeMap::<_, usize>::new();
        let mut numbers = None;
        for ((a, b), mut relations) in by_ends {
            let source = &self.model.elements[a].fqn;
            let target = &self.model.elements[b].fqn;
            let line = |id, relations| {
                let mut edge = ViewEdge {
                    id,
                    source: source.clone(),
                    target: target.clone(),
                    relations,
                    ..ViewEdge::default()
                };
                self.draw(&mut edge);
                edge
            };
            let pair = format!("{source}->{target}");
            let mut split = |r: usize| {
                let rel = &self.model.relations[r];
                self.separate(rel).then(|| {
                    let numbers = numbers.get_or_insert_with(|| occurrences(&self.model.relations));
                    self.split_id(&pair, (a, b), rel, numbers[r])
                })
            };
            // Keep the same id even when a filter leaves only one line.
            // A lone deployment line can still share its reciprocal arrow.
            let id = if let [r] = relations.as_slice() {
                split(*r).unwrap_or(pair)
            } else {
                relations.retain(|&r| {
                    if let Some(id) = split(r) {
                        links.push(line(id, vec![r]));
                        false
                    } else {
                        true
                    }
                });
                if relations.is_empty() {
                    continue;
                }
                pair
            };
            let edge = line(id, relations);
            // Share a deployment arrow only if selecting it can show the
            // same caption and description in both directions.
            if self.deployment {
                if let Some(&i) = forward.get(&(b, a))
                    && links[i].label == edge.label
                    && links[i].description == edge.description
                    && links[i].notes == edge.notes
                {
                    let other = &mut links[i];
                    let forward = other.clone();
                    if other.style.tail == Arrow::None {
                        other.style.tail = other.style.head;
                    }
                    other.relations.extend(&edge.relations);
                    other.deployed_ends.extend(edge.deployed_ends.iter().cloned());
                    other.reciprocal = Some(Box::new([forward, edge]));
                    other.relations.sort_unstable();
                    continue;
                }
                if a < b {
                    forward.insert((a, b), links.len());
                }
            }
            links.push(edge);
        }
        // Keep the order of the first declaration behind each arrow.
        links.sort_unstable_by_key(|e| e.relations[0]);
        links
    }

    /// What a line says and how it looks, from the relationships it draws
    /// and then from what the view says of it.
    fn draw(&self, edge: &mut ViewEdge) {
        let tree = self.model;
        let rels: Vec<_> = edge.relations.iter().map(|&r| &tree.relations[r]).collect();
        edge.deployed_ends = rels.iter().filter_map(|rel| self.whole.deployed_ends(rel)).collect();
        // Drawn like the relationship written between exactly these two,
        // if there is one; otherwise like the first.
        let (source, target) = (tree.index_of(&edge.source), tree.index_of(&edge.target));
        let lead =
            rels.iter().find(|r| Some(r.source) == source && Some(r.target) == target).unwrap_or(&rels[0]);
        let mut style = lead.style.clone();
        edge.notation = lead.notation.clone();
        // Where the one drawn goes, or else the first that goes anywhere.
        edge.navigate_to = std::iter::once(lead)
            .chain(&rels)
            .filter_map(|r| r.navigate_to.as_ref())
            .find(|id| self.goes(id))
            .cloned();
        let mut titles: Vec<&str> = rels.iter().map(|r| r.title.as_str()).filter(|t| !t.is_empty()).collect();
        titles.dedup();
        let unique = titles.iter().all(|t| *t == titles[0]);
        edge.label = match titles.len() {
            0 => String::new(),
            _ if unique => titles[0].to_string(),
            // Several different things go on between these two: say so,
            // and leave the list to whoever asks for the details.
            _ => "[...]".to_string(),
        };
        if rels.len() == 1 || rels.iter().all(|r| r.technology == rels[0].technology) {
            edge.technology = rels[0].technology.clone();
        }
        // A merged line can show a description if all those given agree.
        let mut descriptions = rels.iter().map(|r| &r.description).filter(|text| !text.is_empty());
        if let Some(first) = descriptions.next()
            && descriptions.all(|text| text == first)
        {
            edge.description = first.clone();
        }
        // Then what the view says of this line: `include a -> b with { }`.
        for (filter, cond, with) in &self.restyled {
            if !rels.iter().any(|rel| self.filter_takes(filter, cond.as_ref(), rel)) {
                continue;
            }
            with.look.apply(&mut style);
            said(&with.title, &mut edge.label);
            said(&with.technology, &mut edge.technology);
            if let Some(description) = &with.description {
                edge.description.clone_from(description);
            }
            if let Some(notes) = &with.notes {
                edge.notes.clone_from(notes);
            }
            said(&with.notation, &mut edge.notation);
            if let Some(to) = with.navigate_to.as_ref().filter(|id| self.goes(id)) {
                edge.navigate_to = Some(to.clone());
            }
        }
        edge.style = style;
    }
}
