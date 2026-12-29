//! Plan on box geometry first. Spend the routing budget on a finalist,
//! then repair conflicts without repeating the placement search.
use super::quality::{Quality, fit, fit_limit};
use super::{Graph, InEdge, InNode, InRank, Interval, MARGIN, Output, build::Inputs, build::Placed, quality};
use crate::{Diagram, Point};
use c4_model::{ComputedView, Direction};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Packing {
    Columns,
    Compact,
    Balance,
    Local,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ports {
    Spread,
    Direct,
}

#[derive(Clone)]
pub(super) struct Draft<'a> {
    graph: Graph,
    inputs: Rc<Inputs>,
    bands: Vec<Interval>,
    local: bool,
    edges: &'a [InEdge],
}

/// Share one ranking and input map between all drafts on the same axis.
pub(super) struct Ranked<'a> {
    graph: Graph,
    inputs: Rc<Inputs>,
    edges: &'a [InEdge],
    ranks: &'a [InRank],
    rank_gap: Option<f64>,
}

impl<'a> Ranked<'a> {
    pub(super) fn new(
        nodes: &[InNode],
        edges: &'a [InEdge],
        direction: Direction,
        rank_gap: Option<f64>,
        node_gap: Option<f64>,
        ranks: &'a [InRank],
    ) -> Self {
        let (graph, inputs) = Graph::ranked(nodes, edges, direction, rank_gap, node_gap, ranks);
        Self { graph, inputs: Rc::new(inputs), edges, ranks, rank_gap }
    }

    pub(super) fn flow(mut self, ports: Ports) -> Draft<'a> {
        self.graph.spread = ports == Ports::Spread;
        self.prepare(None)
    }

    pub(super) fn pack(&self, kind: Packing) -> Option<Draft<'a>> {
        if !self.ranks.is_empty() {
            return None;
        }
        let g = &self.graph;
        let parallel = g.clusters[super::ROOT].children.len() >= 2;
        let graph = match kind {
            Packing::Columns => g.columns()?,
            Packing::Compact if parallel => g.compact().0?,
            Packing::Balance if !parallel => g.balanced()?,
            Packing::Local if parallel => {
                let (one, all) = g.compact();
                all.or(one).unwrap_or_else(|| g.clone())
            }
            _ => return None,
        };
        Some(Self { graph, inputs: self.inputs.clone(), ..*self }.prepare(Some(kind)))
    }

    fn prepare(self, kind: Option<Packing>) -> Draft<'a> {
        let Self { mut graph, inputs, edges, ranks, rank_gap } = self;
        let mut bands = graph.prepare(edges, rank_gap, ranks, kind == Some(Packing::Balance));
        let local = matches!(kind, Some(Packing::Columns | Packing::Local));
        if local {
            bands = graph.place_y(Some(&bands));
        }
        Draft { graph, inputs, bands, local, edges }
    }
}

impl Draft<'_> {
    fn size(&self) -> (f64, f64) {
        if self.inputs.placed.is_empty() {
            return (2.0 * MARGIN, 2.0 * MARGIN);
        }
        let r = self.graph.frame();
        self.graph.turn.axes(r.right - r.left + 2.0 * MARGIN, r.bottom - r.top + 2.0 * MARGIN)
    }

    /// Straight lines between box centres in a common coordinate system.
    fn chords(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let center = |i: usize| {
            let r = match self.inputs.placed[i] {
                Placed::Box(n) => self.graph.nodes[n].bounds(),
                Placed::Group(c) => self.graph.clusters[c].bounds(),
            };
            Point { x: (r.left + r.right) * 0.5, y: (r.top + r.bottom) * 0.5 }
        };
        self.edges.iter().map(move |e| (center(e.source), center(e.target)))
    }

    fn reposition(&mut self) {
        self.bands = self.graph.position();
        if self.local {
            self.bands = self.graph.place_y(Some(&self.bands));
        }
    }

    /// Reuse ranks and placeholder order when only port policy changes.
    fn direct(&self) -> Option<Self> {
        if !self.graph.spread {
            return None;
        }
        let mut next = self.clone();
        next.graph.spread = false;
        next.reposition();
        Some(next)
    }

    fn align(&mut self) -> bool {
        if !self.graph.align_branches() {
            return false;
        }
        self.reposition();
        true
    }

    pub(super) fn output(&self) -> Output {
        if self.inputs.placed.is_empty() {
            Output { nodes: vec![], edges: vec![], width: 2.0 * MARGIN, height: 2.0 * MARGIN }
        } else {
            self.graph.output(self.edges.len(), &self.inputs, &self.bands)
        }
    }
}

