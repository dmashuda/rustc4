//! Routing: each line through its placeholders, then as straight as the
//! others leave room for, turned to the direction asked for; and a box for
//! everything, starting at the margin.

use std::ops::Range;

use c4_model::Direction;

use super::build::{Inputs, Placed};
use super::geometry::crosses;
use super::{
    APART, Bounds, CLEAR_BOX, CLEAR_GROUP, CORNER, FAN_GAP, GROUP_PAD_TITLE, Graph, InEdge, Kind, LABEL_GAP,
    LOOP, MARGIN, Output, Rect, Route, STUB,
};
use super::{
    Interval,
    path::{self, Point, enters},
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

    pub(super) fn rect(self, of: Bounds) -> Rect {
        let (ax, ay) = self.point(of.left, of.top);
        let (bx, by) = self.point(of.right, of.bottom);
        Rect { x: ax.min(bx), y: ay.min(by), w: (ax - bx).abs(), h: (ay - by).abs() }
    }
    /// Bring an upright rectangle of text back into graph coordinates.
    fn unturn(self, rect: Rect) -> Bounds {
        let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
        let (left, top, width, height) = match self.0 {
            Direction::TopBottom => (x, y, w, h),
            Direction::BottomTop => (x, -y - h, w, h),
            Direction::LeftRight => (y, x, h, w),
            Direction::RightLeft => (y, -x - w, h, w),
        };
        Bounds { left, top, right: left + width, bottom: top + height }
    }
}

/// The side of a box a line leaves or enters by, before turning.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Top,
    Bottom,
}

/// Where each line is among others it shares something with, and how
/// many there are: worked out once, for every line.
struct LineOrder {
    /// For each edge, its start and its end among the lines on that side
    /// of that box, by where each goes next.
    ends: Vec<[(usize, usize); 2]>,
    /// For each input edge along a row, among those between the same two
    /// boxes, either way.
    along: Vec<(usize, usize)>,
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
    words: Option<(usize, Range<usize>)>,
}

/// A shortcut and the label it would move. Only the winner changes
/// the obstacles for subsequent lines.
struct Candidate {
    pts: Vec<Point>,
    label: Option<Placement>,
}

/// The words as drawn and the space kept clear for them.
struct Placement {
    text: Bounds,
    reserved: Bounds,
}

impl Placement {
    /// Leave two pixels on the side where the line runs.
    fn right(node: &super::Node, x: f64) -> Self {
        let right = x + node.wr;
        Self {
            text: Bounds { left: x + LABEL_GAP, right: right - LABEL_GAP, ..node.bounds() },
            reserved: Bounds { left: x + 2.0, right, ..node.bounds() },
        }
    }

    fn left(node: &super::Node, x: f64) -> Self {
        let left = x - node.wr;
        Self {
            text: Bounds { left: left + LABEL_GAP, right: x - LABEL_GAP, ..node.bounds() },
            reserved: Bounds { left, right: x - 2.0, ..node.bounds() },
        }
    }
}

/// A group owns its border and header separately. A line to a member
/// can cross the border, but the text in the header is still solid.
struct Group {
    border: Bounds,
    header: Bounds,
    text: Bounds,
    navigation: Option<Bounds>,
}

impl Group {
    fn new(g: &Graph, c: usize, turn: Turn) -> Self {
        let border = g.clusters[c].bounds();
        let header = g.clusters[c].header.place(turn.rect(border));
        Self {
            border,
            header: turn.unturn(header.band),
            text: turn.unturn(header.text),
            navigation: header.navigation.map(|r| turn.unturn(r)),
        }
    }
}

/// The lines as they are straightened, one after another: each as straight
/// as the boxes, the groups and the lines before it leave room for.
struct Router<'a> {
    g: &'a Graph,
    turn: Turn,
    /// What a line must stay clear of, and the box, or the placeholder
    /// with a line's words, it is.
    boxes: Vec<(Bounds, usize)>,
    /// In cluster order, excluding the root.
    groups: Vec<Group>,
    /// A label switching sides must stay inside the drawing.
    span: Interval,
    /// Every line as it now stands.
    lines: Vec<Vec<(f64, f64)>>,
    /// How much further each node reaches to the side for its loops.
    room: Vec<f64>,
    /// For each input edge along a row, where it is among those between
    /// the same two boxes, and how many there are.
    along: Vec<(usize, usize)>,
}

