//! Computing a view: which elements and relationships a view shows.
//!
//! The model is a tree of elements with relationships between any two. A
//! view shows some of the elements; an element drawn with some of its
//! descendants also showing becomes a group around them. A relationship
//! is selected between the boxes visible at that step, so
//! `customer -> cloud.ui` appears in a landscape view as `customer -> cloud`.

use std::collections::BTreeMap;

use crate::text::Text;

use crate::ast::{
    Condition, Direction, ElementExpr, GlobalKind, Rank, Ref, RelExpr, StepWord, ViewKind, Whose,
};
use crate::model::{Model, Relation, Tree, View};
use crate::style::words;
use crate::style::{Arrow, ElementPatch, ElementStyle, Line, RelationPatch, RelationStyle};

/// One box of a view. The default is a plain one that says nothing.
#[derive(Debug, Clone, Default)]
pub struct ViewNode {
    /// The element's fully qualified name.
    pub id: String,
    /// The nearest ancestor that is also in the view.
    pub parent: Option<String>,
    pub kind: String,
    pub title: String,
    pub description: String,
    pub technology: String,
    /// What a legend says a box that looks like this is; empty for none.
    pub notation: String,
    pub tags: Vec<String>,
    /// How it looks here: as the model has it, then as the view says.
    pub style: ElementStyle,
    /// Whether any of its descendants are in the view: drawn as a group.
    pub group: bool,
    /// Another view of this element, to go to from here.
    pub navigate_to: Option<String>,
    /// Not an element: the frame of a view's `group`, around what the
    /// group includes. Its id is its own (`@group1`), and `group` is set.
    pub frame: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ViewEdge {
    /// The two directed links when a deployment arrow draws both.
    pub reciprocal: Option<Box<[ViewEdge; 2]>>,
    pub id: String,
    pub source: String,
    pub target: String,
    pub label: String,
    pub technology: String,
    /// Indexes into [`Model::relations`]: every relationship this line
    /// stands for.
    pub relations: Vec<usize>,
    /// How it looks here: as the relationship drawn does, then as the
    /// view says.
    pub style: RelationStyle,
    /// In a dynamic view, which step this is (`3`, `3.1`); empty otherwise.
    pub step: String,
    /// What a step says happens: what its label says after its number.
    /// Empty for any other line, whose label is all it says.
    pub title: String,
    /// The description in this view, including any override on a line or step.
    pub description: Text,
    /// What a step's `notes` say.
    pub notes: Text,
    /// A step's `metadata`; empty for any other line.
    pub metadata: Vec<(String, String)>,
    /// What a legend says a line that looks like this is; empty for none.
    pub notation: String,
    /// A view that shows more of what goes on along this line, to go to
    /// from here: a relationship's `navigateTo`.
    pub navigate_to: Option<String>,
}

words! {
    /// What a block of steps is: its name is what its frame says.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    FragmentKind {
        Opt = "opt",
        Loop = "loop",
        Parallel = "parallel",
        Break = "break",
        Critical = "critical",
        /// With a section for each `when`, and for its `else`.
        Alt = "alt",
        /// With a section for each `catch`, and for its `finally`.
        Try = "try",
    }
}

impl FragmentKind {
    /// The block a word starts; none for one that carries another on
    /// (`when`, `else`, `catch`, `finally`).
    pub(crate) fn of(word: StepWord) -> Option<FragmentKind> {
        Some(match word {
            StepWord::Opt => FragmentKind::Opt,
            StepWord::Loop => FragmentKind::Loop,
            StepWord::Parallel => FragmentKind::Parallel,
            StepWord::Break => FragmentKind::Break,
            StepWord::Critical => FragmentKind::Critical,
            StepWord::Alt => FragmentKind::Alt,
            StepWord::Try => FragmentKind::Try,
            StepWord::When | StepWord::Else | StepWord::Catch | StepWord::Finally => return None,
        })
    }
}

/// Steps of a dynamic view that are written in a block: `opt`, `loop`,
/// `parallel`, `break`, `critical`, or the several parts of `alt` (its
/// `when`s and `else`) and of `try` (with its `catch` and `finally`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewFragment {
    pub kind: FragmentKind,
    /// How many fragments it is inside.
    pub depth: usize,
    /// In order, one after another; at least one, none of them empty.
    pub sections: Vec<ViewSection>,
}

words! {
    /// A part of a fragment that carries it on, by the word it starts with.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    Branch {
        Else = "else",
        Catch = "catch",
        Finally = "finally",
    }
}

impl Branch {
    /// The part a word starts; none for a word that starts a block, and
    /// for a `when`, which says only when it happens.
    pub(crate) fn of(word: StepWord) -> Option<Branch> {
        match word {
            StepWord::Else => Some(Branch::Else),
            StepWord::Catch => Some(Branch::Catch),
            StepWord::Finally => Some(Branch::Finally),
            _ => None,
        }
    }
}

/// A run of steps in a fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewSection {
    /// What part of its fragment it is: `None` for the first or only one,
    /// and for a `when`.
    pub branch: Option<Branch>,
    /// When it happens, as written: `if not cached`.
    pub title: String,
    /// Its steps: from this one of [`ComputedView::edges`]...
    pub first: usize,
    /// ...up to, not including, this one.
    pub end: usize,
}

impl ViewSection {
    /// A part with no word and nothing said of when: these steps.
    pub(crate) fn plain(first: usize, end: usize) -> ViewSection {
        ViewSection { branch: None, title: String::new(), first, end }
    }

    /// The word it starts with: `else`, `catch`, `finally`, or nothing.
    pub fn word(&self) -> &'static str {
        self.branch.map_or("", Branch::name)
    }
}

