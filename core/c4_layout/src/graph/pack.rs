//! Alternative rankings for parallel containers, before adding placeholders.
use super::{Chain, Graph, Kind, ROOT};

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

    /// Try two neighbours per row when a long connection spans a single
    /// file of boxes. Only combine adjacent ranks, never reverse an edge.
    pub(super) fn balanced(&self) -> Option<Self> {
        if self.clusters.len() == 1
            || self.nodes.len() < 4
            || self.edges.iter().any(|e| e.reversed)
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
        let shared = |a: usize, b: usize, links: &[super::Neighbours]| {
            links[b].lines.iter().any(|n| links[a].lines.contains(n))
        };
        // Fold the outgoing leg of a fork only when it runs through an
        // external box and straight back into the group. Leave room below
        // for the return leg to reach the join without doubling back.
        let detour = |a: usize, b: usize, rest: &[usize]| {
            let [outside, back, ..] = *rest else { return false };
            cluster(outside) == ROOT
                && cluster(back) == cluster(a)
                && down[a].lines.contains(&b)
                && down[b].lines.contains(&outside)
                && down[outside].lines.contains(&back)
                && (down[a].lines.contains(&back) || shared(a, back, &down))
        };
        let mut g = self.clone();
        let mut row = 0;
        let mut remaining = order.as_slice();
        while !remaining.is_empty() {
            let count = match remaining {
                &[a, b, ref rest @ ..] if cluster(a) != ROOT && cluster(a) == cluster(b) => {
                    if detour(a, b, rest) {
                        3
                    } else if shared(a, b, &down) || shared(a, b, &up) {
                        2
                    } else {
                        1
                    }
                }
                _ => 1,
            };
            for &n in &remaining[..count] {
                g.nodes[n].rank = row;
            }
            remaining = &remaining[count..];
            row += 2;
        }
        (row < self.nodes.len() as i32 * 2).then_some(g)
    }

    /// The crossing sweeps ignore the direction of links within a row.
    /// Mirror the whole drawing to put an external target on the right,
    /// then order linked pairs within their own group.
    pub(super) fn order_pairs(&mut self) {
        let along = self.edges.iter().filter(|e| matches!(e.chain, Chain::Along(_)));
        let positions = |row: &[usize], n| row.iter().position(|&i| i == n).unwrap();
        if along.clone().any(|e| {
            let row = &self.ranks[self.nodes[e.from].rank as usize];
            self.nodes[e.to].cluster == ROOT && positions(row, e.from) > positions(row, e.to)
        }) {
            for row in &mut self.ranks {
                row.reverse();
            }
        }
        for e in along {
            let row = &mut self.ranks[self.nodes[e.from].rank as usize];
            let a = positions(row, e.from);
            let b = positions(row, e.to);
            if a > b {
                if self.nodes[e.to].cluster == ROOT {
                    // Keep the group together even with multiple detours.
                    row.remove(b);
                    row.push(e.to);
                } else {
                    row.swap(a, b);
                }
            }
        }
    }
}
