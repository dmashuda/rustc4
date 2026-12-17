use super::*;

#[test]
fn a_border_can_be_touched_but_a_blocked_candidate_never_wins() {
    let r = Bounds { left: 10.0, right: 20.0, top: 10.0, bottom: 20.0 };
    let (p, q) = ((0.0, 15.0), (30.0, 15.0));
    assert!(!enters((10.0, 10.0), (20.0, 10.0), r));
    assert!(enters((10.0, 10.0), (20.0, 20.0), r));
    let top = Bounds { left: -10.0, right: 40.0, top: 0.0, bottom: 9.0 };
    let bottom = Bounds { top: 21.0, bottom: 30.0, ..top };
    let via = detour(p, q, &[r, top], |_, _| 0.0).unwrap();
    assert!(via.iter().all(|p| p.1 > 20.0));
    assert_eq!(detour(p, q, &[r, top, bottom], |_, _| 0.0), None);
}

#[test]
fn among_clear_paths_prefer_one_without_a_crossing() {
    let r = Bounds { left: 10.0, right: 20.0, top: 10.0, bottom: 20.0 };
    let via =
        detour((0.0, 14.0), (30.0, 14.0), &[r], |a, b| penalty(a, b, &[(15.0, 0.0), (15.0, 10.0)])).unwrap();
    assert!(via.iter().all(|p| p.1 > 20.0));
}

#[test]
fn close_parallel_runs_cost_their_shared_length_past_the_stub() {
    let (a, b) = ((0.0, 0.0), (100.0, 0.0));
    let run = [(-30.0, 4.0), (30.0, 4.0), (80.0, 4.0)];
    assert_eq!(penalty(a, b, &run), 80.0 - super::super::STUB);
    assert_eq!(penalty(b, a, &run), penalty(a, b, &run));
    assert_eq!(penalty(a, b, &[(0.0, 0.0), (14.0, 0.0), (40.0, 40.0)]), 0.0);
    assert_eq!(penalty(a, b, &[(0.0, 12.0), (100.0, 12.0)]), 0.0);
    assert_eq!(penalty(a, b, &[(50.0, -20.0), (50.0, 20.0)]), super::super::RANK_SEP);
}

#[test]
fn prefer_a_clear_crossing_away_from_turns_and_parallel_runs() {
    let cost = |line: &[Point]| proximity((0.0, 0.0), (100.0, 0.0), line, true);
    let clear = || cost(&[(50.0, -30.0), (50.0, 30.0)]);
    let shallow = cost(&[(0.0, -20.0), (50.0, 0.0), (100.0, 20.0)]);
    let bend = cost(&[(95.0, -30.0), (95.0, 30.0)]);
    assert!(!clear().crowded());
    assert!(shallow.gain(clear()).unwrap() > 0.0);
    assert!(bend.gain(clear()).unwrap() > 0.0);
    let close = cost(&[(0.0, 5.0), (100.0, 5.0)]);
    assert!(close.gain(cost(&[(0.0, 15.0), (100.0, 15.0)])).unwrap() > 0.0);
    assert!(close.gain(clear()).is_none());
    assert!(clear().gain(close).is_none());
}

#[test]
fn a_slide_cannot_add_another_crossing_of_the_same_line() {
    let cost = |line: &[Point]| proximity((0.0, 0.0), (100.0, 0.0), line, true);
    let once = cost(&[(35.0, -30.0), (35.0, 30.0)]);
    let twice = cost(&[(35.0, -30.0), (35.0, 30.0), (65.0, 30.0), (65.0, -30.0)]);
    assert!(once.gain(twice).is_none());
    let split = cost(&[(35.0, -30.0), (35.0, 0.0), (35.0, 30.0)]);
    assert_eq!(once.gain(split), Some(0.0));
}

