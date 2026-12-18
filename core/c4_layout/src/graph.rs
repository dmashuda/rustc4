//! The layout itself: boxes, groups of boxes and the lines between them go
//! in; a position for each comes out.
//!
//! It is a layered ("Sugiyama") layout, with groups:
//!
//! 1. **Rank.** Every box gets a row, so that lines point down. Cycles are
//!    broken first by turning some lines around.
//! 2. **Fill in.** A line that crosses several rows gets a placeholder in
//!    each one it passes, so a row knows what runs through it. One
//!    placeholder carries the line's label.
//! 3. **Order.** Each row is put in the order that crosses the fewest
//!    lines, keeping a group's members side by side and two groups the same
//!    way round in every row they share.
//! 4. **Place.** Left-to-right positions are found by pulling everything
//!    toward what it is connected to, subject to nothing overlapping and
//!    nothing sitting inside a group it does not belong to.
//! 5. **Route.** Each line runs through its placeholders, then as straight
//!    as it can between its ends without coming near anything else.
//!
//! Everything is worked out as if lines ran top to bottom; other directions
//! turn the result at the end.
use crate::measure::Header;
use c4_model::{Direction, Rank};

mod build;
mod geometry;
pub(crate) mod labels;
mod local;
mod pack;
mod path;
pub(crate) mod quality;
mod route;
pub(crate) mod stroke;

use geometry::{Bounds, Interval, Turn};
pub(crate) use quality::Retry;

/// Gap between two boxes in a row, and between a box and a line passing it.
const NODE_SEP: f64 = 46.0;
const EDGE_SEP: f64 = 22.0;
/// Gap around a group, when something outside it is beside it.
const GROUP_SEP: f64 = 30.0;
/// Between two rows of boxes.
const RANK_SEP: f64 = 72.0;
/// Inside a group's border; more at the top, where its title is.
pub(crate) const GROUP_PAD: f64 = 24.0;
pub(crate) const GROUP_PAD_TITLE: f64 = 46.0;
const MARGIN: f64 = 24.0;
/// How far a line runs straight out of a box before it may turn.
const STUB: f64 = 14.0;
/// A label sits this far to the side of its line.
const LABEL_GAP: f64 = 7.0;
/// Space between a line and nearby text, whichever is placed last.
const TEXT_CLEARANCE: f64 = 3.0;
/// How near a line may come to a box it has nothing to do with, and to a
/// group it is not in, when it takes a straighter way than through its
/// placeholders.
const CLEAR_BOX: f64 = 10.0;
const CLEAR_GROUP: f64 = 6.0;
/// How far from a turn a straightened line starts to round it.
const CORNER: f64 = 27.0;
/// Lines along a row between the same two boxes: how far apart they are.
const APART: f64 = 12.0;
/// Lines into a box past a title over it: the least room between them.
const FAN_GAP: f64 = 16.0;
/// A line from a box to itself: how far its loop reaches out of the side.
const LOOP: f64 = 26.0;

pub(crate) struct InNode {
    /// Its group: an earlier node.
    pub parent: Option<usize>,
    /// A box's size. For a group, w is the minimum width.
    pub w: f64,
    pub h: f64,
    pub header: Option<Header>,
}

pub(crate) struct InEdge {
    pub source: usize,
    pub target: usize,
    /// Zero for no label.
    pub label_w: f64,
    pub label_h: f64,
}

/// `rank same { a, b }`: what the view asks of the rows.
pub(crate) struct InRank {
    pub rank: Rank,
    /// Input nodes; a group among them is left where it is.
    pub nodes: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Node {
    fn bounds(&self) -> Bounds {
        Bounds {
            left: self.x - self.wl,
            top: self.y - self.h / 2.0,
            right: self.x + self.wr,
            bottom: self.y + self.h / 2.0,
        }
    }
}

impl Cluster {
    /// Its border.
    fn bounds(&self) -> Bounds {
        Bounds { left: self.left, top: self.top, right: self.right, bottom: self.bottom }
    }
}

pub(crate) struct Route {
    /// From the source to the target: corners for a smooth curve to follow.
    pub points: Vec<(f64, f64)>,
    pub label: Option<Rect>,
}

pub(crate) struct Output {
    pub nodes: Vec<Rect>,
    pub edges: Vec<Route>,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// A box from the input.
    Real,
    /// Where a line to or from a group as a whole ends, inside the group.
    /// `late`: below everything in it (the line leaves the group) rather
    /// than above (the line arrives).
    Anchor { late: bool },
    /// A line passing through a row.
    Dummy,
    /// The same, carrying the line's label.
    Label,
    /// Keeps a group's place in a row where it has nothing else.
    Spine,
}

#[derive(Clone)]
struct Node {
    kind: Kind,
    cluster: usize,
    /// How far it reaches left and right of `x`.
    wl: f64,
    wr: f64,
    h: f64,
    rank: i32,
    x: f64,
    y: f64,
}

impl Kind {
    /// Whether it is a line's place in a row, not a box or a group's.
    fn on_a_line(self) -> bool {
        matches!(self, Kind::Dummy | Kind::Label)
    }
}

impl InEdge {
    /// How much room its words take across and down a row, before the
    /// drawing is turned; none, if it has no words.
    fn words(&self, turn: Turn) -> Option<(f64, f64)> {
        let (w, h) = turn.axes(self.label_w, self.label_h);
        (w > 0.0 && h > 0.0).then_some((w, h))
    }
}

const ROOT: usize = 0;

#[derive(Clone)]
struct Cluster {
    parent: usize,
    children: Vec<usize>,
    depth: usize,
    min_w: f64,
    header: Header,
    /// First and last row it has anything in.
    r1: i32,
    r2: i32,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    /// Where it stands among its siblings, the same in every row.
    key: f64,
}

#[derive(Clone)]
struct Edge {
    from: usize,
    to: usize,
    minlen: i32,
    weight: f64,
    /// The input edge this draws; `None` only holds an anchor in place.
    input: Option<usize>,
    reversed: bool,
    chain: Chain,
}

/// Only the intermediate nodes. A single placeholder can mean either
/// a detour below the endpoints or a row between them.
#[derive(Clone)]
enum Chain {
    Along(usize),
    Between(Vec<usize>),
}

impl Edge {
    /// Before placeholders exist, only edges between distinct rank sets
    /// constrain the row order. Reversing a line swaps its representatives.
    fn rank_span(&self, set: &[usize]) -> Option<(usize, usize)> {
        let (from, to) = (set[self.from], set[self.to]);
        (from != to).then_some((from, to))
    }

    fn placeholders(&self) -> &[usize] {
        match &self.chain {
            Chain::Along(m) => std::slice::from_ref(m),
            Chain::Between(nodes) => nodes,
        }
    }

