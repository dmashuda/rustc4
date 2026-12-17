//! From what is to be laid out to the graph that is: a node for each box,
//! a cluster for each group, an edge for each line, and what `rank` says.

use c4_model::{Direction, Rank};

use super::{
    Chain, Cluster, Edge, GROUP_PAD, GROUP_PAD_TITLE, Graph, Header, InEdge, InNode, InRank, Kind, LABEL_GAP,
    LOOP, NODE_SEP, RANK_SEP, ROOT,
};

/// What an input node became.
#[derive(Debug, Clone, Copy)]
pub(super) enum Placed {
    /// A box: this one of the graph's nodes.
    Box(usize),
    /// A group: this one of its clusters.
    Group(usize),
}

impl Placed {
    fn as_box(self) -> Option<usize> {
        match self {
            Placed::Box(node) => Some(node),
            Placed::Group(_) => None,
        }
    }

    fn as_group(self) -> Option<usize> {
        match self {
            Placed::Group(cluster) => Some(cluster),
            Placed::Box(_) => None,
        }
    }
}

/// Where what came in went.
pub(super) struct Inputs {
    /// For each input node.
    pub(super) placed: Vec<Placed>,
    pub(super) loops: Vec<LoopPlan>,
}

/// Self-loops on one input node share a strip beside it, in input order.
#[derive(Default)]
pub(super) struct LoopPlan {
    pub(super) room: f64,
    /// Input edge and label dimensions before turning the drawing.
    pub(super) lines: Vec<(usize, f64, f64)>,
}

impl LoopPlan {
    fn push(&mut self, input: usize, (w, h): (f64, f64)) {
        self.room = self.room.max(LOOP + if w > 0.0 { LABEL_GAP + w } else { 0.0 });
        self.lines.push((input, w, h));
    }
}

impl Cluster {
    /// With nothing in it, nowhere yet.
    fn new(parent: usize, depth: usize, pad: [f64; 4], min_w: f64, header: Header, key: f64) -> Cluster {
        Cluster {
            parent,
            children: Vec::new(),
            depth,
            pad,
            min_w,
            header,
            r1: i32::MAX,
            r2: i32::MIN,
            left: 0.0,
            right: 0.0,
            top: 0.0,
            bottom: 0.0,
            key,
        }
    }
}

impl Graph {
    pub(super) fn build(
        nodes: &[InNode],
        edges: &[InEdge],
        direction: Direction,
        rank_gap: Option<f64>,
        node_gap: Option<f64>,
    ) -> (Graph, Inputs) {
        let horizontal = direction.is_horizontal();
        let mut g = Graph {
            nodes: Vec::new(),
            clusters: vec![Cluster::new(ROOT, 0, [0.0; 4], 0.0, Header::default(), 0.0)],
            edges: Vec::new(),
            ranks: Vec::new(),
            rank_sep: rank_gap.unwrap_or(RANK_SEP),
            node_sep: node_gap.unwrap_or(NODE_SEP),
            set: Vec::new(),
            first: None,
            last: None,
        };
        let pad = match direction {
            Direction::TopBottom => [GROUP_PAD, GROUP_PAD, GROUP_PAD_TITLE, GROUP_PAD],
            Direction::BottomTop => [GROUP_PAD, GROUP_PAD, GROUP_PAD, GROUP_PAD_TITLE],
            // Turned: the title's side becomes the left.
            Direction::LeftRight | Direction::RightLeft => [GROUP_PAD_TITLE, GROUP_PAD, GROUP_PAD, GROUP_PAD],
        };
        // Parents come before what is in them.
        let mut placed: Vec<Placed> = Vec::with_capacity(nodes.len());
        for input in nodes {
            let around = input.parent.and_then(|p| placed.get(p)).and_then(|p| p.as_group());
            let parent = around.unwrap_or(ROOT);
            placed.push(if let Some(header) = input.header {
                let index = g.clusters.len();
                let min_w = if horizontal { 0.0 } else { input.w };
                let depth = g.clusters[parent].depth + 1;
                g.clusters.push(Cluster::new(parent, depth, pad, min_w, header, index as f64));
                g.clusters[parent].children.push(index);
                Placed::Group(index)
            } else {
                let (w, h) = if horizontal { (input.h, input.w) } else { (input.w, input.h) };
                Placed::Box(g.add(Kind::Real, parent, w / 2.0, w / 2.0, h))
            });
        }
        let real_count = g.nodes.len();
        // Loops reserve space but take no part in ranking or ordering.
        let mut loops: Vec<_> = nodes.iter().map(|_| LoopPlan::default()).collect();
        for (i, edge) in edges.iter().enumerate().filter(|(_, e)| e.source == e.target) {
            loops[edge.source].push(i, edge.label_size(horizontal));
        }
        for (placed, plan) in placed.iter().zip(&loops) {
            if let Placed::Box(node) = *placed {
                g.nodes[node].wr += plan.room;
            }
        }
        for (i, edge) in edges.iter().enumerate().filter(|(_, e)| e.source != e.target) {
            let end = |g: &mut Graph, input: usize, late: bool| -> usize {
                // A group: the line ends at an anchor inside it, held above
                // (or below) every box in the group.
                let cluster = match placed[input] {
                    Placed::Box(node) => return node,
                    Placed::Group(cluster) => cluster,
                };
                let anchor = g.add(Kind::Anchor { late }, cluster, 0.0, 0.0, 0.0);
                for member in 0..real_count {
                    if g.in_cluster(member, cluster) {
                        let (from, to) = if late { (member, anchor) } else { (anchor, member) };
                        g.edges.push(Edge {
                            from,
                            to,
                            minlen: 1,
                            weight: 0.0,
                            input: None,
                            reversed: false,
                            chain: Chain::Between(Vec::new()),
                        });
                    }
                }
                anchor
            };
            let from = end(&mut g, edge.source, true);
            let to = end(&mut g, edge.target, false);
            g.edges.push(Edge {
                from,
                to,
                minlen: 2,
                weight: 1.0,
                input: Some(i),
                reversed: false,
                chain: Chain::Between(Vec::new()),
            });
        }
        (g, Inputs { placed, loops })
    }

    /// Puts the boxes each `rank` names in one row.
    pub(super) fn rank_together(&mut self, ranks: &[InRank], placed: &[Placed]) {
        // What `rank` says: the boxes of one block rank as one. Blocks that
        // share a box are one block; every `min` and `source` is one block, on
        // the first row, and every `max` and `sink` one on the last.
        self.set = (0..self.nodes.len()).collect();
        for rule in ranks {
            let mut members = rule.nodes.iter().filter_map(|&i| placed[i].as_box());
            let Some(one) = members.next() else { continue };
            for other in members {
                self.join(one, other);
            }
            let alone = matches!(rule.rank, Rank::Source | Rank::Sink);
            let end = match rule.rank {
                Rank::Same => continue,
                Rank::Min | Rank::Source => &mut self.first,
                Rank::Max | Rank::Sink => &mut self.last,
            };
            let (before, was_alone) = end.unwrap_or((one, false));
            *end = Some((one, alone || was_alone));
            self.join(one, before);
        }
        for v in 0..self.set.len() {
            self.set[v] = self.find(v);
        }
        self.first = self.first.map(|(v, alone)| (self.set[v], alone));
        // One block cannot be on both the first row and the last.
        self.last = self
            .last
            .map(|(v, alone)| (self.set[v], alone))
            .filter(|&(v, _)| Some(v) != self.first.map(|f| f.0));
    }
}
