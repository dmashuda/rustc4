//! A view beside what it was: the same view of an earlier model, such as
//! the design a reviewer last accepted. What was added to it, what in it
//! changed, and what is gone from it.
//!
//! Boxes and lines are the same ones by their ids, which is what an id is
//! for. A step of a dynamic view has no id of its own that lasts (it is
//! numbered by where it comes), so steps are the same by what they say:
//! from whom, to whom, and what happens.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Diff, Model};
use crate::view::{ComputedView, ViewEdge, ViewNode};

/// How something differs from what it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delta {
    Added,
    Changed,
    Removed,
}

impl Delta {
    pub fn word(self) -> &'static str {
        match self {
            Delta::Added => "added",
            Delta::Changed => "changed",
            Delta::Removed => "removed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    pub delta: Delta,
    /// What of it is not as it was: `title`, `technology`. Empty unless it
    /// changed.
    pub what: Vec<&'static str>,
}

impl Difference {
    fn of(delta: Delta) -> Difference {
        Difference { delta, what: Vec::new() }
    }

    /// `added`, or `changed: title, technology`.
    pub fn words(&self) -> String {
        match self.what.is_empty() {
            true => self.delta.word().to_string(),
            false => format!("{}: {}", self.delta.word(), self.what.join(", ")),
        }
    }
}

/// A view, and how it differs from what it was.
#[derive(Debug, Clone)]
pub struct Comparison {
    /// The view with what is gone put back: every box and line of either,
    /// so that what was removed can be drawn where it was.
    pub view: ComputedView,
    /// What differs, by a box's id.
    pub nodes: BTreeMap<String, Difference>,
    /// And by a line's.
    pub edges: BTreeMap<String, Difference>,
    /// The steps of a dynamic view that are gone, each as it read. They
    /// are not put back: a step's place is its number.
    pub gone_steps: Vec<String>,
}

impl Comparison {
    /// How many things differ.
    pub fn count(&self) -> usize {
        self.nodes.len() + self.edges.len() + self.gone_steps.len()
    }
}

/// The words for what differs between two things, given each with whether
/// it is the same.
fn differing<const N: usize>(same: [(bool, &'static str); N]) -> Vec<&'static str> {
    same.into_iter().filter(|(same, _)| !same).map(|(_, word)| word).collect()
}

/// What a box is drawn inside that is the model's: not the frame of a
/// view's `group`, which is numbered by where it is written.
fn inside<'a>(view: &'a ComputedView, node: &'a ViewNode) -> Option<&'a str> {
    let mut parent = node.parent.as_deref();
    while let Some(id) = parent {
        let around = view.nodes.iter().find(|n| n.id == id)?;
        if !around.frame {
            return Some(id);
        }
        parent = around.parent.as_deref();
    }
    None
}

fn title<'a>(view: &'a ComputedView, id: &'a str) -> &'a str {
    view.nodes.iter().find(|n| n.id == id).map_or(id, |n| n.title.as_str())
}

/// The boxes: those of `now`, and in `view` those that are gone as well.
fn boxes(before: &ComputedView, now: &ComputedView, view: &mut ComputedView) -> BTreeMap<String, Difference> {
    let mut nodes = BTreeMap::new();
    for node in now.nodes.iter().filter(|n| !n.frame) {
        let Some(was) = before.nodes.iter().find(|b| b.id == node.id && !b.frame) else {
            nodes.insert(node.id.clone(), Difference::of(Delta::Added));
            continue;
        };
        let what = differing([
            (was.title == node.title, "title"),
            (was.kind == node.kind, "kind"),
            (was.technology == node.technology, "technology"),
            (was.description == node.description, "description"),
            (was.notes == node.notes, "notes"),
            (was.tags == node.tags, "tags"),
            (was.links == node.links, "links"),
            (was.metadata == node.metadata, "metadata"),
            (was.style == node.style, "look"),
            (inside(before, was) == inside(now, node), "what it is inside"),
        ]);
        if !what.is_empty() {
            nodes.insert(node.id.clone(), Difference { delta: Delta::Changed, what });
        }
    }
    // What is gone, inside what it was inside if that is still drawn:
    // parents come before their children in a view, so it is by now.
    for was in before.nodes.iter().filter(|b| !b.frame) {
        if now.nodes.iter().any(|n| n.id == was.id) {
            continue;
        }
        let parent = inside(before, was).filter(|id| view.nodes.iter().any(|n| n.id == *id));
        view.nodes.push(ViewNode { parent: parent.map(str::to_string), group: false, ..was.clone() });
        nodes.insert(was.id.clone(), Difference::of(Delta::Removed));
    }
    // Whatever has something inside it is drawn around it.
    let around: BTreeSet<String> = view.nodes.iter().filter_map(|n| n.parent.clone()).collect();
    for node in view.nodes.iter_mut().filter(|n| around.contains(&n.id)) {
        node.group = true;
    }
    nodes
}

fn line_changes(was: &ViewEdge, now: &ViewEdge) -> Vec<&'static str> {
    differing([
        (was.label == now.label || !now.step.is_empty(), "label"),
        (was.technology == now.technology, "technology"),
        (was.description == now.description, "description"),
        (was.notes == now.notes, "notes"),
        (was.deployed_ends == now.deployed_ends, "endpoints"),
        (was.metadata == now.metadata, "metadata"),
        (was.style == now.style, "look"),
    ])
}

/// The lines of any view but a dynamic one: those of `now`, and in `view`
/// those that are gone, where both their ends are still drawn.
fn lines(before: &ComputedView, now: &ComputedView, view: &mut ComputedView) -> BTreeMap<String, Difference> {
    let mut edges = BTreeMap::new();
    let previous = before.edges.iter().flat_map(ViewEdge::directions);
    let current = now.edges.iter().flat_map(ViewEdge::directions);
    for edge in current.clone() {
        let difference = match previous.clone().find(|b| b.id == edge.id) {
            None => Difference::of(Delta::Added),
            Some(was) => Difference { delta: Delta::Changed, what: line_changes(was, edge) },
        };
        if difference.delta == Delta::Added || !difference.what.is_empty() {
            edges.insert(edge.id.clone(), difference);
        }
    }
    // Draw changed directions separately so each difference has its own
    // line. An unchanged pair can still share a single arrow.
    for i in (0..view.edges.len()).rev() {
        if let Some(pair) =
            view.edges[i].reciprocal.take_if(|pair| pair.iter().any(|e| edges.contains_key(&e.id)))
        {
            view.edges.splice(i..=i, *pair);
        }
    }
    for was in previous {
        let drawn = |id: &str| view.nodes.iter().any(|n| n.id == id);
        if current.clone().any(|e| e.id == was.id) || !drawn(&was.source) || !drawn(&was.target) {
            continue;
        }
        // The relationships it stood for were the earlier model's.
        view.edges.push(ViewEdge { relations: Vec::new(), navigate_to: None, ..was.clone() });
        edges.insert(was.id.clone(), Difference::of(Delta::Removed));
    }
    edges
}

/// The steps of a dynamic view: one is the same step if it says the same
/// between the same two, whatever its number. Those gone are said, not
/// drawn.
fn steps(before: &ComputedView, now: &ComputedView) -> (BTreeMap<String, Difference>, Vec<String>) {
    let mut edges = BTreeMap::new();
    let mut left: Vec<&ViewEdge> = before.edges.iter().collect();
    for step in &now.edges {
        let same = |was: &&ViewEdge| {
            (&was.source, &was.target, &was.title) == (&step.source, &step.target, &step.title)
        };
        match left.iter().position(same) {
            None => {
                edges.insert(step.id.clone(), Difference::of(Delta::Added));
            }
            Some(at) => {
                let what = line_changes(left.remove(at), step);
                if !what.is_empty() {
                    edges.insert(step.id.clone(), Difference { delta: Delta::Changed, what });
                }
            }
        }
    }
    let gone = left.iter().map(|was| {
        let between = format!("{} → {}", title(before, &was.source), title(before, &was.target));
        if was.title.is_empty() { between } else { format!("{between}: {}", was.title) }
    });
    (edges, gone.collect())
}

/// A view as it is `now` beside what it was `before`.
pub fn compare(before: &ComputedView, now: &ComputedView) -> Comparison {
    let mut view = now.clone();
    let nodes = boxes(before, now, &mut view);
    let (edges, gone_steps) =
        if now.kind.is_dynamic() { steps(before, now) } else { (lines(before, now, &mut view), Vec::new()) };
    Comparison { view, nodes, edges, gone_steps }
}

impl Diff {
    /// Unlike an ordinary baseline comparison, a proposal may define a
    /// view of its own. All of its participants and steps are additions.
    pub fn compare_view(&self, base: &Model, id: &str) -> Option<Comparison> {
        let now = self.model.compute_view(id)?;
        let before = base.compute_view(id).unwrap_or_else(|| ComputedView {
            nodes: Vec::new(),
            edges: Vec::new(),
            ..now.clone()
        });
        Some(compare(&before, &now))
    }
}

impl Model {
    /// A view of this model beside the same view of an earlier one.
    /// `None` if either has no such view: a view that is new differs in
    /// everything, which says nothing of it.
    pub fn compare_view(&self, before: &Model, id: &str) -> Option<Comparison> {
        Some(compare(&before.compute_view(id)?, &self.compute_view(id)?))
    }
}

#[cfg(test)]
#[path = "../tests/compare.rs"]
mod tests;
