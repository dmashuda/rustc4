//! An alternative ranking for parallel containers, before adding placeholders.
use super::{Graph, Kind, ROOT};

impl Graph {
    /// A link between two containers can push an entire pipeline past the
    /// other one. Try sliding the later container back until its first box
    /// lines up with the earliest box feeding it. Keep internal ranks intact.
    pub(super) fn compact(&self) -> Option<Self> {
        if self.clusters[ROOT].children.len() < 2 {
            return None;
        }
        let outer: Vec<_> =
            self.nodes.iter().map(|n| self.groups_from(n.cluster).last().unwrap_or(ROOT)).collect();
        let mut starts = vec![i32::MAX; self.clusters.len()];
        for (n, &c) in self.nodes.iter().zip(&outer) {
            if n.kind == Kind::Real {
                starts[c] = starts[c].min(n.rank);
            }
        }
        // Spend the one extra placement on the most staggered pair.
        let (shift, group) = self
            .edges
            .iter()
            .filter_map(|e| {
                let (a, b) = (outer[e.from], outer[e.to]);
                (a != ROOT
                    && b != ROOT
                    && a != b
                    && starts[b] != i32::MAX
                    && self.nodes[e.from].kind == Kind::Real)
                    .then(|| (starts[b] - self.nodes[e.from].rank, b))
            })
            .max()?;
        if shift < 2 {
            return None;
        }
        let mut g = self.clone();
        for (n, &c) in g.nodes.iter_mut().zip(&outer) {
            if c == group {
                n.rank -= shift;
            }
        }
        for i in 0..g.edges.len() {
            let e = &g.edges[i];
            if (outer[e.from] == group) == (outer[e.to] == group) {
                continue;
            }
            let delta = g.nodes[e.to].rank - g.nodes[e.from].rank;
            // A group anchor can move out another step to leave a row for
            // the caption. Never reverse a dependency between real boxes.
            if delta < 0 && matches!(g.nodes[e.to].kind, Kind::Anchor { late: false }) {
                if -delta < e.minlen {
                    g.nodes[e.to].rank -= e.minlen;
                }
                g.turn(i);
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
