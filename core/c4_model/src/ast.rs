//! What the parser produces: the source, structured, with nothing resolved.

pub use crate::lexer::Span;

#[derive(Debug, Default)]
pub struct File {
    pub specs: Vec<SpecItem>,
    pub model: Vec<ModelItem>,
    /// What `deployment { }` blocks hold: nodes, the instances deployed to
    /// them, and relationships between those.
    pub deployment: Vec<ModelItem>,
    pub views: Vec<ViewDef>,
    /// For each `views` block, the `style` rules written directly in it:
    /// they apply to every view in that block, and no other.
    pub view_styles: Vec<Vec<ViewRule>>,
    /// What `global { }` blocks define, for views to ask for by name.
    pub globals: Vec<GlobalDef>,
    /// `import { a, b } from 'project'`: each name, where it was written.
    pub imports: Vec<Ref>,
}

/// A named set of rules from a `global { }` block: `style name * { }`,
/// `styleGroup name { }`, `predicateGroup name { }`.
#[derive(Debug)]
pub struct GlobalDef {
    pub name: String,
    pub span: Span,
    /// Asked for with `global style`; otherwise with `global predicate`.
    pub style: bool,
    pub rules: Vec<ViewRule>,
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
    Tag,
    Color {
        name: String,
        value: String,
        span: Span,
    },
}

/// `element name { ... }` or `relationship name { ... }` in a
/// specification: what everything of that kind starts with.
#[derive(Debug, Default)]
pub struct KindDef {
    pub name: String,
    pub span: Span,
    pub style: StyleProps,
    pub title: Option<String>,
    pub description: Option<String>,
    pub technology: Option<String>,
    /// What this kind means, for a legend.
    pub notation: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug)]
pub enum ModelItem {
    Element(ElementDef),
    Relation(RelationDef),
    /// `extend a.b { ... }`: more of an element written elsewhere. Of
    /// `more`, its tags, metadata, links and what is inside it count.
    Extend {
        target: Ref,
        more: Box<ElementDef>,
    },
    /// `extend a -> b 'title' { ... }`: more tags and metadata for a
    /// relationship written elsewhere. `more` says which, and what.
    ExtendRelation(RelationDef),
}

/// A dotted name as written: `cloud.backend.api`.
#[derive(Debug, Clone)]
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
    pub title: Option<String>,
    pub description: Option<String>,
    pub summary: Option<String>,
    /// `descriptionFile ./a.md`: where its description is kept instead.
    pub description_file: Option<(String, Span)>,
    pub technology: Option<String>,
    pub notation: Option<String>,
    pub tags: Vec<String>,
    /// (url, title)
    pub links: Vec<(String, Option<String>)>,
    pub style: StyleProps,
    pub metadata: Vec<(String, String)>,
    pub items: Vec<ModelItem>,
    /// `instanceOf a.b`, in a deployment: the element of the model this
    /// is a deployed instance of. Its `kind` is then empty.
    pub instance_of: Option<Ref>,
}

#[derive(Debug)]
pub struct RelationDef {
    /// `None`: the element it is written inside.
    pub source: Option<Ref>,
    pub target: Ref,
    pub kind: Option<String>,
    pub span: Span,
    pub title: Option<String>,
    pub description: Option<String>,
    pub technology: Option<String>,
    pub tags: Vec<String>,
    pub style: StyleProps,
    pub metadata: Vec<(String, String)>,
    pub notation: Option<String>,
    /// Written `a <-> b`: it goes both ways.
    pub both: bool,
    /// (url, title)
    pub links: Vec<(String, Option<String>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    TopBottom,
    BottomTop,
    LeftRight,
    RightLeft,
}

/// What a `rank` block asks of the boxes it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    /// On one row.
    Same,
    /// On the first row, or the last.
    Min,
    Max,
    /// The same, and nothing else on that row.
    Source,
    Sink,
}

#[derive(Debug)]
pub struct ViewDef {
    pub id: Option<String>,
    pub of: Option<Ref>,
    pub extends: Option<(String, Span)>,
    pub span: Span,
    /// The line of its closing `}`.
    pub end: u32,
    /// Which `views` block of the file it is in: see [`File::view_styles`].
    pub block: usize,
    pub title: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub rules: Vec<ViewRule>,
    /// `dynamic view`: the steps below are what it shows.
    pub dynamic: bool,
    /// `variant sequence`
    pub sequence: bool,
    pub steps: Vec<StepItem>,
    /// `deployment view`: what it names are deployment nodes and instances.
    pub deployment: bool,
    /// `includeAncestors true`: every node around what it shows is shown.
    pub include_ancestors: bool,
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
    /// As LikeC4 names it in full: `parallel` for `par`, `when` for `if`.
    pub word: String,
    pub title: Option<String>,
    pub items: Vec<StepItem>,
    pub span: Span,
}

/// One step of a dynamic view: `a -> b 'title'`, or `a <- b` for an answer
/// going back.
#[derive(Debug)]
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
    pub notes: Option<String>,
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
    /// `autoLayout LeftRight 120 110`: which way, then how far apart rows
    /// are, then how far apart the boxes in a row, if it says.
    AutoLayout {
        direction: Direction,
        rank_gap: Option<f64>,
        node_gap: Option<f64>,
    },
    /// `rank same { a, b }`: which row the boxes named are put in.
    Rank {
        rank: Rank,
        targets: Vec<Ref>,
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
        style: bool,
        span: Span,
    },
}

#[derive(Debug, Clone)]
pub enum Predicate {
    /// `with` holds overrides for just these elements in just this view:
    /// style keys, and `title`/`description`/`technology`.
    Element {
        expr: ElementExpr,
        /// `where ...`: only those of them this holds for.
        cond: Option<Condition>,
        with: StyleProps,
    },
    /// With `where`, only relationships it holds for count. The third is
    /// what `with { }` says of the lines it draws, in just this view.
    Relation(RelExpr, Option<Condition>, StyleProps),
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
