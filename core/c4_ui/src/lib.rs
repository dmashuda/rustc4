//! The viewer as a state machine: sources in, a [`Screen`] out, taps back.
//!
//! A front end draws the screen (a list of views, the diagram, a panel about
//! whatever is selected, the problems found in the source) and reports two
//! things: [`C4Ui::tap`] with the id of what the user activated, and
//! [`C4Ui::set_source`] when the source is edited. It holds no text of its
//! own and decides nothing: which view is showing, what a click on a box
//! does and what the panel says are all here.
//!
//! Ids are stable and readable, because tests address things by them:
//!
//! | id | what a tap does |
//! | --- | --- |
//! | `view.<view>` | shows that view |
//! | `folder.<path>` | opens or closes that folder of views (`Payments/Cards`) |
//! | `node.<element>` | selects the element (in a diagram or a list) |
//! | `node.<node>` | in a deployment view, selects the deployment node or instance |
//! | `node.@group<n>` | the frame of a view's `group`: nothing |
//! | `open.<element>` | goes to the closer view of that element |
//! | `open.<source>-><target>` | goes to the view a line's `navigateTo` names (use the line's full id, including any suffix) |
//! | `edge.<source>-><target>` | selects the line between two elements |
//! | `edge.<source>-><target>#<relationship>` | selects an individual line drawn with `multiple true` |
//! | `edge.<source>-><target>#<step>` | selects a step of a dynamic view |
//! | `canvas` | selects nothing |
//! | `back` | returns to the view before this one |
//! | `legend` | takes the legend over the diagram away, or brings it back |
//! | `details.close` | closes the panel |
//! | `file.<n>` | shows that source file in the editor |
//! | `file.add` | adds an empty source file and shows it |
//! | `file.remove` | removes the source file showing, if it is not the only one |
//!
//! Where a design is being reviewed ([`C4Ui::set_review`]), also:
//!
//! | id | what a tap does |
//! | --- | --- |
//! | `review` | shows what is said about the view as a whole, and where the rest is; again, hides it |
//! | `thread.<n>` | goes to what that thread is on: its view, with the box or line selected |
//! | `resolve.<n>` | settles a thread: it leaves the diagram and is kept |
//! | `reopen.<n>` | opens a resolved thread again |
//! | `resolved` | shows the resolved threads of what is selected, or hides them |
//! | `discard.<n>` | takes back what was written in a thread and not sent |
//! | `send` | sends everything written and not sent to the agent |
//! | `diff.<name>`, `base` | preview one proposal against the current design, or leave the preview |
//! | `changes` | shows what differs from the design last accepted in the view showing; again, hides it |
//! | `marks` | takes the marks of what differs off the diagram, or puts them back |
//! | `accept` | accepts the design as it stands: what changes after is shown against it |
//! | `notice.close` | takes away the notice that something was not kept |
//!
//! and [`C4Ui::say`] takes what was typed, with the id of where:
//!
//! | id | what saying something there does |
//! | --- | --- |
//! | `comment` | starts a thread on what is selected |
//! | `reply.<n>` | adds to a thread |

mod compare;
mod folders;
mod review;
mod spot;
mod text;

use std::collections::BTreeSet;

use c4_layout::Diagram;
use c4_model::{Severity, Source, Text, TreeKind, Workspace, plural};
use serde::Serialize;

pub use c4_review::Author;
pub use folders::Folder;
pub use review::{Compose, Conversation, Discussion, Pin, Said};
pub use spot::Spot;
pub use text::{Block, Span};

/// What is selected: a box or a line of the diagram showing, by its id
/// there, or in a review the view as a whole.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Selection {
    Nothing,
    Node(String),
    Edge(String),
    View,
}

impl Selection {
    /// As a tap reported it; empty for nothing.
    fn id(&self) -> String {
        match self {
            Selection::Nothing => String::new(),
            Selection::Node(fqn) => format!("node.{fqn}"),
            Selection::Edge(id) => format!("edge.{id}"),
            Selection::View => "review".to_string(),
        }
    }
}

/// A box of a diagram and whatever it is drawn inside, the nearest first.
fn with_around<'a>(diagram: &'a Diagram, id: &'a str) -> impl Iterator<Item = &'a str> {
    std::iter::successors(Some(id), |at| {
        diagram.nodes.iter().find(|n| n.id == *at).and_then(|n| n.parent.as_deref())
    })
}

