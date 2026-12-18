use super::geometry::crosses;
use super::planning::{Packing, Ports, Ranked};
use super::*;

// These tests exercise placement before the renderer compares finished curves.
fn layout_spaced(
    nodes: &[InNode],
    edges: &[InEdge],
    direction: Direction,
    rank_gap: Option<f64>,
    node_gap: Option<f64>,
    ranks: &[InRank],
) -> Output {
    Ranked::new(nodes, edges, direction, rank_gap, node_gap, ranks).flow(Ports::Spread).output()
}

fn layout(nodes: &[InNode], edges: &[InEdge], direction: Direction) -> Output {
    layout_spaced(nodes, edges, direction, None, None, &[])
}

pub(super) fn container(parent: Option<usize>, w: f64, padded_title: f64) -> InNode {
    let header = Header { title: padded_title - 2.0 * GROUP_PAD, ..Header::default() };
    InNode { parent, w, h: 0.0, header: Some(header) }
}

fn boxes(count: usize) -> Vec<InNode> {
    (0..count).map(|_| InNode { parent: None, w: 100.0, h: 60.0, header: None }).collect()
}

fn line(source: usize, target: usize) -> InEdge {
    InEdge { source, target, label_w: 0.0, label_h: 0.0 }
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w - 0.01 && b.x < a.x + a.w - 0.01 && a.y < b.y + b.h - 0.01 && b.y < a.y + a.h - 0.01
}

fn inside(inner: &Rect, outer: &Rect) -> bool {
    inner.x >= outer.x - 0.01
        && inner.y >= outer.y - 0.01
        && inner.x + inner.w <= outer.x + outer.w + 0.01
        && inner.y + inner.h <= outer.y + outer.h + 0.01
}

#[test]
fn a_chain_runs_straight_down() {
    let out = layout(&boxes(3), &[line(0, 1), line(1, 2)], Direction::TopBottom);
    let n = &out.nodes;
    assert!(n[0].y < n[1].y && n[1].y < n[2].y);
    assert!((n[0].x - n[1].x).abs() < 0.5 && (n[1].x - n[2].x).abs() < 0.5, "{n:?}");
    assert_eq!(n[1].y - (n[0].y + n[0].h), NODE_SEP);
    let spaced =
        layout_spaced(&boxes(3), &[line(0, 1), line(1, 2)], Direction::TopBottom, Some(90.0), None, &[]);
    assert_eq!(spaced.nodes[1].y - spaced.nodes[0].y - spaced.nodes[0].h, 90.0);
    assert_eq!((n[0].x, n[0].y), (MARGIN, MARGIN));
    assert!((out.width - (100.0 + 2.0 * MARGIN)).abs() < 0.5);
    // Each line leaves the bottom of one box and arrives at the top of the next.
    let pts = &out.edges[0].points;
    assert_eq!(pts[0].1, n[0].y + n[0].h);
    assert_eq!(pts[pts.len() - 1].1, n[1].y);
}

#[test]
fn a_parent_sits_over_its_children_and_directions_turn() {
    let edges = [line(0, 1), line(0, 2)];
    let out = layout(&boxes(3), &edges, Direction::TopBottom);
    let n = &out.nodes;
    assert_eq!(n[1].y, n[2].y);
    assert!(!overlap(&n[1], &n[2]));
    let middle = (n[1].x + n[2].x + n[2].w) / 2.0;
    assert!((n[0].x + n[0].w / 2.0 - middle).abs() < 1.0, "{n:?}");

    let out = layout(&boxes(3), &edges, Direction::LeftRight);
    let n = &out.nodes;
    assert!(n[0].x + n[0].w < n[1].x && n[1].x == n[2].x);
    assert_eq!((n[0].w, n[0].h), (100.0, 60.0));

    let out = layout(&boxes(3), &edges, Direction::BottomTop);
    assert!(out.nodes[0].y > out.nodes[1].y + out.nodes[1].h);
}

fn ranked(nodes: &[InNode], edges: &[InEdge], rank: Rank, named: &[usize]) -> Output {
    let ranks = [InRank { rank, nodes: named.to_vec() }];
    layout_spaced(nodes, edges, Direction::TopBottom, None, None, &ranks)
}

#[test]
fn rank_same_puts_boxes_on_one_row() {
    // A chain, with its ends asked onto one row: the line that would
    // have put the last below is the one that goes back up.
    let edges = [line(0, 1), line(1, 2)];
    let out = ranked(&boxes(3), &edges, Rank::Same, &[0, 2]);
    let n = &out.nodes;
    assert_eq!(n[0].y, n[2].y);
    assert!(n[1].y > n[0].y + n[0].h && !overlap(&n[0], &n[2]), "{n:?}");
    let pts = &out.edges[1].points;
    assert!(pts[0].1 > pts[pts.len() - 1].1, "{pts:?}");
}

#[test]
fn a_line_along_a_row_goes_straight_across() {
    // With nothing between them: from the side of one to the facing side
    // of the other, at their middle, with room between for its words,
    // which are over it as drawn (or to its left), whichever way it runs.
    let mut edges = [line(0, 1)];
    edges[0].label_w = 90.0;
    edges[0].label_h = 14.0;
    for direction in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft]
    {
        let ranks = [InRank { rank: Rank::Same, nodes: vec![0, 1] }];
        let out = layout_spaced(&boxes(2), &edges, direction, None, None, &ranks);
        let n = &out.nodes;
        assert!(!overlap(&n[0], &n[1]));
        let pts = &out.edges[0].points;
        assert_eq!(pts.len(), 2, "{direction:?}: {pts:?}");
        let label = out.edges[0].label.expect("its words have a place");
        assert!(label.w > 0.0 && !overlap(&label, &n[0]) && !overlap(&label, &n[1]), "{label:?}");
        if direction.is_horizontal() {
            assert_eq!(n[0].x, n[1].x);
            let middle = n[0].x + n[0].w / 2.0;
            assert!(pts.iter().all(|p| p.0 == middle), "{direction:?}: {pts:?}");
            assert!(label.x + label.w <= middle, "{direction:?}: {label:?}");
        } else {
            assert_eq!(n[0].y, n[1].y);
            let middle = n[0].y + n[0].h / 2.0;
            assert!(pts.iter().all(|p| p.1 == middle), "{direction:?}: {pts:?}");
            assert!(label.y + label.h <= middle, "{direction:?}: {label:?}");
        }
    }
}

#[test]
fn a_line_along_a_row_into_a_group_keeps_off_its_title_whichever_way() {
    // Left to right, a row is a column: a box over a titled group with a
    // box in it, in one row. The line between them, with words or none,
    // does not run through the title. (Bottom to top, a line that has to
    // go round goes round over the boxes as drawn, through the title: not
    // yet otherwise.)
    let nodes = [
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        container(None, 300.0, 300.0),
        InNode { parent: Some(1), w: 100.0, h: 60.0, header: None },
    ];
    for direction in [Direction::TopBottom, Direction::LeftRight, Direction::RightLeft] {
        for words in [0.0, 40.0] {
            let mut edges = [line(0, 2)];
            edges[0].label_w = words;
            edges[0].label_h = if words > 0.0 { 14.0 } else { 0.0 };
            let ranks = [InRank { rank: Rank::Same, nodes: vec![0, 2] }];
            let out = layout_spaced(&nodes, &edges, direction, None, None, &ranks);
            let group = &out.nodes[1];
            let title = Bounds {
                left: group.x,
                top: group.y,
                right: group.x + (300.0 - GROUP_PAD).min(group.w - 8.0),
                bottom: group.y + GROUP_PAD_TITLE,
            };
            let pts = &out.edges[0].points;
            assert!(pts.windows(2).all(|p| !crosses(p[0], p[1], title)), "{direction:?} {words}: {pts:?}");
        }
    }
}