#[derive(Debug, Clone)]
pub struct ComputedView {
    pub id: String,
    pub title: String,
    /// The folders it is listed in, as [`crate::View::folder`].
    pub folder: Vec<String>,
    pub description: String,
    pub direction: Direction,
    /// A direction chosen by an autoLayout rule, including inherited rules.
    pub explicit_direction: bool,
    /// How far apart rows are, and the boxes in a row, if the view says:
    /// `autoLayout TopBottom 120 110`.
    pub rank_gap: Option<f64>,
    pub node_gap: Option<f64>,
    /// What the view's `rank` blocks ask, in the order written.
    pub ranks: Vec<ViewRank>,
    /// Whether it shows elements, steps, or the deployment model.
    pub kind: ViewKind,
    /// Parents before their children.
    pub nodes: Vec<ViewNode>,
    pub edges: Vec<ViewEdge>,
    /// The blocks a dynamic view's steps are written in, each before
    /// those inside it.
    pub fragments: Vec<ViewFragment>,
}

impl ViewEdge {
    /// Links as declared, before sharing a drawn arrow.
    pub fn directions(&self) -> &[ViewEdge] {
        match &self.reciprocal {
            Some(pair) => pair.as_slice(),
            None => std::slice::from_ref(self),
        }
    }
}

impl ComputedView {
    /// Its folders and title as the viewer shows them: see [`crate::named`].
    pub fn named(&self) -> String {
        crate::model::named(&self.folder, &self.title)
    }

    /// Keep only participants and their visible containers. Order siblings by
    /// first appearance so later messages cannot split a container in two.
    pub fn taking_part(&self) -> ComputedView {
        let mut first = BTreeMap::new();
        for (i, end) in self.edges.iter().flat_map(|e| [&e.source, &e.target]).enumerate() {
            first.entry(end.as_str()).or_insert(i);
        }
        // A container addressed by a step needs its own lifeline.
        let mut order = first.clone();
        for node in self.nodes.iter().rev() {
            let Some(&pos) = order.get(node.id.as_str()) else { continue };
            if let Some(parent) = &node.parent {
                order.entry(parent.as_str()).and_modify(|p| *p = pos.min(*p)).or_insert(pos);
            }
        }
        let mut paths = BTreeMap::<String, (Option<String>, Vec<usize>)>::new();
        let mut groups = Vec::new();
        let mut actors = Vec::new();
        for mut node in self.nodes.iter().filter(|n| order.contains_key(n.id.as_str())).cloned() {
            let (parent, mut path) =
                node.parent.as_ref().and_then(|p| paths.get(p)).cloned().unwrap_or_default();
            node.parent = parent;
            node.group = !first.contains_key(node.id.as_str());
            if node.group {
                path.push(order[node.id.as_str()]);
                paths.insert(node.id.clone(), (Some(node.id.clone()), path));
                groups.push(node);
            } else {
                paths.insert(node.id.clone(), (node.parent.clone(), path.clone()));
                path.push(first[node.id.as_str()]);
                actors.push((path, node));
            }
        }
        actors.sort_by(|a, b| a.0.cmp(&b.0));
        groups.extend(actors.into_iter().map(|(_, node)| node));
        ComputedView { nodes: groups, ..self.clone() }
    }
}

/// `rank same { a, b }`, with the names resolved to nodes of the view.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewRank {
    pub rank: Rank,
    /// The ids of the nodes it names that the view shows, each once.
    pub nodes: Vec<String>,
}

/// A rule of a view as the model keeps it: what is written
/// (`ast::ViewRule`), with what each `style { }` and `with { }` says
/// already read. The names in it are found when the view is computed.
#[derive(Debug, Clone)]
pub(crate) enum Rule {
    Include(Vec<Predicate>),
    Exclude(Vec<Predicate>),
    Style {
        targets: Vec<ElementExpr>,
        style: ElementPatch,
    },
    AutoLayout {
        direction: Direction,
        rank_gap: Option<f64>,
        node_gap: Option<f64>,
    },
    Rank {
        rank: Rank,
        targets: Vec<Ref>,
    },
    /// A frame around what `rules` include: its looks are `style`.
    Group {
        title: Option<String>,
        style: ElementPatch,
        rules: Vec<Rule>,
    },
    /// The rules a `global` block gave that name, here.
    Global {
        name: String,
        kind: GlobalKind,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum Predicate {
    Element {
        expr: ElementExpr,
        cond: Option<Condition>,
        /// `with { }`, if it says anything.
        with: Option<ElementWith>,
    },
    Relation {
        rel: RelExpr,
        cond: Option<Condition>,
        with: Option<RelationWith>,
    },
}

/// What `include a with { }` says of the boxes it names, in just that view.
#[derive(Debug, Clone, Default)]
pub(crate) struct ElementWith {
    pub look: ElementPatch,
    pub title: Option<String>,
    /// What the box says under its title: `description`, or `summary`.
    pub description: Option<String>,
    pub technology: Option<String>,
    pub notation: Option<String>,
    /// As written: there may be no such view.
    pub navigate_to: Option<String>,
}

/// What `include a -> b with { }` says of the lines it draws.
#[derive(Debug, Clone, Default)]
pub(crate) struct RelationWith {
    pub look: RelationPatch,
    pub description: Option<Text>,
    pub title: Option<String>,
    pub technology: Option<String>,
    pub notation: Option<String>,
    pub navigate_to: Option<String>,
}

/// One relationship rule from an `exclude`, with its elements resolved.
enum RelFilter {
    Incoming(Vec<usize>),
    Outgoing(Vec<usize>),
    InOut(Vec<usize>),
    Direct(Vec<usize>, Vec<usize>),
}

/// The visible endpoints when a rule selected this declaration. Expanding a
/// different part of the model later must not move this line onto a new child.
#[derive(Clone, Copy)]
struct Connection {
    source: usize,
    target: usize,
}

struct Computing<'a> {
    /// The whole model, and the view of it being computed.
    whole: &'a Model,
    view: &'a View,
    /// What the view is of: the elements, or the deployment model.
    model: &'a Tree,
    deployment: bool,
    scope: Option<usize>,
    visible: Vec<bool>,
    /// Inferred containers and neighbours. Explicit selections win.
    implicit: Vec<bool>,
    /// Roots named by recursive deployment selectors.
    roots: Vec<usize>,
    /// The view's `group`s, outer before inner, and for each element the
    /// group it was included in.
    groups: Vec<Frame<'a>>,
    group_of: Vec<Option<usize>>,
    /// A relationship predicate selects individual declarations, even when
    /// several of them will share a single arrow.
    selected: Vec<Option<Connection>>,
    /// An excluded endpoint must not reappear as an arrow on its parent.
    hidden: Vec<bool>,
    /// What each `include x with { }` said of an element, in the order
    /// written.
    overrides: BTreeMap<usize, Vec<&'a ElementWith>>,
    /// Relationship exclusions apply to declarations, even after later includes.
    excluded: Vec<bool>,
    /// From `include a -> b with { }`: which relationships, and what is
    /// said of the lines that draw them, in the order written.
    restyled: Vec<(RelFilter, Option<Condition>, &'a RelationWith)>,
}

/// A `group` of a view.
struct Frame<'a> {
    title: &'a str,
    style: &'a ElementPatch,
    /// The group it is written in.
    parent: Option<usize>,
}

/// What a `where` condition can ask about one thing.
struct Facts<'a> {
    kind: &'a str,
    tags: &'a [String],
    metadata: &'a [(String, String)],
}

