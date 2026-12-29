//! Places to comment, for a host that keeps the comments itself.
//!
//! Where the viewer is shown inside something that has comments of its
//! own (pins, threads and somewhere to type, drawn by it), the viewer
//! draws none: it only says what a place is called and where it is. The
//! host asks [`C4Ui::spot`] what was tapped, keeps the comment under the
//! name it is given, asks [`C4Ui::place`] where each name is on the
//! diagram showing, and [`C4Ui::reveal`] to show what one is on.
//!
//! A name is a view and something in it ([`c4_review::Place`]), never a
//! position: it stays on its box however the diagram is laid out next.

use c4_layout::{Delta, Point};
use c4_review::{Place, Subject};
use serde::Serialize;

use crate::compare::still_there;
use crate::review::pin_point;
use crate::{C4Ui, Screen, Selection};

/// A place to comment, as a host is told of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spot {
    /// Its name: what to keep the comment under, and to ask
    /// [`C4Ui::place`] and [`C4Ui::reveal`] with.
    pub anchor: String,
    /// What it is, in a few words, for whoever reads the comment.
    pub label: String,
    /// More of that, for someone who will change the model for it.
    pub detail: String,
}

impl C4Ui {
    /// The place to comment that a tap on `id` means: the box or the line
    /// tapped, if the diagram showing draws it, and else the view as a
    /// whole. One that is only drawn to show it is gone can be commented
    /// on too. `None` when no view is showing.
    pub fn spot(&self, id: &str) -> Option<Spot> {
        let diagram = self.diagram.as_ref()?;
        let model = self.model();
        let view = model.view_def(&self.view)?;
        let tree = model.tree_of(&self.view);
        let gone = |delta: Option<Delta>| delta == Some(Delta::Removed);
        let described = match Subject::parse(id) {
            Some(Subject::Node(id)) => diagram.nodes.iter().find(|n| n.id == id).and_then(|node| {
                let removed = gone(node.mark.as_ref().map(|m| m.delta));
                // What is the model's, now or before: not the frame of a
                // view's `group`.
                let element = tree.element(&id);
                (element.is_some() || removed).then(|| {
                    let mut detail = format!("The {} {id}, as view {} shows it.", node.kind, view.id);
                    if let Some(element) = element {
                        detail.push_str(&format!(" Written at {}.", element.origin));
                    }
                    (Subject::Node(id.clone()), node.title.clone(), removed, detail)
                })
            }),
            Some(Subject::Edge(id)) => diagram.edges.iter().find(|e| e.id == id).map(|edge| {
                let title = |end: &str| -> String {
                    diagram.nodes.iter().find(|n| n.id == end).map_or(end, |n| &n.title).to_string()
                };
                let between = format!("{} → {}", title(&edge.source), title(&edge.target));
                let what = if view.kind.is_dynamic() { "step" } else { "line" };
                let detail = format!("The {what} {id} in view {}.", view.id);
                (Subject::Edge(id.clone()), between, gone(edge.mark.as_ref().map(|m| m.delta)), detail)
            }),
            _ => None,
        };
        let (on, label, detail) = match described {
            Some((on, called, false, detail)) => (on, format!("{called} · {}", view.named()), detail),
            Some((on, called, true, detail)) => (
                on,
                format!("{called} (removed) · {}", view.named()),
                if self.against.proposal.is_some() {
                    format!("{detail} This proposal removes it.")
                } else {
                    format!("{detail} It has been removed since the design was last accepted.")
                },
            ),
            None => (
                Subject::View,
                format!("{} (the whole view)", view.named()),
                format!("View {} as a whole.", view.id),
            ),
        };
        let proposal = self.against.proposal.clone();
        let label = proposal.as_ref().map_or_else(|| label.clone(), |id| format!("{label} · proposal {id}"));
        Some(Spot { anchor: Place { proposal, view: view.id.clone(), on }.name(), label, detail })
    }

    /// Where a comment kept under this name belongs on the diagram
    /// showing, in its coordinates: the corner of its box, the middle of
    /// its line, the diagram's own corner for the view as a whole. `None`
    /// for one in another view, on something no longer drawn, or under a
    /// name that is not one of these.
    pub fn place(&self, anchor: &str) -> Option<Point> {
        let place = Place::parse(anchor)
            .filter(|place| place.proposal == self.against.proposal && place.view == self.view)?;
        let diagram = self.diagram.as_ref()?;
        match place.on {
            Subject::View => Some(Point { x: 0.0, y: 0.0 }),
            on => pin_point(diagram, &on).map(|(x, y)| Point { x, y }),
        }
    }

    /// Shows what a comment kept under this name is on: its view, with
    /// its box or line selected if it is still there. An unknown name
    /// changes nothing.
    pub fn reveal(&mut self, anchor: &str) -> Screen {
        let Some(place) = Place::parse(anchor) else { return self.screen() };
        let model = match &place.proposal {
            Some(id) => self.workspace.diffs.get(id).map(|d| &d.model),
            None => Some(&self.workspace.model),
        };
        if model.and_then(|m| m.view_def(&place.view)).is_none() {
            return self.screen();
        }
        self.preview(place.proposal.as_deref());
        self.show(&place.view);
        if self.view == place.view {
            let tree = self.model().tree_of(&self.view);
            let line = |id: &str| {
                let there = |e: &c4_layout::Edge| e.id == id && still_there(&e.mark);
                self.diagram.as_ref().is_some_and(|d| d.edges.iter().any(there))
            };
            self.selected = match place.on {
                Subject::Node(id) if tree.element(&id).is_some() => Selection::Node(id),
                Subject::Edge(id) if line(&id) => Selection::Edge(id),
                _ => Selection::Nothing,
            };
        }
        self.screen()
    }
}

#[cfg(test)]
#[path = "../tests/spot.rs"]
mod tests;
