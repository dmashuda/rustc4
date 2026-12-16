//! Routing: each line through its placeholders, then as straight as the
//! others leave room for, turned to the direction asked for; and a box for
//! everything, starting at the margin.

use c4_model::Direction;

use super::build::{Inputs, Placed};
use super::{
    APART, Bounds, CLEAR_BOX, CLEAR_GROUP, CORNER, FAN_GAP, GROUP_PAD, GROUP_PAD_TITLE, GROUP_TITLE_INSET,
    Graph, InEdge, Kind, LABEL_GAP, LOOP, MARGIN, Output, Rect, Route, STUB,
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
    words: Option<(usize, Vec<usize>)>,
    label: Option<Rect>,
}

/// A line straight across a row, and where its words went.
struct Across {
    pts: Vec<(f64, f64)>,
    words: Option<(usize, Bounds)>,
}

/// The lines as they are straightened, one after another: each as straight
/// as the boxes, the groups and the lines before it leave room for.
struct Router<'a> {
    g: &'a Graph,
    turn: Turn,
    /// What a line must stay clear of, and the box, or the placeholder
    /// with a line's words, it is.
    boxes: Vec<(Bounds, usize)>,
    /// The same of each group.
    groups: Vec<Bounds>,
    /// Where each group's title is, and the group.
    titles: Vec<(Bounds, usize)>,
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
                Kind::Label => boxes.push((Bounds { left: n.x + 2.0, ..n.bounds() }, i)),
                _ => {}
            }
        }
        let groups: Vec<Bounds> = g.clusters.iter().map(|c| c.bounds().grown(CLEAR_GROUP)).collect();
        let titles: Vec<(Bounds, usize)> = (1..g.clusters.len())
            .map(|c| (g.title_band(c, turn), c))
            .filter(|(t, _)| t.right > t.left && t.bottom > t.top)
            .collect();
        Router { g, turn, boxes, groups, titles, lines, room, along }
    }

    /// Whether a line between `a` and `b` stops at the border of group
    /// `c`, one end being the group itself: what it would cross of the
    /// group's title is past its end, and not drawn.
    fn stops_at(&self, c: usize, a: usize, b: usize) -> bool {
        [a, b].iter().any(|&n| self.g.nodes[n].kind != Kind::Real && self.g.nodes[n].cluster == c)
    }

    /// Whether the straight line from `p` to `q` keeps clear of every box
    /// and its words (but those of `a`, `b` and `but`), of every group's
    /// title (but that of a group it stops at), and out of every group
    /// neither `a` nor `b` is in.
    fn clear(&self, p: (f64, f64), q: (f64, f64), a: usize, b: usize, but: usize) -> bool {
        let g = self.g;
        let (ca, cb) = (g.nodes[a].cluster, g.nodes[b].cluster);
        self.boxes.iter().all(|&(r, n)| n == a || n == b || n == but || !crosses(p, q, r))
            && self.titles.iter().all(|&(t, c)| self.stops_at(c, a, b) || !crosses(p, q, t))
            && (1..g.clusters.len())
                .all(|c| g.around(c, ca) || g.around(c, cb) || !crosses(p, q, self.groups[c]))
    }

    /// Whether words put at `place` keep clear of every box but those in
    /// `but`, of every group's border (or well inside it) and title, and
    /// of every line but `at`.
    fn fits(&self, at: usize, but: &[usize], place: Bounds) -> bool {
        let g = self.g;
        let pad = place.grown(3.0);
        self.boxes.iter().all(|&(r, n)| but.contains(&n) || !place.overlaps(r))
            && (1..g.clusters.len()).all(|c| {
                let border = g.clusters[c].bounds();
                !place.overlaps(border.grown(4.0)) || place.within(border.grown(-4.0))
            })
            && self.titles.iter().all(|&(t, _)| !place.overlaps(t))
            && self
                .lines
                .iter()
                .enumerate()
                .all(|(other, line)| other == at || line.windows(2).all(|w| !crosses(w[0], w[1], pad)))
    }

    /// Between two boxes of one row with nothing between them: straight
    /// across, from the side of one to the facing side of the other, with
    /// its words over the middle. `None` where something is in the way, the
    /// boxes hardly share a height, a loop is on the side it would leave
    /// from, or the words have no room.
    fn across(&self, at: usize, input: usize, a: usize, b: usize, words: Option<usize>) -> Option<Across> {
        let g = self.g;
        let (ba, bb) = (g.nodes[a].bounds(), g.nodes[b].bounds());
        let (top, bottom) = (ba.top.max(bb.top), ba.bottom.min(bb.bottom));
        if bottom - top < 2.0 * STUB {
            return None;
        }
        // Several lines between the same two boxes: side by side, apart.
        let (k, count) = self.along[input];
        let offset = k as f64 - (count - 1) as f64 / 2.0;
        let y = (top + bottom) / 2.0 + offset * APART;
        if y < top + STUB / 2.0 || y > bottom - STUB / 2.0 {
            return None;
        }
        // Loops are to the right of a box: the one on the left must have none.
        let (from, to, left) =
            if ba.left < bb.left { (ba.right, bb.left, a) } else { (ba.left, bb.right, b) };
        if self.room[left] > 0.0 || (to - from).abs() < STUB {
            return None;
        }
        let (p, q) = ((from, y), (to, y));
        // Clear of every box and group, and of every group's title, even
        // one it goes into: before turning to run left or right, a row
        // crosses the titled side of a group.
        if !self.clear(p, q, a, b, words.unwrap_or(usize::MAX)) {
            return None;
        }
        let Some(m) = words else {
            return Some(Across { pts: vec![p, q], words: None });
        };
        let node = &g.nodes[m];
        // A label's placeholder reaches `LABEL_GAP` past its words either
        // side: the words go between the boxes and the borders the line
        // crosses, in the widest stretch, that far from each end of it.
        let (lo, hi) = self.widest_stretch(from.min(to), from.max(to), a, b);
        // Room is made for exactly them: allow for rounding.
        if node.wr > hi - lo + 0.01 {
            return None;
        }
        let (half, middle) = (node.wr / 2.0 - LABEL_GAP, (lo + hi) / 2.0);
        // Over the line as drawn, or to its left: before turning, under it
        // where the drawing is turned upside down or to the left. Of lines
        // side by side, the words of each are on its own side of them.
        let over = match self.turn.0 {
            Direction::TopBottom | Direction::LeftRight => offset <= 0.0,
            Direction::BottomTop | Direction::RightLeft => offset < 0.0,
        };
        let (top, bottom) = if over {
            (y - LABEL_GAP - node.h, y - LABEL_GAP)
        } else {
            (y + LABEL_GAP, y + LABEL_GAP + node.h)
        };
        let place = Bounds { left: middle - half, top, right: middle + half, bottom };
        self.fits(at, &[m, a, b], place).then(|| Across { pts: vec![p, q], words: Some((m, place)) })
    }

    /// The widest stretch of `from..to`, across a row between `a` and `b`,
    /// that no border of a group around one of them and not the other is in.
    fn widest_stretch(&self, from: f64, to: f64, a: usize, b: usize) -> (f64, f64) {
        let g = self.g;
        let (ca, cb) = (g.nodes[a].cluster, g.nodes[b].cluster);
        let mut cuts = vec![from, to];
        for c in 1..g.clusters.len() {
            if g.around(c, ca) != g.around(c, cb) {
                let cluster = &g.clusters[c];
                cuts.extend([cluster.left, cluster.right].into_iter().filter(|&x| from < x && x < to));
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.windows(2)
            .map(|w| (w[0], w[1]))
            .fold((from, from), |best, s| if s.1 - s.0 > best.1 - best.0 { s } else { best })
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
        let clear = |p: (f64, f64), q: (f64, f64)| self.clear(p, q, a, b, but);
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

    /// Where a stretch of a line would cross a group's title, round the
    /// title instead: by one of its corners or along one of its sides,
    /// whichever is shortest of those clear of everything else, or of
    /// those clear of the title alone where none is. The corners it keeps,
    /// and those beside its words, stay the same ones.
    fn around_titles(
        &self,
        pts: &mut Vec<(f64, f64)>,
        kept: &mut [usize],
        words: &mut Option<(usize, Vec<usize>)>,
        a: usize,
        b: usize,
    ) {
        let but = words.as_ref().map_or(usize::MAX, |w| w.0);
        let mut i = 0;
        // Bounded, so that no line is sent round titles for ever.
        let mut left = pts.len() * self.titles.len();
        while i + 1 < pts.len() && left > 0 {
            left -= 1;
            let (p, q) = (pts[i], pts[i + 1]);
            // Touching a title is not crossing it: a line may end on the
            // edge of one, where its row begins.
            let title =
                self.titles.iter().find(|&&(t, c)| !self.stops_at(c, a, b) && crosses(p, q, t.grown(-1.0)));
            let Some(&(t, _)) = title else {
                i += 1;
                continue;
            };
            let Some(way) = self.round(p, q, t, a, b, but) else {
                i += 1;
                continue;
            };
            let added = way.len();
            pts.splice(i + 1..i + 1, way);
            let shift = |k: &mut usize| {
                if *k > i {
                    *k += added;
                }
            };
            kept.iter_mut().for_each(shift);
            if let Some((_, corners)) = words {
                corners.iter_mut().for_each(shift);
            }
        }
    }

    /// The shortest way from `p` to `q` round the title `t`, by its
    /// corners: those of the ways clear of everything else if any is, of
    /// those clear of the title alone if not.
    fn round(
        &self,
        p: (f64, f64),
        q: (f64, f64),
        t: Bounds,
        a: usize,
        b: usize,
        but: usize,
    ) -> Option<Vec<(f64, f64)>> {
        let o = t.grown(CLEAR_GROUP);
        let (tl, tr, bl, br) = ((o.left, o.top), (o.right, o.top), (o.left, o.bottom), (o.right, o.bottom));
        let ways: [&[(f64, f64)]; 12] = [
            &[tl],
            &[tr],
            &[bl],
            &[br],
            &[tl, bl],
            &[bl, tl],
            &[tr, br],
            &[br, tr],
            &[tl, tr],
            &[tr, tl],
            &[bl, br],
            &[br, bl],
        ];
        let legs = |way: &[(f64, f64)]| {
            let mut all = vec![p];
            all.extend_from_slice(way);
            all.push(q);
            all
        };
        ways.iter()
            .map(|way| legs(way))
            .filter(|all| all.windows(2).all(|w| !crosses(w[0], w[1], t.grown(-1.0))))
            .map(|all| {
                let blocked = !all.windows(2).all(|w| self.clear(w[0], w[1], a, b, but));
                let length: f64 = all.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
                (blocked, length, all)
            })
            .min_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)))
            .map(|(_, _, all)| all[1..all.len() - 1].to_vec())
    }

    /// The line as it is drawn, and the input edge it draws.
    fn settle(&mut self, at: usize, draft: Draft) -> (usize, Route) {
        let Draft { input, a, b, flat, reversed, mut pts, mut kept, mut words, mut label } = draft;
        // Between two boxes of one row: straight across where it can,
        // round under them where it cannot.
        //
        // Any other line turns a little at every row through its
        // placeholders. Between two corners it keeps it goes as straight as
        // it can without coming near a box or its words, or into a group
        // neither of its ends is in.
        if !flat {
            self.around_titles(&mut pts, &mut kept, &mut words, a, b);
        }
        let across = if flat { self.across(at, input, a, b, words.as_ref().map(|w| w.0)) } else { None };
        if let Some(Across { pts: straight, words: placed }) = across {
            pts = straight;
            if let Some((m, place)) = placed {
                label = Some(self.turn.rect(place));
                if let Some(entry) = self.boxes.iter_mut().find(|(_, n)| *n == m) {
                    entry.0 = place;
                }
            }
        } else if !flat {
            // Its words go with it, beside wherever it now passes their
            // row, if there is room for them there, clear of every other
            // line; if not, the line keeps to where its words are.
            let mut moved = None;
            if let Some((m, _)) = &words {
                let node = &self.g.nodes[*m];
                let free = self.straighten(&pts, &kept, a, b, *m);
                let (top, bottom) = (node.y - node.h / 2.0, node.y + node.h / 2.0);
                let x = x_at(&free, top).max(x_at(&free, bottom));
                let place = Bounds { left: x + 2.0, top, right: x + node.wr, bottom };
                if self.fits(at, &[*m], place) {
                    moved = Some((free, *m, place));
                    let words = Bounds { left: x + LABEL_GAP, top, right: x + node.wr - LABEL_GAP, bottom };
                    label = Some(self.turn.rect(words));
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
                    let apart = (hi - past) / (count + 1) as f64;
                    if lo < past && past <= hi && (count == 1 || apart >= FAN_GAP) {
                        x = past + apart * (k + 1) as f64;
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
                let all = node.bounds();
                label = Some(turn.rect(Bounds {
                    left: node.x + LABEL_GAP,
                    right: node.x + node.wr - LABEL_GAP,
                    ..all
                }));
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
        Draft { input, a, b, flat, reversed: edge.reversed, pts, kept, words, label }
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
        let g = &self.clusters[c];
        let wide = if turn.0.is_horizontal() { g.bottom - g.top } else { g.right - g.left };
        // A title is drawn `GROUP_TITLE_INSET` in from the border, a cut
        // one to as far short of the other, and its group keeps `GROUP_PAD`
        // either side of it: the band reaches past the words by the
        // difference, either way.
        let past = GROUP_PAD - GROUP_TITLE_INSET;
        let along = (g.title - 2.0 * GROUP_PAD + GROUP_TITLE_INSET + past)
            .min(wide - GROUP_TITLE_INSET + past)
            .max(0.0);
        match turn.0 {
            Direction::TopBottom => {
                Bounds { left: g.left, top: g.top, right: g.left + along, bottom: g.top + GROUP_PAD_TITLE }
            }
            Direction::BottomTop => Bounds {
                left: g.left,
                top: g.bottom - GROUP_PAD_TITLE,
                right: g.left + along,
                bottom: g.bottom,
            },
            Direction::LeftRight => {
                Bounds { left: g.left, top: g.top, right: g.left + GROUP_PAD_TITLE, bottom: g.top + along }
            }
            Direction::RightLeft => Bounds {
                left: g.left,
                top: g.bottom - along,
                right: g.left + GROUP_PAD_TITLE,
                bottom: g.bottom,
            },
        }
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

/// Whether the straight line from `p` to `q` touches a rectangle.
pub(super) fn crosses(p: (f64, f64), q: (f64, f64), r: Bounds) -> bool {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    // For each side: how far along the line it is crossed, going in or out.
    for (d, near, far) in [(dx, r.left - p.0, r.right - p.0), (dy, r.top - p.1, r.bottom - p.1)] {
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