    /// Each step in upper-to-lower order. Both ends of a line along a
    /// row lead down to the same placeholder.
    fn hops(&self) -> impl Iterator<Item = (usize, usize)> {
        let middle = self.placeholders();
        let last = match &self.chain {
            Chain::Along(m) => (self.to, *m),
            Chain::Between(nodes) => (nodes.last().copied().unwrap_or(self.from), self.to),
        };
        let starts = [self.from].into_iter().chain(middle.iter().copied());
        starts.zip(middle.iter().copied()).chain([last])
    }
}

#[derive(Clone)]
struct Graph {
    turn: Turn,
    /// Non-root groups, deepest first and in input order at each depth.
    by_depth: Vec<usize>,
    nodes: Vec<Node>,
    clusters: Vec<Cluster>,
    edges: Vec<Edge>,
    /// Node indexes per row, left to right.
    ranks: Vec<Vec<usize>>,
    /// Between two rows of boxes, and between two boxes in a row.
    rank_sep: f64,
    /// Additional room for busy captions, only with automatic spacing.
    caption_pad: f64,
    spread: bool,
    node_sep: f64,
    /// For each node, the one it shares a row with because a `rank` says
    /// so: all of a set name the same node. Itself, for most.
    set: Vec<usize>,
    /// The set a `rank` puts on the first row, and the one on the last;
    /// `true` when nothing else may be on that row.
    first: Option<(usize, bool)>,
    last: Option<(usize, bool)>,
}

/// Place the usual order first. Only route an alternative on demand.
pub(crate) fn layouts(
    nodes: &[InNode],
    edges: &[InEdge],
    direction: Direction,
    rank_gap: Option<f64>,
    node_gap: Option<f64>,
    ranks: &[InRank],
    spread: bool,
) -> (Output, impl FnMut(Retry, f64) -> Option<Output>) {
    let (mut g, inputs) = Graph::build(nodes, edges, direction, rank_gap, node_gap);
    // Above the comparison budget use the direct routes, since there
    // is no finished-curve check to catch a reversed port order.
    g.spread = spread && edges.len() <= quality::MAX_EDGES;
    g.rank_together(ranks, &inputs.placed);
    g.break_cycles();
    g.rank();
    // Explicit row constraints take precedence over automatic packing.
    let automatic = ranks.is_empty() && edges.len() <= quality::MAX_EDGES;
    let parallel = automatic && g.clusters[ROOT].children.len() >= 2;
    let (mut compact, mut multiple) = if parallel { g.compact() } else { (None, None) };
    let mut columns = if automatic && g.clusters.len() > 1 { g.columns() } else { None };
    let mut balanced = if automatic && !parallel { g.balanced() } else { None };
    let position = |graph: &mut Graph| {
        graph.place_x();
        graph.place_y(None)
    };
    let prepare = move |graph: &mut Graph, balance: bool| {
        if nodes.is_empty() {
            return Vec::new();
        }
        graph.across(edges);
        graph.spans();
        graph.fill_in(edges);
        // A single file of boxes and labels needs no room for branching.
        if rank_gap.is_none() && graph.ranks.iter().all(|row| row.len() <= 1) {
            graph.rank_sep = NODE_SEP;
        }
        graph.order(ranks.is_empty());
        if balance {
            graph.order_pairs();
        }
        position(graph)
    };
    let route = move |graph: &Graph, bands: &[Interval], limit: f64| {
        if nodes.is_empty() {
            return Some(Output {
                nodes: Vec::new(),
                edges: Vec::new(),
                width: 2.0 * MARGIN,
                height: 2.0 * MARGIN,
            });
        }
        // Routing can only add to the space taken by the boxes and groups.
        if limit.is_finite() {
            let frame = graph.frame();
            let width = (frame.right - frame.left + 2.0 * MARGIN).ceil();
            let height = (frame.bottom - frame.top + 2.0 * MARGIN).ceil();
            if width * height > limit {
                return None;
            }
        }
        Some(graph.output(edges.len(), &inputs, bands))
    };
    let mut bands = prepare(&mut g, false);
    let first = route(&g, &bands, f64::INFINITY).unwrap();
    (first, move |retry, limit| {
        let alternative = match retry {
            Retry::Align if g.align_branches() => {
                bands = position(&mut g);
                None
            }
            Retry::Compact => Some(compact.take()?),
            // Local can reuse the previous placement when only one group moved.
            Retry::Local if parallel => multiple.take(),
            Retry::Columns => Some(columns.take()?),
            Retry::Balance => Some(balanced.take()?),
            _ => return None,
        };
        if let Some(other) = alternative {
            g = other;
            bands = prepare(&mut g, matches!(retry, Retry::Balance));
        }
        if matches!(retry, Retry::Local | Retry::Columns) {
            bands = g.place_y(Some(&bands));
        }
        route(&g, &bands, limit)
    })
}

enum Order {
    Average,
    Leftmost,
    ThroughLabels,
    Fan,
}

/// Connections to one adjacent row. Anchor constraints pull on a node
/// during a sweep, but only drawn lines count towards crossings.
#[derive(Clone, Default)]
struct Neighbours {
    lines: Vec<usize>,
    anchors: Vec<usize>,
}

impl Neighbours {
    fn average(&self, pos: &[f64], fallback: f64) -> f64 {
        let count = self.lines.len() + self.anchors.len();
        if count == 0 {
            return fallback;
        }
        self.lines.iter().chain(&self.anchors).map(|&n| pos[n]).sum::<f64>() / count as f64
    }

    /// With the other sources to our left, count destinations in reverse
    /// order. Lines meeting at one destination do not cross.
    fn crossings(&self, left: &[usize], pos: &[f64]) -> usize {
        self.lines.iter().map(|&q| left.iter().filter(|&&p| pos[p] > pos[q]).count()).sum()
    }
}

/// A preference for a node to line up with its neighbours. Both positioning
/// passes use the same weighted centre, with different limits on its motion.
struct Alignment {
    neighbours: Vec<(usize, f64)>,
    weight: f64,
}

impl Alignment {
    fn target(&self, x: &[f64]) -> Option<f64> {
        (self.weight > 0.0)
            .then(|| self.neighbours.iter().map(|&(other, w)| x[other] * w).sum::<f64>() / self.weight)
    }
}

impl Graph {
    fn add(&mut self, kind: Kind, cluster: usize, wl: f64, wr: f64, h: f64) -> usize {
        self.nodes.push(Node { kind, cluster, wl, wr, h, rank: 0, x: 0.0, y: 0.0 });
        self.nodes.len() - 1
    }

