use super::*;

#[test]
fn crossing_a_rectangle_and_rounding_a_corner() {
    let r = Bounds { left: 10.0, top: 10.0, right: 20.0, bottom: 20.0 };
    assert!(crosses((0.0, 0.0), (30.0, 30.0), r));
    assert!(crosses((15.0, 0.0), (15.0, 12.0), r));
    assert!(!crosses((0.0, 0.0), (9.0, 30.0), r));
    assert!(!crosses((0.0, 25.0), (30.0, 25.0), r));
    assert!(!crosses((0.0, 0.0), (5.0, 5.0), r));
    // A long straight gets a corner near each end; a short one is left.
    let path = cornered(&[(0.0, 0.0), (0.0, 100.0), (30.0, 100.0)]);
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
    let (g, draft) = row();
    // The crossing is outside the label. Both shifted lines are clear.
    let lines = vec![draft.pts.clone(), vec![(60.0, -5.0), (60.0, 5.0)]];
    let mut router = Router::new(&g, Turn(Direction::TopBottom), lines, vec![0.0; 3], vec![(0, 1)]);
    let (_, route) = router.settle(0, draft);
    assert_eq!(route.points, [(50.0, -APART), (150.0, -APART)]);
    let label = route.label.unwrap();
    assert_eq!(label.y + label.h, -APART - LABEL_GAP);
}

#[test]
fn blocked_labels_leave_the_original_route_and_placeholder_intact() {
    let (g, draft) = row();
    let lines = vec![draft.pts.clone(), vec![(100.0, -50.0), (100.0, 50.0)]];
    let mut router = Router::new(&g, Turn(Direction::TopBottom), lines, vec![0.0; 3], vec![(0, 1)]);
    let boxes = router.boxes.clone();
    let original = draft.pts.clone();
    let (_, route) = router.settle(0, draft);
    assert_eq!(route.points, original);
    assert_eq!(route.label.unwrap().y, 83.0);
    assert_eq!(router.boxes, boxes);
}
