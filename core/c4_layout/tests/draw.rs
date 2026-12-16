use super::*;

#[test]
fn a_smooth_line_starts_and_ends_where_it_should() {
    let path = smooth(&[(0.0, 0.0), (0.0, 30.0), (50.0, 60.0), (50.0, 90.0)]);
    assert_eq!(path.len(), 1 + 3 * 5);
    assert_eq!((path[0].x, path[0].y), (0.0, 0.0));
    assert_eq!((path[15].x, path[15].y), (50.0, 90.0));
    // Leaves straight down.
    assert!(path[1].x == 0.0 && path[2].x == 0.0);
    assert!(smooth(&[]).is_empty());
}

#[test]
fn a_curve_can_pass_through_text_without_a_control_point_in_it() {
    let p = |x, y| Point { x, y };
    let arch = [p(0.0, 0.0), p(0.0, 100.0), p(100.0, 100.0), p(100.0, 0.0)];
    assert!(path_hits(&arch, [49.9, 74.9, 50.1, 75.1]));
    assert!(!path_hits(&arch, [49.9, 75.1, 50.1, 76.0]));
}