/// Something to tap. `hint` says what it does, for a tooltip or a screen
/// reader, when `text` alone does not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub id: String,
    pub text: String,
    /// A second, quieter line.
    pub detail: String,
    pub hint: String,
    pub selected: bool,
    pub enabled: bool,
}

impl Item {
    fn new(id: impl Into<String>, text: impl Into<String>) -> Item {
        Item {
            id: id.into(),
            text: text.into(),
            detail: String::new(),
            hint: String::new(),
            selected: false,
            enabled: true,
        }
    }

    fn detail(mut self, detail: impl Into<String>) -> Item {
        self.detail = detail.into();
        self
    }

    fn hint(mut self, hint: impl Into<String>) -> Item {
        self.hint = hint.into();
        self
    }
}

/// A titled list in the details panel. Rows with an empty id are not
/// tappable.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Link {
    pub url: String,
    pub text: String,
}

impl Link {
    /// A link says its title, or where it goes if it has none.
    fn new(url: &str, title: &str) -> Link {
        Link { url: url.to_string(), text: if title.is_empty() { url } else { title }.to_string() }
    }
}

/// A tag, and the colors it is shown in: those of the color its
/// specification gives it, or empty for the page's own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tag {
    pub name: String,
    pub fill: String,
    pub text: String,
}

impl Tag {
    fn of(model: &c4_model::Model, name: &str) -> Tag {
        let (fill, text) = match model.tag_colors.get(name) {
            Some(color) => {
                let swatch = c4_layout::theme::element(color, &model.colors);
                (c4_layout::theme::paint(color, &model.colors), swatch.text)
            }
            None => (String::new(), String::new()),
        };
        Tag { name: name.to_string(), fill, text }
    }
}

/// The panel about what is selected.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Details {
    pub title: String,
    /// What it is: `service · shop.api`.
    pub subtitle: String,
    pub technology: String,
    /// What is said of it at length: blocks of text, one under another.
    pub description: Vec<Block>,
    pub tags: Vec<Tag>,
    pub links: Vec<Link>,
    /// What can be done from here: open the closer view.
    pub actions: Vec<Item>,
    pub sections: Vec<Section>,
    /// What is said about it in the review; `None` when there is none.
    pub discussion: Option<Discussion>,
    pub close: Item,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem {
    pub file: String,
    pub line: u32,
    pub col: u32,
    /// `true`: the model is missing something. `false`: a warning.
    pub error: bool,
    pub text: String,
}

/// The source, where it can be edited.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Editor {
    pub title: String,
    /// One per source file; the selected one is in `text`.
    pub files: Vec<Item>,
    /// Adds a file: a model may be split over several, a specification in
    /// one and the model in another, as LikeC4 projects usually are.
    pub add: Item,
    /// Removes the file showing; `None` when it is the only one.
    pub remove: Option<Item>,
    /// The index to pass to [`C4Ui::set_source`].
    pub file: u32,
    pub text: String,
}

/// What an export button makes; how is the platform's business (a download,
/// a share sheet, a save panel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ExportKind {
    Svg,
    Png,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub kind: ExportKind,
    pub text: String,
    pub hint: String,
    /// A name for the file, without a folder: `shop.svg`.
    pub file_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    /// The showing view's title.
    pub title: String,
    pub description: String,
    /// Where more about the showing view is: its `link`s.
    pub links: Vec<Link>,
    /// The showing view's id, for a front end that keeps it somewhere (a
    /// URL): pass it back as `view.<id>` to return here.
    pub view: String,
    /// The heading over the list of views.
    pub views_title: String,
    /// Current design and named proposals, if any.
    pub proposals: Option<Section>,
    /// The folders of views at the top of the list, to draw before `views`.
    pub folders: Vec<Folder>,
    /// The views in no folder.
    pub views: Vec<Item>,
    /// To the view before this one; `None` when there is none.
    pub back: Option<Item>,
    /// Shows or hides the legend; `selected` while it shows. `None` when
    /// the view has nothing a legend would explain.
    pub legend: Option<Item>,
    /// The diagram to draw, also available as [`C4Ui::diagram`] and left out
    /// of the JSON (the web draws the SVG instead).
    #[serde(skip)]
    pub diagram: Option<Diagram>,
    /// What to say where the diagram would be, when there is none.
    pub empty: String,
    /// The id of the selected node or edge, as a tap reported it.
    pub selected: String,
    /// With something selected: the ids (as taps report them) of it and of
    /// everything it touches, the lines to and from it and what is at their
    /// other ends. Draw the rest of the diagram faded, so one element's
    /// connections can be read out of a crowded view. Empty: fade nothing.
    pub related: Vec<String>,
    /// Where comments are, over the diagram. Empty unless it is being
    /// reviewed.
    pub pins: Vec<Pin>,
    /// Opens what is said about the view as a whole; `detail` is how many
    /// threads are open anywhere. `None` unless it is being reviewed.
    pub review: Option<Item>,
    /// Sends what the reviewer has written to the agent; `detail` is how
    /// many things, and it is not enabled when there are none. `None`
    /// unless it is being reviewed.
    pub send: Option<Item>,
    /// Opens the panel about the view, which lists what differs from the
    /// design last accepted; `selected` while it shows, and `detail` is
    /// how much differs in this view. `None` when nothing differs
    /// anywhere.
    pub changes: Option<Item>,
    /// Accepts the design as it stands; not enabled when it is as it was
    /// accepted. `None` unless there is a design to compare with.
    pub accept: Option<Item>,
    /// Something to tell the reviewer over everything else: what they did
    /// was not kept, and why. Tapping it takes it away. `None` for
    /// nothing.
    pub notice: Option<Item>,
    pub details: Option<Details>,
    pub exports: Vec<Export>,
    pub problems_title: String,
    pub problems: Vec<Problem>,
    pub editor: Option<Editor>,
    /// One line about the whole model.
    pub status: String,
    pub controls: Controls,
}

