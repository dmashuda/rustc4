use super::super::{GROUP_PAD, GROUP_PAD_TITLE, tests::container};
use super::*;
use c4_model::Direction;

#[test]
fn crossing_a_rectangle_and_rounding_a_corner() {
    let r = Bounds { left: 10.0, top: 10.0, right: 20.0, bottom: 20.0 };
    assert!(crosses((0.0, 0.0), (30.0, 30.0), r));
    assert!(crosses((15.0, 0.0), (15.0, 12.0), r));
    assert!(!crosses((0.0, 0.0), (9.0, 30.0), r));
    assert!(!crosses((0.0, 25.0), (30.0, 25.0), r));
    assert!(!crosses((0.0, 0.0), (5.0, 5.0), r));
    // A long straight gets a corner near each end; a short one is left.
    let path = stroke::rounded(&[(0.0, 0.0), (0.0, 100.0), (30.0, 100.0)], CORNER);
    assert_eq!(path, [(0.0, 0.0), (0.0, CORNER), (0.0, 100.0 - CORNER), (0.0, 100.0), (30.0, 100.0)]);
}

/// Two boxes facing each other, with a label placeholder below the row.
fn row() -> (Graph, Draft) {
    let (mut g, _) = Graph::build(&[], &[], Direction::TopBottom, None, None);
    let a = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    let b = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    g.nodes[b].x = 200.0;
    let m = g.add(Kind::Label, 0, LABEL_GAP, 40.0 + 2.0 * LABEL_GAP, 14.0);
    g.nodes[m].x = 80.0;
    g.nodes[m].y = 90.0;
    let draft = Draft {
        a,
        b,
        input: 0,
        flat: true,
        reversed: false,
        pts: vec![(0.0, 30.0), (0.0, 90.0), (80.0, 90.0), (80.0, 65.0), (200.0, 30.0)],
        kept: vec![],
        words: Some((m, 2..3)),
    };
    (g, draft)
}

#[test]
fn a_clear_offset_beats_a_crossing_at_the_middle() {
    let (g, mut draft) = row();
    // The crossing is outside the label. Both shifted lines are clear.
    let lines = vec![draft.pts.clone(), vec![(60.0, -5.0), (60.0, 5.0)]];
    let mut router = Router::new(&g, vec![], lines, vec![0.0; 3], vec![(0, 1)]);
    let (_, route) = router.settle(0, &mut draft);
    assert_eq!(route.points, [(50.0, -APART), (150.0, -APART)]);
    let label = route.label.unwrap();
    assert_eq!(label.y + label.h, -APART - LABEL_GAP);
}

#[test]
fn blocked_labels_leave_the_original_route_and_placeholder_intact() {
    let (g, mut draft) = row();
    let lines = vec![draft.pts.clone(), vec![(100.0, -50.0), (100.0, 50.0)]];
    let mut router = Router::new(&g, vec![], lines, vec![0.0; 3], vec![(0, 1)]);
    let boxes = router.boxes.clone();
    let original = draft.pts.clone();
    let (_, route) = router.settle(0, &mut draft);
    assert_eq!(route.points, original);
    assert_eq!(route.label.unwrap().y, 83.0);
    assert_eq!(router.boxes, boxes);
}

/// A direct route down the middle, or a bend through the placeholder.
fn between_rows(half_width: f64, other: Vec<Point>) -> Candidate {
    let (mut g, _) = Graph::build(&[], &[], Direction::TopBottom, None, None);
    let a = g.add(Kind::Real, 0, half_width, half_width, 60.0);
    let b = g.add(Kind::Real, 0, half_width, half_width, 60.0);
    g.nodes[b].y = 200.0;
    let m = g.add(Kind::Label, 0, LABEL_GAP, 40.0 + 2.0 * LABEL_GAP, 14.0);
    g.nodes[m].x = 35.0;
    g.nodes[m].y = 100.0;
    let mut d = Draft {
        a,
        b,
        input: 0,
        flat: false,
        reversed: false,
        pts: vec![(0.0, 30.0), (0.0, 44.0), (35.0, 93.0), (35.0, 107.0), (0.0, 156.0), (0.0, 170.0)],
        kept: vec![0, 1, 4, 5],
        words: Some((m, 2..4)),
    };
    let lines = vec![d.pts.clone(), other];
    Router::new(&g, vec![], lines, vec![0.0; 3], vec![(0, 1)]).choose(0, &mut d)
}

