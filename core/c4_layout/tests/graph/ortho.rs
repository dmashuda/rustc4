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
