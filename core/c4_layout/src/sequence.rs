//! A dynamic view as a sequence: who takes part across the top, a line
//! down from each, and the steps one under another in the order they
//! happen.

use crate::graph::{InEdge, InNode, Output, Rect, Route};

const MARGIN: f64 = 24.0;
/// Between two neighbours' boxes, at least.
const GAP: f64 = 48.0;
/// From the boxes down to the first step, and after the last.
const LEAD: f64 = 30.0;
/// Between one step's line and the next step's words.
const STEP_GAP: f64 = 22.0;
/// Words sit this far above their line, and stay this clear of the lines
/// down at either end.
const LABEL_GAP: f64 = 6.0;
const LABEL_PAD: f64 = 18.0;
/// A step one takes alone: how far its loop reaches out, and how tall it
/// is at the least.
const LOOP_W: f64 = 30.0;
const LOOP_H: f64 = 22.0;

/// Above a frame, and from its last step to its lower edge.
const FRAME_LEAD: f64 = 14.0;
const FRAME_TAIL: f64 = 12.0;
/// The strip at the top of a frame that says what it is, and the one
/// under the line that starts a further part of it.
pub(crate) const FRAME_HEAD: f64 = 20.0;
/// How much of the gap before a step that strip may take.
const HEAD_OVER: f64 = 10.0;
/// From the outermost line down in a frame to the frame's side, and how
/// much further out a frame is for each one inside it.
const FRAME_PAD: f64 = 18.0;
const FRAME_STEP: f64 = 10.0;

/// A block of steps to draw a frame around.
pub(crate) struct InFrame {
    /// How many frames it is inside.
    pub depth: usize,
    /// Its steps: from this edge up to, not including, `end`.
    pub first: usize,
    pub end: usize,
    pub tab: &'static str,
    pub tab_width: f64,
    /// Minimum width across all sections, including the tab.
    pub width: f64,
    /// First step, horizontal offset and fitted label of each section, including the first.
    pub parts: Vec<(usize, f64, String)>,
}

/// Where a frame is, and the y of the line over each further part.
pub(crate) struct Frame {
    pub text: InFrame,
    pub rect: Rect,
    pub parts: Vec<f64>,
}

/// Where each participant's line runs: its x, and from which y to which.
pub(crate) struct Lifeline {
    pub x: f64,
    pub top: f64,
    pub bottom: f64,
}

/// The room a loop takes beside the line down it is on, with its words.
fn looped(e: &InEdge) -> f64 {
    LOOP_W + LABEL_GAP + e.label_w + LABEL_PAD
}

/// Where each participant's line down is, across.
fn middles(nodes: &[InNode], edges: &[InEdge]) -> Vec<f64> {
    // Each one's middle: far enough from its neighbour for both boxes...
    let mut middle: Vec<f64> = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        middle.push(match i {
            0 => MARGIN + node.w / 2.0,
            _ => middle[i - 1] + (nodes[i - 1].w + node.w) / 2.0 + GAP,
        });
    }
    // ...and for the words of every step between the two, nearest first.
    // A loop's words are beside it, before the next one's line down (or
    // the edge of the drawing, after the last).
    let mut by_span: Vec<(usize, usize, f64)> = edges
        .iter()
        .filter(|e| e.source != e.target || e.source + 1 < nodes.len())
        .map(|e| match e.source == e.target {
            true => (e.source, e.source + 1, looped(e)),
            false => (e.source.min(e.target), e.source.max(e.target), e.label_w + 2.0 * LABEL_PAD),
        })
        .collect();
    by_span.sort_by_key(|&(lo, hi, _)| hi - lo);
    for (lo, hi, room) in by_span {
        let short = room - (middle[hi] - middle[lo]);
        if short > 0.0 {
            middle[hi..].iter_mut().for_each(|x| *x += short);
        }
    }
    middle
}

/// The left and right of each frame.
fn sides(frames: &[InFrame], edges: &[InEdge], middle: &[f64]) -> Vec<(f64, f64)> {
    // A frame goes round the lines down its steps touch, a little further
    // out for each frame inside it, and round the words at its top.
    let mut sides: Vec<(f64, f64)> = vec![(0.0, 0.0); frames.len()];
    for (f, frame) in frames.iter().enumerate().rev() {
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for edge in &edges[frame.first.min(edges.len())..frame.end.min(edges.len())] {
            let (a, b) = (middle[edge.source], middle[edge.target]);
            lo = lo.min(a).min(b);
            hi = hi.max(a).max(b);
            if edge.source == edge.target {
                hi = hi.max(a + looped(edge) - LABEL_PAD);
            }
        }
        // Those inside it were placed first.
        let inside = |g: &&usize| {
            frames[**g].depth > frame.depth
                && frames[**g].first >= frame.first
                && frames[**g].end <= frame.end
        };
        let within: Vec<usize> = (f + 1..frames.len()).collect();
        let levels = within.iter().filter(inside).map(|&g| frames[g].depth - frame.depth).max().unwrap_or(0);
        let pad = FRAME_PAD + FRAME_STEP * levels as f64;
        let left = (lo - pad).max(MARGIN / 4.0);
        let mut right = (hi + pad).max(left + frame.width);
        for &g in within.iter().filter(inside) {
            right = right.max(sides[g].1 + FRAME_STEP);
        }
        sides[f] = (left, right);
    }
    sides
}