#[test]
fn a_label_can_switch_sides_without_widening_the_drawing() {
    let other = vec![(20.0, 90.0), (20.0, 110.0)];
    let wide = between_rows(100.0, other.clone());
    assert!(wide.pts.iter().all(|p| p.0 == 0.0));
    let label = wide.label.unwrap();
    assert_eq!(label.text.right, -LABEL_GAP);
    assert_eq!(label.text.left, -LABEL_GAP - 40.0);
    assert_eq!(label.reserved.right, -2.0);
    let narrow = between_rows(40.0, other);
    assert_eq!(narrow.label.unwrap().text.left, 35.0 + LABEL_GAP);
}

#[test]
fn a_short_bend_can_avoid_a_crossing_between_rows() {
    let clear = between_rows(100.0, vec![]);
    assert_eq!(clear.label.unwrap().text.left, LABEL_GAP);
    let blocked = between_rows(100.0, vec![(-10.0, 70.0), (10.0, 70.0)]);
    assert_eq!(blocked.label.unwrap().text.left, 35.0 + LABEL_GAP);
    assert!(blocked.pts.contains(&(35.0, 93.0)));
}

#[test]
fn label_clearance_includes_bends_inside_the_band() {
    let band = Bounds { left: 0.0, right: 40.0, top: 5.0, bottom: 15.0 };
    let span = extent(&[(0.0, 0.0), (20.0, 10.0), (-10.0, 10.0), (0.0, 20.0)], band).unwrap();
    assert_eq!((span.lo, span.hi), (-10.0, 20.0));
}

#[test]
fn a_shortcut_must_not_hide_a_nearly_parallel_return_line() {
    // Both routes avoid crossings. The shortcut runs within four
    // pixels of the other line for the entire gap between the stubs.
    let route = between_rows(100.0, vec![(-4.0, 156.0), (-4.0, 44.0)]);
    assert!(route.pts.contains(&(35.0, 93.0)));
    assert_eq!(route.label.unwrap().text.left, 35.0 + LABEL_GAP);
}

#[test]
fn a_blocked_middle_lane_leaves_the_first_clear_offset() {
    let (g, mut draft) = row();
    draft.words = None;
    let mut router = Router::new(&g, vec![], vec![], vec![0.0; 3], vec![(0, 1)]);
    router.boxes.push((Bounds { left: 90.0, right: 110.0, top: -4.0, bottom: 4.0 }, 3));
    let route = router.choose(0, &mut draft);
    assert_eq!(route.pts, [(50.0, -APART), (150.0, -APART)]);
}

#[test]
fn only_between_rows_can_a_blocked_shortcut_go_to_repair() {
    let (g, mut draft) = row();
    let router = Router::new(&g, vec![], vec![], vec![0.0; 3], vec![(0, 1)]);
    // Both paths pass through the first box.
    let routes = || [0.0, 5.0].map(|y| Candidate { pts: vec![(0.0, y), (150.0, y)], label: None });
    assert!(router.best(0, &draft, routes()).is_none());
    draft.flat = false;
    let repair = router.best(0, &draft, routes()).unwrap();
    assert_eq!(repair.pts, routes()[0].pts);
}

#[test]
fn a_title_gap_must_fit_the_whole_fan() {
    let space = Interval { lo: 20.0, hi: 20.0 + 3.0 * FAN_GAP };
    let ports = space.ports(2, FAN_GAP).unwrap();
    assert_eq!([ports(0), ports(1)], [20.0 + FAN_GAP, 20.0 + 2.0 * FAN_GAP]);
    assert!(space.ports(3, FAN_GAP).is_none());
    let narrow = Interval { lo: 20.0, hi: 24.0 };
    assert_eq!(narrow.ports(1, FAN_GAP).unwrap()(0), 22.0);
}

#[test]
fn short_boxes_reach_the_row_boundary_before_turning() {
    let (mut g, draft) = row();
    let (a, b) = (draft.a, draft.b);
    g.nodes[b].rank = 1;
    g.nodes[b].y = 200.0;
    g.set = vec![a, b];
    g.edges.push(Edge {
        from: a,
        to: b,
        input: Some(0),
        reversed: false,
        minlen: 1,
        weight: 1.0,
        chain: Chain::Between(Vec::new()),
    });
    let bands = [Interval { lo: -60.0, hi: 60.0 }, Interval { lo: 140.0, hi: 260.0 }];
    let ports = g.ports(1, &bands, &[]);
    let line = g.draft(&g.edges[0], 0, &bands, ports.ends[0]);
    assert_eq!(
        line.pts,
        [
            (32.0, 30.0),
            (32.0, 30.0 + STUB),
            (32.0, 60.0),
            (168.0, 140.0),
            (168.0, 170.0 - STUB),
            (168.0, 170.0)
        ]
    );
    assert_eq!(line.kept, [0, 1, 4, 5]);
}

