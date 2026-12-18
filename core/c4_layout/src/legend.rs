//! The legend: a sample of each look that has a `notation`, with what it
//! says, over the drawing.

use std::collections::BTreeMap;

use c4_model::{ComputedView, ViewNode};

use crate::diagram::{Anchor, Diagram, Edge, Legend, Node, TextRole};
use crate::draw::{line_of, round};
use crate::graph::stroke::finish;
use crate::measure::{GROUP_TITLE_SIZE, TextBlock};
use crate::{draw, text, theme};

/// From the edge of the drawing to the legend's frame.
pub(crate) const LEGEND_MARGIN: f64 = 24.0;
/// Inside the frame.
pub(crate) const LEGEND_PAD: f64 = 10.0;
pub(crate) const LEGEND_TITLE: f64 = 20.0;
/// A sample: big enough for every shape to be itself.
pub(crate) const SAMPLE_W: f64 = 48.0;
pub(crate) const SAMPLE_H: f64 = 32.0;
pub(crate) const SAMPLE_GAP: f64 = 8.0;
const TEXT_MAX: f64 = 170.0;
const TEXT_SIZE: f64 = 12.5;
const TEXT_LINE: f64 = 16.5;
/// Between one entry and the next, across and down.
pub(crate) const ENTRY_GAP_X: f64 = 16.0;
pub(crate) const ENTRY_GAP_Y: f64 = 8.0;
/// The most entries in a row, however wide the drawing.
pub(crate) const LEGEND_COLUMNS: usize = 5;