#[test]
fn lines_along_a_row_both_ways_with_words_both_go_straight() {
    // The words of each are on its own side of the two.
    let mut edges = [line(0, 1), line(1, 0)];
    for e in &mut edges {
        e.label_w = 30.0;
        e.label_h = 14.0;
    }
    for direction in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft]
    {
        let ranks = [InRank { rank: Rank::Same, nodes: vec![0, 1] }];
        let out = layout_spaced(&boxes(2), &edges, direction, None, None, &ranks);
        let (p, q) = (&out.edges[0], &out.edges[1]);
        assert!(p.points.len() == 2 && q.points.len() == 2, "{direction:?}: {:?} {:?}", p.points, q.points);
        let (lp, lq) = (p.label.expect("words"), q.label.expect("words"));
        assert!(!overlap(&lp, &lq), "{direction:?}: {lp:?} {lq:?}");
        let box_of = |l: &Rect| Bounds { left: l.x, top: l.y, right: l.x + l.w, bottom: l.y + l.h };
        assert!(!crosses(p.points[0], p.points[1], box_of(&lq)), "{direction:?}");
        assert!(!crosses(q.points[0], q.points[1], box_of(&lp)), "{direction:?}");
    }
}

#[test]
fn lines_along_a_row_side_by_side_keep_inside_both_boxes() {
    // Boxes just tall enough for one: of three, the middle goes straight,
    // the others round under.
    let nodes: Vec<InNode> =
        (0..2).map(|_| InNode { parent: None, w: 100.0, h: 30.0, header: None }).collect();
    let edges = [line(0, 1), line(0, 1), line(0, 1)];
    let out = ranked(&nodes, &edges, Rank::Same, &[0, 1]);
    let n = &out.nodes;
    let straight: Vec<f64> =
        out.edges.iter().filter(|r| r.points.len() == 2).map(|r| r.points[0].1).collect();
    assert_eq!(straight.len(), 1, "{:?}", out.edges.iter().map(|r| &r.points).collect::<Vec<_>>());
    assert!(straight.iter().all(|&y| y - n[0].y >= STUB / 2.0 && n[0].y + n[0].h - y >= STUB / 2.0));
}

#[test]
fn a_title_cut_short_keeps_nothing_off_past_its_group() {
    // A narrow group with a long title, cut short where it is drawn, beside
    // two boxes of the same row joined by a line with words: the words go
    // over the line, as close as they are, outside the group.
    let nodes = [
        container(None, 80.0, 900.0),
        InNode { parent: Some(0), w: 100.0, h: 30.0, header: None },
        InNode { parent: None, w: 100.0, h: 30.0, header: None },
        InNode { parent: None, w: 100.0, h: 30.0, header: None },
    ];
    let mut edges = [line(1, 2), line(2, 3)];
    edges[1].label_w = 40.0;
    edges[1].label_h = 14.0;
    let ranks = [InRank { rank: Rank::Same, nodes: vec![1, 2, 3] }];
    let out = layout_spaced(&nodes, &edges, Direction::TopBottom, None, None, &ranks);
    assert_eq!(out.edges[1].points.len(), 2, "{:?} {:?}", out.edges[1].points, out.nodes);
}

