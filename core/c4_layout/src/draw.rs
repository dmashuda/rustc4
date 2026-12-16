//! From where things were placed to what is drawn there: each box with
//! its words and icon, each line with its ends and the words beside it,
//! and a sequence's lifelines and frames.

use std::collections::BTreeMap;

use c4_model::{Arrow, ComputedView, Line, ViewEdge, ViewNode};

use crate::diagram::{
    Anchor, Delta, Divider, Edge, Frame, Icon, Label, Lifeline, LineStyle, Mark, Marker, Node, Outline,
    Point, TextRole,
};
use crate::measure::*;
use crate::{graph, sequence, text, theme};

pub(crate) fn line_of(line: Line) -> LineStyle {
    match line {
        Line::Solid => LineStyle::Solid,
        Line::Dashed => LineStyle::Dashed,
        Line::Dotted => LineStyle::Dotted,
        Line::None => LineStyle::Hidden,
    }
}

/// A node's icon, in a square at a place.
fn picture(node: &ViewNode, x: f64, y: f64, side: f64) -> Option<Icon> {
    node.style.icon.as_ref().map(|href| Icon {
        href: href.clone(),
        x: round(x),
        y: round(y),
        width: side,
        height: side,
    })
}

/// What a group says at its top: its title, after its icon.
fn group_title(node: &ViewNode, rect: graph::Rect, swatch: &theme::Swatch) -> (Vec<Label>, Option<Icon>) {
    // A group's icon is before its title.
    let before = group_prefix(node);
    let inset = graph::GROUP_TITLE_INSET;
    let icon = picture(node, rect.x + inset, rect.y + GROUP_BASELINE - 12.5, GROUP_ICON);
    let room = (rect.w - 2.0 * inset - before).max(20.0);
    let title = Label {
        x: rect.x + inset + before,
        y: rect.y + GROUP_BASELINE,
        text: text::fit(&node.title, room, GROUP_TITLE_SIZE, true),
        size: GROUP_TITLE_SIZE,
        bold: true,
        color: swatch.fill.clone(),
        anchor: Anchor::Start,
        role: TextRole::GroupTitle,
    };
    (vec![title], icon)
}

/// Translate measured baselines without repeating any of the spacing rules.
fn labels<'a>(
    block: &TextBlock,
    x: f64,
    top: f64,
    anchor: Anchor,
    color: impl Fn(TextRole) -> &'a str,
) -> Vec<Label> {
    block
        .lines
        .iter()
        .map(|line| Label {
            x: round(x),
            y: round(top + line.baseline),
            text: line.text.clone(),
            size: round(line.size),
            bold: line.role == TextRole::Title,
            color: color(line.role).to_string(),
            anchor,
            role: line.role,
        })
        .collect()
}

/// One box where it was placed, or one group round what is in it.
pub(crate) fn node(
    node: &ViewNode,
    mut rect: graph::Rect,
    sized: Option<&Sized>,
    depth: u32,
    colors: &BTreeMap<String, String>,
) -> Node {
    let mut behind = Vec::new();
    if node.style.multiple && sized.is_some() {
        // The one in front is up and to the left; the other shows past
        // its right and bottom edges.
        rect.w -= STACK;
        rect.h -= STACK;
        behind.push(Point { x: round(rect.x + STACK), y: round(rect.y + STACK) });
    }
    let swatch = theme::element(&node.style.color, colors);
    let (labels, icon) = match sized {
        None => group_title(node, rect, &swatch),
        Some(s) => {
            let words = labels(&s.words, rect.x + s.centre, rect.y + s.top, Anchor::Middle, |role| {
                if role == TextRole::Title { &swatch.text } else { &swatch.text_soft }
            });
            let icon = s.icon.and_then(|i| picture(node, rect.x + i.x, rect.y + i.y, i.w));
            (words, icon)
        }
    };
    let (fill_opacity, stroke) = match sized {
        // A tint, so what is inside stays the subject.
        None => (if node.style.opacity < 1.0 { node.style.opacity } else { 0.07 }, swatch.fill.clone()),
        Some(_) => (1.0, swatch.stroke.clone()),
    };
    Node {
        id: node.id.clone(),
        parent: node.parent.clone(),
        kind: node.kind.clone(),
        title: node.title.clone(),
        shape: node.style.shape,
        group: node.group,
        depth,
        x: round(rect.x),
        y: round(rect.y),
        width: round(rect.w),
        height: round(rect.h),
        fill: swatch.fill,
        stroke,
        fill_opacity,
        border: line_of(node.style.border),
        behind,
        icon,
        labels,
        navigate_to: node.navigate_to.clone(),
        mark: None,
    }
}

