//! Prepare the bends and group endpoints in graph coordinates. After
//! placement, shorten the ends for markers and fit the curve to the ink.

use super::{Bounds, geometry::clip, path::Point as Corner};
use crate::{Anchor, Label, Marker, Point, draw::round};
use c4_model::{Arrow, RelationStyle};

const HALF_TIP: f64 = 3.75;

/// Clip at the last exit from the source and the first entry into the target.
/// A detour can cross a group border more than once.
pub(super) fn clip_ends(points: &mut Vec<Corner>, source: Option<Bounds>, target: Option<Bounds>) {
    if let Some(border) = source
        && let Some(i) = points.windows(2).rposition(|w| border.exits(w[0], w[1]))
    {
        points[i] = border.exit(points[i], points[i + 1]);
        points.drain(..i);
    }
    if let Some(border) = target
        && let Some(i) = points.windows(2).position(|w| border.exits(w[1], w[0]))
    {
        points[i + 1] = border.exit(points[i + 1], points[i]);
        points.truncate(i + 2);
    }
}

impl Bounds {
    fn exits(self, p: Corner, q: Corner) -> bool {
        let r = self.grown(1e-6);
        let inside = |(x, y): Corner| r.left <= x && x <= r.right && r.top <= y && y <= r.bottom;
        inside(p) && !inside(q)
    }

    fn exit(self, p: Corner, q: Corner) -> Corner {
        // The tolerance in exits can put p just outside a side. Include p
        // without moving the far border where a parallel segment exits.
        let border = Bounds {
            left: self.left.min(p.0),
            right: self.right.max(p.0),
            top: self.top.min(p.1),
            bottom: self.bottom.max(p.1),
        };
        let part = clip(p, q, border).expect("the segment starts inside the border");
        (p.0 + (q.0 - p.0) * part.hi, p.1 + (q.1 - p.1) * part.hi)
    }
}

/// Extra controls keep the spline within a third of the radius of each bend.
pub(super) fn rounded(pts: &[Corner], radius: f64) -> Vec<Corner> {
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

impl Label {
    pub(crate) fn ink(&self, width: f64) -> [f64; 4] {
        let left = match self.anchor {
            Anchor::Start => self.x,
            Anchor::Middle => self.x - width / 2.0,
        };
        [left, self.y - self.size, left + width, self.y + self.size * 0.25]
    }
}

pub(crate) struct Stroke {
    pub path: Vec<Point>,
    pub markers: Vec<Marker>,
}

fn ends(points: &mut [Corner], style: &RelationStyle) -> Vec<Marker> {
    let mut markers = Vec::new();
    let n = points.len();
    if n >= 2 {
        markers.extend(mark(points, 0, 1, style.tail));
        markers.extend(mark(points, n - 1, n - 2, style.head));
    }
    markers
}

/// LikeC4 snapshot paths already contain cubic controls.
pub(crate) fn saved(mut points: Vec<Corner>, style: &RelationStyle) -> Stroke {
    let markers = ends(&mut points, style);
    let path = points.into_iter().map(|(x, y)| Point { x: round(x), y: round(y) }).collect();
    Stroke { path, markers }
}

/// Preserve the diagram's cubic path format. Collinear controls one
/// third and two thirds along a leg give a straight, constant-speed run.
pub(crate) fn straight(mut points: Vec<Corner>, style: &RelationStyle) -> Stroke {
    let markers = ends(&mut points, style);
    let point = |(x, y): Corner| Point { x: round(x), y: round(y) };
    let mut path = Vec::new();
    path.extend(points.first().copied().map(point));
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let third = |p: Corner, q: Corner| point((p.0 + (q.0 - p.0) / 3.0, p.1 + (q.1 - p.1) / 3.0));
        path.extend([third(a, b), third(b, a), point(b)]);
    }
    Stroke { path, markers }
}

pub(crate) fn finish(
    mut points: Vec<Corner>,
    style: &RelationStyle,
    mut ink: impl Iterator<Item = [f64; 4]>,
) -> Stroke {
    let markers = ends(&mut points, style);
    let n = points.len();
    let mut path = smooth(&points);
    // A curve can cut across text even when both straight legs clear it.
    // Halve the spacing of controls without moving the tips or labels.
    if ink.any(|rect| path_hits(&path, rect)) {
        let mut tight = Vec::with_capacity(2 * n);
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            tight.push(a);
            tight.push(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
        }
        tight.extend(points.last());
        path = smooth(&tight);
    }
    Stroke { path, markers }
}