#[test]
fn room_for_words_out_of_a_group_leaves_the_group_in_line() {
    // A chain down a group, the box above wider than the one below, and a
    // line with words from the lower one out to a box beside the group:
    // the room for the words is past the group's border, which the wider
    // box sets, and the chain stays in line.
    let nodes = [
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        container(None, 80.0, 80.0),
        InNode { parent: Some(2), w: 200.0, h: 60.0, header: None },
        InNode { parent: Some(2), w: 120.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
    ];
    let mut edges = vec![line(0, 3), line(1, 3), line(3, 4), line(1, 5), line(4, 5)];
    edges[4].label_w = 70.0;
    edges[4].label_h = 14.0;
    let ranks = [InRank { rank: Rank::Same, nodes: vec![4, 5] }];
    let out = layout_spaced(&nodes, &edges, Direction::TopBottom, None, None, &ranks);
    let n = &out.nodes;
    let middle = |i: usize| n[i].x + n[i].w / 2.0;
    assert!((middle(3) - middle(4)).abs() < 0.5, "{n:?}");
    let (along, label) = (&out.edges[4], out.edges[4].label.expect("its words have a place"));
    assert_eq!(along.points.len(), 2, "{:?}", along.points);
    assert!(!overlap(&label, &n[2]), "{label:?} {:?}", n[2]);
}

#[test]
fn a_loop_out_of_the_box_on_the_right_leaves_the_way_across_open() {
    // A loop is out of the right of a box: on the box to the left it is in
    // the way of a line across, on the box to the right it is not.
    for looped in [0, 1] {
        let edges = [line(0, 1), line(looped, looped)];
        let out = ranked(&boxes(2), &edges, Rank::Same, &[0, 1]);
        let n = &out.nodes;
        let left = if n[0].x < n[1].x { 0 } else { 1 };
        let straight = out.edges[0].points.len() == 2;
        assert_eq!(
            straight,
            looped != left,
            "loop on {looped}, {left} on the left: {:?}",
            out.edges[0].points
        );
    }
}

#[test]
fn a_straight_line_can_move_its_words_to_the_other_side_to_clear_a_title() {
    // When there is no room above the line, there is still room below it.
    let nodes = [
        container(None, 200.0, 500.0),
        InNode { parent: Some(0), w: 200.0, h: 30.0, header: None },
        InNode { parent: Some(0), w: 100.0, h: 30.0, header: None },
    ];
    let mut edges = [line(1, 2)];
    edges[0].label_w = 60.0;
    edges[0].label_h = 14.0;
    for direction in [Direction::TopBottom, Direction::BottomTop] {
        let ranks = [InRank { rank: Rank::Same, nodes: vec![1, 2] }];
        let out = layout_spaced(&nodes, &edges, direction, None, None, &ranks);
        let (group, n) = (&out.nodes[0], &out.nodes);
        let title = Rect { x: group.x, y: group.y, w: group.w, h: GROUP_PAD_TITLE };
        let label = out.edges[0].label.expect("its words have a place");
        assert!(!overlap(&label, &title), "{direction:?}: {label:?} on {title:?}");
        let pts = &out.edges[0].points;
        assert_eq!(pts.len(), 2, "{direction:?}: {pts:?}");
        assert_eq!(pts[0].1, pts[1].1);
        if direction == Direction::TopBottom {
            assert!(label.y > pts[0].1);
        }
        assert!(n[1].x + n[1].w < n[2].x || n[2].x + n[2].w < n[1].x);
    }
}

#[test]
fn lines_along_a_row_between_the_same_boxes_run_side_by_side() {
    for edges in [[line(0, 1), line(1, 0)], [line(0, 1), line(0, 1)]] {
        let out = ranked(&boxes(2), &edges, Rank::Same, &[0, 1]);
        let n = &out.nodes;
        let (p, q) = (&out.edges[0].points, &out.edges[1].points);
        assert!(p.len() == 2 && q.len() == 2, "{p:?} {q:?}");
        assert!((p[0].1 - q[0].1).abs() >= APART - 0.01, "{p:?} {q:?}");
        for y in [p[0].1, q[0].1] {
            assert!(n[0].y < y && y < n[0].y + n[0].h);
        }
    }
}

#[test]
fn a_line_along_a_row_between_boxes_hardly_side_by_side_goes_round_under() {
    let nodes = [
        InNode { parent: None, w: 100.0, h: 20.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
    ];
    let out = ranked(&nodes, &[line(0, 1)], Rank::Same, &[0, 1]);
    assert!(out.edges[0].points.len() > 2, "{:?}", out.edges[0].points);
}

#[test]
fn a_box_with_only_lines_along_its_row_stays_by_them() {
    // Top over three boxes of one row, and a fourth only joined to the
    // last of them, by lines along the row both ways, one with words.
    let mut edges = [line(0, 1), line(0, 2), line(0, 3), line(3, 4), line(4, 3)];
    edges[3].label_w = 50.0;
    edges[3].label_h = 14.0;
    let out = ranked(&boxes(5), &edges, Rank::Same, &[1, 2, 3, 4]);
    let n = &out.nodes;
    let gap = (n[4].x - (n[3].x + n[3].w)).max(n[3].x - (n[4].x + n[4].w));
    assert!(gap <= 50.0 + 2.0 * LABEL_GAP + 0.5, "{gap}: {n:?}");
    assert_eq!(out.edges[3].points.len(), 2);
}

#[test]
fn a_line_along_a_row_out_of_one_group_into_another_has_room_for_its_words() {
    // Out of two groups, one inside the other, and into a third: its words
    // between the borders, clear of all three.
    let nodes = [
        container(None, 80.0, 80.0),
        container(Some(0), 80.0, 80.0),
        InNode { parent: Some(1), w: 100.0, h: 60.0, header: None },
        container(None, 80.0, 80.0),
        InNode { parent: Some(3), w: 100.0, h: 60.0, header: None },
    ];
    let mut edges = [line(2, 4)];
    edges[0].label_w = 90.0;
    edges[0].label_h = 14.0;
    let out = ranked(&nodes, &edges, Rank::Same, &[2, 4]);
    let (n, label) = (&out.nodes, out.edges[0].label.expect("its words have a place"));
    assert_eq!(out.edges[0].points.len(), 2, "{:?}", out.edges[0].points);
    assert!([0, 1, 3].iter().all(|&g| !overlap(&label, &n[g])), "{label:?} {n:?}");
}

#[test]
fn a_line_along_a_row_goes_round_under_a_loop_in_its_way() {
    // A loop is out of the side of a box: a line straight across would
    // run into it, whichever of the two boxes is on the left.
    let edges = [line(0, 1), line(0, 0), line(1, 1)];
    let out = ranked(&boxes(2), &edges, Rank::Same, &[0, 1]);
    let n = &out.nodes;
    assert_eq!(n[0].y, n[1].y);
    let pts = &out.edges[0].points;
    assert!(pts.len() > 2 && pts.iter().all(|p| p.1 >= n[0].y + n[0].h), "{pts:?}");
}

#[test]
fn a_line_along_a_row_goes_round_under_a_box_in_its_way() {
    // A chain on one row, and a line from its first box to its last: the
    // middle one is in the way.
    let mut edges = [line(0, 1), line(1, 2), line(0, 2)];
    edges[2].label_w = 300.0;
    edges[2].label_h = 14.0;
    let out = ranked(&boxes(3), &edges, Rank::Same, &[0, 1, 2]);
    let n = &out.nodes;
    assert!(n[0].y == n[1].y && n[1].y == n[2].y, "{n:?}");
    assert!((n[0].x < n[1].x) == (n[1].x < n[2].x), "the middle box is between: {n:?}");
    // No room is made for words that cannot go between: the boxes keep
    // their usual distance.
    let (l, r) = if n[0].x < n[2].x { (0, 2) } else { (2, 0) };
    assert!(n[r].x - n[l].x <= 2.0 * (n[0].w + NODE_SEP) + 0.5, "{n:?}");
    // Beside each other, straight across; round under the middle one.
    assert_eq!(out.edges[0].points.len(), 2);
    assert_eq!(out.edges[1].points.len(), 2);
    let pts = &out.edges[2].points;
    let middle = Bounds { left: n[1].x, top: n[1].y, right: n[1].x + n[1].w, bottom: n[1].y + n[1].h };
    assert!(pts.windows(2).all(|w| !crosses(w[0], w[1], middle)), "{pts:?}");
    assert!(pts.iter().all(|p| p.1 >= n[1].y + n[1].h), "{pts:?}");
}

#[test]
fn rank_min_and_max_are_the_first_row_and_the_last() {
    // 0 -> 1 -> 2, and 3 on its own.
    let edges = [line(0, 1), line(1, 2)];
    let out = ranked(&boxes(4), &edges, Rank::Min, &[2]);
    let n = &out.nodes;
    assert!(n[2].y < n[1].y && n[2].y <= n[0].y && n[2].y == n[3].y, "{n:?}");
    // Its line still ends at it.
    let pts = &out.edges[1].points;
    assert_eq!(pts[pts.len() - 1].1, n[2].y + n[2].h);

    let out = ranked(&boxes(4), &edges, Rank::Max, &[0, 3]);
    let n = &out.nodes;
    assert!(n[0].y == n[3].y && n[0].y > n[1].y && n[0].y >= n[2].y, "{n:?}");
}

#[test]
fn rank_source_and_sink_have_their_row_to_themselves() {
    let edges = [line(0, 1), line(1, 2)];
    let out = ranked(&boxes(4), &edges, Rank::Source, &[3]);
    let n = &out.nodes;
    assert!((0..3).all(|i| n[3].y + n[3].h < n[i].y), "{n:?}");
    let out = ranked(&boxes(4), &edges, Rank::Sink, &[3]);
    let n = &out.nodes;
    assert!((0..3).all(|i| n[3].y > n[i].y + n[i].h), "{n:?}");
}

#[test]
fn rank_keeps_groups_whole_and_ignores_what_it_cannot_use() {
    // A box beside the groups and one two rows down, asked onto one
    // row; the group and the repeat among the names count for nothing.
    let mut nodes = grouped();
    let count = nodes.len();
    nodes.extend(boxes(2));
    let members: Vec<usize> = (0..count).filter(|&i| nodes[i].header.is_none()).collect();
    let edges = [line(members[0], count), line(count, count + 1)];
    let out = ranked(&nodes, &edges, Rank::Same, &[members[0], count + 1, 1, 1]);
    let n = &out.nodes;
    assert_eq!(n[members[0]].y, n[count + 1].y);
    for (i, node) in nodes.iter().enumerate() {
        if let Some(parent) = node.parent {
            assert!(inside(&n[i], &n[parent]), "{i} in {parent}: {n:?}");
        }
    }
    // A rank naming only a group, or nothing, changes nothing.
    let plain = layout(&nodes, &edges, Direction::TopBottom);
    let group = (0..count).find(|&i| nodes[i].header.is_some()).unwrap();
    for named in [vec![group], vec![]] {
        let out = ranked(&nodes, &edges, Rank::Same, &named);
        assert_eq!(out.nodes, plain.nodes);
    }
}

#[test]
fn a_loop_is_drawn_with_one_line_going_back() {
    let out = layout(&boxes(3), &[line(0, 1), line(1, 2), line(2, 0)], Direction::TopBottom);
    let n = &out.nodes;
    assert!(n[0].y < n[1].y && n[1].y < n[2].y);
    // The line back still starts at its source and ends at its target.
    let pts = &out.edges[2].points;
    assert!(pts[0].1 > pts[pts.len() - 1].1);
    assert!(n.iter().all(|r| r.x >= MARGIN - 0.01));
}

#[test]
fn a_label_gets_room_beside_its_line() {
    let edges = [InEdge { source: 0, target: 1, label_w: 80.0, label_h: 16.0 }, line(0, 2)];
    let out = layout(&boxes(3), &edges, Direction::TopBottom);
    let label = out.edges[0].label.expect("a label");
    assert_eq!((label.w, label.h), (80.0, 16.0));
    assert!(out.nodes.iter().all(|n| !overlap(n, &label)));
    assert!(label.y > out.nodes[0].y + out.nodes[0].h && label.y + label.h < out.nodes[1].y);
}

#[test]
fn a_line_into_a_group_keeps_off_its_title() {
    // A box straight over the first box in a group: the line between
    // them meets it past the end of the group's title, not through it.
    // A title is at the top of its group, whichever way lines run.
    let nodes = [
        InNode { parent: None, w: 200.0, h: 60.0, header: None },
        container(None, 160.0, 160.0),
        InNode { parent: Some(1), w: 200.0, h: 60.0, header: None },
    ];
    for (direction, edge) in [(Direction::TopBottom, line(0, 2)), (Direction::BottomTop, line(2, 0))] {
        let out = layout(&nodes, &[edge], direction);
        let (group, pts) = (&out.nodes[1], &out.edges[0].points);
        assert!(out.nodes[0].y < group.y, "{direction:?}: {:?}", out.nodes);
        let title = Bounds {
            left: group.x,
            top: group.y,
            right: group.x + 160.0 - GROUP_PAD,
            bottom: group.y + GROUP_PAD_TITLE,
        };
        assert!(pts.windows(2).all(|w| !crosses(w[0], w[1], title)), "{direction:?}: {pts:?}");
    }
}

#[test]
fn lines_into_a_box_under_titles_keep_apart_and_off_them() {
    // Three boxes over a wide one just under the titles of the group it
    // is in and the group around that, the outer one reaching past the
    // middle of the box: each line comes in past both titles, straight
    // down through them, and apart from the others.
    let nodes = [
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        container(None, 340.0, 340.0),
        container(Some(3), 220.0, 220.0),
        InNode { parent: Some(4), w: 420.0, h: 60.0, header: None },
    ];
    // Listed in another order than the boxes they come from will be in.
    let sources = [2, 0, 1];
    for direction in [Direction::TopBottom, Direction::BottomTop] {
        // Into it from above as drawn, whichever way lines run.
        let edges: Vec<InEdge> = sources
            .iter()
            .map(|&from| if direction == Direction::TopBottom { line(from, 5) } else { line(5, from) })
            .collect();
        let out = layout(&nodes, &edges, direction);
        let n = &out.nodes;
        let mut ends: Vec<(f64, f64)> = Vec::new();
        for (e, route) in out.edges.iter().enumerate() {
            let pts = &route.points;
            for (g, w) in [(3, 340.0), (4, 220.0)] {
                let title = Bounds {
                    left: n[g].x,
                    top: n[g].y,
                    right: n[g].x + w - GROUP_PAD,
                    bottom: n[g].y + GROUP_PAD_TITLE,
                };
                assert!(
                    pts.windows(2).all(|p| !crosses(p[0], p[1], title)),
                    "{direction:?} {e} over {g}: {pts:?}"
                );
            }
            let at = if direction == Direction::TopBottom { pts[pts.len() - 1] } else { pts[0] };
            assert_eq!(at.1, n[5].y, "{direction:?}: {pts:?}");
            ends.push((n[sources[e]].x, at.0));
        }
        // In the order of the boxes they come from, so they do not cross.
        ends.sort_by(|p, q| p.0.total_cmp(&q.0));
        assert!(ends.windows(2).all(|w| w[1].1 - w[0].1 > 10.0), "{direction:?}: {ends:?}");
    }
}

#[test]
fn lines_into_a_box_under_a_short_title_fan_out_as_ever() {
    // The title ends before the box's lines begin: they stay where they
    // would be, all on the box.
    let nodes = [
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        container(None, 80.0, 80.0),
        InNode { parent: Some(2), w: 200.0, h: 60.0, header: None },
        InNode { parent: Some(2), w: 300.0, h: 60.0, header: None },
    ];
    let edges = [line(0, 4), line(1, 4), line(0, 3)];
    let ranks = [InRank { rank: Rank::Same, nodes: vec![3, 4] }];
    let out = layout_spaced(&nodes, &edges, Direction::TopBottom, None, None, &ranks);
    let target = &out.nodes[4];
    for route in &out.edges[..2] {
        let end = route.points[route.points.len() - 1];
        assert_eq!(end.1, target.y);
        assert!(target.x < end.0 && end.0 < target.x + target.w, "{end:?} on {target:?}");
    }
}

#[test]
fn a_line_along_a_row_under_a_title_starts_apart_from_the_fan() {
    // Bottom to top, a wide box alone under its group's title as drawn,
    // with a line out past the title and one along its row that has to go
    // round the box between: the two leave the box at different places.
    let nodes = [
        container(None, 200.0, 200.0),
        InNode { parent: Some(0), w: 300.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
    ];
    // The line along the row out of the wide box, or into it.
    for along in [line(1, 3), line(3, 1)] {
        let into = along.target == 1;
        let edges = [line(1, 4), line(1, 2), line(2, 3), along];
        let ranks = [InRank { rank: Rank::Same, nodes: vec![1, 2, 3] }];
        let out = layout_spaced(&nodes, &edges, Direction::BottomTop, None, None, &ranks);
        let (out_of, along) = (&out.edges[0].points, &out.edges[3].points);
        assert!(along.len() > 2, "{along:?}");
        let at = if into { along[along.len() - 1] } else { along[0] };
        assert!((out_of[0].0 - at.0).abs() > 10.0, "{out_of:?} {along:?}");
    }
}

#[test]
fn a_line_into_a_box_shorter_than_its_row_keeps_off_the_title() {
    // A short box beside a tall one, just under their group's title: the
    // short one is under the title as much as the tall one.
    let nodes = [
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        container(None, 300.0, 300.0),
        InNode { parent: Some(2), w: 400.0, h: 40.0, header: None },
        InNode { parent: Some(2), w: 100.0, h: 140.0, header: None },
    ];
    let edges = [line(0, 3), line(1, 3)];
    let ranks = [InRank { rank: Rank::Same, nodes: vec![3, 4] }];
    let out = layout_spaced(&nodes, &edges, Direction::TopBottom, None, None, &ranks);
    let (n, group) = (&out.nodes, &out.nodes[2]);
    assert!(n[3].h < n[4].h && n[3].y > n[4].y, "{n:?}");
    let title = Bounds {
        left: group.x,
        top: group.y,
        right: group.x + 300.0 - GROUP_PAD,
        bottom: group.y + GROUP_PAD_TITLE,
    };
    for route in &out.edges {
        let pts = &route.points;
        assert!(pts.windows(2).all(|p| !crosses(p[0], p[1], title)), "{pts:?}");
    }
}

#[test]
fn one_line_into_a_box_under_a_title_with_little_room_past_it_keeps_off_it() {
    // The title reaches almost to the end of the box: one line has room
    // past it, however little.
    let nodes = [
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        container(None, 314.0, 314.0),
        InNode { parent: Some(1), w: 320.0, h: 60.0, header: None },
    ];
    let out = layout(&nodes, &[line(0, 2)], Direction::TopBottom);
    let group = &out.nodes[1];
    let title = Bounds {
        left: group.x,
        top: group.y,
        right: group.x + 314.0 - GROUP_PAD,
        bottom: group.y + GROUP_PAD_TITLE,
    };
    let pts = &out.edges[0].points;
    assert!(pts.windows(2).all(|p| !crosses(p[0], p[1], title)), "{pts:?} {title:?}");
    // In the middle of the room past the title, not at its edge.
    let end = pts[pts.len() - 1].0;
    assert!(end > title.right + CLEAR_BOX + 1.0, "{end} after {title:?}");
}

#[test]
fn a_line_into_a_box_a_title_reaches_past_stays_on_the_box() {
    // A small box under a title longer than the box reaches: no room past
    // the title on the box, and the line comes in where it would without
    // one, on the box.
    let nodes = [
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        container(None, 600.0, 600.0),
        InNode { parent: Some(1), w: 100.0, h: 60.0, header: None },
    ];
    let out = layout(&nodes, &[line(0, 2)], Direction::TopBottom);
    let (target, pts) = (&out.nodes[2], &out.edges[0].points);
    let end = pts[pts.len() - 1];
    assert!(target.x < end.0 && end.0 < target.x + target.w, "{end:?} on {target:?}");
}

#[test]
fn lines_into_a_box_under_a_title_with_little_room_past_it_keep_apart() {
    // Past the title there is room for the lines, but not apart: they come
    // in where they would without a title.
    let mut nodes: Vec<InNode> =
        (0..4).map(|_| InNode { parent: None, w: 100.0, h: 60.0, header: None }).collect();
    nodes.push(container(None, 300.0, 300.0));
    nodes.push(InNode { parent: Some(4), w: 320.0, h: 60.0, header: None });
    let edges: Vec<InEdge> = (0..4).map(|from| line(from, 5)).collect();
    let out = layout(&nodes, &edges, Direction::TopBottom);
    let mut ends: Vec<f64> = out.edges.iter().map(|r| r.points[r.points.len() - 1].0).collect();
    ends.sort_by(f64::total_cmp);
    assert!(ends.windows(2).all(|w| w[1] - w[0] >= FAN_GAP - 0.01), "{ends:?}");
}

#[test]
fn the_words_of_a_line_to_a_group_are_where_it_is_drawn() {
    // A line to a group whose first box is asked onto the first row: the
    // group reaches above where the line comes in, and the line stops at
    // its border. Its words are beside it, outside the group.
    let nodes = [
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        InNode { parent: None, w: 100.0, h: 60.0, header: None },
        container(None, 120.0, 120.0),
        InNode { parent: Some(3), w: 100.0, h: 60.0, header: None },
        InNode { parent: Some(3), w: 100.0, h: 60.0, header: None },
    ];
    let mut edges = [line(0, 1), line(1, 2), line(2, 3), line(4, 5)];
    edges[2].label_w = 60.0;
    edges[2].label_h = 14.0;
    let ranks = [InRank { rank: Rank::Same, nodes: vec![0, 4] }];
    let out = layout_spaced(&nodes, &edges, Direction::TopBottom, None, None, &ranks);
    let (group, label) = (&out.nodes[3], out.edges[2].label.expect("its words have a place"));
    assert!(out.nodes[4].y < out.nodes[2].y, "the group reaches above the line's source: {:?}", out.nodes);
    assert!(!overlap(&label, group), "{label:?} in {group:?}");
}

/// 0 outside; group 1 holding 2 and 3; group 4 holding 5; 6 outside.
fn grouped() -> Vec<InNode> {
    let leaf = |parent| InNode { parent, w: 100.0, h: 60.0, header: None };
    let group = |parent| container(parent, 120.0, 120.0);
    vec![leaf(None), group(None), leaf(Some(1)), leaf(Some(1)), group(None), leaf(Some(4)), leaf(None)]
}

#[test]
fn groups_hold_their_members_and_nothing_else() {
    let edges = [line(0, 2), line(2, 3), line(3, 5), line(0, 6), line(6, 5), line(2, 5)];
    for direction in [Direction::TopBottom, Direction::LeftRight, Direction::BottomTop, Direction::RightLeft]
    {
        let out = layout(&grouped(), &edges, direction);
        let n = &out.nodes;
        assert!(inside(&n[2], &n[1]) && inside(&n[3], &n[1]) && inside(&n[5], &n[4]), "{direction:?} {n:?}");
        for outsider in [0, 6] {
            assert!(!overlap(&n[outsider], &n[1]) && !overlap(&n[outsider], &n[4]), "{direction:?} {n:?}");
        }
        assert!(!overlap(&n[1], &n[4]), "{direction:?} {n:?}");
        for a in [0, 2, 3, 5, 6] {
            for b in [0, 2, 3, 5, 6] {
                assert!(a == b || !overlap(&n[a], &n[b]), "{direction:?} {a} {b} {n:?}");
            }
        }
        let all = Rect { x: 0.0, y: 0.0, w: out.width, h: out.height };
        assert!(n.iter().all(|r| inside(r, &all)));
    }
}

#[test]
fn a_line_to_a_group_stops_at_its_border() {
    let out = layout(&grouped(), &[line(0, 1), line(2, 3), line(1, 6)], Direction::TopBottom);
    let n = &out.nodes;
    let arriving = out.edges[0].points.last().copied().unwrap();
    assert!((arriving.1 - n[1].y).abs() < 0.01, "{arriving:?} {:?}", n[1]);
    assert!(arriving.0 >= n[1].x && arriving.0 <= n[1].x + n[1].w);
    let leaving = out.edges[2].points[0];
    assert!((leaving.1 - (n[1].y + n[1].h)).abs() < 0.01);
    assert!(n[0].y + n[0].h < n[1].y && n[1].y + n[1].h < n[6].y);
}

#[test]
fn a_group_is_as_wide_as_its_title_needs() {
    let mut nodes = grouped();
    nodes[4].w = 400.0;
    let out = layout(&nodes, &[line(0, 5)], Direction::TopBottom);
    assert!(out.nodes[4].w >= 400.0);
    assert!(inside(&out.nodes[5], &out.nodes[4]));
}

#[test]
fn nothing_at_all_and_nothing_connected() {
    let out = layout(&[], &[], Direction::TopBottom);
    assert_eq!((out.width, out.height), (2.0 * MARGIN, 2.0 * MARGIN));
    let out = layout(&boxes(3), &[], Direction::TopBottom);
    let n = &out.nodes;
    assert!(n[0].y == n[1].y && n[0].x + n[0].w + NODE_SEP == n[1].x, "{n:?}");
}

#[test]
fn many_boxes_do_not_overlap() {
    // A fixed tangle: 24 boxes in 4 groups, lines by arithmetic.
    let mut nodes: Vec<InNode> = (0..4).map(|_| container(None, 80.0, 80.0)).collect();
    for i in 0..24 {
        let parent = if i % 5 == 0 { None } else { Some(i % 4) };
        nodes.push(InNode {
            parent,
            header: None,
            w: 90.0 + (i * 7 % 40) as f64,
            h: 50.0 + (i * 3 % 30) as f64,
        });
    }
    let mut edges = Vec::new();
    for i in 0..24usize {
        for step in [3usize, 7, 11] {
            let j = (i * step + 5) % 24;
            if i != j && (i + step) % 3 != 0 {
                edges.push(InEdge { source: 4 + i, target: 4 + j, label_w: 40.0, label_h: 14.0 });
            }
        }
    }
    edges.push(line(0, 1));
    edges.push(line(4, 2));
    for direction in [Direction::TopBottom, Direction::LeftRight] {
        let out = layout(&nodes, &edges, direction);
        let n = &out.nodes;
        for a in 4..n.len() {
            for b in a + 1..n.len() {
                assert!(!overlap(&n[a], &n[b]), "{a} {b}");
            }
            for group in 0..4 {
                let member = nodes[a].parent == Some(group);
                assert_eq!(inside(&n[a], &n[group]), member, "{a} in {group}");
                assert!(member || !overlap(&n[a], &n[group]), "{a} over {group}");
            }
        }
        for a in 0..4 {
            for b in a + 1..4 {
                assert!(!overlap(&n[a], &n[b]), "groups {a} {b}");
            }
        }
        assert!(out.edges.iter().all(|e| e.points.len() >= 2));
        // No line goes through a box it is not a line of, and no
        // line's words lie over a box or over another line's.
        let within = |r: &Rect| Bounds {
            left: r.x + 1.0,
            top: r.y + 1.0,
            right: r.x + r.w - 1.0,
            bottom: r.y + r.h - 1.0,
        };
        for (e, route) in out.edges.iter().enumerate() {
            for other in (4..n.len()).filter(|&i| i != edges[e].source && i != edges[e].target) {
                for pair in route.points.windows(2) {
                    assert!(!crosses(pair[0], pair[1], within(&n[other])), "line {e} through {other}");
                }
            }
            let Some(label) = &route.label else { continue };
            assert!((4..n.len()).all(|i| !overlap(label, &n[i])), "words of {e} over a box");
            for later in &out.edges[e + 1..] {
                assert!(later.label.is_none_or(|l| !overlap(label, &l)), "words of {e} over words");
            }
        }
    }
}

#[test]
fn a_long_line_is_straight_where_nothing_is_in_its_way() {
    // Down a chain of four, and from the first straight to the last,
    // past the two between.
    let edges = [line(0, 1), line(1, 2), line(2, 3), line(0, 3)];
    let out = layout(&boxes(4), &edges, Direction::TopBottom);
    let n = &out.nodes;
    let pts = &out.edges[3].points;
    let (first, last) = (pts[0], pts[pts.len() - 1]);
    assert_eq!((first.1, last.1), (n[0].y + n[0].h, n[3].y));
    // Not through the boxes it passes, nor nearer them than it may be.
    for passed in [&n[1], &n[2]] {
        let near = Bounds {
            left: passed.x - CLEAR_BOX + 1.0,
            top: passed.y - CLEAR_BOX + 1.0,
            right: passed.x + passed.w + CLEAR_BOX - 1.0,
            bottom: passed.y + passed.h + CLEAR_BOX - 1.0,
        };
        assert!(pts.windows(2).all(|w| !crosses(w[0], w[1], near)), "{pts:?}");
    }
    // And little longer than the straight line between its ends.
    let length: f64 =
        pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum();
    let direct = ((last.0 - first.0).powi(2) + (last.1 - first.1).powi(2)).sqrt();
    assert!(length < direct * 1.08, "{length} for {direct}: {pts:?}");
    // It turns only to leave one box and to arrive at the other: no
    // corner between is a turn back the other way.
    let turns = pts
        .windows(3)
        .filter(|w| {
            let cross = (w[1].0 - w[0].0) * (w[2].1 - w[1].1) - (w[1].1 - w[0].1) * (w[2].0 - w[1].0);
            cross.abs() > 1e-6
        })
        .count();
    assert!(turns <= 4, "{turns} turns: {pts:?}");
}

#[test]
fn interleaved_loops_share_each_box_in_input_order() {
    let edges = [
        InEdge { source: 0, target: 0, label_w: 48.0, label_h: 12.0 },
        line(1, 1),
        line(0, 1),
        InEdge { source: 0, target: 0, label_w: 24.0, label_h: 16.0 },
    ];
    for direction in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft]
    {
        let out = layout(&boxes(2), &edges, direction);
        let horizontal = direction.is_horizontal();
        for (index, fraction) in [(0, 0.25), (1, 0.5), (3, 0.75)] {
            let fraction = match direction {
                Direction::BottomTop | Direction::RightLeft => 1.0 - fraction,
                _ => fraction,
            };
            let edge = &edges[index];
            let node = out.nodes[edge.source];
            let route = &out.edges[index];
            let p = &route.points;
            let middle = if horizontal { node.x + node.w * fraction } else { node.y + node.h * fraction };
            assert_eq!(p.len(), 4);
            if horizontal {
                assert_eq!(p[0].1, node.y + node.h);
                assert_eq!((p[0].0 + p[3].0) / 2.0, middle);
            } else {
                assert_eq!(p[0].0, node.x + node.w);
                assert_eq!((p[0].1 + p[3].1) / 2.0, middle);
            }
            if index == 1 {
                assert!(route.label.is_none());
                continue;
            }
            let label = route.label.unwrap();
            assert_eq!((label.w, label.h), (edge.label_w, edge.label_h));
            if horizontal {
                assert_eq!(label.y, node.y + node.h + LOOP + LABEL_GAP);
                assert_eq!(label.x + label.w / 2.0, middle);
            } else {
                assert_eq!(label.x, node.x + node.w + LOOP + LABEL_GAP);
                assert_eq!(label.y + label.h / 2.0, middle);
            }
        }
    }
}

#[test]
fn group_loops_attach_to_the_visible_border() {
    let nodes = [container(None, 140.0, 80.0), InNode { parent: Some(0), w: 80.0, h: 60.0, header: None }];
    let edges = [line(0, 0), line(1, 1), InEdge { source: 0, target: 0, label_w: 44.0, label_h: 12.0 }];
    let out = layout(&nodes, &edges, Direction::TopBottom);
    let group = out.nodes[0];
    for i in [0, 2] {
        let p = &out.edges[i].points;
        assert_eq!(p[0].0, group.x + group.w);
        assert_eq!(p[3].0, group.x + group.w);
    }
    assert_eq!(out.edges[2].label.unwrap().y + 6.0, group.y + group.h * 0.75);
}

#[test]
fn one_placeholder_can_be_below_both_ends_or_between_them() {
    let edges = [line(0, 1), line(1, 2)];
    let (mut g, inputs) = Graph::build(&boxes(3), &edges, Direction::TopBottom, None, None);
    g.rank_together(&[InRank { rank: Rank::Same, nodes: vec![0, 1] }], &inputs.placed);
    g.break_cycles();
    g.rank();
    g.across(&edges);
    g.spans();
    g.fill_in(&edges);

    let along = &g.edges[0];
    let between = &g.edges[1];
    let &[a] = along.placeholders() else { panic!("expected one placeholder below the row") };
    let &[b] = between.placeholders() else { panic!("expected one placeholder between rows") };
    assert_eq!(along.hops().collect::<Vec<_>>(), [(0, a), (1, a)]);
    assert_eq!(between.hops().collect::<Vec<_>>(), [(1, b), (b, 2)]);
}

#[test]
fn only_drawn_lines_with_distinct_ends_cross() {
    // In left-to-right order, 0 -> 4 crosses both copies of 1 -> 3.
    // The constraint 1 -> 2 pulls the average left without adding crossings.
    let edges = [line(0, 4), line(0, 3), line(1, 3), line(1, 3), line(1, 2)];
    let (mut g, _) = Graph::build(&boxes(5), &edges, Direction::TopBottom, None, None);
    g.edges[4].input = None;
    g.ranks = vec![vec![0, 1], vec![2, 3, 4]];
    for node in &mut g.nodes[2..] {
        node.rank = 1;
    }
    let (up, down) = g.neighbours();
    let mut pos = [0.0; 5];
    number(&g.ranks, &mut pos);
    assert_eq!(down[1].average(&pos, pos[1]), 2.0 / 3.0);
    assert_eq!(up[2].average(&pos, pos[2]), 1.0);
    let mut left = Vec::new();
    assert_eq!(g.crossings(&down, &pos, &mut left), 2);
    g.swap_neighbours(&up, &down, &mut pos);
    assert_eq!(g.ranks[0], [1, 0]);
    assert_eq!(g.crossings(&down, &pos, &mut left), 0);
}

#[test]
fn a_swap_must_reduce_crossings_above_and_below_in_total() {
    // Keep the outer pairs in separate groups so only the middle pair can swap.
    let mut nodes = boxes(6);
    nodes.insert(0, container(None, 140.0, 80.0));
    nodes[1].parent = Some(0);
    nodes[5].parent = Some(0);
    let edges = [line(1, 4), line(2, 3), line(3, 5), line(4, 6)];
    let (mut g, _) = Graph::build(&nodes, &edges, Direction::TopBottom, None, None);
    g.ranks = vec![vec![0, 1], vec![2, 3], vec![4, 5]];
    for (i, node) in g.nodes.iter_mut().enumerate() {
        node.rank = (i / 2) as i32;
    }
    let (up, down) = g.neighbours();
    let mut pos = [0.0; 6];
    number(&g.ranks, &mut pos);
    g.swap_neighbours(&up, &down, &mut pos);
    assert_eq!(g.ranks[1], [2, 3]);
}

#[test]
fn an_outer_group_follows_its_childs_minimum_width() {
    let nodes = [
        container(None, 100.0, 100.0),
        container(Some(0), 320.0, 320.0),
        InNode { parent: Some(1), w: 80.0, h: 60.0, header: None },
    ];
    let out = layout(&nodes, &[], Direction::TopBottom);
    let (outer, inner) = (out.nodes[0], out.nodes[1]);
    assert!((inner.w - 320.0).abs() < 0.01);
    assert!((inner.x - outer.x - GROUP_PAD).abs() < 0.01);
    assert!((outer.w - inner.w - 2.0 * GROUP_PAD).abs() < 0.01);
}

#[test]
fn settling_respects_the_tightest_gap_on_each_side() {
    let mut gaps = Separations::new(5);
    gaps.push((0, 2, 25.0));
    gaps.push((1, 2, 10.0));
    gaps.push((2, 3, 15.0));
    gaps.push((2, 4, 40.0));
    let mut x = [0.0, 20.0, 35.0, 60.0, 80.0];
    let space = gaps.space(2, &x).unwrap();
    assert_eq!((space.lo, space.hi), (30.0, 40.0));
    x[4] = 65.0;
    assert!(gaps.space(2, &x).is_none());
}

#[test]
fn a_cycle_keeps_every_variable_in_the_placement_order() {
    let mut gaps = Separations::new(4);
    gaps.push((0, 1, 10.0));
    gaps.push((1, 0, 10.0));
    gaps.push((1, 2, 10.0));
    assert_eq!(gaps.order(), [3, 0, 1, 2]);
}

#[test]
fn nested_groups_each_reserve_title_space_above_their_contents() {
    let nodes = [
        container(None, 80.0, 80.0),
        container(Some(0), 80.0, 80.0),
        InNode { parent: Some(1), w: 120.0, h: 80.0, header: None },
    ];
    for direction in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft]
    {
        let out = layout(&nodes, &[], direction);
        for pair in out.nodes.windows(2) {
            let (outer, inner) = (&pair[0], &pair[1]);
            assert_eq!(inner.y - outer.y, GROUP_PAD_TITLE, "{direction:?}");
            assert_eq!(inner.x - outer.x, GROUP_PAD, "{direction:?}");
            assert_eq!(outer.x + outer.w - inner.x - inner.w, GROUP_PAD, "{direction:?}");
            assert_eq!(outer.y + outer.h - inner.y - inner.h, GROUP_PAD, "{direction:?}");
        }
    }
}

#[test]
fn a_shared_destination_should_not_split_a_separate_branch() {
    // A and C share X, but B and its private destination Y start between
    // them. Moving B and Y together clears the crossing.
    let edges = [line(0, 3), line(1, 4), line(2, 3), line(2, 5)];
    let out = layout(&boxes(6), &edges, Direction::TopBottom);
    let x = |i: usize| out.nodes[i].x;
    assert!((x(1) < x(0) && x(1) < x(2)) || (x(1) > x(0) && x(1) > x(2)), "{:?}", out.nodes);
    assert_eq!(x(1) < x(0), x(4) < x(3));
}

#[test]
fn sibling_groups_follow_their_external_neighbours_in_every_row() {
    let mut nodes = vec![container(None, 100.0, 80.0), container(None, 100.0, 80.0)];
    nodes.extend(boxes(6));
    for (i, node) in nodes[4..].iter_mut().enumerate() {
        node.parent = Some(i % 2);
    }
    // Only the first member of each group has an external connection.
    // The other two members must switch sides with their groups.
    let (mut g, _) = Graph::build(&nodes, &[line(2, 5), line(3, 4)], Direction::TopBottom, None, None);
    g.ranks = vec![vec![0, 1], vec![2, 3], vec![4, 5]];
    for (i, n) in g.nodes.iter_mut().enumerate() {
        n.x = (i % 2) as f64 * 200.0;
        n.rank = (i / 2) as i32;
    }
    assert!(g.align_branches());
    assert_eq!(g.ranks, [vec![0, 1], vec![3, 2], vec![5, 4]]);
}

#[test]
fn empty_layout_has_only_the_margins_and_no_retry() {
    let ranked = Ranked::new(&[], &[], Direction::TopBottom, None, None, &[]);
    let first = layout_spaced(&[], &[], Direction::TopBottom, None, None, &[]);
    assert_eq!((first.width, first.height), (2.0 * MARGIN, 2.0 * MARGIN));
    assert!(ranked.pack(Packing::Compact).is_none());
    assert!(ranked.pack(Packing::Local).is_none());
    assert!(ranked.pack(Packing::Columns).is_none());
}

#[test]
fn packing_preserves_nested_group_arrows_and_defers_to_explicit_ranks() {
    let mut nodes =
        vec![container(None, 120.0, 90.0), container(None, 120.0, 90.0), container(Some(1), 120.0, 90.0)];
    nodes.extend(boxes(4));
    for (i, n) in nodes[3..].iter_mut().enumerate() {
        n.parent = Some(if i < 2 { 0 } else { 2 });
    }
    let mut edges = vec![line(3, 4), line(5, 6), line(3, 2), line(4, 6)];
    edges[2].label_w = 50.0;
    edges[2].label_h = 14.0;
    let ranked = Ranked::new(&nodes, &edges, Direction::LeftRight, None, None, &[]);
    let packed = ranked.pack(Packing::Compact).map(|draft| draft.output()).unwrap();
    assert!(inside(&packed.nodes[2], &packed.nodes[1]));
    assert!(inside(&packed.nodes[5], &packed.nodes[2]));
    let arrow = &packed.edges[2];
    assert!(arrow.label.is_some());
    let target = packed.nodes[2];
    let &(x, y) = arrow.points.last().unwrap();
    assert!(x >= target.x - 0.01 && x <= target.x + target.w + 0.01);
    assert!((y - target.y).abs() < 0.01 || (y - target.y - target.h).abs() < 0.01);
    let rules = [InRank { rank: Rank::Same, nodes: vec![4, 6] }];
    let ranked = Ranked::new(&nodes, &edges, Direction::LeftRight, None, None, &rules);
    let fixed = layout_spaced(&nodes, &edges, Direction::LeftRight, None, None, &rules);
    assert_eq!(fixed.nodes[4].x, fixed.nodes[6].x);
    assert!(ranked.pack(Packing::Compact).is_none());
    assert!(ranked.pack(Packing::Local).is_none());
    assert!(ranked.pack(Packing::Columns).is_none());
}

#[test]
fn packing_keeps_the_exit_to_a_nested_group_opposite_the_arrival() {
    // A -> B -> C -> D, with a second link from B into the nested group
    // containing X -> Y. Packing brings X level with B.
    let mut nodes =
        vec![container(None, 120.0, 90.0), container(None, 120.0, 90.0), container(Some(1), 120.0, 90.0)];
    nodes.extend(boxes(7));
    for (node, parent) in nodes[3..].iter_mut().zip([0, 0, 0, 0, 2, 2, 1]) {
        node.parent = Some(parent);
    }
    let mut edges = vec![line(3, 4), line(4, 5), line(5, 6), line(7, 8), line(8, 9), line(4, 2)];
    edges[5].label_w = 70.0;
    edges[5].label_h = 14.0;
    for dir in [Direction::LeftRight, Direction::RightLeft, Direction::TopBottom, Direction::BottomTop] {
        let ranked = Ranked::new(&nodes, &edges, dir, None, None, &[]);
        let packed = ranked.pack(Packing::Compact).map(|draft| draft.output()).unwrap();
        let source = packed.nodes[4];
        let forward = |(x, y): (f64, f64)| match dir {
            Direction::LeftRight => x - source.x - source.w,
            Direction::RightLeft => source.x - x,
            Direction::TopBottom => y - source.y - source.h,
            Direction::BottomTop => source.y - y,
        };
        let arrow = &packed.edges[5];
        assert!(arrow.label.is_some());
        assert!(forward(arrow.points[0]).abs() < 0.01, "{dir:?}");
        assert!(forward(arrow.points[1]) > 0.0, "{dir:?}");
    }
}

#[test]
fn local_rows_do_not_charge_both_containers_for_each_large_box() {
    let mut nodes =
        vec![container(None, 120., 90.), container(None, 120., 90.), container(Some(1), 120., 90.)];
    nodes.extend(boxes(4));
    for (n, c) in nodes[3..].iter_mut().zip([0, 0, 2, 2]) {
        n.parent = Some(c);
    }
    for i in [3, 6] {
        nodes[i].w = 240.;
        nodes[i].h = 200.;
    }
    let edges = [line(3, 4), line(5, 6)];
    for dir in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft] {
        let ranked = Ranked::new(&nodes, &edges, dir, None, None, &[]);
        let shared = layout_spaced(&nodes, &edges, dir, None, None, &[]);
        let local = ranked.pack(Packing::Local).map(|draft| draft.output()).unwrap();
        assert!(local.width * local.height < shared.width * shared.height, "{dir:?}");
        assert!(!overlap(&local.nodes[0], &local.nodes[1]));
        for (i, n) in nodes.iter().enumerate() {
            if let Some(c) = n.parent {
                assert!(inside(&local.nodes[i], &local.nodes[c]));
            }
        }
    }
}

