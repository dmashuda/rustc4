//! What the parser produces: the source, structured, with nothing resolved.

pub use crate::lexer::Span;
use crate::model::TreeKind;
use crate::style::words;
use crate::text::Text;

#[derive(Debug, Default)]
pub struct File {
    pub specs: Vec<SpecItem>,
    pub library_icons: Vec<String>,
    pub model: Vec<ModelItem>,
    /// What `deployment { }` blocks hold: nodes, the instances deployed to
    /// them, and relationships between those.
    pub deployment: Vec<ModelItem>,
    pub views: Vec<ViewDef>,
    /// Each `views` block, for what it says of all the views in it.
    pub views_blocks: Vec<ViewsBlock>,
    /// What `global { }` blocks define, for views to ask for by name.
    pub globals: Vec<GlobalDef>,
    pub imports: Vec<Import>,
    pub diffs: Vec<DiffDef>,
    /// Name (or arrow) and complete declaration, including a leading kind.
    pub declarations: Vec<(Span, std::ops::Range<Span>)>,
}

#[derive(Debug, Default)]
pub struct DiffDef {
    pub id: String,
    pub span: Span,
    pub block: std::ops::Range<Span>,
    pub complete: bool,
    pub promoted: Vec<(&'static str, std::ops::Range<Span>)>,
    pub words: Words,
    pub add: Vec<ModelItem>,
    pub remove: Vec<Removal>,
    pub views: Vec<ViewDef>,
}

#[derive(Debug)]
pub enum Removal {
    Element(Ref),
    Relation { source: Ref, target: Ref, kind: Option<String>, both: bool, title: String },
}

#[derive(Debug)]
pub struct Import {
    pub names: Vec<Ref>,
    pub project: Option<(String, Span)>,
}

/// A named set of rules from a `global { }` block: `style name * { }`,
/// `styleGroup name { }`, `predicateGroup name { }`.
#[derive(Debug)]
pub struct GlobalDef {
    pub name: String,
    pub span: Span,
    pub kind: GlobalKind,
    pub rules: Vec<ViewRule>,
}

/// What a `global { }` block names: styles, asked for with `global style`,
/// or what to include and exclude, asked for with `global predicate`. The
/// two have names of their own: there may be one of each called the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GlobalKind {
    Style,
    Predicate,
}

impl GlobalKind {
    /// What one is called, to whoever wrote it.
    pub(crate) fn noun(self) -> &'static str {
        match self {
            GlobalKind::Style => "style",
            GlobalKind::Predicate => "predicate group",
        }
    }
}

/// `key value` pairs from a `style { ... }` block, in order.
#[derive(Debug, Default, Clone)]
pub struct StyleProps(pub Vec<(String, String, Span)>);

#[derive(Debug)]
pub enum SpecItem {
    Element(KindDef),
    /// `deploymentNode name { ... }`: a kind of node of the deployment model.
    Node(KindDef),
    Relationship(KindDef),
    /// `tag name { color red }`: a tag, and the color it is shown in, as
    /// written (a color's name, `#rrggbb` or `rgb(r,g,b)`) and where.
    Tag {
        name: String,
        color: Option<(String, Span)>,
    },
    Color {
        name: String,
        value: String,
        span: Span,
    },
}

/// What something is said to be, in strings: an element, a relationship,
/// or a kind of either. Each is `None` where nothing is said.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Words {
    pub title: Option<String>,
    pub description: Option<Text>,
    /// What an element's box says, if not its description.
    pub summary: Option<Text>,
    pub technology: Option<String>,
    /// What it means, for a legend.
    pub notation: Option<String>,
}