/// One line along its route, with its ends and its words.
pub(crate) fn edge(
    edge: &ViewEdge,
    words: &TextBlock,
    route: &graph::Route,
    horizontal: bool,
    colors: &BTreeMap<String, String>,
) -> Edge {
    let color = theme::line(&edge.style.color, colors);
    let mut points = route.points.clone();
    let mut markers = Vec::new();
    if points.len() >= 2 {
        points.reverse();
        markers.extend(end_mark(&mut points, edge.style.tail));
        points.reverse();
        markers.extend(end_mark(&mut points, edge.style.head));
    }
    let labels = route.label.map_or_else(Vec::new, |rect| {
        let (x, anchor) =
            if horizontal { (rect.x + rect.w / 2.0, Anchor::Middle) } else { (rect.x, Anchor::Start) };
        let top = rect.y + (rect.h - words.h) / 2.0;
        let color = theme::line_text(&edge.style.color, colors);
        debug_assert!(words.w <= rect.w.max(rect.h) + 1.0);
        labels(words, x, top, anchor, |_| &color)
    });
    Edge {
        id: edge.id.clone(),
        source: edge.source.clone(),
        target: edge.target.clone(),
        path: edge_path(&points, &labels, words),
        color,
        line: line_of(edge.style.line),
        markers,
        labels,
        title: edge.label.clone(),
        navigate_to: edge.navigate_to.clone(),
        mark: None,
    }
}

/// How to show that something differs from what it was: in the color for
/// how, with what is gone drawn faint.
fn mark(delta: Delta) -> Mark {
    let gone = delta == Delta::Removed;
    Mark {
        delta,
        color: theme::delta(delta).to_string(),
        opacity: if gone { 0.45 } else { 1.0 },
        outline: None,
    }
}

/// How far outside a box the outline that marks it is.
const MARK_GAP: f64 = 5.0;

/// A box that differs has an outline round it in the color for how, a
/// little outside its own edge whatever its shape; dashed if it is gone.
pub(crate) fn mark_node(node: &mut Node, delta: Delta) {
    let mut mark = mark(delta);
    mark.outline = Some(Outline {
        x: round(node.x - MARK_GAP),
        y: round(node.y - MARK_GAP),
        width: round(node.width + 2.0 * MARK_GAP),
        height: round(node.height + 2.0 * MARK_GAP),
        radius: 8.0 + MARK_GAP,
        line: if delta == Delta::Removed { LineStyle::Dashed } else { LineStyle::Solid },
        thickness: 3.0,
    });
    node.mark = Some(mark);
}

/// A line that differs is drawn in the color for how, words and all; one
/// that is gone dashed as well.
pub(crate) fn mark_edge(edge: &mut Edge, delta: Delta) {
    let mark = mark(delta);
    edge.color = mark.color.clone();
    for label in &mut edge.labels {
        label.color = mark.color.clone();
    }
    if delta == Delta::Removed {
        edge.line = LineStyle::Dashed;
    }
    edge.mark = Some(mark);
}

/// What a frame says, at the top of one of its parts.
fn frame_label(x: f64, top: f64, text: String, bold: bool) -> Label {
    Label {
        x: round(x),
        y: baseline(top, sequence::FRAME_HEAD, FRAME_TEXT_SIZE),
        text,
        size: FRAME_TEXT_SIZE,
        bold,
        color: theme::LABEL_GRAY.to_string(),
        anchor: Anchor::Start,
        role: TextRole::EdgeLabel,
    }
}

