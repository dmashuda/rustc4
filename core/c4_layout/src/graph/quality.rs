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

#[derive(Clone, Copy)]
pub(crate) enum Retry {
    Align,
    Compact,
    Local,
    Columns,
    Balance,
}

pub(super) const MAX_EDGES: usize = 64;

/// Port order follows intermediate lanes, but obstacle avoidance can
/// change the order of the finished curves. Only retry a crossed drawing.
pub(crate) fn route(mut layout: impl FnMut(bool) -> (Diagram, Routes)) -> (Diagram, Routes) {
    let (spread, score) = layout(true);
    if score.crossings == 0 {
        return (spread, score);
    }
    let (direct, other) = layout(false);
    // For equal totals, prefer paths that do not cross their own fan.
    if (other.crossings, other.shared) < (score.crossings, score.shared) && !super::labels::obscured(&direct)
    {
        (direct, other)
    } else {
        (spread, score)
    }
}

/// Height needed to display the diagram in a 16:9 viewport.
pub fn fit(width: f64, height: f64) -> f64 {
    height.max(width * 9.0 / 16.0)
}

fn viewport(d: &Diagram) -> f64 {
    fit(d.width, d.height)
}

/// Minimum improvement worth another layout.
pub fn fit_limit(height: f64) -> f64 {
    height / 1.1
}

pub(crate) fn widescreen(
    (best, score): (Diagram, Routes),
    crossed_fit: Option<f64>,
    trial: impl FnOnce(f64) -> Option<Diagram>,
) -> Diagram {
    // Preserve a clean landscape layout unless removing crossings cost
    // substantial screen space. A horizontal flow may recover that space.
    let oversized = crossed_fit.is_some_and(|size| size < fit_limit(viewport(&best)));
    if (best.width >= best.height && score.crossings == 0 && !oversized)
        || viewport(&best) > best.height
        || !(2..=MAX_EDGES).contains(&best.edges.len())
    {
        return best;
    }
    // Require at least 10% more readable scale to change direction.
    let limit = fit_limit(viewport(&best));
    let Some(next) = trial(limit) else { return best };
    let candidate = Routes::measure(&next);
    if viewport(&next) < limit
        && candidate.crossings <= score.crossings
        // A longer route must earn at least the same proportional gain in scale.
        && candidate.cost * viewport(&next) <= score.cost * viewport(&best)
        && candidate.shared <= score.shared
        && !super::labels::obscured(&next)
        && super::labels::crowding(&next) <= super::labels::crowding(&best)
    {
        next
    } else {
        best
    }
}

pub(crate) fn choose(
    mut best: Diagram,
    mut retry: impl FnMut(Retry, f64) -> Option<Diagram>,
) -> (Diagram, Routes) {
    if !(2..=MAX_EDGES).contains(&best.edges.len()) {
        return (best, Routes::default());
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
            Retry::Columns => diagonal(&best) / 2.0,
            _ => area - 1.0,
        };
        let Some(next) = retry(kind, limit) else { continue };
        let new_area = next.width * next.height;
        if new_area > limit || (new_area > area && diagonal(&next) >= diagonal(&best)) {
            continue;
        }
        let packing = matches!(kind, Retry::Columns | Retry::Balance);
        let fits_better = viewport(&next) < viewport(&best);
        if matches!(kind, Retry::Balance) && !fits_better {
            continue;
        }
        let candidate = Routes::measure(&next);
        let crossings_ok = match kind {
            Retry::Align => candidate.crossings < current.crossings,
            Retry::Columns | Retry::Balance => {
                candidate.crossings < current.crossings
                    || (fits_better && candidate.crossings == current.crossings)
            }
            _ => candidate.crossings <= limit_crossings,
        };
        if crossings_ok
            && candidate.improves(&current)
            && (!packing || !super::labels::obscured(&next))
            && super::labels::crowding(&next) <= super::labels::crowding(&best)
        {
            best = next;
            current = candidate;
        }
    }
    (best, current)
}

#[derive(Default)]
pub(crate) struct Routes {
    pub(super) shared: usize,
    pub(super) crossings: usize,
    cost: f64,
    detour: f64,
}

impl Routes {
    pub(super) fn measure(d: &Diagram) -> Self {
        let lines: Vec<_> = d.edges.iter().map(compact).collect();
        let distance = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
        let mut result = Self::default();
        for (i, line) in lines.iter().enumerate() {
            let [start, .., end] = line.as_slice() else { continue };
            let length = line.windows(2).map(|p| distance(p[0], p[1])).sum::<f64>();
            let edge = &d.edges[i];
            for (other, path) in d.edges.iter().zip(&lines[..i]) {
                if crossing(line, path) {
                    result.crossings += 1;
                    if other.source == edge.source
                        || other.target == edge.target
                        || other.source == edge.target
                        || other.target == edge.source
                    {
                        result.shared += 1;
                    }
                }
            }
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
