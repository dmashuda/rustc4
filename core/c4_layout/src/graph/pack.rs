//! Alternative rankings for parallel containers, before adding placeholders.
use super::{Graph, Kind, ROOT};

impl Graph {
    /// A link between two containers can push an entire pipeline past the
    /// other one. Try sliding the later container back until its first box
    /// lines up with the earliest box feeding it. Keep internal ranks intact.
    pub(super) fn compact(&self) -> (Option<Self>, Option<Self>) {
        let groups = self.outer_groups();
        let outer: Vec<_> = self.nodes.iter().map(|n| groups[n.cluster]).collect();
        let mut starts = vec![i32::MAX; self.clusters.len()];
        for (n, &c) in self.nodes.iter().zip(&outer) {
            if n.kind == Kind::Real {
                starts[c] = starts[c].min(n.rank);
            }
        }
        // Preserve the single-pair alternative. When several containers
        // can move, also try their shifts together on the local grids.
        let mut shifts = vec![0; self.clusters.len()];
        for e in &self.edges {
            let (a, b) = (outer[e.from], outer[e.to]);
            if a == ROOT
                || b == ROOT
                || a == b
                || starts[b] == i32::MAX
                || self.nodes[e.from].kind != Kind::Real
            {
                continue;
            }
            let shift = starts[b] - self.nodes[e.from].rank;
            if shift >= 2 {
                shifts[b] = shifts[b].max(shift);
            }
        }
        let mut movable = (1..shifts.len()).filter(|&c| shifts[c] > 0);
        let Some(group) = movable.clone().max_by_key(|&c| shifts[c]) else { return (None, None) };
        let multiple = if movable.nth(1).is_some() { self.shifted(&outer, |c| shifts[c]) } else { None };
        let pair = self.shifted(&outer, |c| if c == group { shifts[c] } else { 0 });
        (pair, multiple)
    }

    fn shifted(&self, outer: &[usize], shift: impl Fn(usize) -> i32) -> Option<Self> {
        let mut g = self.clone();
        for (n, &c) in g.nodes.iter_mut().zip(outer) {
            n.rank -= shift(c);
        }
        for e in &g.edges {
            if shift(outer[e.from]) == shift(outer[e.to]) {
                continue;
            }
            let delta = g.nodes[e.to].rank - g.nodes[e.from].rank;
            // Each incoming group link has its own invisible endpoint.
            // Keep it ahead of the source, even when the group's first
            // box moves behind it. Clipping stops the line at the border.
            if delta < e.minlen && matches!(g.nodes[e.to].kind, Kind::Anchor { late: false }) {
                g.nodes[e.to].rank = g.nodes[e.from].rank + e.minlen;
            } else if delta != 0 && delta < e.minlen {
                return None;
            }
        }
        let top = g.nodes.iter().map(|n| n.rank).min()?;
        for n in &mut g.nodes {
            n.rank -= top;
        }
        Some(g)
    }

    /// A service connected to a distant neighbour can stretch an otherwise
    /// independent group across many rows. Try ranking its members together.
    /// Keep pipelines intact and leave nested borders and anchors alone.
    pub(super) fn columns(&self) -> Option<Self> {
        if self.clusters.len() != self.clusters[ROOT].children.len() + 1
            || self.nodes.iter().any(|n| n.kind != Kind::Real)
        {
            return None;
        }
        let mut independent = vec![true; self.clusters.len()];
        independent[ROOT] = false;
        for edge in &self.edges {
            let c = self.nodes[edge.from].cluster;
            if c == self.nodes[edge.to].cluster {
                independent[c] = false;
            }
        }
        let mut first = vec![None; self.clusters.len()];
        let mut set = self.set.clone();
        let mut changed = false;
        for (i, n) in self.nodes.iter().enumerate() {
            if independent[n.cluster] {
                set[i] = *first[n.cluster].get_or_insert(i);
                changed |= self.nodes[set[i]].rank != n.rank;
            }
        }
        if !changed {
            return None;
        }
        let mut g = self.clone();
        g.set = set;
        // Joining rows can close a loop through a pipeline. Allow links
        // between groups to turn, but preserve the original internal order.
        g.break_cycles();
        if self.edges.iter().zip(&g.edges).any(|(before, after)| {
            before.reversed != after.reversed
                && self.nodes[before.from].cluster == self.nodes[before.to].cluster
        }) {
            return None;
        }
        g.rank();
        // Start each group beside its earliest upstream neighbour.
        for e in &g.edges {
            let target = &mut g.clusters[g.nodes[e.to].cluster];
            target.key = target.key.min(g.nodes[e.from].cluster as f64);
        }
        Some(g)
    }

    /// Try two siblings per row when a long connection spans a single
    /// file of boxes. Only combine adjacent ranks, never reverse an edge.
    pub(super) fn balanced(&self) -> Option<Self> {
        if self.clusters.len() == 1
            || self.nodes.len() < 4
            || self.nodes.iter().any(|n| n.kind != Kind::Real)
            // Box ranks are two steps apart, with a label rank in between.
            || !self.edges.iter().any(|e| self.nodes[e.to].rank - self.nodes[e.from].rank >= 6)
        {
            return None;
        }
        let mut order: Vec<_> = (0..self.nodes.len()).collect();
        order.sort_by_key(|&i| self.nodes[i].rank);
        if order.windows(2).any(|p| self.nodes[p[0]].rank == self.nodes[p[1]].rank) {
            return None;
        }
        let cluster = |i: usize| self.nodes[i].cluster;
        let (up, down) = self.neighbours();
        // Siblings can share a source or destination. A fork can also
        // send a branch outside the group and a join can bring it back.
        let branch = |a: usize, b: usize, links: &[super::Neighbours]| {
            let from = &links[a].lines;
            links[b].lines.iter().any(|&n| from.contains(&n) || (from.len() > 1 && cluster(n) != cluster(a)))
        };
        let mut g = self.clone();
        let mut row = 0;
        let mut paired = false;
        for (i, pair) in order.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            // An external box between two members can sit beside their
            // container instead of opening an empty row through its middle.
            let beside = paired
                && cluster(b) == ROOT
                && cluster(a) != ROOT
                && order.get(i + 2).is_some_and(|&c| cluster(c) == cluster(a));
            paired = !paired
                && cluster(a) != ROOT
                && cluster(a) == cluster(b)
                && (branch(a, b, &down) || branch(b, a, &up));
            if !paired && !beside {
                row += 2;
            }
            g.nodes[b].rank = row;
        }
        (row < self.nodes[*order.last()?].rank).then_some(g)
    }
}
