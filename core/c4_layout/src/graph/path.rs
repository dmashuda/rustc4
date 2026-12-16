//! A local visibility graph for a blocked stretch of line. Only the
//! rectangles in its way supply corners. Every rectangle can veto a leg.

use super::geometry::{Bounds, crosses};

pub(super) type Point = (f64, f64);

/// Boundary contact is legal, including where a line starts at a port.
pub(super) fn enters(p: Point, q: Point, rect: Bounds) -> bool {
    crosses(p, q, rect.grown(-1e-6))
}

/// A proper intersection. Shared ports and tangencies do not count.
pub(super) fn intersect(a: Point, b: Point, c: Point, d: Point) -> bool {
    let opposite = |p: Point, q: Point, r: Point, s: Point| {
        let side = |v: Point| (q.0 - p.0) * (v.1 - p.1) - (q.1 - p.1) * (v.0 - p.0);
        side(r) * side(s) < 0.0
    };
    opposite(a, b, c, d) && opposite(c, d, a, b)
}

/// Leave room for the rounded turn. Projecting the ends onto the sides
/// also gives a way through a narrow gap beside a box, where going
/// diagonally to the nearest corner would cut through it.
fn waypoints(rect: Bounds, p: Point, q: Point, points: &mut Vec<Point>) {
    let r = rect.grown(4.0);
    for x in [r.left, r.right] {
        for y in [r.top, r.bottom] {
            points.push((x, y));
        }
        for y in [p.1, q.1] {
            if r.top < y && y < r.bottom {
                points.push((x, y));
            }
        }
    }
    for y in [r.top, r.bottom] {
        for x in [p.0, q.0] {
            if r.left < x && x < r.right {
                points.push((x, y));
            }
        }
    }
}

/// Shared by whole routes and the local detour search. Each extra
/// stretch costs a port stub and each crossing costs a row gap.
pub(super) fn leg(a: Point, b: Point) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() + super::STUB
}

pub(super) fn penalty(crossings: usize) -> f64 {
    super::RANK_SEP * crossings as f64
}

/// Dijkstra over a small set of visible corners. Ties keep the first
/// path. No route is preferable to going through an obstacle.
pub(super) fn detour(
    p: Point,
    q: Point,
    obstacles: &[Bounds],
    crossings: impl Fn(Point, Point) -> usize,
) -> Option<Vec<Point>> {
    let mut points = vec![p, q];
    for &r in obstacles {
        if enters(p, q, r) {
            // Bound the work even for a line across a very crowded drawing.
            if points.len() > 32 {
                return None;
            }
            waypoints(r, p, q, &mut points);
        }
    }
    let mut distance = vec![f64::INFINITY; points.len()];
    let mut previous = vec![0; points.len()];
    let mut done = vec![false; points.len()];
    distance[0] = 0.0;
    loop {
        let i = (0..points.len())
            .filter(|&i| !done[i] && distance[i].is_finite())
            .min_by(|&i, &j| distance[i].total_cmp(&distance[j]))?;
        if i == 1 {
            break;
        }
        done[i] = true;
        let a = points[i];
        for (j, &b) in points.iter().enumerate() {
            if done[j] {
                continue;
            }
            let cost = distance[i] + leg(a, b);
            if cost < distance[j] && !obstacles.iter().any(|&r| enters(a, b, r)) {
                let score = cost + penalty(crossings(a, b));
                if score < distance[j] {
                    distance[j] = score;
                    previous[j] = i;
                }
            }
        }
    }
    let mut via = Vec::new();
    let mut i = previous[1];
    while i != 0 {
        via.push(points[i]);
        i = previous[i];
    }
    via.reverse();
    Some(via)
}

#[cfg(test)]
#[path = "../../tests/graph/path.rs"]
mod tests;
