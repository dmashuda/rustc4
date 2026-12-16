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

use c4_model::{Direction, Rank};

mod build;
mod route;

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
/// How far in from a group's border its title is drawn, along its top.
pub(crate) const GROUP_TITLE_INSET: f64 = 16.0;
const MARGIN: f64 = 24.0;
/// How far a line runs straight out of a box before it may turn.
const STUB: f64 = 14.0;
/// A label sits this far to the side of its line.
const LABEL_GAP: f64 = 7.0;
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
    pub group: bool,
    /// A box's size. For a group, `w` is the least width its title needs.
    pub w: f64,
    pub h: f64,
    /// For a group, how far along its top its whole title reaches, from its
    /// border, with as much again after it as before; the group may be too
    /// narrow to show all of it. Nothing, for a box.
    pub title: f64,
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

impl Rect {
    fn contains(&self, p: (f64, f64)) -> bool {
        let e = 1e-6;
        p.0 >= self.x - e && p.0 <= self.x + self.w + e && p.1 >= self.y - e && p.1 <= self.y + self.h + e
    }
}

/// A rectangle by its edges: how things are placed, before they are
/// turned the way the lines run.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bounds {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Bounds {
    /// Bigger by `by` on every side; smaller, if it is less than nothing.
    fn grown(self, by: f64) -> Bounds {
        Bounds { left: self.left - by, top: self.top - by, right: self.right + by, bottom: self.bottom + by }
    }

    /// Whether any of it is over any of `other`.
    fn overlaps(self, other: Bounds) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }

    /// Whether all of it is inside `other`.
    fn within(self, other: Bounds) -> bool {
        self.left >= other.left
            && self.right <= other.right
            && self.top >= other.top
            && self.bottom <= other.bottom
    }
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
    fn words(&self, horizontal: bool) -> Option<(f64, f64)> {
        let (w, h) = if horizontal { (self.label_h, self.label_w) } else { (self.label_w, self.label_h) };
        (w > 0.0 && h > 0.0).then_some((w, h))
    }
}

const ROOT: usize = 0;

