//! The model: every file's elements and relationships, resolved and merged.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::ast::{self, GlobalKind, ViewKind};
use crate::lexer::Span;
use crate::style::{ElementStyle, RelationStyle};
use crate::text::Text;
use crate::view::{Predicate, Rule, ViewFragment};

/// One source file: a name to report problems against, and its text.
#[derive(Debug, Clone)]
pub struct Source {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub severity: Severity,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let level = if self.severity == Severity::Error { "error" } else { "warning" };
        write!(f, "{}:{}:{}: {level}: {}", self.file, self.line, self.col, self.message)
    }
}

#[derive(Debug, Clone)]
pub struct Element {
    /// `cloud.backend.api`
    pub fqn: String,
    pub name: String,
    pub kind: String,
    pub title: String,
    pub description: Text,
    /// What its box says, if not the description.
    pub summary: Text,
    pub technology: String,
    /// What a legend says a box that looks like this is: its own, or its
    /// kind's. Empty: it is not in the legend.
    pub notation: String,
    pub tags: Vec<String>,
    /// (url, title)
    pub links: Vec<(String, String)>,
    pub metadata: Vec<(String, String)>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub style: ElementStyle,
    pub origin: Origin,
    /// For a deployed instance, the element of the model it is one of: an
    /// index into the model's own elements. Its kind, and whatever it does
    /// not say itself, are that element's.
    pub instance_of: Option<usize>,
}

impl Element {
    /// What its box says: the summary, or the description if it has none.
    pub fn summary_or_description(&self) -> &Text {
        if self.summary.is_empty() { &self.description } else { &self.summary }
    }

    /// What is said of it at length: the description, or the summary if it
    /// has none.
    pub fn description_or_summary(&self) -> &Text {
        if self.description.is_empty() { &self.summary } else { &self.description }
    }
}

/// Where something was written: in a model gathered from many
/// repositories, the way from an element back to who owns it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Origin {
    /// The source's name, as it was given to [`load`].
    pub file: String,
    pub line: u32,
    /// Where its name is written, on `line`.
    pub col: u32,
    /// The last line it is written on: where its `{ }` closes, if it has
    /// one. An editor's outline spans the two.
    pub end: u32,
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

#[derive(Debug, Clone)]
pub struct Relation {
    pub source: usize,
    pub target: usize,
    /// Logical element indices when an endpoint names part of a deployed instance.
    pub source_element: Option<usize>,
    pub target_element: Option<usize>,
    pub kind: Option<String>,
    /// A removal identifies a relationship by its own title, before inheritance.
    pub title_inherited: bool,
    pub title: String,
    pub description: Text,
    pub technology: String,
    /// What a legend says a line that looks like this is. Empty: nothing.
    pub notation: String,
    pub tags: Vec<String>,
    pub metadata: Vec<(String, String)>,
    /// (url, title)
    pub links: Vec<(String, String)>,
    /// Written `a <-> b`: it goes both ways, and is as much one from its
    /// target to its source.
    pub both: bool,
    pub style: RelationStyle,
    /// `navigateTo`: the id of a view that shows more of this, to go to
    /// from its line. As written: `None` if no such view exists.
    pub navigate_to: Option<String>,
    pub origin: Origin,
}

/// A view as written. What its rules name is found when it is computed
/// (see `view.rs`), from the element it is of.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub id: String,
    /// What it is called in its folder: `Checkout` of `Payments / Checkout`.
    pub title: String,
    /// The folders it is listed in, the outermost first: those of its
    /// `views "…"` block, then those its title names. Empty for none.
    pub folder: Vec<String>,
    /// Within this folder, numbered views precede unnumbered views.
    pub order: Option<u64>,
    pub description: Text,
    /// (url, title): where more about it is.
    pub links: Vec<(String, String)>,
    /// The element this is a view *of*, if any.
    pub of: Option<usize>,
    /// Where it is written. Generated views have no origin.
    pub origin: Option<Origin>,
    /// What the `views` block it is in says of all its views.
    pub(crate) shared: Vec<Rule>,
    pub(crate) rules: Vec<Rule>,
    /// The view whose rules come before this one's, and where that was written.
    pub(crate) extends: Option<(String, Span)>,
    /// Whether it shows elements, its steps, or the deployment model.
    pub kind: ViewKind,
    /// Of a dynamic view.
    pub(crate) steps: Vec<Step>,
    /// The blocks its steps are written in, by their places in `steps`.
    pub(crate) fragments: Vec<ViewFragment>,
    /// Of a deployment view: every node around what it shows is shown too.
    pub(crate) include_ancestors: bool,
}