/// The frame round each block of a sequence's steps.
pub(crate) fn frames(view: &ComputedView, framed: &[sequence::Frame]) -> Vec<Frame> {
    view.fragments
        .iter()
        .zip(framed)
        .map(|(fragment, at)| {
            let graph::Rect { x, y, w, h } = at.rect;
            let tab = tab_width(fragment.kind.name());
            let mut labels = vec![frame_label(x + FRAME_TEXT_PAD, y, fragment.kind.name().to_string(), true)];
            let first = part_text(&fragment.sections[0]);
            if !first.is_empty() {
                labels.push(frame_label(x + tab + FRAME_TEXT_PAD, y, first, false));
            }
            for (section, &top) in fragment.sections[1..].iter().zip(&at.parts) {
                let words = part_text(section);
                if !words.is_empty() {
                    labels.push(frame_label(x + FRAME_TEXT_PAD, top, words, false));
                }
            }
            Frame {
                x: round(x),
                y: round(y),
                width: round(w),
                height: round(h),
                color: theme::LINE_GRAY.to_string(),
                tab_width: tab,
                tab_height: sequence::FRAME_HEAD,
                dividers: at
                    .parts
                    .iter()
                    .map(|&top| Divider {
                        from: Point { x: round(x), y: round(top) },
                        to: Point { x: round(x + w), y: round(top) },
                    })
                    .collect(),
                labels,
            }
        })
        .collect()
}

/// The line down from each of a sequence's participants.
pub(crate) fn lifelines(view: &ComputedView, lines_down: &[sequence::Lifeline]) -> Vec<Lifeline> {
    view.nodes
        .iter()
        .zip(lines_down)
        .map(|(node, line)| Lifeline {
            node: node.id.clone(),
            from: Point { x: round(line.x), y: round(line.top) },
            to: Point { x: round(line.x), y: round(line.bottom) },
            color: theme::LINE_GRAY.to_string(),
            line: LineStyle::Dashed,
        })
        .collect()
}

/// Where the baseline of text of a size is, for it to stand in the middle
/// of a line that starts at `top`.
fn baseline(top: f64, line: f64, size: f64) -> f64 {
    round(top + line / 2.0 + size * 0.35)
}