impl Words {
    /// The properties that are one of these: `title 'Shop'`.
    pub const NAMES: [&'static str; 5] = ["title", "description", "summary", "technology", "notation"];

    /// What this says, and where it says nothing, what `base` says: an
    /// element's words over those of its kind.
    pub fn over(&self, base: &Words) -> Words {
        Words {
            title: self.title.clone().or_else(|| base.title.clone()),
            description: self.description.clone().or_else(|| base.description.clone()),
            summary: self.summary.clone().or_else(|| base.summary.clone()),
            technology: self.technology.clone().or_else(|| base.technology.clone()),
            notation: self.notation.clone().or_else(|| base.notation.clone()),
        }
    }

    /// What a property of one of those names says.
    pub fn set(&mut self, name: &str, value: Text) {
        let said = match name {
            "title" => &mut self.title,
            "description" => return self.description = Some(value),
            "summary" => return self.summary = Some(value),
            "technology" => &mut self.technology,
            "notation" => &mut self.notation,
            _ => return,
        };
        *said = Some(value.to_string());
    }
}

/// `element name { ... }` or `relationship name { ... }` in a
/// specification: what everything of that kind starts with.
#[derive(Debug, Default)]
pub struct KindDef {
    pub name: String,
    pub span: Span,
    pub style: StyleProps,
    pub words: Words,
    /// `descriptionFile ./a.md`: where its description is kept instead.
    pub description_file: Option<(String, Span)>,
    pub tags: Vec<String>,
    /// (url, title)
    pub links: Vec<(String, Option<String>)>,
    pub metadata: Vec<(String, String)>,
}

#[derive(Debug)]
pub enum ModelItem {
    Element(ElementDef),
    Relation(RelationDef),
    /// `extend a.b { ... }`: more of an element written elsewhere. Of
    /// `more`, its tags, metadata, links and what is inside it count, and
    /// a description, summary or technology the element does not have.
    Extend {
        target: Ref,
        more: Box<ElementDef>,
    },
    /// `extend a -> b 'title' { ... }`: more tags, metadata and links for
    /// a relationship written elsewhere, and a description or technology
    /// it does not have. Its ends, kind and title say which.
    ExtendRelation(RelationDef),
}

/// A dotted name as written: `cloud.backend.api`.
#[derive(Debug, Clone, Default)]
pub struct Ref {
    pub parts: Vec<String>,
    pub span: Span,
    /// Where each part is written.
    pub spans: Vec<Span>,
}

impl Ref {
    pub fn text(&self) -> String {
        self.parts.join(".")
    }
}

#[derive(Debug, Default)]
pub struct ElementDef {
    pub name: String,
    pub kind: String,
    /// Where its name is written.
    pub span: Span,
    pub kind_span: Span,
    /// The line it ends on: its closing `}`, or its last word.
    pub end: u32,
    pub words: Words,
    /// Which of `words` were written as properties in its body, and where:
    /// an `extend` may set only some, and only where they are missing.
    pub said: Vec<(String, Span)>,
    /// `descriptionFile ./a.md`: where its description is kept instead.
    pub description_file: Option<(String, Span)>,
    pub tags: Vec<String>,
    /// (url, title)
    pub links: Vec<(String, Option<String>)>,
    pub style: StyleProps,
    pub metadata: Vec<(String, String)>,
    pub items: Vec<ModelItem>,
    pub metadata_ranges: Vec<(String, std::ops::Range<Span>)>,
    /// `instanceOf a.b`, in a deployment: the element of the model this
    /// is a deployed instance of. Its `kind` is then empty.
    pub instance_of: Option<Ref>,
}

#[derive(Debug, Default)]
pub struct RelationDef {
    /// `None`: the element it is written inside.
    pub source: Option<Ref>,
    pub target: Ref,
    pub kind: Option<String>,
    pub span: Span,
    pub words: Words,
    /// The title written after its target, `a -> b 'title'`: in an
    /// `extend`, part of what says which relationship is meant.
    pub named: Option<String>,
    /// As an element's: which of `words` its body says, and where.
    pub said: Vec<(String, Span)>,
    /// `descriptionFile ./a.md`: where its description is kept instead.
    pub description_file: Option<(String, Span)>,
    pub tags: Vec<String>,
    pub style: StyleProps,
    pub metadata: Vec<(String, String)>,
    /// Written `a <-> b`: it goes both ways.
    pub both: bool,
    /// (url, title)
    pub links: Vec<(String, Option<String>)>,
}

words! {
    /// Which way an `autoLayout` goes.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    Direction {
        TopBottom = "TopBottom",
        BottomTop = "BottomTop",
        LeftRight = "LeftRight",
        RightLeft = "RightLeft",
    }
}

words! {
    /// How a view connects its boxes.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    Routing {
        #[default]
        Spline = "spline",
        Ortho = "ortho",
    }
}

impl Direction {
    /// Whether its rows are side by side, its lines going across.
    pub fn is_horizontal(self) -> bool {
        matches!(self, Direction::LeftRight | Direction::RightLeft)
    }
}