/// One step of a dynamic view, resolved.
#[derive(Debug, Clone)]
pub(crate) struct Step {
    /// `3`, or `3.1` for one of several at once.
    pub number: String,
    pub source: usize,
    pub target: usize,
    pub title: String,
    pub technology: String,
    pub metadata: Vec<(String, String)>,
    pub description: Text,
    pub notes: Text,
    pub notation: String,
    pub style: RelationStyle,
    /// The view its line goes to: its own `navigateTo`, or that of the
    /// relationship it speaks for.
    pub navigate_to: Option<String>,
}

/// Which of the model's two trees: the elements, or the deployment model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TreeKind {
    Logical,
    Deployment,
}

impl TreeKind {
    pub const ALL: [TreeKind; 2] = [TreeKind::Logical, TreeKind::Deployment];

    /// What is in it, to whoever wrote it.
    pub fn noun(self) -> &'static str {
        match self {
            TreeKind::Logical => "element",
            TreeKind::Deployment => "deployment node",
        }
    }

    /// The word a specification gives a kind of what is in it with.
    pub fn kind_word(self) -> &'static str {
        match self {
            TreeKind::Logical => "element",
            TreeKind::Deployment => "deploymentNode",
        }
    }

    /// What a name that means the thing at `index` of it means.
    pub fn target(self, index: usize) -> Target {
        match self {
            TreeKind::Logical => Target::Element(index),
            TreeKind::Deployment => Target::Node(index),
        }
    }

    /// What a name that means a kind of what is in it means.
    pub fn kind_target(self, name: &str) -> Target {
        match self {
            TreeKind::Logical => Target::Kind(name.to_string()),
            TreeKind::Deployment => Target::NodeKind(name.to_string()),
        }
    }
}

/// Things inside one another, and the relationships between them. A model
/// has two: its elements, and what its `deployment` blocks hold.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    /// In the order written, parents before their children.
    pub elements: Vec<Element>,
    pub relations: Vec<Relation>,
    pub(crate) by_fqn: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    /// The elements and their relationships: what `model { }` blocks hold.
    /// The model reads as this (`model.elements`, `model.relations`).
    pub logical: Tree,
    /// The deployment model: nodes, and in them instances of the elements
    /// (`Element::instance_of`). Its relationships are those written
    /// between them, then those the elements' relationships make between
    /// their instances.
    pub deployment: Tree,
    /// Listed views, including the default landscape and any implicit views.
    pub views: Vec<View>,
    /// A view of each element that has children and no listed view of it.
    /// Reached by going into the element, and by id; not listed.
    pub generated_views: Vec<View>,
    /// Names written in this project's `likec4lib` blocks. Only an
    /// actual `icon` property requests the corresponding image.
    pub library_icons: BTreeSet<String>,
    pub(crate) layouts: BTreeMap<String, std::sync::Arc<crate::ManualLayout>>,
    /// `specification { color name #hex }`
    pub colors: BTreeMap<String, String>,
    /// `specification { tag name { color red } }`: the color a tag is
    /// shown in, by name or as `#rrggbb` or `#rrggbbaa`.
    pub tag_colors: BTreeMap<String, String>,
    /// `specification { element name }`
    pub kinds: BTreeMap<String, Kind>,
    /// `specification { deploymentNode name }`
    pub node_kinds: BTreeMap<String, Kind>,
    /// `specification { relationship name }`, in the order of their names.
    pub relation_kinds: Vec<String>,
    /// What `global { }` blocks named.
    pub(crate) globals: BTreeMap<(GlobalKind, String), Vec<Rule>>,
}

impl std::ops::Deref for Model {
    type Target = Tree;

    fn deref(&self) -> &Tree {
        &self.logical
    }
}

/// The proposed design for one named diff. Its model is independent of
/// the base and every other proposal in the workspace.
#[derive(Debug)]
pub struct Diff {
    pub(crate) plan: crate::edit::Plan,
    /// Conflicts with other proposals in this project.
    pub overlaps: Vec<String>,
    pub title: String,
    pub description: Text,
    pub model: Model,
}

