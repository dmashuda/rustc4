//! Place live model content in saved geometry. A snapshot is never a
//! second source of elements, labels, relationships or styles.
use super::{Bounds, InEdge, InNode, LABEL_GAP, LOOP, Output, Rect, Route, ortho, path, stroke};
use c4_model::{ComputedView, ManualLayout, Routing, SavedEdge};
use path::Point;
use std::collections::{BTreeMap, VecDeque};

fn center(r: Rect) -> Point {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// Project the saved endpoint back to the box border. Graphviz sometimes
/// stops its curve short of the border to leave room for its own arrow.
fn port(r: Rect, point: Point) -> Option<Point> {
    // Project perpendicularly so that a horizontal or vertical leg stays aligned.
    let x = point.0.clamp(r.x, r.x + r.w);
    let y = point.1.clamp(r.y, r.y + r.h);
    let nearest = [(x, r.y), (x, r.y + r.h), (r.x, y), (r.x + r.w, y)];
    let distance = |(x, y): Point| (x - point.0).hypot(y - point.1);
    let projected = nearest.into_iter().min_by(|a, b| distance(*a).total_cmp(&distance(*b)))?;
    (distance(projected) <= 24.0).then_some(projected)
}

fn saved_path(saved: &SavedEdge, a: Rect, b: Rect) -> Option<Vec<Point>> {
    let mut points = saved.points.clone();
    let start = port(a, *points.first()?)?;
    let end = port(b, *points.last()?)?;
    *points.first_mut()? = start;
    *points.last_mut()? = end;
    Some(points)
}

/// New relationships and hand-edited waypoints need fresh endpoints.
fn connect(edge: &InEdge, nodes: &[InNode], rects: &[Rect], controls: &[Point]) -> Vec<Point> {
    let (a, b) = (rects[edge.source], rects[edge.target]);
    let (p, q) = (center(a), center(b));
    let mut line = vec![p];
    if !controls.is_empty() {
        line.extend_from_slice(controls);
    } else if edge.source == edge.target {
        let x = a.x + a.w + LOOP;
        line.extend([(x, p.1), (x, a.y - LOOP), (p.0, a.y - LOOP)]);
    } else {
        let walls: Vec<_> =
            ortho::obstacles(nodes, rects, edge, &[]).into_iter().map(|r| r.grown(LABEL_GAP)).collect();
        if walls.iter().any(|&r| path::enters(p, q, r))
            && let Some(via) = path::detour(p, q, &walls, |_, _| 0.0)
        {
            line.extend(via);
        }
    }
    line.push(q);
    stroke::clip_ends(&mut line, Some(ortho::bounds(a)), Some(ortho::bounds(b)));
    line
}

fn caption(edge: &InEdge, saved: Option<&SavedEdge>, points: &[Point]) -> Option<Rect> {
    let (w, h) = (edge.label_w, edge.label_h);
    if w == 0.0 || h == 0.0 {
        return None;
    }
    let (x, y) = if let Some(r) = saved.and_then(|s| s.label) {
        (r.x + r.width / 2.0, r.y + r.height / 2.0)
    } else {
        let leg = points.windows(2).max_by(|a, b| path::leg(a[0], a[1]).total_cmp(&path::leg(b[0], b[1])))?;
        let (p, q) = (leg[0], leg[1]);
        let (x, y) = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
        if (q.0 - p.0).abs() > (q.1 - p.1).abs() {
            (x, y - h / 2.0 - LABEL_GAP)
        } else {
            (x + w / 2.0 + LABEL_GAP, y)
        }
    };
    Some(Rect { x: x - w / 2.0, y: y - h / 2.0, w, h })
}

/// Normalize a negative origin and include any labels or controls outside
/// the saved bounds. Preserve the original offsets inside the canvas.
fn frame(out: &mut Output, layout: Option<c4_model::SavedBox>) {
    let canvas = Bounds { left: 0.0, top: 0.0, right: out.width, bottom: out.height };
    let mut bounds = layout.map_or(canvas, |r| Bounds {
        left: r.x,
        top: r.y,
        right: r.x + r.width,
        bottom: r.y + r.height,
    });
    let boxes = out.nodes.iter().copied().chain(out.edges.iter().filter_map(|e| e.label)).map(ortho::bounds);
    let points = out.edges.iter().flat_map(|e| &e.points).map(|&(x, y)| Bounds {
        left: x,
        right: x,
        top: y,
        bottom: y,
    });
    bounds = Bounds::enclosing(std::iter::once(bounds).chain(boxes).chain(points));
    for rect in out.nodes.iter_mut().chain(out.edges.iter_mut().filter_map(|e| e.label.as_mut())) {
        rect.x -= bounds.left;
        rect.y -= bounds.top;
    }
    for (x, y) in out.edges.iter_mut().flat_map(|e| &mut e.points) {
        *x -= bounds.left;
        *y -= bounds.top;
    }
    out.width = (bounds.right - bounds.left).max(1.0);
    out.height = (bounds.bottom - bounds.top).max(1.0);
}

pub(crate) fn place(
    layout: &ManualLayout,
    view: &ComputedView,
    nodes: &[InNode],
    edges: &[InEdge],
) -> (Output, Vec<bool>) {
    let rects: Vec<_> = view
        .nodes
        .iter()
        .zip(nodes)
        .map(|(node, size)| {
            let r = layout.nodes[&node.id];
            let (w, h) = size
                .header
                .map_or((size.w, size.h), |header| (r.width + header.stack, r.height + header.stack));
            Rect { x: r.x, y: r.y, w, h }
        })
        .collect();
    // LikeC4's hashed edge IDs differ from ours. Match parallel edges
    // once each, in order, within the same directed pair.
    let mut routes = BTreeMap::<_, VecDeque<_>>::new();
    for saved in &layout.edges {
        routes.entry((&saved.source, &saved.target)).or_default().push_back(saved);
    }
    let mut lines = Vec::new();
    let mut cubics = Vec::new();
    let mut keep = Vec::new();
    for edge in edges {
        let pair = (&view.nodes[edge.source].id, &view.nodes[edge.target].id);
        let saved = routes.get_mut(&pair).and_then(VecDeque::pop_front);
        let controls = saved.map_or(&[][..], |s| s.controls.as_slice());
        let path = saved
            .filter(|_| controls.is_empty())
            .and_then(|s| saved_path(s, rects[edge.source], rects[edge.target]));
        let preserve = path.as_ref().is_some_and(|p| {
            p.len() >= 2
                && (view.routing != Routing::Ortho
                    || p.windows(2).all(|w| w[0].0 == w[1].0 || w[0].1 == w[1].1))
        });
        let mut points = path.filter(|_| preserve).unwrap_or_else(|| connect(edge, nodes, &rects, controls));
        if view.routing == Routing::Ortho && !controls.is_empty() {
            let mut blocks = ortho::obstacles(nodes, &rects, edge, &[]);
            blocks.extend([rects[edge.source], rects[edge.target]].map(ortho::bounds));
            points = ortho::elbows(&points, &blocks);
        }
        cubics.push(
            preserve
                && view.routing == Routing::Spline
                && points.len() >= 4
                && (points.len() - 1).is_multiple_of(3),
        );
        keep.push(preserve || !controls.is_empty());
        let positioned = saved.filter(|s| preserve || !controls.is_empty() || s.points.is_empty());
        lines.push(Route { label: caption(edge, positioned, &points), points });
    }
    let mut out = Output { nodes: rects, edges: lines, width: 0.0, height: 0.0 };
    frame(&mut out, layout.bounds);
    if view.routing == Routing::Ortho {
        ortho::route(&mut out, nodes, edges, &keep);
        frame(&mut out, None);
    }
    (out, cubics)
}