#[test]
fn parallel_targets_can_move_together() {
    let mut nodes = vec![container(None, 120., 90.), container(None, 120., 90.), container(None, 120., 90.)];
    nodes.extend(boxes(6));
    for (n, c) in nodes[3..].iter_mut().zip([0, 0, 1, 1, 2, 2]) {
        n.parent = Some(c);
    }
    let edges = [line(3, 4), line(5, 6), line(7, 8), line(3, 5), line(3, 7)];
    let ranked = Ranked::new(&nodes, &edges, Direction::TopBottom, None, None, &[]);
    let pair = ranked.pack(Packing::Compact).map(|draft| draft.output()).unwrap();
    assert_ne!(pair.nodes[5].y, pair.nodes[7].y);
    let local = ranked.pack(Packing::Local).map(|draft| draft.output()).unwrap();
    for i in [5, 7] {
        assert_eq!(local.nodes[3].y, local.nodes[i].y);
        assert!(local.nodes[i].y < local.nodes[i + 1].y);
    }
}

#[test]
fn banking_platform_packs_independent_services_beside_the_audit_pipeline() {
    let mut nodes: Vec<_> = (0..5).map(|_| container(None, 120., 90.)).collect();
    nodes.extend(boxes(13));
    for (node, parent) in nodes[5..].iter_mut().zip([0, 0, 1, 1, 2, 2, 3, 3, 3, 4, 4, 4, 4]) {
        node.parent = Some(parent);
    }
    let edges = [(10, 12), (6, 5), (5, 7), (6, 7), (6, 14), (14, 15), (15, 16), (16, 17), (10, 16)]
        .map(|(a, b)| line(a, b));
    let ranked = Ranked::new(&nodes, &edges, Direction::LeftRight, None, None, &[]);
    let first = layout_spaced(&nodes, &edges, Direction::LeftRight, None, None, &[]);
    let packed = ranked.pack(Packing::Columns).map(|draft| draft.output()).unwrap();
    assert!(packed.nodes[1].w < first.nodes[1].w);
    assert_eq!(packed.nodes[7].x, packed.nodes[8].x);
    assert_eq!(packed.nodes[11].x, packed.nodes[12].x);
    assert!(packed.nodes[14..].windows(2).all(|w| w[0].x < w[1].x));
    for (i, n) in nodes.iter().enumerate().skip(5) {
        assert!(inside(&packed.nodes[i], &packed.nodes[n.parent.unwrap()]));
    }
}

