//! Geometry shared by placement and routing, including the final turn.

use super::{Direction, GROUP_PAD, GROUP_PAD_TITLE, Rect};

/// Everything is worked out as if lines ran top to bottom: this turns it
/// the way they are to run.
#[derive(Clone, Copy)]
pub(super) struct Turn(pub(super) Direction);

impl Turn {
    pub(super) fn axes(self, w: f64, h: f64) -> (f64, f64) {
        if self.0.is_horizontal() { (h, w) } else { (w, h) }
    }

    pub(super) fn reversed(self) -> bool {
        matches!(self.0, Direction::BottomTop | Direction::RightLeft)
    }

    /// In a horizontal layout the title lies on the left before turning,
    /// away from both sides where lines enter and leave rows.
    pub(super) fn title_side(self) -> Option<Side> {
        match self.0 {
            Direction::TopBottom => Some(Side::Top),
            Direction::BottomTop => Some(Side::Bottom),
            _ => None,
        }
    }

    /// Left, right, top and bottom in graph coordinates.
    pub(super) fn padding(self) -> [f64; 4] {
        match self.title_side() {
            None => [GROUP_PAD_TITLE, GROUP_PAD, GROUP_PAD, GROUP_PAD],
            Some(Side::Top) => [GROUP_PAD, GROUP_PAD, GROUP_PAD_TITLE, GROUP_PAD],
            Some(Side::Bottom) => [GROUP_PAD, GROUP_PAD, GROUP_PAD, GROUP_PAD_TITLE],
        }
    }

    pub(super) fn point(self, x: f64, y: f64) -> (f64, f64) {
        self.axes(x, if self.reversed() { -y } else { y })
    }

    pub(super) fn rect(self, of: Bounds) -> Rect {
        let (ax, ay) = self.point(of.left, of.top);
        let (bx, by) = self.point(of.right, of.bottom);
        Rect { x: ax.min(bx), y: ay.min(by), w: (ax - bx).abs(), h: (ay - by).abs() }
    }
    /// Bring an upright rectangle of text back into graph coordinates.
    pub(super) fn unturn(self, rect: Rect) -> Bounds {
        let (left, y) = self.axes(rect.x, rect.y);
        let (width, height) = self.axes(rect.w, rect.h);
        let top = if self.reversed() { -y - height } else { y };
        Bounds { left, top, right: left + width, bottom: top + height }
    }
}

/// The side of a box a line leaves or enters by, before turning.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Side {
    Top,
    Bottom,
}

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

    /// The least that holds every point.
    pub fn around(points: &[(f64, f64)]) -> Bounds {
        let none = Bounds {
            left: f64::INFINITY,
            top: f64::INFINITY,
            right: f64::NEG_INFINITY,
            bottom: f64::NEG_INFINITY,
        };
        points.iter().fold(none, |all, &(x, y)| Bounds {
            left: all.left.min(x),
            top: all.top.min(y),
            right: all.right.max(x),
            bottom: all.bottom.max(y),
        })
    }

    /// Whether there is a gap between it and `other`, across or down: a
    /// line inside one cannot then touch the other. Cheap to ask, where
    /// most of what a line is asked about is nowhere near it.
    pub fn apart(self, other: Bounds) -> bool {
        self.right < other.left
            || other.right < self.left
            || self.bottom < other.top
            || other.bottom < self.top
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

#[cfg(test)]
#[path = "../../tests/graph/geometry.rs"]
mod tests;