/// A parsed set of files. Always usable: whatever could not be understood is
/// in `diagnostics` and left out of the model.
#[derive(Debug, Default)]
pub struct Workspace {
    pub model: Model,
    pub diffs: BTreeMap<String, Diff>,
    pub diagnostics: Vec<Diagnostic>,
    /// Files the sources name (an icon's image) that were not among them,
    /// each by the name it would have beside the source that asks for it.
    /// Read them, give them to [`load`] with the rest, and they are found.
    pub wanted: Vec<String>,
    /// Optional local snapshots to look for, including files not yet saved.
    pub layout_files: Vec<String>,
    /// Every name written in the sources that means an element, a
    /// deployment node or a kind of either, by file and position;
    /// definitions included.
    pub references: Vec<Reference>,
}

/// A name, where it is written, and what it means.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Reference {
    pub file: String,
    pub line: u32,
    pub col: u32,
    /// In characters.
    pub len: u32,
    pub to: Target,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    /// An index into [`Model::elements`].
    Element(usize),
    /// A key of [`Model::kinds`].
    Kind(String),
    /// An index into the elements of [`Model::deployment`]: a node, or an
    /// instance.
    Node(usize),
    /// A key of [`Model::node_kinds`].
    NodeKind(String),
}

impl Target {
    /// The tree it is in, or is a kind of what is in.
    pub fn tree(&self) -> TreeKind {
        match self {
            Target::Element(_) | Target::Kind(_) => TreeKind::Logical,
            Target::Node(_) | Target::NodeKind(_) => TreeKind::Deployment,
        }
    }
}

/// A kind of element, or of deployment node, as the specification gives it.
#[derive(Debug, Clone)]
pub struct Kind {
    pub notation: String,
    pub technology: String,
    pub tags: Vec<String>,
    /// Where it is first specified.
    pub origin: Origin,
}

/// A view's folders and title as a reader is shown them, in a sentence or
/// a row: `Payments / Checkout`. A slash in a name is shown as it is; text
/// to be read back says it as a title does, with [`View::path`].
pub fn named(folder: &[String], title: &str) -> String {
    folder.iter().map(String::as_str).chain([title]).collect::<Vec<_>>().join(" / ")
}

/// `Area 2` before `Area 10`: a run of digits by the number it is, the rest
/// letter by letter, whatever their case.
pub fn compare_folder_names(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let order = match (a.peek(), b.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (n, m) = (number(&mut a), number(&mut b));
                n.len().cmp(&m.len()).then(n.cmp(&m))
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                a.next();
                b.next();
                order
            }
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// The digits from here on, without the zeros they start with.
fn number(chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut digits = String::new();
    while let Some(c) = chars.next_if(char::is_ascii_digit) {
        if !(digits.is_empty() && c == '0') {
            digits.push(c);
        }
    }
    digits
}

impl View {
    pub(crate) fn navigation_order(&self, other: &Self) -> Ordering {
        for (a, b) in self.folder.iter().zip(&other.folder) {
            if a != b {
                return compare_folder_names(a, b).then_with(|| a.cmp(b));
            }
        }
        self.folder
            .len()
            .cmp(&other.folder.len())
            .then_with(|| self.order.unwrap_or(u64::MAX).cmp(&other.order.unwrap_or(u64::MAX)))
    }

    /// Its folders and title, for where a view is named in a line of text:
    /// `Payments / Checkout`, a slash in a name written `\/` as in a title.
    pub fn path(&self) -> String {
        let parts = self.folder.iter().chain([&self.title]);
        parts.map(|part| part.replace('/', "\\/")).collect::<Vec<_>>().join(" / ")
    }

    /// Its folders and title as the viewer shows them: see [`named`].
    pub fn named(&self) -> String {
        named(&self.folder, &self.title)
    }

    /// A view nobody wrote: `include *`, of an element or of the model.
    pub(crate) fn of_everything(id: String, title: String, of: Option<usize>) -> View {
        let everything = Predicate::Element { expr: ast::ElementExpr::Wildcard, cond: None, with: None };
        View { id, title, of, rules: vec![Rule::Include(vec![everything])], ..View::default() }
    }
}

impl Workspace {
    /// The problems that are errors, in order.
    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics.iter().filter(|d| d.severity == Severity::Error)
    }

    pub fn has_errors(&self) -> bool {
        self.errors().next().is_some()
    }
}

impl Model {
    /// The logical element at an instance or a path inside it, for completion.
    pub fn deployed_element(&self, path: &str) -> Option<usize> {
        if let Some(instance) = self.deployment.find(path) {
            return self.deployment.elements[instance].instance_of;
        }
        let parts: Vec<_> = path.split('.').map(str::to_string).collect();
        self.deployed_part(&parts, None).map(|(_, element, _)| element)
    }

