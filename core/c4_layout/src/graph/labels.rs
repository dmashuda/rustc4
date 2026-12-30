//! Refine crowded captions against the finished curves. Moving the words
//! here cannot affect routing, corner smoothing or the canvas.
use super::{Bounds, CLEAR_BOX, InNode, LABEL_GAP, MARGIN, Rect, STUB, TEXT_CLEARANCE, stroke::path_hits};
use crate::{Diagram, Edge, draw::round};

fn bounds(r: Rect) -> Bounds {
    Bounds { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

fn ink(edge: &Edge) -> Option<Bounds> {
    let [left, top, right, bottom] = edge.label_bounds()?;
    Some(Bounds { left, top, right, bottom })
}

fn near(edge: &Edge, r: Bounds, gap: f64) -> bool {
    let b = r.grown(gap);
    path_hits(&edge.path, [b.left, b.top, b.right, b.bottom])
}

pub(super) fn obscured(d: &Diagram) -> bool {
    d.edges.iter().filter_map(ink).any(|r| d.edges.iter().any(|e| near(e, r, 0.0)))
}

pub(super) fn crowding(d: &Diagram) -> usize {
    d.edges
        .iter()
        .filter(|edge| {
            ink(edge).is_some_and(|r| {
                !near(edge, r, 2.0 * LABEL_GAP)
                    || d.edges.iter().any(|e| e.id != edge.id && near(e, r, LABEL_GAP))
            })
        })
        .count()
}

pub(crate) fn associate(d: &mut Diagram, nodes: &[InNode], routing: c4_model::Routing) {
    let mut labels: Vec<_> = d.edges.iter().map(ink).collect();
    let canvas = Bounds { left: MARGIN, top: MARGIN, right: d.width - MARGIN, bottom: d.height - MARGIN };
    let mut boxes = Vec::new();
    let mut groups = Vec::new();
    for (n, input) in d.nodes.iter().zip(nodes) {
        let r = Rect { x: n.x, y: n.y, w: n.width, h: n.height };
        if let Some(header) = input.header {
            let h = header.place(r);
            boxes.push(bounds(h.band));
            boxes.extend(h.navigation.map(bounds));
            groups.push(bounds(r));
        } else {
            boxes.push(bounds(Rect { w: input.w, h: input.h, ..r }));
        }
    }
    // Reserve each chosen position before considering the next label.
    for i in 0..d.edges.len() {
        let Some(old) = labels[i] else { continue };
        let edge = &d.edges[i];
        let rival = |r, gap| d.edges.iter().enumerate().any(|(j, e)| i != j && near(e, r, gap));
        // Keep clear rows of captions aligned. Reconsider words that
        // lost their line or could plausibly belong to a neighboring one.
        let detached = !near(edge, old, 2.0 * LABEL_GAP);
        let overlaps = |r: Bounds| {
            labels
                .iter()
                .enumerate()
                .any(|(j, l)| i != j && l.is_some_and(|b| b.grown(LABEL_GAP).overlaps(r)))
        };
        let tight = near(edge, old, TEXT_CLEARANCE);
        let keep_alignment = || {
            // An aligned row can spare a little padding, but keep at least
            // two units between the letters and their own stroke.
            if near(edge, old, 2.0) {
                return false;
            }
            d.edges.iter().enumerate().any(|(j, other)| {
                i != j
                    && (edge.source == other.source || edge.target == other.target)
                    && labels[j].is_some_and(|b| {
                        round(b.top) == round(old.top)
                            || round((b.left + b.right) / 2.0) == round((old.left + old.right) / 2.0)
                    })
            })
        };
        // A caption centered between parallel runs can look attached to
        // either one, even if both leave the usual label gap.
        let gap =
            if tight || routing == c4_model::Routing::Ortho { LABEL_GAP + TEXT_CLEARANCE } else { LABEL_GAP };
        if !detached && !rival(old, gap) && !overlaps(old) && (!tight || keep_alignment()) {
            continue;
        }
        // Clipping can leave a caption inside a group its line never
        // enters. Otherwise keep the words on their original side.
        let inside = |g: Bounds| old.within(g) && (!detached || near(edge, g, -LABEL_GAP));
        let clear = |r: Bounds| {
            r.within(canvas)
                && !boxes.iter().any(|b| b.grown(CLEAR_BOX).overlaps(r))
                && groups.iter().all(|&g| {
                    if inside(g) { r.within(g.grown(-LABEL_GAP)) } else { !r.overlaps(g.grown(LABEL_GAP)) }
                })
                && !overlaps(r)
                && !near(edge, r, TEXT_CLEARANCE)
                && near(edge, r, LABEL_GAP + TEXT_CLEARANCE)
                && !rival(r, 2.0 * LABEL_GAP)
        };
        if let Some(r) = closest(edge, old, detached, clear) {
            // Move wrapped lines by the same rounded amount. A half-step
            // offset can otherwise round adjacent baselines in opposite directions.
            let first = edge.labels[0].y;
            let dy = round(first + (r.top - old.top)) - first;
            for l in &mut d.edges[i].labels {
                l.x = round(l.x + (r.left - old.left));
                l.y = round(l.y + dy);
            }
            labels[i] = ink(&d.edges[i]);
        }
    }
}

/// Sample the middle half of each nearly straight cubic. Only use short
/// stretches to recover a detached caption.
fn closest(edge: &Edge, old: Bounds, detached: bool, clear: impl Fn(Bounds) -> bool) -> Option<Bounds> {
    let (hw, hh) = ((old.right - old.left) / 2.0, (old.bottom - old.top) / 2.0);
    // Prefer the centre of the visible route. A short stub or a
    // cluster of rounded corners should not pull the label off centre.
    let legs = || {
        edge.path.windows(4).step_by(3).map(|w| {
            let (dx, dy) = (w[3].x - w[0].x, w[3].y - w[0].y);
            (w, dx, dy, dx.hypot(dy))
        })
    };
    let mut offset = -0.5 * legs().map(|(_, _, _, len)| len).sum::<f64>();
    let mut best = None;
    let mut score = (true, f64::INFINITY);
    let mut consider = |x: f64, y: f64, fallback: bool, distance: f64| {
        let r = Bounds { left: x - hw, top: y - hh, right: x + hw, bottom: y + hh };
        let cost = (fallback, distance + 0.25 * (r.left - old.left).hypot(r.top - old.top));
        if cost < score && clear(r) {
            best = Some(r);
            score = cost;
        }
    };
    for (w, dx, dy, len) in legs() {
        let a = w[0];
        let start = offset;
        offset += len;
        if len < STUB || (!detached && len < 2.0 * STUB) {
            continue;
        }
        let (nx, ny) = (-dy / len, dx / len);
        if w[1..3].iter().any(|p| ((p.x - a.x) * nx + (p.y - a.y) * ny).abs() > TEXT_CLEARANCE) {
            continue;
        }
        // Project the half extents onto the normal so even the nearest
        // corner of a wide label clears a diagonal line.
        let gap = hw * nx.abs() + hh * ny.abs() + LABEL_GAP;
        for t in [0.5, 0.25, 0.75] {
            let distance = (start + t * len).abs();
            for sign in [-1.0, 1.0] {
                let (x, y) = (a.x + t * dx, a.y + t * dy);
                consider(x + sign * gap * nx, y + sign * gap * ny, len < 2.0 * STUB, distance);
                consider(x + sign * (hw + LABEL_GAP), y, true, distance);
                consider(x, y + sign * (hh + LABEL_GAP), true, distance);
            }
        }
    }
    best
}