struct Cluster {
    parent: usize,
    children: Vec<usize>,
    depth: usize,
    /// Padding inside the border: left, right, top, bottom.
    pad: [f64; 4],
    min_w: f64,
    /// How far its title reaches along its top as drawn, from its border,
    /// with as much again after it as before.
    title: f64,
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

struct Edge {
    from: usize,
    to: usize,
    minlen: i32,
    weight: f64,
    /// The input edge this draws; `None` only holds an anchor in place.
    input: Option<usize>,
    reversed: bool,
    /// `from`, a placeholder per row between, `to`.
    chain: Vec<usize>,
}

struct Graph {
    nodes: Vec<Node>,
    clusters: Vec<Cluster>,
    edges: Vec<Edge>,
    /// Node indexes per row, left to right.
    ranks: Vec<Vec<usize>>,
    /// Between two rows of boxes, and between two boxes in a row.
    rank_sep: f64,
    node_sep: f64,
    /// For each node, the one it shares a row with because a `rank` says
    /// so: all of a set name the same node. Itself, for most.
    set: Vec<usize>,
    /// The set a `rank` puts on the first row, and the one on the last;
    /// `true` when nothing else may be on that row.
    first: Option<(usize, bool)>,
    last: Option<(usize, bool)>,
}

/// `rank_gap` and `node_gap`: how far apart rows are, and the boxes in a
/// row, where the view says rather than leaving it to the layout.
pub(crate) fn layout_spaced(
    nodes: &[InNode],
    edges: &[InEdge],
    direction: Direction,
    rank_gap: Option<f64>,
    node_gap: Option<f64>,
    ranks: &[InRank],
) -> Output {
    let horizontal = direction.is_horizontal();
    if nodes.is_empty() {
        return Output { nodes: Vec::new(), edges: Vec::new(), width: 2.0 * MARGIN, height: 2.0 * MARGIN };
    }
    let (mut g, inputs) = Graph::build(nodes, edges, direction, rank_gap, node_gap);
    g.rank_together(ranks, &inputs.placed);
    g.break_cycles();
    g.rank();
    g.across(edges, horizontal);
    g.spans();
    g.fill_in(edges, horizontal);
    g.order();
    g.place_x();
    let bands = g.place_y();

    let turn = route::Turn(direction);
    let mut routes = g.routes(edges.len(), &inputs, &bands, turn);
    g.loops(edges, &inputs, horizontal, turn, &mut routes);
    route::fit(g.rects(&inputs, turn), routes)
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

    /// Each step of a line, as (the node in the upper row, the one below).
    fn hops(&self, edge: &Edge) -> Vec<(usize, usize)> {
        let chain = &edge.chain;
        if chain.len() == 3 && self.set[chain[0]] == self.set[chain[2]] {
            return vec![(chain[0], chain[1]), (chain[2], chain[1])];
        }
        chain.windows(2).map(|pair| (pair[0], pair[1])).collect()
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

    /// Every group, those inside before those around them.
    fn innermost_first(&self) -> Vec<usize> {
        let mut groups: Vec<usize> = (1..self.clusters.len()).collect();
        groups.sort_by_key(|&c| std::cmp::Reverse(self.clusters[c].depth));
        groups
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

    fn cluster_rect(&self, c: usize) -> Rect {
        let c = &self.clusters[c];
        Rect { x: c.left, y: c.top, w: c.right - c.left, h: c.bottom - c.top }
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
            let (from, to) = (self.set[self.edges[e].from], self.set[self.edges[e].to]);
            if from != to && self.edges[e].input.is_some() && (Some(to) == first || Some(from) == last) {
                self.turn(e);
            }
        }
        // Each pass ends early only by turning a line that had not been
        // turned in it; the bound is for safety.
        for _ in 0..=self.edges.len() {
            let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
            for (i, e) in self.edges.iter().enumerate() {
                if self.set[e.from] != self.set[e.to] {
                    out[self.set[e.from]].push(i);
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
        let set = self.set.clone();
        let mut ins: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut outs: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, e) in self.edges.iter().enumerate() {
            if set[e.from] != set[e.to] {
                outs[set[e.from]].push(i);
                ins[set[e.to]].push(i);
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
    fn across(&mut self, inputs: &[InEdge], horizontal: bool) {
        for e in 0..self.edges.len() {
            let (from, to) = (self.edges[e].from, self.edges[e].to);
            let Some(input) = self.edges[e].input else { continue };
            if self.set[from] != self.set[to] {
                continue;
            }
            let cluster = self.common(self.nodes[from].cluster, self.nodes[to].cluster);
            let words = inputs[input].words(horizontal);
            let node = self.placeholder(cluster, self.nodes[from].rank + 1, words);
            self.edges[e].chain = vec![from, node, to];
        }
    }

    /// The rows each group covers.
    fn spans(&mut self) {
        let last = self.nodes.iter().map(|n| n.rank).max().unwrap_or(0);
        for i in 0..self.nodes.len() {
            let rank = self.nodes[i].rank;
            let mut c = self.nodes[i].cluster;
            while c != ROOT {
                self.clusters[c].r1 = self.clusters[c].r1.min(rank);
                self.clusters[c].r2 = self.clusters[c].r2.max(rank);
                c = self.clusters[c].parent;
            }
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

    fn fill_in(&mut self, inputs: &[InEdge], horizontal: bool) {
        for e in 0..self.edges.len() {
            let Some(input) = self.edges[e].input else { continue };
            if !self.edges[e].chain.is_empty() {
                continue;
            }
            let (from, to) = (self.edges[e].from, self.edges[e].to);
            let (r_from, r_to) = (self.nodes[from].rank, self.nodes[to].rank);
            let words = inputs[input].words(horizontal);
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
            let mut chain = vec![from];
            for (rank, cluster) in clusters {
                let here = words.filter(|_| rank == label_rank);
                chain.push(self.placeholder(cluster, rank, here));
            }
            chain.push(to);
            self.edges[e].chain = chain;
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
        for c in self.innermost_first() {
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

    /// Puts each row in the order that crosses fewest lines.
    fn order(&mut self) {
        let n = self.nodes.len();
        let mut up: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut down: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut segments: Vec<(usize, usize)> = Vec::new();
        for edge in &self.edges {
            if edge.input.is_some() {
                for (a, b) in self.hops(edge) {
                    down[a].push(b);
                    up[b].push(a);
                    segments.push((a, b));
                }
            } else if self.nodes[edge.to].rank - self.nodes[edge.from].rank == 1 {
                down[edge.from].push(edge.to);
                up[edge.to].push(edge.from);
            }
        }

        // Start with groups together, in the order things were written.
        let mut pos = vec![0.0f64; n];
        number(&self.ranks, &mut pos);
        for r in 0..self.ranks.len() {
            self.ranks[r] = self.arrange(&self.ranks[r], &pos);
        }
        number(&self.ranks, &mut pos);
        let mut best = (self.crossings(&segments, &pos), self.ranks.clone());

        for sweep in 0..24 {
            if best.0 == 0 {
                break;
            }
            let downward = sweep % 2 == 0;
            let rows: Vec<usize> = if downward {
                (1..self.ranks.len()).collect()
            } else {
                (0..self.ranks.len().saturating_sub(1)).rev().collect()
            };
            for r in rows {
                // Each node goes where the nodes it connects to in the row
                // just done are, on average; one with none stays put.
                let mut value = pos.clone();
                for &node in &self.ranks[r] {
                    let towards = if downward { &up[node] } else { &down[node] };
                    if !towards.is_empty() {
                        value[node] = towards.iter().map(|&t| pos[t]).sum::<f64>() / towards.len() as f64;
                    }
                }
                self.ranks[r] = self.arrange(&self.ranks[r], &value);
                for (i, &node) in self.ranks[r].iter().enumerate() {
                    pos[node] = i as f64;
                }
            }
            self.rekey(&pos);
            let count = self.crossings(&segments, &pos);
            if count < best.0 {
                best = (count, self.ranks.clone());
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
        self.swap_neighbours(&segments, &mut pos);
    }

    /// How many times the lines between neighbouring rows cross, with the
    /// nodes at `pos` in their rows.
    fn crossings(&self, segments: &[(usize, usize)], pos: &[f64]) -> usize {
        let mut per_row: Vec<Vec<(f64, f64)>> = vec![Vec::new(); self.ranks.len()];
        for &(a, b) in segments {
            per_row[self.nodes[a].rank as usize].push((pos[a], pos[b]));
        }
        let mut total = 0;
        for row in &per_row {
            for (i, p) in row.iter().enumerate() {
                for q in &row[i + 1..] {
                    if (p.0 < q.0 && p.1 > q.1) || (p.0 > q.0 && p.1 < q.1) {
                        total += 1;
                    }
                }
            }
        }
        total
    }

    /// Two neighbours in a row change places wherever their lines cross
    /// fewer times that way. Only two of one group: groups stay whole and
    /// in their order.
    fn swap_neighbours(&mut self, segments: &[(usize, usize)], pos: &mut [f64]) {
        let mut ends: Vec<Vec<usize>> = vec![Vec::new(); self.nodes.len()];
        for &(a, b) in segments {
            ends[a].push(b);
            ends[b].push(a);
        }
        let rank_of: Vec<i32> = self.nodes.iter().map(|node| node.rank).collect();
        // How often lines from `u` cross lines from `v`, `u` being first.
        let crossed = |pos: &[f64], u: usize, v: usize| -> usize {
            let mut total = 0;
            for &p in &ends[u] {
                for &q in &ends[v] {
                    if rank_of[p] == rank_of[q] && pos[p] > pos[q] {
                        total += 1;
                    }
                }
            }
            total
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

    // ---------------------------------------------------------- 4. place --

    fn place_x(&mut self) {
        let n = self.nodes.len();
        let left_of = |c: usize| left_border(n, c);
        let right_of = |c: usize| right_border(n, c);
        let vars = n + 2 * self.clusters.len();

        let cons = self.separations();
        let (ins, topo) = sorted(&cons, vars);

        // Start packed to the left.
        let mut x = vec![0.0f64; vars];
        for &v in &topo {
            for &c in &ins[v] {
                x[v] = x[v].max(x[cons[c].0] + cons[c].2);
            }
        }

        let pulls = self.pulls();
        let by_depth = self.innermost_first();
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); self.clusters.len()];
        for (i, node) in self.nodes.iter().enumerate() {
            members[node.cluster].push(i);
        }

        // Nodes row by row, for sweeping down and back up.
        let down_order: Vec<usize> = self.ranks.iter().flatten().copied().collect();
        let up_order: Vec<usize> = self.ranks.iter().rev().flatten().copied().collect();

        let mut want = vec![0.0f64; vars];
        let mut weight = vec![0.0f64; vars];
        for sweep in 0..32 {
            // Each node in turn moves to the middle of what pulls on it,
            // the next one seeing where the last one went: one sweep
            // carries a move the whole length of a long line.
            let mut moved = x.clone();
            for &v in if sweep % 2 == 0 { &down_order } else { &up_order } {
                let total: f64 = pulls[v].iter().map(|p| p.1).sum();
                if total > 0.0 {
                    moved[v] = pulls[v].iter().map(|&(other, w)| moved[other] * w).sum::<f64>() / total;
                    weight[v] = total;
                } else {
                    weight[v] = 0.05;
                }
                want[v] = moved[v];
            }
            // A border wants to be tight against what it holds.
            for &c in &by_depth {
                let (mut lo, mut hi) = (f64::MAX, f64::MIN);
                for &m in &members[c] {
                    lo = lo.min(x[m] - self.nodes[m].wl);
                    hi = hi.max(x[m] + self.nodes[m].wr);
                }
                for &child in &self.clusters[c].children {
                    lo = lo.min(want[left_of(child)]);
                    hi = hi.max(want[right_of(child)]);
                }
                want[left_of(c)] = lo - self.clusters[c].pad[0];
                want[right_of(c)] = hi + self.clusters[c].pad[1];
                weight[left_of(c)] = 0.01;
                weight[right_of(c)] = 0.01;
            }
            want[left_of(ROOT)] = x[left_of(ROOT)];
            want[right_of(ROOT)] = x[right_of(ROOT)];
            weight[left_of(ROOT)] = 0.01;
            weight[right_of(ROOT)] = 0.01;
            x = project(&cons, &ins, &topo, &want, &weight);
        }
        self.settle_within(&cons, &pulls, &mut x);

        for (i, node) in self.nodes.iter_mut().enumerate() {
            node.x = x[i];
        }
        // Borders: tight around what is inside, never past where the
        // solution had them (that room belongs to something else).
        for &c in &by_depth {
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for &m in &members[c] {
                lo = lo.min(self.nodes[m].x - self.nodes[m].wl);
                hi = hi.max(self.nodes[m].x + self.nodes[m].wr);
            }
            for &child in &self.clusters[c].children {
                lo = lo.min(self.clusters[child].left);
                hi = hi.max(self.clusters[child].right);
            }
            let cluster = &mut self.clusters[c];
            let (solved_l, solved_r) = (x[left_of(c)], x[right_of(c)]);
            let (mut left, mut right) =
                ((lo - cluster.pad[0]).max(solved_l), (hi + cluster.pad[1]).min(solved_r));
            if right - left < cluster.min_w {
                let middle = (left + right) / 2.0;
                left =
                    (middle - cluster.min_w / 2.0).clamp(solved_l, (solved_r - cluster.min_w).max(solved_l));
                right = left + cluster.min_w;
            }
            cluster.left = left;
            cluster.right = right;
        }
    }

    /// Last, with every group's borders where they now are: each box and
    /// placeholder in turn to the middle of what pulls on it, as far as its
    /// neighbours in its row and its group's borders let it. What presses
    /// on a group from outside no longer pushes what is in it out of line.
    fn settle_within(&self, cons: &[(usize, usize, f64)], pulls: &[Vec<(usize, f64)>], x: &mut [f64]) {
        let n = self.nodes.len();
        // For each node: what it must be right of, and left of, and by how much.
        let mut after: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        let mut before: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for &(l, r, gap) in cons {
            if r < n {
                after[r].push((l, gap));
            }
            if l < n {
                before[l].push((r, gap));
            }
        }
        // Until nothing moves, or long enough that what still does hardly
        // shows.
        for _ in 0..500 {
            let mut most = 0.0f64;
            for &v in self.ranks.iter().flatten() {
                let total: f64 = pulls[v].iter().map(|p| p.1).sum();
                if total <= 0.0 {
                    continue;
                }
                let want = pulls[v].iter().map(|&(other, w)| x[other] * w).sum::<f64>() / total;
                let lo = after[v].iter().map(|&(l, gap)| x[l] + gap).fold(f64::MIN, f64::max);
                let hi = before[v].iter().map(|&(r, gap)| x[r] - gap).fold(f64::MAX, f64::min);
                if lo <= hi {
                    let to = want.clamp(lo, hi);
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
    fn separations(&self) -> Vec<(usize, usize, f64)> {
        let n = self.nodes.len();
        let left_of = |c: usize| left_border(n, c);
        let right_of = |c: usize| right_border(n, c);
        let mut cons: Vec<(usize, usize, f64)> = Vec::new();
        for c in 1..self.clusters.len() {
            let cluster = &self.clusters[c];
            cons.push((left_of(c), right_of(c), cluster.min_w));
            if cluster.parent != ROOT {
                let outer = &self.clusters[cluster.parent];
                cons.push((left_of(cluster.parent), left_of(c), outer.pad[0]));
                cons.push((right_of(c), right_of(cluster.parent), outer.pad[1]));
            }
        }
        for (i, node) in self.nodes.iter().enumerate() {
            if node.cluster != ROOT {
                let cluster = &self.clusters[node.cluster];
                cons.push((left_of(node.cluster), i, cluster.pad[0] + node.wl));
                cons.push((i, right_of(node.cluster), node.wr + cluster.pad[1]));
            }
        }
        let node_sep = self.node_sep;
        let sep = |kind: Kind| if kind.on_a_line() { EDGE_SEP } else { node_sep };
        for row in &self.ranks {
            for pair in row.windows(2) {
                let (a, b) = (&self.nodes[pair[0]], &self.nodes[pair[1]]);
                if a.cluster == b.cluster {
                    cons.push((pair[0], pair[1], a.wr + (sep(a.kind) + sep(b.kind)) / 2.0 + b.wl));
                    continue;
                }
                let shared = self.common(a.cluster, b.cluster);
                let (left, reach_l) = if a.cluster == shared {
                    (pair[0], a.wr)
                } else {
                    (right_of(self.child_toward(shared, a.cluster)), 0.0)
                };
                let (right, reach_r) = if b.cluster == shared {
                    (pair[1], b.wl)
                } else {
                    (left_of(self.child_toward(shared, b.cluster)), 0.0)
                };
                cons.push((left, right, reach_l + GROUP_SEP + reach_r));
            }
        }
        self.room_for_words(&mut cons);
        cons
    }

    /// A line with words along a row, between two boxes with no box
    /// between them: room between them for its words, so that it can go
    /// straight across with them over it.
    fn room_for_words(&self, cons: &mut Vec<(usize, usize, f64)>) {
        for edge in &self.edges {
            let [a, m, b] = edge.chain[..] else { continue };
            if self.set[a] != self.set[b] || self.nodes[m].kind != Kind::Label {
                continue;
            }
            let row = &self.ranks[self.nodes[a].rank as usize];
            let (Some(i), Some(j)) = (row.iter().position(|&v| v == a), row.iter().position(|&v| v == b))
            else {
                continue;
            };
            let (l, r) = if i < j { (i, j) } else { (j, i) };
            if row[l + 1..r].iter().all(|&v| self.nodes[v].kind != Kind::Real) {
                // The words go between the borders the line crosses: room
                // from the outermost border it leaves (or the box, where it
                // leaves none) to the outermost it enters (or the box). The
                // boxes themselves stay where the rest of their groups put
                // them.
                let (a, b) = (row[l], row[r]);
                let (ca, cb) = (self.nodes[a].cluster, self.nodes[b].cluster);
                let shared = self.common(ca, cb);
                let n = self.nodes.len();
                let (left, reach_l) = if ca == shared {
                    (a, self.nodes[a].wr)
                } else {
                    (right_border(n, self.child_toward(shared, ca)), 0.0)
                };
                let (right, reach_r) = if cb == shared {
                    (b, self.nodes[b].wl)
                } else {
                    (left_border(n, self.child_toward(shared, cb)), 0.0)
                };
                cons.push((left, right, reach_l + self.nodes[m].wr + reach_r));
            }
        }
    }

    /// What pulls on what: lines, more strongly between two placeholders
    /// so long lines run straight. An anchor is drawn to the middle of
    /// its group without pulling back.
    fn pulls(&self) -> Vec<Vec<(usize, f64)>> {
        let mut pulls: Vec<Vec<(usize, f64)>> = vec![Vec::new(); self.nodes.len()];
        let soft = Kind::on_a_line;
        let mut along: Vec<(usize, usize)> = Vec::new();
        for edge in &self.edges {
            // A line along a row runs straight across whatever the distance:
            // its ends line up with what is above and below them instead.
            // Its placeholder, below, only drifts toward the middle of them,
            // giving way to everything else in its row.
            if let [a, m, b] = edge.chain[..]
                && self.set[a] == self.set[b]
            {
                pulls[m].extend([(a, 0.02), (b, 0.02)]);
                along.push((a, b));
                continue;
            }
            if edge.input.is_some() {
                for pair in edge.chain.windows(2) {
                    let w = match (soft(self.nodes[pair[0]].kind), soft(self.nodes[pair[1]].kind)) {
                        (true, true) => 24.0,
                        (false, false) => 1.0,
                        _ => 2.0,
                    };
                    pulls[pair[0]].push((pair[1], w));
                    pulls[pair[1]].push((pair[0], w));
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
    }

    /// Top-to-bottom positions; returns each row's top and bottom.
    fn place_y(&mut self) -> Vec<(f64, f64)> {
        let rows = self.ranks.len();
        let mut height = vec![0.0f64; rows];
        for node in &self.nodes {
            height[node.rank as usize] = height[node.rank as usize].max(node.h);
        }
        // Room above a row for the borders (and titles) of the groups that
        // start in it, and below for those that end in it.
        let by_depth = self.innermost_first();
        let mut above = vec![0.0f64; self.clusters.len()];
        let mut below = vec![0.0f64; self.clusters.len()];
        let mut extra_above = vec![0.0f64; rows];
        let mut extra_below = vec![0.0f64; rows];
        for &c in &by_depth {
            let cluster = &self.clusters[c];
            let (mut a, mut b) = (0.0f64, 0.0f64);
            for &child in &cluster.children {
                if self.clusters[child].r1 == cluster.r1 {
                    a = a.max(above[child]);
                }
                if self.clusters[child].r2 == cluster.r2 {
                    b = b.max(below[child]);
                }
            }
            above[c] = a + cluster.pad[2];
            below[c] = b + cluster.pad[3];
            extra_above[cluster.r1 as usize] = extra_above[cluster.r1 as usize].max(above[c]);
            extra_below[cluster.r2 as usize] = extra_below[cluster.r2 as usize].max(below[c]);
        }
        // A line that moves far sideways between two rows needs the rows
        // further apart, or it runs almost flat along the boxes.
        let rank_sep = self.rank_sep;
        let mut gap = vec![rank_sep / 2.0; rows];
        for edge in &self.edges {
            if edge.input.is_some() {
                for (a, b) in self.hops(edge) {
                    let (a, b) = (&self.nodes[a], &self.nodes[b]);
                    let sideways = (a.x - b.x).abs() * 0.8;
                    let r = a.rank as usize;
                    gap[r] = gap[r].max((sideways * 0.3).min(rank_sep * 1.5));
                }
            }
        }
        let mut bands = Vec::with_capacity(rows);
        let mut y = 0.0;
        for r in 0..rows {
            y += extra_above[r];
            bands.push((y, y + height[r]));
            y += height[r] + extra_below[r] + gap[r];
        }
        for node in &mut self.nodes {
            let (top, bottom) = bands[node.rank as usize];
            node.y = (top + bottom) / 2.0;
        }
        for c in 1..self.clusters.len() {
            let cluster = &mut self.clusters[c];
            cluster.top = bands[cluster.r1 as usize].0 - above[c];
            cluster.bottom = bands[cluster.r2 as usize].1 + below[c];
        }
        bands
    }
}

/// The positions closest to `want` (by `weight`) that satisfy every
/// `(left, right, gap)`: right at least `gap` past left.
///
/// Variables are taken left to right. One that would sit too close to
/// something on its left is joined to it in a block that moves as one, to
/// the weighted mean of where its members want to be; the block may then be
/// too close to something further left, and joins that in turn.
/// Where a group's left border is among what x placement solves for: after
/// the `n` nodes, two to a group.
fn left_border(n: usize, c: usize) -> usize {
    n + 2 * c
}

/// And its right border.
fn right_border(n: usize, c: usize) -> usize {
    n + 2 * c + 1
}

fn project(
    cons: &[(usize, usize, f64)],
    ins: &[Vec<usize>],
    topo: &[usize],
    want: &[f64],
    weight: &[f64],
) -> Vec<f64> {
    struct Block {
        vars: Vec<usize>,
        /// Sum of weights, and of weight * (want - offset).
        w: f64,
        wd: f64,
        pos: f64,
    }
    let n = want.len();
    let mut block_of: Vec<usize> = (0..n).collect();
    let mut offset = vec![0.0f64; n];
    let mut blocks: Vec<Block> = (0..n)
        .map(|v| {
            let w = weight[v].max(1e-4);
            Block { vars: vec![v], w, wd: w * want[v], pos: want[v] }
        })
        .collect();

    for &v in topo {
        loop {
            let b = block_of[v];
            // The constraint into this block that is broken the most.
            let mut worst: Option<(f64, usize)> = None;
            for &var in &blocks[b].vars {
                for &c in &ins[var] {
                    let (l, r, gap) = cons[c];
                    let lb = block_of[l];
                    if lb == b {
                        continue;
                    }
                    let broken = blocks[lb].pos + offset[l] + gap - (blocks[b].pos + offset[r]);
                    if broken > 1e-7 && worst.is_none_or(|(most, _)| broken > most) {
                        worst = Some((broken, c));
                    }
                }
            }
            let Some((_, c)) = worst else { break };
            let (l, r, gap) = cons[c];
            let lb = block_of[l];
            // Move this block's members into the left one, placed so the
            // broken constraint just holds.
            let shift = offset[l] + gap - offset[r];
            let moved = std::mem::take(&mut blocks[b].vars);
            let (w, wd) = (blocks[b].w, blocks[b].wd);
            for &var in &moved {
                offset[var] += shift;
                block_of[var] = lb;
            }
            let left = &mut blocks[lb];
            left.vars.extend(moved);
            left.w += w;
            left.wd += wd - shift * w;
            left.pos = left.wd / left.w;
        }
    }
    (0..n).map(|v| blocks[block_of[v]].pos + offset[v]).collect()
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

/// Which constraints end at each variable, and the variables in an order
/// that has each after everything that must be left of it.
fn sorted(cons: &[(usize, usize, f64)], vars: usize) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut ins: Vec<Vec<usize>> = vec![Vec::new(); vars];
    let mut outs: Vec<Vec<usize>> = vec![Vec::new(); vars];
    for (i, &(l, r, _)) in cons.iter().enumerate() {
        outs[l].push(i);
        ins[r].push(i);
    }
    let mut waiting: Vec<usize> = ins.iter().map(|v| v.len()).collect();
    let mut topo: Vec<usize> = (0..vars).filter(|&v| waiting[v] == 0).collect();
    let mut at = 0;
    while at < topo.len() {
        let v = topo[at];
        at += 1;
        for &c in &outs[v] {
            let r = cons[c].1;
            waiting[r] -= 1;
            if waiting[r] == 0 {
                topo.push(r);
            }
        }
    }
    // Cannot happen while rows agree on the order of groups; if it ever
    // did, an overlap is better than no drawing.
    if topo.len() < vars {
        let seen: std::collections::BTreeSet<usize> = topo.iter().copied().collect();
        topo.extend((0..vars).filter(|v| !seen.contains(v)));
    }
    (ins, topo)
}