#[test]
fn joining_a_pipeline_input_and_output_keeps_the_pipeline_forward() {
    let mut nodes = vec![container(None, 120., 90.), container(None, 120., 90.)];
    nodes.extend(boxes(4));
    for (node, parent) in nodes[2..].iter_mut().zip([0, 0, 1, 1]) {
        node.parent = Some(parent);
    }
    // The pipeline's last step is declared first. Joining 4 and 5 closes
    // a loop in which the depth-first walk reaches the internal edge last.
    let edges = [line(5, 3), line(3, 2), line(2, 4)];
    let ranked = Ranked::new(&nodes, &edges, Direction::TopBottom, None, None, &[]);
    let first = layout_spaced(&nodes, &edges, Direction::TopBottom, None, None, &[]);
    let packed = ranked.pack(Packing::Columns).map(|draft| draft.output()).unwrap_or(first);
    assert!(packed.nodes[3].y < packed.nodes[2].y);
}

#[test]
fn banking_observability_keeps_short_links_straight_beside_a_long_link() {
    let mut nodes = vec![container(None, 120., 90.)];
    nodes.extend(boxes(5));
    for n in &mut nodes[2..] {
        n.parent = Some(0);
        n.w = 240.;
    }
    let edges = [(2, 1), (3, 2), (3, 4), (1, 5), (5, 4)].map(|(a, b)| InEdge {
        label_w: 64.,
        label_h: 15.,
        ..line(a, b)
    });
    let out = layout(&nodes, &edges, Direction::TopBottom);
    for i in [1, 4] {
        let points = &out.edges[i].points;
        assert!(points.iter().all(|p| p.0 == points[0].0), "{points:?}");
    }
}

