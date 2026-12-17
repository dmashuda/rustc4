//! Geometry shared by placement and routing. Everything here is in the
//! coordinates of the layered graph, before the final turn.

#[derive(Debug, Clone, Copy)]
pub(super) struct Interval {
    pub lo: f64,
    pub hi: f64,
}

impl Interval {
    pub fn new(lo: f64, hi: f64) -> Option<Self> {
        (lo <= hi).then_some(Self { lo, hi })
    }

    pub fn width(self) -> f64 {
        self.hi - self.lo
    }

    pub fn middle(self) -> f64 {
        (self.hi + self.lo) / 2.0
    }

    /// Space the whole set of ports evenly, leaving the same gap at each end.
    pub fn ports(self, count: usize, gap: f64) -> Option<impl Fn(usize) -> f64> {
        let step = self.width() / (count + 1) as f64;
        (count == 1 || step >= gap).then_some(move |index| self.lo + step * (index + 1) as f64)
    }

    /// Gaps between cuts, widest first. Ties keep left-to-right order.
    pub fn gaps(self, cuts: impl Iterator<Item = f64>) -> Vec<Self> {
        let mut ends = vec![self.lo, self.hi];
        ends.extend(cuts.filter(|&x| self.lo < x && x < self.hi));
        ends.sort_by(f64::total_cmp);
        let mut gaps: Vec<_> = ends.windows(2).map(|w| Self { lo: w[0], hi: w[1] }).collect();
        gaps.sort_by(|a, b| b.width().total_cmp(&a.width()));
        gaps
    }
}

/// A rectangle by its edges: how things are placed, before they are
/// turned the way the lines run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Bounds {
    /// Bigger by `by` on every side; smaller, if it is less than nothing.
    pub fn grown(self, by: f64) -> Bounds {
        Bounds { left: self.left - by, top: self.top - by, right: self.right + by, bottom: self.bottom + by }
    }

    /// Whether any of it is over any of `other`.
    pub fn overlaps(self, other: Bounds) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }

    /// Whether all of it is inside `other`.
    pub fn within(self, other: Bounds) -> bool {
        self.left >= other.left
            && self.right <= other.right
            && self.top >= other.top
            && self.bottom <= other.bottom
    }
}

/// Whether the straight line from `p` to `q` touches a rectangle.
pub(super) fn crosses(p: (f64, f64), q: (f64, f64), r: Bounds) -> bool {
    clip(p, q, r).is_some()
}

/// The portion of the segment inside the rectangle, as fractions of its length.
pub(super) fn clip(p: (f64, f64), q: (f64, f64), r: Bounds) -> Option<Interval> {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    // For each side: how far along the line it is crossed, going in or out.
    for (d, near, far) in [(dx, r.left - p.0, r.right - p.0), (dy, r.top - p.1, r.bottom - p.1)] {
        if d.abs() < 1e-9 {
            if near > 0.0 || far < 0.0 {
                return None;
            }
        } else {
            let (a, b) = (near / d, far / d);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
            if t0 > t1 {
                return None;
            }
        }
    }
    Interval::new(t0, t1)
}