/// Whether a condition holds, given whose facts are whose. Asked about
/// something that is not there (an element has no `source`), it does not.
fn holds<'a>(cond: &Condition, facts: &dyn Fn(Whose) -> Option<Facts<'a>>) -> bool {
    match cond {
        Condition::Kind { of, name, eq } => facts(*of).is_some_and(|f| (f.kind == name) == *eq),
        Condition::Tag { of, name, eq } => facts(*of).is_some_and(|f| f.tags.contains(name) == *eq),
        Condition::Metadata { of, key, value, eq } => facts(*of).is_some_and(|f| {
            let found =
                f.metadata.iter().any(|(k, v)| k == key && value.as_ref().is_none_or(|want| v == want));
            found == *eq
        }),
        Condition::Not(inner) => !holds(inner, facts),
        Condition::And(a, b) => holds(a, facts) && holds(b, facts),
        Condition::Or(a, b) => holds(a, facts) || holds(b, facts),
    }
}

impl Model {
    pub fn view_ids(&self) -> Vec<&str> {
        self.views.iter().map(|v| v.id.as_str()).collect()
    }

    /// The rules of a view: what its `views` block says of every view,
    /// then its own, each with those it inherits first.
    fn rules_of<'a>(&'a self, view: &'a View) -> Vec<&'a Rule> {
        let mut rules = Vec::new();
        self.collect_rules(view, true, 0, &mut rules);
        self.collect_rules(view, false, 0, &mut rules);
        rules
    }

