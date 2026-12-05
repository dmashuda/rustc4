//! The model: every file's elements and relationships, resolved and merged.

use std::collections::BTreeMap;

use crate::ast::{
    self, ElementDef, GlobalKind, ModelItem, Ref, SpecItem, StepWord, StyleProps, ViewDef, ViewKind, ViewRule,
};
use crate::lexer::Span;
use crate::parser;
use crate::style::{
    Arrow, ElementPatch, ElementStyle, IconPosition, Line, RelationPatch, RelationStyle, Shape, Size,
    THEME_COLORS, one_of,
};
use crate::view::{ElementWith, FragmentKind, Predicate, RelationWith, Rule, ViewFragment, ViewSection};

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
    pub description: String,
    /// What its box says, if not the description.
    pub summary: String,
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
    pub fn summary_or_description(&self) -> &str {
        if self.summary.is_empty() { &self.description } else { &self.summary }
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
    pub kind: Option<String>,
    pub title: String,
    pub description: String,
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
#[derive(Debug, Default)]
pub struct View {
    pub id: String,
    pub title: String,
    pub description: String,
    /// The element this is a view *of*, if any.
    pub of: Option<usize>,
    /// Where it is written; `None` for a view nobody wrote (an element's
    /// generated view, or the landscape of a model with no views).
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

/// Which step comes next: `3`, or `3.1`, `3.2` for those at once.
#[derive(Default)]
struct Numbers {
    count: u32,
    /// In a `parallel`: how many of its steps there have been.
    part: Option<u32>,
}

impl Numbers {
    /// What the next step is called, if it turns out to be one.
    fn next(&self) -> String {
        match self.part {
            Some(0) => format!("{}.1", self.count + 1),
            Some(part) => format!("{}.{}", self.count, part + 1),
            None => (self.count + 1).to_string(),
        }
    }

    /// It was one.
    fn taken(&mut self) {
        match &mut self.part {
            Some(part) => {
                if *part == 0 {
                    self.count += 1;
                }
                *part += 1;
            }
            None => self.count += 1,
        }
    }
}

/// One step of a dynamic view, resolved.
#[derive(Debug)]
pub(crate) struct Step {
    /// `3`, or `3.1` for one of several at once.
    pub number: String,
    pub source: usize,
    pub target: usize,
    pub title: String,
    pub technology: String,
    pub notes: String,
    pub notation: String,
    pub style: RelationStyle,
    /// The view its line goes to: its own `navigateTo`, or that of the
    /// relationship it speaks for.
    pub navigate_to: Option<String>,
}

/// Things inside one another, and the relationships between them. A model
/// has two: its elements, and what its `deployment` blocks hold.
#[derive(Debug, Default)]
pub struct Tree {
    /// In the order written, parents before their children.
    pub elements: Vec<Element>,
    pub relations: Vec<Relation>,
    pub(crate) by_fqn: BTreeMap<String, usize>,
}

#[derive(Debug, Default)]
pub struct Model {
    /// The elements and their relationships: what `model { }` blocks hold.
    /// The model reads as this (`model.elements`, `model.relations`).
    pub logical: Tree,
    /// The deployment model: nodes, and in them instances of the elements
    /// (`Element::instance_of`). Its relationships are those written
    /// between them, then those the elements' relationships make between
    /// their instances.
    pub deployment: Tree,
    pub views: Vec<View>,
    /// A view of each element that has children and no written view of it.
    /// Reached by going into the element, and by id; not listed.
    pub generated_views: Vec<View>,
    /// `specification { color name #hex }`
    pub colors: BTreeMap<String, String>,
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

/// A parsed set of files. Always usable: whatever could not be understood is
/// in `diagnostics` and left out of the model.
#[derive(Debug, Default)]
pub struct Workspace {
    pub model: Model,
    pub diagnostics: Vec<Diagnostic>,
    /// Files the sources name (an icon's image) that were not among them,
    /// each by the name it would have beside the source that asks for it.
    /// Read them, give them to [`load`] with the rest, and they are found.
    pub wanted: Vec<String>,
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

/// A kind of element, or of deployment node, as the specification gives it.
#[derive(Debug, Clone)]
pub struct Kind {
    pub notation: String,
    pub technology: String,
    pub tags: Vec<String>,
    /// Where it is first specified.
    pub origin: Origin,
}

impl View {
    /// A view nobody wrote: `include *`, of an element or of the model.
    fn of_everything(id: String, title: String, of: Option<usize>) -> View {
        let everything = Predicate::Element { expr: ast::ElementExpr::Wildcard, cond: None, with: None };
        View { id, title, of, rules: vec![Rule::Include(vec![everything])], ..View::default() }
    }
}

impl Workspace {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|d| d.severity == Severity::Error)
    }
}

impl Model {
    /// The names `global { }` blocks give: of styles, or of predicates.
    pub fn global_names(&self, kind: GlobalKind) -> impl Iterator<Item = &str> {
        self.globals.keys().filter(move |(k, _)| *k == kind).map(|(_, name)| name.as_str())
    }

    pub fn view_def(&self, id: &str) -> Option<&View> {
        self.views.iter().chain(&self.generated_views).find(|v| v.id == id)
    }

    /// What a view's nodes and relationships are from: the deployment
    /// model for a deployment view, the elements for any other.
    pub fn tree_of(&self, view: &str) -> &Tree {
        match self.view_def(view) {
            Some(v) if v.kind.is_deployment() => &self.deployment,
            _ => &self.logical,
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
        let parts: Vec<String> = name.split('.').map(str::to_string).collect();
        if parts.iter().any(|p| p.is_empty()) {
            return None;
        }
        self.resolve(&parts, None)
    }

    /// Whether `a` is `b` or contains it, however deep.
    pub fn is_ancestor_or_self(&self, a: usize, b: usize) -> bool {
        let mut at = Some(b);
        while let Some(i) = at {
            if i == a {
                return true;
            }
            at = self.elements[i].parent;
        }
        false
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
        let child_named = |parent: Option<usize>, name: &str| -> Option<usize> {
            let fqn = match parent {
                Some(p) => format!("{}.{name}", self.elements[p].fqn),
                None => name.to_string(),
            };
            self.by_fqn.get(&fqn).copied()
        };
        let first = &parts[0];
        let mut found = None;
        let mut at = scope;
        loop {
            if let Some(i) = child_named(at, first) {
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
            let mut named = self.elements.iter().enumerate().filter(|(_, e)| e.name == *first);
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
            let child = self.by_fqn.get(&format!("{}.{part}", self.elements[at].fqn)).copied();
            at = child.or_else(|| {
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

// ------------------------------------------------------------ building --

/// Which of the model's two trees: the elements, or the deployment model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeKind {
    Logical,
    Deployment,
}

impl TreeKind {
    /// What is in it, to whoever wrote it.
    fn noun(self) -> &'static str {
        match self {
            TreeKind::Logical => "element",
            TreeKind::Deployment => "deployment node",
        }
    }

    /// What a name that means the thing at `index` of it means.
    fn target(self, index: usize) -> Target {
        match self {
            TreeKind::Logical => Target::Element(index),
            TreeKind::Deployment => Target::Node(index),
        }
    }

    /// What a name that means a kind of what is in it means.
    fn kind_target(self, name: &str) -> Target {
        match self {
            TreeKind::Logical => Target::Kind(name.to_string()),
            TreeKind::Deployment => Target::NodeKind(name.to_string()),
        }
    }
}

/// Where something is written, which is where the names in it are looked
/// for from: in one of the trees, inside one of the things in it or at the
/// top. A place in one tree means nothing in the other, so the two are
/// never apart.
#[derive(Debug, Clone, Copy)]
struct Scope {
    tree: TreeKind,
    inside: Option<usize>,
}

impl Scope {
    /// Among the elements, inside none of them.
    const ELEMENTS: Scope = Scope { tree: TreeKind::Logical, inside: None };
    /// At the top of the deployment model.
    const DEPLOYMENT: Scope = Scope { tree: TreeKind::Deployment, inside: None };

    /// Inside the thing at `index`, of the same tree.
    fn within(self, index: usize) -> Scope {
        Scope { inside: Some(index), ..self }
    }
}

impl Model {
    fn tree(&self, kind: TreeKind) -> &Tree {
        match kind {
            TreeKind::Logical => &self.logical,
            TreeKind::Deployment => &self.deployment,
        }
    }

    fn tree_mut(&mut self, kind: TreeKind) -> &mut Tree {
        match kind {
            TreeKind::Logical => &mut self.logical,
            TreeKind::Deployment => &mut self.deployment,
        }
    }
}

#[derive(PartialEq)]
struct KindSpec {
    style: ElementStyle,
    technology: Option<String>,
    notation: Option<String>,
    tags: Vec<String>,
}

#[derive(PartialEq)]
struct RelKindSpec {
    style: RelationStyle,
    title: Option<String>,
    description: Option<String>,
    technology: Option<String>,
    notation: Option<String>,
    tags: Vec<String>,
}

struct Builder<'a> {
    sources: &'a [Source],
    model: Model,
    diagnostics: Vec<Diagnostic>,
    kinds: BTreeMap<String, KindSpec>,
    node_kinds: BTreeMap<String, KindSpec>,
    rel_kinds: BTreeMap<String, RelKindSpec>,
    wanted: Vec<String>,
    references: Vec<Reference>,
    /// Every `navigateTo` of a relationship or a step, and where it is
    /// written: checked once every view is known.
    goes_to: Vec<(String, Span)>,
}

/// Whether a source is something the others may name (an icon's image, a
/// description's text), rather than part of the model.
fn is_image(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".svg") || raster(&name).is_some() || is_text(&name)
}

/// What kind of image a file that is not text is, by its name: the ones an
/// icon may be besides an SVG.
fn raster(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    [
        (".png", "image/png"),
        (".jpg", "image/jpeg"),
        (".jpeg", "image/jpeg"),
        (".gif", "image/gif"),
        (".webp", "image/webp"),
    ]
    .iter()
    .find(|(ext, _)| name.ends_with(ext))
    .map(|(_, kind)| *kind)
}

/// Above this many characters of base64 an icon's image is said to be large:
/// it is in the diagram once for every box that has it.
const LARGE_IMAGE: usize = 350_000;

impl Source {
    /// A file as a source, for whoever reads files: its text, or for an
    /// image that is not text (`.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`)
    /// its bytes in base64. `None` for text that is not UTF-8.
    pub fn from_bytes(name: impl Into<String>, bytes: &[u8]) -> Option<Source> {
        let name = name.into();
        let text =
            if raster(&name).is_some() { base64(bytes) } else { String::from_utf8(bytes.to_vec()).ok()? };
        Some(Source { name, text })
    }
}

/// What a `descriptionFile` may be.
fn is_text(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".md", ".markdown", ".mdx", ".txt"].iter().any(|ext| name.ends_with(ext))
}

/// The name of the file a source means by a path written in it.
fn beside(source: &str, path: &str) -> String {
    let mut parts: Vec<&str> = source.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| !p.is_empty() && *p != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// An SVG's text as a URL that holds it.
fn data_url(svg: &str) -> String {
    format!("data:image/svg+xml;base64,{}", base64(svg.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for k in 0..4 {
            out.push(if k <= chunk.len() { DIGITS[(n >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Reads every source into one model. A source named as an image (`.svg`,
/// or `.png` and the like with its bytes in base64: [`Source::from_bytes`])
/// is one for the others' icons, one named `.md` or `.txt` a description's
/// text; the rest are the model's files.
pub fn load(sources: &[Source]) -> Workspace {
    let mut b = Builder {
        sources,
        model: Model::default(),
        diagnostics: Vec::new(),
        kinds: BTreeMap::new(),
        node_kinds: BTreeMap::new(),
        rel_kinds: BTreeMap::new(),
        references: Vec::new(),
        wanted: Vec::new(),
        goes_to: Vec::new(),
    };
    let mut files = Vec::new();
    for (i, source) in sources.iter().enumerate() {
        if is_image(&source.name) {
            files.push(ast::File::default());
            continue;
        }
        let (file, errors) = parser::parse(i, &source.text);
        for e in errors {
            let severity =
                if e.message.contains("not supported yet") { Severity::Warning } else { Severity::Error };
            b.report(e.span, severity, e.message);
        }
        files.push(file);
    }

    // Colors first: kinds refer to them.
    for file in &files {
        for spec in &file.specs {
            if let SpecItem::Color { name, value, span } = spec {
                match parse_color(value) {
                    Some((hex, solid)) => {
                        if !solid {
                            b.report(
                                *span,
                                Severity::Warning,
                                format!(
                                    "A see-through color ('{value}') is not supported yet; it is drawn solid."
                                ),
                            );
                        }
                        b.model.colors.insert(name.clone(), hex);
                    }
                    None => b.error(
                        *span,
                        format!("'{value}' is not a color: write it as #rrggbb, or rgb(r, g, b)."),
                    ),
                }
            }
        }
    }
    for file in &files {
        for spec in &file.specs {
            match spec {
                SpecItem::Element(def) | SpecItem::Node(def) => {
                    let tree = match spec {
                        SpecItem::Node(_) => TreeKind::Deployment,
                        _ => TreeKind::Logical,
                    };
                    let mut resolved = ElementStyle::default();
                    b.element_patch(&def.style).apply(&mut resolved);
                    // The same kind, specified the same way, in more than
                    // one file is fine: repositories gathered into one
                    // model each carry the specification they were
                    // checked against. Two that disagree is a problem.
                    let spec = KindSpec {
                        style: resolved,
                        technology: def.technology.clone(),
                        notation: def.notation.clone(),
                        tags: def.tags.clone(),
                    };
                    let what = tree.noun();
                    match b.specs(tree).get(&def.name) {
                        Some(known) if *known == spec => {}
                        Some(_) => b.error(
                            def.span,
                            format!("The {what} kind '{}' is specified twice, and differently.", def.name),
                        ),
                        None => {
                            let kind = Kind {
                                notation: tidy(def.notation.as_deref().unwrap_or_default()),
                                technology: def.technology.clone().unwrap_or_default(),
                                tags: def.tags.clone(),
                                origin: b.origin(def.span, def.span.line),
                            };
                            match tree {
                                TreeKind::Logical => {
                                    b.model.kinds.insert(def.name.clone(), kind);
                                    b.kinds.insert(def.name.clone(), spec);
                                }
                                TreeKind::Deployment => {
                                    b.model.node_kinds.insert(def.name.clone(), kind);
                                    b.node_kinds.insert(def.name.clone(), spec);
                                }
                            }
                        }
                    }
                    b.references.push(Reference {
                        file: b.file_name(def.span),
                        line: def.span.line,
                        col: def.span.col,
                        len: def.name.chars().count() as u32,
                        to: tree.kind_target(&def.name),
                    });
                }
                SpecItem::Relationship(def) => {
                    let mut resolved = RelationStyle::default();
                    b.relation_patch(&def.style).apply(&mut resolved);
                    if let Some((.., span)) = def.style.0.iter().find(|(key, ..)| key == "navigateTo") {
                        b.error(
                            *span,
                            "A relationship kind cannot go to a view: write 'navigateTo' on the relationships themselves.".into(),
                        );
                    }
                    let spec = RelKindSpec {
                        style: resolved,
                        title: def.title.clone(),
                        description: def.description.clone(),
                        technology: def.technology.clone(),
                        notation: def.notation.clone(),
                        tags: def.tags.clone(),
                    };
                    match b.rel_kinds.get(&def.name) {
                        Some(known) if *known == spec => {}
                        Some(_) => b.error(
                            def.span,
                            format!(
                                "The relationship kind '{}' is specified twice, and differently.",
                                def.name
                            ),
                        ),
                        None => {
                            b.rel_kinds.insert(def.name.clone(), spec);
                        }
                    }
                }
                SpecItem::Tag | SpecItem::Color { .. } => {}
            }
        }
    }

    b.model.relation_kinds = b.rel_kinds.keys().cloned().collect();

    // Elements before relationships, so a relationship can name an element
    // written later, or in another file.
    for file in &files {
        b.elements(&file.model, Scope::ELEMENTS);
    }
    for file in &files {
        b.relations(&file.model, Scope::ELEMENTS);
    }
    for file in &files {
        b.extend_relations(&file.model, Scope::ELEMENTS);
    }
    // The deployment model the same way, once the elements it deploys and
    // their relationships are all there.
    for file in &files {
        b.elements(&file.deployment, Scope::DEPLOYMENT);
    }
    for file in &files {
        b.relations(&file.deployment, Scope::DEPLOYMENT);
    }
    for file in &files {
        b.extend_relations(&file.deployment, Scope::DEPLOYMENT);
    }
    b.derive();
    for file in &files {
        for name in &file.imports {
            if b.resolve(name, Scope::ELEMENTS).is_none() {
                b.error(
                    name.span,
                    format!(
                        "There is no element '{}' to import: read the files that define it along with these.",
                        name.text()
                    ),
                );
            }
        }
        for global in &file.globals {
            let what = global.kind.noun();
            let key = (global.kind, global.name.clone());
            if b.model.globals.contains_key(&key) {
                b.error(global.span, format!("There is already a global {what} '{}'.", global.name));
                continue;
            }
            let rules = global.rules.iter().map(|rule| b.rule(rule, Scope::ELEMENTS)).collect();
            b.model.globals.insert(key, rules);
        }
    }
    // Every view, then what each extends, and only then their rules: what a
    // rule names is looked for from the element its view is of, which a
    // view that extends another may have from that one.
    let mut written: Vec<Vec<(usize, &ViewDef)>> = Vec::new();
    for file in &files {
        written.push(file.views.iter().filter_map(|def| Some((b.view(def)?, def))).collect());
    }
    b.extends();
    for (file, views) in files.iter().zip(&written) {
        // What each `views` block says of all its views.
        let shared: Vec<Vec<Rule>> = file
            .view_styles
            .iter()
            .map(|block| block.iter().map(|rule| b.rule(rule, Scope::ELEMENTS)).collect())
            .collect();
        for &(at, def) in views {
            b.view_rules(at, def, &shared[def.block]);
        }
    }
    if b.model.views.is_empty() && !b.model.elements.is_empty() {
        b.model.views.push(View::of_everything("index".into(), "Landscape".into(), None));
    }
    // Anything with something inside it can be looked into, whether or not
    // someone wrote a view of it: a model scraped together from a hundred
    // repositories is explored by going in, one level at a time.
    for i in 0..b.model.elements.len() {
        let el = &b.model.elements[i];
        if el.children.is_empty() || b.model.views.iter().any(|v| v.of == Some(i)) {
            continue;
        }
        let mut id = el.fqn.replace('.', "_");
        while b.model.view_def(&id).is_some() {
            id.push('_');
        }
        let view = View::of_everything(id, el.title.clone(), Some(i));
        b.model.generated_views.push(view);
    }
    for (view, span) in std::mem::take(&mut b.goes_to) {
        if b.model.view_def(&view).is_none() {
            b.error(
                span,
                format!("'navigateTo {view}': there is no view '{view}'. Name a view written in 'views'."),
            );
        }
    }
    b.diagnostics.sort_by(|x, y| (&x.file, x.line, x.col).cmp(&(&y.file, y.line, y.col)));
    // A name checked once for each view that uses it is noted once.
    b.references.sort();
    b.references.dedup();
    Workspace { model: b.model, diagnostics: b.diagnostics, wanted: b.wanted, references: b.references }
}

/// Takes every `global` rule out, from groups too, noting where each was.
fn without_globals(rules: &mut Vec<ViewRule>, found: &mut Vec<Span>) {
    rules.retain_mut(|rule| match rule {
        ViewRule::Global { span, .. } => {
            found.push(*span);
            false
        }
        ViewRule::Group { rules, .. } => {
            without_globals(rules, found);
            true
        }
        _ => true,
    });
}

/// `a` or `an`, before a word.
fn article(word: &str) -> &'static str {
    if word.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }
}

/// Text as it was meant: a string written over several indented lines
/// loses the indentation and the empty lines around it.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    let last = lines.iter().rposition(|l| !l.is_empty()).map_or(first, |i| i + 1);
    lines[first..last].join("\n")
}

/// A color as `#rrggbb`, and whether it is solid: from `#rgb`, `#rrggbb`,
/// `#rrggbbaa`, `rgb(r,g,b)` or `rgba(r,g,b,a)` (as the parser leaves them).
fn parse_color(value: &str) -> Option<(String, bool)> {
    if let Some(hex) = value.strip_prefix('#') {
        if hex.len() == 8 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some((format!("#{}", &hex[..6]), hex[6..].eq_ignore_ascii_case("ff")));
        }
        return parse_hex(value).map(|(r, g, b)| (format!("#{r:02x}{g:02x}{b:02x}"), true));
    }
    let inside = value.strip_prefix("rgba(").or(value.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<&str> = inside.split(',').collect();
    if !(3..=4).contains(&parts.len()) {
        return None;
    }
    let mut rgb = [0u8; 3];
    for (channel, part) in rgb.iter_mut().zip(&parts) {
        *channel = part.parse::<f64>().ok().filter(|n| (0.0..=255.0).contains(n))?.round() as u8;
    }
    let solid = match parts.get(3) {
        None => true,
        Some(a) => match a.strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok()? >= 100.0,
            None => a.parse::<f64>().ok()? >= 1.0,
        },
    };
    Some((format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]), solid))
}

pub(crate) fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    let hex = value.strip_prefix('#')?;
    let full = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        _ => return None,
    };
    let n = u32::from_str_radix(&full, 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

impl Builder<'_> {
    fn report(&mut self, span: Span, severity: Severity, message: String) {
        let file = self.sources.get(span.file).map(|s| s.name.clone()).unwrap_or_default();
        self.diagnostics.push(Diagnostic { file, line: span.line, col: span.col, severity, message });
    }

    fn origin(&self, span: Span, end: u32) -> Origin {
        Origin { file: self.file_name(span), line: span.line, col: span.col, end: end.max(span.line) }
    }

    fn file_name(&self, span: Span) -> String {
        self.sources.get(span.file).map(|s| s.name.clone()).unwrap_or_default()
    }

    /// What the specification says of each kind of what a tree holds.
    fn specs(&self, tree: TreeKind) -> &BTreeMap<String, KindSpec> {
        match tree {
            TreeKind::Logical => &self.kinds,
            TreeKind::Deployment => &self.node_kinds,
        }
    }

    /// Notes that `reference` means `found` of `tree`: each of its parts, the
    /// element it names on the way down. A part that skips a level
    /// (`eu.db`) is still the one above the next.
    fn refer(&mut self, tree: TreeKind, reference: &Ref, found: usize) {
        let file = self.file_name(reference.span);
        let mut at = Some(found);
        for (part, span) in reference.parts.iter().zip(&reference.spans).rev() {
            while let Some(i) = at
                && self.model.tree(tree).elements[i].name != *part
            {
                at = self.model.tree(tree).elements[i].parent;
            }
            let Some(i) = at else { break };
            self.references.push(Reference {
                file: file.clone(),
                line: span.line,
                col: span.col,
                len: part.chars().count() as u32,
                to: tree.target(i),
            });
            at = self.model.tree(tree).elements[i].parent;
        }
    }

    /// `Tree::resolve`, noting what was found.
    fn resolve(&mut self, reference: &Ref, scope: Scope) -> Option<usize> {
        let found = self.model.tree(scope.tree).resolve(&reference.parts, scope.inside);
        if let Some(i) = found {
            self.refer(scope.tree, reference, i);
        }
        found
    }

    fn error(&mut self, span: Span, message: String) {
        self.report(span, Severity::Error, message);
    }

    /// The text of a `descriptionFile`: a text file among the sources,
    /// named from the file that asks for it.
    fn description_file(&mut self, path: &str, span: Span) -> Option<String> {
        if !is_text(path) {
            self.report(
                span,
                Severity::Warning,
                format!(
                    "A description from a file like '{path}' is not supported yet; use a .md or .txt file."
                ),
            );
            return None;
        }
        let source = self.sources.get(span.file).map(|s| s.name.as_str()).unwrap_or_default();
        let name = beside(source, path);
        match self.sources.iter().find(|s| s.name == name) {
            Some(file) => Some(file.text.clone()),
            None => {
                if !self.wanted.contains(&name) {
                    self.wanted.push(name.clone());
                }
                self.error(
                    span,
                    format!("There is no file '{name}' for this description: check the path, or write the text as its description."),
                );
                None
            }
        }
    }

    /// What an `icon` means: `Some(None)` for no icon (`icon none`),
    /// `None` when it could not be had, which is then reported.
    fn icon(&mut self, value: &str, span: Span) -> Option<Option<String>> {
        if value == "none" {
            return Some(None);
        }
        let lower = value.to_ascii_lowercase();
        let source = self.sources.get(span.file).map(|s| s.name.as_str()).unwrap_or_default();
        let href = if ["https://", "http://", "data:image/"].iter().any(|p| lower.starts_with(p)) {
            value.to_string()
        } else if value.starts_with("@/") {
            self.report(
                span,
                Severity::Warning,
                "Image aliases ('@/...') are not supported yet; write the path from this file, like './images/logo.svg'.".into(),
            );
            return None;
        } else if value.starts_with("./") || value.starts_with("../") {
            let kind = raster(value);
            if kind.is_none() && !lower.ends_with(".svg") {
                self.report(
                    span,
                    Severity::Warning,
                    format!("An icon from a file like '{value}' is not supported yet; use an SVG, PNG, JPEG, GIF or WebP file, or a URL."),
                );
                return None;
            }
            let name = beside(source, value);
            match (self.sources.iter().find(|s| s.name == name), kind) {
                (Some(image), None) => data_url(&image.text),
                // Whoever read the file gave its bytes in base64.
                (Some(image), Some(kind)) => {
                    if image.text.len() > LARGE_IMAGE {
                        self.report(
                            span,
                            Severity::Warning,
                            format!(
                                "The image '{name}' is large ({} KB) and every box with this icon carries it: use a smaller one, or an SVG.",
                                image.text.len() / 4 * 3 / 1024
                            ),
                        );
                    }
                    format!("data:{kind};base64,{}", image.text)
                }
                (None, _) => {
                    if !self.wanted.contains(&name) {
                        self.wanted.push(name.clone());
                    }
                    self.error(
                        span,
                        format!("There is no file '{name}' for this icon: check the path, or use a URL."),
                    );
                    return None;
                }
            }
        } else {
            self.report(
                span,
                Severity::Warning,
                format!("Bundled icons ('{value}') are not supported yet; use a URL, or the path of an image file like './{}.svg'.", value.rsplit(':').next().unwrap_or(value)),
            );
            return None;
        };
        Some(Some(href))
    }

    fn color(&mut self, value: &str, span: Span) -> Option<String> {
        if THEME_COLORS.contains(&value) || self.model.colors.contains_key(value) {
            return Some(value.to_string());
        }
        self.error(
            span,
            format!(
                "Unknown color '{value}'. Use one of {}, or define it: specification {{ color {value} #rrggbb }}.",
                THEME_COLORS.join(", ")
            ),
        );
        None
    }

    /// `border`: whether it is a box's border, which may be `none`.
    fn line(&mut self, value: &str, span: Span, border: bool) -> Option<Line> {
        match Line::parse(value) {
            Some(Line::None) if !border => {
                self.error(span, "A relationship always has a line: use solid, dashed or dotted.".into());
                None
            }
            Some(line) => Some(line),
            None => {
                let or_none = if border { ", or none" } else { "" };
                self.error(span, format!("Unknown line '{value}': use solid, dashed or dotted{or_none}."));
                None
            }
        }
    }

    /// What a box's `style { }` says. Whatever is wrong in it is reported
    /// here, where it is written, and is then not said.
    fn element_patch(&mut self, props: &StyleProps) -> ElementPatch {
        let mut patch = ElementPatch::default();
        for (key, value, span) in &props.0 {
            self.element_prop(&mut patch, key, value, *span);
        }
        patch
    }

    /// One property of a box's style, into what its block says.
    fn element_prop(&mut self, patch: &mut ElementPatch, key: &str, value: &str, span: Span) {
        let not_a_size = |value: &str| {
            format!("'{value}' is not a size: use {} (or xs, sm, md, lg, xl).", one_of(Size::NAMES))
        };
        match key {
            "shape" => match Shape::parse(value) {
                Some(shape) => patch.shape = Some(shape),
                None => self.error(span, format!("Unknown shape '{value}': use {}.", one_of(Shape::NAMES))),
            },
            "color" => {
                if let Some(color) = self.color(value, span) {
                    patch.color = Some(color);
                }
            }
            "border" => {
                if let Some(line) = self.line(value, span, true) {
                    patch.border = Some(line);
                }
            }
            "opacity" => match value.trim_end_matches('%').parse::<f64>() {
                Ok(n) if (0.0..=100.0).contains(&n) => patch.opacity = Some(n / 100.0),
                _ => self.error(span, format!("'{value}' is not an opacity: use 0% to 100%.")),
            },
            "size" | "padding" | "textSize" | "iconSize" => match Size::parse(value) {
                Some(size) => {
                    let said = match key {
                        "size" => &mut patch.size,
                        "padding" => &mut patch.padding,
                        "textSize" => &mut patch.text_size,
                        _ => &mut patch.icon_size,
                    };
                    *said = Some(size);
                }
                None => self.error(span, not_a_size(value)),
            },
            "multiple" => match value {
                "true" => patch.multiple = Some(true),
                "false" => patch.multiple = Some(false),
                _ => self.error(span, format!("'{value}' is not true or false: write 'multiple true'.")),
            },
            "icon" => {
                if let Some(icon) = self.icon(value, span) {
                    patch.icon = Some(icon);
                }
            }
            "notation" => patch.notation = Some(tidy(value)),
            "iconPosition" => match IconPosition::parse(value) {
                Some(position) => patch.icon_position = Some(position),
                None => {
                    self.error(span, format!("'{value}' is not a side: use {}.", one_of(IconPosition::NAMES)))
                }
            },
            // Only some of the icons LikeC4 bundles take a color.
            "iconColor" => {
                if self.color(value, span).is_some() {
                    self.report(
                        span,
                        Severity::Warning,
                        "'iconColor' is not supported yet; an icon is drawn in its own colors.".into(),
                    );
                }
            }
            "sizing" => match value {
                "auto" => {}
                "fixed" => self.report(
                    span,
                    Severity::Warning,
                    "'sizing fixed' is not supported yet; a box grows to fit its words.".into(),
                ),
                _ => self.error(span, format!("'{value}' is not a sizing: use auto or fixed.")),
            },
            _ => self.error(span, format!("Unknown style property '{key}'.")),
        }
    }

    /// The view a relationship's or a step's `navigateTo` names, noted to
    /// be checked when every view is known.
    fn goes_to(&mut self, props: &StyleProps) -> Option<String> {
        let (_, view, span) = props.0.iter().rev().find(|(key, ..)| key == "navigateTo")?;
        self.goes_to.push((view.clone(), *span));
        Some(view.clone())
    }

    /// What a line's `style { }` says, as `element_patch` for a box's.
    fn relation_patch(&mut self, props: &StyleProps) -> RelationPatch {
        let mut patch = RelationPatch::default();
        for (key, value, span) in &props.0 {
            self.relation_prop(&mut patch, key, value, *span);
        }
        patch
    }

    fn relation_prop(&mut self, patch: &mut RelationPatch, key: &str, value: &str, span: Span) {
        match key {
            "color" => {
                if let Some(color) = self.color(value, span) {
                    patch.color = Some(color);
                }
            }
            "line" => {
                if let Some(line) = self.line(value, span, false) {
                    patch.line = Some(line);
                }
            }
            "head" | "tail" => match Arrow::parse(value) {
                Some(arrow) if key == "head" => patch.head = Some(arrow),
                Some(arrow) => patch.tail = Some(arrow),
                None => {
                    self.error(span, format!("Unknown arrow '{value}': use {}.", one_of(Arrow::NAMES)))
                }
            },
            // Not looks: what a legend says, and see `goes_to`.
            "notation" | "navigateTo" => {}
            "multiple" => self.report(
                span,
                Severity::Warning,
                "'multiple' on a relationship is not supported yet; relationships between the same two boxes are drawn as one line.".into(),
            ),
            _ => self.error(span, format!("Unknown relationship property '{key}'.")),
        }
    }

    /// What `include a with { }` says of the boxes it names, in one view:
    /// their words as written, and looks as a `style { }` has them.
    fn element_with(&mut self, props: &StyleProps) -> Option<ElementWith> {
        if props.0.is_empty() {
            return None;
        }
        let mut with = ElementWith::default();
        for (key, value, span) in &props.0 {
            match key.as_str() {
                "title" => with.title = Some(value.clone()),
                "description" | "summary" => with.description = Some(value.clone()),
                "technology" => with.technology = Some(value.clone()),
                "notation" => with.notation = Some(value.clone()),
                // Whether there is such a view is seen when it is drawn.
                "navigateTo" => with.navigate_to = Some(value.clone()),
                _ => self.element_prop(&mut with.look, key, value, *span),
            }
        }
        Some(with)
    }

    /// What `include a -> b with { }` says of the lines it draws.
    fn relation_with(&mut self, props: &StyleProps) -> Option<RelationWith> {
        if props.0.is_empty() {
            return None;
        }
        let mut with = RelationWith::default();
        for (key, value, span) in &props.0 {
            match key.as_str() {
                "title" => with.title = Some(value.trim().to_string()),
                "technology" => with.technology = Some(value.trim().to_string()),
                "notation" => with.notation = Some(value.trim().to_string()),
                // Read, and not drawn.
                "description" | "notes" => {}
                _ => self.relation_prop(&mut with.look, key, value, *span),
            }
        }
        with.navigate_to = self.goes_to(props);
        Some(with)
    }

    fn elements(&mut self, items: &[ModelItem], scope: Scope) {
        for item in items {
            match item {
                ModelItem::Element(def) => self.element(def, scope),
                ModelItem::Extend { .. } | ModelItem::Relation(_) | ModelItem::ExtendRelation(_) => {}
            }
        }
        // `extend` after the elements beside it, so it can come first in
        // the file.
        for item in items {
            if let ModelItem::Extend { target, more } = item {
                match self.resolve(target, scope) {
                    Some(i) => {
                        // More of the same element: its tags once each,
                        // its metadata and links added to.
                        let el = &mut self.model.tree_mut(scope.tree).elements[i];
                        for tag in &more.tags {
                            if !el.tags.contains(tag) {
                                el.tags.push(tag.clone());
                            }
                        }
                        el.metadata.extend(more.metadata.iter().cloned());
                        el.links.extend(
                            more.links
                                .iter()
                                .map(|(url, title)| (url.clone(), title.clone().unwrap_or_default())),
                        );
                        self.elements(&more.items, scope.within(i));
                    }
                    None => {
                        let what = scope.tree.noun();
                        self.error(target.span, format!("There is no {what} '{}' to extend.", target.text()))
                    }
                }
            }
        }
    }

    fn element(&mut self, def: &ElementDef, scope: Scope) {
        let (tree, parent) = (scope.tree, scope.inside);
        let fqn = match parent {
            Some(p) => format!("{}.{}", self.model.tree(tree).elements[p].fqn, def.name),
            None => def.name.clone(),
        };
        if self.model.tree(tree).by_fqn.contains_key(&fqn) {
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
        let mut tags = specs.get(&def.kind).map(|spec| spec.tags.clone()).unwrap_or_default();
        tags.extend(def.tags.iter().filter(|t| !tags.contains(t)).cloned().collect::<Vec<_>>());
        let (mut style, kind_technology, kind_notation) = match specs.get(&def.kind) {
            Some(spec) => (spec.style.clone(), spec.technology.clone(), spec.notation.clone()),
            None => {
                let known: Vec<_> = specs.keys().cloned().collect();
                // What it is called, and how its kind is specified.
                let (what, word) = match tree {
                    TreeKind::Logical => (tree.noun(), "element"),
                    TreeKind::Deployment => (tree.noun(), "deploymentNode"),
                };
                let hint = if known.is_empty() {
                    format!("Add it: specification {{ {word} {} }}.", def.kind)
                } else {
                    format!("The kinds specified are: {}.", known.join(", "))
                };
                self.error(def.span, format!("Unknown {what} kind '{}'. {hint}", def.kind));
                (ElementStyle::default(), None, None)
            }
        };
        self.element_patch(&def.style).apply(&mut style);
        let mut description = tidy(def.description.as_deref().unwrap_or_default());
        if description.is_empty()
            && let Some((path, span)) = &def.description_file
            && let Some(text) = self.description_file(path, *span)
        {
            description = tidy(&text);
        }
        let index = self.add(
            tree,
            def,
            Element {
                fqn,
                name: def.name.clone(),
                kind: def.kind.clone(),
                title: def
                    .title
                    .as_deref()
                    .map(tidy)
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| def.name.clone()),
                description,
                summary: tidy(def.summary.as_deref().unwrap_or_default()),
                technology: tidy(
                    def.technology.as_deref().or(kind_technology.as_deref()).unwrap_or_default(),
                ),
                notation: tidy(def.notation.as_deref().or(kind_notation.as_deref()).unwrap_or_default()),
                tags,
                links: def
                    .links
                    .iter()
                    .map(|(url, title)| (url.clone(), title.clone().unwrap_or_default()))
                    .collect(),
                metadata: def.metadata.clone(),
                parent,
                children: Vec::new(),
                style,
                origin: self.origin(def.span, def.end),
                instance_of: None,
            },
        );
        // Its kind, as written, means what the specification defines.
        if self.specs(tree).contains_key(&def.kind) {
            self.references.push(Reference {
                file: self.file_name(def.span),
                line: def.kind_span.line,
                col: def.kind_span.col,
                len: def.kind.chars().count() as u32,
                to: tree.kind_target(&def.kind),
            });
        }
        self.elements(&def.items, scope.within(index));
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
        self.references.push(Reference {
            file: self.file_name(def.span),
            line: def.span.line,
            col: def.span.col,
            len: def.name.chars().count() as u32,
            to: kind.target(index),
        });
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
        let mut description = tidy(def.description.as_deref().unwrap_or_default());
        if description.is_empty()
            && let Some((path, span)) = &def.description_file
            && let Some(text) = self.description_file(path, *span)
        {
            description = tidy(&text);
        }
        let said = |own: &Option<String>, its: &str| match own.as_deref().map(tidy) {
            Some(text) if !text.is_empty() => text,
            _ => its.to_string(),
        };
        let mut tags = base.tags.clone();
        tags.extend(def.tags.iter().filter(|t| !base.tags.contains(t)).cloned());
        let mut links = base.links.clone();
        links.extend(def.links.iter().map(|(url, title)| (url.clone(), title.clone().unwrap_or_default())));
        // A name of its own is one more name; `instanceOf a.b` alone is
        // named where the element is, which already means the element.
        let named = of.spans.last() != Some(&def.span);
        let instance = Element {
            fqn,
            name: def.name.clone(),
            kind: base.kind.clone(),
            title: said(&def.title, &base.title),
            // What it says of itself is said instead of the element's
            // summary too.
            summary: if description.is_empty() {
                said(&def.summary, &base.summary)
            } else {
                tidy(def.summary.as_deref().unwrap_or_default())
            },
            description: if description.is_empty() { base.description.clone() } else { description },
            technology: said(&def.technology, &base.technology),
            notation: said(&def.notation, &base.notation),
            tags,
            links,
            // Metadata of its own is instead of the element's.
            metadata: if def.metadata.is_empty() { base.metadata.clone() } else { def.metadata.clone() },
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
            let around = |mut i: usize| {
                let mut chain = Vec::new();
                while let Some(p) = deployment.elements[i].parent {
                    chain.push(p);
                    i = p;
                }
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

    /// What a name means where it is written; if nothing, that is said.
    fn find(&mut self, reference: &Ref, scope: Scope) -> Option<usize> {
        let mut found = self.resolve(reference, scope);
        // Something inside a deployed instance: `vm.db.log`, where `db`
        // is an instance of an element with a `log` in it.
        if found.is_none() && scope.tree == TreeKind::Deployment {
            for cut in (1..reference.parts.len()).rev() {
                let Some(i) = self.model.deployment.resolve(&reference.parts[..cut], scope.inside) else {
                    continue;
                };
                let inside = self.model.deployment.elements[i]
                    .instance_of
                    .and_then(|of| self.model.logical.descend(of, &reference.parts[cut..]));
                if inside.is_some() {
                    let head = Ref {
                        parts: reference.parts[..cut].to_vec(),
                        span: reference.span,
                        spans: reference.spans[..cut].to_vec(),
                    };
                    self.refer(TreeKind::Deployment, &head, i);
                    self.report(
                        reference.spans[cut],
                        Severity::Warning,
                        format!(
                            "Naming something inside a deployed instance ('{}') is not supported yet; the instance '{}' as a whole is meant.",
                            reference.parts[cut..].join("."),
                            self.model.deployment.elements[i].fqn
                        ),
                    );
                    found = Some(i);
                    break;
                }
            }
        }
        if found.is_none() {
            let name = reference.text();
            let last = reference.parts.last().expect("a reference has a part");
            let similar: Vec<_> = self
                .model
                .tree(scope.tree)
                .elements
                .iter()
                .filter(|e| e.name == *last)
                .map(|e| e.fqn.clone())
                .take(3)
                .collect();
            let hint = if similar.is_empty() {
                String::new()
            } else {
                format!(" Did you mean {}?", similar.join(" or "))
            };
            let what = scope.tree.noun();
            self.error(reference.span, format!("There is no {what} '{name}'.{hint}"));
        }
        found
    }

    fn relations(&mut self, items: &[ModelItem], scope: Scope) {
        for item in items {
            match item {
                ModelItem::Element(def) => {
                    let fqn = match scope.inside {
                        Some(p) => format!("{}.{}", self.model.tree(scope.tree).elements[p].fqn, def.name),
                        None => def.name.clone(),
                    };
                    // A duplicate was reported and dropped, and its body with it.
                    if let Some(&i) = self.model.tree(scope.tree).by_fqn.get(&fqn) {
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
                        Some(reference) => self.find(reference, scope),
                        None => {
                            if scope.inside.is_none() {
                                self.error(
                                    def.span,
                                    "A relationship outside any element needs a source: a -> b.".into(),
                                );
                            }
                            scope.inside
                        }
                    };
                    let target = self.find(&def.target, scope);
                    let (Some(source), Some(target)) = (source, target) else { continue };
                    if source == target {
                        self.error(def.span, "A relationship needs two different elements.".into());
                        continue;
                    }
                    // What its kind says of every relationship of that
                    // kind: said again here, it is this one's instead;
                    // tags are both.
                    let of_kind = def.kind.as_ref().and_then(|kind| self.rel_kinds.get(kind));
                    let kind_title = of_kind.and_then(|spec| spec.title.clone());
                    let kind_description = of_kind.and_then(|spec| spec.description.clone());
                    let mut tags = of_kind.map(|spec| spec.tags.clone()).unwrap_or_default();
                    tags.extend(def.tags.iter().filter(|t| !tags.contains(t)).cloned().collect::<Vec<_>>());
                    let (mut style, kind_technology, kind_notation) = match &def.kind {
                        None => (RelationStyle::default(), None, None),
                        Some(kind) => match self.rel_kinds.get(kind) {
                            Some(spec) => {
                                (spec.style.clone(), spec.technology.clone(), spec.notation.clone())
                            }
                            None => {
                                self.error(
                                    def.span,
                                    format!(
                                        "Unknown relationship kind '{kind}'. Add it: specification {{ relationship {kind} }}."
                                    ),
                                );
                                (RelationStyle::default(), None, None)
                            }
                        },
                    };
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
                        kind: def.kind.clone(),
                        title: tidy(def.title.as_deref().or(kind_title.as_deref()).unwrap_or_default()),
                        description: tidy(
                            def.description.as_deref().or(kind_description.as_deref()).unwrap_or_default(),
                        ),
                        technology: tidy(
                            def.technology.as_deref().or(kind_technology.as_deref()).unwrap_or_default(),
                        ),
                        notation: tidy(
                            def.notation.as_deref().or(kind_notation.as_deref()).unwrap_or_default(),
                        ),
                        tags,
                        metadata: def.metadata.clone(),
                        links: def
                            .links
                            .iter()
                            .map(|(url, title)| (url.clone(), title.clone().unwrap_or_default()))
                            .collect(),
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
                    let fqn = match scope.inside {
                        Some(p) => format!("{}.{}", self.model.tree(scope.tree).elements[p].fqn, def.name),
                        None => def.name.clone(),
                    };
                    if let Some(&i) = self.model.tree(scope.tree).by_fqn.get(&fqn) {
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
                    let source = def.source.as_ref().and_then(|r| self.find(r, scope));
                    let target = self.find(&def.target, scope);
                    let (Some(source), Some(target)) = (source, target) else { continue };
                    let title = def.title.as_deref().map(tidy);
                    let mut found = false;
                    for rel in &mut self.model.tree_mut(scope.tree).relations {
                        if rel.source != source
                            || rel.target != target
                            || rel.kind != def.kind
                            || title.as_ref().is_some_and(|t| *t != rel.title)
                        {
                            continue;
                        }
                        found = true;
                        for tag in &def.tags {
                            if !rel.tags.contains(tag) {
                                rel.tags.push(tag.clone());
                            }
                        }
                        rel.metadata.extend(def.metadata.iter().cloned());
                        rel.links.extend(
                            def.links
                                .iter()
                                .map(|(url, title)| (url.clone(), title.clone().unwrap_or_default())),
                        );
                    }
                    if !found {
                        self.error(
                            def.span,
                            "There is no such relationship to extend: name the same two elements, the same kind and the same title as where it is written.".into(),
                        );
                    }
                }
            }
        }
    }

    /// A view as it is written, but for its rules (see `view_rules`): its
    /// place among the views, unless it cannot be one of them.
    fn view(&mut self, def: &ViewDef) -> Option<usize> {
        let of = match &def.of {
            Some(reference) => Some(self.find(reference, Scope::ELEMENTS)?),
            None => None,
        };
        let id = match (&def.id, of) {
            (Some(id), _) => id.clone(),
            // An unnamed view is named after what it shows.
            (None, Some(i)) => self.model.elements[i].fqn.replace('.', "_"),
            (None, None) => "index".to_string(),
        };
        if self.model.views.iter().any(|v| v.id == id) {
            self.error(def.span, format!("There is already a view '{id}'."));
            return None;
        }
        let title = match (&def.title, of) {
            (Some(title), _) => tidy(title),
            (None, Some(i)) => self.model.elements[i].title.clone(),
            (None, None) if id == "index" && !def.kind.is_deployment() => "Landscape".to_string(),
            (None, None) => id.clone(),
        };
        let mut steps = Vec::new();
        let mut fragments = Vec::new();
        self.step_items(&def.steps, &mut steps, &mut fragments, &mut Numbers::default(), None, 0);
        // A block none of whose steps could be read is not there.
        for fragment in &mut fragments {
            fragment.sections.retain(|s| s.first < s.end);
        }
        fragments.retain(|f| !f.sections.is_empty());
        self.model.views.push(View {
            id,
            title,
            description: tidy(def.description.as_deref().unwrap_or_default()),
            of,
            origin: Some(self.origin(def.span, def.end)),
            shared: Vec::new(),
            rules: Vec::new(),
            extends: def.extends.clone(),
            kind: def.kind,
            steps,
            fragments,
            include_ancestors: def.include_ancestors,
        });
        Some(self.model.views.len() - 1)
    }

    /// The rules of the view at `at`, once every view is known and has
    /// what it extends: each name in them is looked for from the element
    /// the view is of, as it will be when the view is computed.
    fn view_rules(&mut self, at: usize, def: &ViewDef, shared: &[Rule]) {
        // What a `views` block says of all its views, and what `global`
        // blocks name, are about elements: LikeC4 has neither in a
        // deployment view.
        let mut rules = def.rules.clone();
        let mut shared = shared;
        if def.kind.is_deployment() {
            shared = &[];
            let mut found = Vec::new();
            without_globals(&mut rules, &mut found);
            for span in found {
                self.report(
                    span,
                    Severity::Warning,
                    "Global styles and predicates in a deployment view are not supported yet; this one is ignored.".into(),
                );
            }
        }
        let tree = if def.kind.is_deployment() { TreeKind::Deployment } else { TreeKind::Logical };
        let scope = Scope { tree, inside: self.model.views[at].of };
        let rules: Vec<Rule> = rules.iter().map(|rule| self.rule(rule, scope)).collect();
        let view = &mut self.model.views[at];
        view.shared = shared.to_vec();
        view.rules = rules;
    }

    /// The steps written in `items`, in order, and the blocks they are in.
    /// `inside` is the block the items are written in (its kind, and its
    /// place in `fragments`), `depth` how many blocks that is inside.
    fn step_items(
        &mut self,
        items: &[ast::StepItem],
        steps: &mut Vec<Step>,
        fragments: &mut Vec<ViewFragment>,
        numbers: &mut Numbers,
        inside: Option<(Option<FragmentKind>, usize)>,
        depth: usize,
    ) {
        const ONLY_BRANCHES: &str = "Only 'when' and 'else' go in an 'alt': write this inside one of them, as in alt { when 'ok' { a -> b } else { a -> c } }.";
        let alt = inside.filter(|(kind, _)| *kind == Some(FragmentKind::Alt)).map(|(_, at)| at);
        // The `try` a `catch` or `finally` written next carries on.
        let mut trying: Option<usize> = None;
        for item in items {
            let from = steps.len();
            let block = match item {
                ast::StepItem::One(def) => {
                    trying = None;
                    if let Some(step) = self.step(def, numbers.next()) {
                        numbers.taken();
                        steps.push(step);
                    }
                    // Still drawn, as a part of the `alt` with no name.
                    if let Some(alt) = alt {
                        self.error(def.span, ONLY_BRANCHES.into());
                        fragments[alt].sections.push(ViewSection {
                            word: String::new(),
                            title: String::new(),
                            first: from,
                            end: steps.len(),
                        });
                    }
                    continue;
                }
                ast::StepItem::Block(block) => block,
            };
            let word = block.word;
            let title = tidy(block.title.as_deref().unwrap_or_default());
            let section = |word: &str| ViewSection {
                word: word.to_string(),
                title: title.clone(),
                first: from,
                end: from,
            };
            // Where its steps go: a part of the block it is in or follows,
            // or a block of its own.
            let (fragment, own) = match (word, alt, trying) {
                (StepWord::When | StepWord::Else, Some(alt), _) => {
                    fragments[alt].sections.push(section(if word == StepWord::Else { "else" } else { "" }));
                    (alt, false)
                }
                (StepWord::Catch | StepWord::Finally, None, Some(tried)) => {
                    fragments[tried].sections.push(section(word.name()));
                    (tried, false)
                }
                _ => {
                    match word {
                        _ if alt.is_some() => self.error(block.span, ONLY_BRANCHES.into()),
                        StepWord::When | StepWord::Else => self.error(
                            block.span,
                            format!("'{}' is a branch of 'alt': write it inside 'alt {{ }}', or use 'opt' for steps that only sometimes happen.", word.name()),
                        ),
                        StepWord::Catch | StepWord::Finally => self.error(
                            block.span,
                            format!("'{}' carries on a 'try': write it right after the '}}' of a 'try {{ }}'.", word.name()),
                        ),
                        StepWord::Parallel if matches!(inside, Some((Some(FragmentKind::Parallel), _))) => self.error(
                            block.span,
                            "A 'parallel' block cannot be directly inside another: its steps already happen at once. Take the inner 'parallel' away.".into(),
                        ),
                        _ => {}
                    }
                    // A branch that is astray is drawn as steps that only
                    // sometimes happen, which is what it means.
                    let kind = FragmentKind::of(word).unwrap_or(FragmentKind::Opt);
                    // An `alt` has only its branches' parts.
                    let sections = if kind == FragmentKind::Alt { Vec::new() } else { vec![section("")] };
                    fragments.push(ViewFragment { kind, depth, sections });
                    (fragments.len() - 1, true)
                }
            };
            let kind = fragments[fragment].kind;
            trying = (kind == FragmentKind::Try).then_some(fragment);
            // The steps of a `parallel` share a number: `3.1`, `3.2`.
            let together = kind == FragmentKind::Parallel && numbers.part.is_none();
            if together {
                numbers.part = Some(0);
            }
            // What is in a branch is one block deeper than its `alt`.
            let deeper = fragments[fragment].depth + 1;
            // What is written in a branch is in the branch, not in its `alt`.
            let around = own.then_some(kind);
            self.step_items(&block.items, steps, fragments, numbers, Some((around, fragment)), deeper);
            if together {
                numbers.part = None;
            }
            // The part these steps went to ends here. (An `alt`'s parts
            // are its branches', which ended as each was read.)
            if !(own && kind == FragmentKind::Alt)
                && let Some(last) = fragments[fragment].sections.last_mut()
            {
                last.end = steps.len();
            }
            // Something astray in an `alt` is a part of it all the same.
            if own && let Some(alt) = alt {
                fragments[alt].sections.push(ViewSection {
                    word: String::new(),
                    title: String::new(),
                    first: from,
                    end: steps.len(),
                });
            }
        }
    }

    /// A step's ends and looks. Said like the relationship the model has
    /// between the two, unless the step says otherwise.
    fn step(&mut self, def: &ast::StepDef, number: String) -> Option<Step> {
        let source = self.find(&def.source, Scope::ELEMENTS);
        let target = self.find(&def.target, Scope::ELEMENTS);
        let (source, target) = (source?, target?);
        // To itself is a step (something it does by itself); to what it is
        // part of, or contains, is not.
        if self.model.is_ancestor(source, target) || self.model.is_ancestor(target, source) {
            self.error(def.span, "A step cannot go between an element and something inside it: name two elements side by side, or one twice for a step it takes alone.".into());
            return None;
        }
        // An answer going back is not the relationship that goes forward.
        let modelled = (!def.backward)
            .then(|| {
                let exact = self.model.relations.iter().find(|r| r.source == source && r.target == target);
                // Nothing inside an element speaks for a step it takes alone.
                exact.or_else(|| {
                    self.model.relations.iter().filter(|_| source != target).find(|r| {
                        self.model.is_ancestor_or_self(source, r.source)
                            && self.model.is_ancestor_or_self(target, r.target)
                    })
                })
            })
            .flatten();
        let (mut style, mut title, mut technology, mut notation) = match modelled {
            Some(r) => (r.style.clone(), r.title.clone(), r.technology.clone(), r.notation.clone()),
            None => (RelationStyle::default(), String::new(), String::new(), String::new()),
        };
        let modelled_goes_to = modelled.and_then(|r| r.navigate_to.clone());
        if let Some(kind) = &def.kind {
            match self.rel_kinds.get(kind) {
                Some(spec) => {
                    style = spec.style.clone();
                    if let Some(t) = &spec.technology {
                        technology = t.clone();
                    }
                    notation = spec.notation.clone().unwrap_or_default();
                }
                None => self.error(
                    def.span,
                    format!(
                        "Unknown relationship kind '{kind}'. Add it: specification {{ relationship {kind} }}."
                    ),
                ),
            }
        }
        self.relation_patch(&def.style).apply(&mut style);
        let navigate_to = self.goes_to(&def.style).or(modelled_goes_to);
        if let Some(t) = &def.title {
            title = tidy(t);
        }
        if let Some(t) = &def.technology {
            technology = tidy(t);
        }
        Some(Step {
            number,
            source,
            target,
            title,
            technology,
            notes: tidy(def.notes.as_deref().unwrap_or_default()),
            notation,
            style,
            navigate_to,
        })
    }

    /// A view's rule as the model keeps it: what its `style { }` and
    /// `with { }` say read once, here, and every name in it looked for, so a
    /// typo is reported where it is written rather than silently showing
    /// nothing.
    fn rule(&mut self, rule: &ViewRule, scope: Scope) -> Rule {
        match rule {
            ViewRule::Include(predicates) => {
                Rule::Include(predicates.iter().map(|p| self.predicate(p, scope)).collect())
            }
            ViewRule::Exclude(predicates) => {
                Rule::Exclude(predicates.iter().map(|p| self.predicate(p, scope)).collect())
            }
            ViewRule::Style { targets, style } => {
                let style = self.element_patch(style);
                for target in targets {
                    self.named(target, scope);
                }
                Rule::Style { targets: targets.clone(), style }
            }
            ViewRule::AutoLayout { direction, rank_gap, node_gap } => {
                Rule::AutoLayout { direction: *direction, rank_gap: *rank_gap, node_gap: *node_gap }
            }
            ViewRule::Group { title, style, rules } => {
                if let Some((.., span)) =
                    style.0.iter().find(|(key, value, _)| key == "multiple" && value == "true")
                {
                    self.report(
                        *span,
                        Severity::Warning,
                        "'multiple' on a group is not supported yet; its frame is drawn once.".into(),
                    );
                }
                let style = self.element_patch(style);
                let mut inside = Vec::new();
                for inner in rules {
                    if let ViewRule::Global { kind: GlobalKind::Style, span, .. } = inner {
                        self.error(
                            *span,
                            "A group holds what it includes: use 'global predicate' here, and 'global style' in the view itself.".into(),
                        );
                        continue;
                    }
                    inside.push(self.rule(inner, scope));
                }
                Rule::Group { title: title.clone(), style, rules: inside }
            }
            ViewRule::Rank { rank, targets } => {
                for target in targets {
                    // LikeC4 takes an element here to mean its instances.
                    if scope.tree == TreeKind::Deployment
                        && self.model.deployment.resolve(&target.parts, scope.inside).is_none()
                        && self.model.logical.resolve(&target.parts, None).is_some()
                    {
                        self.report(
                            target.span,
                            Severity::Warning,
                            format!(
                                "An element in a deployment view's 'rank' ('{}') is not supported yet; name its instances.",
                                target.text()
                            ),
                        );
                        continue;
                    }
                    self.find(target, scope);
                }
                Rule::Rank { rank: *rank, targets: targets.clone() }
            }
            ViewRule::Global { name, kind, span } => {
                if !self.model.globals.contains_key(&(*kind, name.clone())) {
                    let what = kind.noun();
                    let known: Vec<&str> = self.model.global_names(*kind).collect();
                    let hint = if known.is_empty() {
                        "Define it in a 'global { }' block.".to_string()
                    } else {
                        format!("The ones defined are: {}.", known.join(", "))
                    };
                    self.error(*span, format!("There is no global {what} '{name}'. {hint}"));
                }
                Rule::Global { name: name.clone(), kind: *kind }
            }
        }
    }

    fn predicate(&mut self, predicate: &ast::Predicate, scope: Scope) -> Predicate {
        use ast::RelExpr;
        match predicate {
            ast::Predicate::Element { expr, cond, with } => {
                let with = self.element_with(with);
                self.named(expr, scope);
                Predicate::Element { expr: expr.clone(), cond: cond.clone(), with }
            }
            ast::Predicate::Relation(rel, cond, with) => {
                let with = self.relation_with(with);
                match rel {
                    RelExpr::Direct(a, b) => {
                        self.named(a, scope);
                        self.named(b, scope);
                    }
                    RelExpr::Incoming(e) | RelExpr::Outgoing(e) | RelExpr::InOut(e) => self.named(e, scope),
                }
                Predicate::Relation { rel: rel.clone(), cond: cond.clone(), with }
            }
        }
    }

    /// Looks for the element an expression names, if it names one.
    fn named(&mut self, expr: &ast::ElementExpr, scope: Scope) {
        use ast::ElementExpr as E;
        match expr {
            E::Ref(r) | E::Children(r) | E::Descendants(r) | E::Expanded(r) => {
                self.find(r, scope);
            }
            E::Wildcard | E::Kind { .. } | E::Tag { .. } => {}
        }
    }

    /// `view b extends a`: b shows what a does, then applies its own rules
    /// (the rules are joined when the view is computed). Here: check the
    /// base exists, and take over what it is a view of.
    fn extends(&mut self) {
        for _ in 0..self.model.views.len() {
            for i in 0..self.model.views.len() {
                let Some((base, _)) = self.model.views[i].extends.clone() else { continue };
                let base_of = self.model.view_def(&base).and_then(|v| v.of);
                if self.model.views[i].of.is_none() {
                    self.model.views[i].of = base_of;
                }
            }
        }
        for i in 0..self.model.views.len() {
            let Some((base, span)) = self.model.views[i].extends.clone() else { continue };
            if self.model.view_def(&base).is_none() {
                let id = self.model.views[i].id.clone();
                self.error(span, format!("The view '{id}' extends '{base}', which does not exist."));
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/model.rs"]
mod tests;
