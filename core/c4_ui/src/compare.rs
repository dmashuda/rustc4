//! A design beside the one last accepted, on the screen: what differs is
//! marked on the diagram ([`c4_layout::layout_compared`]), each view that
//! differs says so in the list, and the panel about a view, which
//! `changes` opens, lists what differs in it and can take the marks off. `accept` makes the design as it stands the one later
//! changes are shown against.
//!
//! The design that was accepted comes from whoever keeps it
//! ([`C4Ui::set_baseline`]), as sources, and is a model like any other.
//! Showing what differs needs nothing else. Accepting needs somewhere to
//! say so, and is offered only where a review is kept
//! ([`C4Ui::set_review`]).

use std::collections::BTreeMap;

use c4_layout::{Delta, Mark};
use c4_model::{Comparison, Model, Source, Workspace, plural};
use c4_review::{Change, Subject};

use crate::{C4Ui, Item, Screen, Section, Selection};

/// How a view differs from what it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewChange {
    /// It was not there.
    New,
    /// This many things in it differ.
    Changed(usize),
}

/// The design last accepted, and how the one showing differs from it.
#[derive(Default)]
pub(crate) struct Baseline {
    /// `None` until someone says what was accepted: then nothing is
    /// compared.
    accepted: Option<Model>,
    /// Compare this proposal with the current design. Keep the review
    /// baseline intact, including updates that arrive during a preview.
    pub(super) proposal: Option<String>,
    /// Whether what differs is left off the diagram for now.
    pub(super) hidden: bool,
    /// The views that differ, by id.
    views: BTreeMap<String, ViewChange>,
    /// The views that are gone, by their folders and titles: `Payments / Checkout`.
    gone: Vec<String>,
}

impl Baseline {
    pub(super) fn model<'a>(&self, ws: &'a Workspace) -> &'a Model {
        self.proposal.as_ref().and_then(|id| ws.diffs.get(id)).map_or(&ws.model, |d| &d.model)
    }

    fn before<'a>(&'a self, ws: &'a Workspace) -> Option<&'a Model> {
        if self.proposal.is_some() { Some(&ws.model) } else { self.accepted.as_ref() }
    }

    fn differs(&self) -> bool {
        !self.views.is_empty() || !self.gone.is_empty()
    }
}

/// Whether a box or line of a diagram is of the view as it is now: not
/// one put back to show that it is gone.
pub(crate) fn still_there(mark: &Option<Mark>) -> bool {
    mark.as_ref().is_none_or(|mark| mark.delta != Delta::Removed)
}

impl C4Ui {
    pub(super) fn model(&self) -> &Model {
        self.against.model(&self.workspace)
    }

    pub(super) fn preview(&mut self, id: Option<&str>) {
        if self.against.proposal.as_deref() == id {
            return;
        }
        let previous = self.where_listed();
        self.against.proposal = id.map(str::to_owned);
        self.against.hidden = false;
        self.selected = Selection::Nothing;
        self.refresh_model(previous);
    }

    pub(super) fn proposals(&self) -> Option<Section> {
        if self.workspace.diffs.is_empty() {
            return None;
        }
        let mut base = Item::new("base", "Current design");
        base.selected = self.against.proposal.is_none();
        let mut rows = vec![base];
        for (id, diff) in &self.workspace.diffs {
            let title = if diff.title.is_empty() { id } else { &diff.title };
            let description = diff.model.words(&diff.description);
            let mut item = Item::new(format!("diff.{id}"), title).hint(if description.is_empty() {
                format!("Compare {id} with the current design")
            } else {
                format!("{id} — {description}")
            });
            item.selected = self.against.proposal.as_ref() == Some(id);
            rows.push(item);
        }
        Some(Section { title: "Proposals".into(), rows })
    }

    /// The design last accepted, as its sources: from now on the screen
    /// shows what differs from it. Returns the screen.
    pub fn set_baseline(&mut self, sources: Vec<Source>) -> Screen {
        self.against.accepted = Some(c4_model::load(&sources).model);
        self.compare_all();
        self.layout();
        self.drop_stale_selection();
        self.screen()
    }