/// Names for what a front end does by itself to the drawing: it knows how
/// to zoom, but not what to call it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Controls {
    pub zoom_in: String,
    pub zoom_out: String,
    pub fit: String,
}

pub struct C4Ui {
    sources: Vec<Source>,
    workspace: Workspace,
    editable: bool,
    view: String,
    /// The folders of views open in the list, by their ids.
    open: BTreeSet<String>,
    /// Of `open`, those opened only because the view showing is in them:
    /// closed again when it leaves them, its title edited.
    opened_for_view: BTreeSet<String>,
    /// Views shown before this one, most recent last.
    history: Vec<String>,
    selected: Selection,
    file: usize,
    diagram: Option<Diagram>,
    /// Whether the legend is wanted, and whether this view would have one.
    legend: bool,
    has_legend: bool,
    /// The review of the design; `None` when nobody is reviewing it here.
    review: Option<review::Reviewing>,
    /// The design last accepted, to show what differs from it.
    against: compare::Baseline,
}

impl C4Ui {
    /// `editable`: whether the screen offers the source for editing (a
    /// playground) or only shows what it describes (a published site).
    pub fn new(sources: Vec<Source>, editable: bool) -> C4Ui {
        let mut ui = C4Ui {
            sources,
            workspace: Workspace::default(),
            editable,
            view: String::new(),
            open: BTreeSet::new(),
            opened_for_view: BTreeSet::new(),
            history: Vec::new(),
            selected: Selection::Nothing,
            file: 0,
            diagram: None,
            legend: true,
            has_legend: false,
            review: None,
            against: compare::Baseline::default(),
        };
        ui.reload();
        ui
    }

    /// Reads the sources again and keeps as much of what was showing as
    /// still exists.
    fn reload(&mut self) {
        // Where the view showing is listed, to open its folders if that changes.
        let where_it_was = self.where_listed();
        self.workspace = c4_model::load(&self.sources);
        if self.against.proposal.as_ref().is_some_and(|id| !self.workspace.diffs.contains_key(id)) {
            self.against.proposal = None;
            self.against.hidden = false;
        }
        self.refresh_model(where_it_was);
    }

    fn refresh_model(&mut self, where_it_was: Option<(String, Vec<String>)>) {
        let model = self.against.model(&self.workspace);
        self.history.retain(|id| model.view_def(id).is_some());
        if model.view_def(&self.view).is_none() {
            self.view = self
                .history
                .pop()
                .or_else(|| model.view_def("index").map(|v| v.id.clone()))
                .or_else(|| model.views.first().map(|v| v.id.clone()))
                .unwrap_or_default();
        }
        if self.where_listed() != where_it_was {
            let left = where_it_was.map(|(_, folder)| folder).unwrap_or_default();
            self.follow_view_moved(&left);
        }
        self.compare_all();
        self.layout();
        self.drop_stale_selection();
        self.review_changed();
    }

