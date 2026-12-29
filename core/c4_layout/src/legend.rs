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
pub(crate) const LEGEND_PAD: f64 = 8.0;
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
pub(crate) const ENTRY_GAP_Y: f64 = 6.0;
/// The most entries in a row, however wide the drawing.
pub(crate) const LEGEND_COLUMNS: usize = 5;

/// What a legend shows a sample of.
enum Sample<'a> {
    Node(&'a ViewNode),
    Edge(&'a c4_model::ViewEdge),
}

struct Entry<'a> {
    samples: Vec<Sample<'a>>,
    notation: &'a str,
}

impl Entry<'_> {
    fn prefix(&self) -> f64 {
        self.samples.len() as f64 * (SAMPLE_W + SAMPLE_GAP)
    }
}

/// Share a caption between variants of one notation. Split long runs
/// before they could widen the drawing, even at the widest text setting.
fn entries<'a, K: PartialEq>(
    items: impl Iterator<Item = (&'a str, K, Sample<'a>)>,
    room: f64,
) -> Vec<Entry<'a>> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut seen = Vec::new();
    for (notation, look, sample) in items {
        let key = (notation, look);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        if let Some(entry) = entries
            .iter_mut()
            .find(|e| e.notation == notation && e.prefix() + SAMPLE_W + SAMPLE_GAP + TEXT_MAX <= room)
        {
            entry.samples.push(sample);
        } else {
            entries.push(Entry { samples: vec![sample], notation });
        }
    }
    entries
}

/// Compare resolved paints, keeping box and line keys distinct.
fn samples<'a>(view: &'a ComputedView, colors: &BTreeMap<String, String>, room: f64) -> Vec<Entry<'a>> {
    let boxes = view.nodes.iter().filter(|n| !n.notation.is_empty()).map(|n| {
        let s = &n.style;
        (n.notation.as_str(), (s.shape, theme::rgba(&s.color, colors), s.border), Sample::Node(n))
    });
    let lines = view.edges.iter().filter(|e| !e.notation.is_empty()).map(|e| {
        let s = &e.style;
        (e.notation.as_str(), (s.line, theme::line(&s.color, colors), s.head, s.tail), Sample::Edge(e))
    });
    let mut keys = entries(boxes, room);
    keys.extend(entries(lines, room));
    keys
}

/// Try balanced rows, sizing each column to its own widest caption.
/// A long key need not stretch every other column.
fn columns(widths: &[f64], room: f64) -> (Vec<f64>, f64) {
    let balanced = |limit| widths.len().div_ceil(widths.len().div_ceil(limit));
    let mut count = balanced(LEGEND_COLUMNS);
    loop {
        let mut offsets = Vec::with_capacity(count);
        let mut x = 0.0;
        for i in 0..count {
            let width = widths[i..].iter().step_by(count).copied().fold(0.0, f64::max);
            offsets.push(x);
            x += width.ceil() + ENTRY_GAP_X;
        }
        let needed = x - ENTRY_GAP_X;
        if needed <= room || count == 1 {
            return (offsets, needed);
        }
        count = balanced(count - 1);
    }
}

/// A box that looks as `node` does, at a place.
fn sample_node(node: &ViewNode, left: f64, top: f64, colors: &BTreeMap<String, String>) -> Node {
    let swatch = theme::element(&node.style.color, colors);
    Node {
        id: String::new(),
        parent: None,
        kind: node.kind.clone(),
        title: node.notation.clone(),
        notes: Default::default(),
        shape: node.style.shape,
        group: false,
        depth: 0,
        x: round(left),
        y: round(top),
        width: SAMPLE_W,
        height: SAMPLE_H,
        fill: swatch.fill,
        stroke: swatch.stroke,
        fill_opacity: theme::opacity(swatch.opacity),
        border: line_of(node.style.border),
        behind: Vec::new(),
        icon: None,
        labels: Vec::new(),
        navigate_to: None,
        navigation_color: None,
        mark: None,
    }
}

/// A line that looks as `edge` does, across the middle of a sample's place.
fn sample_edge(edge: &c4_model::ViewEdge, left: f64, top: f64, colors: &BTreeMap<String, String>) -> Edge {
    let middle = top + SAMPLE_H / 2.0;
    let points = vec![(left, middle), (left + SAMPLE_W, middle)];
    let stroke = finish(points, &edge.style, std::iter::empty());
    Edge {
        id: String::new(),
        source: String::new(),
        target: String::new(),
        deployed_ends: Vec::new(),
        path: stroke.path,
        color: theme::line(&edge.style.color, colors),
        line: line_of(edge.style.line),
        markers: stroke.markers,
        caption_fill: None,
        labels: Vec::new(),
        title: edge.notation.clone(),
        description: String::new(),
        notes: String::new(),
        navigate_to: None,
        mark: None,
    }
}

/// Lay out the legend above the drawing, boxes first in notation order.
pub(crate) fn legend(view: &ComputedView, colors: &BTreeMap<String, String>, width: f64) -> Option<Legend> {
    let room = width - 2.0 * (LEGEND_MARGIN + LEGEND_PAD);
    let entries = samples(view, colors, room);
    if entries.is_empty() {
        return None;
    }

    let wrap = |limit| {
        entries
            .iter()
            .map(|entry| TextBlock::wrapped(entry.notation, TextRole::Legend, limit, TEXT_SIZE, TEXT_LINE))
            .collect::<Vec<_>>()
    };
    // Two lines already fit beside a sample. Use that space to keep
    // a short legend in one row, without truncating longer descriptions.
    let prefixes: f64 = entries.iter().map(Entry::prefix).sum();
    let available = ((room + ENTRY_GAP_X - prefixes) / entries.len() as f64 - ENTRY_GAP_X).floor();
    let words = (entries.len() <= LEGEND_COLUMNS && (TEXT_MAX / 2.0..TEXT_MAX).contains(&available))
        .then(|| wrap(available))
        .filter(|blocks| blocks.iter().all(|b| b.lines.len() <= 2))
        .unwrap_or_else(|| wrap(TEXT_MAX));
    let widths: Vec<_> = entries.iter().zip(&words).map(|(e, w)| e.prefix() + w.w).collect();
    let (offsets, needed) = columns(&widths, room);
    let columns = offsets.len();
    let heading = text::width("Legend", GROUP_TITLE_SIZE, true).ceil() + ENTRY_GAP_X;
    let inline = needed + heading <= room;
    let offset = if inline { heading } else { 0.0 };
    let inner = needed + offset;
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
    for (row, (samples, blocks)) in entries.chunks(columns).zip(words.chunks(columns)).enumerate() {
        let height = blocks.iter().map(|b| b.h).fold(SAMPLE_H, f64::max);
        if inline && row == 0 {
            labels[0].y = round(crate::measure::baseline(top, height, GROUP_TITLE_SIZE));
        }
        for (i, (entry, lines)) in samples.iter().zip(blocks).enumerate() {
            let mut left = x + LEGEND_PAD + offset + offsets[i];
            let sample_y = top + (height - SAMPLE_H) / 2.0;
            for sample in &entry.samples {
                match sample {
                    Sample::Node(node) => nodes.push(sample_node(node, left, sample_y, colors)),
                    Sample::Edge(edge) => edges.push(sample_edge(edge, left, sample_y, colors)),
                }
                left += SAMPLE_W + SAMPLE_GAP;
            }
            labels.extend(draw::labels(lines, left, top + (height - lines.h) / 2.0, Anchor::Start, |_| {
                theme::LABEL_GRAY
            }));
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
