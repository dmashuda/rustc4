//! Routing: each line through its placeholders, then as straight as the
//! others leave room for, turned to the direction asked for; and a box for
//! everything, starting at the margin.

use c4_model::Direction;

use super::build::{Inputs, Placed};
use super::{
    CLEAR_BOX, CLEAR_GROUP, CORNER, Edge, Graph, InEdge, Kind, LABEL_GAP, LOOP, MARGIN, Output, Rect, Route,
    STUB,
};

/// Everything is worked out as if lines ran top to bottom: this turns it
/// the way they are to run.
#[derive(Clone, Copy)]
pub(super) struct Turn(pub(super) Direction);

impl Turn {
    fn point(self, x: f64, y: f64) -> (f64, f64) {
        match self.0 {
            Direction::TopBottom => (x, y),
            Direction::BottomTop => (x, -y),
            Direction::LeftRight => (y, x),
            Direction::RightLeft => (-y, x),
        }
    }

    fn rect(self, x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        let (ax, ay) = self.point(x0, y0);
        let (bx, by) = self.point(x1, y1);
        Rect { x: ax.min(bx), y: ay.min(by), w: (ax - bx).abs(), h: (ay - by).abs() }
    }
}

/// A line through its placeholders, before it is straightened.
struct Draft {
    input: usize,
    a: usize,
    b: usize,
    flat: bool,
    reversed: bool,
    pts: Vec<(f64, f64)>,
    /// The corners it keeps whatever else it may leave out.
    kept: Vec<usize>,
    /// The placeholder with its words, and that one's corners.
    words: Option<(usize, Vec<usize>)>,
    label: Option<Rect>,
}

/// The lines as they are straightened, one after another: each as straight
/// as the boxes, the groups and the lines before it leave room for.
struct Router<'a> {
    g: &'a Graph,
    turn: Turn,
    /// What a line must stay clear of: (left, top, right, bottom), and the
    /// box, or the placeholder with a line's words, it is.
    boxes: Vec<([f64; 4], usize)>,
    /// The same of each group.
    groups: Vec<[f64; 4]>,
    /// Every line as it now stands.
    lines: Vec<Vec<(f64, f64)>>,
}