#[test]
fn a_title_is_along_the_top_of_its_group_as_drawn_whichever_way() {
    // Where the layout keeps a group's title, turned the way lines run, is
    // where it is drawn: at the group's top left, 16 in and as tall as the
    // room kept for it, and to 8 past the words.
    let nodes = [container(None, 200.0, 200.0)];
    for direction in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft]
    {
        let (mut g, _) = Graph::build(&nodes, &[], direction, None, None);
        let cluster = &mut g.clusters[1];
        (cluster.left, cluster.top, cluster.right, cluster.bottom) = (40.0, 60.0, 440.0, 360.0);
        let turn = g.turn;
        let drawn = turn.rect(cluster.bounds());
        let title = turn.rect(Group::new(&g, 1).header);
        assert_eq!((title.x, title.y), (drawn.x, drawn.y), "{direction:?}: {title:?} in {drawn:?}");
        assert_eq!((title.w, title.h), (200.0 - GROUP_PAD, GROUP_PAD_TITLE), "{direction:?}");
    }
}

#[test]
fn facing_ports_align_beside_fixed_words_only_in_a_clear_lane() {
    let (mut g, _) = Graph::build(&[], &[], Direction::RightLeft, None, None);
    let a = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    let b = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    g.nodes[b].y = 200.0;
    g.nodes[b].x = 20.0;
    let edge = Edge {
        from: a,
        to: b,
        input: Some(0),
        minlen: 1,
        weight: 1.0,
        reversed: true,
        chain: Chain::Between(vec![]),
    };
    let line = vec![(0.0, 30.0), (0.0, 44.0), (20.0, 156.0), (20.0, 170.0)];
    let label = g.turn.rect(Bounds { left: 12.0 + LABEL_GAP, right: 65.0, top: 92.0, bottom: 108.0 });
    let original: Vec<_> = line.iter().rev().map(|&(x, y)| g.turn.point(x, y)).collect();
    let mut route = Route { points: original.clone(), label: Some(label) };
    // A neighbouring port would be swept past even though the new line misses it.
    let lines = vec![line, vec![(1.0, 30.0), (1.0, 44.0)]];
    let mut router = Router::new(&g, vec![], lines, vec![0.0; 2], vec![]);
    router.align(0, &edge, &mut route, &[g.turn.unturn(label)]);
    assert_eq!(route.points, original);
    router.lines.pop();
    router.align(0, &edge, &mut route, &[g.turn.unturn(label)]);
    assert_eq!(route.points, [(-170.0, 12.0), (-30.0, 12.0)]);
    assert_eq!(route.label, Some(label));
    assert_eq!(router.lines[0], [(12.0, 30.0), (12.0, 170.0)]);
}

#[test]
fn alignment_keeps_clear_of_row_labels_and_group_titles() {
    let nodes = [container(None, 200.0, 200.0)];
    let (mut g, _) = Graph::build(&nodes, &[], Direction::TopBottom, None, None);
    let a = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    let b = g.add(Kind::Real, 1, 50.0, 50.0, 60.0);
    g.nodes[b].y = 200.0;
    let edge = Edge {
        from: a,
        to: b,
        input: Some(0),
        minlen: 1,
        weight: 1.0,
        reversed: false,
        chain: Chain::Between(vec![]),
    };
    let original = vec![(0.0, 30.0), (0.0, 120.0), (20.0, 156.0), (20.0, 170.0)];
    let mut route = Route { points: original.clone(), label: None };
    // The proposed column at x=10 would touch the words of a same-row link.
    let text = Bounds { left: 10.0, right: 50.0, top: 60.0, bottom: 74.0 };
    let mut router = Router::new(&g, vec![], vec![original.clone()], vec![], vec![]);
    router.align(0, &edge, &mut route, &[text]);
    assert_eq!(route.points, original);

    // Two pixels to the title are still too close. Three are enough.
    let mut group = Group::new(&g, 1);
    group.text = Bounds { left: 12.0, top: 90.0, bottom: 104.0, ..text };
    router.groups.push(group);
    router.align(0, &edge, &mut route, &[]);
    assert_eq!(route.points, original);
    router.groups[0].text.left = 13.0;
    router.align(0, &edge, &mut route, &[]);
    assert_eq!(route.points, [(10.0, 30.0), (10.0, 170.0)]);
}

