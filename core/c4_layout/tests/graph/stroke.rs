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

#[test]
fn a_detour_keeps_only_the_portion_between_group_borders() {
    let source = Bounds { left: 0.0, top: 0.0, right: 10.0, bottom: 10.0 };
    let target = Bounds { left: 30.0, right: 40.0, ..source };
    let mut points =
        vec![(5.0, 1.0), (15.0, 1.0), (5.0, 5.0), (20.0, 5.0), (35.0, 5.0), (25.0, 9.0), (35.0, 9.0)];
    clip_ends(&mut points, Some(source), Some(target));
    assert_eq!(points, [(10.0, 5.0), (20.0, 5.0), (30.0, 5.0)]);
}

#[test]
fn two_marks_on_a_short_line_keep_their_tips_and_leave_a_forward_stroke() {
    let style = RelationStyle { tail: Arrow::Diamond, head: Arrow::ONormal, ..Default::default() };
    let line = finish(vec![(0.0, 0.0), (5.0, 0.0)], &style, std::iter::empty());
    assert_eq!(line.markers[0].points[0].x, 0.0);
    assert_eq!(line.markers[1].points[0].x, 5.0);
    assert!(line.markers[0].filled && !line.markers[1].filled);
    assert_eq!(line.path[0].x, 4.5);
    assert_eq!(line.path.last().unwrap().x, 4.55);
    assert!(finish(vec![(1.0, 1.0); 2], &style, std::iter::empty()).markers.is_empty());
}

#[test]
fn a_tighter_bend_clears_text_without_moving_the_arrow() {
    let points = vec![(0.0, 0.0), (0.0, 60.0), (69.0, 60.0)];
    let ink = [9.0, 49.0, 11.0, 51.0];
    let style = RelationStyle::default();
    let plain = finish(points.clone(), &style, std::iter::empty());
    let tight = finish(points, &style, std::iter::once(ink));
    assert!(path_hits(&plain.path, ink));
    assert!(!path_hits(&tight.path, ink));
    assert_eq!(plain.markers, tight.markers);
    assert_eq!(plain.path.last(), tight.path.last());
}

#[test]
fn a_segment_just_outside_a_group_side_is_cut_at_the_far_border() {
    let border = Bounds { left: 0.0, top: 0.0, right: 10.0, bottom: 10.0 };
    let x = border.right + 5e-7;
    let mut source = vec![(x, 5.0), (x, 30.0)];
    let mut target = vec![(-20.0, x), (5.0, x)];
    clip_ends(&mut source, Some(border), None);
    clip_ends(&mut target, None, Some(border));
    assert_eq!(source[0], (x, border.bottom));
    assert_eq!(target[1], (border.left, x));
}
