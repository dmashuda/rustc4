//! Routing: each line through its placeholders, then as straight as the
//! others leave room for, turned to the direction asked for; and a box for
//! everything, starting at the margin.

use std::ops::Range;

use super::build::{Inputs, LoopPlan, Placed};
use super::geometry::{Side, Turn, crosses};
use super::stroke;
use super::{
    APART, Bounds, CLEAR_BOX, CLEAR_GROUP, CORNER, Chain, Edge, FAN_GAP, Graph, Kind, LABEL_GAP, LOOP,
    MARGIN, Output, Rect, Route, STUB, TEXT_CLEARANCE,
};
use super::{
    Interval,
    path::{self, Point, enters},
};

impl Interval {
    /// Allocate ports in route order. For a fan on both sides of the
    /// center, balance aiming at the next lane with even spacing.
    /// Reserve room for the remaining ports even when all aim at one corner.
    fn fan(self, count: usize, straddles: bool) -> impl FnMut(usize, f64) -> f64 {
        let last = count - 1;
        let step = self.width() / last.max(1) as f64;
        let gap = APART.min(step);
        let mut left = self.lo;
        move |k, target| {
            let aim = target.clamp(self.lo, self.hi);
            let want = if straddles && count > 2 { (aim + self.lo + k as f64 * step) / 2.0 } else { aim };
            let right = self.hi - (last - k) as f64 * gap;
            let x = want.clamp(left.min(right), right);
            left = x + gap;
            x
        }
    }
}

/// Keep ports away from rounded box corners.
const PORT_INSET: f64 = 18.0;

/// Work along a face as x, with y perpendicular to the box.
/// Swapping coordinates also maps local geometry back to the graph.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    fn point(self, (x, y): Point) -> Point {
        match self {
            Self::Horizontal => (x, y),
            Self::Vertical => (y, x),
        }
    }

    fn orient(self, line: &mut [Point]) {
        if self == Self::Vertical {
            for (x, y) in line {
                std::mem::swap(x, y);
            }
        }
    }

    fn bounds(self, r: Bounds) -> Bounds {
        let (left, top) = self.point((r.left, r.top));
        let (right, bottom) = self.point((r.right, r.bottom));
        Bounds { left, right, top, bottom }
    }

    fn label_size(self, n: &super::Node) -> Point {
        self.point((n.wr - 2.0 * LABEL_GAP, n.h))
    }

    fn span(self, n: &super::Node, inset: f64) -> Interval {
        let (x, _) = self.point((n.x, n.y));
        let (half, _) = self.point((n.wl, n.h / 2.0));
        let reach = (half - inset).max(0.0);
        Interval { lo: x - reach, hi: x + reach }
    }
}

enum Adjustment {
    Slide(usize),
    Separate(Axis, f64),
}

#[derive(Clone, Copy)]
struct End<'a> {
    side: (usize, Axis, bool),
    x: f64,
    angle: f64,
    at: usize,
    back: bool,
    edge: &'a Edge,
    input: usize,
}

impl End<'_> {
    // Switching between graph and port coordinates is its own inverse.
    fn orient(&self, line: &mut [Point]) {
        self.side.1.orient(line);
        if self.back {
            line.reverse();
        }
    }

    // A reversed graph edge arrives at the start of the stored line.
    fn arrives(&self) -> bool {
        self.back != self.edge.reversed
    }
}

fn crowded_arrivals(fan: &[End<'_>]) -> bool {
    let mut last = f64::NEG_INFINITY;
    for end in fan.iter().filter(|e| e.arrives()) {
        if end.x - last < APART {
            return true;
        }
        last = end.x;
    }
    false
}

/// Adjacent ports closer than the minimum spacing form one cluster.
/// Try to make room for the whole cluster, then just the next neighbor.
/// Only accepted moves free space for the following ends.
fn spread(fan: &mut [End<'_>], side: Interval, mut try_move: impl FnMut(End<'_>, f64) -> Option<f64>) {
    let mut groups = fan.chunk_by_mut(|a, b| b.x - a.x < APART).peekable();
    let mut left = side.lo;
    while let Some(group) = groups.next() {
        let right = groups.peek().map_or(side.hi, |next| side.hi.min(next[0].x - APART));
        let last = group.len() - 1;
        // Measure from each corner in turn. The opposite end anchors
        // the evenly spaced slots. Start outside and work inward.
        for (sign, mut limit) in [(1.0, left), (-1.0, -right)] {
            let anchor = sign * group[last].x;
            for j in 0..last {
                let end = group[j];
                let x = sign * end.x;
                let slot = anchor - (last - j) as f64 * APART;
                let neighbor = sign * group[j + 1].x - APART;
                let shift = slot.max(limit) - x;
                let local = neighbor.max(limit) - x;
                limit = x + APART;
                if end.x < side.lo - 0.01 || end.x > side.hi + 0.01 || shift > -APART / 4.0 {
                    continue;
                }
                let fallback = (shift < local && local < 0.0).then_some(local);
                let dx = std::iter::once(shift)
                    .chain(fallback)
                    .find_map(|dx| try_move(end, sign * dx))
                    .unwrap_or_default();
                group[j].x += dx;
                limit += sign * dx;
            }
            group.reverse();
        }
        left = left.max(group[last].x + APART);
    }
}

/// A line leaves the box at `point`, straight through its stub, the edge
/// of a taller row and any intervening titles. It arrives in reverse order.
#[derive(Clone, Copy, Default)]
struct Port {
    point: Point,
    stub: Option<f64>,
    row: Option<f64>,
    through: Option<f64>,
}

/// A straight stub followed by a diagonal up to the first bend. Both
/// stretches may contain additional controls for rounding.
#[derive(Clone, Copy)]
struct Approach {
    start: Point,
    p: Point,
    b: Point,
    stub: usize,
    end: usize,
}

impl Approach {
    fn new(line: &[Point]) -> Option<Self> {
        let start = *line.first()?;
        let stub = line.iter().position(|pt| pt.0 != start.0)?.checked_sub(1)?;
        let p = line[stub];
        let q = line[stub + 1];
        if (p.1 - start.1) * (q.1 - p.1) <= 0.0 {
            return None;
        }
        let slope = (q.0 - p.0) / (q.1 - p.1);
        let end = stub
            + line[stub + 1..]
                .iter()
                .take_while(|&&(x, y)| (p.0 + slope * (y - p.1) - x).abs() < 0.01)
                .count();
        let b = line[end];
        (end < line.len() - 1 && (b.1 - p.1).abs() > STUB).then_some(Self { start, p, b, stub, end })
    }

    fn move_by(self, line: &mut [Point], shift: f64) {
        for pt in &mut line[..=self.stub] {
            pt.0 += shift;
        }
        for pt in &mut line[self.stub + 1..self.end] {
            pt.0 += shift * (self.b.1 - pt.1) / (self.b.1 - self.p.1);
        }
    }

    /// The old and new diagonals bound a triangle. Compare its two
    /// sides at the point's height, including for upward routes.
    fn swept(self, x: f64, (u, v): Point) -> bool {
        let Self { p, b, .. } = self;
        let t = (v - p.1) / (b.1 - p.1);
        if !(0.0..1.0).contains(&t) {
            return false;
        }
        let left = (1.0 - t) * p.0.min(x) + t * b.0;
        let right = (1.0 - t) * p.0.max(x) + t * b.0;
        left < u && u < right
    }

    /// When splitting a shared stub leave its original side open.
    /// A slide keeps a margin on both sides of the swept strip.
    fn lane(self, dx: f64, spacing: bool) -> Bounds {
        let (x, y) = self.start;
        let limit = x + dx + if spacing { dx.signum() * CLEAR_BOX } else { 0.0 };
        let lane =
            Bounds { left: x.min(limit), right: x.max(limit), top: y.min(self.p.1), bottom: y.max(self.p.1) };
        if spacing { lane } else { lane.grown(CLEAR_BOX) }
    }

    fn blocked(self, x: f64, r: Bounds) -> bool {
        let Self { p, b, start, .. } = self;
        let a = (x, p.1);
        enters((x, start.1), a, r)
            || enters(a, b, r)
            || enters(p, b, r)
            || enters(p, a, r)
            || self.swept(x, ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0))
    }
}