#[test]
fn a_crowded_diagonal_can_slide_but_cannot_pass_another_port() {
    let (mut g, _) = Graph::build(&[], &[], Direction::TopBottom, None, None);
    let a = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    let b = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    g.nodes[b].y = 128.0;
    g.nodes[b].x = 140.0;
    let edge = Edge {
        from: a,
        to: b,
        input: Some(0),
        minlen: 1,
        weight: 1.0,
        reversed: false,
        chain: Chain::Between(vec![]),
    };
    let mut line = stroke::rounded(&[(0.0, 30.0), (0.0, 44.0), (140.0, 84.0), (140.0, 98.0)], CORNER);
    let before = line.clone();
    let lines = vec![line.clone(), vec![(0.0, 84.0), (140.0, 44.0)], vec![(8.0, 30.0), (8.0, 44.0)]];
    let mut router = Router::new(&g, vec![], lines, vec![0.0; 2], vec![]);
    router.adjust(0, &edge, &[], &mut line, Adjustment::Slide(a));
    assert_eq!(line, before);
    router.lines.pop();
    router.adjust(0, &edge, &[], &mut line, Adjustment::Slide(a));
    assert!(line[0].0 > 0.0);
    assert_eq!(line[0].0, line[1].0);
    assert_eq!(line.len(), before.len());
    assert_eq!(line[4..], before[4..]);
}

fn crossing_diagonal() -> (Graph, Edge, Vec<Vec<Point>>) {
    let (mut g, _) = Graph::build(&[], &[], Direction::TopBottom, None, None);
    let a = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    let b = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    g.nodes[b].y = 228.0;
    g.nodes[b].x = 140.0;
    let edge = Edge {
        from: a,
        to: b,
        input: Some(0),
        minlen: 1,
        weight: 1.0,
        reversed: false,
        chain: Chain::Between(vec![]),
    };
    let line = vec![(0.0, 30.0), (0.0, 44.0), (140.0, 184.0), (140.0, 198.0)];
    let lines = vec![line, vec![(0.0, 110.0), (140.0, 110.0)]];
    (g, edge, lines)
}

#[test]
fn a_slide_preserves_markers_even_with_duplicate_endpoints() {
    use c4_model::{Arrow, RelationStyle};
    let (g, mut edge, mut lines) = crossing_diagonal();
    edge.reversed = true;
    lines[0].push((140.0, 198.0));
    let mut router = Router::new(&g, vec![], lines, vec![0.0; 2], vec![]);
    let mut route = Route { points: vec![], label: None };
    router.align(0, &edge, &mut route, &[]);
    assert!(route.points.last().unwrap().0 > 0.0);
    let style = RelationStyle { head: Arrow::Normal, tail: Arrow::Normal, ..Default::default() };
    assert_eq!(stroke::finish(route.points, &style, std::iter::empty()).markers.len(), 2);
}

#[test]
fn a_slide_cannot_sweep_over_a_label_or_a_bend() {
    let (g, edge, lines) = crossing_diagonal();
    let mut router = Router::new(&g, vec![], lines, vec![0.0; 2], vec![]);
    let slide = |router: &Router, labels: &[Bounds]| {
        let mut pts = router.lines[0].clone();
        router.adjust(0, &edge, labels, &mut pts, Adjustment::Slide(edge.from));
        pts[0].0
    };
    assert_eq!(slide(&router, &[]), 28.0);
    let label = Bounds { left: 35.0, right: 38.0, top: 64.0, bottom: 74.0 };
    assert!(slide(&router, &[label]) < 28.0);
    router.lines.push(vec![(36.0, 68.0), (38.0, 70.0), (36.0, 72.0)]);
    assert!(slide(&router, &[]) < 28.0);
}