    fn collect_rules<'a>(&'a self, view: &'a View, shared: bool, depth: usize, rules: &mut Vec<&'a Rule>) {
        if depth < 16
            && let Some((base, _)) = &view.extends
            && let Some(base) = self.view_def(base)
        {
            self.collect_rules(base, shared, depth + 1, rules);
        }
        for rule in if shared { &view.shared } else { &view.rules } {
            match rule {
                // What a `global` block named, in its place.
                Rule::Global { name, kind } => {
                    rules.extend(self.globals.get(&(*kind, name.clone())).into_iter().flatten());
                }
                _ => rules.push(rule),
            }
        }
    }

    /// One rule that says what is in the view, in a group or not.
    fn apply<'a>(&'a self, c: &mut Computing<'a>, rule: &'a Rule, group: Option<usize>) {
        match rule {
            Rule::Include(predicates) => {
                for predicate in predicates {
                    c.include(predicate, group);
                }
            }
            Rule::Exclude(predicates) => {
                predicates.iter().for_each(|p| c.exclude(p));
            }
            Rule::Group { title, style, rules } => {
                let index = c.groups.len();
                c.groups.push(Frame { title: title.as_deref().unwrap_or_default(), style, parent: group });
                for rule in rules {
                    self.apply(c, rule, Some(index));
                }
            }
            // In a group: the predicates a `global` block named.
            Rule::Global { name, kind: GlobalKind::Predicate } => {
                for rule in self.globals.get(&(GlobalKind::Predicate, name.clone())).into_iter().flatten() {
                    self.apply(c, rule, group);
                }
            }
            _ => {}
        }
    }

    /// The nodes with the frames of the view's groups among them: each
    /// around what its group included, as far as that is not already
    /// inside something else the view shows. In a deployment view a frame
    /// goes inside the node its members share instead.
    fn framed(&self, c: &Computing, shown: &[usize], mut nodes: Vec<ViewNode>) -> Vec<ViewNode> {
        if c.groups.is_empty() {
            return nodes;
        }
        let tree = c.model;
        let slot = |i: usize| shown.iter().position(|&s| s == i).expect("a shown element has a node");
        let near = |i: usize| tree.elements[i].parent.and_then(|p| c.nearest_shown(p));
        // For each group, what it is directly around, and the node all of
        // those are in (none, among elements).
        let count = c.groups.len();
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut anchor: Vec<Option<usize>> = vec![None; count];
        for &i in shown {
            let Some(g) = c.group_of[i] else { continue };
            let around = near(i);
            if !c.deployment && around.is_some() {
                continue;
            }
            // One whose node is in the group too comes with that node.
            if around.is_some_and(|p| c.group_of[p] == Some(g)) {
                continue;
            }
            if members[g].is_empty() {
                anchor[g] = around;
            }
            if anchor[g] == around {
                members[g].push(i);
            }
        }
        // A group with nothing in it is not drawn, unless a group in it is;
        // then it is where that one is.
        let mut drawn: Vec<bool> = members.iter().map(|m| !m.is_empty()).collect();
        for g in (0..count).rev() {
            if let Some(p) = c.groups[g].parent.filter(|_| drawn[g])
                && !drawn[p]
            {
                drawn[p] = true;
                anchor[p] = anchor[g];
            }
        }
        let id = |g: usize| format!("@group{}", g + 1);
        let first = nodes.len();
        for g in (0..count).filter(|&g| drawn[g]) {
            let frame = &c.groups[g];
            let mut style =
                ElementStyle { color: "gray".into(), border: Line::Dashed, ..ElementStyle::default() };
            frame.style.apply(&mut style);
            let parent = match frame.parent {
                Some(p) if drawn[p] && anchor[p] == anchor[g] => Some(id(p)),
                _ => anchor[g].map(|a| tree.elements[a].fqn.clone()),
            };
            for &i in &members[g] {
                nodes[slot(i)].parent = Some(id(g));
            }
            nodes.push(ViewNode {
                id: id(g),
                parent,
                kind: "group".into(),
                title: frame.title.trim().to_string(),
                // A frame has a color, a border and a tint, and no more.
                style: ElementStyle {
                    color: style.color,
                    border: style.border,
                    opacity: style.opacity,
                    ..ElementStyle::default()
                },
                group: true,
                frame: true,
                ..ViewNode::default()
            });
        }
        // A node that had its own members taken into a frame inside it is
        // still around them.
        for g in (0..count).filter(|&g| drawn[g]) {
            if let Some(a) = anchor[g] {
                nodes[slot(a)].group = true;
            }
        }
        // Parents before their children again: a frame where the first
        // thing in it was.
        let mut key: Vec<usize> = (0..nodes.len()).collect();
        for n in (0..nodes.len()).rev() {
            let mut at = nodes[n].parent.clone();
            while let Some(p) = at {
                let Some(above) = nodes.iter().position(|x| x.id == p) else { break };
                key[above] = key[above].min(if n < first { n } else { key[n] });
                at = nodes[above].parent.clone();
            }
        }
        let mut order: Vec<usize> = Vec::new();
        fn place(of: Option<&str>, nodes: &[ViewNode], key: &[usize], order: &mut Vec<usize>) {
            let mut inside: Vec<usize> =
                (0..nodes.len()).filter(|&n| nodes[n].parent.as_deref() == of).collect();
            inside.sort_by_key(|&n| (key[n], n));
            for n in inside {
                order.push(n);
                place(Some(&nodes[n].id), nodes, key, order);
            }
        }
        place(None, &nodes, &key, &mut order);
        order.into_iter().map(|n| nodes[n].clone()).collect()
    }

    pub fn compute_view(&self, id: &str) -> Option<ComputedView> {
        let view = self.view_def(id)?;
        let mut c = Computing::new(self, view);
        let rules = self.rules_of(view);
        // A sequence reads across, unless the view says otherwise.
        let mut direction = if view.kind.is_dynamic() { Direction::LeftRight } else { Direction::TopBottom };
        let (mut rank_gap, mut node_gap) = (None, None);
        for rule in &rules {
            match rule {
                Rule::AutoLayout { direction: d, rank_gap: r, node_gap: n } => {
                    (direction, rank_gap, node_gap) = (*d, *r, *n);
                }
                Rule::Include(_) | Rule::Exclude(_) | Rule::Group { .. } => self.apply(&mut c, rule, None),
                Rule::Style { .. } | Rule::Global { .. } | Rule::Rank { .. } => {}
            }
        }
        if !view.kind.is_dynamic() {
            c.show_implicit(view.include_ancestors);
        }
        // Whatever a step is between is there, whatever else was said.
        for step in &view.steps {
            c.visible[step.source] = true;
            c.visible[step.target] = true;
        }

        // Nodes, in the model's order (parents first).
        let shown: Vec<usize> = (0..c.model.elements.len()).filter(|&i| c.visible[i]).collect();
        let nodes = shown.iter().map(|&i| c.node(i, &rules, &shown)).collect();
        let nodes = self.framed(&c, &shown, nodes);
        // Lines: the steps of a dynamic view; of any other, the
        // relationships.
        let mut edges = c.steps();
        if !view.kind.is_dynamic() {
            edges.extend(c.lifted());
        }
        Some(ComputedView {
            id: view.id.clone(),
            title: view.title.clone(),
            folder: view.folder.clone(),
            description: self.words(&view.description),
            direction,
            explicit_direction: rules.iter().any(|r| matches!(r, Rule::AutoLayout { .. })),
            rank_gap,
            node_gap,
            ranks: c.ranks(&rules),
            kind: view.kind,
            nodes,
            edges,
            // A step is an edge, in the same order.
            fragments: view.fragments.clone(),
        })
    }
}

/// What a `with { }` says in words, over what was there.
fn said(words: &Option<String>, had: &mut String) {
    if let Some(words) = words {
        had.clone_from(words);
    }
}

