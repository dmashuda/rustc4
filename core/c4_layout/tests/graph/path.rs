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