#[test]
fn a_rectangle_nowhere_near_is_told_so_without_changing_any_answer() {
    let r = Bounds { left: 10.0, top: 10.0, right: 20.0, bottom: 20.0 };
    // From every point to every other of a grid that has the rectangle's
    // edges, its middle, all around it, and a hair to either side of each
    // edge, where a line just does or just does not go in: what `enters`
    // says is what going into the rectangle, a hair inside its edge, says.
    let hairs = [-2e-6, -1e-6, -5e-7, 0.0, 5e-7, 1e-6, 2e-6];
    let mut along = vec![-5.0, 0.0, 5.0, 9.0, 10.3, 15.0, 19.7, 21.0, 25.0, 30.0];
    along.extend(hairs.iter().flat_map(|hair| [10.0 + hair, 20.0 + hair]));
    let points: Vec<Point> = along.iter().flat_map(|&x| along.iter().map(move |&y| (x, y))).collect();
    let mut entered = 0;
    for &p in &points {
        for &q in &points {
            let in_full = crosses(p, q, r.grown(-1e-6));
            assert_eq!(enters(p, q, r), in_full, "{p:?} to {q:?}");
            entered += usize::from(in_full);
        }
    }
    assert!(entered > 10_000 && entered < points.len() * points.len() / 2, "{entered}");
}

/// What a line is to a leg with every stretch of it worked out, near or
/// far.
fn in_full(a: Point, b: Point, line: &[Point], settled: bool) -> Proximity {
    proximity_but(a, b, line, settled, |_| false)
}

#[test]
fn the_far_stretches_of_a_line_add_nothing_to_what_it_costs() {
    let gap = super::super::CLEAR_BOX;
    // Legs across, down, at a slant and too short to run beside.
    let legs: [(Point, Point); 5] = [
        ((0.0, 0.0), (300.0, 0.0)),
        ((40.0, -80.0), (40.0, 220.0)),
        ((10.0, 20.0), (250.0, 140.0)),
        ((270.0, 190.0), (33.7, 12.1)),
        ((100.0, 100.0), (104.0, 103.0)),
    ];
    // Beside each leg at distances around the one that counts, and around
    // the one past which a stretch is left out.
    let beside = [0.0, 3.0, gap - 0.001, gap, gap + 0.001, gap + 0.5, NEAR - 0.001, NEAR, NEAR + 0.001, 40.0];
    let (mut costly, mut free) = (0, 0);
    let mut check = |a: Point, b: Point, line: &[Point]| {
        // While it is routed: a crossing, and what runs beside it.
        let crossing = line.windows(2).any(|w| intersect(a, b, w[0], w[1]));
        let cost = if crossing { super::super::RANK_SEP } else { 0.0 } + in_full(a, b, line, false).parallel;
        assert_eq!(penalty(a, b, line), cost, "{a:?} to {b:?} beside {line:?}");
        // Once it has settled: how it meets the line, too.
        let (cut, all) = (proximity(a, b, line, true), in_full(a, b, line, true));
        assert_eq!(
            (cut.parallel, cut.crossings, cut.worst),
            (all.parallel, all.crossings, all.worst),
            "{a:?} to {b:?} beside {line:?}"
        );
        if cost > 0.0 || all.crossings > 0 {
            costly += 1;
        } else {
            free += 1;
        }
    };
    for (a, b) in legs {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = (dx * dx + dy * dy).sqrt();
        let (along, across) = ((dx / length, dy / length), (-dy / length, dx / length));
        for d in beside {
            for side in [-1.0, 1.0] {
                // A line that comes from far off, runs beside the leg for
                // the middle of it, and goes far off again.
                let at = |t: f64, off: f64| {
                    (a.0 + along.0 * t + across.0 * off * side, a.1 + along.1 * t + across.1 * off * side)
                };
                let line = [
                    at(-500.0, 400.0),
                    at(-200.0, 60.0),
                    at(length * 0.2, d),
                    at(length * 0.8, d),
                    at(length + 300.0, 90.0),
                    at(length + 900.0, -700.0),
                ];
                check(a, b, &line);
            }
        }
    }
    // And lines of many corners all over, by a rule that gives the same
    // ones every time: across the legs, beside them and nowhere near.
    let mut seed = 7_u64;
    let mut next = |least: f64, most: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        least + (most - least) * ((seed >> 40) as f64 / (1_u64 << 24) as f64)
    };
    for _ in 0..400 {
        let (x, y) = (next(-400.0, 700.0), next(-400.0, 700.0));
        let line: Vec<Point> = (0..12).map(|_| (x + next(-150.0, 150.0), y + next(-150.0, 150.0))).collect();
        for (a, b) in legs {
            check(a, b, &line);
        }
    }
    assert!(costly > 100 && free > 1000, "{costly} costly, {free} free");
}
