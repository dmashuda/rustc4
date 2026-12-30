use super::*;

#[test]
fn a_diagonal_between_obstacles_can_need_more_than_one_elbow() {
    let blocks = [
        Bounds { left: 0.0, right: 25.0, top: 40.0, bottom: 100.0 },
        Bounds { left: 75.0, right: 100.0, top: 0.0, bottom: 60.0 },
    ];
    let (a, b) = ((0.0, 0.0), (100.0, 100.0));
    for pair in [[a, b], [b, a]] {
        let line = elbows(&pair, &blocks);
        assert_eq!([line[0], *line.last().unwrap()], pair);
        assert!(line.windows(2).all(|s| aligned(s[0], s[1]) && clear(s[0], s[1], &blocks)));
    }
}

#[test]
fn separate_moves_a_vertical_run_only_when_there_is_room() {
    let canvas = Bounds { left: 0.0, right: 100.0, top: 0.0, bottom: 100.0 };
    let done = [Route { points: vec![(51.0, 65.0), (51.0, 30.0)], label: None }];
    let left = Bounds { left: 35.0, right: 40.0, top: 40.0, bottom: 50.0 };
    let right = Bounds { left: 60.0, right: 65.0, ..left };
    let original = [(10.0, 20.0), (50.0, 20.0), (50.0, 80.0), (90.0, 80.0)];
    let mut line = original;
    separate(&mut line, &done, &[left, right], canvas);
    assert_eq!(line, original);
    separate(&mut line, &done, &[left], canvas);
    assert_eq!(line, [original[0], (50.0 + APART, 20.0), (50.0 + APART, 80.0), original[3]]);
}

#[test]
fn aligned_bottom_ports_do_not_route_along_box_borders() {
    let rect = Rect { x: 20.0, y: 20.0, w: 60.0, h: 40.0 };
    let mut out = Output {
        nodes: vec![rect, Rect { x: 120.0, ..rect }],
        edges: vec![Route {
            points: vec![(50.0, 60.0), (50.0, 90.0), (150.0, 90.0), (150.0, 60.0)],
            label: None,
        }],
        width: 200.0,
        height: 120.0,
    };
    let nodes = [(); 2].map(|_| InNode { parent: None, w: rect.w, h: rect.h, header: None });
    let edge = InEdge { source: 0, target: 1, label_w: 0.0, label_h: 0.0 };
    route(&mut out, &nodes, &[edge], &[]);
    let points = &out.edges[0].points;
    assert_eq!(points.len(), 4);
    assert!(points[1].1 >= rect.y + rect.h + STUB);
    assert_eq!(points[1].1, points[2].1);
}