    /// After the model or the design accepted changed: which views differ.
    pub(crate) fn compare_all(&mut self) {
        let Some(before) = self.against.before(&self.workspace) else {
            self.against.views.clear();
            self.against.gone.clear();
            return;
        };
        let now = self.model();
        let mut views = BTreeMap::new();
        for view in &now.views {
            match now.compare_view(before, &view.id) {
                None => views.insert(view.id.clone(), ViewChange::New),
                Some(compared) if compared.count() > 0 => {
                    views.insert(view.id.clone(), ViewChange::Changed(compared.count()))
                }
                Some(_) => None,
            };
        }
        let gone = before.views.iter().filter(|v| now.view_def(&v.id).is_none());
        self.against.gone = gone.map(c4_model::View::named).collect();
        self.against.views = views;
        // The marks were taken off what differed then. With nothing
        // differing there is nothing to bring them back from, so whatever
        // differs next is marked.
        if !self.against.differs() {
            self.against.hidden = false;
        }
    }

    /// The view showing beside what it was, if it differs.
    fn difference(&self) -> Option<Comparison> {
        let compared = match &self.against.proposal {
            Some(id) => self.workspace.diffs.get(id)?.compare_view(&self.workspace.model, &self.view)?,
            None => self.model().compare_view(self.against.accepted.as_ref()?, &self.view)?,
        };
        (compared.count() > 0).then_some(compared)
    }

    /// The same, to draw: not while what differs is hidden.
    pub(crate) fn compared(&self) -> Option<Comparison> {
        if self.against.hidden { None } else { self.difference() }
    }

    /// Whether the view showing shows this as it is now: what is only put
    /// back to show that it is gone does not count, nor what is selected
    /// from a list and drawn elsewhere.
    pub(crate) fn shows(&self, on: &Subject) -> bool {
        let Some(diagram) = &self.diagram else { return false };
        match on {
            Subject::View => true,
            Subject::Node(id) => diagram.nodes.iter().any(|n| n.id == *id && still_there(&n.mark)),
            Subject::Edge(id) => diagram.edges.iter().any(|e| e.id == *id && still_there(&e.mark)),
        }
    }

    /// What of a tap is the comparison's.
    pub(crate) fn tap_compare(&mut self, id: &str) {
        match id {
            // The panel about the view, which lists what differs in it:
            // there with or without a review.
            "changes" if self.against.differs() => {
                self.selected =
                    if self.selected == Selection::View { Selection::Nothing } else { Selection::View };
            }
            "marks" => {
                self.against.hidden = !self.against.hidden;
                self.layout();
                self.drop_stale_selection();
            }
            // Where a review is kept, which is told of it; and with
            // nothing changed, there is nothing to accept.
            "accept"
                if self.against.proposal.is_none() && self.review.is_some() && self.against.differs() =>
            {
                self.against.accepted = Some(c4_model::load(&self.sources).model);
                // Naming the design that was looked at: whoever keeps the
                // review may by now have another.
                self.change(Change::Accept { design: c4_review::fingerprint(&self.sources) });
                self.compare_all();
                self.layout();
                self.drop_stale_selection();
            }
            _ => {}
        }
    }

