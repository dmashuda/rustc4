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

/// Height needed to display the diagram in a 16:9 viewport.
pub(super) fn fit(width: f64, height: f64) -> f64 {
    height.max(width * 9.0 / 16.0)
}

fn viewport(d: &Diagram) -> f64 {
    fit(d.width, d.height)
}

/// Minimum improvement worth another layout.
pub(super) fn fit_limit(height: f64) -> f64 {
    height / 1.1
}

pub(super) fn widescreen(
    (best, score): (Diagram, Quality),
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
    let candidate = Quality::measure(&next);
    if viewport(&next) < limit
        && candidate.crossings <= score.crossings
        // A longer route must earn at least the same proportional gain in scale.
        && candidate.cost * viewport(&next) <= score.cost * viewport(&best)
        && candidate.shared <= score.shared
        && !candidate.obscured
        && candidate.crowded <= score.crowded
    {
        next
    } else {
        best
    }
}

#[derive(Default)]
pub(super) struct Quality {
    pub(super) shared: usize,
    pub(super) crossings: usize,
    pub(super) crowded: usize,
    pub(super) obscured: bool,
    cost: f64,
}

impl Quality {
    pub(super) fn measure(d: &Diagram) -> Self {
        let lines: Vec<_> = d.edges.iter().map(compact).collect();
        let distance = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
        let mut result = Self {
            crowded: super::labels::crowding(d),
            obscured: super::labels::obscured(d) || hits_navigation(d),
            ..Self::default()
        };
        for (i, line) in lines.iter().enumerate() {
            if line.len() < 2 {
                continue;
            }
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
        }
        result
    }
}

fn hits_navigation(d: &Diagram) -> bool {
    d.nodes.iter().filter_map(|n| n.navigation_center()).any(|p| {
        let h = crate::Node::NAVIGATION_SIZE * 0.5;
        d.edges.iter().any(|e| super::stroke::path_hits(&e.path, [p.x - h, p.y - h, p.x + h, p.y + h]))
    })
}
