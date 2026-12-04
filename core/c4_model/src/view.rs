//! Computing a view: which elements and relationships a view shows.
//!
//! The model is a tree of elements with relationships between any two. A
//! view shows some of the elements; an element drawn with some of its
//! descendants also showing becomes a group around them. A relationship is
//! drawn between the nearest showing ancestors of its two ends, so
//! `customer -> cloud.ui` appears in a landscape view as `customer -> cloud`.

use std::collections::BTreeMap;

use crate::ast::{
    Condition, Direction, ElementExpr, GlobalKind, Rank, Ref, RelExpr, StepWord, ViewKind, Whose,
};
use crate::model::{Model, Relation, Tree, View};
use crate::style::words;
use crate::style::{
    Arrow, ElementPatch, ElementStyle, IconPosition, Line, RelationPatch, RelationStyle, Shape, Size,
};

#[derive(Debug, Clone)]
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
    pub shape: Shape,
    pub color: String,
    pub border: Line,
    pub opacity: f64,
    pub size: Size,
    pub padding: Size,
    pub text_size: Size,
    /// Drawn as a stack: there are several of it.
    pub multiple: bool,
    /// An image to show with its words: a URL, `https:` or `data:`.
    pub icon: Option<String>,
    pub icon_size: Size,
    pub icon_position: IconPosition,
    /// Whether any of its descendants are in the view: drawn as a group.
    pub group: bool,
    /// Another view of this element, to go to from here.
    pub navigate_to: Option<String>,
    /// Not an element: the frame of a view's `group`, around what the
    /// group includes. Its id is its own (`@group1`), and `group` is set.
    pub frame: bool,
}

#[derive(Debug, Clone)]
pub struct ViewEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub label: String,
    pub technology: String,
    /// Indexes into [`Model::relations`]: every relationship this line
    /// stands for.
    pub relations: Vec<usize>,
    pub color: String,
    pub line: Line,
    pub head: Arrow,
    pub tail: Arrow,
    /// In a dynamic view, which step this is (`3`, `3.1`); empty otherwise.
    pub step: String,
    /// What a step's `notes` say.
    pub notes: String,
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

/// A run of steps in a fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewSection {
    /// What part of its fragment it is: `else`, `catch`, `finally`, or
    /// nothing for the first or only one, and for a `when`.
    pub word: String,
    /// When it happens, as written: `if not cached`.
    pub title: String,
    /// Its steps: from this one of [`ComputedView::edges`]...
    pub first: usize,
    /// ...up to, not including, this one.
    pub end: usize,
}