    /// What a closed folder says of how the views in it differ: `new` if
    /// every one that differs is new, `changed` if another differs, and
    /// nothing if none does.
    pub(crate) fn views_change(&self, views: &[&c4_model::View]) -> &'static str {
        let differing: Vec<&ViewChange> =
            views.iter().filter_map(|v| self.against.views.get(&v.id)).collect();
        if differing.is_empty() {
            ""
        } else if differing.iter().all(|change| matches!(change, ViewChange::New)) {
            "new"
        } else {
            "changed"
        }
    }

    /// What a view's place in the list says of how it differs.
    pub(crate) fn view_change(&self, view: &str) -> &'static str {
        match self.against.views.get(view) {
            Some(ViewChange::New) => "new",
            Some(ViewChange::Changed(_)) => "changed",
            None => "",
        }
    }

    /// Whether the panel about the view has something to say of what
    /// differs, review or none.
    pub(crate) fn differs(&self) -> bool {
        self.against.differs()
    }

    /// In the panel about the view: takes the marks off the diagram, to
    /// see the design as it is, or puts them back.
    pub(crate) fn marks_item(&self) -> Option<Item> {
        self.against.differs().then(|| {
            Item::new("marks", if self.against.hidden { "Show the marks" } else { "Hide the marks" }).hint(
                if self.against.hidden && self.against.proposal.is_some() {
                    "Mark the proposed changes on the diagram"
                } else if self.against.hidden {
                    "Mark on the diagram what differs from the design you last accepted"
                } else {
                    "Show the diagram as it is, with nothing marked"
                },
            )
        })
    }

    /// Opens the list of what differs in the view showing: there while
    /// anything does, anywhere. `detail` is how much in this view.
    pub(crate) fn changes_item(&self) -> Option<Item> {
        let baseline = Some(&self.against).filter(|b| b.differs())?;
        let mut item = Item::new("changes", "Changes").hint(if baseline.proposal.is_some() {
            "Proposed changes in this view"
        } else {
            "What differs from the design you last accepted, in this view"
        });
        item.detail = match baseline.views.get(&self.view) {
            Some(ViewChange::Changed(count)) => count.to_string(),
            Some(ViewChange::New) => "new".to_string(),
            None => String::new(),
        };
        item.selected = self.selected == Selection::View;
        Some(item)
    }

    /// The button that accepts the design as it stands, where a review is
    /// kept; not enabled when it is as it was accepted.
    pub(crate) fn accept_item(&self) -> Option<Item> {
        if self.against.proposal.is_some() {
            return None;
        }
        self.review.as_ref()?;
        let baseline = Some(&self.against).filter(|b| b.accepted.is_some())?;
        let differing = baseline.views.len() + baseline.gone.len();
        let mut item = Item::new("accept", "Accept").hint(match differing {
            0 => "Nothing differs from the design you last accepted".to_string(),
            _ => format!(
                "Accept the design as it stands, with what differs in {}: what changes after is shown against it",
                plural(differing, "view", "views")
            ),
        });
        item.enabled = differing > 0;
        Some(item)
    }

    /// For the panel about a view: what differs in it, and the views that
    /// are gone.
    pub(crate) fn changed_sections(&self) -> Vec<Section> {
        let baseline = &self.against;
        let mut rows: Vec<Item> = Vec::new();
        if baseline.views.get(&self.view) == Some(&ViewChange::New) {
            rows.push(Item::new("", "This view").detail("new"));
        }
        if let Some(compared) = self.difference() {
            let title = |id: &str| -> String {
                compared.view.nodes.iter().find(|n| n.id == id).map_or(id, |n| &n.title).to_string()
            };
            // What can be shown is something to tap; what is gone is not.
            let tap = |on: Subject| if self.shows(&on) { on.id() } else { String::new() };
            for (id, difference) in &compared.nodes {
                let on = Subject::Node(id.clone());
                rows.push(Item::new(tap(on), title(id)).detail(difference.words()).hint(id));
            }
            for (id, difference) in &compared.edges {
                let ends = compared.view.edges.iter().find(|e| e.id == *id);
                let between =
                    ends.map_or(id.clone(), |e| format!("{} → {}", title(&e.source), title(&e.target)));
                rows.push(
                    Item::new(tap(Subject::Edge(id.clone())), between).detail(difference.words()).hint(id),
                );
            }
            rows.extend(compared.gone_steps.iter().map(|step| Item::new("", step).detail("removed")));
        }
        let mut sections = Vec::new();
        if !rows.is_empty() {
            sections.push(Section {
                title: if baseline.proposal.is_some() {
                    "Proposed changes"
                } else {
                    "Changed since accepted"
                }
                .into(),
                rows,
            });
        }
        if !baseline.gone.is_empty() {
            let rows = baseline.gone.iter().map(|title| Item::new("", title).detail("removed")).collect();
            sections.push(Section {
                title: if baseline.proposal.is_some() {
                    "Views removed by proposal"
                } else {
                    "Views removed since"
                }
                .into(),
                rows,
            });
        }
        sections
    }
}

#[cfg(test)]
#[path = "../tests/compare.rs"]
mod tests;
