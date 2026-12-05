//! The legend: a sample of each look that has a `notation`, with what it
//! says, over the drawing.

use std::collections::BTreeMap;

use c4_model::{ComputedView, ViewNode};

use crate::diagram::{Anchor, Diagram, Edge, Label, Legend, Node, Point, TextRole};
use crate::draw::{end_mark, line_of, round, shape_of, smooth};
use crate::measure::GROUP_TITLE_SIZE;
use crate::{text, theme};

/// From the edge of the drawing to the legend's frame.
pub(crate) const LEGEND_MARGIN: f64 = 24.0;
/// Inside the frame.
pub(crate) const LEGEND_PAD: f64 = 14.0;
pub(crate) const LEGEND_TITLE: f64 = 26.0;
/// A sample: big enough for every shape to be itself.
pub(crate) const SAMPLE_W: f64 = 76.0;
pub(crate) const SAMPLE_H: f64 = 56.0;
pub(crate) const SAMPLE_GAP: f64 = 10.0;
pub(crate) const LEGEND_TEXT_MAX: f64 = 170.0;
pub(crate) const LEGEND_TEXT_SIZE: f64 = 12.5;
pub(crate) const LEGEND_TEXT_LINE: f64 = 16.5;
/// Between one entry and the next, across and down.
pub(crate) const ENTRY_GAP_X: f64 = 24.0;
pub(crate) const ENTRY_GAP_Y: f64 = 12.0;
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
            (&other.notation, other.shape, &other.color, other.border)
                == (&node.notation, node.shape, &node.color, node.border)
        };
        if !entries.iter().any(|(s, _)| matches!(s, Sample::Node(other) if same(other))) {
            entries.push((Sample::Node(node), &node.notation));
        }
    }
    for edge in view.edges.iter().filter(|e| !e.notation.is_empty()) {
        let same = |other: &c4_model::ViewEdge| {
            (&other.notation, &other.color, other.line, other.head, other.tail)
                == (&edge.notation, &edge.color, edge.line, edge.head, edge.tail)
        };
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
    let swatch = theme::element(&node.color, colors);
    Node {
        id: String::new(),
        parent: None,
        kind: node.kind.clone(),
        title: notation.to_string(),
        shape: shape_of(node.shape),
        group: false,
        depth: 0,
        x: round(left),
        y: round(top),
        width: SAMPLE_W,
        height: SAMPLE_H,
        fill: swatch.fill,
        stroke: swatch.stroke,
        fill_opacity: 1.0,
        border: line_of(node.border),
        behind: Vec::new(),
        icon: None,
        labels: Vec::new(),
        navigate_to: None,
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
    let mut points = vec![(left + SAMPLE_W, middle), (left, middle)];
    let mut markers = Vec::new();
    markers.extend(end_mark(&mut points, edge.tail));
    points.reverse();
    markers.extend(end_mark(&mut points, edge.head));
    Edge {
        id: String::new(),
        source: String::new(),
        target: String::new(),
        path: smooth(&points),
        color: theme::line(&edge.color, colors),
        line: line_of(edge.line),
        markers,
        labels: Vec::new(),
        title: notation.to_string(),
        navigate_to: None,
    }
}

/// The legend for a view, over a drawing this wide: one entry for each
/// different look that has a `notation`, boxes first, in the order they
/// first appear. As wide as the drawing, in rows of about the same length.
pub(crate) fn legend(view: &ComputedView, colors: &BTreeMap<String, String>, width: f64) -> Option<Legend> {
    let entries = entries(view);
    if entries.is_empty() {
        return None;
    }

    let words: Vec<Vec<String>> = entries
        .iter()
        .map(|(_, notation)| {
            text::clamp_lines(text::wrap(notation, LEGEND_TEXT_MAX, LEGEND_TEXT_SIZE, false), 3)
        })
        .collect();
    let text_w = words
        .iter()
        .flatten()
        .map(|line| text::width(line, LEGEND_TEXT_SIZE, false))
        .fold(0.0, f64::max)
        .ceil();
    let cell_w = SAMPLE_W + SAMPLE_GAP + text_w;
    let room = width - 2.0 * LEGEND_MARGIN - 2.0 * LEGEND_PAD;
    let fit = (((room + ENTRY_GAP_X) / (cell_w + ENTRY_GAP_X)).floor() as usize).clamp(1, entries.len());
    // Rows of about the same length rather than a full one and a remainder,
    // and never one long thin row.
    let rows = entries.len().div_ceil(fit.min(LEGEND_COLUMNS));
    let columns = entries.len().div_ceil(rows);
    // The frame is as wide as the drawing over it, the columns spread
    // evenly across it.
    let inner = (columns as f64 * cell_w + (columns - 1) as f64 * ENTRY_GAP_X).max(room);
    let pitch = (inner + ENTRY_GAP_X) / columns as f64;
    let (x, y) = (LEGEND_MARGIN, LEGEND_MARGIN);
    let legend_w = 2.0 * LEGEND_PAD + inner;
    let legend_h =
        LEGEND_PAD + LEGEND_TITLE + rows as f64 * SAMPLE_H + (rows - 1) as f64 * ENTRY_GAP_Y + LEGEND_PAD;

    let label = |x: f64, y: f64, text: &str, size: f64, bold: bool| Label {
        x: round(x),
        y: round(y),
        text: text.to_string(),
        size,
        bold,
        color: theme::LABEL_GRAY.to_string(),
        anchor: Anchor::Start,
        role: TextRole::Legend,
    };
    let mut labels = vec![label(x + LEGEND_PAD, y + LEGEND_PAD + 11.0, "Legend", GROUP_TITLE_SIZE, true)];
    let (mut nodes, mut edges) = (Vec::new(), Vec::new());
    for (i, ((sample, notation), lines)) in entries.iter().zip(&words).enumerate() {
        let left = x + LEGEND_PAD + (i % columns) as f64 * pitch;
        let top = y + LEGEND_PAD + LEGEND_TITLE + (i / columns) as f64 * (SAMPLE_H + ENTRY_GAP_Y);
        match sample {
            Sample::Node(node) => nodes.push(sample_node(node, notation, left, top, colors)),
            Sample::Edge(edge) => edges.push(sample_edge(edge, notation, left, top, colors)),
        }
        let mut baseline = top
            + (SAMPLE_H - lines.len() as f64 * LEGEND_TEXT_LINE) / 2.0
            + LEGEND_TEXT_LINE / 2.0
            + LEGEND_TEXT_SIZE * 0.35;
        for line in lines {
            labels.push(label(left + SAMPLE_W + SAMPLE_GAP, baseline, line, LEGEND_TEXT_SIZE, false));
            baseline += LEGEND_TEXT_LINE;
        }
    }
    Some(Legend {
        x,
        y,
        width: legend_w,
        height: legend_h,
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
    let label = |l: &mut Label| l.y = round(l.y + down);
    let point = |p: &mut Point| p.y = round(p.y + down);
    for node in &mut diagram.nodes {
        node.y = round(node.y + down);
        node.behind.iter_mut().for_each(point);
        node.labels.iter_mut().for_each(label);
        if let Some(icon) = &mut node.icon {
            icon.y = round(icon.y + down);
        }
    }
    for edge in &mut diagram.edges {
        edge.path.iter_mut().for_each(point);
        edge.labels.iter_mut().for_each(label);
        for marker in &mut edge.markers {
            marker.points.iter_mut().for_each(point);
        }
    }
    for lifeline in &mut diagram.lifelines {
        point(&mut lifeline.from);
        point(&mut lifeline.to);
    }
    for frame in &mut diagram.frames {
        frame.y = round(frame.y + down);
        frame.labels.iter_mut().for_each(label);
        for divider in &mut frame.dividers {
            point(&mut divider.from);
            point(&mut divider.to);
        }
    }
    diagram.width = diagram.width.max(legend.x + legend.width + LEGEND_MARGIN);
    diagram.height += down;
    diagram.legend = Some(legend);
}