impl<'a> Router<'a> {
    fn new(g: &'a Graph, turn: Turn, lines: Vec<Vec<(f64, f64)>>) -> Router<'a> {
        // What a line must stay clear of: (left, top, right, bottom), and the
        // box, or after the boxes the group, it is.
        let mut boxes: Vec<([f64; 4], usize)> = Vec::new();
        for (i, n) in g.nodes.iter().enumerate() {
            match n.kind {
                Kind::Real => boxes.push((
                    [
                        n.x - n.wl - CLEAR_BOX,
                        n.y - n.h / 2.0 - CLEAR_BOX,
                        n.x + n.wr + CLEAR_BOX,
                        n.y + n.h / 2.0 + CLEAR_BOX,
                    ],
                    i,
                )),
                // The words of a line, beside it.
                Kind::Label => boxes.push(([n.x + 2.0, n.y - n.h / 2.0, n.x + n.wr, n.y + n.h / 2.0], i)),
                _ => {}
            }
        }
        let groups: Vec<[f64; 4]> = g
            .clusters
            .iter()
            .map(|c| {
                [c.left - CLEAR_GROUP, c.top - CLEAR_GROUP, c.right + CLEAR_GROUP, c.bottom + CLEAR_GROUP]
            })
            .collect();
        Router { g, turn, boxes, groups, lines }
    }

    /// Between two corners it keeps a line goes as straight as it can
    /// without coming near a box or its words (but those of `a`, `b` and
    /// `but`), or into a group neither of its ends is in.
    fn straighten(
        &self,
        pts: &[(f64, f64)],
        kept: &[usize],
        a: usize,
        b: usize,
        but: usize,
    ) -> Vec<(f64, f64)> {
        let g = self.g;
        let (ca, cb) = (g.nodes[a].cluster, g.nodes[b].cluster);
        let clear = |p: (f64, f64), q: (f64, f64)| {
            self.boxes.iter().all(|&(r, n)| n == a || n == b || n == but || !crosses(p, q, r))
                && (1..g.clusters.len())
                    .all(|c| g.around(c, ca) || g.around(c, cb) || !crosses(p, q, self.groups[c]))
        };
        let mut straight = vec![pts[0]];
        let mut i = 0;
        while i + 1 < pts.len() {
            let limit = kept.iter().copied().find(|&k| k > i).unwrap_or(pts.len() - 1);
            let next = (i + 2..=limit).rev().find(|&j| clear(pts[i], pts[j])).unwrap_or(i + 1);
            straight.push(pts[next]);
            i = next;
        }
        straight
    }

    /// The line as it is drawn, and the input edge it draws.
    fn settle(&mut self, at: usize, draft: Draft) -> (usize, Route) {
        let Draft { input, a, b, flat, reversed, mut pts, mut kept, words, mut label } = draft;
        // Through its placeholders a line turns a little at every row.
        // Between two corners it keeps it goes as straight as it can
        // without coming near a box or its words, or into a group neither
        // of its ends is in.
        if !flat {
            // Its words go with it, beside wherever it now passes their
            // row, if there is room for them there, clear of every other
            // line; if not, the line keeps to where its words are.
            let mut moved = None;
            if let Some((m, _)) = &words {
                let node = &self.g.nodes[*m];
                let free = self.straighten(&pts, &kept, a, b, *m);
                let (top, bottom) = (node.y - node.h / 2.0, node.y + node.h / 2.0);
                let x = x_at(&free, top).max(x_at(&free, bottom));
                let place = [x + 2.0, top, x + node.wr, bottom];
                let over =
                    |r: [f64; 4]| place[0] < r[2] && r[0] < place[2] && place[1] < r[3] && r[1] < place[3];
                let within = |r: [f64; 4]| {
                    place[0] >= r[0] && place[2] <= r[2] && place[1] >= r[1] && place[3] <= r[3]
                };
                let pad = [place[0] - 3.0, place[1] - 3.0, place[2] + 3.0, place[3] + 3.0];
                let fits = self.boxes.iter().all(|&(r, n)| n == *m || !over(r))
                    && self.g.clusters.iter().skip(1).all(|c| {
                        !over([c.left - 4.0, c.top - 4.0, c.right + 4.0, c.bottom + 4.0])
                            || within([c.left + 4.0, c.top + 4.0, c.right - 4.0, c.bottom - 4.0])
                    })
                    && self.lines.iter().enumerate().all(|(other, line)| {
                        other == at || line.windows(2).all(|w| !crosses(w[0], w[1], pad))
                    });
                if fits {
                    moved = Some((free, *m, place));
                    label = Some(self.turn.rect(x + LABEL_GAP, top, x + node.wr - LABEL_GAP, bottom));
                }
            }
            if let Some((free, m, place)) = moved {
                pts = free;
                if let Some(entry) = self.boxes.iter_mut().find(|(_, n)| *n == m) {
                    entry.0 = place;
                }
            } else {
                if let Some((_, corners)) = &words {
                    kept.extend(corners);
                    kept.sort_unstable();
                }
                pts = self.straighten(&pts, &kept, a, b, usize::MAX);
            }
            pts = cornered(&pts);
        }
        // A line to a group stops at the group's border.
        if self.g.nodes[a].kind != Kind::Real {
            clip_start(&mut pts, &self.g.cluster_rect(self.g.nodes[a].cluster));
        }
        if self.g.nodes[b].kind != Kind::Real {
            pts.reverse();
            clip_start(&mut pts, &self.g.cluster_rect(self.g.nodes[b].cluster));
            pts.reverse();
        }
        self.lines[at] = pts.clone();
        if reversed {
            pts.reverse();
        }
        pts.dedup_by(|p, q| (p.0 - q.0).abs() < 0.01 && (p.1 - q.1).abs() < 0.01);
        let turn = self.turn;
        (input, Route { points: pts.into_iter().map(|(x, y)| turn.point(x, y)).collect(), label })
    }
}

impl Graph {
    /// Where each input node is: a box, or a group's border.
    pub(super) fn rects(&self, inputs: &Inputs, turn: Turn) -> Vec<Rect> {
        inputs
            .placed
            .iter()
            .zip(&inputs.room)
            .map(|(placed, room)| match *placed {
                Placed::Box(node) => {
                    let n = &self.nodes[node];
                    turn.rect(n.x - n.wl, n.y - n.h / 2.0, n.x + n.wr - room, n.y + n.h / 2.0)
                }
                Placed::Group(cluster) => {
                    let c = &self.clusters[cluster];
                    turn.rect(c.left, c.top, c.right, c.bottom)
                }
            })
            .collect()
    }

    /// The route of each input edge that is not a loop; `bands` are the top
    /// and bottom of each row.
    pub(super) fn routes(&self, count: usize, bands: &[(f64, f64)], turn: Turn) -> Vec<Option<Route>> {
        // First every line through its placeholders, then each in turn as
        // straight as the others leave room for.
        let drafts: Vec<Draft> =
            self.edges.iter().filter_map(|edge| Some(self.draft(edge, edge.input?, bands, turn))).collect();
        let mut router = Router::new(self, turn, drafts.iter().map(|d| d.pts.clone()).collect());
        let mut routes: Vec<Option<Route>> = (0..count).map(|_| None).collect();
        for (at, draft) in drafts.into_iter().enumerate() {
            let (input, route) = router.settle(at, draft);
            routes[input] = Some(route);
        }
        routes
    }