fn mark(points: &mut [Corner], end: usize, neighbor: usize, arrow: Arrow) -> Option<Marker> {
    let (tip, before) = (points[end], points[neighbor]);
    let (dx, dy) = (tip.0 - before.0, tip.1 - before.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.01 {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    // A point `along` back from the tip and `across` to the side.
    let at = |along: f64, across: f64| Point {
        x: round(tip.0 - ux * along - uy * across),
        y: round(tip.1 - uy * along + ux * across),
    };
    let (outline, cut): (_, f64) = match arrow {
        Arrow::None => return None,
        Arrow::Normal | Arrow::ONormal => (vec![at(0.0, 0.0), at(9.0, HALF_TIP), at(9.0, -HALF_TIP)], 8.5),
        Arrow::Open => (vec![at(9.0, 5.0), at(0.0, 0.0), at(9.0, -5.0)], 0.5),
        Arrow::Diamond | Arrow::ODiamond => {
            (vec![at(0.0, 0.0), at(6.5, 4.5), at(13.0, 0.0), at(6.5, -4.5)], 12.5)
        }
        Arrow::Vee => (vec![at(0.0, 0.0), at(11.0, 5.0), at(7.0, 0.0), at(11.0, -5.0)], 6.5),
        Arrow::Crow => (vec![at(0.0, 6.0), at(11.0, 0.0), at(0.0, -6.0)], 0.0),
        Arrow::Dot | Arrow::ODot => (vec![at(4.5, 0.0)], 8.5),
    };
    let cut = cut.min(len * 0.9);
    points[end] = (tip.0 - ux * cut, tip.1 - uy * cut);
    Some(Marker {
        points: outline,
        radius: if matches!(arrow, Arrow::Dot | Arrow::ODot) { 4.5 } else { 0.0 },
        filled: matches!(arrow, Arrow::Normal | Arrow::Diamond | Arrow::Vee | Arrow::Dot),
        closed: !matches!(arrow, Arrow::Open | Arrow::Crow),
    })
}

/// A cubic lies in the convex hull of its controls. Discard pieces whose
/// bounding box misses the obstacle and subdivide the rest. This catches
/// a thin title even when the curve spans hundreds of pixels.
fn hits([a, b, c, d]: [Point; 4], rect: Bounds, depth: usize) -> bool {
    let bounds = Bounds {
        left: a.x.min(b.x).min(c.x).min(d.x),
        right: a.x.max(b.x).max(c.x).max(d.x),
        top: a.y.min(b.y).min(c.y).min(d.y),
        bottom: a.y.max(b.y).max(c.y).max(d.y),
    };
    if !bounds.overlaps(rect) {
        return false;
    }
    if depth == 0 || (rect.left < a.x && a.x < rect.right && rect.top < a.y && a.y < rect.bottom) {
        return true;
    }
    let mid = |p: Point, q: Point| Point { x: (p.x + q.x) / 2.0, y: (p.y + q.y) / 2.0 };
    let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
    let (abc, bcd) = (mid(ab, bc), mid(bc, cd));
    let m = mid(abc, bcd);
    hits([a, ab, abc, m], rect, depth - 1) || hits([m, bcd, cd, d], rect, depth - 1)
}

/// Check every cubic in the finished path. Fourteen subdivisions give
/// subpixel accuracy even for a curve spanning several thousand pixels.
pub(crate) fn path_hits(path: &[Point], [left, top, right, bottom]: [f64; 4]) -> bool {
    let rect = Bounds { left, top, right, bottom };
    path.windows(4).step_by(3).any(|p| hits([p[0], p[1], p[2], p[3]], rect, 14))
}

/// A smooth curve past the corners: a uniform B-spline, as cubic Béziers.
/// It starts and ends exactly on the first and last corner, leaving and
/// arriving along the first and last stretch.
fn smooth(corners: &[Corner]) -> Vec<Point> {
    let Some((&first, &last)) = corners.first().zip(corners.last()) else { return Vec::new() };
    let point = |x: f64, y: f64| Point { x: round(x), y: round(y) };
    let mut out = Vec::with_capacity(1 + 3 * (corners.len() + 1));
    out.push(point(first.0, first.1));
    // Clamp the spline at both ends without copying the corners.
    let (mut a, mut b) = (first, first);
    for c in corners.iter().copied().skip(1).chain([last, last]) {
        out.push(point((2.0 * a.0 + b.0) / 3.0, (2.0 * a.1 + b.1) / 3.0));
        out.push(point((a.0 + 2.0 * b.0) / 3.0, (a.1 + 2.0 * b.1) / 3.0));
        out.push(point((a.0 + 4.0 * b.0 + c.0) / 6.0, (a.1 + 4.0 * b.1 + c.1) / 6.0));
        (a, b) = (b, c);
    }
    out
}

#[cfg(test)]
#[path = "../../tests/graph/stroke.rs"]
mod tests;