#[derive(Debug, Clone)]
pub struct ComputedView {
    pub id: String,
    pub title: String,
    pub description: String,
    pub direction: Direction,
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

struct Computing<'a> {
    /// What the view is of: the elements, or the deployment model.
    model: &'a Tree,
    deployment: bool,
    scope: Option<usize>,
    visible: Vec<bool>,
    /// In a deployment view, nodes named only for what is inside them
    /// (`prod.**`): shown if that makes a box around more than one thing.
    implicit: Vec<bool>,
    /// The view's `group`s, outer before inner, and for each element the
    /// group it was included in.
    groups: Vec<Frame<'a>>,
    group_of: Vec<Option<usize>>,
    /// What the last `include` showed, whether or not it was showing.
    touched: Vec<usize>,
    /// What each `include x with { }` said of an element, in the order
    /// written.
    overrides: BTreeMap<usize, Vec<&'a ElementWith>>,
    /// Each with its `where`, if it had one.
    excluded: Vec<(RelFilter, Option<Condition>)>,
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
                    let before = c.visible.clone();
                    c.touched.clear();
                    c.include(predicate);
                    let Some(group) = group else { continue };
                    // What it brings into the view is in this group; what
                    // was showing already stays where it was.
                    for &i in &c.touched {
                        if !before[i] {
                            c.group_of[i] = Some(group);
                        }
                    }
                }
            }
            Rule::Exclude(predicates) => {
                predicates.iter().for_each(|p| c.exclude(p));
                // Included again, it is in the group that does so.
                for i in 0..c.visible.len() {
                    if !c.visible[i] {
                        c.group_of[i] = None;
                    }
                }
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
    fn framed(
        &self,
        c: &Computing,
        shown: &[usize],
        mut nodes: Vec<ViewNode>,
        deployment: bool,
    ) -> Vec<ViewNode> {
        if c.groups.is_empty() {
            return nodes;
        }
        let tree = c.model;
        let slot = |i: usize| shown.iter().position(|&s| s == i).expect("a shown element has a node");
        let near = |i: usize| {
            let mut at = tree.elements[i].parent;
            while let Some(p) = at {
                if c.visible[p] {
                    return Some(p);
                }
                at = tree.elements[p].parent;
            }
            None
        };
        // For each group, what it is directly around, and the node all of
        // those are in (none, among elements).
        let count = c.groups.len();
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut anchor: Vec<Option<usize>> = vec![None; count];
        for &i in shown {
            let Some(g) = c.group_of[i] else { continue };
            let around = near(i);
            if !deployment && around.is_some() {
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
                description: String::new(),
                technology: String::new(),
                notation: String::new(),
                tags: Vec::new(),
                shape: Shape::Rectangle,
                color: style.color,
                border: style.border,
                opacity: style.opacity,
                size: Size::Medium,
                padding: Size::Medium,
                text_size: Size::Medium,
                multiple: false,
                icon: None,
                icon_size: Size::Medium,
                icon_position: IconPosition::Left,
                group: true,
                navigate_to: None,
                frame: true,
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
        let tree = if view.kind.is_deployment() { &self.deployment } else { &self.logical };
        let mut c = Computing {
            model: tree,
            deployment: view.kind.is_deployment(),
            scope: view.of,
            visible: vec![false; tree.elements.len()],
            implicit: vec![false; tree.elements.len()],
            groups: Vec::new(),
            group_of: vec![None; tree.elements.len()],
            touched: Vec::new(),
            overrides: BTreeMap::new(),
            excluded: Vec::new(),
            restyled: Vec::new(),
        };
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

        if view.kind.is_deployment() {
            c.show_implicit(view.include_ancestors);
        }

        // Whatever a step is between is there, whatever else was said.
        for step in &view.steps {
            c.visible[step.source] = true;
            c.visible[step.target] = true;
        }

        // Nodes, in the model's order (parents first).
        let shown: Vec<usize> = (0..tree.elements.len()).filter(|&i| c.visible[i]).collect();
        let nearest_shown = |mut i: usize| -> Option<usize> {
            loop {
                if c.visible[i] {
                    return Some(i);
                }
                i = tree.elements[i].parent?;
            }
        };
        let mut nodes: Vec<ViewNode> = Vec::new();
        for &i in &shown {
            let el = &tree.elements[i];
            let parent = el.parent.and_then(nearest_shown);
            let mut style = el.style.clone();
            let mut node = ViewNode {
                id: el.fqn.clone(),
                parent: parent.map(|p| tree.elements[p].fqn.clone()),
                kind: el.kind.clone(),
                title: el.title.clone(),
                description: el.summary_or_description().to_string(),
                technology: el.technology.clone(),
                notation: el.notation.clone(),
                tags: el.tags.clone(),
                shape: style.shape,
                color: String::new(),
                border: style.border,
                opacity: style.opacity,
                size: style.size,
                padding: style.padding,
                text_size: style.text_size,
                multiple: style.multiple,
                icon: None,
                icon_size: style.size,
                icon_position: style.icon_position,
                group: false,
                // A view is of an element: nothing is a view of a node.
                navigate_to: self
                    .views
                    .iter()
                    .chain(&self.generated_views)
                    .filter(|_| !view.kind.is_deployment())
                    .find(|v| v.of == Some(i) && v.id != view.id)
                    .map(|v| v.id.clone()),
                frame: false,
            };
            // Style rules in order, then what `include x with { }` said.
            for rule in &rules {
                if let Rule::Style { targets, style: props } = rule
                    && targets.iter().any(|t| c.matches(t, i))
                {
                    props.apply(&mut style);
                }
            }
            // What a style says it is, over what its kind does; what
            // `with` says, below, over both.
            if let Some(notation) = &style.notation {
                node.notation = notation.clone();
            }
            for with in c.overrides.get(&i).into_iter().flatten() {
                with.look.apply(&mut style);
                let said = |words: &Option<String>, had: &mut String| {
                    if let Some(words) = words {
                        had.clone_from(words);
                    }
                };
                said(&with.title, &mut node.title);
                said(&with.description, &mut node.description);
                said(&with.technology, &mut node.technology);
                said(&with.notation, &mut node.notation);
                if let Some(to) = with.navigate_to.as_ref().filter(|id| self.view_def(id).is_some()) {
                    node.navigate_to = Some(to.clone());
                }
            }
            node.shape = style.shape;
            node.color = style.color;
            node.border = style.border;
            node.opacity = style.opacity;
            (node.size, node.padding, node.text_size) = (style.size, style.padding, style.text_size);
            node.multiple = style.multiple;
            node.icon_size = style.icon_size.unwrap_or(style.size);
            node.icon_position = style.icon_position;
            node.icon = style.icon;
            nodes.push(node);
        }
        let ids: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
        for node in &mut nodes {
            node.group = nodes_have_child(&ids, &shown, tree, &node.id);
        }
        let nodes = self.framed(&c, &shown, nodes, view.kind.is_deployment());

        // Edges: each relationship, lifted to what is showing.
        // A line goes to a view there is, other than the one it is in.
        let goes = |id: &str| id != view.id && self.view_def(id).is_some();
        let mut edges: Vec<ViewEdge> = Vec::new();
        let mut by_ends: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for step in &view.steps {
            let (s, t) = (&tree.elements[step.source].fqn, &tree.elements[step.target].fqn);
            let relations = (0..tree.relations.len())
                .filter(|&r| {
                    let rel = &tree.relations[r];
                    if step.source == step.target {
                        return rel.source == step.source && rel.target == step.target;
                    }
                    tree.is_ancestor_or_self(step.source, rel.source)
                        && tree.is_ancestor_or_self(step.target, rel.target)
                })
                .collect();
            let RelationStyle { color, line, head, tail } = step.style.clone();
            edges.push(ViewEdge {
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
                color,
                line,
                head,
                tail,
                step: step.number.clone(),
                notes: step.notes.clone(),
                notation: step.notation.clone(),
                navigate_to: step.navigate_to.clone().filter(|id| goes(id)),
            });
        }
        let lifted = if view.kind.is_dynamic() { &[][..] } else { &tree.relations[..] };
        for (r, rel) in lifted.iter().enumerate() {
            let (Some(source), Some(target)) = (nearest_shown(rel.source), nearest_shown(rel.target)) else {
                continue;
            };
            if tree.is_ancestor_or_self(source, target) || tree.is_ancestor(target, source) {
                continue;
            }
            if c.excluded.iter().any(|(f, cond)| c.filter_takes(f, cond.as_ref(), rel)) {
                continue;
            }
            let index = *by_ends.entry((source, target)).or_insert_with(|| {
                let (s, t) = (&tree.elements[source].fqn, &tree.elements[target].fqn);
                edges.push(ViewEdge {
                    id: format!("{s}->{t}"),
                    source: s.clone(),
                    target: t.clone(),
                    label: String::new(),
                    technology: String::new(),
                    relations: Vec::new(),
                    color: String::new(),
                    line: Line::Dashed,
                    head: Arrow::Normal,
                    tail: Arrow::None,
                    step: String::new(),
                    notes: String::new(),
                    notation: String::new(),
                    navigate_to: None,
                });
                edges.len() - 1
            });
            edges[index].relations.push(r);
        }
        for edge in edges.iter_mut().filter(|e| e.step.is_empty()) {
            let rels: Vec<_> = edge.relations.iter().map(|&r| &tree.relations[r]).collect();
            // Drawn like the relationship written between exactly these two,
            // if there is one; otherwise like the first.
            let (source, target) = (tree.index_of(&edge.source), tree.index_of(&edge.target));
            let lead = rels
                .iter()
                .find(|r| Some(r.source) == source && Some(r.target) == target)
                .unwrap_or(&rels[0]);
            let mut style = lead.style.clone();
            edge.notation = lead.notation.clone();
            // Where the one drawn goes, or else the first that goes anywhere.
            edge.navigate_to = std::iter::once(lead)
                .chain(&rels)
                .filter_map(|r| r.navigate_to.as_ref())
                .find(|id| goes(id))
                .cloned();
            let mut titles: Vec<&str> =
                rels.iter().map(|r| r.title.as_str()).filter(|t| !t.is_empty()).collect();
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
            // Then what the view says of this line: `include a -> b with { }`.
            for (filter, cond, with) in &c.restyled {
                if !rels.iter().any(|rel| c.filter_takes(filter, cond.as_ref(), rel)) {
                    continue;
                }
                with.look.apply(&mut style);
                let said = |words: &Option<String>, had: &mut String| {
                    if let Some(words) = words {
                        had.clone_from(words);
                    }
                };
                said(&with.title, &mut edge.label);
                said(&with.technology, &mut edge.technology);
                said(&with.notation, &mut edge.notation);
                if let Some(to) = with.navigate_to.as_ref().filter(|id| goes(id)) {
                    edge.navigate_to = Some(to.clone());
                }
            }
            let RelationStyle { color, line, head, tail } = style;
            (edge.color, edge.line, edge.head, edge.tail) = (color, line, head, tail);
        }

        // What `rank` names, as far as it is still in the view.
        let mut ranks: Vec<ViewRank> = Vec::new();
        for rule in &rules {
            let Rule::Rank { rank, targets } = rule else { continue };
            let mut named: Vec<String> = Vec::new();
            for target in targets {
                let Some(i) = c.find(target).filter(|&i| c.visible[i]) else { continue };
                let id = &tree.elements[i].fqn;
                if !named.contains(id) {
                    named.push(id.clone());
                }
            }
            if !named.is_empty() {
                ranks.push(ViewRank { rank: *rank, nodes: named });
            }
        }

        Some(ComputedView {
            id: view.id.clone(),
            title: view.title.clone(),
            description: view.description.clone(),
            direction,
            rank_gap,
            node_gap,
            ranks,
            kind: view.kind,
            nodes,
            edges,
            // A step is an edge, in the same order.
            fragments: view.fragments.clone(),
        })
    }
}

fn nodes_have_child(ids: &[String], shown: &[usize], model: &Tree, id: &str) -> bool {
    let Some(me) = model.index_of(id) else { return false };
    debug_assert_eq!(ids.len(), shown.len());
    shown.iter().any(|&other| model.is_ancestor(me, other))
}

impl<'a> Computing<'a> {
    fn find(&self, reference: &Ref) -> Option<usize> {
        self.model.resolve(&reference.parts, self.scope)
    }

    /// In a deployment view, where things are is the point: a node named
    /// only for what is inside it (`include prod.*`) is shown as well if
    /// it then holds two things that show, or holds one and has another
    /// beside it; with `includeAncestors true`, every node around anything
    /// that shows is.
    fn show_implicit(&mut self, ancestors: bool) {
        let model = self.model;
        let before = self.visible.clone();
        let holds_shown =
            |i: usize| (0..model.elements.len()).any(|j| before[j] && model.is_ancestor_or_self(i, j));
        for (i, shown) in before.iter().enumerate() {
            if *shown {
                continue;
            }
            if ancestors {
                self.visible[i] = holds_shown(i);
                continue;
            }
            if !self.implicit[i] {
                continue;
            }
            let inside = model.elements[i].children.iter().filter(|&&c| holds_shown(c)).count();
            let beside = match model.elements[i].parent {
                Some(p) => model.elements[p].children.iter().any(|&s| s != i && holds_shown(s)),
                None => (0..model.elements.len())
                    .any(|s| s != i && model.elements[s].parent.is_none() && holds_shown(s)),
            };
            self.visible[i] = inside >= 2 || (inside == 1 && beside);
        }
    }

    fn descendants(&self, of: usize) -> Vec<usize> {
        (0..self.model.elements.len()).filter(|&i| self.model.is_ancestor(of, i)).collect()
    }

    /// The elements an expression names in an `include`.
    fn elements(&self, expr: &ElementExpr) -> Vec<usize> {
        let model = self.model;
        match expr {
            ElementExpr::Wildcard => match self.scope {
                Some(scope) => {
                    let mut out = vec![scope];
                    out.extend(&model.elements[scope].children);
                    out.extend(self.neighbours(scope, true, true, None));
                    out
                }
                // Of a deployment: each node at the top, and what is in it,
                // unless that is one instance and nothing else.
                None if self.deployment => {
                    let mut out = Vec::new();
                    for (i, el) in model.elements.iter().enumerate().filter(|(_, e)| e.parent.is_none()) {
                        out.push(i);
                        let one_instance =
                            matches!(el.children[..], [c] if model.elements[c].instance_of.is_some());
                        if !one_instance {
                            out.extend(&el.children);
                        }
                    }
                    out
                }
                None => (0..model.elements.len()).filter(|&i| model.elements[i].parent.is_none()).collect(),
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

    /// What `x` has relationships with, outside itself: for each, the
    /// outermost element around the other end that does not also contain
    /// `x`. So the neighbours of `cloud.api` are `cloud.ui` and `customer`,
    /// not `cloud` and not something deep inside another system. Where part
    /// of that other system is already showing, nothing is added: the
    /// relationship will be drawn to that.
    fn neighbours(&self, x: usize, incoming: bool, outgoing: bool, cond: Option<&Condition>) -> Vec<usize> {
        let model = self.model;
        let mut out = Vec::new();
        for rel in &model.relations {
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
            let mut top = other;
            while let Some(p) = model.elements[top].parent {
                if model.is_ancestor(p, x) {
                    break;
                }
                top = p;
            }
            let already = (0..model.elements.len()).any(|i| {
                self.visible[i]
                    && (model.is_ancestor_or_self(top, i) || model.is_ancestor(i, top))
                    && model.is_ancestor_or_self(i, other)
            });
            if !already && !out.contains(&top) {
                out.push(top);
            }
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

    fn include(&mut self, predicate: &'a Predicate) {
        match predicate {
            Predicate::Element { expr, cond, with } => {
                for i in self.elements(expr) {
                    if cond.as_ref().is_some_and(|cond| !self.element_holds(cond, i)) {
                        continue;
                    }
                    // The node named for what is in it may be drawn around
                    // them: see `show_implicit`.
                    if self.deployment
                        && let ElementExpr::Children(r) | ElementExpr::Descendants(r) = expr
                        && let Some(named) = self.find(r)
                    {
                        self.implicit[named] = true;
                    }
                    self.mark(i);
                    if let Some(with) = with {
                        self.overrides.entry(i).or_default().push(with);
                    }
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
                        // Both ends, where anything goes from one to the other.
                        let (from, to) = (self.elements(a), self.elements(b));
                        for &s in &from {
                            for &t in &to {
                                let model = self.model;
                                let joins = |a: usize, b: usize, r: &Relation| {
                                    model.is_ancestor_or_self(a, r.source)
                                        && model.is_ancestor_or_self(b, r.target)
                                };
                                let related = model.relations.iter().any(|r| {
                                    (joins(s, t, r) || (r.both && joins(t, s, r)))
                                        && cond.is_none_or(|cond| self.relation_holds(cond, r))
                                });
                                if related && s != t {
                                    self.mark(s);
                                    self.mark(t);
                                }
                            }
                        }
                        return;
                    }
                };
                for x in self.elements(expr) {
                    let others = self.neighbours(x, incoming, outgoing, cond);
                    if !others.is_empty() {
                        self.mark(x);
                    }
                    for other in others {
                        self.mark(other);
                    }
                }
            }
        }
    }

    /// Shows an element, noting that this `include` did.
    fn mark(&mut self, i: usize) {
        self.visible[i] = true;
        self.touched.push(i);
    }

    fn exclude(&mut self, predicate: &Predicate) {
        match predicate {
            Predicate::Element { expr, cond, .. } => {
                for i in 0..self.model.elements.len() {
                    if self.visible[i]
                        && self.matches(expr, i)
                        && cond.as_ref().is_none_or(|cond| self.element_holds(cond, i))
                    {
                        self.visible[i] = false;
                    }
                }
            }
            Predicate::Relation { rel, cond, .. } => {
                let filter = self.rel_filter(rel);
                self.excluded.push((filter, cond.clone()));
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
            ElementExpr::Wildcard => {
                (0..self.model.elements.len()).filter(|&i| self.model.elements[i].parent.is_none()).collect()
            }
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
mod tests;