/// Two decimals: plenty for a pixel, and short in SVG and JSON.
pub(crate) fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The mark at the end of `points`, which is shortened to make room for it.
pub(crate) fn end_mark(points: &mut [(f64, f64)], arrow: Arrow) -> Option<Marker> {
    let n = points.len();
    let (tip, before) = (points[n - 1], points[n - 2]);
    let (dx, dy) = (tip.0 - before.0, tip.1 - before.1);
    let len = (dx * dx + dy * dy).sqrt();
    if arrow == Arrow::None || len < 0.01 {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    // A point `along` back from the tip and `across` to the side.
    let at = |along: f64, across: f64| Point {
        x: round(tip.0 - ux * along - uy * across),
        y: round(tip.1 - uy * along + ux * across),
    };
    let (marker, cut): (Marker, f64) = match arrow {
        Arrow::None => unreachable!(),
        Arrow::Normal | Arrow::ONormal => (
            Marker {
                points: vec![at(0.0, 0.0), at(10.0, 4.5), at(10.0, -4.5)],
                radius: 0.0,
                filled: arrow == Arrow::Normal,
                closed: true,
            },
            9.0,
        ),
        Arrow::Open => (
            Marker {
                points: vec![at(9.0, 5.0), at(0.0, 0.0), at(9.0, -5.0)],
                radius: 0.0,
                filled: false,
                closed: false,
            },
            0.5,
        ),
        Arrow::Diamond | Arrow::ODiamond => (
            Marker {
                points: vec![at(0.0, 0.0), at(6.5, 4.5), at(13.0, 0.0), at(6.5, -4.5)],
                radius: 0.0,
                filled: arrow == Arrow::Diamond,
                closed: true,
            },
            12.5,
        ),
        // A filled head with a notch in its back.
        Arrow::Vee => (
            Marker {
                points: vec![at(0.0, 0.0), at(11.0, 5.0), at(7.0, 0.0), at(11.0, -5.0)],
                radius: 0.0,
                filled: true,
                closed: true,
            },
            6.5,
        ),
        // A crow's foot: from a point back along the line, out to either
        // side of where it ends. The line itself is the middle toe.
        Arrow::Crow => (
            Marker {
                points: vec![at(0.0, 6.0), at(11.0, 0.0), at(0.0, -6.0)],
                radius: 0.0,
                filled: false,
                closed: false,
            },
            0.0,
        ),
        Arrow::Dot | Arrow::ODot => (
            Marker { points: vec![at(4.5, 0.0)], radius: 4.5, filled: arrow == Arrow::Dot, closed: true },
            8.5,
        ),
    };
    // The line stops at the back of the mark, not at its tip.
    let cut = cut.min(len * 0.9);
    points[n - 1] = (tip.0 - ux * cut, tip.1 - uy * cut);
    Some(marker)
}

/// A cubic lies in the convex hull of its controls. Discard pieces whose
/// bounding box misses the obstacle and subdivide the rest. This catches
/// a thin title even when the curve spans hundreds of pixels.
fn hits([a, b, c, d]: [Point; 4], rect: [f64; 4], depth: usize) -> bool {
    let [l, t, r, bottom] = rect;
    let pts = [a, b, c, d];
    if pts.iter().all(|p| p.x <= l)
        || pts.iter().all(|p| p.x >= r)
        || pts.iter().all(|p| p.y <= t)
        || pts.iter().all(|p| p.y >= bottom)
    {
        return false;
    }
    if depth == 0 || (l < a.x && a.x < r && t < a.y && a.y < bottom) {
        return true;
    }
    let mid = |p: Point, q: Point| Point { x: (p.x + q.x) / 2.0, y: (p.y + q.y) / 2.0 };
    let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
    let (abc, bcd) = (mid(ab, bc), mid(bc, cd));
    let m = mid(abc, bcd);
    hits([a, ab, abc, m], rect, depth - 1) || hits([m, bcd, cd, d], rect, depth - 1)
}

/// Check every cubic in the finished path. Fourteen subdivisions give
/// subpixel accuracy even for a curve spanning several thousand pixels.
pub(crate) fn path_hits(path: &[Point], rect: [f64; 4]) -> bool {
    path.windows(4).step_by(3).any(|p| hits([p[0], p[1], p[2], p[3]], rect, 14))
}

/// A straight leg can clear its label while the rounded corner cuts
/// into it. Halving the distance between controls tightens those turns
/// without moving the ports, the label or the arrowheads.
fn edge_path(points: &[(f64, f64)], labels: &[Label], words: &TextBlock) -> Vec<Point> {
    let path = smooth(points);
    let overlaps = labels.iter().zip(&words.lines).any(|(label, line)| {
        let left = match label.anchor {
            Anchor::Start => label.x,
            Anchor::Middle => label.x - line.width / 2.0,
        };
        let rect = [left, label.y - label.size, left + line.width, label.y + label.size * 0.25];
        path_hits(&path, rect)
    });
    if !overlaps {
        return path;
    }
    let mut tight = Vec::with_capacity(2 * points.len());
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        tight.push(a);
        tight.push(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
    }
    tight.extend(points.last());
    smooth(&tight)
}

/// A smooth curve past the corners: a uniform B-spline, as cubic Béziers.
/// It starts and ends exactly on the first and last corner, leaving and
/// arriving along the first and last stretch.
pub(crate) fn smooth(corners: &[(f64, f64)]) -> Vec<Point> {
    let Some((&first, &last)) = corners.first().zip(corners.last()) else { return Vec::new() };
    let mut p = vec![first, first];
    p.extend_from_slice(corners);
    p.extend([last, last]);
    let point = |x: f64, y: f64| Point { x: round(x), y: round(y) };
    let mut out = vec![point(first.0, first.1)];
    for w in p.windows(4) {
        let (a, b, c) = (w[1], w[2], w[3]);
        out.push(point((2.0 * a.0 + b.0) / 3.0, (2.0 * a.1 + b.1) / 3.0));
        out.push(point((a.0 + 2.0 * b.0) / 3.0, (a.1 + 2.0 * b.1) / 3.0));
        out.push(point((a.0 + 4.0 * b.0 + c.0) / 6.0, (a.1 + 4.0 * b.1 + c.1) / 6.0));
    }
    out
}

#[cfg(test)]
#[path = "../tests/draw.rs"]
mod tests;