#[test]
fn coincident_ports_follow_their_approaches_and_respect_a_blocked_side() {
    // Both tips hit the left corner inset. Put the steeper line first
    // so input order alone would make the two lines cross.
    let (mut g, _) = Graph::build(&[], &[], Direction::RightLeft, None, None);
    let target = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
    g.nodes[target].y = 200.0;
    let mut lines = Vec::new();
    let mut routes = Vec::new();
    for (i, x) in [-80.0, -220.0].into_iter().enumerate() {
        let from = g.add(Kind::Real, 0, 40.0, 40.0, 60.0);
        g.nodes[from].x = x;
        g.edges.push(Edge {
            from,
            to: target,
            input: Some(i),
            minlen: 1,
            weight: 1.0,
            reversed: false,
            chain: Chain::Between(vec![]),
        });
        let line = stroke::rounded(&[(x, 30.0), (x, 44.0), (-32.0, 156.0), (-32.0, 170.0)], CORNER);
        let points = line.iter().map(|&(x, y)| g.turn.point(x, y)).collect();
        lines.push(line);
        routes.push(Some(Route { points, label: None }));
    }
    // An angled arrival cannot move, but still occupies the next slot.
    let from = g.add(Kind::Real, 0, 40.0, 40.0, 60.0);
    g.nodes[from].x = 80.0;
    g.edges.push(Edge {
        from,
        to: target,
        input: Some(2),
        minlen: 1,
        weight: 1.0,
        reversed: false,
        chain: Chain::Between(vec![]),
    });
    let mut occupied = lines.clone();
    occupied.push(vec![(80.0, 30.0), (-20.0, 170.0)]);
    let mut blocked = Router::new(&g, vec![], occupied.clone(), vec![0.0; 4], vec![]);
    routes.push(None);
    let left = Bounds { left: -47.0, right: -34.0, top: 162.0, bottom: 166.0 };
    blocked.distribute(&mut routes, &[left]);
    assert_eq!(blocked.lines, occupied);
    // Removing the outer obstacle frees six pixels near the corner.
    blocked.distribute(&mut routes, &[]);
    assert_eq!(blocked.lines[1].last(), Some(&(-38.0, 170.0)));
    blocked.lines = occupied;
    // Six pixels of spare space allow a half step, preserving the full gap.
    *blocked.lines[2].last_mut().unwrap() = (-14.0, 170.0);
    blocked.distribute(&mut routes, &[left]);
    assert_eq!(blocked.lines[0].last(), Some(&(-26.0, 170.0)));
    routes.pop();
    g.edges.pop();
    let mut router = Router::new(&g, vec![], lines.clone(), vec![0.0; 3], vec![]);
    let words = Bounds { left: -30.0, right: -10.0, top: 150.0, bottom: 166.0 };
    router.distribute(&mut routes, &[left, words]);
    assert_eq!(router.lines, lines);
    router.distribute(&mut routes, &[]);
    assert_eq!(router.lines[1], lines[1]);
    let moved = &router.lines[0];
    assert_eq!(moved.len(), lines[0].len());
    assert_eq!(moved.last(), Some(&(-32.0 + APART, 170.0)));
    assert_eq!(routes[0].as_ref().unwrap().points.last(), Some(&(-170.0, -32.0 + APART)));
    let spaced = router.lines.clone();
    router.distribute(&mut routes, &[]);
    assert_eq!(router.lines, spaced);
}

#[test]
fn separation_keeps_the_same_text_margin_as_alignment() {
    let (g, edge, mut lines) = crossing_diagonal();
    lines.truncate(1);
    let mut line = lines[0].clone();
    let router = Router::new(&g, vec![], lines, vec![], vec![]);
    // Only the half step clears the caption, by two pixels.
    let words = Bounds { left: 8.0, right: 30.0, top: 32.0, bottom: 39.0 };
    assert_eq!(
        router.adjust(0, &edge, &[words], &mut line, Adjustment::Separate(Axis::Horizontal, APART)),
        None
    );
    let clear = Bounds { left: 9.0, ..words };
    assert_eq!(
        router.adjust(0, &edge, &[clear], &mut line, Adjustment::Separate(Axis::Horizontal, APART)),
        Some(6.0)
    );
}

#[test]
fn separation_cannot_start_a_close_parallel_run() {
    let (g, edge, mut lines) = crossing_diagonal();
    // All three moves bring the diagonal next to this line without crossing it.
    lines[1] = vec![(36.0, 64.0), (106.0, 134.0)];
    let mut line = lines[0].clone();
    let router = Router::new(&g, vec![], lines, vec![], vec![]);
    assert_eq!(router.adjust(0, &edge, &[], &mut line, Adjustment::Separate(Axis::Horizontal, APART)), None);
}