words! {
    /// What a `rank` block asks of the boxes it names.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    Rank {
        /// On one row.
        Same = "same",
        /// On the first row, or the last.
        Min = "min",
        Max = "max",
        /// The same, and nothing else on that row.
        Source = "source",
        Sink = "sink",
    }
}

words! {
    /// How a dynamic view is drawn: what `variant` says.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    Variant {
        Diagram = "diagram",
        Sequence = "sequence",
    }
}

/// `a, b or c`: every one of a few words, for saying which there are.
/// Each between `quote`s, if any.
pub(crate) fn any_of(words: &[&str], quote: &str) -> String {
    let quoted: Vec<String> = words.iter().map(|w| format!("{quote}{w}{quote}")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

/// A `views "folder" { }` block, for what it says of every view in it and
/// of no other.
#[derive(Debug, Default)]
pub struct ViewsBlock {
    /// The folder its views are listed in, as written: `Payments / Cards`.
    /// Empty for none.
    pub folder: String,
    /// The `style` rules written directly in it.
    pub styles: Vec<ViewRule>,
}

#[derive(Debug, Default)]
pub struct ViewDef {
    /// A declaration without a body is checked but has no diagram.
    pub has_body: bool,
    pub order: Option<u64>,
    pub id: Option<String>,
    pub of: Option<Ref>,
    pub extends: Option<(String, Span)>,
    pub span: Span,
    /// The line of its closing `}`.
    pub end: u32,
    /// Which `views` block of the file it is in: see [`File::views_blocks`].
    pub block: usize,
    /// As written, but for the escapes in it: a `\/` stays one, a slash
    /// that does not separate folders (see `load/views.rs`).
    pub title: Option<String>,
    pub description: Option<Text>,
    /// `descriptionFile ./a.md`: where its description is kept instead.
    pub description_file: Option<(String, Span)>,
    pub tags: Vec<String>,
    /// (url, title)
    pub links: Vec<(String, Option<String>)>,
    pub rules: Vec<ViewRule>,
    pub routing: Option<Routing>,
    pub kind: ViewKind,
    /// Of a dynamic view: what it shows.
    pub steps: Vec<StepItem>,
    /// Of a deployment view, `includeAncestors true`: every node around
    /// what it shows is shown.
    pub include_ancestors: bool,
}

/// What a view shows, which is also how it is written: `view`, `dynamic
/// view` or `deployment view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewKind {
    /// Elements, and the relationships the model has between them.
    #[default]
    Element,
    /// Its steps, in order, rather than the model's relationships.
    /// `sequence` (`variant sequence`): drawn with a line down from each
    /// participant, the steps one under another.
    Dynamic { sequence: bool },
    /// The deployment model: what it names are nodes and instances.
    Deployment,
}

impl ViewKind {
    pub fn is_dynamic(self) -> bool {
        matches!(self, ViewKind::Dynamic { .. })
    }

    pub fn is_sequence(self) -> bool {
        self == ViewKind::Dynamic { sequence: true }
    }

    pub fn is_deployment(self) -> bool {
        self == ViewKind::Deployment
    }

    /// The tree what it shows is from: the deployment model for a
    /// deployment view, the elements for any other.
    pub fn tree(self) -> TreeKind {
        if self.is_deployment() { TreeKind::Deployment } else { TreeKind::Logical }
    }
}

#[derive(Debug)]
pub enum StepItem {
    One(Box<StepDef>),
    Block(StepBlock),
}

/// `opt 'if not cached' { ... }`: steps that happen at once (`parallel`),
/// only sometimes (`opt`, a branch of `alt`, `catch`) or more than once
/// (`loop`), with whatever is written inside, blocks too.
#[derive(Debug)]
pub struct StepBlock {
    pub word: StepWord,
    pub title: Option<String>,
    pub items: Vec<StepItem>,
    pub span: Span,
}

words! {
    /// The word a block of steps starts with. `par` and `if` are LikeC4's
    /// shorter ways of writing two of them.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    StepWord {
        Parallel = "parallel" | "par",
        Opt = "opt",
        Loop = "loop",
        Alt = "alt",
        Break = "break",
        Try = "try",
        Critical = "critical",
        /// A branch of an `alt`.
        When = "when" | "if",
        Else = "else",
        /// What carries on a `try`.
        Catch = "catch",
        Finally = "finally",
    }
}