    /// The node that stands for `v`'s set.
    fn find(&self, mut v: usize) -> usize {
        while self.set[v] != v {
            v = self.set[v];
        }
        v
    }

    /// Makes one set of `a`'s and `b`'s.
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.set[a.max(b)] = a.min(b);
    }

    /// Whether cluster `a` is `b` or around it.
    fn around(&self, a: usize, mut b: usize) -> bool {
        loop {
            if a == b {
                return true;
            }
            if b == ROOT {
                return false;
            }
            b = self.clusters[b].parent;
        }
    }

    /// A group and each group around it, the nearest first: not the
    /// drawing as a whole.
    fn groups_from(&self, c: usize) -> impl Iterator<Item = usize> + '_ {
        let group = |c: usize| (c != ROOT).then_some(c);
        std::iter::successors(group(c), move |&c| group(self.clusters[c].parent))
    }

    /// Map nested groups to the outer container that moves with them.
    fn outer_groups(&self) -> Vec<usize> {
        let mut outer = vec![ROOT; self.clusters.len()];
        for &c in self.by_depth.iter().rev() {
            let parent = self.clusters[c].parent;
            outer[c] = if parent == ROOT { c } else { outer[parent] };
        }
        outer
    }

    /// A line's place in a row, in a group: with room for its words
    /// (across, down), if this is where it says them.
    fn placeholder(&mut self, cluster: usize, rank: i32, words: Option<(f64, f64)>) -> usize {
        let node = match words {
            Some((w, h)) => self.add(Kind::Label, cluster, LABEL_GAP, w + 2.0 * LABEL_GAP, h),
            None => self.add(Kind::Dummy, cluster, 0.0, 0.0, 0.0),
        };
        self.nodes[node].rank = rank;
        self.set.push(node);
        node
    }

    fn in_cluster(&self, node: usize, cluster: usize) -> bool {
        self.around(cluster, self.nodes[node].cluster)
    }

    /// The child of `ancestor` that `c` is, or is inside.
    fn child_toward(&self, ancestor: usize, mut c: usize) -> usize {
        while self.clusters[c].parent != ancestor {
            c = self.clusters[c].parent;
        }
        c
    }

    fn common(&self, mut a: usize, mut b: usize) -> usize {
        while a != b {
            if self.clusters[a].depth >= self.clusters[b].depth {
                a = self.clusters[a].parent;
            } else {
                b = self.clusters[b].parent;
            }
        }
        a
    }

    // ----------------------------------------------------------- 1. rank --

    /// Turns around every line that closes a loop, found depth first.
    /// Boxes a `rank` puts on one row count as one box here.
    fn break_cycles(&mut self) {
        let n = self.nodes.len();
        // Nothing comes before the first row, or after the last.
        let (first, last) = (self.first.map(|f| f.0), self.last.map(|l| l.0));
        for e in 0..self.edges.len() {
            let Some((from, to)) = self.edges[e].rank_span(&self.set) else { continue };
            if self.edges[e].input.is_some() && (Some(to) == first || Some(from) == last) {
                self.turn(e);
            }
        }
        // Each pass ends early only by turning a line that had not been
        // turned in it; the bound is for safety.
        for _ in 0..=self.edges.len() {
            let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
            for (i, e) in self.edges.iter().enumerate() {
                if let Some((from, _)) = e.rank_span(&self.set) {
                    out[from].push(i);
                }
            }
            // 0 unseen, 1 on the path being walked, 2 done.
            let mut state = vec![0u8; n];
            let mut flip = Vec::new();
            let mut again = false;
            'walk: for root in 0..n {
                if state[root] != 0 || self.set[root] != root {
                    continue;
                }
                // (node, its next line out, the line that led here)
                let mut stack = vec![(root, 0usize, usize::MAX)];
                state[root] = 1;
                while let Some(&mut (v, ref mut next, _)) = stack.last_mut() {
                    if *next < out[v].len() {
                        let e = out[v][*next];
                        *next += 1;
                        let w = self.set[self.edges[e].to];
                        match state[w] {
                            0 => {
                                state[w] = 1;
                                stack.push((w, 0, e));
                            }
                            1 if self.edges[e].input.is_some() => flip.push(e),
                            1 => {
                                // What holds an anchor over its group is
                                // not a line to turn: turn the last real
                                // one on the way round, and look again.
                                let start = stack.iter().position(|s| s.0 == w).unwrap_or(0);
                                let real = stack[start + 1..]
                                    .iter()
                                    .rev()
                                    .map(|s| s.2)
                                    .find(|&l| self.edges[l].input.is_some() && !flip.contains(&l));
                                flip.push(real.unwrap_or(e));
                                again = real.is_some();
                                if again {
                                    break 'walk;
                                }
                            }
                            _ => {}
                        }
                    } else {
                        state[v] = 2;
                        stack.pop();
                    }
                }
            }
            for e in flip {
                self.turn(e);
            }
            if !again {
                break;
            }
        }
    }

    fn turn(&mut self, e: usize) {
        let edge = &mut self.edges[e];
        std::mem::swap(&mut edge.from, &mut edge.to);
        edge.reversed = !edge.reversed;
    }

    fn rank(&mut self) {
        let n = self.nodes.len();
        // A set of boxes on one row is ranked as the node that stands for
        // it; a line between two of them says nothing about rows.
        let set = &self.set;
        let mut ins: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut outs: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, e) in self.edges.iter().enumerate() {
            if let Some((from, to)) = e.rank_span(set) {
                outs[from].push(i);
                ins[to].push(i);
            }
        }
        // Longest path from the top: every box as high as its lines allow.
        let mut waiting: Vec<usize> = ins.iter().map(|v| v.len()).collect();
        let mut ready: Vec<usize> = (0..n).filter(|&v| waiting[v] == 0).collect();
        let mut rank = vec![0i32; n];
        let mut at = 0;
        while at < ready.len() {
            let v = ready[at];
            at += 1;
            for &e in &outs[v] {
                let edge = &self.edges[e];
                let to = set[edge.to];
                rank[to] = rank[to].max(rank[v] + edge.minlen);
                waiting[to] -= 1;
                if waiting[to] == 0 {
                    ready.push(to);
                }
            }
        }
        let (first, last) = (self.first.map(|f| f.0), self.last.map(|l| l.0));
        if let Some(last) = last {
            rank[last] = (0..n).filter(|&v| set[v] == v).map(|v| rank[v]).max().unwrap_or(0);
        }
        // Then shorten: a box with more lines going down than coming in is
        // moved down to meet them, and the other way round. Each move makes
        // the lines shorter in total, so this ends. What a `rank` holds at
        // the first or last row stays there.
        for _ in 0..100 {
            let mut changed = false;
            for v in 0..n {
                if set[v] != v || Some(v) == first || Some(v) == last {
                    continue;
                }
                let (mut lo, mut hi) = (i32::MIN, i32::MAX);
                let (mut w_in, mut w_out) = (0.0, 0.0);
                for &e in &ins[v] {
                    let edge = &self.edges[e];
                    lo = lo.max(rank[set[edge.from]] + edge.minlen);
                    w_in += edge.weight;
                }
                for &e in &outs[v] {
                    let edge = &self.edges[e];
                    hi = hi.min(rank[set[edge.to]] - edge.minlen);
                    w_out += edge.weight;
                }
                let target = match self.nodes[v].kind {
                    Kind::Anchor { late: false } => hi,
                    Kind::Anchor { late: true } => lo,
                    _ if w_in > w_out => lo,
                    _ if w_out > w_in => hi,
                    _ => rank[v],
                };
                if target != i32::MIN
                    && target != i32::MAX
                    && target != rank[v]
                    && target >= lo
                    && target <= hi
                {
                    rank[v] = target;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // `source` and `sink`: a row of their own, a whole step (a row of
        // boxes and the row of labels before it) away from the rest.
        let shared = |rank: &[i32], v: usize| {
            (0..n).any(|u| self.nodes[u].kind == Kind::Real && set[u] != v && rank[set[u]] == rank[v])
        };
        if let Some((v, true)) = self.first
            && shared(&rank, v)
            && ins[v].iter().all(|&e| rank[set[self.edges[e].from]] + self.edges[e].minlen <= rank[v] - 2)
        {
            rank[v] -= 2;
        }
        if let Some((v, true)) = self.last
            && shared(&rank, v)
            && outs[v].iter().all(|&e| rank[set[self.edges[e].to]] - self.edges[e].minlen >= rank[v] + 2)
        {
            rank[v] += 2;
        }
        let top = (0..n).map(|v| rank[set[v]]).min().unwrap_or(0);
        for (v, node) in self.nodes.iter_mut().enumerate() {
            node.rank = rank[set[v]] - top;
        }
    }

    /// A line between two boxes of one row gets its one placeholder in the
    /// row below, before groups learn their rows: it holds the line's words
    /// and is the way round under them where the line cannot go straight
    /// across.
    fn across(&mut self, inputs: &[InEdge]) {
        for e in 0..self.edges.len() {
            let edge = &self.edges[e];
            let Some(input) = edge.input else { continue };
            if self.nodes[edge.from].rank != self.nodes[edge.to].rank {
                continue;
            }
            let (from, to) = (edge.from, edge.to);
            let cluster = self.common(self.nodes[from].cluster, self.nodes[to].cluster);
            let words = inputs[input].words(self.turn);
            let node = self.placeholder(cluster, self.nodes[from].rank + 1, words);
            self.edges[e].chain = Chain::Along(node);
        }
    }

    /// The rows each group covers.
    fn spans(&mut self) {
        let last = self.nodes.iter().map(|n| n.rank).max().unwrap_or(0);
        for node in &self.nodes {
            let group = &mut self.clusters[node.cluster];
            group.r1 = group.r1.min(node.rank);
            group.r2 = group.r2.max(node.rank);
        }
        for &c in &self.by_depth {
            let child = &self.clusters[c];
            let (parent, first, last) = (child.parent, child.r1, child.r2);
            let outer = &mut self.clusters[parent];
            outer.r1 = outer.r1.min(first);
            outer.r2 = outer.r2.max(last);
        }
        self.clusters[ROOT].r1 = 0;
        self.clusters[ROOT].r2 = last;
    }

    // -------------------------------------------------------- 2. fill in --

    /// The innermost cluster around `node` that covers row `rank`.
    fn covering(&self, node: usize, rank: i32) -> usize {
        let covers = |c: &usize| self.clusters[*c].r1 <= rank && rank <= self.clusters[*c].r2;
        self.groups_from(self.nodes[node].cluster).find(covers).unwrap_or(ROOT)
    }

    /// The row a line's words go in: the middle of those it is drawn
    /// through. A line to or from a group as a whole stops at the group's
    /// border, so the rows inside the group are not among them.
    fn label_rank(&self, from: usize, to: usize, clusters: &[(i32, usize)]) -> i32 {
        let cut = |end: usize, cluster: usize| {
            matches!(self.nodes[end].kind, Kind::Anchor { .. })
                && self.around(self.nodes[end].cluster, cluster)
        };
        let drawn: Vec<i32> =
            clusters.iter().filter(|&&(_, c)| !cut(from, c) && !cut(to, c)).map(|&(rank, _)| rank).collect();
        match drawn[..] {
            [] => (self.nodes[from].rank + self.nodes[to].rank) / 2,
            _ => drawn[(drawn.len() - 1) / 2],
        }
    }

    fn fill_in(&mut self, inputs: &[InEdge]) {
        for e in 0..self.edges.len() {
            let Some(input) = self.edges[e].input else { continue };
            if matches!(self.edges[e].chain, Chain::Along(_)) {
                continue;
            }
            let (from, to) = (self.edges[e].from, self.edges[e].to);
            let (r_from, r_to) = (self.nodes[from].rank, self.nodes[to].rank);
            let words = inputs[input].words(self.turn);
            let clusters: Vec<(i32, usize)> = (r_from + 1..r_to)
                .map(|rank| {
                    // A line into a group runs inside the group from the
                    // first row the group covers: it comes in through the
                    // border above its target, not across the group's
                    // other members.
                    let (cu, cv) = (self.covering(from, rank), self.covering(to, rank));
                    let cluster = if self.around(cu, cv) {
                        cv
                    } else if self.around(cv, cu) || rank - r_from <= r_to - rank {
                        cu
                    } else {
                        cv
                    };
                    (rank, cluster)
                })
                .collect();
            let label_rank = self.label_rank(from, to, &clusters);
            let middle = clusters
                .into_iter()
                .map(|(rank, cluster)| self.placeholder(cluster, rank, words.filter(|_| rank == label_rank)))
                .collect();
            self.edges[e].chain = Chain::Between(middle);
        }

        // A group with nothing in one of its rows still needs a place in
        // that row, or whatever is there would not know which side of the
        // group to be on. Innermost groups first: one's placeholder also
        // stands for the groups around it.
        let rows = self.clusters[ROOT].r2 as usize + 1;
        let mut present = vec![vec![false; rows]; self.clusters.len()];
        for node in &self.nodes {
            for c in self.groups_from(node.cluster) {
                present[c][node.rank as usize] = true;
            }
        }
        for i in 0..self.by_depth.len() {
            let c = self.by_depth[i];
            for rank in self.clusters[c].r1..=self.clusters[c].r2 {
                if !present[c][rank as usize] {
                    let node = self.add(Kind::Spine, c, 0.0, 0.0, 0.0);
                    self.nodes[node].rank = rank;
                    self.set.push(node);
                    for up in self.groups_from(c) {
                        present[up][rank as usize] = true;
                    }
                }
            }
        }

        self.ranks = vec![Vec::new(); rows];
        for (i, node) in self.nodes.iter().enumerate() {
            self.ranks[node.rank as usize].push(i);
        }
    }

    // ---------------------------------------------------------- 3. order --

    /// Sorts one row by `value`, keeping each group's members together and
    /// sibling groups in the order of their keys.
    fn arrange(&self, row: &[usize], value: &[f64]) -> Vec<usize> {
        let count = self.clusters.len();
        // For each cluster: its own nodes in this row, and the sum and
        // number of values anywhere inside it.
        let mut own: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut sum = vec![0.0; count];
        let mut inside = vec![0usize; count];
        for &n in row {
            own[self.nodes[n].cluster].push(n);
            for c in self.groups_from(self.nodes[n].cluster).chain([ROOT]) {
                sum[c] += value[n];
                inside[c] += 1;
            }
        }
        let mut out = Vec::with_capacity(row.len());
        self.emit(ROOT, &own, &sum, &inside, value, &mut out);
        out
    }

    fn emit(
        &self,
        c: usize,
        own: &[Vec<usize>],
        sum: &[f64],
        inside: &[usize],
        value: &[f64],
        out: &mut Vec<usize>,
    ) {
        // (value, is a cluster, index)
        let mut items: Vec<(f64, bool, usize)> = own[c].iter().map(|&n| (value[n], false, n)).collect();
        for &child in &self.clusters[c].children {
            if inside[child] > 0 {
                items.push((sum[child] / inside[child] as f64, true, child));
            }
        }
        items.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        // The groups among them, back into the places groups hold, in the
        // one order they keep in every row.
        let slots: Vec<usize> = (0..items.len()).filter(|&i| items[i].1).collect();
        let mut groups: Vec<(f64, bool, usize)> = slots.iter().map(|&i| items[i]).collect();
        groups.sort_by(|a, b| {
            let (ka, kb) = (self.clusters[a.2].key, self.clusters[b.2].key);
            ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal).then(a.2.cmp(&b.2))
        });
        for (slot, group) in slots.into_iter().zip(groups) {
            items[slot] = group;
        }
        for (_, is_cluster, index) in items {
            if is_cluster {
                self.emit(index, own, sum, inside, value, out);
            } else {
                out.push(index);
            }
        }
    }

    fn neighbours(&self) -> (Vec<Neighbours>, Vec<Neighbours>) {
        let mut up = vec![Neighbours::default(); self.nodes.len()];
        let mut down = vec![Neighbours::default(); self.nodes.len()];
        for edge in &self.edges {
            if edge.input.is_some() {
                for (a, b) in edge.hops() {
                    down[a].lines.push(b);
                    up[b].lines.push(a);
                }
            } else if self.nodes[edge.to].rank - self.nodes[edge.from].rank == 1 {
                down[edge.from].anchors.push(edge.to);
                up[edge.to].anchors.push(edge.from);
            }
        }
        (up, down)
    }

    fn order_fans(&mut self, down: &[Neighbours], crossings: usize) -> bool {
        // A global restart can disturb the order of sibling containers.
        if crossings < 2
            || self.clusters.len() > 2
            || self.edges.len() > quality::MAX_EDGES
            || !self.edges.iter().any(|e| e.placeholders().len() > 1 && down[e.from].lines.len() > 1)
        {
            return false;
        }
        // Restart with the widest downstream fans first. Sort the
        // entire approach with its target, including label rows.
        let mut fan: Vec<_> = down.iter().map(|n| n.lines.len()).collect();
        for edge in &self.edges {
            for &m in edge.placeholders() {
                fan[m] = fan[edge.to];
            }
        }
        for row in &mut self.ranks {
            row.sort_by_key(|&i| std::cmp::Reverse((fan[i], i)));
        }
        true
    }

    /// Puts each row in the order that crosses fewest lines.
    fn order(&mut self, automatic_ranks: bool) {
        let n = self.nodes.len();
        let (up, down) = self.neighbours();
        // Start with groups together, in the order things were written.
        let mut pos = vec![0.0f64; n];
        number(&self.ranks, &mut pos);
        for r in 0..self.ranks.len() {
            self.ranks[r] = self.arrange(&self.ranks[r], &pos);
        }
        number(&self.ranks, &mut pos);
        let mut left = Vec::new();
        let mut value = vec![0.0; n];
        let mut best = (self.crossings(&down, &pos, &mut left), self.ranks.clone());

        // Averages can split a fan. Restart from the best order with
        // leftmost neighbours, then look through label rows to separate
        // long links from boxes. Temporary same-row detours make these
        // estimates unreliable, so only retry between-row graphs.
        let between_rows = self.edges.iter().all(|e| !matches!(e.chain, Chain::Along(_)));
        for pass in [Order::Average, Order::Leftmost, Order::ThroughLabels, Order::Fan] {
            if best.0 == 0 {
                break;
            }
            let retry = matches!(pass, Order::Leftmost | Order::ThroughLabels);
            match pass {
                Order::Average => {}
                _ if !between_rows => break,
                Order::ThroughLabels | Order::Fan if !automatic_ranks => break,
                Order::Fan => {
                    if !self.order_fans(&down, best.0) {
                        break;
                    }
                    number(&self.ranks, &mut pos);
                }
                _ => {
                    self.ranks = best.1;
                    number(&self.ranks, &mut pos);
                    self.swap_neighbours(&up, &down, &mut pos);
                    best = (self.crossings(&down, &pos, &mut left), self.ranks.clone());
                }
            }
            let mut stable = 0;
            // Same-row links use the full averaging budget without restarting.
            let sweeps = if between_rows { 12 } else { 24 };
            for sweep in 0..sweeps {
                if stable == 2 || best.0 == 0 {
                    break;
                }
                let mut changed = false;
                let downward = sweep % 2 == 0;
                let restart = retry && sweep < 2;
                let neighbours = if downward { &up } else { &down };
                for step in 1..self.ranks.len() {
                    let r = if downward { step } else { self.ranks.len() - 1 - step };
                    let row = &self.ranks[r];
                    let previous = &self.ranks[if downward { r - 1 } else { r + 1 }];
                    // Compare positions from the same row. A label's place
                    // alone says little about where its line is going.
                    let virtual_row = |row: &[usize]| {
                        row.iter().all(|&i| matches!(self.nodes[i].kind, Kind::Label | Kind::Dummy))
                    };
                    let through = restart
                        && matches!(pass, Order::ThroughLabels)
                        && !virtual_row(row)
                        && virtual_row(previous);
                    if through {
                        for &n in previous {
                            value[n] = neighbours[n].average(&pos, pos[n]);
                        }
                    }
                    for &node in row {
                        let adjacent = &neighbours[node];
                        value[node] = if through {
                            adjacent.average(&value, pos[node])
                        } else if restart
                            && matches!(pass, Order::Leftmost)
                            && adjacent.lines.len() > 1
                            && adjacent.anchors.is_empty()
                        {
                            adjacent.lines.iter().map(|&n| pos[n]).fold(f64::INFINITY, f64::min)
                        } else {
                            adjacent.average(&pos, pos[node])
                        };
                    }
                    let sorted = self.arrange(row, &value);
                    changed |= sorted != *row;
                    self.ranks[r] = sorted;
                    for (i, &node) in self.ranks[r].iter().enumerate() {
                        pos[node] = i as f64;
                    }
                }
                self.rekey(&pos);
                stable = if changed || restart || sweep == 0 { 0 } else { stable + 1 };
                let count = self.crossings(&down, &pos, &mut left);
                if count < best.0 {
                    best = (count, self.ranks.clone());
                }
            }
        }

        // Settle on the best, and make every row agree on which way round
        // sibling groups go: positions depend on it.
        self.ranks = best.1;
        number(&self.ranks, &mut pos);
        self.rekey(&pos);
        for r in 0..self.ranks.len() {
            self.ranks[r] = self.arrange(&self.ranks[r], &pos);
        }
        number(&self.ranks, &mut pos);
        self.swap_neighbours(&up, &down, &mut pos);
    }

    /// Scan each row left to right. Add a node's lines together after
    /// counting, so lines sharing a source never count against one another.
    fn crossings(&self, down: &[Neighbours], pos: &[f64], left: &mut Vec<usize>) -> usize {
        let mut total = 0;
        for row in &self.ranks {
            left.clear();
            for &node in row {
                total += down[node].crossings(left, pos);
                left.extend_from_slice(&down[node].lines);
            }
        }
        total
    }

    /// Swap only within a group. Compare the rows above and below separately.
    fn swap_neighbours(&mut self, up: &[Neighbours], down: &[Neighbours], pos: &mut [f64]) {
        let crossed = |pos: &[f64], u: usize, v: usize| {
            up[v].crossings(&up[u].lines, pos) + down[v].crossings(&down[u].lines, pos)
        };
        for _ in 0..12 {
            let mut changed = false;
            for r in 0..self.ranks.len() {
                for i in 0..self.ranks[r].len().saturating_sub(1) {
                    let (u, v) = (self.ranks[r][i], self.ranks[r][i + 1]);
                    if self.nodes[u].cluster == self.nodes[v].cluster
                        && crossed(pos, v, u) < crossed(pos, u, v)
                    {
                        self.ranks[r].swap(i, i + 1);
                        pos.swap(u, v);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Each group's key: how far along its rows its members are, on average.
    fn rekey(&mut self, pos: &[f64]) {
        let mut sum = vec![0.0; self.clusters.len()];
        let mut count = vec![0usize; self.clusters.len()];
        for (i, node) in self.nodes.iter().enumerate() {
            let len = self.ranks[node.rank as usize].len() as f64;
            for c in self.groups_from(node.cluster) {
                sum[c] += (pos[i] + 0.5) / len;
                count[c] += 1;
            }
        }
        for c in 1..self.clusters.len() {
            if count[c] > 0 {
                self.clusters[c].key = sum[c] / count[c] as f64;
            }
        }
    }

    fn frame(&self) -> Bounds {
        let nodes = self.nodes.iter().filter(|n| n.kind == Kind::Real).map(|n| n.bounds());
        Bounds::enclosing(nodes.chain(self.clusters.iter().skip(1).map(|c| c.bounds())))
    }

    /// After placement, use actual distances rather than positions in a
    /// row. Aim each branch at the boxes it connects, and each group at
    /// its external neighbours. Siblings keep one order across all rows.
    fn align_branches(&mut self) -> bool {
        let mut goals = vec![Neighbours::default(); self.nodes.len()];
        let mut groups = vec![Neighbours::default(); self.clusters.len()];
        let x: Vec<_> = self.nodes.iter().map(|n| n.x).collect();
        for e in self.edges.iter().filter(|e| e.input.is_some()) {
            for (i, other) in [(e.from, e.to), (e.to, e.from)] {
                goals[i].lines.push(other);
                for c in self.groups_from(self.nodes[i].cluster).take_while(|&c| !self.in_cluster(other, c)) {
                    groups[c].lines.push(other);
                }
            }
            for &m in e.placeholders() {
                goals[m].lines.extend([e.from, e.to]);
            }
        }
        let value: Vec<_> = goals.iter().zip(&x).map(|(goal, &current)| goal.average(&x, current)).collect();
        // Order parallel branches by their upstream neighbours. A link
        // between branches should pull the endpoints together without
        // making the entire containers trade places.
        for (c, mut goal) in self.clusters.iter_mut().zip(groups) {
            let upstream = |&i: &usize| self.nodes[i].rank < c.r1;
            if goal.lines.iter().any(upstream) {
                goal.lines.retain(upstream);
            }
            c.key = goal.average(&x, (c.left + c.right) / 2.0);
        }
        let rows = self.ranks.iter().map(|row| self.arrange(row, &value)).collect::<Vec<_>>();
        if rows == self.ranks {
            return false;
        }
        let old = std::mem::replace(&mut self.ranks, rows);
        let (up, down) = self.neighbours();
        let mut pos = value;
        number(&self.ranks, &mut pos);
        self.swap_neighbours(&up, &down, &mut pos);
        old != self.ranks
    }

    // ---------------------------------------------------------- 4. place --

    /// The padded extent of direct members and nested groups. Process
    /// children first so their borders in `x` are already up to date.
    fn group_span(&self, c: usize, members: &[usize], x: &[f64]) -> Interval {
        let group = &self.clusters[c];
        let n = self.nodes.len();
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for &m in members {
            lo = lo.min(x[m] - self.nodes[m].wl);
            hi = hi.max(x[m] + self.nodes[m].wr);
        }
        for &child in &group.children {
            lo = lo.min(x[left_border(n, child)]);
            hi = hi.max(x[right_border(n, child)]);
        }
        let [left, right, ..] = self.turn.padding();
        Interval { lo: lo - left, hi: hi + right }
    }

    fn place_x(&mut self) {
        let n = self.nodes.len();
        let left_of = |c: usize| left_border(n, c);
        let right_of = |c: usize| right_border(n, c);
        let cons = self.separations();
        let topo = cons.order();
        let vars = topo.len();

        // Start packed to the left.
        let mut x = vec![0.0f64; vars];
        for &v in &topo {
            for &(l, gap) in &cons.left[v] {
                x[v] = x[v].max(x[l] + gap);
            }
        }

        let pulls = self.pulls();
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); self.clusters.len()];
        for (i, node) in self.nodes.iter().enumerate() {
            members[node.cluster].push(i);
        }

        // Nodes row by row, for sweeping down and back up.
        let down_order: Vec<usize> = self.ranks.iter().flatten().copied().collect();
        let up_order: Vec<usize> = self.ranks.iter().rev().flatten().copied().collect();

        let mut weight = vec![0.01; vars];
        for (v, pull) in pulls.iter().enumerate() {
            weight[v] = if pull.weight > 0.0 { pull.weight } else { 0.05 };
        }
        for sweep in 0..32 {
            // Borders depend on the previous solution. Compute their targets
            // before replacing node positions with this sweep's targets.
            for &c in &self.by_depth {
                let span = self.group_span(c, &members[c], &x);
                x[left_of(c)] = span.lo;
                x[right_of(c)] = span.hi;
            }
            // Each node sees the previous node's move, so one sweep can
            // carry a move the whole length of a long line.
            for &v in if sweep % 2 == 0 { &down_order } else { &up_order } {
                if let Some(target) = pulls[v].target(&x) {
                    x[v] = target;
                }
            }
            project(&cons, &topo, &mut x, &weight);
        }
        self.settle_within(&cons, &pulls, &mut x);
        if self.spread {
            self.align_lanes(&cons, &mut x);
        }
        for (i, node) in self.nodes.iter_mut().enumerate() {
            node.x = x[i];
        }
        // Borders: tight around what is inside, never past where the
        // solution had them (that room belongs to something else).
        for &c in &self.by_depth {
            let span = self.group_span(c, &members[c], &x);
            let cluster = &mut self.clusters[c];
            let (solved_l, solved_r) = (x[left_of(c)], x[right_of(c)]);
            let (mut left, mut right) = (span.lo.max(solved_l), span.hi.min(solved_r));
            if right - left < cluster.min_w {
                let middle = (left + right) / 2.0;
                left =
                    (middle - cluster.min_w / 2.0).clamp(solved_l, (solved_r - cluster.min_w).max(solved_l));
                right = left + cluster.min_w;
            }
            x[left_of(c)] = left;
            x[right_of(c)] = right;
            cluster.left = left;
            cluster.right = right;
        }
    }

    /// Last, with every group's borders where they now are: each box and
    /// placeholder in turn to the middle of what pulls on it, as far as its
    /// neighbours in its row and its group's borders let it. What presses
    /// on a group from outside no longer pushes what is in it out of line.
    fn settle_within(&self, cons: &Separations, pulls: &[Alignment], x: &mut [f64]) {
        // Until nothing moves, or long enough that what still does hardly
        // shows.
        for _ in 0..500 {
            let mut most = 0.0f64;
            for &v in self.ranks.iter().flatten() {
                let Some(want) = pulls[v].target(x) else { continue };
                if let Some(space) = cons.space(v, x) {
                    let to = want.clamp(space.lo, space.hi);
                    most = most.max((to - x[v]).abs());
                    x[v] = to;
                }
            }
            if most < 0.01 {
                break;
            }
        }
    }

    /// What must be left of what, and by how much: `(left, right, gap)`
    /// over the nodes and then each group's two borders.
    fn separations(&self) -> Separations {
        let n = self.nodes.len();
        let left_of = |c: usize| left_border(n, c);
        let right_of = |c: usize| right_border(n, c);
        let [left, right, ..] = self.turn.padding();
        let mut cons = Separations::new(n + 2 * self.clusters.len());
        for c in 1..self.clusters.len() {
            let cluster = &self.clusters[c];
            cons.push((left_of(c), right_of(c), cluster.min_w));
            if cluster.parent != ROOT {
                cons.push((left_of(cluster.parent), left_of(c), left));
                cons.push((right_of(c), right_of(cluster.parent), right));
            }
        }
        for (i, node) in self.nodes.iter().enumerate() {
            if node.cluster != ROOT {
                cons.push((left_of(node.cluster), i, left + node.wl));
                cons.push((i, right_of(node.cluster), node.wr + right));
            }
        }
        let node_sep = self.node_sep;
        let sep = |kind: Kind| if kind.on_a_line() { EDGE_SEP } else { node_sep };
        for row in &self.ranks {
            for pair in row.windows(2) {
                let (a, b) = (&self.nodes[pair[0]], &self.nodes[pair[1]]);
                let gap = if a.cluster == b.cluster { (sep(a.kind) + sep(b.kind)) / 2.0 } else { GROUP_SEP };
                cons.push(self.separate(pair[0], pair[1], gap));
            }
        }
        self.room_for_words(&mut cons);
        cons
    }

    /// Keep a gap between neighbours as seen from their common group.
    /// A child group occupies its whole width, regardless of which member
    /// happens to be in this row. Both ordinary gaps and labels use this.
    fn separate(&self, a: usize, b: usize, gap: f64) -> (usize, usize, f64) {
        let (l, r) = (&self.nodes[a], &self.nodes[b]);
        let shared = self.common(l.cluster, r.cluster);
        let border = |c| self.child_toward(shared, c);
        let n = self.nodes.len();
        let (left, before) =
            if l.cluster == shared { (a, l.wr) } else { (right_border(n, border(l.cluster)), 0.0) };
        let (right, after) =
            if r.cluster == shared { (b, r.wl) } else { (left_border(n, border(r.cluster)), 0.0) };
        (left, right, before + gap + after)
    }

    /// A line with words along a row, between two boxes with no box
    /// between them: room between them for its words, so that it can go
    /// straight across with them over it.
    fn room_for_words(&self, cons: &mut Separations) {
        for edge in &self.edges {
            let Chain::Along(m) = edge.chain else { continue };
            let (a, b) = (edge.from, edge.to);
            if self.nodes[m].kind != Kind::Label {
                continue;
            }
            let row = &self.ranks[self.nodes[a].rank as usize];
            let (Some(i), Some(j)) = (row.iter().position(|&v| v == a), row.iter().position(|&v| v == b))
            else {
                continue;
            };
            let (l, r) = if i < j { (i, j) } else { (j, i) };
            if row[l + 1..r].iter().all(|&v| self.nodes[v].kind != Kind::Real) {
                cons.push(self.separate(row[l], row[r], self.nodes[m].wr));
            }
        }
    }

    /// What pulls on what: lines, more strongly between two placeholders
    /// so long lines run straight. An anchor is drawn to the middle of
    /// its group without pulling back.
    fn pulls(&self) -> Vec<Alignment> {
        let mut pulls: Vec<Vec<(usize, f64)>> = vec![Vec::new(); self.nodes.len()];
        let soft = Kind::on_a_line;
        let mut along: Vec<(usize, usize)> = Vec::new();
        for edge in &self.edges {
            // A line along a row runs straight across whatever the distance:
            // its ends line up with what is above and below them instead.
            // Its placeholder, below, only drifts toward the middle of them,
            // giving way to everything else in its row.
            if let Chain::Along(m) = edge.chain {
                let (a, b) = (edge.from, edge.to);
                pulls[m].extend([(a, 0.02), (b, 0.02)]);
                along.push((a, b));
                continue;
            }
            if edge.input.is_some() {
                for (a, b) in edge.hops() {
                    let w = match (soft(self.nodes[a].kind), soft(self.nodes[b].kind)) {
                        (true, true) => 24.0,
                        (false, false) => 1.0,
                        _ => 2.0,
                    };
                    pulls[a].push((b, w));
                    pulls[b].push((a, w));
                }
            } else {
                let (anchor, member) = if matches!(self.nodes[edge.from].kind, Kind::Anchor { .. }) {
                    (edge.from, edge.to)
                } else {
                    (edge.to, edge.from)
                };
                pulls[anchor].push((member, 0.25));
            }
        }
        // A box with nothing above or below it to line up with stays near
        // the boxes it has lines to along its row.
        let alone: Vec<bool> = pulls.iter().map(Vec::is_empty).collect();
        for (a, b) in along {
            if alone[a] {
                pulls[a].push((b, 1.0));
            }
            if alone[b] {
                pulls[b].push((a, 1.0));
            }
        }
        pulls
            .into_iter()
            .map(|neighbours| Alignment { weight: neighbours.iter().map(|p| p.1).sum(), neighbours })
            .collect()
    }
}

/// Where a group's left border is among what x placement solves for: after
/// the `n` nodes, two to a group.
fn left_border(n: usize, c: usize) -> usize {
    n + 2 * c
}

/// And its right border.
fn right_border(n: usize, c: usize) -> usize {
    n + 2 * c + 1
}

/// Replace the requested positions with the closest ones by weight
/// that keep every required gap.
///
/// Variables are taken left to right. One that would sit too close to
/// something on its left is joined to it in a block that moves as one, to
/// the weighted mean of where its members want to be; the block may then be
/// too close to something further left, and joins that in turn.
fn project(cons: &Separations, topo: &[usize], want: &mut [f64], weight: &[f64]) {
    struct Block {
        // The block index is its first variable. Splice in another block
        // at the tail without allocating a list per variable per sweep.
        last: usize,
        /// Sum of weights, and of weight * (want - offset).
        w: f64,
        wd: f64,
        pos: f64,
    }
    let n = want.len();
    let mut next = vec![None; n];
    let mut block_of: Vec<usize> = (0..n).collect();
    let mut offset = vec![0.0f64; n];
    let mut blocks: Vec<Block> = (0..n)
        .map(|v| {
            let w = weight[v].max(1e-4);
            Block { last: v, w, wd: w * want[v], pos: want[v] }
        })
        .collect();

    for &v in topo {
        loop {
            let b = block_of[v];
            // The constraint into this block that is broken the most.
            let mut worst = None;
            let members = || std::iter::successors(Some(b), |&v| next[v]);
            for r in members() {
                for &(l, gap) in &cons.left[r] {
                    let lb = block_of[l];
                    if lb == b {
                        continue;
                    }
                    let broken = blocks[lb].pos + offset[l] + gap - (blocks[b].pos + offset[r]);
                    if broken > 1e-7 && worst.is_none_or(|(most, _)| broken > most) {
                        worst = Some((broken, (l, r, gap)));
                    }
                }
            }
            let Some((_, (l, r, gap))) = worst else { break };
            let lb = block_of[l];
            // Move this block's members into the left one, placed so the
            // broken constraint just holds.
            let shift = offset[l] + gap - offset[r];
            let (w, wd, last) = (blocks[b].w, blocks[b].wd, blocks[b].last);
            for var in members() {
                offset[var] += shift;
                block_of[var] = lb;
            }
            let left = &mut blocks[lb];
            next[left.last] = Some(b);
            left.last = last;
            left.w += w;
            left.wd += wd - shift * w;
            left.pos = left.wd / left.w;
        }
    }
    for v in 0..n {
        want[v] = blocks[block_of[v]].pos + offset[v];
    }
}

#[cfg(test)]
#[path = "../tests/graph.rs"]
mod tests;

/// Each node's place in its row, counted from the left.
fn number(ranks: &[Vec<usize>], pos: &mut [f64]) {
    for row in ranks {
        for (i, &node) in row.iter().enumerate() {
            pos[node] = i as f64;
        }
    }
}

/// Each minimum gap indexed from both ends, in insertion order.
struct Separations {
    left: Vec<Vec<(usize, f64)>>,
    right: Vec<Vec<(usize, f64)>>,
}

impl Separations {
    fn new(vars: usize) -> Self {
        Self { left: vec![Vec::new(); vars], right: vec![Vec::new(); vars] }
    }

    fn push(&mut self, (l, r, gap): (usize, usize, f64)) {
        self.left[r].push((l, gap));
        self.right[l].push((r, gap));
    }

    fn space(&self, v: usize, x: &[f64]) -> Option<Interval> {
        let lo = self.left[v].iter().map(|&(l, gap)| x[l] + gap).fold(f64::MIN, f64::max);
        let hi = self.right[v].iter().map(|&(r, gap)| x[r] - gap).fold(f64::MAX, f64::min);
        Interval::new(lo, hi)
    }

    /// Each variable follows everything that must be to its left.
    fn order(&self) -> Vec<usize> {
        let mut waiting: Vec<_> = self.left.iter().map(Vec::len).collect();
        let mut topo: Vec<_> = (0..waiting.len()).filter(|&v| waiting[v] == 0).collect();
        let mut at = 0;
        while at < topo.len() {
            let v = topo[at];
            at += 1;
            for &(r, _) in &self.right[v] {
                waiting[r] -= 1;
                if waiting[r] == 0 {
                    topo.push(r);
                }
            }
        }
        // If group orders ever disagree, still draw the unresolved variables.
        if topo.len() < waiting.len() {
            topo.extend((0..waiting.len()).filter(|&v| waiting[v] != 0));
        }
        topo
    }
}
