//! From where things were placed to what is drawn there: each box with
//! its words and icon, each line with its ends and the words beside it,
//! and a sequence's lifelines and frames.

use std::collections::BTreeMap;

use c4_model::{Arrow, ComputedView, IconPosition, Line, ViewEdge, ViewNode};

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
    let before = if node.style.icon.is_some() { GROUP_ICON + GROUP_ICON_GAP } else { 0.0 };
    let inset = graph::GROUP_TITLE_INSET;
    let icon = picture(node, rect.x + inset, rect.y + 27.0 - 12.5, GROUP_ICON);
    let room = (rect.w - 2.0 * inset - before).max(20.0);
    let title = Label {
        x: rect.x + inset + before,
        y: rect.y + 27.0,
        text: text::fit(&node.title, room, GROUP_TITLE_SIZE, true),
        size: GROUP_TITLE_SIZE,
        bold: true,
        color: swatch.fill.clone(),
        anchor: Anchor::Start,
        role: TextRole::GroupTitle,
    };
    (vec![title], icon)
}

/// What a box says, a line under a line, and its icon beside or over them.
fn box_words(
    node: &ViewNode,
    rect: graph::Rect,
    s: &Sized,
    swatch: &theme::Swatch,
) -> (Vec<Label>, Option<Icon>) {
    let mut labels = Vec::new();
    let mut icon = None;
    // The middle of what the shape leaves for words, and the
    // words and icon together in the middle of that.
    let mid_x = rect.x + s.inset[0] + (rect.w - s.inset[0] - s.inset[1]) / 2.0;
    let mid_y = rect.y + s.inset[2] + (rect.h - s.inset[2] - s.inset[3]) / 2.0;
    let (left, above) = (mid_x - s.content_w / 2.0, mid_y - s.content_h / 2.0);
    let (mut cx, mut top) = (mid_x, mid_y - s.text_h / 2.0);
    if s.icon > 0.0 {
        let beside = s.icon + ICON_GAP;
        match node.style.icon_position {
            IconPosition::Left => {
                icon = picture(node, left, mid_y - s.icon / 2.0, s.icon);
                cx = left + beside + s.text_w / 2.0;
            }
            IconPosition::Right => {
                icon = picture(node, left + s.text_w + ICON_GAP, mid_y - s.icon / 2.0, s.icon);
                cx = left + s.text_w / 2.0;
            }
            IconPosition::Top => {
                icon = picture(node, mid_x - s.icon / 2.0, above, s.icon);
                top = above + beside;
            }
            IconPosition::Bottom => {
                icon = picture(node, mid_x - s.icon / 2.0, above + s.text_h + ICON_GAP, s.icon);
                top = above;
            }
        }
    }
    // (gap above, text, size, line height, bold, color, role)
    let mut lines: Vec<(f64, &str, f64, f64, bool, &str, TextRole)> = Vec::new();
    let m = s.scale;
    for t in &s.title {
        lines.push((0.0, t, TITLE_SIZE * m, TITLE_LINE * m, true, &swatch.text, TextRole::Title));
    }
    if !s.technology.is_empty() {
        lines.push((
            2.0,
            &s.technology,
            TECH_SIZE * m,
            TECH_LINE * m,
            false,
            &swatch.text_soft,
            TextRole::Technology,
        ));
    }
    for (k, t) in s.description.iter().enumerate() {
        let gap = if k == 0 { 6.0 } else { 0.0 };
        lines.push((gap, t, DESC_SIZE * m, DESC_LINE * m, false, &swatch.text_soft, TextRole::Description));
    }
    for (gap, text, size, line_h, bold, color, role) in lines {
        top += gap;
        labels.push(Label {
            x: round(cx),
            y: baseline(top, line_h, size),
            text: text.to_string(),
            size: round(size),
            bold,
            color: color.to_string(),
            anchor: Anchor::Middle,
            role,
        });
        top += line_h;
    }
    (labels, icon)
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
        Some(s) => box_words(node, rect, s, &swatch),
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
    words: &EdgeText,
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
    let mut labels = Vec::new();
    if let Some(rect) = route.label {
        // Beside a line going down, starting at the line; under a line
        // going across, centered on its box.
        let (x, anchor) =
            if horizontal { (rect.x + rect.w / 2.0, Anchor::Middle) } else { (rect.x, Anchor::Start) };
        let mut top = rect.y + (rect.h - words.h) / 2.0;
        let label_color = theme::line_text(&edge.style.color, colors);
        for line in &words.lines {
            labels.push(Label {
                x: round(x),
                y: baseline(top, EDGE_LABEL_LINE, EDGE_LABEL_SIZE),
                text: line.clone(),
                size: EDGE_LABEL_SIZE,
                bold: false,
                color: label_color.clone(),
                anchor,
                role: TextRole::EdgeLabel,
            });
            top += EDGE_LABEL_LINE;
        }
        if !words.technology.is_empty() {
            labels.push(Label {
                x: round(x),
                y: baseline(top, EDGE_LABEL_LINE, EDGE_TECH_SIZE),
                text: words.technology.clone(),
                size: EDGE_TECH_SIZE,
                bold: false,
                color: label_color.clone(),
                anchor,
                role: TextRole::EdgeLabel,
            });
        }
        debug_assert!(words.w <= rect.w.max(rect.h) + 1.0);
    }
    Edge {
        id: edge.id.clone(),
        source: edge.source.clone(),
        target: edge.target.clone(),
        path: smooth(&points),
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

/// Two decimals: plenty for a pixel, and short in SVG and JSON.
/// Where the baseline of text of a size is, for it to stand in the middle
/// of a line that starts at `top`.
fn baseline(top: f64, line: f64, size: f64) -> f64 {
    round(top + line / 2.0 + size * 0.35)
}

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
