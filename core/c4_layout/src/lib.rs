//! From a computed view to a [`Diagram`]: sizes each box from its text, lays
//! the boxes out (`graph.rs`), and turns the result into shapes, text lines
//! and curves at fixed coordinates.

mod diagram;
mod draw;
mod graph;
mod legend;
mod measure;
mod sequence;
pub mod shape;
pub mod text;
pub mod theme;

use std::collections::BTreeMap;

use c4_model::{Comparison, ComputedView, ViewEdge};

pub use diagram::{
    Anchor, Delta, Diagram, Divider, Edge, Frame, Icon, Label, Legend, Lifeline, LineStyle, Mark, Marker,
    Node, Outline, Point, Shape, TextRole,
};
pub use graph::planning;
pub use text::FONT_FAMILY;

/// What to draw besides the view itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// A legend over the diagram: a sample of each look whose kind has a
    /// `notation`, with what it says. None, if nothing shown has one.
    pub legend: bool,
}

/// With a legend: a diagram explains itself unless told not to.
impl Default for Options {
    fn default() -> Self {
        Options { legend: true }
    }
}

/// Whether a legend of this view would have anything in it.
pub fn has_legend(view: &ComputedView) -> bool {
    view.nodes.iter().any(|n| !n.notation.is_empty()) || view.edges.iter().any(|e| !e.notation.is_empty())
}

/// Lays out a view. `colors` are the model's own (`Model::colors`).
pub fn layout(view: &ComputedView, colors: &BTreeMap<String, String>) -> Diagram {
    layout_with(view, colors, Options::default())
}
pub fn layout_with(view: &ComputedView, colors: &BTreeMap<String, String>, options: Options) -> Diagram {
    layout_using(view, colors, options, arrange)
}

/// Use another placement strategy with the same measurement, sequence
/// layout, label association, drawing and legend as the default engine.
pub fn layout_using(
    view: &ComputedView,
    colors: &BTreeMap<String, String>,
    options: Options,
    plan: impl FnOnce(planning::Problem<'_>) -> Diagram,
) -> Diagram {
    let sequence = view.kind.is_sequence();
    let participants;
    let view = if sequence {
        participants = view.taking_part();
        &participants
    } else {
        view
    };
    let index: BTreeMap<&str, usize> =
        view.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();

    // How big everything is.
    let sized: Vec<_> = view.nodes.iter().map(measure::measure).collect();
    let in_nodes = measure::boxes(view, &index, &sized);
    // A line with an end the view lost cannot be drawn; `compute_view`
    // never makes one.
    let mut lines: Vec<(&ViewEdge, measure::TextBlock)> = Vec::new();
    let mut in_edges: Vec<graph::InEdge> = Vec::new();
    for edge in &view.edges {
        let (Some(&source), Some(&target)) =
            (index.get(edge.source.as_str()), index.get(edge.target.as_str()))
        else {
            continue;
        };
        let words = measure::edge_text(edge);
        in_edges.push(graph::InEdge { source, target, label_w: words.w, label_h: words.h });
        lines.push((edge, words));
    }

    let draw = |placed: graph::Output, horizontal| {
        // What is drawn there.
        let depth_of = |mut i: usize| -> u32 {
            let mut depth = 0;
            while let Some(p) = in_nodes[i].parent {
                depth += 1;
                i = p;
            }
            depth
        };
        let nodes = view
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| draw::node(node, placed.nodes[i], &sized[i], depth_of(i), colors))
            .collect();
        // Words go over a step's line, centered, as under a line going across.
        let edges = lines
            .iter()
            .zip(placed.edges)
            .map(|((edge, words), route)| {
                let fill = theme::caption_fill(&edge.style.color, colors);
                let labels = draw::edge_labels(words, route.label, horizontal, &fill);
                let ink = labels.iter().zip(&words.lines).map(|(label, line)| label.ink(line.width));
                let stroke = graph::stroke::finish(route.points, &edge.style, ink);
                draw::edge(edge, stroke, labels, fill, colors)
            })
            .collect();
        Diagram {
            id: view.id.clone(),
            title: view.title.clone(),
            description: view.description.clone(),
            width: placed.width.ceil(),
            height: placed.height.ceil(),
            font_family: FONT_FAMILY.to_string(),
            nodes,
            edges,
            lifelines: Vec::new(),
            frames: Vec::new(),
            legend: None,
        }
    };
    let mut diagram = if sequence {
        let (placed, lines_down, framed) = sequence::layout(&in_nodes, &in_edges, measure::frames(view));
        let mut d = draw(placed, true);
        d.lifelines = draw::lifelines(view, &lines_down);
        d.frames = draw::frames(framed);
        d
    } else {
        let ranks = measure::ranks(view, &index);
        let render = |placed, horizontal| {
            let mut d = draw(placed, horizontal);
            graph::labels::associate(&mut d, &in_nodes);
            d
        };
        plan(planning::Problem { view, nodes: &in_nodes, edges: &in_edges, ranks: &ranks, render: &render })
    };
    if options.legend
        && let Some(legend) = legend::legend(view, colors, diagram.width)
    {
        legend::put_over(&mut diagram, legend);
    }
    diagram
}

fn arrange(problem: planning::Problem<'_>) -> Diagram {
    let planning::Problem { view, nodes, edges, ranks, render } = problem;
    let best = graph::quality::route(|spread| {
        let render = |placed| render(placed, view.direction.is_horizontal());
        let (first, mut retry) =
            graph::layouts(nodes, edges, view.direction, view.rank_gap, view.node_gap, ranks, spread);
        graph::quality::choose(render(first), |kind, limit| retry(kind, limit).map(render))
    });
    if view.explicit_direction
        || view.direction != c4_model::Direction::TopBottom
        || !ranks.is_empty()
        || view.kind.is_dynamic()
    {
        best.0
    } else {
        graph::quality::widescreen(best, None, |limit| {
            graph::wide(nodes, edges, limit).map(|placed| render(placed, true))
        })
    }
}

/// Lays out a view beside what it was: every box and line of either, and
/// each that differs marked as added, changed or gone.
pub fn layout_compared(
    compared: &Comparison,
    colors: &BTreeMap<String, String>,
    options: Options,
) -> Diagram {
    let mut diagram = layout_with(&compared.view, colors, options);
    for node in &mut diagram.nodes {
        if let Some(difference) = compared.nodes.get(&node.id) {
            draw::mark_node(node, difference.delta);
        }
    }
    for edge in &mut diagram.edges {
        if let Some(difference) = compared.edges.get(&edge.id) {
            draw::mark_edge(edge, difference.delta);
        }
    }
    diagram
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