#[test]
fn banking_infrastructure_pairs_workers_inside_nested_boundaries() {
    let mut nodes = vec![container(None, 120., 90.), container(Some(0), 120., 90.)];
    nodes.extend(boxes(5));
    for n in &mut nodes[2..] {
        n.parent = Some(1);
    }
    // Policy, controller, two workers and a gateway, each linked to all later boxes.
    let edges = (2..7).flat_map(|i| (i + 1..7).map(move |j| line(i, j))).collect::<Vec<_>>();
    for dir in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft] {
        let ranked = Ranked::new(&nodes, &edges, dir, None, None, &[]);
        let first = layout_spaced(&nodes, &edges, dir, None, None, &[]);
        let packed = ranked.pack(Packing::Balance).map(|draft| draft.output()).unwrap();
        let rank = |n: &Rect| if dir.is_horizontal() { n.x } else { n.y };
        assert_ne!(rank(&first.nodes[4]), rank(&first.nodes[5]));
        assert_eq!(rank(&packed.nodes[4]), rank(&packed.nodes[5]));
        assert!(inside(&packed.nodes[1], &packed.nodes[0]));
        assert!(packed.nodes[2..].iter().all(|n| inside(n, &packed.nodes[1])));
        assert!(!overlap(&packed.nodes[4], &packed.nodes[5]));
    }
    let ranks = [InRank { rank: Rank::Same, nodes: vec![3, 4] }];
    let ranked = Ranked::new(&nodes, &edges, Direction::TopBottom, None, None, &ranks);
    assert!(ranked.pack(Packing::Balance).is_none());
    // A single bypass over a pipeline does not make its steps peers.
    let pipeline = [line(2, 3), line(3, 4), line(4, 5), line(5, 6), line(2, 6)];
    let ranked = Ranked::new(&nodes, &pipeline, Direction::TopBottom, None, None, &[]);
    assert!(ranked.pack(Packing::Balance).is_none());
}

