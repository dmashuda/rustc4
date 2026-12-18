//! A measured view and the geometric operations available to a planner.
//! A draft owns its row geometry so it can be routed without placing it again.
pub use super::quality::{fit, fit_limit};
use super::{
    Graph, InEdge, InNode, InRank, Interval, MARGIN, Output, build::Inputs, build::Placed, labels, quality,
};
use crate::{Diagram, Point};
use c4_model::{ComputedView, Direction};
use std::rc::Rc;

pub struct Problem<'a> {
    pub(crate) view: &'a ComputedView,
    pub(crate) nodes: &'a [InNode],
    pub(crate) edges: &'a [InEdge],
    pub(crate) ranks: &'a [InRank],
    pub(crate) render: &'a dyn Fn(Output, bool) -> Diagram,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Packing {
    Columns,
    Compact,
    Balance,
    Local,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ports {
    Spread,
    Direct,
}

#[derive(Clone)]
pub struct Draft<'a> {
    graph: Graph,
    inputs: Rc<Inputs>,
    bands: Vec<Interval>,
    local: bool,
    edges: &'a [InEdge],
    render: &'a dyn Fn(Output, bool) -> Diagram,
}

impl Problem<'_> {
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    pub fn groups(&self) -> usize {
        self.nodes.iter().filter(|n| n.header.is_some()).count()
    }

    pub fn rank(&self) -> Ranked<'_> {
        let v = self.view;
        let (graph, inputs) =
            Graph::ranked(self.nodes, self.edges, v.direction, v.rank_gap, v.node_gap, self.ranks);
        Ranked { graph, inputs: Rc::new(inputs), problem: self }
    }

    /// Judge a change of direction against the finished original-axis routes.
    pub fn widescreen(&self, diagram: Diagram, score: Quality, crossed_fit: Option<f64>) -> Diagram {
        let v = self.view;
        if v.direction != Direction::TopBottom
            || v.explicit_direction
            || v.kind.is_dynamic()
            || !self.ranks.is_empty()
        {
            return diagram;
        }
        quality::widescreen((diagram, score.routes), crossed_fit, |limit| {
            let wide = (self.render)(super::wide(self.nodes, self.edges, limit)?, true);
            (!hits_navigation(&wide)).then_some(wide)
        })
    }
}

/// Share one ranking and input map between all drafts on the same axis.
pub struct Ranked<'a> {
    graph: Graph,
    inputs: Rc<Inputs>,
    problem: &'a Problem<'a>,
}

impl<'a> Ranked<'a> {
    pub fn flow(mut self, ports: Ports) -> Draft<'a> {
        self.graph.spread = ports == Ports::Spread;
        self.prepare(None)
    }

    pub fn pack(&self, kind: Packing) -> Option<Draft<'a>> {
        if !self.problem.ranks.is_empty() || self.problem.view.kind.is_dynamic() {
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
        Some(Self { graph, inputs: self.inputs.clone(), problem: self.problem }.prepare(Some(kind)))
    }

    fn prepare(self, kind: Option<Packing>) -> Draft<'a> {
        let Self { mut graph, inputs, problem: p } = self;
        let mut bands = graph.prepare(p.edges, p.view.rank_gap, p.ranks, kind == Some(Packing::Balance));
        let local = matches!(kind, Some(Packing::Columns | Packing::Local));
        if local {
            bands = graph.place_y(Some(&bands));
        }
        Draft { graph, inputs, bands, local, edges: p.edges, render: p.render }
    }
}

impl Draft<'_> {
    pub fn size(&self) -> (f64, f64) {
        if self.inputs.placed.is_empty() {
            return (2.0 * MARGIN, 2.0 * MARGIN);
        }
        let r = self.graph.frame();
        self.graph.turn.axes(r.right - r.left + 2.0 * MARGIN, r.bottom - r.top + 2.0 * MARGIN)
    }

    /// Straight lines between box centres in a common coordinate system.
    pub fn chords(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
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
    pub fn direct(&self) -> Option<Self> {
        if !self.graph.spread {
            return None;
        }
        let mut next = self.clone();
        next.graph.spread = false;
        next.reposition();
        Some(next)
    }

    pub fn align(&mut self) -> bool {
        if !self.graph.align_branches() {
            return false;
        }
        self.reposition();
        true
    }

    pub fn draw(&self) -> Diagram {
        let output = if self.inputs.placed.is_empty() {
            Output { nodes: vec![], edges: vec![], width: 2.0 * MARGIN, height: 2.0 * MARGIN }
        } else {
            self.graph.output(self.edges.len(), &self.inputs, &self.bands)
        };
        (self.render)(output, self.graph.turn.0.is_horizontal())
    }
}

pub struct Quality {
    routes: quality::Routes,
    pub crowded: usize,
    pub obscured: bool,
}

impl Quality {
    pub fn crossings(&self) -> usize {
        self.routes.crossings
    }
    pub fn shared(&self) -> usize {
        self.routes.shared
    }
}

pub fn measure(d: &Diagram) -> Quality {
    let r = quality::Routes::measure(d);
    Quality { routes: r, crowded: labels::crowding(d), obscured: labels::obscured(d) || hits_navigation(d) }
}

fn hits_navigation(d: &Diagram) -> bool {
    d.nodes.iter().filter_map(|n| n.navigation_center()).any(|p| {
        let h = crate::Node::NAVIGATION_SIZE * 0.5;
        d.edges.iter().any(|e| super::stroke::path_hits(&e.path, [p.x - h, p.y - h, p.x + h, p.y + h]))
    })
}
