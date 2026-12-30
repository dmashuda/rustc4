//! Right-angle routing on the placed diagram. Keep the ports, group
//! clipping and caption space chosen by the layered layout. Search only
//! along lanes through the ports and beside nearby obstacles.

use super::{
    APART, Bounds, InEdge, InNode, LABEL_GAP, MARGIN, Output, Rect, Route, STUB, TEXT_CLEARANCE,
    path::{self, Point},
};
use crate::draw::round;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) fn bounds(r: Rect) -> Bounds {
    Bounds { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

fn inside(nodes: &[InNode], mut node: usize, group: usize) -> bool {
    while let Some(parent) = nodes[node].parent {
        if parent == group {
            return true;
        }
        node = parent;
    }
    false
}

/// A connection to a member can enter its group but must still miss
/// the title, icon and navigation target.
pub(super) fn obstacles(nodes: &[InNode], rects: &[Rect], edge: &InEdge, labels: &[Bounds]) -> Vec<Bounds> {
    let mut blocks = labels.to_vec();
    for (i, (node, &rect)) in nodes.iter().zip(rects).enumerate() {
        if let Some(header) = node.header
            && (inside(nodes, edge.source, i) || inside(nodes, edge.target, i))
        {
            let h = header.place(rect);
            blocks.push(bounds(h.text));
            blocks.extend(h.navigation.map(bounds));
        } else if i != edge.source && i != edge.target {
            blocks.push(bounds(rect));
        }
    }
    blocks
}

/// Extend a port perpendicular to its side, leaving room for an arrowhead.
fn stub((x, y): Point, r: Bounds, length: f64) -> Point {
    let sides = [
        (x - r.left, (x - length, y)),
        (x - r.right, (x + length, y)),
        (y - r.top, (x, y - length)),
        (y - r.bottom, (x, y + length)),
    ];
    sides.into_iter().min_by(|a, b| a.0.abs().total_cmp(&b.0.abs())).unwrap().1
}

fn aligned(a: Point, b: Point) -> bool {
    a.0 == b.0 || a.1 == b.1
}

fn clear(a: Point, b: Point, blocks: &[Bounds]) -> bool {
    !blocks.iter().any(|&r| path::enters(a, b, r))
}

/// Drop grid subdivisions, so each straight run is one segment and
/// shortening it for the end markers cannot leave a tiny first leg.
fn simplify(points: impl IntoIterator<Item = Point>) -> Vec<Point> {
    let mut line: Vec<Point> = Vec::new();
    for (x, y) in points {
        let p = (round(x), round(y));
        if line.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = line.as_slice()
            && ((a.0 == b.0 && b.0 == p.0) || (a.1 == b.1 && b.1 == p.1))
        {
            line.pop();
            if line.last() == Some(&p) {
                continue;
            }
        }
        line.push(p);
    }
    line
}

pub(crate) fn route(out: &mut Output, nodes: &[InNode], edges: &[InEdge], saved: &[bool]) {
    let labels: Vec<_> = out.edges.iter().filter_map(|e| e.label.map(bounds)).collect();
    let canvas = Bounds { left: 0.0, top: 0.0, right: out.width, bottom: out.height }.grown(-MARGIN / 2.0);
    for (i, edge) in edges.iter().enumerate() {
        let (done, remaining) = out.edges.split_at_mut(i);
        let line = &mut remaining[0].points;
        if saved.get(i) == Some(&true) || edge.source == edge.target || line.len() < 2 {
            // Self-loops already have square corners and their own reserved strip.
            continue;
        }
        let (a, mut b) = (line[0], line[line.len() - 1]);
        let ends = [bounds(out.nodes[edge.source]), bounds(out.nodes[edge.target])];
        // Opposite ports can differ by a fraction of a pixel after placement.
        let (first, last) = (stub(a, ends[0], STUB), stub(b, ends[1], STUB));
        // Ports on the same side of neighboring boxes can also line up.
        // A direct route there would run along both box borders.
        let direct = if (a.0 - b.0).abs() < 0.5 && first.0 == a.0 && last.0 == b.0 {
            b.0 = a.0;
            true
        } else if (a.1 - b.1).abs() < 0.5 && first.1 == a.1 && last.1 == b.1 {
            b.1 = a.1;
            true
        } else {
            false
        };
        let mut blocks = obstacles(nodes, &out.nodes, edge, &labels);
        if direct && a != b && clear(a, b, &blocks) && clear(a, b, &ends) && !shared(a, b, done) {
            *line = vec![a, b];
            continue;
        }
        let window =
            Bounds::enclosing(line.iter().map(|&(x, y)| Bounds { left: x, top: y, right: x, bottom: y }))
                .grown(2.0 * STUB);
        let mut nearby: Vec<_> =
            blocks.iter().copied().filter(|r| window.overlaps(r.grown(LABEL_GAP))).collect();
        let mut connected = None;
        for (gap, length) in [(LABEL_GAP, STUB), (2.0, STUB), (0.1, 2.0)] {
            let (start, end) = (stub(a, ends[0], length), stub(b, ends[1], length));
            let mut walls: Vec<_> = nearby.iter().map(|r| r.grown(gap)).collect();
            if !clear(a, start, &walls) || !clear(b, end, &walls) {
                continue;
            }
            walls.extend(ends.map(|r| r.grown(length)));
            let grid = Grid::new(start, end, &walls, window, canvas);
            if let Some(path) = grid.search([a, start, end, b], &walls, done) {
                connected = Some(simplify([a].into_iter().chain(path).chain([b])));
                break;
            }
        }
        *line = connected.unwrap_or_else(|| {
            nearby.extend(ends);
            elbows(line, &nearby)
        });
        // A shift can leave the search window, so check all obstacles.
        blocks.extend(ends);
        separate(line, done, &blocks, canvas);
    }
}

/// Compare parallel runs in coordinates along and across the first run.
/// A perpendicular crossing can still be followed through the junction.
fn shared(p: Point, q: Point, done: &[Route]) -> bool {
    let axes = |(x, y): Point| if p.1 == q.1 { (x, y) } else { (y, x) };
    let ((a, axis), (b, _)) = (axes(p), axes(q));
    done.iter().any(|r| {
        r.points.windows(2).any(|pair| {
            let ((c, y), (d, z)) = (axes(pair[0]), axes(pair[1]));
            y == z && (axis - y).abs() <= TEXT_CLEARANCE && a.min(b) < c.max(d) && c.min(d) < a.max(b)
        })
    })
}

/// A grid step can be shorter than the shared port allowance in
/// path::penalty. Check again on whole runs after merging the steps,
/// including routes made by the elbow fallback.
fn separate(line: &mut [Point], done: &[Route], blocks: &[Bounds], canvas: Bounds) {
    for i in 2..line.len().saturating_sub(1) {
        let (a, p, q, b) = (line[i - 2], line[i - 1], line[i], line[i + 1]);
        if !shared(p, q, done) {
            continue;
        }
        // Slide both bends together, preserving turn directions and
        // enough of each adjacent leg for a marker at either port.
        let horizontal = p.1 == q.1;
        let normal = |(x, y): Point| if horizontal { y } else { x };
        let shift = |(x, y): Point, by| if horizontal { (x, y + by) } else { (x + by, y) };
        let room = |end: Point, by: f64| {
            let old = normal(p) - normal(end);
            (old + by) * old.signum() >= STUB.min(old.abs())
        };
        for by in [-APART, APART, -2.0 * APART, 2.0 * APART] {
            if !room(a, by) || !room(b, by) {
                continue;
            }
            let (u, v) = (shift(p, by), shift(q, by));
            // The swept rectangle includes any extension of the adjacent legs.
            let swept =
                Bounds { left: p.0.min(v.0), right: p.0.max(v.0), top: p.1.min(v.1), bottom: p.1.max(v.1) };
            if swept.within(canvas)
                && !blocks.iter().any(|r| swept.grown(TEXT_CLEARANCE).overlaps(*r))
                && !shared(p, u, done)
                && !shared(u, v, done)
                && !shared(v, q, done)
            {
                line[i - 1] = u;
                line[i] = v;
                break;
            }
        }
    }
}

/// For crowded ports or an oversized grid, keep the original detour.
/// If neither elbow is clear, split the diagonal at obstacle sides. Within
/// each vertical strip a clear diagonal stays in one free interval, so
/// its horizontal and vertical legs can use that same interval.
pub(super) fn elbows(line: &[Point], blocks: &[Bounds]) -> Vec<Point> {
    let mut out = vec![line[0]];
    for pair in line.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        if !aligned(p, q) {
            let corners = [(p.0, q.1), (q.0, p.1)];
            if let Some(c) = corners.into_iter().find(|&c| clear(p, c, blocks) && clear(c, q, blocks)) {
                out.push(c);
            } else {
                let mut cuts: Vec<_> = blocks
                    .iter()
                    .flat_map(|r| [r.left, r.right])
                    .filter(|&x| x > p.0.min(q.0) && x < p.0.max(q.0))
                    .collect();
                cuts.sort_by(f64::total_cmp);
                cuts.dedup();
                if p.0 > q.0 {
                    cuts.reverse();
                }
                let mut y = p.1;
                for x in cuts {
                    out.push((x, y));
                    y = p.1 + (q.1 - p.1) * ((x - p.0) / (q.0 - p.0));
                    out.push((x, y));
                }
                out.push((q.0, y));
            }
        }
        out.push(q);
    }
    simplify(out)
}

struct Grid {
    xs: Vec<f64>,
    ys: Vec<f64>,
}

impl Grid {
    fn new(a: Point, b: Point, walls: &[Bounds], window: Bounds, canvas: Bounds) -> Self {
        let lanes = |a: f64, b: f64, lo: f64, hi: f64, at: fn(&Bounds) -> [f64; 2]| {
            let mut axis = vec![a, b, (a + b) / 2.0, lo, hi];
            axis.extend(walls.iter().flat_map(at).filter(|v| lo <= *v && *v <= hi));
            axis.sort_by(f64::total_cmp);
            axis.dedup();
            axis
        };
        Self {
            xs: lanes(a.0, b.0, window.left.max(canvas.left), window.right.min(canvas.right), |r| {
                [r.left, r.right]
            }),
            ys: lanes(a.1, b.1, window.top.max(canvas.top), window.bottom.min(canvas.bottom), |r| {
                [r.top, r.bottom]
            }),
        }
    }

    fn index(&self, (x, y): Point) -> usize {
        let find = |axis: &[f64], v| axis.iter().position(|&a| a == v).unwrap();
        find(&self.ys, y) * self.xs.len() + find(&self.xs, x)
    }

    fn point(&self, i: usize) -> Point {
        (self.xs[i % self.xs.len()], self.ys[i / self.xs.len()])
    }

    /// A* with Manhattan distance. Keep arrivals along the two axes
    /// separate since only a change of direction pays for a bend.
    fn search(&self, [a, start, end, b]: [Point; 4], walls: &[Bounds], done: &[Route]) -> Option<Vec<Point>> {
        let (w, h) = (self.xs.len(), self.ys.len());
        // Cap the per-edge working set even on dense, untrusted models.
        if w > 65_536 / h {
            return None;
        }
        let mut cost = vec![u64::MAX; 2 * w * h];
        let mut prev = vec![None; 2 * w * h];
        let mut queue = BinaryHeap::new();
        let (from, to) = (self.index(start), self.index(end));
        let distance = |a: Point, b: Point| ((a.0 - b.0).abs() + (a.1 - b.1).abs()) * 100.0;
        // The two port stubs count too. Prefer a bend with room on
        // both sides over turning immediately beside an arrowhead.
        let initial = 2 * from + usize::from(a.0 == start.0);
        let final_axis = usize::from(b.0 == end.0);
        cost[initial] = 0;
        queue.push(Reverse((0, 0, initial)));
        while let Some(Reverse((_, paid, key))) = queue.pop() {
            if paid != cost[key] {
                continue;
            }
            let i = key / 2;
            if i == to {
                let mut path = Vec::new();
                let mut at = Some(key);
                while let Some(k) = at {
                    path.push(self.point(k / 2));
                    at = prev[k];
                }
                path.reverse();
                return Some(path);
            }
            let p = self.point(i);
            let next = [
                (i % w > 0, i.wrapping_sub(1), 0),
                (i % w + 1 < w, i + 1, 0),
                (i >= w, i.wrapping_sub(w), 1),
                (i + w < w * h, i + w, 1),
            ];
            for (valid, j, axis) in next {
                if !valid {
                    continue;
                }
                let q = self.point(j);
                let dest = 2 * j + axis;
                let bends = u64::from(axis != key % 2) + u64::from(j == to && axis != final_axis);
                let mut price = paid + distance(p, q).round() as u64 + bends * (STUB * 100.0) as u64;
                if (i == from || j == to) && bends > 0 {
                    price += 100;
                }
                if price >= cost[dest] || !clear(p, q, walls) {
                    continue;
                }
                let penalty: f64 = done.iter().map(|line| path::penalty(p, q, &line.points)).sum();
                price += (penalty * 100.0) as u64;
                // Four extra units per unit of occupied lane make a short
                // detour cheaper even on steps below the stub allowance.
                if shared(p, q, done) {
                    price += (4.0 * distance(p, q)).round() as u64;
                }
                if price < cost[dest] {
                    cost[dest] = price;
                    prev[dest] = Some(key);
                    queue.push(Reverse((price + distance(q, end) as u64, price, dest)));
                }
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "../../tests/graph/ortho.rs"]
mod tests;