    /// Split a deployment reference at its instance. The rest of the path
    /// is resolved strictly inside the element, including skipped levels.
    pub(crate) fn deployed_part(
        &self,
        parts: &[String],
        scope: Option<usize>,
    ) -> Option<(usize, usize, usize)> {
        for cut in (1..parts.len()).rev() {
            let Some(instance) = self.deployment.resolve(&parts[..cut], scope) else {
                continue;
            };
            let base = self.deployment.elements[instance].instance_of?;
            let element = self.logical.descend(base, &parts[cut..])?;
            return Some((instance, element, cut));
        }
        None
    }

    /// The full paths behind a deployment line that names an internal
    /// element. Expand any skipped ancestors relative to the instance.
    pub fn deployed_ends(&self, rel: &Relation) -> Option<(String, String)> {
        if rel.source_element.is_none() && rel.target_element.is_none() {
            return None;
        }
        let path = |i: usize, part: Option<usize>| {
            let node = &self.deployment.elements[i];
            let mut name = node.fqn.clone();
            if let (Some(base), Some(child)) = (node.instance_of, part) {
                name.push_str(&self.elements[child].fqn[self.elements[base].fqn.len()..]);
            }
            name
        };
        Some((path(rel.source, rel.source_element), path(rel.target, rel.target_element)))
    }

    /// The names `global { }` blocks give: of styles, or of predicates.
    pub fn global_names(&self, kind: GlobalKind) -> impl Iterator<Item = &str> {
        self.globals.keys().filter(move |(k, _)| *k == kind).map(|(_, name)| name.as_str())
    }

    /// How big it is: its elements, its relationships and its listed
    /// views, each counted (`3 elements`, `1 view`).
    pub fn counts(&self) -> [String; 3] {
        [
            crate::plural(self.elements.len(), "element", "elements"),
            crate::plural(self.relations.len(), "relationship", "relationships"),
            crate::plural(self.views.len(), "view", "views"),
        ]
    }

    /// The listed views of a tree that show what is called `fqn` in it,
    /// in listing order. Each is computed to find out.
    pub fn views_showing(&self, tree: TreeKind, fqn: &str) -> Vec<&View> {
        self.views
            .iter()
            .filter(|v| v.kind.tree() == tree)
            .filter(|v| self.compute_view(&v.id).is_some_and(|c| c.nodes.iter().any(|n| n.id == fqn)))
            .collect()
    }

    /// All listed views followed by the unlisted drill-downs.
    pub fn all_views(&self) -> impl Iterator<Item = &View> {
        self.views.iter().chain(&self.generated_views)
    }

    pub fn view_def(&self, id: &str) -> Option<&View> {
        self.all_views().find(|v| v.id == id)
    }

    pub fn tree(&self, kind: TreeKind) -> &Tree {
        match kind {
            TreeKind::Logical => &self.logical,
            TreeKind::Deployment => &self.deployment,
        }
    }

    pub(crate) fn tree_mut(&mut self, kind: TreeKind) -> &mut Tree {
        match kind {
            TreeKind::Logical => &mut self.logical,
            TreeKind::Deployment => &mut self.deployment,
        }
    }

    /// The kinds the specification gives of what a tree holds.
    pub fn kinds_of(&self, tree: TreeKind) -> &BTreeMap<String, Kind> {
        match tree {
            TreeKind::Logical => &self.kinds,
            TreeKind::Deployment => &self.node_kinds,
        }
    }

    pub(crate) fn kinds_of_mut(&mut self, tree: TreeKind) -> &mut BTreeMap<String, Kind> {
        match tree {
            TreeKind::Logical => &mut self.kinds,
            TreeKind::Deployment => &mut self.node_kinds,
        }
    }

    /// What a view's nodes and relationships are from: the deployment
    /// model for a deployment view, the elements for any other.
    pub fn tree_of(&self, view: &str) -> &Tree {
        self.tree(self.view_def(view).map_or(TreeKind::Logical, |v| v.kind.tree()))
    }