    fn layout(&mut self) {
        let model = self.against.model(&self.workspace);
        let view = model.compute_view(&self.view);
        self.has_legend = view.as_ref().is_some_and(c4_layout::has_legend);
        let options = c4_layout::Options { legend: self.legend, background: None };
        // Beside what it was, where it is being compared and differs.
        self.diagram = match self.compared() {
            Some(compared) => Some(c4_layout::layout_compared(&compared, &model.colors, options)),
            None => view.map(|view| c4_layout::layout_with(&view, &model.colors, options)),
        };
    }

    fn drop_stale_selection(&mut self) {
        let model = self.model().tree_of(&self.view);
        let still_there = match &self.selected {
            Selection::Node(fqn) => model.element(fqn).is_some(),
            Selection::Edge(id) => self.diagram.as_ref().is_some_and(|d| d.edges.iter().any(|e| e.id == *id)),
            // The panel about the view: of its review, or of what differs.
            Selection::View => self.review.is_some() || self.differs(),
            Selection::Nothing => false,
        };
        if !still_there {
            self.selected = Selection::Nothing;
        }
    }

    fn show(&mut self, view: &str) {
        if self.model().view_def(view).is_none() || view == self.view {
            return;
        }
        if !self.view.is_empty() {
            self.history.push(std::mem::take(&mut self.view));
            // Far enough back for anyone; not forever.
            if self.history.len() > 50 {
                self.history.remove(0);
            }
        }
        self.view = view.to_string();
        self.list_view_showing();
        self.layout();
        // An element stays selected if the new view shows it too.
        let keeps = match &self.selected {
            Selection::Node(fqn) => {
                self.diagram.as_ref().is_some_and(|d| d.nodes.iter().any(|n| n.id == *fqn))
            }
            // What is said about a view, about the next one.
            Selection::View => true,
            Selection::Edge(_) | Selection::Nothing => false,
        };
        if !keeps {
            self.selected = Selection::Nothing;
        }
    }

    /// The diagram showing, laid out.
    pub fn diagram(&self) -> Option<&Diagram> {
        self.diagram.as_ref()
    }

    /// Any view's diagram, for exporting more than the one showing.
    pub fn diagram_of(&self, view: &str) -> Option<Diagram> {
        let model = self.model();
        let options = c4_layout::Options { legend: self.legend, background: None };
        model.compute_view(view).map(|v| c4_layout::layout_with(&v, &model.colors, options))
    }

    /// The sources as they stand, edits and all: for a front end that keeps
    /// them between visits.
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    pub fn view_ids(&self) -> Vec<String> {
        self.model().views.iter().map(|v| v.id.clone()).collect()
    }

    /// The user activated the thing with this id. Unknown ids do nothing:
    /// a front end may be a version behind.
    pub fn tap(&mut self, id: &str) -> Screen {
        match id.split_once('.') {
            Some(("diff", id)) if self.workspace.diffs.contains_key(id) => self.preview(Some(id)),
            None if id == "base" => self.preview(None),
            Some(("view", view)) => self.show(view),
            Some(("folder", folder)) => self.tap_folder(folder),
            Some(("node", fqn)) => {
                if self.model().tree_of(&self.view).element(fqn).is_some() {
                    self.selected = Selection::Node(fqn.to_string());
                }
            }
            Some(("open", fqn)) => {
                // A box, or a line: no element's name has an arrow in it.
                let target = self.diagram.as_ref().and_then(|d| {
                    let node = d.nodes.iter().find(|n| n.id == fqn).map(|n| &n.navigate_to);
                    let edge = || d.edges.iter().find(|e| e.id == fqn).map(|e| &e.navigate_to);
                    node.or_else(edge)?.clone()
                });
                if let Some(view) = target {
                    self.show(&view);
                }
            }
            Some(("edge", edge)) => {
                // One of the view as it is: not one put back to show it is gone.
                let there = |e: &c4_layout::Edge| e.id == edge && compare::still_there(&e.mark);
                if self.diagram.as_ref().is_some_and(|d| d.edges.iter().any(there)) {
                    self.selected = Selection::Edge(edge.to_string());
                }
            }
            Some(("details", "close")) => self.selected = Selection::Nothing,
            None if id == "legend" => {
                self.legend = !self.legend;
                self.layout();
            }
            Some(("file", "add")) if self.editable => {
                let taken = |name: &str| self.sources.iter().any(|s| s.name == name);
                let name = (self.sources.len() + 1..).map(|n| format!("file-{n}.c4")).find(|n| !taken(n));
                self.sources.push(Source { name: name.expect("a name not taken"), text: String::new() });
                self.file = self.sources.len() - 1;
                self.reload();
            }
            Some(("file", "remove")) if self.editable && self.sources.len() > 1 => {
                self.sources.remove(self.file);
                self.file = self.file.min(self.sources.len() - 1);
                self.reload();
            }
            Some(("file", n)) => {
                if let Some(n) = n.parse::<usize>().ok().filter(|&n| n < self.sources.len()) {
                    self.file = n;
                }
            }
            None if id == "canvas" => self.selected = Selection::Nothing,
            None if id == "back" => {
                if let Some(view) = self.history.pop() {
                    self.view = view;
                    self.list_view_showing();
                    self.layout();
                    self.drop_stale_selection();
                }
            }
            _ => {
                self.tap_compare(id);
                self.tap_review(id);
            }
        }
        self.screen()
    }