pub(crate) fn plan(
    view: &ComputedView,
    nodes: &[InNode],
    edges: &[InEdge],
    ranks: &[InRank],
    render: impl Fn(Output, bool) -> Diagram,
) -> Diagram {
    let draw = |draft: &Draft<'_>| render(draft.output(), view.direction.is_horizontal());
    // Pairwise conflict tests are deliberately limited to small graphs.
    let mut ranked = Ranked::new(nodes, edges, view.direction, view.rank_gap, view.node_gap, ranks);
    ranked.graph.compound_sep = view.compound_gap;
    let links = edges.len();
    if links > quality::MAX_EDGES {
        return draw(&ranked.flow(Ports::Direct));
    }
    if links < 2 {
        return draw(&ranked.flow(Ports::Spread));
    }
    let mut choices = Vec::new();
    if !view.kind.is_dynamic() && nodes.iter().any(|n| n.header.is_some()) {
        for packing in [Packing::Columns, Packing::Compact, Packing::Balance, Packing::Local] {
            if let Some(draft) = ranked.pack(packing) {
                choices.push(Candidate::new(draft));
            }
        }
    }
    let flow = Candidate::new(ranked.flow(Ports::Spread));
    choices.sort_by(|a, b| a.score.total_cmp(&b.score));
    // Straight chords miss detours through dense pipelines. Always compare
    // a crossed packing against the routed flow, even if it ranked last.
    let better_estimate = choices.first().is_some_and(|p| p.score < flow.score);
    choices.insert(usize::from(better_estimate), flow);
    let mut alternatives = choices.into_iter();
    let mut best = alternatives.next().expect("flow is always available").draft;
    let mut result = Drawing::new(draw(&best));
    let mut crossed_fit = result.crossed_fit();
    for (i, next) in alternatives.enumerate() {
        // Chord order is not fit order. Skip individual alternatives
        // that cannot improve scale, but keep looking at later drafts.
        if (result.clear() || (i > 0 && !result.quality.obscured && result.quality.crossings < 2))
            && next.fit >= fit_limit(result.fit())
        {
            continue;
        }
        let other = Drawing::new(draw(&next.draft));
        if let Some(size) = other.crossed_fit() {
            crossed_fit = Some(crossed_fit.map_or(size, |old| old.min(size)));
        }
        if result.prefers(&other) {
            best = next.draft;
            result = other;
        }
    }
    if !result.clear()
        && let Some(direct) = best.direct()
    {
        let other = Drawing::new(draw(&direct));
        if result.prefers(&other) {
            best = direct;
            result = other;
        }
    }
    if !result.clear() && best.align() {
        result = result.better(Drawing::new(draw(&best)));
    }
    if view.direction != Direction::TopBottom
        || view.explicit_direction
        || view.kind.is_dynamic()
        || !ranks.is_empty()
    {
        return result.diagram;
    }
    quality::widescreen((result.diagram, result.quality), crossed_fit, |limit| {
        Some(render(super::wide(nodes, edges, limit)?, true))
    })
}

struct Candidate<'a> {
    draft: Draft<'a>,
    score: f64,
    fit: f64,
}

impl<'a> Candidate<'a> {
    fn new(draft: Draft<'a>) -> Self {
        let mut chords = Vec::new();
        let mut length = 0.0;
        let mut conflicts = 0;
        for (a, b) in draft.chords() {
            length += (a.x - b.x).hypot(a.y - b.y);
            for &(p, q) in &chords {
                if crosses(a, b, p, q) {
                    conflicts += 1;
                }
            }
            chords.push((a, b));
        }
        // Estimate mean travel, charging two standard rank gaps per
        // conflict. The screen term has the same units as the edge term.
        let (w, h) = draft.size();
        let fit = fit(w, h);
        let score = fit + (length + 2.0 * super::RANK_SEP * conflicts as f64) / chords.len() as f64;
        Self { draft, score, fit }
    }
}

fn crosses(a: Point, b: Point, p: Point, q: Point) -> bool {
    let side = |a: Point, b: Point, p: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    side(a, b, p) * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0
}

struct Drawing {
    diagram: Diagram,
    quality: Quality,
}

impl Drawing {
    fn new(diagram: Diagram) -> Self {
        let quality = Quality::measure(&diagram);
        Self { diagram, quality }
    }

    fn fit(&self) -> f64 {
        fit(self.diagram.width, self.diagram.height)
    }

    fn crossed_fit(&self) -> Option<f64> {
        (self.quality.crossings > 0 && !self.quality.obscured).then(|| self.fit())
    }

    fn clear(&self) -> bool {
        self.quality.crossings == 0 && !self.quality.obscured
    }

    fn prefers(&self, other: &Self) -> bool {
        let (a, b) = (&self.quality, &other.quality);
        !b.obscured
            && (a.obscured
                || (b.crossings, b.shared, b.crowded, other.fit())
                    < (a.crossings, a.shared, a.crowded, self.fit()))
    }

    fn better(self, other: Self) -> Self {
        if self.prefers(&other) { other } else { self }
    }
}

#[cfg(test)]
#[path = "../../tests/graph/planning.rs"]
mod tests;