#[test]
fn a_cluster_uses_space_inward_from_either_corner() {
    let (_, edge, _) = crossing_diagonal();
    let side = Interval { lo: -36.0, hi: 36.0 };
    let end = |x| End {
        side: (0, Axis::Horizontal, true),
        x,
        angle: 0.0,
        at: 0,
        back: true,
        edge: &edge,
        input: 0,
    };
    let mut fan = [-36.0, -36.0, -36.0, 36.0, 36.0, 36.0].map(end);
    spread(&mut fan, side, |_, dx| Some(dx));
    assert_eq!(fan.map(|e| e.x), [-36.0, -24.0, -12.0, 12.0, 24.0, 36.0]);
    spread(&mut fan, side, |_, _| panic!("already spaced"));

    // The outline alone would fit in ten pixels, but the stroke does not.
    let mut tight = [-36.0, -36.0, -26.0].map(end);
    spread(&mut tight, side, |_, dx| Some(dx));
    assert_eq!(tight.map(|e| e.x), [-36.0, -24.0, -12.0]);

    // A tip just beyond the arrow width still occupies the next port.
    assert!(crowded_arrivals(&[-36.0, -25.0].map(end)));
    assert!(!crowded_arrivals(&[-36.0, -24.0].map(end)));
    let mut crowded = [-36.0, -36.0, -25.0].map(end);
    spread(&mut crowded, side, |_, dx| Some(dx));
    assert_eq!(crowded.map(|e| e.x), [-36.0, -24.0, -12.0]);

    // A blocked outer end can make just one slot available.
    let mut blocked = [-36.0, -36.0, -36.0].map(end);
    spread(&mut blocked, side, |_, dx| (dx.abs() <= APART).then_some(dx));
    assert_eq!(blocked.map(|e| e.x), [-36.0, -36.0, -24.0]);
}

#[test]
fn a_return_moves_a_distant_caption_between_the_ports() {
    let (mut g, mut d) = row();
    let m = d.words.as_ref().unwrap().0;
    g.nodes[m].x = -200.0;
    d.pts = vec![(0.0, 30.0), (0.0, 44.0), (-200.0, 90.0), (200.0, 44.0), (200.0, 30.0)];
    // Block the straight lanes between the boxes.
    let wall = g.add(Kind::Real, 0, 20.0, 20.0, 60.0);
    g.nodes[wall].x = 100.0;
    let mut router = Router::new(&g, vec![], vec![d.pts.clone()], vec![0.0; 4], vec![(0, 1)]);
    let (_, route) = router.settle(0, &mut d);
    assert!(route.points.iter().all(|p| (0.0..=200.0).contains(&p.0)));
    let label = route.label.unwrap();
    assert_eq!(label.x + label.w / 2.0, 100.0);
    assert!(label.y >= 44.0 + TEXT_CLEARANCE);
    assert!(router.boxes.iter().any(|(r, i)| *i == m && r.left == label.x));
}

#[test]
fn a_repair_can_drop_a_hairpin_but_cannot_cut_across_another_line() {
    let (mut g, mut d) = row();
    d.words = None;
    d.flat = false;
    g.nodes[d.b].x = 0.0;
    g.nodes[d.b].y = 200.0;
    let old = Candidate {
        pts: vec![(0.0, 30.0), (0.0, 44.0), (-140.0, 95.0), (-30.0, 105.0), (0.0, 156.0), (0.0, 170.0)],
        label: None,
    };
    let mut router = Router::new(&g, vec![], vec![old.pts.clone()], vec![0.0; 3], vec![]);
    let shorter = router.bypass(0, &d, &old).unwrap();
    assert_eq!(shorter.pts, [(0.0, 30.0), (0.0, 44.0), (0.0, 156.0), (0.0, 170.0)]);
    router.lines.push(vec![(-20.0, 100.0), (20.0, 100.0)]);
    assert!(router.bypass(0, &d, &old).is_none());
}