impl<'a> Router<'a> {
    fn new(
        g: &'a Graph,
        turn: Turn,
        lines: Vec<Vec<(f64, f64)>>,
        room: Vec<f64>,
        along: Vec<(usize, usize)>,
    ) -> Router<'a> {
        let mut boxes: Vec<(Bounds, usize)> = Vec::new();
        for (i, n) in g.nodes.iter().enumerate() {
            match n.kind {
                Kind::Real => boxes.push((n.bounds().grown(CLEAR_BOX), i)),
                // The words of a line, beside it.
                Kind::Label => boxes.push((Placement::right(n, n.x).reserved, i)),
                _ => {}
            }
        }
        let mut span = Interval { lo: f64::INFINITY, hi: f64::NEG_INFINITY };
        let nodes = g.nodes.iter().filter(|n| n.kind == Kind::Real).map(|n| n.bounds());
        for r in nodes.chain(g.clusters.iter().skip(1).map(|c| c.bounds())) {
            span.lo = span.lo.min(r.left);
            span.hi = span.hi.max(r.right);
        }
        let groups = (1..g.clusters.len()).map(|c| Group::new(g, c, turn)).collect();
        Router { g, turn, boxes, groups, span, lines, room, along }
    }

    /// All solid regions for this line, in the same coordinates as its
    /// placeholders. Only its own label can move with it. An endpoint
    /// permits contact with its boundary, never passage through its interior.
    fn obstacles(&self, a: usize, b: usize, moving: Option<usize>) -> impl Iterator<Item = Bounds> + '_ {
        let g = self.g;
        let boxes = self.boxes.iter().filter_map(move |&(r, n)| {
            if Some(n) == moving {
                None
            } else if n == a || n == b {
                Some(g.nodes[n].bounds())
            } else {
                Some(r)
            }
        });
        boxes.chain(
            self.groups
                .iter()
                .enumerate()
                .flat_map(move |(i, group)| {
                    let c = i + 1;
                    let ends = [&g.nodes[a], &g.nodes[b]];
                    if ends.iter().any(|n| n.cluster == c && matches!(n.kind, Kind::Anchor { .. })) {
                        // Clipped to the border before drawing.
                        [None, None]
                    } else if ends.iter().any(|n| g.around(c, n.cluster)) {
                        [Some(group.text), group.navigation]
                    } else {
                        [Some(group.border.grown(CLEAR_GROUP)), None]
                    }
                })
                .flatten(),
        )
    }

    fn crossings(&self, at: usize, p: Point, q: Point) -> usize {
        self.lines
            .iter()
            .enumerate()
            .filter(|(i, line)| {
                *i != at && line.windows(2).any(|pair| path::intersect(p, q, pair[0], pair[1]))
            })
            .count()
    }

    /// Find a clear alternative only for obstructed spans, after the
    /// label is fixed. Keep the ports and the original draft if there is
    /// no safe alternative. A detour may double back, so label placement
    /// (which expects a monotone path) must already be complete.
    fn avoid(&self, pts: &[Point], a: usize, b: usize, at: usize) -> Option<Vec<Point>> {
        let first = pts.windows(2).position(|w| self.obstacles(a, b, None).any(|r| enters(w[0], w[1], r)))?;
        let obstacles: Vec<_> = self.obstacles(a, b, None).collect();
        let blocked = |p, q| obstacles.iter().any(|&r| enters(p, q, r));
        let mut result = pts[..=first].to_vec();
        let mut i = first;
        while i + 1 < pts.len() {
            let mut j = i + 1;
            if blocked(pts[i], pts[j]) {
                while j + 1 < pts.len() && blocked(pts[j], pts[j]) {
                    j += 1;
                }
                result.extend(path::detour(pts[i], pts[j], &obstacles, |p, q| self.crossings(at, p, q))?);
            }
            result.push(pts[j]);
            i = j;
        }
        Some(result)
    }

    /// Whether words put at `place` keep clear of every box but those in
    /// `but`, of every group's border (or well inside it) and title, and
    /// of every line but `at`.
    fn fits(&self, at: usize, but: &[usize], place: Bounds) -> bool {
        let pad = place.grown(3.0);
        self.boxes.iter().all(|&(r, n)| but.contains(&n) || !place.overlaps(r))
            && self.groups.iter().all(|group| {
                let border = group.border;
                (!place.overlaps(border.grown(4.0)) || place.within(border.grown(-4.0)))
                    && !place.overlaps(group.header)
                    && group.navigation.is_none_or(|target| !place.overlaps(target))
            })
            && self
                .lines
                .iter()
                .enumerate()
                .all(|(other, line)| other == at || line.windows(2).all(|w| !crosses(w[0], w[1], pad)))
    }

    /// All straight routes have the same length and no bends. Prefer
    /// fewer crossings, then the middle. Parallel edges keep their lanes.
    fn across(&self, at: usize, d: &Draft, words: Option<usize>) -> Option<Candidate> {
        let (a, b) = (d.a, d.b);
        let (l, r) = (&self.g.nodes[a], &self.g.nodes[b]);
        let (ba, bb) = (l.bounds(), r.bounds());
        let shared = Interval::new(ba.top.max(bb.top), ba.bottom.min(bb.bottom))?;
        let (from, to, left) =
            if ba.left < bb.left { (ba.right, bb.left, a) } else { (ba.left, bb.right, b) };
        // Loops use the right side of the box on the left.
        if shared.width() < 2.0 * STUB || self.room[left] > 0.0 || (from - to).abs() < STUB {
            return None;
        }
        let (k, count) = self.along[d.input];
        let lane = (k as f64 - (count - 1) as f64 / 2.0) * APART;
        let flipped = matches!(self.turn.0, Direction::BottomTop | Direction::RightLeft);
        let side = if lane < 0.0 || (lane == 0.0 && !flipped) { -1.0 } else { 1.0 };
        let cuts = (1..self.g.clusters.len())
            .filter(|&c| self.g.around(c, l.cluster) != self.g.around(c, r.cluster))
            .flat_map(|c| [self.groups[c - 1].border.left, self.groups[c - 1].border.right]);
        let span = Interval { lo: from.min(to), hi: from.max(to) };
        let gaps = words.map(|_| span.gaps(cuts)).unwrap_or_default();
        // Try the preferred side of the widest gap first. Only a lone
        // line can switch sides without putting text on its neighbour.
        let place = |m: usize, y: f64| {
            let node = &self.g.nodes[m];
            let half = node.wr / 2.0 - LABEL_GAP;
            for gap in gaps.iter().take_while(|g| g.width() + 0.01 >= node.wr) {
                let x = gap.middle();
                for sign in [side, -side].into_iter().take(if count == 1 { 2 } else { 1 }) {
                    let top = if sign < 0.0 { y - LABEL_GAP - node.h } else { y + LABEL_GAP };
                    let rect = Bounds { left: x - half, right: x + half, top, bottom: top + node.h };
                    if self.fits(at, &[m, a, b], rect) {
                        return Some(Placement { text: rect, reserved: rect });
                    }
                }
            }
            None
        };

        let candidate = |offset: f64| {
            let y = shared.middle() + offset;
            let (p, q) = ((from, y), (to, y));
            if offset.abs() > (shared.width() - STUB) / 2.0
                || self.obstacles(a, b, words).any(|r| enters(p, q, r))
            {
                return None;
            }
            let label = match words {
                Some(m) => Some(place(m, y)?),
                None => None,
            };
            Some(Candidate { pts: vec![p, q], label })
        };
        let offsets = [lane, -APART, APART].into_iter().take(if count == 1 { 3 } else { 1 });
        let mut routes = offsets.filter_map(candidate);
        Some(self.best(at, routes.next()?, routes))
    }

    /// Keep the first route on ties. A crossing-free straight line
    /// cannot be improved by trying other ports on the same faces.
    fn best(&self, at: usize, mut best: Candidate, rest: impl IntoIterator<Item = Candidate>) -> Candidate {
        let score = |route: &Candidate| {
            route
                .pts
                .windows(2)
                .map(|p| path::leg(p[0], p[1]) + path::penalty(self.crossings(at, p[0], p[1])))
                .sum::<f64>()
        };
        let mut cost = score(&best);
        if let [a, b] = best.pts.as_slice()
            && cost == path::leg(*a, *b)
        {
            return best;
        }
        for route in rest {
            let next = score(&route);
            if next < cost {
                best = route;
                cost = next;
            }
        }
        best
    }

    /// Between two corners it keeps a line goes as straight as it can
    /// without crossing a fixed obstacle. Only its own label may move.
    fn straighten(&self, d: &Draft, moving: Option<usize>) -> Vec<Point> {
        let (pts, kept) = (&d.pts, &d.kept);
        let clear = |p, q| !self.obstacles(d.a, d.b, moving).any(|r| enters(p, q, r));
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

    /// Keep the label beside the full stretch of line that passes it.
    /// Try the original side first. Only switch sides inside the drawing.
    fn movable(&self, at: usize, d: &Draft, m: usize) -> Option<Candidate> {
        let node = &self.g.nodes[m];
        let pts = self.straighten(d, Some(m));
        let span = extent(&pts, node.bounds())?;
        let right = Placement::right(node, span.hi);
        let left = Placement::left(node, span.lo);
        let label = if self.fits(at, &[m], right.reserved) {
            right
        } else if left.text.left >= self.span.lo && self.fits(at, &[m], left.reserved) {
            left
        } else {
            return None;
        };
        Some(Candidate { pts, label: Some(label) })
    }

    /// Compare a moving label with the original placeholder. If both
    /// paths need a detour, keep the preferred side for the repair pass.
    fn choose(&self, at: usize, mut d: Draft) -> Candidate {
        let own = d.words.as_ref().map(|w| w.0);
        let label = own.map(|m| Placement::right(&self.g.nodes[m], self.g.nodes[m].x));
        if d.flat {
            return self.across(at, &d, own).unwrap_or(Candidate { pts: d.pts, label });
        }
        let Some((m, corners)) = d.words.take() else {
            return Candidate { pts: self.straighten(&d, None), label };
        };
        let moving = self.movable(at, &d, m);
        d.kept.extend(corners);
        d.kept.sort_unstable();
        let fixed = Candidate { pts: self.straighten(&d, None), label };
        let Some(free) = moving else { return fixed };
        let clear = |route: &Candidate| {
            route.pts.windows(2).all(|w| {
                !self
                    .obstacles(d.a, d.b, own)
                    .chain(route.label.iter().map(|p| p.reserved))
                    .any(|r| enters(w[0], w[1], r))
            })
        };
        let Some(original) = &fixed.label else { return fixed };
        if free.pts == fixed.pts || !self.fits(at, &[m], original.reserved) || !clear(&fixed) {
            return free;
        }
        if !clear(&free) {
            return fixed;
        }
        if original.text.right > self.span.hi {
            return free;
        }
        self.best(at, free, [fixed])
    }

    /// Commit only the winning label before routing the next line.
    fn settle(&mut self, at: usize, draft: Draft) -> (usize, Route) {
        let Draft { input, a, b, flat, reversed, .. } = draft;
        let own = draft.words.as_ref().map(|w| w.0);
        let Candidate { mut pts, label } = self.choose(at, draft);
        let label = label.map(|place| {
            if let Some(entry) = self.boxes.iter_mut().find(|(_, n)| Some(*n) == own) {
                entry.0 = place.reserved;
            }
            self.turn.rect(place.text)
        });
        if let Some(safe) = self.avoid(&pts, a, b, at) {
            pts = rounded(&safe, STUB / 2.0);
        } else if !flat {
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
                    // Without the room kept beside it for its loops.
                    let all = self.nodes[node].bounds();
                    turn.rect(Bounds { right: all.right - room, ..all })
                }
                Placed::Group(cluster) => turn.rect(self.clusters[cluster].bounds()),
            })
            .collect()
    }

    /// The route of each input edge that is not a loop; `bands` are the top
    /// and bottom of each row.
    pub(super) fn routes(
        &self,
        count: usize,
        inputs: &Inputs,
        bands: &[(f64, f64)],
        turn: Turn,
    ) -> Vec<Option<Route>> {
        // The room kept beside each box for its loops.
        let mut room = vec![0.0; self.nodes.len()];
        for (placed, &extra) in inputs.placed.iter().zip(&inputs.room) {
            if let Placed::Box(node) = *placed {
                room[node] = extra;
            }
        }
        // First every line through its placeholders, then each in turn as
        // straight as the others leave room for.
        let order = self.line_order(count);
        let drafts: Vec<Draft> = self
            .edges
            .iter()
            .enumerate()
            .filter_map(|(at, e)| Some(self.draft(at, e.input?, bands, turn, &order)))
            .collect();
        let lines = drafts.iter().map(|d| d.pts.clone()).collect();
        let mut router = Router::new(self, turn, lines, room, order.along);
        let mut routes: Vec<Option<Route>> = (0..count).map(|_| None).collect();
        for (at, draft) in drafts.into_iter().enumerate() {
            let (input, route) = router.settle(at, draft);
            routes[input] = Some(route);
        }
        routes
    }

    /// A line through each of its placeholders.
    fn draft(&self, at: usize, input: usize, bands: &[(f64, f64)], turn: Turn, order: &LineOrder) -> Draft {
        let edge = &self.edges[at];
        let chain = &edge.chain;
        let (a, b) = (chain[0], chain[chain.len() - 1]);
        // Between two boxes of one row: out of the bottom of one, round
        // under, and into the bottom of the other.
        let flat = self.set[a] == self.set[b];
        let port =
            |n: usize, other: usize, side: Side, (k, count): (usize, usize)| -> ((f64, f64), Option<f64>) {
                let node = &self.nodes[n];
                if node.kind != Kind::Real {
                    return ((node.x, node.y), None);
                }
                // Leave from the side facing the other row, shifted toward
                // where the line is going so lines from one box fan out.
                let reach = (node.wl - 18.0).max(0.0);
                let shift = ((self.nodes[other].x - node.x) * 0.35).clamp(-reach, reach);
                let mut x = node.x + shift;
                // Not through the titles just above it (or below): the lines on
                // that side of the box spread out past the last of them, in the
                // order of where they go, and straight on through them to the
                // groups' edge.
                let mut through = None;
                if let Some((end, edge)) = self.under_titles(n, side, turn, bands) {
                    // Only where a title reaches over where the box's lines
                    // may be, and there is room past it for them all, apart.
                    let (lo, hi, past) = (node.x - reach, node.x + reach, end + CLEAR_BOX);
                    if lo < past
                        && let Some(port) =
                            Interval::new(past, hi).and_then(|space| space.port(k, count, FAN_GAP))
                    {
                        x = port;
                        through = Some(edge);
                    }
                }
                let y = match side {
                    Side::Top => node.y - node.h / 2.0,
                    Side::Bottom => node.y + node.h / 2.0,
                };
                ((x, y), through)
            };
        // A line along a row leaves both its boxes by their bottoms.
        let into = if flat { Side::Bottom } else { Side::Top };
        let (start, out_through) = port(a, chain[1], Side::Bottom, order.ends[at][0]);
        let (end, in_through) = port(b, chain[chain.len() - 2], into, order.ends[at][1]);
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
            if let Some(edge) = out_through {
                pts.push((start.0, edge));
                kept.push(pts.len() - 1);
            }
        }
        // The placeholder with the line's words, and its corners.
        let mut words = None;
        for &m in &chain[1..chain.len() - 1] {
            let node = &self.nodes[m];
            let from = pts.len();
            let (top, bottom) = bands[node.rank as usize];
            if bottom - top > 0.5 && !flat {
                // Straight down through a row that has boxes in it.
                pts.push((node.x, top));
                pts.push((node.x, bottom));
            } else {
                pts.push((node.x, node.y));
            }
            if node.kind == Kind::Label {
                words = Some((m, from..pts.len()));
            }
        }
        if flat {
            let bottom = bands[self.nodes[b].rank as usize].1;
            if bottom > end.1 + STUB + 1.0 {
                pts.push((end.0, bottom));
            }
            pts.push((end.0, end.1 + STUB));
        } else if self.nodes[b].kind == Kind::Real {
            if let Some(edge) = in_through {
                pts.push((end.0, edge));
                kept.push(pts.len() - 1);
            }
            let top = bands[self.nodes[b].rank as usize].0;
            if top < end.1 - STUB - 1.0 {
                pts.push((end.0, top));
            }
            pts.push((end.0, end.1 - STUB));
            kept.push(pts.len() - 1);
        }
        pts.push(end);
        kept.push(pts.len() - 1);
        Draft { input, a, b, flat, reversed: edge.reversed, pts, kept, words }
    }

    /// Where each line is among those on the same side of the same box,
    /// and among those along a row between the same two boxes.
    fn line_order(&self, count: usize) -> LineOrder {
        // (box, side, where the line goes next, edge, which end)
        let mut sides: Vec<(usize, Side, f64, usize, usize)> = Vec::new();
        // (one box, the other, input edge)
        let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
        for (i, e) in self.edges.iter().enumerate() {
            let (Some(input), c) = (e.input, &e.chain) else { continue };
            if c.len() < 2 {
                continue;
            }
            let (first, last) = (c[0], c[c.len() - 1]);
            // A line along a row leaves both its boxes by their bottoms.
            let flat = self.set[first] == self.set[last];
            sides.push((first, Side::Bottom, self.nodes[c[1]].x, i, 0));
            let into = if flat { Side::Bottom } else { Side::Top };
            sides.push((last, into, self.nodes[c[c.len() - 2]].x, i, 1));
            if flat {
                pairs.push((first.min(last), first.max(last), input));
            }
        }
        sides.sort_by(|p, q| {
            (p.0, p.1).cmp(&(q.0, q.1)).then(p.2.total_cmp(&q.2)).then((p.3, p.4).cmp(&(q.3, q.4)))
        });
        let mut ends = vec![[(0, 1); 2]; self.edges.len()];
        for same in sides.chunk_by(|p, q| (p.0, p.1) == (q.0, q.1)) {
            for (k, &(_, _, _, edge, end)) in same.iter().enumerate() {
                ends[edge][end] = (k, same.len());
            }
        }
        pairs.sort_unstable();
        let mut along = vec![(0, 1); count];
        for same in pairs.chunk_by(|p, q| (p.0, p.1) == (q.0, q.1)) {
            for (k, &(_, _, input)) in same.iter().enumerate() {
                along[input] = (k, same.len());
            }
        }
        LineOrder { ends, along }
    }

    /// The titles the side of `n` a line leaves or enters by faces with
    /// nothing between: its group's, and each around that one whose title
    /// is just past the last. Where the furthest of them ends, across, and
    /// the outer edge of the outermost. Only where lines run up or down: a
    /// title is along a group's top. A box shorter than its row is under a
    /// title as much as the row is.
    fn under_titles(&self, n: usize, side: Side, turn: Turn, bands: &[(f64, f64)]) -> Option<(f64, f64)> {
        let node = &self.nodes[n];
        let top = match (turn.0, side) {
            (Direction::TopBottom, Side::Top) => true,
            (Direction::BottomTop, Side::Bottom) => false,
            _ => return None,
        };
        let row = bands[node.rank as usize];
        let mut edge = if top { row.0 } else { row.1 };
        let mut found: Option<(f64, f64)> = None;
        for c in self.groups_from(node.cluster) {
            let cluster = &self.clusters[c];
            let outer = if top { cluster.top } else { cluster.bottom };
            if (edge - outer).abs() > GROUP_PAD_TITLE + 1.0 {
                break;
            }
            let end = self.title_band(c, turn).right;
            found = Some((found.map_or(end, |(e, _)| e.max(end)), outer));
            edge = outer;
        }
        found
    }

    /// Where a group's title is, before turning: along its top as drawn,
    /// as far as the whole title, or as the group is wide where that is
    /// less and the title is cut short.
    pub(super) fn title_band(&self, c: usize, turn: Turn) -> Bounds {
        let group = &self.clusters[c];
        turn.unturn(group.header.place(turn.rect(group.bounds())).band)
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
                turn.rect(Bounds {
                    left: x,
                    top: middle - words_h / 2.0,
                    right: x + words_w,
                    bottom: middle + words_h / 2.0,
                })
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
    rounded(pts, CORNER)
}

fn rounded(pts: &[Point], radius: f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(pts.len() * 3);
    for pair in pts.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        out.push(p);
        let length = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
        if length > 2.0 * radius {
            let t = radius / length;
            out.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
            out.push((q.0 - (q.0 - p.0) * t, q.1 - (q.1 - p.1) * t));
        }
    }
    out.extend(pts.last());
    out
}

/// Horizontal extent of a downward path throughout the label's height,
/// including bends between its top and bottom.
fn extent(pts: &[Point], band: Bounds) -> Option<Interval> {
    let mut span = Interval { lo: f64::INFINITY, hi: f64::NEG_INFINITY };
    for p in pts.windows(2) {
        let ((x, y), (u, v)) = (p[0], p[1]);
        if v < band.top || y > band.bottom {
            continue;
        }
        let at = |h: f64| x + (u - x) * ((h - y) / (v - y)).clamp(0.0, 1.0);
        let (a, b) = if v > y { (at(band.top), at(band.bottom)) } else { (x, u) };
        span.lo = span.lo.min(a).min(b);
        span.hi = span.hi.max(a).max(b);
    }
    Interval::new(span.lo, span.hi)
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