    /// The text of source file `file` changed.
    pub fn set_source(&mut self, file: usize, text: &str) -> Screen {
        if let Some(source) = self.sources.get_mut(file)
            && source.text != text
        {
            source.text = text.to_string();
            self.reload();
        }
        self.screen()
    }

    /// Other sources altogether: another model was opened, or the files of
    /// this one changed on disk. As with an edit, what was showing stays if
    /// it still exists.
    pub fn set_sources(&mut self, sources: Vec<Source>, editable: bool) -> Screen {
        let same = self.editable == editable
            && self.sources.len() == sources.len()
            && self.sources.iter().zip(&sources).all(|(a, b)| a.name == b.name && a.text == b.text);
        if !same {
            self.sources = sources;
            self.editable = editable;
            self.file = self.file.min(self.sources.len().saturating_sub(1));
            self.reload();
        }
        self.screen()
    }

    /// A view in the list.
    fn view_item(&self, view: &c4_model::View) -> Item {
        let mut item = Item::new(format!("view.{}", view.id), &view.title)
            .hint(self.model().words(&view.description))
            .detail(self.view_change(&view.id));
        item.selected = view.id == self.view;
        item
    }

    pub fn screen(&self) -> Screen {
        let model = self.model();
        let showing = model.view_def(&self.view);
        let (folders, views) = self.listed();
        let back = self
            .history
            .last()
            .and_then(|id| model.view_def(id))
            .map(|v| Item::new("back", "Back").hint(format!("Back to {}", v.named())));
        let errors = self.workspace.errors().count();
        Screen {
            title: showing.map(|v| v.title.clone()).unwrap_or_default(),
            description: showing.map(|v| model.words(&v.description)).unwrap_or_default(),
            links: showing
                .map(|v| v.links.iter().map(|(url, title)| Link::new(url, title)).collect())
                .unwrap_or_default(),
            view: self.view.clone(),
            views_title: "Views".into(),
            proposals: self.proposals(),
            folders,
            views,
            back,
            legend: self.legend_item(),
            diagram: self.diagram.clone(),
            empty: self.empty(errors),
            selected: self.selected.id(),
            related: self.related(),
            pins: self.pins(),
            review: self.review_item(),
            send: self.send_item(),
            changes: self.changes_item(),
            accept: self.accept_item(),
            notice: self.notice_item(),
            details: self.details(),
            exports: self.exports(),
            problems_title: if self.workspace.diagnostics.is_empty() {
                String::new()
            } else {
                plural(self.workspace.diagnostics.len(), "problem", "problems")
            },
            problems: self
                .workspace
                .diagnostics
                .iter()
                .map(|d| Problem {
                    file: d.file.clone(),
                    line: d.line,
                    col: d.col,
                    error: d.severity == Severity::Error,
                    text: d.message.clone(),
                })
                .collect(),
            editor: self.editor(),
            status: self.status(errors),
            controls: Controls {
                zoom_in: "Zoom in".into(),
                zoom_out: "Zoom out".into(),
                fit: "Fit to window".into(),
            },
        }
    }

    /// How big the model is, or how much is wrong with it.
    fn status(&self, errors: usize) -> String {
        let model = self.model();
        if errors > 0 { plural(errors, "problem", "problems") } else { model.counts().join(" · ") }
    }

    /// What to say where the diagram would be, when there is none or it
    /// is empty.
    fn empty(&self, errors: usize) -> String {
        let showing = self.model().view_def(&self.view);
        // A generated landscape already includes everything. If it is
        // empty, suggest adding model elements or repairing the source.
        let landscape = showing.is_some_and(|v| v.origin.is_none() && v.id == "index");
        match self.diagram.as_ref().filter(|d| !landscape || !d.nodes.is_empty()) {
            Some(d) if d.nodes.is_empty() => "This view includes nothing yet. Add a line like: include *".to_string(),
            Some(_) => String::new(),
            None if errors > 0 => "Nothing to draw until the problems in the source are fixed.".to_string(),
            // Nothing was given and nothing can be typed: a viewer waiting
            // to be shown a model.
            None if !self.editable && self.sources.is_empty() => {
                "No model is open. Open a .c4 file, or a folder of them: this follows it as it is edited."
                    .to_string()
            }
            None => "Nothing to draw yet. Describe a model: specification { element system } model { a = system 'A' }".to_string(),
        }
    }