#[test]
fn a_group_detour_can_use_either_side_but_must_leave_occupied_ports_alone() {
    for sign in [-1.0, 1.0] {
        let (mut g, _) =
            Graph::build(&[container(None, 100.0, 100.0)], &[], Direction::TopBottom, None, None);
        let group = &mut g.clusters[1];
        (group.left, group.right) = if sign > 0.0 { (-150.0, 80.0) } else { (-80.0, 150.0) };
        (group.top, group.bottom) = (70.0, 220.0);
        let a = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
        let b = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
        g.nodes[b].y = 300.0;
        let d =
            Draft { a, b, input: 0, flat: false, reversed: false, pts: vec![], kept: vec![], words: None };
        let far = -180.0 * sign;
        let old = vec![
            (0.0, 30.0),
            (0.0, 44.0),
            (far, 55.0),
            (far, 228.0),
            (far * 0.9, 244.0),
            (0.0, 256.0),
            (0.0, 270.0),
        ];
        let mut router =
            Router::new(&g, vec![Group::new(&g, 1)], vec![old.clone()], vec![0.0; g.nodes.len()], vec![]);
        let route = router.around_group(0, &d, &old).unwrap();
        let side = (50.0 * sign, 0.0);
        assert_eq!(route.pts[0], side);
        assert_eq!(route.pts.last(), Some(&(side.0, 300.0)));
        assert!(router.first_blocked(&d, &route).is_none());
        router.lines.push(vec![side, (side.0 + STUB * sign, 0.0)]);
        let alternate = router.around_group(0, &d, &old).unwrap();
        assert_eq!(alternate.pts[0], old[0]);
    }
}

#[test]
fn side_arrivals_use_the_same_slots_and_clearance_in_either_direction() {
    for sign in [-1.0, 1.0] {
        let (mut g, _) = Graph::build(&[], &[], Direction::TopBottom, None, None);
        let target = g.add(Kind::Real, 0, 50.0, 50.0, 50.0);
        let mut lines = Vec::new();
        let mut routes = Vec::new();
        for (i, y) in [-75.0, 75.0].into_iter().enumerate() {
            let source = g.add(Kind::Real, 0, 40.0, 40.0, 60.0);
            g.nodes[source].x = 230.0 * sign;
            g.nodes[source].y = y;
            let mut line = vec![(50.0 * sign, 0.0), (64.0 * sign, 0.0), (176.0 * sign, y), (190.0 * sign, y)];
            let reversed = i == 0;
            let (from, to) = if reversed {
                (target, source)
            } else {
                line.reverse();
                (source, target)
            };
            g.edges.push(Edge {
                from,
                to,
                input: Some(i),
                minlen: 1,
                weight: 1.0,
                reversed,
                chain: Chain::Between(vec![]),
            });
            lines.push(line);
            routes.push(Some(Route { points: vec![], label: None }));
        }
        let mut router = Router::new(&g, vec![], lines.clone(), vec![0.0; 3], vec![]);
        let obstacle = Bounds { left: 51.0, right: 63.0, top: -20.0, bottom: -3.0 };
        let obstacle = if sign < 0.0 { Bounds { left: -63.0, right: -51.0, ..obstacle } } else { obstacle };
        router.distribute(&mut routes, &[obstacle]);
        assert_eq!(router.lines[0], lines[0]);
        assert_eq!(router.lines[1].last(), Some(&(sign * 50.0, APART)));
        router.lines = lines.clone();
        router.distribute(&mut routes, &[]);
        let points = &routes[0].as_ref().unwrap().points;
        assert_eq!(points.last(), Some(&(sign * 50.0, -7.0)));
        assert_eq!(points[0], lines[0][3]);
        // The 14-pixel span has room for seven pixels on one side and five on the other.
        assert_eq!(router.lines[1].last(), Some(&(sign * 50.0, 5.0)));
    }
}

#[test]
fn extra_corner_space_is_reserved_for_arrivals() {
    let (mut g, _) = Graph::build(&[], &[], Direction::TopBottom, None, None);
    // The usual inset leaves only the center slot. The second pass
    // can move the right arrival, but the left departure must stay put.
    let node = g.add(Kind::Real, 0, PORT_INSET, PORT_INSET, 60.0);
    let mut lines = Vec::new();
    let mut routes = Vec::new();
    for (i, x) in [-120.0, 0.0, 120.0].into_iter().enumerate() {
        let from = g.add(Kind::Real, 0, 40.0, 40.0, 60.0);
        g.nodes[from].x = x;
        g.nodes[from].y = -200.0;
        g.edges.push(Edge {
            from,
            to: node,
            input: Some(i),
            minlen: 1,
            weight: 1.0,
            reversed: i == 0,
            chain: Chain::Between(vec![]),
        });
        lines.push(vec![(x, -170.0), (x, -156.0), (0.0, -44.0), (0.0, -30.0)]);
        routes.push(Some(Route { points: vec![], label: None }));
    }
    let mut router = Router::new(&g, vec![], lines.clone(), vec![0.0; 4], vec![]);
    router.distribute(&mut routes, &[]);
    assert_eq!(router.lines[0], lines[0]);
    assert_eq!(router.lines[2].last(), Some(&(PORT_INSET - APART, -30.0)));
}

