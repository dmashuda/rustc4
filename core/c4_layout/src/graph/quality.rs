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
    let mut current = Routes::measure(&best);
    // All packing attempts share a single crossing allowance.
    let limit_crossings = current.crossings + 1;
    for kind in [Retry::Align, Retry::Compact, Retry::Local, Retry::Columns, Retry::Balance] {
        if matches!(kind, Retry::Align) && current.crossings == 0 {
            continue;
        }
        let area = best.width * best.height;
        // A narrower, taller arrangement can fit a smaller diagonal. Its
        // area is at most half the squared diagonal, attained by a square.
        let diagonal = |d: &Diagram| d.width * d.width + d.height * d.height;
        let limit = match kind {
            Retry::Align => area,
            Retry::Columns if current.crossings > 0 => diagonal(&best) / 2.0,
            _ => area - 1.0,
        };
        let Some(next) = retry(kind, limit) else { continue };
        let new_area = next.width * next.height;
        if new_area > limit || (new_area > area && diagonal(&next) >= diagonal(&best)) {
            continue;
        }
        // Height needed to display the whole diagram on a 16:9 canvas.
        let fit = |d: &Diagram| d.height.max(d.width * 9.0 / 16.0);
        if matches!(kind, Retry::Balance) && fit(&next) >= fit(&best) {
            continue;
        }
        let candidate = Routes::measure(&next);
        let crossings_ok = match kind {
            Retry::Align => candidate.crossings < current.crossings,
            Retry::Columns | Retry::Balance => {
                candidate.crossings < current.crossings
                    || (new_area < area && candidate.crossings == current.crossings)
            }
            _ => candidate.crossings <= limit_crossings,
        };
        if crossings_ok
            && candidate.improves(&current)
            && (!matches!(kind, Retry::Columns | Retry::Balance) || !super::labels::obscured(&next))
            && super::labels::crowding(&next) <= super::labels::crowding(&best)
        {
            best = next;
            current = candidate;
        }
    }
    best
}

#[derive(Default)]
struct Routes {
    crossings: usize,
    cost: f64,
    detour: f64,
}

impl Routes {
    fn measure(d: &Diagram) -> Self {
        let lines: Vec<_> = d.edges.iter().map(compact).collect();
        let distance = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
        let mut result = Self::default();
        for (i, line) in lines.iter().enumerate() {
            let [start, .., end] = line.as_slice() else { continue };
            let length = line.windows(2).map(|p| distance(p[0], p[1])).sum::<f64>();
            result.crossings += lines[..i].iter().filter(|b| crossing(line, b)).count();
            result.cost += length + super::CORNER * turns(line);
            result.detour = result.detour.max(length - distance(*start, *end));
        }
        result
    }

    /// Allow one extra crossing only when both overall travel and the
    /// worst detour drop by at least two rank gaps.
    fn improves(&self, old: &Self) -> bool {
        let saving = 2.0 * super::RANK_SEP;
        match self.crossings.saturating_sub(old.crossings) {
            0 => self.cost <= old.cost,
            1 => self.cost + saving <= old.cost && self.detour + saving <= old.detour,
            _ => false,
        }
    }
}
