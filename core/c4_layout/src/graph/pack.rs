//! An alternative ranking for parallel containers, before adding placeholders.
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
}