    /// The files the diagram can be saved as.
    fn exports(&self) -> Vec<Export> {
        match &self.diagram {
            Some(d) if !d.nodes.is_empty() => vec![
                Export {
                    kind: ExportKind::Svg,
                    text: "SVG".into(),
                    hint: "Save this diagram as an SVG image".into(),
                    file_name: format!("{}.svg", d.id),
                },
                Export {
                    kind: ExportKind::Png,
                    text: "PNG".into(),
                    hint: "Save this diagram as a PNG image".into(),
                    file_name: format!("{}.png", d.id),
                },
            ],
            _ => Vec::new(),
        }
    }

    /// The source, where it can be edited.
    fn editor(&self) -> Option<Editor> {
        self.editable.then(|| Editor {
            title: "Source".into(),
            files: self
                .sources
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let mut item = Item::new(format!("file.{i}"), &s.name);
                    item.selected = i == self.file;
                    item
                })
                .collect(),
            add: Item::new("file.add", "+").hint("Add a source file"),
            remove: (self.sources.len() > 1).then(|| {
                let name = self.sources.get(self.file).map(|s| s.name.as_str()).unwrap_or_default();
                Item::new("file.remove", "Remove").hint(format!("Remove {name}"))
            }),
            file: self.file as u32,
            text: self.sources.get(self.file).map(|s| s.text.clone()).unwrap_or_default(),
        })
    }

    /// The switch for the legend, if the view has one.
    fn legend_item(&self) -> Option<Item> {
        self.has_legend.then(|| {
            let mut item = Item::new("legend", "Legend").hint(if self.legend {
                "Hide what the shapes and lines mean"
            } else {
                "Show what the shapes and lines mean"
            });
            item.selected = self.legend;
            item
        })
    }

    fn related(&self) -> Vec<String> {
        let Some(diagram) = &self.diagram else { return Vec::new() };
        let mut out = Vec::new();
        match &self.selected {
            Selection::Node(fqn) => {
                // The element, and whatever is drawn inside it: what it is
                // around, which a name does not say (a view's `group` is
                // around things it shares no name with).
                let inside = |id: &str| with_around(diagram, id).any(|at| at == fqn);
                if !diagram.nodes.iter().any(|n| n.id == *fqn) {
                    return out;
                }
                let mut nodes: Vec<&str> =
                    diagram.nodes.iter().map(|n| n.id.as_str()).filter(|id| inside(id)).collect();
                for edge in &diagram.edges {
                    let (from, to) = (inside(&edge.source), inside(&edge.target));
                    if from || to {
                        out.push(format!("edge.{}", edge.id));
                        nodes.push(if from { &edge.target } else { &edge.source });
                        if from && to {
                            nodes.push(&edge.source);
                        }
                    }
                }
                // What holds any of them, so a group is not faded over
                // a member that is not: what it is in, and the frame of
                // a view's `group` around that.
                for node in &diagram.nodes {
                    if nodes.iter().any(|id| with_around(diagram, id).any(|at| at == node.id)) {
                        out.push(format!("node.{}", node.id));
                    }
                }
            }
            Selection::Edge(id) => {
                if let Some(edge) = diagram.edges.iter().find(|e| e.id == *id) {
                    out.push(format!("edge.{}", edge.id));
                    for node in &diagram.nodes {
                        // An end, or anything around it: a view's
                        // `group` too.
                        let holds = |end: &str| with_around(diagram, end).any(|at| at == node.id);
                        if holds(&edge.source) || holds(&edge.target) {
                            out.push(format!("node.{}", node.id));
                        }
                    }
                }
            }
            Selection::View | Selection::Nothing => {}
        }
        out
    }

    /// The panel about what is selected, with what is said about it.
    fn details(&self) -> Option<Details> {
        let mut details = self.described()?;
        details.discussion = self.discussion();
        Some(details)
    }

    /// What is known of what is selected.
    fn described(&self) -> Option<Details> {
        match &self.selected {
            Selection::Node(fqn) => self.node_details(fqn),
            Selection::Edge(id) => self.edge_details(id),
            Selection::View => self.view_details(),
            Selection::Nothing => None,
        }
    }

    /// Reads a text for the panel, in the view showing.
    fn reader(&self) -> text::Reader<'_> {
        let model = self.model();
        text::Reader { model, tree: model.view_def(&self.view).map_or(TreeKind::Logical, |v| v.kind.tree()) }
    }

    fn add_notes(&self, blocks: &mut Vec<Block>, notes: &Text) {
        if !notes.is_empty() {
            blocks.push(Block::Heading { level: 3, spans: vec![Span::Text { text: "Notes".into() }] });
            blocks.extend(self.reader().blocks(notes));
        }
    }

    /// What is known of a box: what it is, what it uses and is used by,
    /// what is in it and where else it is shown.
    fn node_details(&self, fqn: &str) -> Option<Details> {
        let whole = self.model();
        // What is showing is of the deployment model in a deployment
        // view, of the elements in any other.
        let model = whole.tree_of(&self.view);
        let tree = whole.view_def(&self.view).map_or(TreeKind::Logical, |v| v.kind.tree());
        let index = model.index_of(fqn)?;
        let el = &model.elements[index];
        let mut actions = Vec::new();
        let here = self.diagram.as_ref().and_then(|d| d.nodes.iter().find(|n| n.id == fqn));
        if let Some(view) = here.and_then(|n| n.navigate_to.as_deref()).and_then(|id| whole.view_def(id)) {
            actions.push(
                Item::new(format!("open.{fqn}"), format!("Open “{}”", view.named()))
                    .hint("A closer view of this element"),
            );
        }
        let mut sections = Vec::new();
        let (outgoing, incoming) = uses(whole, model, index);
        if !outgoing.is_empty() {
            sections.push(Section { title: "Uses".into(), rows: outgoing });
        }
        if !incoming.is_empty() {
            sections.push(Section { title: "Used by".into(), rows: incoming });
        }
        if !el.children.is_empty() {
            let rows = el
                .children
                .iter()
                .map(|&c| {
                    let child = &model.elements[c];
                    Item::new(format!("node.{}", child.fqn), &child.title)
                        .detail(&child.kind)
                        .hint(&child.fqn)
                })
                .collect();
            sections.push(Section { title: "Contains".into(), rows });
        }
        let in_views: Vec<Item> = whole
            .views_showing(tree, fqn)
            .into_iter()
            .filter(|v| v.id != self.view)
            .map(|v| {
                Item::new(format!("view.{}", v.id), &v.title)
                    .detail(v.folder.join(" / "))
                    .hint(whole.words(&v.description))
            })
            .collect();
        if !in_views.is_empty() {
            sections.push(Section { title: "Also in".into(), rows: in_views });
        }
        if !el.metadata.is_empty() {
            sections.push(metadata_section(&el.metadata));
        }
        let mut description = self.reader().blocks(el.description_or_summary());
        if let Some(node) = here {
            self.add_notes(&mut description, &node.notes);
        }
        Some(Details {
            title: el.title.clone(),
            subtitle: match el.instance_of {
                Some(of) => {
                    format!("{} · {} · instance of {}", el.kind, el.fqn, whole.elements[of].fqn)
                }
                None => format!("{} · {}", el.kind, el.fqn),
            },
            technology: el.technology.clone(),
            description,
            tags: el.tags.iter().map(|t| Tag::of(whole, t)).collect(),
            links: el.links.iter().map(|(url, title)| Link::new(url, title)).collect(),
            actions,
            sections,
            discussion: None,
            close: Item::new("details.close", "Close"),
        })
    }

    /// What is known of a line: the relationships it stands for, or the
    /// step it is.
    fn edge_details(&self, id: &str) -> Option<Details> {
        let whole = self.model();
        // What is showing is of the deployment model in a deployment
        // view, of the elements in any other.
        let model = whole.tree_of(&self.view);
        let view = match self.compared() {
            Some(comparison) => comparison.view,
            None => whole.compute_view(&self.view)?,
        };
        let edge = view.edges.iter().find(|e| e.id == id)?;
        let (source, target) = (model.element(&edge.source)?, model.element(&edge.target)?);
        let rows = edge
            .relations
            .iter()
            .map(|&r| {
                let rel = &model.relations[r];
                let (from, to) = (&model.elements[rel.source], &model.elements[rel.target]);
                let text = if rel.title.is_empty() { "(untitled)".to_string() } else { rel.title.clone() };
                let mut detail = match whole.deployed_ends(rel) {
                    Some((a, b)) => format!("{a} → {b}"),
                    None => format!("{} → {}", from.title, to.title),
                };
                if !rel.technology.is_empty() {
                    detail = format!("{detail} · {}", rel.technology);
                }
                let row = Item::new("", text).detail(detail);
                if edge.relations.len() == 1 && edge.description == rel.description {
                    row
                } else {
                    row.hint(whole.words(&rel.description))
                }
            })
            .collect::<Vec<_>>();
        let ends = vec![
            Item::new(format!("node.{}", source.fqn), &source.title).detail(&source.kind).hint(&source.fqn),
            Item::new(format!("node.{}", target.fqn), &target.title).detail(&target.kind).hint(&target.fqn),
        ];
        // A step says what happens; the relationships it rides on
        // are in the model, if anyone wrote them.
        let (subtitle, mut description) = if edge.step.is_empty() {
            (plural(rows.len(), "relationship", "relationships"), self.reader().blocks(&edge.description))
        } else {
            let mut said = self.reader().blocks(&Text::plain(&edge.title));
            said.extend(self.reader().blocks(&edge.description));
            (format!("Step {}", edge.step), said)
        };
        self.add_notes(&mut description, &edge.notes);
        // Every link of every relationship the line stands for, once.
        let mut links: Vec<Link> = Vec::new();
        for (url, title) in edge.relations.iter().flat_map(|&r| &model.relations[r].links) {
            if !links.iter().any(|l| l.url == *url) {
                links.push(Link::new(url, title));
            }
        }
        let mut sections = Vec::new();
        if !rows.is_empty() || edge.step.is_empty() {
            sections.push(Section { title: "Relationships".into(), rows });
        }
        if !edge.metadata.is_empty() {
            sections.push(metadata_section(&edge.metadata));
        }
        let actions = edge
            .navigate_to
            .as_deref()
            .and_then(|view| whole.view_def(view))
            .map(|view| {
                Item::new(format!("open.{id}"), format!("Open “{}”", view.named()))
                    .hint("A view of what goes on along this line")
            })
            .into_iter()
            .collect();
        sections.push(Section { title: "Between".into(), rows: ends });
        Some(Details {
            title: format!("{} → {}", source.title, target.title),
            subtitle,
            technology: edge.technology.clone(),
            description,
            tags: Vec::new(),
            links,
            actions,
            sections,
            discussion: None,
            close: Item::new("details.close", "Close"),
        })
    }
}

