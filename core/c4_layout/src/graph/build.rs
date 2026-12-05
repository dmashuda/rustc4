//! From what is to be laid out to the graph that is: a node for each box,
//! a cluster for each group, an edge for each line, and what `rank` says.

use c4_model::{Direction, Rank};

use super::{
    Cluster, Edge, GROUP_PAD, GROUP_PAD_TITLE, Graph, InEdge, InNode, InRank, Kind, LABEL_GAP, LOOP,
    NODE_SEP, RANK_SEP, ROOT,
};

/// Where what came in went.
pub(super) struct Inputs {
    /// For each input node: its cluster (a group) or its node (a box), and
    /// `usize::MAX` for the other.
    pub(super) cluster_of: Vec<usize>,
    pub(super) node_of: Vec<usize>,
    /// The input edges from a box to itself.
    pub(super) loops: Vec<usize>,
    /// How much further each input box reaches to the side, for its loops.
    pub(super) room: Vec<f64>,
}

impl Cluster {
    /// With nothing in it, nowhere yet.
    fn new(parent: usize, depth: usize, pad: [f64; 4], min_w: f64, key: f64) -> Cluster {
        Cluster {
            parent,
            children: Vec::new(),
            depth,
            pad,
            min_w,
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
        let horizontal = matches!(direction, Direction::LeftRight | Direction::RightLeft);
        let mut g = Graph {
            nodes: Vec::new(),
            clusters: vec![Cluster::new(ROOT, 0, [0.0; 4], 0.0, 0.0)],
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
        // For each input node: its cluster (a group) or its node (a box).
        let mut cluster_of = vec![usize::MAX; nodes.len()];
        let mut node_of = vec![usize::MAX; nodes.len()];
        for (i, input) in nodes.iter().enumerate() {
            let parent = input.parent.map(|p| cluster_of[p]).filter(|&c| c != usize::MAX).unwrap_or(ROOT);
            if input.group {
                let index = g.clusters.len();
                let min_w = if horizontal { 0.0 } else { input.w };
                g.clusters.push(Cluster::new(parent, g.clusters[parent].depth + 1, pad, min_w, index as f64));
                g.clusters[parent].children.push(index);
                cluster_of[i] = index;
            } else {
                let (w, h) = if horizontal { (input.h, input.w) } else { (input.w, input.h) };
                node_of[i] = g.add(Kind::Real, parent, w / 2.0, w / 2.0, h);
            }
        }
        let real_count = g.nodes.len();
        // A line from a box to itself is a loop out of its side. It takes no
        // part in ranking or ordering; the box only reaches further to the
        // side (before turning: to the right), for the loop and its words.
        let mut loops: Vec<usize> = Vec::new();
        let mut room = vec![0.0; nodes.len()];
        for (i, edge) in edges.iter().enumerate().filter(|(_, e)| e.source == e.target) {
            loops.push(i);
            let words = if horizontal { edge.label_h } else { edge.label_w };
            let need = LOOP + if words > 0.0 { LABEL_GAP + words } else { 0.0 };
            room[edge.source] = f64::max(room[edge.source], need);
        }
        for (i, &extra) in room.iter().enumerate() {
            if node_of[i] != usize::MAX {
                g.nodes[node_of[i]].wr += extra;
            }
        }
        for (i, edge) in edges.iter().enumerate().filter(|(_, e)| e.source != e.target) {
            let end = |g: &mut Graph, input: usize, late: bool| -> usize {
                if node_of[input] != usize::MAX {
                    return node_of[input];
                }
                // A group: the line ends at an anchor inside it, held above
                // (or below) every box in the group.
                let cluster = cluster_of[input];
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
                            chain: Vec::new(),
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
                chain: Vec::new(),
            });
        }
        (g, Inputs { cluster_of, node_of, loops, room })
    }

    /// Puts the boxes each `rank` names in one row.
    pub(super) fn rank_together(&mut self, ranks: &[InRank], node_of: &[usize]) {
        // What `rank` says: the boxes of one block rank as one. Blocks that
        // share a box are one block; every `min` and `source` is one block, on
        // the first row, and every `max` and `sink` one on the last.
        self.set = (0..self.nodes.len()).collect();
        for rule in ranks {
            let mut members = rule.nodes.iter().map(|&i| node_of[i]).filter(|&n| n != usize::MAX);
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
