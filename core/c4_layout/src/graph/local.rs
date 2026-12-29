//! Placement within fixed borders. Align long routes across rows, then
//! measure rows on the shared grid or each container's independent grid.
use super::{GROUP_PAD, Graph, Interval, Kind, ROOT, Separations};

#[derive(Clone, Default)]
struct Row {
    height: f64,
    labels: usize,
    above: f64,
    below: f64,
    gap: f64,
    /// A connection across grids needs room on both sides of the border.
    earliest: f64,
}

impl Row {
    fn place(self, y: &mut f64) -> Interval {
        *y = (*y + self.above).max(self.earliest);
        let band = Interval { lo: *y, hi: *y + self.height };
        *y += self.height + self.below + self.gap;
        band
    }
}

impl Separations {
    pub(super) fn lane(&self, via: &[usize], x: &[f64]) -> Option<Interval> {
        let (&first, rest) = via.split_first()?;
        rest.iter().try_fold(self.space(first, x)?, |lane, &i| {
            let space = self.space(i, x)?;
            Interval::new(lane.lo.max(space.lo), lane.hi.min(space.hi))
        })
    }
}

impl Graph {
    pub(super) fn align_lanes(&self, cons: &Separations, x: &mut [f64]) {
        // Adjacent routes already have separation constraints in every row.
        // Straighten a long route only where all rows share a clear lane.
        for edge in &self.edges {
            let via = edge.placeholders();
            if via.len() < 3 {
                continue;
            }
            if let Some(lane) = cons.lane(via, x) {
                let mean = via.iter().map(|&i| x[i]).sum::<f64>() / via.len() as f64;
                let target = mean.clamp(lane.lo, lane.hi);
                for &i in via {
                    x[i] = target;
                }
            }
        }
    }

    /// With a previous placement, keep each outer container in its allotted
    /// space. Nested borders and their contents move together inside it.
    pub(super) fn place_y(&mut self, previous: Option<&[Interval]>) -> Vec<Interval> {
        let scope = if previous.is_some() { self.outer_groups() } else { vec![ROOT; self.clusters.len()] };
        let row = Row { gap: self.rank_sep / 2.0, ..Row::default() };
        let mut rows = vec![Vec::new(); self.clusters.len()];
        rows[ROOT] = vec![row.clone(); self.ranks.len()];
        if previous.is_some() {
            for &c in &self.clusters[ROOT].children {
                let group = &self.clusters[c];
                rows[c] = vec![row.clone(); (group.r2 - group.r1 + 1) as usize];
            }
        }
        let start: Vec<_> = scope.iter().map(|&c| self.clusters[c].r1).collect();
        let at = |c: usize, r: i32| (r - start[c]) as usize;
        let index = |n: &super::Node| (scope[n.cluster], at(n.cluster, n.rank));
        for n in &self.nodes {
            let (c, r) = index(n);
            let row = &mut rows[c][r];
            row.height = row.height.max(n.h);
            // Leave turning room on both sides of a busy caption row.
            // Explicit spacing takes precedence over automatic padding.
            if self.spread && self.caption_pad > 0.0 && n.kind == Kind::Label {
                row.labels += 1;
                if row.labels == 3 && r > 0 {
                    let gap = self.rank_sep / 2.0 + self.caption_pad;
                    row.gap = row.gap.max(gap);
                    let previous = &mut rows[c][r - 1];
                    previous.gap = previous.gap.max(gap);
                }
            }
        }
        // Padding stacks only where a child shares its parent's first or last row.
        let mut padding = vec![(0.0f64, 0.0f64); self.clusters.len()];
        for &c in &self.by_depth {
            let group = &self.clusters[c];
            let [.., top, bottom] = self.turn.padding(group.header);
            let (above, below) = padding[c];
            padding[c] = (above + top, below + bottom);
            let grid = &mut rows[scope[c]];
            let first = &mut grid[at(c, group.r1)];
            first.above = first.above.max(padding[c].0);
            let last = &mut grid[at(c, group.r2)];
            last.below = last.below.max(padding[c].1);
            let parent = &self.clusters[group.parent];
            if group.r1 == parent.r1 {
                padding[group.parent].0 = padding[group.parent].0.max(padding[c].0);
            }
            if group.r2 == parent.r2 {
                padding[group.parent].1 = padding[group.parent].1.max(padding[c].1);
            }
        }
        for edge in self.edges.iter().filter(|e| e.input.is_some()) {
            for (a, b) in edge.hops() {
                let (from, to) = (&self.nodes[a], &self.nodes[b]);
                let sideways = (from.x - to.x).abs() * 0.8;
                let (c, r) = index(from);
                let row = &mut rows[c][r];
                row.gap = row.gap.max((sideways * 0.3).min(self.rank_sep * 1.5));
                // Keep the two ends of a boundary hop within a border's
                // padding of their old rows, including label placeholders.
                if let Some(old) = previous
                    && scope[from.cluster] != scope[to.cluster]
                {
                    for i in [a, b] {
                        let (c, r) = index(&self.nodes[i]);
                        let row = &mut rows[c][r];
                        row.earliest = old[i].lo - GROUP_PAD.min(self.rank_sep / 2.0);
                    }
                }
            }
        }
        let grids: Vec<Vec<_>> = rows
            .into_iter()
            .enumerate()
            .map(|(c, grid)| {
                let mut y = if c == ROOT { 0.0 } else { self.clusters[c].top };
                grid.into_iter().map(|r| r.place(&mut y)).collect()
            })
            .collect();
        let bands = self
            .nodes
            .iter_mut()
            .enumerate()
            .map(|(i, n)| {
                let band = match previous {
                    Some(old) if n.cluster == ROOT => old[i],
                    _ => grids[scope[n.cluster]][at(n.cluster, n.rank)],
                };
                n.y = band.middle();
                band
            })
            .collect();
        for &c in &self.by_depth {
            let grid = &grids[scope[c]];
            let g = &mut self.clusters[c];
            g.top = grid[at(c, g.r1)].lo - padding[c].0;
            g.bottom = grid[at(c, g.r2)].hi + padding[c].1;
        }
        bands
    }
}