#[test]
fn a_clipped_caption_uses_the_visible_gap_or_one_clear_turn() {
    for width in [15.0, 100.0] {
        let (mut g, _) =
            Graph::build(&[container(None, 100.0, 100.0)], &[], Direction::TopBottom, None, None);
        let c = &mut g.clusters[1];
        (c.left, c.top, c.right, c.bottom) = (80.0, -160.0, 350.0, 160.0);
        let a = g.add(Kind::Real, 0, 50.0, 50.0, 60.0);
        let b = g.add(Kind::Anchor { late: false }, 1, 0.0, 0.0, 0.0);
        let m = g.add(Kind::Label, 0, LABEL_GAP, width + 2.0 * LABEL_GAP, 14.0);
        let d = Draft {
            a,
            b,
            input: 0,
            flat: false,
            reversed: false,
            pts: vec![],
            kept: vec![],
            words: Some((m, 0..0)),
        };
        let points = vec![(50.0, 0.0), (80.0, 0.0)];
        let mut router = Router::new(
            &g,
            vec![Group::new(&g, 1)],
            vec![points.clone()],
            vec![0.0; g.nodes.len()],
            vec![(0, 1)],
        );
        let mut route = Route { points, label: Some(Rect { x: 200.0, y: 70.0, w: width, h: 14.0 }) };

        // Both faces are occupied. Leave the old caption and route for later placement.
        router.lines.push(vec![(60.0, -120.0), (60.0, 120.0)]);
        router.attach_group(0, &d, &mut route);
        assert_eq!(route.label.unwrap().x, 200.0);
        assert_eq!(route.points, [(50.0, 0.0), (80.0, 0.0)]);

        router.lines.pop();
        router.attach_group(0, &d, &mut route);
        let label = route.label.unwrap();
        assert!(label.x + label.w <= 80.0 - LABEL_GAP);
        assert_eq!(route.points, router.lines[0]);
        assert_eq!(route.points.last().unwrap().0, 80.0);
        if width == 15.0 {
            assert_eq!(route.points, [(50.0, 0.0), (80.0, 0.0)]);
        } else {
            assert_eq!(route.points[0].1.abs(), 30.0);
            assert_eq!(route.points.last().unwrap().1.abs(), 30.0 + 2.0 * STUB);
        }
    }
}

#[test]
fn a_long_route_can_take_an_earlier_bend_without_cutting_through_a_box() {
    let (mut g, _) = Graph::build(&[], &[], Direction::TopBottom, None, None);
    let a = g.add(Kind::Real, 0, 50., 50., 60.);
    let b = g.add(Kind::Real, 0, 50., 50., 60.);
    g.nodes[b].x = 200.;
    g.nodes[b].y = 300.;
    let obstacle = g.add(Kind::Real, 0, 10., 10., 20.);
    g.nodes[obstacle].x = 100.;
    g.nodes[obstacle].y = 150.;
    let d = Draft {
        a,
        b,
        input: 0,
        flat: false,
        reversed: false,
        pts: vec![(0., 30.), (0., 44.), (55., 178.), (60., 230.), (200., 256.), (200., 270.)],
        kept: vec![0, 1, 4, 5],
        words: None,
    };
    let mut router = Router::new(&g, vec![], vec![d.pts.clone()], vec![0.; 3], vec![(0, 1)]);
    let route = router.straighten(0, &d, None);
    assert_eq!(route, [d.pts[0], d.pts[1], d.pts[2], d.pts[4], d.pts[5]]);
    // A crossing on the shortcut makes the farther corner preferable.
    router.lines.push(vec![(105., 190.), (105., 220.)]);
    assert!(router.straighten(0, &d, None).contains(&d.pts[3]));
}

#[test]
fn a_fan_reserves_room_for_later_ports_even_at_a_corner() {
    let side = Interval { lo: 20., hi: 80. };
    let mut fan = side.fan(3, false);
    assert_eq!([fan(0, 90.), fan(1, 100.), fan(2, 110.)], [56., 68., 80.]);
    let mut narrow = Interval { lo: 10., hi: 20. }.fan(3, true);
    assert_eq!([narrow(0, 0.), narrow(1, 19.), narrow(2, 50.)], [10., 15., 20.]);
}