/// `nodes` are the participants, left to right; `edges` the steps, in order.
/// `frames` are the blocks the steps are in, each before those inside it.
pub(crate) fn layout(
    nodes: &[InNode],
    edges: &[InEdge],
    frames: Vec<InFrame>,
) -> (Output, Vec<Lifeline>, Vec<Frame>) {
    let middle = middles(nodes, edges);
    let beyond = edges
        .iter()
        .filter(|e| e.source == e.target && e.source + 1 == nodes.len())
        .map(|e| middle[e.source] + looped(e) - LABEL_PAD)
        .fold(0.0, f64::max);

    // Boxes stand on one line, so every line down starts level.
    let tallest = nodes.iter().map(|n| n.h).fold(0.0, f64::max);
    let floor = MARGIN + tallest;
    let rects: Vec<Rect> = nodes
        .iter()
        .zip(&middle)
        .map(|(n, &x)| Rect { x: x - n.w / 2.0, y: floor - n.h, w: n.w, h: n.h })
        .collect();

    let mut y = floor + LEAD - STEP_GAP;
    let mut routes = Vec::with_capacity(edges.len());
    let mut tops = vec![0.0; frames.len()];
    let mut bottoms = vec![0.0; frames.len()];
    let mut parts: Vec<Vec<f64>> = vec![Vec::new(); frames.len()];
    for (i, edge) in edges.iter().enumerate() {
        // The frames that open before this step, outermost first, and
        // the further parts that start with it.
        for (f, frame) in frames.iter().enumerate() {
            if frame.parts.iter().any(|&(first, ..)| first == i) {
                y += FRAME_LEAD;
                if frame.first == i {
                    tops[f] = y;
                } else {
                    parts[f].push(y);
                }
                y += FRAME_HEAD - HEAD_OVER;
            }
        }
        // Those that close after it, innermost first.
        let close = |y: &mut f64, bottoms: &mut Vec<f64>| {
            for (f, frame) in frames.iter().enumerate().rev() {
                if frame.end == i + 1 {
                    *y += FRAME_TAIL;
                    bottoms[f] = *y;
                }
            }
        };
        if edge.source == edge.target {
            // Out to the side, down, and back: its words beside it.
            let x = middle[edge.source];
            let top = y + STEP_GAP + LABEL_GAP;
            let h = edge.label_h.max(LOOP_H);
            let label = (edge.label_w > 0.0).then(|| Rect {
                x: x + LOOP_W + LABEL_GAP,
                y: top + (h - edge.label_h) / 2.0,
                w: edge.label_w,
                h: edge.label_h,
            });
            let points = vec![(x, top), (x + LOOP_W, top), (x + LOOP_W, top + h), (x, top + h)];
            routes.push(Route { points, label });
            y = top + h;
            close(&mut y, &mut bottoms);
            continue;
        }
        y += STEP_GAP + edge.label_h + LABEL_GAP;
        let (from, to) = (middle[edge.source], middle[edge.target]);
        let label = (edge.label_w > 0.0).then(|| Rect {
            x: (from + to) / 2.0 - edge.label_w / 2.0,
            y: y - LABEL_GAP - edge.label_h,
            w: edge.label_w,
            h: edge.label_h,
        });
        routes.push(Route { points: vec![(from, y), (to, y)], label });
        close(&mut y, &mut bottoms);
    }
    let bottom = y + LEAD;

    let sides = sides(&frames, edges, &middle);
    let mut placed: Vec<Frame> = Vec::with_capacity(frames.len());
    for (f, (text, parts)) in frames.into_iter().zip(parts).enumerate() {
        let (left, right) = sides[f];
        placed.push(Frame {
            rect: Rect { x: left, y: tops[f], w: right - left, h: bottoms[f] - tops[f] },
            text,
            parts,
        });
    }
    let beyond = sides.iter().map(|s| s.1).fold(beyond, f64::max);

    let lifelines = middle.iter().map(|&x| Lifeline { x, top: floor, bottom }).collect();
    let width = rects.last().map_or(0.0, |r| r.x + r.w).max(beyond) + MARGIN;
    (Output { nodes: rects, edges: routes, width, height: bottom + MARGIN }, lifelines, placed)
}