/// A row for each key of something's metadata, with its value.
fn metadata_section(metadata: &[(String, String)]) -> Section {
    Section {
        title: "Metadata".into(),
        rows: metadata.iter().map(|(k, v)| Item::new("", k).detail(v)).collect(),
    }
}

/// A row for each relationship from something, or from inside it, and one
/// for each to it: the other end, with what the relationship says.
fn uses(whole: &c4_model::Model, model: &c4_model::Tree, index: usize) -> (Vec<Item>, Vec<Item>) {
    // A relationship of something inside it counts, and says
    // which part it is about.
    let row = |other: usize, near: usize, rel: &c4_model::Relation, arrow: &str| {
        let them = &model.elements[other];
        let mut detail = rel.title.clone();
        if !rel.technology.is_empty() {
            detail = if detail.is_empty() {
                rel.technology.clone()
            } else {
                format!("{detail} · {}", rel.technology)
            };
        }
        if let Some((from, to)) = whole.deployed_ends(rel) {
            if !detail.is_empty() {
                detail.push_str(" · ");
            }
            detail.push_str(&format!("{from} → {to}"));
        } else if near != index {
            let via = format!("via {}", model.elements[near].title);
            detail = if detail.is_empty() { via } else { format!("{detail} · {via}") };
        }
        Item::new(format!("node.{}", them.fqn), format!("{arrow} {}", them.title))
            .detail(detail)
            .hint(&them.fqn)
    };
    let (mut outgoing, mut incoming) = (Vec::new(), Vec::new());
    for rel in &model.relations {
        let from_here = model.is_ancestor_or_self(index, rel.source);
        let to_here = model.is_ancestor_or_self(index, rel.target);
        match (from_here, to_here) {
            (true, false) => outgoing.push(row(rel.target, rel.source, rel, "→")),
            (false, true) => incoming.push(row(rel.source, rel.target, rel, "←")),
            _ => {}
        }
    }
    (outgoing, incoming)
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
