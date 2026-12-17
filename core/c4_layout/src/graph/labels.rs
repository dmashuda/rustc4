//! Refine crowded captions against the finished curves. Moving the words
//! here cannot affect routing, corner smoothing or the canvas.
use super::{Bounds, CLEAR_BOX, InNode, LABEL_GAP, MARGIN, Rect, STUB, TEXT_CLEARANCE, stroke::path_hits};
use crate::{Diagram, Edge, draw::round};

fn bounds(r: Rect) -> Bounds {
    Bounds { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

fn ink(edge: &Edge) -> Option<Bounds> {
    edge.labels
        .iter()
        .map(|l| {
            let [left, top, right, bottom] = l.ink(crate::text::width(&l.text, l.size, l.bold));
            Bounds { left, top, right, bottom }
        })
        .reduce(|a, b| Bounds {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })
}

/// A curve stays among its controls: what all of a line's controls are
/// clear of, the line is clear of.
fn reach(edge: &Edge) -> Bounds {
    let controls: Vec<(f64, f64)> = edge.path.iter().map(|p| (p.x, p.y)).collect();
    Bounds::around(&controls)
}

/// Whether a line, all of it within `reach`, comes within `gap` of `r`.
/// Most lines of a large drawing are nowhere near the words asked about,
/// and are not gone through curve by curve to find that out.
fn near(edge: &Edge, reach: Bounds, r: Bounds, gap: f64) -> bool {
    let b = r.grown(gap);
    reach.overlaps(b) && path_hits(&edge.path, [b.left, b.top, b.right, b.bottom])
}

pub(crate) fn associate(d: &mut Diagram, nodes: &[InNode]) {
    let mut labels: Vec<_> = d.edges.iter().map(ink).collect();
    let reaches: Vec<Bounds> = d.edges.iter().map(reach).collect();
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
        let own = reaches[i];
        let rival = |r, gap| {
            d.edges.iter().zip(&reaches).enumerate().any(|(j, (e, &reach))| i != j && near(e, reach, r, gap))
        };
        // Leave an existing row of captions alone unless a rival invades
        // the usual label gap, or the words are squeezed against both lines.
        let crowded =
            if near(edge, own, old, TEXT_CLEARANCE) { LABEL_GAP + TEXT_CLEARANCE } else { LABEL_GAP };
        if !rival(old, crowded) {
            continue;
        }
        let clear = |&r: &Bounds| {
            r.within(canvas)
                && !boxes.iter().any(|b| b.grown(CLEAR_BOX).overlaps(r))
                && groups.iter().all(|&g| {
                    if old.within(g) {
                        r.within(g.grown(-LABEL_GAP))
                    } else {
                        !r.overlaps(g.grown(LABEL_GAP))
                    }
                })
                && !labels
                    .iter()
                    .enumerate()
                    .any(|(j, l)| i != j && l.is_some_and(|b| b.grown(LABEL_GAP).overlaps(r)))
                && !near(edge, own, r, TEXT_CLEARANCE)
                && near(edge, own, r, LABEL_GAP + TEXT_CLEARANCE)
                && !rival(r, 2.0 * LABEL_GAP)
        };
        let distance = |r: &Bounds| (r.left - old.left).hypot(r.top - old.top);
        if let Some(r) =
            candidates(edge, old).into_iter().filter(clear).min_by(|a, b| distance(a).total_cmp(&distance(b)))
        {
            labels[i] = Some(r);
            for l in &mut d.edges[i].labels {
                l.x = round(l.x + (r.left - old.left));
                l.y = round(l.y + (r.top - old.top));
            }
        }
    }
}

/// Sample both sides of the middle half of each long, nearly straight
/// cubic. Its controls bound how far the curve can stray from the chord.
fn candidates(edge: &Edge, old: Bounds) -> Vec<Bounds> {
    let (hw, hh) = ((old.right - old.left) / 2.0, (old.bottom - old.top) / 2.0);
    let mut slots = Vec::new();
    for w in edge.path.windows(4).step_by(3) {
        let (a, b) = (w[0], w[3]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = dx.hypot(dy);
        if len < 2.0 * STUB {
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
            for sign in [-1.0, 1.0] {
                let left = a.x + t * dx + sign * gap * nx - hw;
                let top = a.y + t * dy + sign * gap * ny - hh;
                let r = Bounds { left, top, right: left + 2.0 * hw, bottom: top + 2.0 * hh };
                slots.push(r);
            }
        }
    }
    slots
}

#[cfg(test)]
#[path = "../../tests/graph/labels.rs"]
mod tests;
