//! A local visibility graph for a blocked stretch of line. Only the
//! rectangles in its way supply corners. Every rectangle can veto a leg.

use super::geometry::{Bounds, clip, crosses};

pub(super) type Point = (f64, f64);

/// Boundary contact is legal, including where a line starts at a port.
pub(super) fn enters(p: Point, q: Point, rect: Bounds) -> bool {
    !Bounds::around(&[p, q]).apart(rect) && crosses(p, q, rect.grown(-1e-6))
}

/// A proper intersection. Shared ports and tangencies do not count.
fn intersect(a: Point, b: Point, c: Point, d: Point) -> bool {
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

/// What is further than this from a leg neither crosses it nor runs beside
/// it: the distance within which it would, and a pixel so that rounding
/// decides nothing.
pub(super) const NEAR: f64 = super::CLEAR_BOX + 1.0;

/// A long line is near a leg for a few of its stretches at most. The others
/// add nothing to what it costs, and are not worked out to find that.
fn far(stretch: &[Point], a: Point, b: Point) -> bool {
    Bounds::around(stretch).apart(Bounds::around(&[a, b]).grown(NEAR))
}

/// Count a crossing once per line. For close parallel lines, charge
/// for the distance they run together beyond a shared port stub.
pub(super) fn penalty(a: Point, b: Point, line: &[Point]) -> f64 {
    let crossing = line.windows(2).any(|w| !far(w, a, b) && intersect(a, b, w[0], w[1]));
    let cost = if crossing { super::RANK_SEP } else { 0.0 };
    cost + proximity(a, b, line, false).parallel
}

#[derive(Default)]
pub(super) struct Proximity {
    parallel: f64,
    crossings: usize,
    worst: f64,
}

impl Proximity {
    pub fn crowded(&self) -> bool {
        self.parallel > 0.0 || self.worst > 0.0
    }

    /// A shorter parallel run must never buy a new crossing, or vice versa.
    pub fn gain(&self, new: Self) -> Option<f64> {
        if new.crossings > self.crossings || new.worst > self.worst || new.parallel > self.parallel {
            return None;
        }
        Some((self.parallel - new.parallel) + (self.worst - new.worst))
    }
}

/// When sliding a port we can also compare how two settled lines meet.
/// A crossing near a bend leaves little straight line to follow through it.
/// For a shallow angle, the sine measures how slowly the lines separate.
pub(super) fn proximity(a: Point, b: Point, line: &[Point], settled: bool) -> Proximity {
    proximity_but(a, b, line, settled, |stretch| far(stretch, a, b))
}

/// `proximity`, leaving out the stretches of the line it is told to. Left
/// out or not, one that is far from the leg comes to nothing.
fn proximity_but(
    a: Point,
    b: Point,
    line: &[Point],
    settled: bool,
    skip: impl Fn(&[Point]) -> bool,
) -> Proximity {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = (dx * dx + dy * dy).sqrt();
    if length <= super::STUB {
        return Proximity::default();
    }
    // In this frame the leg runs from (0,0) to (length,0).
    let project = |p: Point| {
        let (x, y) = (p.0 - a.0, p.1 - a.1);
        ((x * dx + y * dy) / length, (y * dx - x * dy) / length)
    };
    let gap = super::CLEAR_BOX;
    let strip = Bounds { left: 0.0, right: length, top: -gap, bottom: gap };
    let mut result = Proximity::default();
    let mut counted_end = false;
    let mut run = 0.0;
    for pair in line.windows(2) {
        if skip(pair) {
            counted_end = false;
            continue;
        }
        let (p, q) = (project(pair[0]), project(pair[1]));
        let along = (q.0 - p.0).abs();
        // Include contacts at controls so a crossing cannot disappear
        // from the score just by sliding onto a vertex.
        let across = (q.1 - p.1).abs();
        let counted_start = counted_end;
        counted_end = false;
        if settled && across > 0.0 && p.1 * q.1 <= 0.0 {
            let x = p.0 - p.1 * (q.0 - p.0) / (q.1 - p.1);
            if (0.0..=length).contains(&x) {
                let sine = across / along.hypot(across);
                let near_turn = (super::CORNER - x.min(length - x)).max(0.0);
                // No reward for making an already distinct crossing steeper.
                let cost = near_turn + super::STUB * (0.8 - sine).max(0.0);
                result.worst = result.worst.max(cost);
                // Adjacent segments can both report the same vertex.
                if !counted_start {
                    result.crossings += 1;
                }
                counted_end = q.1 == 0.0;
            }
        }
        // Ignore lines diverging by more than one pixel in four.
        if across * 4.0 <= along
            && let Some(part) = clip(p, q, strip)
        {
            run += part.width() * along;
        }
    }
    result.parallel = (run - super::STUB).max(0.0);
    result
}

/// Dijkstra over a small set of visible corners. Ties keep the first
/// path. No route is preferable to going through an obstacle.
pub(super) fn detour(
    p: Point,
    q: Point,
    obstacles: &[Bounds],
    line_cost: impl Fn(Point, Point) -> f64,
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
                let score = cost + line_cost(a, b);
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