    /// What a name means, and where that is defined: an element or a node
    /// with the name it has, a kind with its own. `None` for a kind the
    /// specification does not give.
    pub fn defined(&self, target: &Target) -> Option<(&Origin, &str)> {
        match target {
            Target::Element(i) | Target::Node(i) => {
                let el = &self.tree(target.tree()).elements[*i];
                Some((&el.origin, &el.name))
            }
            Target::Kind(k) | Target::NodeKind(k) => {
                let (name, kind) = self.kinds_of(target.tree()).get_key_value(k)?;
                Some((&kind.origin, name))
            }
        }
    }
}

impl Tree {
    pub fn element(&self, fqn: &str) -> Option<&Element> {
        self.by_fqn.get(fqn).map(|&i| &self.elements[i])
    }

    pub fn index_of(&self, fqn: &str) -> Option<usize> {
        self.by_fqn.get(fqn).copied()
    }

    /// The element a name means when nothing says where it was written: a
    /// full name (`shop.api`), or a short one that only one element has.
    pub fn find(&self, name: &str) -> Option<usize> {
        if let Some(i) = self.index_of(name) {
            return Some(i);
        }
        let parts: Vec<String> = name.split('.').map(str::to_string).collect();
        if parts.iter().any(|p| p.is_empty()) {
            return None;
        }
        self.resolve(&parts, None)
    }

    /// The full name of what is called `name` inside `parent`, or at the
    /// top.
    pub fn name_in(&self, parent: Option<usize>, name: &str) -> String {
        match parent {
            Some(p) => format!("{}.{name}", self.elements[p].fqn),
            None => name.to_string(),
        }
    }

    /// What is called `name` directly inside `parent`, or at the top.
    pub fn child(&self, parent: Option<usize>, name: &str) -> Option<usize> {
        self.index_of(&self.name_in(parent, name))
    }

    /// Those inside nothing, in the order written.
    pub fn roots(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.elements.len()).filter(|&i| self.elements[i].parent.is_none())
    }

    /// What `i` is inside, the nearest first.
    pub fn ancestors(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.elements[i].parent, |&p| self.elements[p].parent)
    }

    /// How many things `i` is inside.
    pub fn depth(&self, i: usize) -> usize {
        self.ancestors(i).count()
    }

    /// Whether `a` is `b` or contains it, however deep.
    pub fn is_ancestor_or_self(&self, a: usize, b: usize) -> bool {
        a == b || self.ancestors(b).any(|i| i == a)
    }

    /// Whether a relationship is one from `a` to `b`: from `a` or something
    /// in it, to `b` or something in it.
    pub fn joins(&self, rel: &Relation, a: usize, b: usize) -> bool {
        self.is_ancestor_or_self(a, rel.source) && self.is_ancestor_or_self(b, rel.target)
    }

    pub fn is_ancestor(&self, a: usize, b: usize) -> bool {
        a != b && self.is_ancestor_or_self(a, b)
    }

    /// Finds what a name means where it is written. The first part is looked
    /// for among the children of `scope`, then of each element around it,
    /// then at the top; if it is nowhere on that path but exactly one element
    /// in the whole model has that name, that one is meant. Later parts step
    /// down from there: to a child of that name, or to the only thing
    /// inside with that name (`eu.db` for `eu.zone1.vm.db`).
    pub(crate) fn resolve(&self, parts: &[String], scope: Option<usize>) -> Option<usize> {
        let first = &parts[0];
        let mut found = None;
        let mut at = scope;
        loop {
            if let Some(i) = self.child(at, first) {
                found = Some(i);
                break;
            }
            // The scope itself, by its own name: `backend -> db` inside `backend`.
            if let Some(i) = at
                && self.elements[i].name == *first
            {
                found = Some(i);
                break;
            }
            match at {
                Some(i) => at = self.elements[i].parent,
                None => break,
            }
        }
        if found.is_none() {
            let mut named =
                self.elements.iter().enumerate().filter(|(_, e)| e.name == *first && !e.fqn.starts_with('@'));
            if let (Some((i, _)), None) = (named.next(), named.next()) {
                found = Some(i);
            }
        }
        self.descend(found?, &parts[1..])
    }

    /// From an element down, a part at a time.
    pub(crate) fn descend(&self, from: usize, parts: &[String]) -> Option<usize> {
        let mut at = from;
        for part in parts {
            at = self.child(Some(at), part).or_else(|| {
                let mut inside = (0..self.elements.len())
                    .filter(|&i| self.elements[i].name == *part && self.is_ancestor(at, i));
                match (inside.next(), inside.next()) {
                    (Some(i), None) => Some(i),
                    _ => None,
                }
            })?;
        }
        Some(at)
    }
}