struct Ports {
    /// The two ends of each graph edge.
    ends: Vec<[Port; 2]>,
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

impl Draft {
    fn label_node(&self) -> Option<usize> {
        self.words.as_ref().map(|w| w.0)
    }
}

/// A shortcut and the label it would move. Only the winner changes
/// the obstacles for subsequent lines.
struct Candidate {
    pts: Vec<Point>,
    label: Option<Placement>,
}

/// The words as drawn and the space kept clear for them.
#[derive(Clone, Copy)]
struct Placement {
    text: Bounds,
    reserved: Bounds,
}

impl Placement {
    /// Center the words beside a leg in its local coordinates.
    fn beside(node: &super::Node, axis: Axis, x: f64, y: f64, side: f64) -> Self {
        let (width, height) = axis.label_size(node);
        let half = width / 2.0;
        let top = if side < 0.0 { y - LABEL_GAP - height } else { y + LABEL_GAP };
        let text = axis.bounds(Bounds { left: x - half, right: x + half, top, bottom: top + height });
        Self { text, reserved: text }
    }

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
    fn new(g: &Graph, c: usize) -> Self {
        let turn = g.turn;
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
    /// What a line must stay clear of, and the box, or the placeholder
    /// with a line's words, it is.
    boxes: Vec<(Bounds, usize)>,
    /// In cluster order, excluding the root.
    groups: Vec<Group>,
    /// A label switching sides must stay inside the drawing.
    frame: Bounds,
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
        groups: Vec<Group>,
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
        let frame = g.frame();
        Router { g, boxes, groups, frame, lines, room, along }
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

    fn penalty(&self, at: usize, p: Point, q: Point) -> f64 {
        self.lines
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, line)| path::penalty(p, q, line))
            .sum()
    }

    /// Smoothing a turn can cut inside a navigation icon even when the
    /// straight legs just clear it. Charge a near miss like a crossing.
    fn detour_cost(&self, at: usize, p: Point, q: Point) -> f64 {
        let near =
            self.groups.iter().filter_map(|g| g.navigation).any(|r| enters(p, q, r.grown(TEXT_CLEARANCE)));
        self.penalty(at, p, q) + if near { super::RANK_SEP } else { 0.0 }
    }