/// One step of a dynamic view: `a -> b 'title'`, or `a <- b` for an answer
/// going back.
#[derive(Debug, Default)]
pub struct StepDef {
    /// Where it starts and ends, whichever way it was written.
    pub source: Ref,
    pub target: Ref,
    /// Written `target <- source`.
    pub backward: bool,
    pub kind: Option<String>,
    pub span: Span,
    pub title: Option<String>,
    pub technology: Option<String>,
    pub description: Option<Text>,
    pub notes: Option<Text>,
    pub metadata: Vec<(String, String)>,
    pub style: StyleProps,
}

#[derive(Debug, Clone)]
pub enum ViewRule {
    Include(Vec<Predicate>),
    Exclude(Vec<Predicate>),
    Style {
        targets: Vec<ElementExpr>,
        style: StyleProps,
    },
    /// `autoLayout LeftRight 120 110 80`: direction and optional gaps
    /// between ranks, between boxes and beside top-level containers.
    AutoLayout {
        direction: Direction,
        rank_gap: Option<f64>,
        node_gap: Option<f64>,
        compound_gap: Option<f64>,
        routing: Option<Routing>,
    },
    /// `rank same { a, b }`: which row the boxes named are put in.
    Rank {
        rank: Rank,
        targets: Vec<ElementExpr>,
    },
    /// `group 'Title' { color amber; include a, b; group { } }`: a frame
    /// drawn around what its rules include. `rules` holds includes,
    /// excludes, `global predicate`s and further groups.
    Group {
        title: Option<String>,
        /// `color`, `border`, `opacity`, `multiple`: the frame's looks.
        style: StyleProps,
        rules: Vec<ViewRule>,
    },
    /// `global style name` / `global predicate name`: the rules a `global`
    /// block gave that name, here.
    Global {
        name: String,
        kind: GlobalKind,
        span: Span,
    },
}

/// Overrides in a view. Keep Markdown separate from plain style values.
#[derive(Debug, Clone, Default)]
pub struct WithProps {
    pub style: StyleProps,
    pub description: Option<Text>,
    pub notes: Option<Text>,
}

#[derive(Debug, Clone)]
pub enum Predicate {
    /// `with` holds overrides for just these elements in just this view:
    /// style keys, and `title`/`description`/`technology`.
    Element {
        expr: ElementExpr,
        /// `where ...`: only those of them this holds for.
        cond: Option<Condition>,
        with: WithProps,
    },
    Relation(RelExpr, Option<Condition>, WithProps),
}

/// What comes after `where`: `kind is service and not (tag is #old)`.
#[derive(Debug, Clone)]
pub enum Condition {
    Kind {
        of: Whose,
        name: String,
        eq: bool,
    },
    Tag {
        of: Whose,
        name: String,
        eq: bool,
    },
    /// `metadata.key is 'value'`; with no value, that the key is there.
    Metadata {
        of: Whose,
        key: String,
        value: Option<String>,
        eq: bool,
    },
    Not(Box<Condition>),
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
}

/// Whose kind, tag or metadata a condition asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// The element's, or the relationship's: `kind is x`.
    Own,
    /// `source.kind is x`, of a relationship's source.
    Source,
    /// `target.kind is x`
    Target,
}

impl Condition {
    /// Whether any part asks about a relationship's `source` or `target`.
    pub fn names_an_end(&self) -> bool {
        match self {
            Condition::Kind { of, .. } | Condition::Tag { of, .. } | Condition::Metadata { of, .. } => {
                *of != Whose::Own
            }
            Condition::Not(c) => c.names_an_end(),
            Condition::And(a, b) | Condition::Or(a, b) => a.names_an_end() || b.names_an_end(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ElementExpr {
    /// `*`
    Wildcard,
    /// `a.b`
    Ref(Ref),
    /// `a.b.*`
    Children(Ref),
    /// `a.b.**`
    Descendants(Ref),
    /// `a.b._`: the element and its children.
    Expanded(Ref),
    /// `element.kind = x` / `element.kind != x`
    Kind { name: String, eq: bool },
    /// `element.tag = #x` / `element.tag != #x`
    Tag { name: String, eq: bool },
}

#[derive(Debug, Clone)]
pub enum RelExpr {
    /// `-> x`
    Incoming(ElementExpr),
    /// `x ->`
    Outgoing(ElementExpr),
    /// `-> x ->`
    InOut(ElementExpr),
    /// `a -> b`
    Direct(ElementExpr, ElementExpr),
}

#[cfg(test)]
#[path = "../tests/ast.rs"]
mod tests;