impl<'a> Computing<'a> {
    /// A view with nothing in it yet.
    fn new(whole: &'a Model, view: &'a View) -> Computing<'a> {
        let tree = whole.tree(view.kind.tree());
        Computing {
            whole,
            view,
            model: tree,
            deployment: view.kind.is_deployment(),
            scope: view.of,
            visible: vec![false; tree.elements.len()],
            roots: Vec::new(),
            implicit: vec![false; tree.elements.len()],
            groups: Vec::new(),
            group_of: vec![None; tree.elements.len()],
            selected: vec![None; tree.relations.len()],
            hidden: vec![false; tree.elements.len()],
            overrides: BTreeMap::new(),
            excluded: vec![false; tree.relations.len()],
            restyled: Vec::new(),
        }
    }

    /// The nearest thing showing that `i` is or is in.
    fn nearest_shown(&self, i: usize) -> Option<usize> {
        std::iter::once(i).chain(self.model.ancestors(i)).find(|&at| self.visible[at])
    }

    /// Unlike a box looking for its frame, an arrow cannot cross an exclusion.
    fn endpoint(&self, i: usize) -> Option<usize> {
        std::iter::once(i)
            .chain(self.model.ancestors(i))
            .take_while(|&x| !self.hidden[x])
            .find(|&x| self.visible[x])
    }

    /// Whether a line can go to a view: one there is, other than this one.
    fn goes(&self, id: &str) -> bool {
        id != self.view.id && self.whole.view_def(id).is_some()
    }

    /// The box of something that shows: as the model has it, then as the
    /// view's style rules say, in order, then as `include x with { }` does.
    fn node(&self, i: usize, rules: &[&Rule], shown: &[usize]) -> ViewNode {
        let tree = self.model;
        let el = &tree.elements[i];
        let mut style = el.style.clone();
        for rule in rules {
            if let Rule::Style { targets, style: props } = rule
                && targets.iter().any(|t| self.matches(t, i))
            {
                props.apply(&mut style);
            }
        }
        let around = el.parent.and_then(|p| self.nearest_shown(p));
        let mut node = ViewNode {
            id: el.fqn.clone(),
            parent: around.map(|p| tree.elements[p].fqn.clone()),
            kind: el.kind.clone(),
            title: el.title.clone(),
            description: self.whole.words(el.summary_or_description()),
            technology: el.technology.clone(),
            // What a style says it is, over what its kind does; what
            // `with` says, below, over both.
            notation: style.notation.clone().unwrap_or_else(|| el.notation.clone()),
            tags: el.tags.clone(),
            group: shown.iter().any(|&other| tree.is_ancestor(i, other)),
            // A view is of an element: nothing is a view of a node.
            navigate_to: self
                .whole
                .all_views()
                .filter(|_| !self.deployment)
                .find(|v| v.of == Some(i) && v.id != self.view.id)
                .map(|v| v.id.clone()),
            ..ViewNode::default()
        };
        for with in self.overrides.get(&i).into_iter().flatten() {
            with.look.apply(&mut style);
            said(&with.title, &mut node.title);
            said(&with.description, &mut node.description);
            said(&with.technology, &mut node.technology);
            said(&with.notation, &mut node.notation);
            if let Some(to) = with.navigate_to.as_ref().filter(|id| self.whole.view_def(id).is_some()) {
                node.navigate_to = Some(to.clone());
            }
        }
        node.style = style;
        node
    }

    /// A line for each step of the view, in order.
    fn steps(&self) -> Vec<ViewEdge> {
        let tree = self.model;
        let mut edges = Vec::new();
        for step in &self.view.steps {
            let (s, t) = (&tree.elements[step.source].fqn, &tree.elements[step.target].fqn);
            let relations = (0..tree.relations.len())
                .filter(|&r| {
                    let rel = &tree.relations[r];
                    if step.source == step.target {
                        return rel.source == step.source && rel.target == step.target;
                    }
                    tree.joins(rel, step.source, step.target)
                })
                .collect();
            edges.push(ViewEdge {
                reciprocal: None,
                id: format!("{s}->{t}#{}", step.number),
                source: s.clone(),
                target: t.clone(),
                label: if step.title.is_empty() {
                    step.number.clone()
                } else {
                    format!("{}. {}", step.number, step.title)
                },
                technology: step.technology.clone(),
                relations,
                style: step.style.clone(),
                step: step.number.clone(),
                title: step.title.clone(),
                description: step.description.clone(),
                notes: step.notes.clone(),
                metadata: step.metadata.clone(),
                notation: step.notation.clone(),
                navigate_to: step.navigate_to.clone().filter(|id| self.goes(id)),
            });
        }
        edges
    }

    /// Project selected relationships onto visible endpoints before merging
    /// labels, styles and links. Stop at an explicitly excluded boundary.
    fn lifted(&self) -> Vec<ViewEdge> {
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
        let mut links: Vec<ViewEdge> = Vec::with_capacity(by_ends.len());
        let mut forward = BTreeMap::<_, usize>::new();
        for ((a, b), relations) in by_ends {
            let source = tree.elements[a].fqn.clone();
            let target = tree.elements[b].fqn.clone();
            let mut edge = ViewEdge {
                id: format!("{source}->{target}"),
                source,
                target,
                relations,
                ..ViewEdge::default()
            };
            self.draw(&mut edge);
            // Share a deployment arrow only if selecting it can show the
            // same caption and description in both directions.
            if self.deployment {
                if let Some(&i) = forward.get(&(b, a))
                    && links[i].label == edge.label
                    && links[i].description == edge.description
                {
                    let other = &mut links[i];
                    let forward = other.clone();
                    if other.style.tail == Arrow::None {
                        other.style.tail = other.style.head;
                    }
                    other.relations.extend(&edge.relations);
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
            said(&with.notation, &mut edge.notation);
            if let Some(to) = with.navigate_to.as_ref().filter(|id| self.goes(id)) {
                edge.navigate_to = Some(to.clone());
            }
        }
        edge.style = style;
    }

    /// What each `rank` names, as far as it is still in the view.
    fn ranks(&self, rules: &[&Rule]) -> Vec<ViewRank> {
        let mut ranks: Vec<ViewRank> = Vec::new();
        for rule in rules {
            let Rule::Rank { rank, targets } = rule else { continue };
            let mut named: Vec<String> = Vec::new();
            for target in targets {
                let Some(i) = self.find(target).filter(|&i| self.visible[i]) else { continue };
                let id = &self.model.elements[i].fqn;
                if !named.contains(id) {
                    named.push(id.clone());
                }
            }
            if !named.is_empty() {
                ranks.push(ViewRank { rank: *rank, nodes: named });
            }
        }
        ranks
    }

    fn find(&self, reference: &Ref) -> Option<usize> {
        self.model.resolve(&reference.parts, self.scope)
    }

    fn connected(&self) -> Vec<bool> {
        let mut connected = vec![false; self.visible.len()];
        for (i, selection) in self.selected.iter().enumerate() {
            let Some(link) = selection else { continue };
            if !self.deployment && self.excluded[i] {
                continue;
            }
            connected[link.source] = true;
            connected[link.target] = true;
        }
        connected
    }

    /// Keep implicit containers that distinguish branches, but omit a
    /// single outer wrapper unless the view asks for all ancestors.
    fn show_implicit(&mut self, ancestors: bool) {
        let model = self.model;
        if !ancestors && !self.implicit.contains(&true) && !self.deployment {
            return;
        }
        // Deployment selectors may refine a previously collapsed endpoint.
        // Element selectors keep their original pair until it is selected again.
        if self.deployment {
            for r in 0..self.selected.len() {
                if self.selected[r].is_some() {
                    self.select(r);
                }
            }
        }
        let mut connected = self.connected();
        if self.deployment {
            for (i, &implicit) in self.implicit.iter().enumerate() {
                if implicit {
                    self.visible[i] = connected[i];
                }
            }
        }
        // Parents precede children, so one reverse pass counts each
        // subtree's visible elements without repeated descendant searches.
        let mut inside = vec![0; self.visible.len()];
        let mut total = 0;
        for (i, el) in model.elements.iter().enumerate().rev() {
            let shown = inside[i] + usize::from(self.visible[i]);
            if let Some(p) = el.parent {
                inside[p] += shown;
                connected[p] |= connected[i];
            } else {
                total += shown;
            }
        }
        for (i, el) in model.elements.iter().enumerate() {
            if self.visible[i] || inside[i] == 0 {
                continue;
            }
            if ancestors {
                self.visible[i] = true;
            } else if self.implicit[i] && inside[i] < total {
                let beside = el.parent.is_none_or(|p| inside[p] > inside[i]);
                let branches = el.children.iter().filter(|&&c| self.visible[c] || inside[c] > 0).count();
                // Keep sibling zones under a recursive selector distinct,
                // even when one contains only an explicit, isolated node.
                // Deeper single-child wrappers still need a connection.
                let zone = el.parent.is_some_and(|p| self.roots.contains(&p));
                self.visible[i] = branches > 1 || (beside && (connected[i] || zone));
            }
        }
    }

    fn descendants(&self, of: usize) -> Vec<usize> {
        (0..self.model.elements.len()).filter(|&i| self.model.is_ancestor(of, i)).collect()
    }

    /// In element views a child selector on a leaf selects the leaf itself.
    /// Style predicates still match only actual children or descendants.
    fn selected_leaf(&self, expr: &ElementExpr) -> Option<usize> {
        let (ElementExpr::Children(r) | ElementExpr::Descendants(r)) = expr else { return None };
        if self.view.kind != ViewKind::Element {
            return None;
        }
        self.find(r).filter(|&i| self.model.elements[i].children.is_empty())
    }

    /// The elements an expression names in an `include`.
    fn elements(&self, expr: &ElementExpr) -> Vec<usize> {
        if let Some(i) = self.selected_leaf(expr) {
            return vec![i];
        }
        let model = self.model;
        match expr {
            ElementExpr::Wildcard => match self.scope {
                Some(scope) => {
                    let mut out = vec![scope];
                    out.extend(&model.elements[scope].children);
                    for (r, other) in self.neighbours(scope, true, true, None) {
                        if self.in_scope(scope, &model.relations[r]) && !out.contains(&other) {
                            out.push(other);
                        }
                    }
                    out
                }
                // Of a deployment: each node at the top, and what is in it,
                // unless that is one instance and nothing else.
                None if self.deployment => {
                    let mut out = Vec::new();
                    for i in model.roots() {
                        let el = &model.elements[i];
                        out.push(i);
                        let one_instance =
                            matches!(el.children[..], [c] if model.elements[c].instance_of.is_some());
                        if !one_instance {
                            out.extend(&el.children);
                        }
                    }
                    out
                }
                None => model.roots().collect(),
            },
            ElementExpr::Ref(r) => self.find(r).into_iter().collect(),
            ElementExpr::Children(r) => {
                self.find(r).map(|i| model.elements[i].children.clone()).unwrap_or_default()
            }
            ElementExpr::Descendants(r) => self.find(r).map(|i| self.descendants(i)).unwrap_or_default(),
            ElementExpr::Expanded(r) => self
                .find(r)
                .map(|i| {
                    let mut out = vec![i];
                    out.extend(&model.elements[i].children);
                    out
                })
                .unwrap_or_default(),
            ElementExpr::Kind { .. } | ElementExpr::Tag { .. } => {
                (0..model.elements.len()).filter(|&i| self.matches(expr, i)).collect()
            }
        }
    }

    /// Whether an expression covers this element: for `exclude` and `style`.
    fn matches(&self, expr: &ElementExpr, i: usize) -> bool {
        let model = self.model;
        let el = &model.elements[i];
        match expr {
            ElementExpr::Wildcard => true,
            ElementExpr::Ref(r) => self.find(r) == Some(i),
            ElementExpr::Children(r) => self.find(r).is_some() && el.parent == self.find(r),
            ElementExpr::Descendants(r) => self.find(r).is_some_and(|a| model.is_ancestor(a, i)),
            ElementExpr::Expanded(r) => self.find(r).is_some_and(|a| a == i || el.parent == Some(a)),
            ElementExpr::Kind { name, eq } => (el.kind == *name) == *eq,
            ElementExpr::Tag { name, eq } => el.tags.contains(name) == *eq,
        }
    }

    /// A scoped wildcard follows the children when the scope is expanded.
    /// External neighbours need not be connected to each other.
    fn in_scope(&self, scope: usize, rel: &Relation) -> bool {
        let inside = |i| {
            self.model.is_ancestor(scope, i) || (i == scope && self.model.elements[scope].children.is_empty())
        };
        inside(rel.source) || inside(rel.target)
    }

    /// Containers enclosing one endpoint but not the other, innermost first.
    fn boundaries(&self, end: usize, other: usize) -> impl Iterator<Item = usize> + '_ {
        self.model.ancestors(end).take_while(move |&p| !self.model.is_ancestor_or_self(p, other))
    }

    /// The outermost branch containing one endpoint but not the other.
    fn branch(&self, end: usize, other: usize) -> usize {
        self.boundaries(end, other).last().unwrap_or(end)
    }

    /// Return each matching relationship with the box at its other end.
    fn neighbours(
        &self,
        x: usize,
        incoming: bool,
        outgoing: bool,
        cond: Option<&Condition>,
    ) -> Vec<(usize, usize)> {
        let model = self.model;
        let mut out = Vec::new();
        for (r, rel) in model.relations.iter().enumerate() {
            if cond.is_some_and(|cond| !self.relation_holds(cond, rel)) {
                continue;
            }
            let source_in = model.is_ancestor_or_self(x, rel.source);
            let target_in = model.is_ancestor_or_self(x, rel.target);
            // One that goes both ways comes in and goes out at each end.
            let other = match (source_in, target_in) {
                (true, false) if outgoing || rel.both => rel.target,
                (false, true) if incoming || rel.both => rel.source,
                _ => continue,
            };
            if model.is_ancestor(other, x) {
                continue;
            }
            let top = self.branch(other, x);
            let shown = self.nearest_shown(other).filter(|&i| model.is_ancestor_or_self(top, i));
            out.push((r, shown.unwrap_or(top)));
        }
        out
    }

    fn element_facts(&self, i: usize) -> Facts<'_> {
        let el = &self.model.elements[i];
        Facts { kind: &el.kind, tags: &el.tags, metadata: &el.metadata }
    }

    fn element_holds(&self, cond: &Condition, i: usize) -> bool {
        holds(cond, &|of| (of == Whose::Own).then(|| self.element_facts(i)))
    }

    fn relation_holds(&self, cond: &Condition, rel: &Relation) -> bool {
        holds(cond, &|of| {
            Some(match of {
                Whose::Own => Facts {
                    kind: rel.kind.as_deref().unwrap_or_default(),
                    tags: &rel.tags,
                    metadata: &rel.metadata,
                },
                Whose::Source => self.element_facts(rel.source),
                Whose::Target => self.element_facts(rel.target),
            })
        })
    }

    /// Only element includes add context or limit expansion to connected children.
    fn included_elements(&self, expr: &ElementExpr) -> Vec<usize> {
        let mut elements = self.elements(expr);
        if self.deployment || self.view.kind.is_dynamic() {
            return elements;
        }
        let model = self.model;
        // A leaf with no sibling connections needs its parent for context.
        if let ElementExpr::Wildcard = expr
            && let Some(scope) = self.scope
            && model.elements[scope].children.is_empty()
            && let Some(p) = model.elements[scope].parent
            && !elements.iter().any(|&i| i != scope && model.elements[i].parent == Some(p))
        {
            elements.push(p);
        }
        if !matches!(expr, ElementExpr::Expanded(_)) {
            return elements;
        }
        let Some(&parent) = elements.first() else { return elements };
        // Scan links against the previous selection. A child added by
        // this expansion cannot pull in a second child.
        let mut keep = self.visible.clone();
        keep[parent] = true;
        for rel in &self.model.relations {
            for (end, other) in [(rel.source, rel.target), (rel.target, rel.source)] {
                if let Some(child) = std::iter::once(end)
                    .chain(self.model.ancestors(end))
                    .find(|&i| self.model.elements[i].parent == Some(parent))
                    && let Some(peer) = self.endpoint(other)
                    && !self.model.is_ancestor_or_self(child, peer)
                    && !self.model.is_ancestor(peer, child)
                {
                    keep[child] = true;
                }
            }
        }
        elements.retain(|&i| keep[i]);
        elements
    }

    fn include(&mut self, predicate: &'a Predicate, group: Option<usize>) {
        match predicate {
            Predicate::Element { expr, cond, with } => {
                let mut added = vec![false; self.visible.len()];
                let recursive = self.deployment && matches!(expr, ElementExpr::Descendants(_));
                let scope = self.scope.filter(|_| matches!(expr, ElementExpr::Wildcard));
                let elements = self.included_elements(expr);
                let with = with.as_ref().filter(|_| self.selected_leaf(expr).is_none());
                for i in elements {
                    if cond.as_ref().is_some_and(|cond| !self.element_holds(cond, i)) {
                        continue;
                    }
                    // Scoped wildcard neighbours are present only through their links.
                    let neighbour = !self.deployment
                        && scope.is_some_and(|x| {
                            i != x
                                && self.model.elements[i].parent != Some(x)
                                && self.model.elements[x].parent != Some(i)
                        });
                    let implicit = recursive || neighbour;
                    if !implicit || !self.visible[i] {
                        self.mark(i, group);
                        self.implicit[i] = implicit;
                    }
                    added[i] = true;
                    if let Some(with) = with {
                        self.overrides.entry(i).or_default().push(with);
                    }
                }
                if self.deployment
                    && let ElementExpr::Children(r) | ElementExpr::Descendants(r) = expr
                    && let Some(named) = self.find(r)
                    && added.contains(&true)
                {
                    if recursive {
                        self.roots.push(named);
                    }
                    if !self.visible[named] {
                        self.implicit[named] = true;
                    }
                }
                if !self.view.kind.is_dynamic() {
                    self.connect(&added, scope);
                }
            }
            Predicate::Relation { rel, cond, with } => {
                if let Some(with) = with {
                    let filter = self.rel_filter(rel);
                    self.restyled.push((filter, cond.clone(), with));
                }
                let cond = cond.as_ref();
                let (expr, incoming, outgoing) = match rel {
                    RelExpr::Incoming(e) => (e, true, false),
                    RelExpr::Outgoing(e) => (e, false, true),
                    RelExpr::InOut(e) => (e, true, true),
                    RelExpr::Direct(a, b) => {
                        self.direct(a, b, cond, group);
                        return;
                    }
                };
                // One-way shorthand tests the connections of actual children.
                if incoming != outgoing && self.selected_leaf(expr).is_some() {
                    return;
                }
                // Resolve all matches before adding nodes. In a populated
                // element view, shorthand connects to existing nodes only.
                let discover = self.deployment || !self.visible.contains(&true);
                let mut links = Vec::new();
                for x in self.elements(expr) {
                    for (r, other) in self.neighbours(x, incoming, outgoing, cond) {
                        if discover || self.visible[other] {
                            links.push((r, x, other));
                        }
                    }
                }
                for (r, x, other) in links {
                    self.mark_endpoint(expr, x, r, group);
                    self.mark(other, group);
                    self.select(r);
                }
            }
        }
    }

    fn select(&mut self, r: usize) {
        let rel = &self.model.relations[r];
        self.selected[r] = self
            .endpoint(rel.source)
            .zip(self.endpoint(rel.target))
            .map(|(source, target)| Connection { source, target });
    }

    /// Each element expression connects its selection with the elements
    /// already present. A relationship expression adds just its own links.
    fn connect(&mut self, added: &[bool], scope: Option<usize>) {
        for (r, rel) in self.model.relations.iter().enumerate() {
            if scope.is_some_and(|x| !self.in_scope(x, rel)) {
                continue;
            }
            if let (Some(a), Some(b)) = (self.endpoint(rel.source), self.endpoint(rel.target))
                && (added[a] || added[b])
                && !self.model.is_ancestor_or_self(a, b)
                && !self.model.is_ancestor(b, a)
            {
                self.selected[r] = Some(Connection { source: a, target: b });
                if !self.deployment && self.scope.is_none() && !self.excluded[r] {
                    for (end, other) in [(a, b), (b, a)] {
                        let p = self.branch(end, other);
                        if p != end && !self.hidden[p] && !self.visible[p] {
                            self.implicit[p] = true;
                        }
                    }
                }
            }
        }
    }

    fn direct(
        &mut self,
        source: &ElementExpr,
        target: &ElementExpr,
        cond: Option<&Condition>,
        group: Option<usize>,
    ) {
        let (from, to) = (self.elements(source), self.elements(target));
        let model = self.model;
        for (r, link) in model.relations.iter().enumerate() {
            if cond.is_some_and(|c| !self.relation_holds(c, link)) {
                continue;
            }
            let mut select = |a, b| {
                for &s in from.iter().filter(|&&s| model.is_ancestor_or_self(s, a)) {
                    for &t in to.iter().filter(|&&t| model.is_ancestor_or_self(t, b)) {
                        // An internal link cannot draw a line between these boxes.
                        // Skip it before either endpoint becomes visible.
                        if model.is_ancestor_or_self(s, t) || model.is_ancestor(t, s) {
                            continue;
                        }
                        self.mark_endpoint(source, s, r, group);
                        self.mark_endpoint(target, t, r, group);
                        self.select(r);
                    }
                }
            };
            select(link.source, link.target);
            if link.both {
                select(link.target, link.source);
            }
        }
    }

    /// A recursive selector also matches every container on the way to
    /// the endpoint. Let show_implicit keep only those that separate branches.
    fn mark_endpoint(&mut self, expr: &ElementExpr, i: usize, r: usize, group: Option<usize>) {
        let link = &self.model.relations[r];
        if self.view.kind == ViewKind::Element
            && matches!(expr, ElementExpr::Descendants(_))
            && i != link.source
            && i != link.target
        {
            if !self.visible[i] && !self.hidden[i] {
                self.implicit[i] = true;
                self.group_of[i] = group;
            }
        } else {
            self.mark(i, group);
        }
    }

    fn mark(&mut self, i: usize, group: Option<usize>) {
        self.implicit[i] = false;
        if !self.visible[i] {
            self.group_of[i] = group;
            self.visible[i] = true;
            self.hidden[i] = false;
        }
    }

    fn exclude(&mut self, predicate: &Predicate) {
        match predicate {
            Predicate::Element { expr, cond, .. } => {
                // Only a wildcard filters the visible set. Other selectors
                // can also block links from collapsed children.
                let visible_only = matches!(expr, ElementExpr::Wildcard);
                let leaf = self.selected_leaf(expr);
                for i in 0..self.model.elements.len() {
                    if (!visible_only || self.visible[i])
                        && (leaf == Some(i) || self.matches(expr, i))
                        && cond.as_ref().is_none_or(|cond| self.element_holds(cond, i))
                    {
                        self.visible[i] = false;
                        self.implicit[i] = false;
                        self.group_of[i] = None;
                        self.hidden[i] = true;
                    }
                }
                // A later filtered include can bring a box back without
                // restoring every relationship it used to have.
                for (r, rel) in self.model.relations.iter().enumerate() {
                    if self.endpoint(rel.source).is_none()
                        || self.endpoint(rel.target).is_none()
                        || !self.deployment
                            && self.selected[r]
                                .is_some_and(|c| !self.visible[c.source] || !self.visible[c.target])
                    {
                        self.selected[r] = None;
                    }
                }
            }
            Predicate::Relation { rel, cond, .. } => {
                let filter = self.rel_filter(rel);
                for (r, rel) in self.model.relations.iter().enumerate() {
                    if self.filter_takes(&filter, cond.as_ref(), rel) {
                        self.excluded[r] = true;
                    }
                }
                if self.scope.is_some() && !self.deployment {
                    // An inferred neighbour disappears with its last link.
                    for (i, keep) in self.connected().into_iter().enumerate() {
                        if self.implicit[i] && !keep {
                            self.visible[i] = false;
                        }
                    }
                }
            }
        }
    }

    /// A relationship predicate with its elements found.
    fn rel_filter(&self, rel: &RelExpr) -> RelFilter {
        match rel {
            RelExpr::Incoming(e) => RelFilter::Incoming(self.filter_elements(e)),
            RelExpr::Outgoing(e) => RelFilter::Outgoing(self.filter_elements(e)),
            RelExpr::InOut(e) => RelFilter::InOut(self.filter_elements(e)),
            RelExpr::Direct(a, b) => RelFilter::Direct(self.filter_elements(a), self.filter_elements(b)),
        }
    }

    /// Whether a predicate, with its `where`, is about this relationship:
    /// one that goes both ways is taken from either end.
    fn filter_takes(&self, filter: &RelFilter, cond: Option<&Condition>, rel: &Relation) -> bool {
        (self.filter_matches(filter, rel.source, rel.target)
            || (rel.both && self.filter_matches(filter, rel.target, rel.source)))
            && cond.is_none_or(|cond| self.relation_holds(cond, rel))
    }

    /// For a relationship filter, `*` means anything at all.
    fn filter_elements(&self, expr: &ElementExpr) -> Vec<usize> {
        match expr {
            ElementExpr::Wildcard => self.model.roots().collect(),
            _ => self.elements(expr),
        }
    }

    fn filter_matches(&self, filter: &RelFilter, source: usize, target: usize) -> bool {
        let within = |set: &[usize], i: usize| set.iter().any(|&a| self.model.is_ancestor_or_self(a, i));
        match filter {
            RelFilter::Incoming(x) => within(x, target) && !within(x, source),
            RelFilter::Outgoing(x) => within(x, source) && !within(x, target),
            RelFilter::InOut(x) => within(x, source) != within(x, target),
            RelFilter::Direct(a, b) => within(a, source) && within(b, target),
        }
    }
}

#[cfg(test)]
#[path = "../tests/view.rs"]
pub(crate) mod tests;
