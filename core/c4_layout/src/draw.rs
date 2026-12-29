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
        text: text::fit(&node.title, header.room, header.font, true),
        size: header.font,
        bold: true,
        color: theme::heading(&swatch.stroke).to_owned(),
        neutral: false,
        anchor: Anchor::Start,
        role: TextRole::GroupTitle,
    };
    (vec![title], icon)
}

/// Translate measured baselines without repeating any of the spacing rules.
pub(crate) fn labels<'a>(
    block: &TextBlock,
    x: f64,
    top: f64,
    anchor: Anchor,
    color: impl Fn(TextRole) -> &'a str,
) -> impl Iterator<Item = Label> {
    block.lines.iter().map(move |line| Label {
        x: round(x),
        y: round(top + line.baseline),
        text: line.text.clone(),
        size: round(line.size),
        bold: line.role == TextRole::Title,
        color: color(line.role).to_string(),
        neutral: false,
        anchor,
        role: line.role,
    })
}

/// One box where it was placed, or one group round what is in it.
pub(crate) fn node(
    node: &ViewNode,
    mut rect: graph::Rect,
    sized: &Measured,
    depth: u32,
    colors: &BTreeMap<String, String>,
) -> Node {
    let stack = match sized {
        Measured::Group(header) => header.stack,
        Measured::Box(s) => s.stack,
    };
    let mut behind = Vec::new();
    if stack > 0.0 {
        behind.push(Point { x: round(rect.x + stack), y: round(rect.y + stack) });
    }
    let swatch = theme::element(&node.style.color, colors);
    let (labels, mut icon, fill_opacity, stroke) = match sized {
        Measured::Group(header) => {
            let (labels, icon) = group_title(node, header.place(rect), &swatch);
            rect.w -= header.stack;
            rect.h -= header.stack;
            // A tint, so what is inside stays the subject.
            let tint = node.style.opacity.unwrap_or(if depth == 0 { 0.08 } else { 0.05 });
            (labels, icon, tint * swatch.opacity, theme::paint(&node.style.color, colors))
        }
        Measured::Box(s) => {
            (rect.w, rect.h) = (s.w, s.h);
            // Side icons and their text form two columns. Keep the whole
            // block centered, with a shared leading edge for its lines.
            let centre = rect.x + s.centre;
            let (x, anchor) = if s.side_icon {
                (centre - s.words.w / 2.0, Anchor::Start)
            } else {
                (centre, Anchor::Middle)
            };
            let words = labels(&s.words, x, rect.y + s.top, anchor, |role| {
                if role == TextRole::Technology { &swatch.text_soft } else { &swatch.text }
            });
            let icon = s.icon.and_then(|i| picture(node, rect.x + i.x, rect.y + i.y, i.w));
            (words.collect(), icon, swatch.opacity, swatch.stroke)
        }
    };
    if let (Some(image), Some(color)) = (&mut icon, &node.style.icon_color)
        && let Some(href) = c4_model::tinted_svg(&image.href, &theme::paint(color, colors))
    {
        image.href = href;
    }
    Node {
        id: node.id.clone(),
        parent: node.parent.clone(),
        kind: node.kind.clone(),
        title: node.title.clone(),
        notes: node.notes.clone(),
        shape: node.style.shape,
        group: node.group,
        depth,
        x: round(rect.x),
        y: round(rect.y),
        width: round(rect.w),
        height: round(rect.h),
        fill: swatch.fill,
        stroke,
        fill_opacity: theme::opacity(fill_opacity),
        border: line_of(node.style.border),
        behind,
        icon,
        labels,
        navigate_to: node.navigate_to.clone(),
        navigation_color: None,
        mark: None,
    }
}

/// Place the text before the curve is checked against its ink.
pub(crate) fn edge_labels(
    words: &TextBlock,
    rect: Option<graph::Rect>,
    horizontal: bool,
    fill: &str,
) -> Vec<Label> {
    rect.map_or_else(Vec::new, |rect| {
        let (x, anchor) =
            if horizontal { (rect.x + rect.w / 2.0, Anchor::Middle) } else { (rect.x, Anchor::Start) };
        let top = rect.y + (rect.h - words.h) / 2.0;
        debug_assert!(words.w <= rect.w.max(rect.h) + 1.0);
        let ink = theme::caption_ink(fill);
        labels(words, x, top, anchor, |_| ink).collect()
    })
}

pub(crate) fn edge(
    edge: &ViewEdge,
    stroke: graph::stroke::Stroke,
    labels: Vec<Label>,
    fill: String,
    colors: &BTreeMap<String, String>,
) -> Edge {
    Edge {
        id: edge.id.clone(),
        source: edge.source.clone(),
        target: edge.target.clone(),
        deployed_ends: edge
            .deployed_ends
            .iter()
            .map(|(source, target)| crate::DeployedEnds { source: source.clone(), target: target.clone() })
            .collect(),
        path: stroke.path,
        color: theme::line(&edge.style.color, colors),
        line: line_of(edge.style.line),
        markers: stroke.markers,
        caption_fill: (!labels.is_empty()).then_some(fill),
        labels,
        title: edge.label.clone(),
        description: edge.description.to_string(),
        notes: edge.notes.to_string(),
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
    if let Some(fill) = &mut edge.caption_fill {
        fill.clone_from(&mark.color);
        let ink = theme::caption_ink(fill);
        for label in &mut edge.labels {
            ink.clone_into(&mut label.color);
            label.neutral = false;
        }
    }
    if delta == Delta::Removed {
        edge.line = LineStyle::Dashed;
    }
    edge.mark = Some(mark);
}

/// A left-aligned caption in a sequence frame or legend.
pub(crate) fn caption(x: f64, y: f64, text: String, size: f64, bold: bool, role: TextRole) -> Label {
    Label {
        x: round(x),
        y: round(y),
        text,
        size,
        bold,
        color: theme::LABEL_GRAY.to_string(),
        neutral: false,
        anchor: Anchor::Start,
        role,
    }
}

pub(crate) fn frames(framed: Vec<sequence::Frame>) -> Vec<Frame> {
    framed
        .into_iter()
        .map(|at| {
            let frame = at.text;
            let graph::Rect { x, y, w, h } = at.rect;
            let label = |offset, top, text, bold| {
                let x = x + offset + FRAME_TEXT_PAD;
                let y = baseline(top, sequence::FRAME_HEAD, FRAME_TEXT_SIZE);
                caption(x, y, text, FRAME_TEXT_SIZE, bold, TextRole::EdgeLabel)
            };
            let mut labels = vec![label(0.0, y, frame.tab.into(), true)];
            let tops = std::iter::once(y).chain(at.parts.iter().copied());
            for ((_, offset, words), top) in frame.parts.into_iter().zip(tops) {
                if !words.is_empty() {
                    labels.push(label(offset, top, words, false));
                }
            }
            Frame {
                x: round(x),
                y: round(y),
                width: round(w),
                height: round(h),
                color: theme::LINE_GRAY.to_string(),
                tab_width: frame.tab_width,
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
        .filter(|n| !n.group)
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
pub(crate) fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
#[path = "../tests/draw.rs"]
mod tests;
