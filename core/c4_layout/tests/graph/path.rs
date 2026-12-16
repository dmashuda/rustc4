use super::*;

#[test]
fn a_border_can_be_touched_but_a_blocked_candidate_never_wins() {
    let r = Bounds { left: 10.0, right: 20.0, top: 10.0, bottom: 20.0 };
    let (p, q) = ((0.0, 15.0), (30.0, 15.0));
    assert!(!enters((10.0, 10.0), (20.0, 10.0), r));
    assert!(enters((10.0, 10.0), (20.0, 20.0), r));
    let top = Bounds { left: -10.0, right: 40.0, top: 0.0, bottom: 9.0 };
    let bottom = Bounds { top: 21.0, bottom: 30.0, ..top };
    let via = detour(p, q, &[r, top], |_, _| 0).unwrap();
    assert!(via.iter().all(|p| p.1 > 20.0));
    assert_eq!(detour(p, q, &[r, top, bottom], |_, _| 0), None);
}

#[test]
fn among_clear_paths_prefer_one_without_a_crossing() {
    let r = Bounds { left: 10.0, right: 20.0, top: 10.0, bottom: 20.0 };
    let via = detour((0.0, 14.0), (30.0, 14.0), &[r], |a, b| {
        usize::from(intersect(a, b, (15.0, 0.0), (15.0, 10.0)))
    })
    .unwrap();
    assert!(via.iter().all(|p| p.1 > 20.0));
}