    /// A line through each of its placeholders.
    fn draft(&self, edge: &Edge, input: usize, bands: &[(f64, f64)], turn: Turn) -> Draft {
        let chain = &edge.chain;
        let (a, b) = (chain[0], chain[chain.len() - 1]);
        // Between two boxes of one row: out of the bottom of one, round
        // under, and into the bottom of the other.
        let flat = self.set[a] == self.set[b];
        let port = |n: usize, other: usize, below: bool| -> (f64, f64) {
            let node = &self.nodes[n];
            if node.kind != Kind::Real {
                return (node.x, node.y);
            }
            // Leave from the side facing the other row, shifted toward
            // where the line is going so lines from one box fan out.
            let reach = (node.wl - 18.0).max(0.0);
            let shift = ((self.nodes[other].x - node.x) * 0.35).clamp(-reach, reach);
            (node.x + shift, if below { node.y + node.h / 2.0 } else { node.y - node.h / 2.0 })
        };
        let start = port(a, chain[1], true);
        let end = port(b, chain[chain.len() - 2], flat);
        let mut pts = vec![start];
        // The corners a line keeps whatever else it may leave out: its
        // ends, straight out of a box and into one, and beside its words.
        let mut kept = vec![0];
        if self.nodes[a].kind == Kind::Real {
            pts.push((start.0, start.1 + STUB));
            kept.push(1);
            // A box shorter than its row: straight on to the row's edge
            // before turning, or the line would cut across its neighbours.
            let bottom = bands[self.nodes[a].rank as usize].1;
            if bottom > start.1 + STUB + 1.0 {
                pts.push((start.0, bottom));
            }
        }
        let mut label = None;
        // The placeholder with the line's words, and its corners.
        let mut words: Option<(usize, Vec<usize>)> = None;
        for &m in &chain[1..chain.len() - 1] {
            let node = &self.nodes[m];
            let (top, bottom) = bands[node.rank as usize];
            if bottom - top > 0.5 && !flat {
                // Straight down through a row that has boxes in it.
                pts.push((node.x, top));
                pts.push((node.x, bottom));
            } else {
                pts.push((node.x, node.y));
            }
            if node.kind == Kind::Label {
                let from = if bottom - top > 0.5 && !flat { pts.len() - 2 } else { pts.len() - 1 };
                words = Some((m, (from..pts.len()).collect()));
                label = Some(turn.rect(
                    node.x + LABEL_GAP,
                    node.y - node.h / 2.0,
                    node.x + node.wr - LABEL_GAP,
                    node.y + node.h / 2.0,
                ));
            }
        }
        if flat {
            let bottom = bands[self.nodes[b].rank as usize].1;
            if bottom > end.1 + STUB + 1.0 {
                pts.push((end.0, bottom));
            }
            pts.push((end.0, end.1 + STUB));
        } else if self.nodes[b].kind == Kind::Real {
            let top = bands[self.nodes[b].rank as usize].0;
            if top < end.1 - STUB - 1.0 {
                pts.push((end.0, top));
            }
            pts.push((end.0, end.1 - STUB));
            kept.push(pts.len() - 1);
        }
        pts.push(end);
        kept.push(pts.len() - 1);
        Draft { input, a, b, flat, reversed: edge.reversed, pts, kept, words, label }
    }