/// What a legend shows a sample of.
enum Sample<'a> {
    Node(&'a ViewNode),
    Edge(&'a c4_model::ViewEdge),
}

/// One entry for each different look that has a `notation`, with what it
/// says: boxes first, in the order they first appear.
fn entries(view: &ComputedView) -> Vec<(Sample<'_>, &str)> {
    let mut entries: Vec<(Sample, &str)> = Vec::new();
    for node in view.nodes.iter().filter(|n| !n.notation.is_empty()) {
        let same = |other: &ViewNode| {
            let look = |n: &ViewNode| (n.style.shape, n.style.color.clone(), n.style.border);
            other.notation == node.notation && look(other) == look(node)
        };
        if !entries.iter().any(|(s, _)| matches!(s, Sample::Node(other) if same(other))) {
            entries.push((Sample::Node(node), &node.notation));
        }
    }
    for edge in view.edges.iter().filter(|e| !e.notation.is_empty()) {
        let same = |other: &c4_model::ViewEdge| other.notation == edge.notation && other.style == edge.style;
        if !entries.iter().any(|(s, _)| matches!(s, Sample::Edge(other) if same(other))) {
            entries.push((Sample::Edge(edge), &edge.notation));
        }
    }
    entries
}

/// A box that looks as `node` does, at a place.
fn sample_node(
    node: &ViewNode,
    notation: &str,
    left: f64,
    top: f64,
    colors: &BTreeMap<String, String>,
) -> Node {
    let swatch = theme::element(&node.style.color, colors);
    Node {
        id: String::new(),
        parent: None,
        kind: node.kind.clone(),
        title: notation.to_string(),
        shape: node.style.shape,
        group: false,
        depth: 0,
        x: round(left),
        y: round(top),
        width: SAMPLE_W,
        height: SAMPLE_H,
        fill: swatch.fill,
        stroke: swatch.stroke,
        fill_opacity: 1.0,
        border: line_of(node.style.border),
        behind: Vec::new(),
        icon: None,
        labels: Vec::new(),
        navigate_to: None,
        mark: None,
    }
}

/// A line that looks as `edge` does, across the middle of a sample's place.
fn sample_edge(
    edge: &c4_model::ViewEdge,
    notation: &str,
    left: f64,
    top: f64,
    colors: &BTreeMap<String, String>,
) -> Edge {
    let middle = top + SAMPLE_H / 2.0;
    let points = vec![(left, middle), (left + SAMPLE_W, middle)];
    let stroke = finish(points, &edge.style, std::iter::empty());
    Edge {
        id: String::new(),
        source: String::new(),
        target: String::new(),
        path: stroke.path,
        color: theme::line(&edge.style.color, colors),
        line: line_of(edge.style.line),
        markers: stroke.markers,
        caption_fill: None,
        labels: Vec::new(),
        title: notation.to_string(),
        navigate_to: None,
        mark: None,
    }
}

/// The legend for a view, over a drawing this wide: one entry for each
/// different look that has a `notation`, boxes first, in the order they
/// first appear. Rows are balanced across the available width.
pub(crate) fn legend(view: &ComputedView, colors: &BTreeMap<String, String>, width: f64) -> Option<Legend> {
    let entries = entries(view);
    if entries.is_empty() {
        return None;
    }

    let room = width - 2.0 * LEGEND_MARGIN - 2.0 * LEGEND_PAD;
    let wrap = |limit| {
        entries
            .iter()
            .map(|(_, notation)| TextBlock::wrapped(notation, TextRole::Legend, limit, TEXT_SIZE, TEXT_LINE))
            .collect::<Vec<_>>()
    };
    // Two lines already fit beside a sample. Use that space to keep
    // a short legend in one row, without truncating longer descriptions.
    let available =
        ((room + ENTRY_GAP_X) / entries.len() as f64 - ENTRY_GAP_X - SAMPLE_W - SAMPLE_GAP).floor();
    let words = (entries.len() <= LEGEND_COLUMNS && (TEXT_MAX / 2.0..TEXT_MAX).contains(&available))
        .then(|| wrap(available))
        .filter(|blocks| blocks.iter().all(|b| b.lines.len() <= 2))
        .unwrap_or_else(|| wrap(TEXT_MAX));
    let text_w = words.iter().map(|block| block.w).fold(0.0, f64::max).ceil();
    let cell_w = SAMPLE_W + SAMPLE_GAP + text_w;
    let fit = (((room + ENTRY_GAP_X) / (cell_w + ENTRY_GAP_X)).floor() as usize).clamp(1, entries.len());
    // Rows of about the same length rather than a full one and a remainder,
    // and never one long thin row.
    let rows = entries.len().div_ceil(fit.min(LEGEND_COLUMNS));
    let columns = entries.len().div_ceil(rows);
    // Keep short keys together. Put the heading beside a single row
    // only when it fits without rewrapping any entries.
    let needed = columns as f64 * cell_w + (columns - 1) as f64 * ENTRY_GAP_X;
    let heading = text::width("Legend", GROUP_TITLE_SIZE, true).ceil() + ENTRY_GAP_X;
    let inline = rows == 1 && needed + heading <= room;
    let offset = if inline { heading } else { 0.0 };
    let inner = if inline { needed + offset } else { needed.max(room) };
    let pitch = (inner - offset + ENTRY_GAP_X) / columns as f64;
    let (x, y) = (LEGEND_MARGIN, LEGEND_MARGIN);
    let legend_w = 2.0 * LEGEND_PAD + inner;
    let title = draw::caption(
        x + LEGEND_PAD,
        y + LEGEND_PAD + 11.0,
        "Legend".into(),
        GROUP_TITLE_SIZE,
        true,
        TextRole::Legend,
    );
    let mut labels = vec![title];
    let (mut nodes, mut edges) = (Vec::new(), Vec::new());
    // Only the row containing a wrapped caption needs to grow.
    let mut top = y + LEGEND_PAD + if inline { 0.0 } else { LEGEND_TITLE };
    for (samples, blocks) in entries.chunks(columns).zip(words.chunks(columns)) {
        let height = blocks.iter().map(|b| b.h).fold(SAMPLE_H, f64::max);
        if inline {
            labels[0].y = round(crate::measure::baseline(top, height, GROUP_TITLE_SIZE));
        }
        for (i, ((sample, notation), lines)) in samples.iter().zip(blocks).enumerate() {
            let left = x + LEGEND_PAD + offset + i as f64 * pitch;
            let sample_y = top + (height - SAMPLE_H) / 2.0;
            match sample {
                Sample::Node(node) => nodes.push(sample_node(node, notation, left, sample_y, colors)),
                Sample::Edge(edge) => edges.push(sample_edge(edge, notation, left, sample_y, colors)),
            }
            labels.extend(draw::labels(
                lines,
                left + SAMPLE_W + SAMPLE_GAP,
                top + (height - lines.h) / 2.0,
                Anchor::Start,
                |_| theme::LABEL_GRAY,
            ));
        }
        top += height + ENTRY_GAP_Y;
    }
    Some(Legend {
        x,
        y,
        width: legend_w,
        height: top - ENTRY_GAP_Y + LEGEND_PAD - y,
        stroke: theme::LINE_GRAY.to_string(),
        nodes,
        edges,
        labels,
    })
}

/// Puts a legend over a drawing: it is first, so everything drawn so far
/// moves down to make room.
pub(crate) fn put_over(diagram: &mut Diagram, legend: Legend) {
    let down = legend.y + legend.height;
    diagram.move_down(down);
    diagram.width = diagram.width.max(legend.x + legend.width + LEGEND_MARGIN);
    diagram.legend = Some(legend);
}
