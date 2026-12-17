//! From where things were placed to what is drawn there: each box with
//! its words and icon, each line with its ends and the words beside it,
//! and a sequence's lifelines and frames.

use std::collections::BTreeMap;

use c4_model::{ComputedView, Line, ViewEdge, ViewNode};

use crate::diagram::{
    Anchor, Delta, Divider, Edge, Frame, Icon, Label, Lifeline, LineStyle, Mark, Node, Outline, Point,
    TextRole,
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
fn group_title(node: &ViewNode, header: PlacedHeader, swatch: &theme::Swatch) -> (Vec<Label>, Option<Icon>) {
    let i = header.icon;
    let icon = picture(node, i.x, i.y, i.w);
    let title = Label {
        x: header.x,
        y: header.baseline,
        text: text::fit(&node.title, header.room, GROUP_TITLE_SIZE, true),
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
    sized: &Measured,
    depth: u32,
    colors: &BTreeMap<String, String>,
) -> Node {
    let mut behind = Vec::new();
    let swatch = theme::element(&node.style.color, colors);
    let (labels, icon, fill_opacity, stroke) = match sized {
        Measured::Group(header) => {
            let (labels, icon) = group_title(node, header.place(rect), &swatch);
            // A tint, so what is inside stays the subject.
            let tint = if node.style.opacity < 1.0 { node.style.opacity } else { 0.07 };
            (labels, icon, tint, swatch.fill.clone())
        }
        Measured::Box(s) => {
            if node.style.multiple {
                // The rear copy extends past the right and bottom edges.
                rect.w -= STACK;
                rect.h -= STACK;
                behind.push(Point { x: round(rect.x + STACK), y: round(rect.y + STACK) });
            }
            let words = labels(&s.words, rect.x + s.centre, rect.y + s.top, Anchor::Middle, |role| {
                if role == TextRole::Title { &swatch.text } else { &swatch.text_soft }
            });
            let icon = s.icon.and_then(|i| picture(node, rect.x + i.x, rect.y + i.y, i.w));
            (words, icon, 1.0, swatch.stroke)
        }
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

/// Place the text before the curve is checked against its ink.
pub(crate) fn edge_labels(
    words: &TextBlock,
    rect: Option<graph::Rect>,
    horizontal: bool,
    color: &str,
) -> Vec<Label> {
    rect.map_or_else(Vec::new, |rect| {
        let (x, anchor) =
            if horizontal { (rect.x + rect.w / 2.0, Anchor::Middle) } else { (rect.x, Anchor::Start) };
        let top = rect.y + (rect.h - words.h) / 2.0;
        debug_assert!(words.w <= rect.w.max(rect.h) + 1.0);
        labels(words, x, top, anchor, |_| color)
    })
}

pub(crate) fn edge(
    edge: &ViewEdge,
    stroke: graph::stroke::Stroke,
    labels: Vec<Label>,
    colors: &BTreeMap<String, String>,
) -> Edge {
    Edge {
        id: edge.id.clone(),
        source: edge.source.clone(),
        target: edge.target.clone(),
        path: stroke.path,
        color: theme::line(&edge.style.color, colors),
        line: line_of(edge.style.line),
        markers: stroke.markers,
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

#[cfg(test)]
#[path = "../tests/draw.rs"]
mod tests;