    /// The loops: out of the side of a box and back.
    pub(super) fn loops(
        &self,
        edges: &[InEdge],
        inputs: &Inputs,
        horizontal: bool,
        turn: Turn,
        routes: &mut [Option<Route>],
    ) {
        // Several loops on one box share its side, one under another.
        for (k, &input) in inputs.loops.iter().enumerate() {
            let edge = &edges[input];
            let on_box = inputs.loops.iter().filter(|&&j| edges[j].source == edge.source).count();
            let nth = inputs.loops[..k].iter().filter(|&&j| edges[j].source == edge.source).count();
            let (right, top, h) = match inputs.placed[edge.source] {
                Placed::Box(node) => {
                    let n = &self.nodes[node];
                    (n.x + n.wr - inputs.room[edge.source], n.y - n.h / 2.0, n.h)
                }
                Placed::Group(cluster) => {
                    let c = &self.clusters[cluster];
                    (c.right, c.top, c.bottom - c.top)
                }
            };
            let slice = h / on_box as f64;
            let middle = top + slice * (nth as f64 + 0.5);
            let half = (slice / 2.0 - 4.0).clamp(2.0, 14.0);
            let (words_w, words_h) =
                if horizontal { (edge.label_h, edge.label_w) } else { (edge.label_w, edge.label_h) };
            let label = (words_w > 0.0).then(|| {
                let x = right + LOOP + LABEL_GAP;
                turn.rect(x, middle - words_h / 2.0, x + words_w, middle + words_h / 2.0)
            });
            let pts = [
                (right, middle - half),
                (right + LOOP, middle - half),
                (right + LOOP, middle + half),
                (right, middle + half),
            ];
            routes[input] =
                Some(Route { points: pts.into_iter().map(|(x, y)| turn.point(x, y)).collect(), label });
        }
    }
}

/// Everything moved so the drawing starts at the margin, and how big it is.
pub(super) fn fit(mut out_nodes: Vec<Rect>, routes: Vec<Option<Route>>) -> Output {
    let mut out_edges: Vec<Route> =
        routes.into_iter().map(|r| r.unwrap_or(Route { points: Vec::new(), label: None })).collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut cover = |r: &Rect| {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x + r.w);
        y1 = y1.max(r.y + r.h);
    };
    out_nodes.iter().for_each(&mut cover);
    for route in &out_edges {
        route.label.iter().for_each(&mut cover);
        for &(x, y) in &route.points {
            cover(&Rect { x, y, w: 0.0, h: 0.0 });
        }
    }
    let (dx, dy) = (MARGIN - x0, MARGIN - y0);
    for rect in &mut out_nodes {
        rect.x += dx;
        rect.y += dy;
    }
    for route in &mut out_edges {
        for p in &mut route.points {
            p.0 += dx;
            p.1 += dy;
        }
        if let Some(label) = &mut route.label {
            label.x += dx;
            label.y += dy;
        }
    }
    Output {
        nodes: out_nodes,
        edges: out_edges,
        width: x1 - x0 + 2.0 * MARGIN,
        height: y1 - y0 + 2.0 * MARGIN,
    }
}

/// The same path with a corner more before and after each turn. The curve
/// drawn through a path cuts its corners, the further the longer the
/// straights either side: this keeps it within a third of `CORNER` of
/// the path, which is nearer than a line is let come to a box.
fn cornered(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(pts.len() * 3);
    for pair in pts.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        out.push(p);
        let length = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
        if length > 2.0 * CORNER {
            let t = CORNER / length;
            out.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
            out.push((q.0 - (q.0 - p.0) * t, q.1 - (q.1 - p.1) * t));
        }
    }
    out.extend(pts.last());
    out
}

/// Where a path that only goes down is, across, when it is `y` down.
fn x_at(pts: &[(f64, f64)], y: f64) -> f64 {
    for pair in pts.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        if y <= q.1 {
            let t = if q.1 - p.1 > 1e-9 { ((y - p.1) / (q.1 - p.1)).clamp(0.0, 1.0) } else { 0.0 };
            return p.0 + (q.0 - p.0) * t;
        }
    }
    pts.last().map_or(0.0, |p| p.0)
}

/// Whether the straight line from `p` to `q` touches the rectangle
/// (left, top, right, bottom).
pub(super) fn crosses(p: (f64, f64), q: (f64, f64), r: [f64; 4]) -> bool {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    // For each side: how far along the line it is crossed, going in or out.
    for (d, near, far) in [(dx, r[0] - p.0, r[2] - p.0), (dy, r[1] - p.1, r[3] - p.1)] {
        if d.abs() < 1e-9 {
            if near > 0.0 || far < 0.0 {
                return false;
            }
        } else {
            let (a, b) = (near / d, far / d);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Cuts a path that starts inside `rect` back to where it last leaves it.
fn clip_start(pts: &mut Vec<(f64, f64)>, rect: &Rect) {
    for i in (0..pts.len().saturating_sub(1)).rev() {
        let (p, q) = (pts[i], pts[i + 1]);
        if rect.contains(p) && !rect.contains(q) {
            // How far along p -> q the border is.
            let mut t: f64 = 1.0;
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            if dx > 0.0 {
                t = t.min((rect.x + rect.w - p.0) / dx);
            } else if dx < 0.0 {
                t = t.min((rect.x - p.0) / dx);
            }
            if dy > 0.0 {
                t = t.min((rect.y + rect.h - p.1) / dy);
            } else if dy < 0.0 {
                t = t.min((rect.y - p.1) / dy);
            }
            let t = t.clamp(0.0, 1.0);
            let cut = (p.0 + dx * t, p.1 + dy * t);
            pts.drain(..=i);
            pts.insert(0, cut);
            return;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/graph/route.rs"]
mod tests;