#[test]
fn balanced_rows_keep_linked_pairs_in_reading_order() {
    let mut nodes = vec![container(None, 120., 90.)];
    nodes.extend(boxes(5));
    for n in &mut nodes[1..5] {
        n.parent = Some(0);
    }
    let pipeline = [line(1, 2), line(1, 3), line(1, 4), line(2, 3), line(3, 4), line(4, 5)];
    let detour = [line(1, 2), line(1, 4), line(2, 5), line(5, 3), line(3, 4)];
    for dir in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft] {
        for (edges, pairs) in [(&pipeline[..], [(1, 2), (3, 4)]), (&detour[..], [(1, 2), (2, 5)])] {
            let ranked = Ranked::new(&nodes, edges, dir, None, None, &[]);
            let packed = ranked.pack(Packing::Balance).map(|draft| draft.output()).unwrap();
            for (a, b) in pairs {
                let (a, b) = (packed.nodes[a], packed.nodes[b]);
                if dir.is_horizontal() {
                    assert_eq!(a.x, b.x);
                    assert!(a.y < b.y);
                } else {
                    assert_eq!(a.y, b.y);
                    assert!(a.x < b.x);
                }
            }
            assert!(!overlap(&packed.nodes[0], &packed.nodes[5]));
        }
    }
}

