//! Compare finished curves before accepting a new order or a more compact layout.
use crate::{Diagram, Edge, Point};

/// Sample the finished curves for comparison. Clearance uses recursive subdivision.
pub(crate) fn samples(edge: &Edge) -> Vec<Point> {
    let mut points = Vec::with_capacity(edge.path.len());
    let Some(&start) = edge.path.first() else { return points };
    points.push(start);
    for p in edge.path.windows(4).step_by(3) {
        for i in 1..=8 {
            let t = i as f64 / 8.0;
            let mix = |a: f64, b: f64| a + (b - a) * t;
            let cubic = |a, b, c, d| {
                let (ab, bc, cd) = (mix(a, b), mix(b, c), mix(c, d));
                mix(mix(ab, bc), mix(bc, cd))
            };
            points.push(Point {
                x: cubic(p[0].x, p[1].x, p[2].x, p[3].x),
                y: cubic(p[0].y, p[1].y, p[2].y, p[3].y),
            });
        }
    }
    points.dedup();
    points
}

fn dot(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y)
}

fn side(a: Point, b: Point, p: Point) -> f64 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

/// Opposite sides of the other segment. At a sample exactly on the
/// segment, look past it to distinguish a crossing from a touch.
fn straddles(path: &[Point], a: Point, b: Point) -> bool {
    let before = side(a, b, path[0]);
    let after = side(a, b, path[1]);
    before * after < 0.0 || (after == 0.0 && path.len() > 2 && before * side(a, b, path[2]) < 0.0)
}

pub(crate) fn crossing(a: &[Point], b: &[Point]) -> bool {
    // Reject segments outside the other curve before comparing all pairs.
    let r = super::Bounds::enclosing(b.iter().map(|p| super::Bounds {
        left: p.x,
        right: p.x,
        top: p.y,
        bottom: p.y,
    }));
    a.windows(2).enumerate().any(|(i, p)| {
        if p[0].x.min(p[1].x) > r.right
            || p[0].x.max(p[1].x) < r.left
            || p[0].y.min(p[1].y) > r.bottom
            || p[0].y.max(p[1].y) < r.top
        {
            return false;
        }
        b.windows(2)
            .enumerate()
            .any(|(j, q)| straddles(&a[i..], q[0], q[1]) && straddles(&b[j..], p[0], p[1]))
    })
}

/// Total change of heading in quarter turns, including rounded corners.
pub(crate) fn turns(path: &[Point]) -> f64 {
    path.windows(3)
        .map(|p| {
            let [a, b, c] = [p[0], p[1], p[2]];
            side(a, b, c).abs().atan2(dot(a, b, c)) / std::f64::consts::FRAC_PI_2
        })
        .sum()
}

/// Skip intermediate samples on straight runs, preserving reversals.
fn compact(edge: &Edge) -> Vec<Point> {
    let mut points = samples(edge);
    let mut n = 0;
    for i in 0..points.len() {
        let p = points[i];
        if n >= 2
            && side(points[n - 2], points[n - 1], p) == 0.0
            && dot(points[n - 2], points[n - 1], p) >= 0.0
        {
            n -= 1;
        }
        points[n] = p;
        n += 1;
    }
    points.truncate(n);
    points
}

pub(super) const MAX_EDGES: usize = 64;

pub(crate) fn choose(
    mut best: Diagram,
    mut retry: impl FnMut(super::Retry, f64) -> Option<Diagram>,
) -> Diagram {
    use super::Retry;
    if !(2..=MAX_EDGES).contains(&best.edges.len()) {
        return best;
    }
    let paths = |d: &Diagram| d.edges.iter().map(compact).collect::<Vec<_>>();
    let pairs = |lines: &[Vec<Point>]| {
        lines
            .iter()
            .enumerate()
            .map(|(i, a)| lines[..i].iter().filter(|b| crossing(a, b)).count())
            .sum::<usize>()
    };
    let bends = |lines: &[Vec<Point>]| lines.iter().map(|p| turns(p)).sum::<f64>();
    let length = |lines: &[Vec<Point>]| {
        lines.iter().flat_map(|p| p.windows(2)).map(|p| (p[0].x - p[1].x).hypot(p[0].y - p[1].y)).sum::<f64>()
    };
    let mut current = paths(&best);
    let mut count = pairs(&current);
    // Reordering must remove crossings. Packing must save area and can
    // also improve a crossing-free view. Both keep the other safeguards.
    for kind in [Retry::Align, Retry::Compact, Retry::Local] {
        let packing = !matches!(kind, Retry::Align);
        if !packing && count == 0 {
            continue;
        }
        let area = best.width * best.height;
        // Canvas dimensions are rounded up to whole pixels. Skip routing
        // when the boxes alone already rule out a smaller canvas.
        let limit = if packing { area - 1.0 } else { area };
        let Some(next) = retry(kind, limit) else { continue };
        let new_area = next.width * next.height;
        if new_area > limit {
            continue;
        }
        let candidate = paths(&next);
        let crossings = pairs(&candidate);
        if (crossings < count || (packing && crossings == count))
            && bends(&candidate) <= bends(&current)
            && length(&candidate) <= length(&current)
            && super::labels::crowding(&next) <= super::labels::crowding(&best)
        {
            best = next;
            current = candidate;
            count = crossings;
        }
    }
    best
}
