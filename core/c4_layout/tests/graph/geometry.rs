use super::*;

#[test]
fn the_bounds_of_points_and_whether_two_are_apart() {
    let line = Bounds::around(&[(30.0, 5.0), (10.0, 40.0), (20.0, 20.0)]);
    assert_eq!(line, Bounds { left: 10.0, top: 5.0, right: 30.0, bottom: 40.0 });
    // Of one point, or of points in a row: nothing wide, and still somewhere.
    let point = Bounds::around(&[(7.0, 7.0)]);
    assert_eq!(point, Bounds { left: 7.0, top: 7.0, right: 7.0, bottom: 7.0 });

    let beside = Bounds { left: 31.0, top: 0.0, right: 50.0, bottom: 50.0 };
    let under = Bounds { left: 0.0, top: 41.0, right: 50.0, bottom: 50.0 };
    assert!(line.apart(beside) && beside.apart(line));
    assert!(line.apart(under) && under.apart(line));
    // Touching is not apart, by an edge or by a corner: a line along the
    // one's edge is on the other's.
    assert!(!line.apart(Bounds { left: 30.0, ..beside }));
    assert!(!line.apart(Bounds { left: 30.0, top: 40.0, right: 50.0, bottom: 50.0 }));
    assert!(!line.apart(Bounds { left: 0.0, top: 0.0, right: 100.0, bottom: 100.0 }));
    assert!(!point.apart(point));
    // Of no points at all: apart from everything, itself included.
    let none = Bounds::around(&[]);
    assert!(none.apart(line) && line.apart(none) && none.apart(none));
}
