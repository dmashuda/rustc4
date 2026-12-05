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