#[test]
fn a_lane_must_fit_every_row_between_its_endpoints() {
    let mut cons = Separations::new(6);
    for i in 0..3 {
        cons.push((3, i, 10.));
        cons.push((i, 4, 10.));
    }
    cons.push((0, 5, EDGE_SEP));
    let mut x = [20., 30., 40., 0., 100., 60.];
    let lane = cons.lane(&[0, 1, 2], &x).unwrap();
    assert_eq!((lane.lo, lane.hi), (10., 60. - EDGE_SEP));
    x[5] = 30.;
    assert!(cons.lane(&[0, 1, 2], &x).is_none());
}

#[test]
fn busy_caption_rows_use_existing_space_before_adding_more() {
    let nodes = boxes(6);
    let edges = [0, 1, 2].map(|i| InEdge { label_w: 32., label_h: 16., ..line(i, i + 3) });
    let gap = |requested| {
        let out = layout_spaced(&nodes, &edges, Direction::TopBottom, requested, None, &[]);
        out.nodes[3].y - out.nodes[0].y - out.nodes[0].h - edges[0].label_h
    };
    assert!(gap(None) > RANK_SEP);
    assert_eq!(gap(Some(30.)), 30.);
    assert_eq!(gap(Some(RANK_SEP)), RANK_SEP);
    assert_eq!(gap(Some(140.)), 140.);
}