    /// Check each candidate against its own caption in place of the draft's.
    fn obstacles_for(&self, d: &Draft, route: &Candidate) -> impl Iterator<Item = Bounds> + '_ {
        self.obstacles(d.a, d.b, d.label_node()).chain(route.label.map(|p| p.reserved))
    }

    fn first_blocked(&self, d: &Draft, route: &Candidate) -> Option<usize> {
        route.pts.windows(2).position(|w| self.obstacles_for(d, route).any(|r| enters(w[0], w[1], r)))
    }

    /// Repair obstructed spans without committing a provisional caption.
    fn avoid(&self, at: usize, d: &Draft, route: &Candidate) -> Option<Vec<Point>> {
        let pts = &route.pts;
        let first = self.first_blocked(d, route)?;
        let obstacles: Vec<_> = self.obstacles_for(d, route).collect();
        let blocked = |p, q| obstacles.iter().any(|&r| enters(p, q, r));
        let mut result = pts[..=first].to_vec();
        let mut i = first;
        while i + 1 < pts.len() {
            let mut j = i + 1;
            if blocked(pts[i], pts[j]) {
                while j + 1 < pts.len() && blocked(pts[j], pts[j]) {
                    j += 1;
                }
                result.extend(path::detour(pts[i], pts[j], &obstacles, |p, q| self.detour_cost(at, p, q))?);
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
        let pad = place.grown(TEXT_CLEARANCE);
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

    fn border(&self, i: usize) -> Option<Bounds> {
        let node = &self.g.nodes[i];
        matches!(node.kind, Kind::Anchor { .. }).then(|| self.g.clusters[node.cluster].bounds())
    }

    /// Extra room for a late change: keep the new line apart from
    /// settled lines and its caption clearly closer to its own line.
    fn free_leg(&self, at: usize, p: Point, q: Point) -> bool {
        self.empty_lane(
            at,
            Bounds { left: p.0.min(q.0), right: p.0.max(q.0), top: p.1.min(q.1), bottom: p.1.max(q.1) }
                .grown(APART),
        )
    }

    fn free_caption(&self, at: usize, r: Bounds) -> bool {
        r.within(self.frame) && self.empty_lane(at, r.grown(2.0 * LABEL_GAP))
    }

    /// All straight routes have the same length and no bends. Prefer
    /// fewer crossings, then the middle. Parallel edges keep their lanes.
    fn across(&self, at: usize, d: &Draft, axis: Axis) -> Option<Candidate> {
        let (a, b) = (d.a, d.b);
        let (l, r) = (&self.g.nodes[a], &self.g.nodes[b]);
        let words = d.label_node();
        let group = l.kind != Kind::Real || r.kind != Kind::Real;
        let bounds = |i| axis.bounds(self.border(i).unwrap_or_else(|| self.g.nodes[i].bounds()));
        let (ba, bb) = (bounds(a), bounds(b));
        let shared = Interval::new(ba.top.max(bb.top), ba.bottom.min(bb.bottom))?;
        let (from, to, left) =
            if ba.left < bb.left { (ba.right, bb.left, a) } else { (ba.left, bb.right, b) };
        // Loops use the right side of the box on the left.
        if shared.width() < 2.0 * STUB
            || self.room[left] > 0.0
            || ba.left.max(bb.left) - ba.right.min(bb.right) < STUB
        {
            return None;
        }
        let (k, count) = self.along[d.input];
        let lane = (k as f64 - (count - 1) as f64 / 2.0) * APART;
        let flipped = self.g.turn.reversed();
        let side = if lane < 0.0 || (lane == 0.0 && !flipped) { -1.0 } else { 1.0 };
        let cuts = (1..self.g.clusters.len())
            .filter(|&c| self.g.around(c, l.cluster) != self.g.around(c, r.cluster))
            .flat_map(|c| {
                let r = axis.bounds(self.groups[c - 1].border);
                [r.left, r.right]
            });
        let span = Interval { lo: from.min(to), hi: from.max(to) };
        let gaps = words.map(|_| span.gaps(cuts)).unwrap_or_default();
        // Try the preferred side of the widest gap first. Only a lone
        // line can switch sides without putting text on its neighbour.
        let place = |m: usize, y: f64| {
            let node = &self.g.nodes[m];
            let width = axis.label_size(node).0;
            for gap in gaps.iter().take_while(|g| g.width() + 0.01 >= width + 2.0 * LABEL_GAP) {
                let x = gap.middle();
                for sign in [side, -side].into_iter().take(if count == 1 { 2 } else { 1 }) {
                    let label = Placement::beside(node, axis, x, y, sign);
                    if self.fits(at, &[m, a, b], label.text) && (!group || self.free_caption(at, label.text))
                    {
                        return Some(label);
                    }
                }
            }
            None
        };

        let candidate = |offset: f64| {
            let y = shared.middle() + offset;
            let inset = if group { PORT_INSET } else { STUB / 2.0 };
            if offset.abs() > shared.width() / 2.0 - inset {
                return None;
            }
            let (p, q) = (axis.point((from, y)), axis.point((to, y)));
            if group && !self.free_leg(at, p, q) {
                return None;
            }
            let label = match words {
                Some(m) => Some(place(m, y)?),
                None => None,
            };
            Some(Candidate { pts: vec![p, q], label })
        };
        let offsets = [lane, -APART, APART].into_iter().take(if count == 1 { 3 } else { 1 });
        self.best_clear(at, d, offsets.filter_map(candidate))
    }

    /// A label outside both ports forces a return along the row to
    /// double back. Join the stubs instead, keeping parallel lanes intact.
    fn return_path(&self, at: usize, d: &Draft, m: usize) -> Option<Candidate> {
        let [start, p, .., q, end] = d.pts.as_slice() else { return None };
        let node = &self.g.nodes[m];
        let span = Interval { lo: start.0.min(end.0), hi: start.0.max(end.0) };
        if self.along[d.input].1 != 1
            || (span.lo..=span.hi).contains(&node.x)
            || self.g.nodes[d.a].kind != Kind::Real
            || self.g.nodes[d.b].kind != Kind::Real
        {
            return None;
        }
        let cuts = self.groups.iter().flat_map(|g| [g.border.left, g.border.right]);
        let gaps = span.gaps(cuts);
        let below = |y| ((start.0, y), (end.0, y));
        // Try the stubs, one lane farther out, then the label's own row.
        let options = [(*p, *q), below(p.1.max(q.1) + STUB), below(node.y)];
        let routes = options.into_iter().filter_map(|(u, v)| {
            let pts = vec![*start, u, v, *end];
            if !self.shorter(at, &pts, &d.pts, 0.0) {
                return None;
            }
            let label = gaps.iter().find_map(|gap| self.beside(at, m, &pts, *gap, u.1, v.1))?;
            Some(Candidate { pts, label: Some(label) })
        });
        self.best(at, d, routes).map(|mut route| {
            route.pts = stroke::rounded(&route.pts, STUB / 2.0);
            route
        })
    }

    /// Keep a caption clear of the whole path, including the turns on
    /// either side of the leg that carries it.
    fn beside(&self, at: usize, m: usize, pts: &[Point], gap: Interval, y: f64, v: f64) -> Option<Placement> {
        let node = &self.g.nodes[m];
        if gap.width() < node.wr {
            return None;
        }
        [(-1.0, y.min(v)), (1.0, y.max(v))].into_iter().find_map(|(side, height)| {
            let label = Placement::beside(node, Axis::Horizontal, gap.middle(), height, side);
            (self.fits(at, &[m], label.text)
                && pts.windows(2).all(|w| !crosses(w[0], w[1], label.text.grown(TEXT_CLEARANCE))))
            .then_some(label)
        })
    }

    /// Price each extra leg like the detour search. Keep the shortcut
    /// clear of other lines and the bends of outstanding drafts.
    fn shorter(&self, at: usize, pts: &[Point], old: &[Point], margin: f64) -> bool {
        let cost = |line: &[Point]| path::cost(line, |_, _| 0.0);
        cost(pts) + margin < cost(old)
            && pts.windows(2).all(|w| self.detour_cost(at, w[0], w[1]) == 0.0)
            && self.clear_turns(at, pts)
    }

    fn clear_turns(&self, at: usize, pts: &[Point]) -> bool {
        self.lines.iter().skip(at + 1).all(|line| {
            // Two lines can share a port and its stub. All other
            // corners count, even if a segment just touches one.
            line.iter().enumerate().all(|(i, &(x, y))| {
                if (i <= 1 && line.first() == pts.first())
                    || (i + 2 >= line.len() && line.last() == pts.last())
                {
                    return true;
                }
                let turn = Bounds { left: x, right: x, top: y, bottom: y }.grown(CLEAR_BOX);
                !pts.windows(2).any(|w| crosses(w[0], w[1], turn))
            })
        })
    }

    /// Test each path against its proposed label in place of the placeholder.
    /// Keep the first clear route on ties. If none is clear, repair the draft
    /// along a row, or the preferred shortcut between rows.
    fn best(&self, at: usize, d: &Draft, routes: impl IntoIterator<Item = Candidate>) -> Option<Candidate> {
        let mut best = None;
        let mut cost = f64::INFINITY;
        for route in routes {
            if self.first_blocked(d, &route).is_some() {
                if !d.flat {
                    best.get_or_insert(route);
                }
                continue;
            }
            // A clear shortcut takes priority over widening the drawing.
            if !d.flat && cost.is_finite() && route.label.is_some_and(|p| p.text.right > self.frame.right) {
                continue;
            }
            let score = path::cost(&route.pts, |p, q| self.penalty(at, p, q));
            // All lanes along a row have the same length.
            if d.flat
                && let [a, b] = route.pts.as_slice()
                && score == path::leg(*a, *b)
            {
                return Some(route);
            }
            if score < cost {
                best = Some(route);
                cost = score;
            }
        }
        best
    }

    /// After obstacle repair, never accept a blocked fallback.
    fn best_clear(
        &self,
        at: usize,
        d: &Draft,
        routes: impl IntoIterator<Item = Candidate>,
    ) -> Option<Candidate> {
        self.best(at, d, routes).filter(|c| self.first_blocked(d, c).is_none())
    }

    /// Keep mandatory corners and skip as many intervening points as possible.
    fn straighten(&self, at: usize, d: &Draft, moving: Option<usize>) -> Vec<Point> {
        let pts = &d.pts;
        let blocked = |p, q, gap| self.obstacles(d.a, d.b, moving).any(|r| enters(p, q, r.grown(gap)));
        let mut straight = vec![pts[0]];
        for (&first, &end) in d.kept.iter().zip(d.kept.iter().skip(1)) {
            let mut i = first;
            while i < end {
                let mut next = (i + 2..=end).rev().find(|&j| !blocked(pts[i], pts[j], 0.)).unwrap_or(i + 1);
                // A long approach can overshoot the best bend. Try a shorter
                // two-leg path without doubling back or crowding captions.
                if i == first && next < end {
                    let bend = |j: usize| [pts[i], pts[j], pts[end]];
                    let alternatives = i + 1..next;
                    for j in alternatives {
                        if (pts[j].0 - pts[i].0) * (pts[end].0 - pts[j].0) >= 0.0
                            && self.shorter(at, &bend(j), &bend(next), 0.)
                            && !blocked(pts[i], pts[j], LABEL_GAP)
                            && !blocked(pts[j], pts[end], LABEL_GAP)
                        {
                            next = j;
                        }
                    }
                }
                straight.push(pts[next]);
                i = next;
            }
        }
        straight
    }

    /// Keep the label beside the full stretch of line that passes it.
    /// Try the original side first. Only switch sides inside the drawing.
    fn alongside(&self, at: usize, m: usize, pts: Vec<Point>) -> Option<Candidate> {
        let node = &self.g.nodes[m];
        let span = extent(&pts, node.bounds())?;
        let right = Placement::right(node, span.hi);
        let left = Placement::left(node, span.lo);
        let label = if self.fits(at, &[m], right.reserved) {
            right
        } else if left.text.left >= self.frame.left && self.fits(at, &[m], left.reserved) {
            left
        } else {
            return None;
        };
        Some(Candidate { pts, label: Some(label) })
    }

    fn choose(&self, at: usize, d: &mut Draft) -> Candidate {
        let own = d.label_node();
        let label = own.map(|m| Placement::right(&self.g.nodes[m], self.g.nodes[m].x));
        if d.flat {
            if self.border(d.a).is_some() || self.border(d.b).is_some() {
                return Candidate { pts: std::mem::take(&mut d.pts), label };
            }
            return self
                .across(at, d, Axis::Horizontal)
                .or_else(|| self.return_path(at, d, own?))
                .unwrap_or_else(|| Candidate { pts: std::mem::take(&mut d.pts), label });
        }
        let moving = own.and_then(|m| self.alongside(at, m, self.straighten(at, d, Some(m))));
        if let Some((_, corners)) = &d.words {
            d.kept.extend(corners.clone());
            d.kept.sort_unstable();
        }
        let fixed = Candidate { pts: self.straighten(at, d, None), label };
        let (Some(free), Some(m), Some(original)) = (moving, own, label) else { return fixed };
        if free.pts == fixed.pts || !self.fits(at, &[m], original.reserved) {
            return free;
        }
        self.best(at, d, [free, fixed])
            .unwrap_or_else(|| Candidate { pts: std::mem::take(&mut d.pts), label })
    }

    fn clear_obstacles(&self, edge: &Edge, labels: &[Bounds], blocked: impl Fn(Bounds) -> bool) -> bool {
        // Some labels reserve only their text, others already include
        // padding. Measure clearance from the actual text in both cases.
        let mut words = labels.iter().copied().chain(self.groups.iter().map(|group| group.text));
        !self.obstacles(edge.from, edge.to, None).any(&blocked)
            && !words.any(|r| blocked(r.grown(TEXT_CLEARANCE)))
    }

    fn empty_lane(&self, at: usize, lane: Bounds) -> bool {
        !self
            .lines
            .iter()
            .enumerate()
            .any(|(i, line)| i != at && line.windows(2).any(|w| crosses(w[0], w[1], lane)))
    }

    /// Slide toward the bend for a clearer diagonal, or take the first
    /// safe step toward a free slot. Both moves keep the next bend fixed.
    fn adjust(
        &self,
        at: usize,
        edge: &Edge,
        labels: &[Bounds],
        line: &mut [Point],
        goal: Adjustment,
    ) -> Option<f64> {
        let approach = Approach::new(line)?;
        let Approach { start, p, b, stub, .. } = approach;
        let (axis, dx, steps) = match goal {
            Adjustment::Separate(axis, shift) => (axis, shift, [1.0, 0.75, 0.5]),
            Adjustment::Slide(node) => {
                let span = Axis::Horizontal.span(&self.g.nodes[node], PORT_INSET);
                if stub != 1 || (b.0 - p.0).abs() < STUB || p.0 < span.lo || p.0 > span.hi {
                    return None;
                }
                let dx = (b.0.clamp(span.lo, span.hi) - p.0).clamp(-2.0 * STUB, 2.0 * STUB);
                (Axis::Horizontal, dx, [1.0, 0.5, 0.25])
            }
        };
        let spacing = matches!(goal, Adjustment::Separate(..));
        let others = || self.lines.iter().enumerate().filter_map(|(i, l)| (i != at).then_some(l));
        let proximity =
            |x, other: &[Point]| path::proximity(axis.point((x, p.1)), axis.point(b), other, true);
        let original: Vec<_> = others().map(|l| proximity(p.0, l)).collect();
        if !spacing && !original.iter().any(path::Proximity::crowded) {
            return None;
        }
        let mut best = 0.0;
        let mut shift = None;
        for step in steps {
            let delta = dx * step;
            if !spacing && delta.abs() < STUB / 2.0 {
                break;
            }
            let x = p.0 + delta;
            let lane = axis.bounds(approach.lane(delta, spacing));
            let blocked = if spacing { enters } else { crosses };
            let port = axis.point(start);
            let gain = others().zip(&original).try_fold(0.0, |sum, (other, old)| {
                let new = proximity(x, other);
                // A contact at a shared port must not turn into a
                // crossing. Elsewhere gain checks the existing crossing.
                let shared = other.first() == Some(&port) || other.last() == Some(&port);
                if (spacing && shared && new.crossings != 0)
                    || other.windows(2).any(|w| blocked(w[0], w[1], lane))
                    || other.iter().any(|&q| approach.swept(x, axis.point(q)))
                {
                    return None;
                }
                Some(sum + old.gain(new)?)
            });
            let Some(gain) = gain else { continue };
            if (!spacing && gain <= best)
                || !self.clear_obstacles(edge, labels, |r| approach.blocked(x, axis.bounds(r)))
            {
                continue;
            }
            best = gain;
            shift = Some(delta);
            if spacing {
                break;
            }
        }
        let shift = shift?;
        approach.move_by(line, shift);
        Some(shift)
    }

    /// The actual approaches can differ from the original placeholders.
    /// Keep each side in port order, breaking ties by the outgoing angle.
    fn distribute(&mut self, routes: &mut [Option<Route>], labels: &[Bounds]) {
        let mut fans = Vec::new();
        let visible = self.g.edges.iter().filter_map(|e| Some((e, e.input?)));
        for (i, (edge, input)) in visible.enumerate() {
            let line = &self.lines[i];
            if line.len() < 2 {
                continue;
            }
            for (node, back) in [(edge.from, false), (edge.to, true)] {
                let n = &self.g.nodes[node];
                if n.kind != Kind::Real {
                    continue;
                }
                let end = if back { line.len() - 1 } else { 0 };
                let (u, v) = line[end];
                let axis = if (v - n.y).abs() >= n.h / 2.0 - 0.01 {
                    Axis::Horizontal
                } else if (u - n.x).abs() >= n.wl - 0.01 {
                    Axis::Vertical
                } else {
                    continue;
                };
                let at = |k| axis.point(line[end.abs_diff(k)]);
                let (x, y) = at(0);
                let side = (node, axis, y > axis.point((n.x, n.y)).1);
                let angle = (1..line.len()).find(|&k| at(k).0 != x).map_or(0.0, |k| {
                    let q = at(k);
                    (q.0 - x).atan2((q.1 - at(k - 1).1).abs())
                });
                fans.push(End { side, x, angle, at: i, back, edge, input });
            }
        }
        fans.sort_by(|a, b| a.side.cmp(&b.side).then(a.x.total_cmp(&b.x)).then(a.angle.total_cmp(&b.angle)));
        // Give every face the usual corner inset first. Only spend
        // the extra space near corners for still crowded incoming tips.
        for inset in [PORT_INSET, APART] {
            for fan in fans.chunk_by_mut(|a, b| a.side == b.side) {
                let (node, axis, _) = fan[0].side;
                if inset == APART && !crowded_arrivals(fan) {
                    continue;
                }
                spread(fan, axis.span(&self.g.nodes[node], inset), |end, shift| {
                    // Keep departures in the fan as fixed neighbors.
                    if inset == APART && !end.arrives() {
                        return None;
                    }
                    let End { at, edge, input, .. } = end;
                    let route = routes[input].as_mut()?;
                    let mut pts = self.lines[at].clone();
                    end.orient(&mut pts);
                    let dx = self.adjust(at, edge, labels, &mut pts, Adjustment::Separate(axis, shift))?;
                    end.orient(&mut pts);
                    route.points = self.drawing_points(&pts, edge.reversed);
                    self.lines[at] = pts;
                    Some(dx)
                });
            }
        }
    }

    /// Once every line has settled, adjust its ports without moving
    /// labels or changing the choices made for later lines. Work in graph
    /// coordinates so the same test covers all four drawing directions.
    fn align(&mut self, at: usize, edge: &Edge, route: &mut Route, labels: &[Bounds]) {
        if !matches!(edge.chain, Chain::Between(_))
            || self.g.nodes[edge.from].kind != Kind::Real
            || self.g.nodes[edge.to].kind != Kind::Real
        {
            return;
        }
        let line = &self.lines[at];
        let (start, end) = (line[0], line[line.len() - 1]);
        let span = Interval { lo: start.0.min(end.0), hi: start.0.max(end.0) };
        if span.width() < 1.0 {
            return;
        }
        // Keep the line beside its words, or split the adjustment evenly.
        let x = match route.label {
            Some(rect) => {
                let label = self.g.turn.unturn(rect);
                if label.left >= span.middle() { label.left - LABEL_GAP } else { label.right + LABEL_GAP }
            }
            None => span.middle(),
        };
        let fits = [edge.from, edge.to].into_iter().all(|n| {
            let face = Axis::Horizontal.span(&self.g.nodes[n], PORT_INSET);
            face.lo <= x && x <= face.hi
        });
        let (p, q) = ((x, start.1), (x, end.1));
        // Keep the whole swept strip clear so ports cannot trade places.
        let lane = Bounds { left: span.lo, right: span.hi, top: p.1, bottom: q.1 }.grown(CLEAR_BOX);
        let pts = if fits
            && x >= span.lo - 0.01
            && x <= span.hi + 0.01
            && self.empty_lane(at, lane)
            && self.clear_obstacles(edge, labels, |r| enters(p, q, r))
        {
            vec![p, q]
        } else if span.width() > 2.0 * STUB {
            let mut pts = line.clone();
            self.adjust(at, edge, labels, &mut pts, Adjustment::Slide(edge.from));
            pts.reverse();
            self.adjust(at, edge, labels, &mut pts, Adjustment::Slide(edge.to));
            pts.reverse();
            pts
        } else {
            return;
        };
        if pts != *line {
            route.points = self.drawing_points(&pts, edge.reversed);
            self.lines[at] = pts;
        }
    }

    fn connect(
        &self,
        at: usize,
        (start, p): (Point, Point),
        (end, q): (Point, Point),
        obstacles: &[Bounds],
    ) -> Option<Vec<Point>> {
        let via = path::detour(p, q, obstacles, |x, y| self.detour_cost(at, x, y))?;
        let mut pts = vec![start, p];
        pts.extend(via);
        pts.extend([q, end]);
        Some(pts)
    }

    /// A repair around one obstacle can turn back on itself or hug
    /// the original caption. Search once between the two stubs instead.
    fn bypass(&self, at: usize, d: &Draft, old: &Candidate) -> Option<Candidate> {
        let m = d.label_node();
        let [start, p, .., q, end] = old.pts.as_slice() else { return None };
        let crowded = old.label.is_some_and(|place| {
            old.pts
                .windows(2)
                .any(|w| w[0].1 == w[1].1 && crosses(w[0], w[1], place.text.grown(TEXT_CLEARANCE)))
        });
        if !crowded && !path::doubles_back(&old.pts) {
            return None;
        }
        let obstacles: Vec<_> = self.obstacles(d.a, d.b, m).collect();
        let pts = self.connect(at, (*start, *p), (*end, *q), &obstacles)?;
        if crowded {
            let cost = |line: &[Point]| path::cost(line, |p, q| self.detour_cost(at, p, q));
            if !self.clear_turns(at, &pts) || cost(&pts) >= cost(&old.pts) {
                return None;
            }
        } else if path::doubles_back(&pts) || !self.shorter(at, &pts, &old.pts, 0.0) {
            return None;
        }
        let label = match m {
            None => None,
            Some(m) => Some(pts.windows(2).find_map(|w| {
                let ((x, y), (u, v)) = (w[0], w[1]);
                if y != v {
                    return None;
                }
                self.beside(at, m, &pts, Interval { lo: x.min(u), hi: x.max(u) }, y, v)
            })?),
        };
        Some(Candidate { pts, label })
    }

    /// A group between two boxes can make the facing ports a long way
    /// around. Keep those ports in contention and try each free side too.
    fn around_group(&self, at: usize, d: &Draft, old: &[Point]) -> Option<Candidate> {
        let [start, p, .., q, end] = old else { return None };
        let (a, b) = (&self.g.nodes[d.a], &self.g.nodes[d.b]);
        if !self.groups.iter().enumerate().any(|(i, g)| {
            !self.g.around(i + 1, a.cluster)
                && !self.g.around(i + 1, b.cluster)
                && enters(*start, *end, g.border)
        }) {
            return None;
        }
        let m = d.label_node();
        let obstacles: Vec<_> = self.obstacles(d.a, d.b, m).collect();
        let ports = |n: &super::Node, original| {
            let side = |x: f64, dx: f64| {
                let u = x + dx;
                let lane = Bounds { left: x.min(u), right: x.max(u), top: n.y, bottom: n.y }.grown(CLEAR_BOX);
                self.empty_lane(at, lane).then_some(((x, n.y), (u, n.y)))
            };
            let r = n.bounds();
            [Some(original), side(r.left, -STUB), side(r.right, STUB)].into_iter().flatten()
        };
        let ends = ports(b, (*end, *q));
        let pairs = ports(a, (*start, *p)).flat_map(|from| ends.clone().map(move |to| (from, to)));
        let options = pairs.filter_map(|(from, to)| {
            let pts = self.connect(at, from, to, &obstacles)?;
            // Moving a port or caption should save at least a stub.
            if pts.windows(2).any(|w| w[0].1 > w[1].1)
                || path::doubles_back(&pts)
                || !self.shorter(at, &pts, old, STUB)
            {
                return None;
            }
            match m {
                Some(m) => self.alongside(at, m, pts),
                None => Some(Candidate { pts, label: None }),
            }
        });
        // A repaired route is already available. Never accept a blocked fallback.
        self.best_clear(at, d, options)
    }

    fn reserve(&mut self, m: usize, place: Placement) {
        if let Some(entry) = self.boxes.iter_mut().find(|(_, n)| *n == m) {
            entry.0 = place.reserved;
        }
    }

    /// Commit the winning label before routing the next line.
    fn settle(&mut self, at: usize, draft: &mut Draft) -> (usize, Route) {
        let Draft { input, a, b, flat, reversed, .. } = *draft;
        let mut route = self.choose(at, draft);
        if let Some(safe) = self.avoid(at, draft, &route) {
            route.pts = safe;
            if !flat && self.g.nodes[a].kind == Kind::Real && self.g.nodes[b].kind == Kind::Real {
                if let Some(better) = self.bypass(at, draft, &route) {
                    route = better;
                }
                if self.room[a] == 0.0
                    && self.room[b] == 0.0
                    && let Some(better) = self.around_group(at, draft, &route.pts)
                {
                    route = better;
                }
            }
            route.pts = stroke::rounded(&route.pts, STUB / 2.0);
        } else if !flat {
            route.pts = stroke::rounded(&route.pts, CORNER);
        }
        let Candidate { mut pts, label } = route;
        if let (Some(m), Some(place)) = (draft.label_node(), label) {
            self.reserve(m, place);
        }
        let label = label.map(|p| self.g.turn.rect(p.text));
        stroke::clip_ends(&mut pts, self.border(a), self.border(b));
        let points = self.drawing_points(&pts, reversed);
        self.lines[at] = pts;
        (input, Route { points, label })
    }

    /// When the gap is too short for the words, turn once from the
    /// adjacent face of the box. Stop at the group, clear of its corners.
    fn elbow(&self, at: usize, d: &Draft, m: usize, axis: Axis) -> Option<Candidate> {
        let (a, b) = (&self.g.nodes[d.a], &self.g.nodes[d.b]);
        let (n, g) = if a.kind == Kind::Real { (a, d.b) } else { (b, d.a) };
        let rect = axis.bounds(n.bounds());
        let border = axis.bounds(self.border(g)?);
        let (to, sign, gap) = if rect.right < border.left {
            (border.left, 1.0, border.left - rect.right)
        } else if border.right < rect.left {
            (border.right, -1.0, rect.left - border.right)
        } else {
            return None;
        };
        let node = &self.g.nodes[m];
        let needed = axis.label_size(node).0 + 2.0 * LABEL_GAP;
        if gap >= needed {
            return None;
        }
        // Extend only as far as needed, at most to the box midpoint.
        let half = (rect.right - rect.left) / 2.0;
        let reach = gap + (needed - gap).max(PORT_INSET).min(half);
        let x = to - sign * reach;
        let center = to - sign * reach.max(needed) / 2.0;
        let options = [(-1.0, rect.top), (1.0, rect.bottom)].into_iter().filter_map(|(side, y)| {
            let v = y + side * 2.0 * STUB;
            if v < border.top + PORT_INSET || v > border.bottom - PORT_INSET {
                return None;
            }
            let label = Placement::beside(node, axis, center, v, side);
            if !self.free_caption(at, label.text) || !self.fits(at, &[m], label.text) {
                return None;
            }
            let mut pts = [axis.point((x, y)), axis.point((x, v)), axis.point((to, v))];
            if !self.free_leg(at, pts[0], pts[1]) || !self.free_leg(at, pts[1], pts[2]) {
                return None;
            }
            if a.kind != Kind::Real {
                pts.reverse();
            }
            Some(Candidate { pts: stroke::rounded(&pts, STUB / 2.0), label: Some(label) })
        });
        self.best_clear(at, d, options)
    }

    /// A group anchor lies inside the group. Clipping can remove the
    /// entire leg that carried the words. Try the visible border directly
    /// after other lines have settled, leaving their routes untouched.
    fn attach_group(&mut self, at: usize, d: &Draft, route: &mut Route) {
        if self.border(d.a).is_some() == self.border(d.b).is_some()
            || self.room[d.a] > 0.0
            || self.room[d.b] > 0.0
        {
            return;
        }
        let (Some(m), Some(label)) = (d.label_node(), route.label) else { return };
        let pad = self.g.turn.unturn(label).grown(2.0 * LABEL_GAP);
        if self.lines[at].windows(2).any(|w| crosses(w[0], w[1], pad)) {
            return;
        }
        let axes = [Axis::Horizontal, Axis::Vertical];
        let direct = axes
            .into_iter()
            .find_map(|axis| self.across(at, d, axis))
            .or_else(|| axes.into_iter().find_map(|axis| self.elbow(at, d, m, axis)));
        if let Some(Candidate { pts, label: Some(place) }) = direct {
            self.reserve(m, place);
            route.label = Some(self.g.turn.rect(place.text));
            route.points = self.drawing_points(&pts, d.reversed);
            self.lines[at] = pts;
        }
    }

    /// Marker direction needs two distinct points at each end, including
    /// when an adjusted route is rebuilt from the stored controls.
    fn drawing_points(&self, line: &[Point], reversed: bool) -> Vec<Point> {
        let mut points: Vec<_> = line.iter().map(|&(x, y)| self.g.turn.point(x, y)).collect();
        if reversed {
            points.reverse();
        }
        points.dedup_by(|p, q| (p.0 - q.0).abs() < 0.01 && (p.1 - q.1).abs() < 0.01);
        points
    }
}

impl Graph {
    /// A box's visible border excludes the strip reserved for its loops.
    /// Other routes still need to keep clear of that strip.
    pub(super) fn output(&self, count: usize, inputs: &Inputs, bands: &[Interval]) -> Output {
        let turn = self.turn;
        let mut routes: Vec<Option<Route>> = (0..count).map(|_| None).collect();
        let mut room = vec![0.0; self.nodes.len()];
        let mut rects = Vec::with_capacity(inputs.placed.len());
        for (&placed, plan) in inputs.placed.iter().zip(&inputs.loops) {
            let (bounds, height) = match placed {
                Placed::Box(node) => {
                    room[node] = plan.room;
                    let all = self.nodes[node].bounds();
                    (Bounds { right: all.right - plan.room, ..all }, self.nodes[node].h)
                }
                Placed::Group(cluster) => {
                    let border = self.clusters[cluster].bounds();
                    (border, border.bottom - border.top)
                }
            };
            plan.place(bounds, height, turn, &mut routes);
            rects.push(turn.rect(bounds));
        }
        // First every line through its placeholders, then each in turn as
        // straight as the others leave room for.
        let groups: Vec<_> = (1..self.clusters.len()).map(|c| Group::new(self, c)).collect();
        let ports = self.ports(count, bands, &groups);
        let mut drafts: Vec<Draft> = self
            .edges
            .iter()
            .zip(ports.ends)
            .filter_map(|(edge, ends)| Some(self.draft(edge, edge.input?, bands, ends)))
            .collect();
        let lines = drafts.iter().map(|d| d.pts.clone()).collect();
        let mut router = Router::new(self, groups, lines, room, ports.along);
        for (at, draft) in drafts.iter_mut().enumerate() {
            let (input, route) = router.settle(at, draft);
            routes[input] = Some(route);
        }
        let labels: Vec<_> =
            routes.iter().flatten().filter_map(|r| r.label).map(|r| turn.unturn(r)).collect();
        let visible = self.edges.iter().filter_map(|edge| Some((edge, edge.input?)));
        for (at, (edge, input)) in visible.enumerate() {
            if let Some(route) = &mut routes[input] {
                router.align(at, edge, route, &labels);
            }
        }
        router.distribute(&mut routes, &labels);
        for (at, d) in drafts.iter().enumerate() {
            if let Some(route) = &mut routes[d.input] {
                router.attach_group(at, d, route);
            }
        }
        fit(rects, routes)
    }

    /// A line through each of its placeholders.
    fn draft(&self, edge: &Edge, input: usize, bands: &[Interval], [start, end]: [Port; 2]) -> Draft {
        let (a, b) = (edge.from, edge.to);
        let flat = matches!(edge.chain, Chain::Along(_));
        let mut pts = vec![start.point];
        let mut kept = vec![0];
        if let Some(stub) = start.stub {
            kept.push(pts.len());
            pts.push((start.point.0, stub));
        }
        pts.extend(start.row.map(|y| (start.point.0, y)));
        if let Some(edge) = start.through {
            kept.push(pts.len());
            pts.push((start.point.0, edge));
        }
        // The placeholder with the line's words, and its corners.
        let mut words = None;
        for &m in edge.placeholders() {
            let node = &self.nodes[m];
            let from = pts.len();
            let band = bands[m];
            if band.width() > 0.5 && !flat {
                // Straight down through a row that has boxes in it.
                pts.push((node.x, band.lo));
                pts.push((node.x, band.hi));
            } else {
                pts.push((node.x, node.y));
            }
            if node.kind == Kind::Label {
                words = Some((m, from..pts.len()));
            }
        }
        if let Some(edge) = end.through {
            kept.push(pts.len());
            pts.push((end.point.0, edge));
        }
        pts.extend(end.row.map(|y| (end.point.0, y)));
        if let Some(stub) = end.stub {
            // A return along the same row can straighten through its stub.
            if !flat {
                kept.push(pts.len());
            }
            pts.push((end.point.0, stub));
        }
        kept.push(pts.len());
        pts.push(end.point);
        Draft { input, a, b, flat, reversed: edge.reversed, pts, kept, words }
    }

    /// Allocate ports in destination order on each side of a box, and
    /// lanes in input order between boxes on the same row.
    fn ports(&self, count: usize, bands: &[Interval], groups: &[Group]) -> Ports {
        // (box, side, where the line goes next, edge, which end)
        let mut sides: Vec<(usize, Side, f64, usize, usize)> = Vec::new();
        // (one box, the other, input edge)
        let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
        for (i, e) in self.edges.iter().enumerate() {
            let Some(input) = e.input else { continue };
            let (first, last) = (e.from, e.to);
            let middle = e.placeholders();
            let next = middle.first().copied().unwrap_or(last);
            let prev = middle.last().copied().unwrap_or(first);
            // A line along a row leaves both its boxes by their bottoms.
            let into = match e.chain {
                Chain::Along(_) => {
                    pairs.push((first.min(last), first.max(last), input));
                    Side::Bottom
                }
                Chain::Between(_) => Side::Top,
            };
            sides.push((first, Side::Bottom, self.nodes[next].x, i, 0));
            sides.push((last, into, self.nodes[prev].x, i, 1));
        }
        // Stable ordering keeps parallel edges in input order.
        sides.sort_by(|p, q| (p.0, p.1).cmp(&(q.0, q.1)).then(p.2.total_cmp(&q.2)));
        let mut ends = vec![[Port::default(); 2]; self.edges.len()];
        for same in sides.chunk_by(|p, q| (p.0, p.1) == (q.0, q.1)) {
            let (n, side, ..) = same[0];
            let node = &self.nodes[n];
            let real = node.kind == Kind::Real;
            let band = bands[n];
            let (sign, boundary) = match side {
                Side::Top => (-1.0, band.lo),
                Side::Bottom => (1.0, band.hi),
            };
            let y = if real { node.y + sign * node.h / 2.0 } else { node.y };
            let stub = y + sign * STUB;
            // A short box may need to reach its row's edge before turning.
            let row = (sign * boundary > sign * stub + 1.0).then_some(boundary);
            let span = Axis::Horizontal.span(node, PORT_INSET);
            // Use the gap beyond the titles only if the whole fan fits.
            let fan = self.under_titles(n, side, boundary, groups).and_then(|(end, edge)| {
                let past = end + CLEAR_BOX;
                if past <= span.lo {
                    return None;
                }
                let gap = Interval::new(past, span.hi)?;
                Some((gap.ports(same.len(), FAN_GAP)?, edge))
            });
            let straddles = same[0].2 < node.x && same[same.len() - 1].2 > node.x;
            let mut aim = span.fan(same.len(), straddles);
            for (k, &(_, _, next, edge, end)) in same.iter().enumerate() {
                let (x, through) = if !real {
                    (node.x, None)
                } else if let Some((port, outer)) = &fan {
                    (port(k), Some(*outer))
                } else {
                    let target = node.x + (next - node.x) * 0.35;
                    let x = if self.spread { aim(k, target) } else { target.clamp(span.lo, span.hi) };
                    (x, None)
                };
                let returning = side == Side::Bottom && end == 1;
                let stubbed = real || returning;
                ends[edge][end] = Port {
                    point: (x, y),
                    stub: stubbed.then_some(stub),
                    row: if stubbed { row } else { None },
                    through: if returning { None } else { through },
                };
            }
        }
        pairs.sort_unstable();
        let mut along = vec![(0, 1); count];
        for same in pairs.chunk_by(|p, q| (p.0, p.1) == (q.0, q.1)) {
            for (k, &(_, _, input)) in same.iter().enumerate() {
                along[input] = (k, same.len());
            }
        }
        Ports { ends, along }
    }

    /// Follow adjacent headers from the row boundary outwards, keeping
    /// the furthest title end and the last border the lines must clear.
    fn under_titles(&self, n: usize, side: Side, mut edge: f64, groups: &[Group]) -> Option<(f64, f64)> {
        let node = &self.nodes[n];
        if node.kind != Kind::Real || self.turn.title_side() != Some(side) {
            return None;
        }
        let mut found: Option<(f64, f64)> = None;
        for c in self.groups_from(node.cluster) {
            let group = &groups[c - 1];
            let outer = if side == Side::Top { group.border.top } else { group.border.bottom };
            if (edge - outer).abs() > self.clusters[c].header.band_height() + 1.0 {
                break;
            }
            let end = group.header.right;
            found = Some((found.map_or(end, |(e, _)| e.max(end)), outer));
            edge = outer;
        }
        found
    }
}

impl LoopPlan {
    fn place(&self, bounds: Bounds, height: f64, turn: Turn, routes: &mut [Option<Route>]) {
        if self.lines.is_empty() {
            return;
        }
        let right = bounds.right;
        let slice = height / self.lines.len() as f64;
        let half = (slice / 2.0 - 4.0).clamp(2.0, 14.0);
        for (nth, &(input, words_w, words_h)) in self.lines.iter().enumerate() {
            let middle = bounds.top + slice * (nth as f64 + 0.5);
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
fn fit(mut out_nodes: Vec<Rect>, routes: Vec<Option<Route>>) -> Output {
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

#[cfg(test)]
#[path = "../../tests/graph/route.rs"]
mod tests;
