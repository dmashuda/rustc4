//! A design beside the one last accepted, on the screen: what differs is
//! marked on the diagram ([`c4_layout::layout_compared`]), each view that
//! differs says so in the list, and the panel about a view lists what
//! differs in it. `accept` makes the design as it stands the one later
//! changes are shown against.
//!
//! The design that was accepted comes from whoever keeps it
//! ([`C4Ui::set_baseline`]), as sources, and is a model like any other.

use std::collections::BTreeMap;

use c4_layout::{Delta, Mark};
use c4_model::{Comparison, Source, Workspace, plural};
use c4_review::{Change, Subject};

use crate::{C4Ui, Item, Screen, Section};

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
    accepted: Option<Workspace>,
    /// Whether what differs is left off the diagram for now.
    hidden: bool,
    /// The views that differ, by id.
    views: BTreeMap<String, ViewChange>,
    /// The views that are gone, by title.
    gone: Vec<String>,
}

impl Baseline {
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
    /// The design last accepted, as its sources: from now on the screen
    /// shows what differs from it. Returns the screen.
    pub fn set_baseline(&mut self, sources: Vec<Source>) -> Screen {
        self.review.get_or_insert_default().against.accepted = Some(c4_model::load(&sources));
        self.compare_all();
        self.layout();
        self.drop_stale_selection();
        self.screen()
    }

    fn baseline(&self) -> Option<&Baseline> {
        self.review.as_ref().map(|r| &r.against)
    }

    /// After the model or the design accepted changed: which views differ.
    pub(crate) fn compare_all(&mut self) {
        let Some(reviewing) = &mut self.review else { return };
        let Some(accepted) = &reviewing.against.accepted else { return };
        let (now, before) = (&self.workspace.model, &accepted.model);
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
        reviewing.against.gone = gone.map(|v| v.title.clone()).collect();
        reviewing.against.views = views;
    }

    /// The view showing beside what it was, if it differs.
    fn difference(&self) -> Option<Comparison> {
        let accepted = self.baseline()?.accepted.as_ref()?;
        let compared = self.workspace.model.compare_view(&accepted.model, &self.view)?;
        (compared.count() > 0).then_some(compared)
    }

    /// The same, to draw: not while what differs is hidden.
    pub(crate) fn compared(&self) -> Option<Comparison> {
        if self.baseline()?.hidden { None } else { self.difference() }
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
        let Some(reviewing) = &mut self.review else { return };
        match id {
            "changes" => {
                reviewing.against.hidden = !reviewing.against.hidden;
                self.layout();
                self.drop_stale_selection();
            }
            // With nothing changed, there is nothing to accept.
            "accept" if reviewing.against.differs() => {
                reviewing.against.accepted = Some(c4_model::load(&self.sources));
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

    /// What a view's place in the list says of how it differs.
    pub(crate) fn view_change(&self, view: &str) -> &'static str {
        match self.baseline().and_then(|b| b.views.get(view)) {
            Some(ViewChange::New) => "new",
            Some(ViewChange::Changed(_)) => "changed",
            None => "",
        }
    }

    /// The switch for what differs on the diagram: there while anything
    /// does, anywhere. `detail` is how much in the view showing.
    pub(crate) fn changes_item(&self) -> Option<Item> {
        let baseline = self.baseline().filter(|b| b.differs())?;
        let mut item = Item::new("changes", "Changes").hint(if baseline.hidden {
            "Show what differs from the design you last accepted"
        } else {
            "Hide what differs from the design you last accepted"
        });
        item.detail = match baseline.views.get(&self.view) {
            Some(ViewChange::Changed(count)) => count.to_string(),
            Some(ViewChange::New) => "new".to_string(),
            None => String::new(),
        };
        item.selected = !baseline.hidden;
        Some(item)
    }

    /// The button that accepts the design as it stands; not enabled when
    /// it is as it was accepted.
    pub(crate) fn accept_item(&self) -> Option<Item> {
        let baseline = self.baseline().filter(|b| b.accepted.is_some())?;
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
        let Some(baseline) = self.baseline() else { return Vec::new() };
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
            sections.push(Section { title: "Changed since accepted".into(), rows });
        }
        if !baseline.gone.is_empty() {
            let rows = baseline.gone.iter().map(|title| Item::new("", title).detail("removed")).collect();
            sections.push(Section { title: "Views removed since".into(), rows });
        }
        sections
    }
}

#[cfg(test)]
#[path = "../tests/compare.rs"]
mod tests;
