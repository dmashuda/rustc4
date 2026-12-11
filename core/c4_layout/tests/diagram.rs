use super::*;

fn edge(path: &[(f64, f64)]) -> Edge {
    Edge {
        id: "a->b".into(),
        source: "a".into(),
        target: "b".into(),
        path: path.iter().map(|&(x, y)| Point { x, y }).collect(),
        color: String::new(),
        line: LineStyle::Solid,
        markers: Vec::new(),
        labels: Vec::new(),
        title: String::new(),
        navigate_to: None,
        mark: None,
    }
}

#[test]
fn the_middle_of_a_line_is_half_way_along_it() {
    // One curve: half way along it.
    let one = edge(&[(0.0, 0.0), (0.0, 40.0), (100.0, 60.0), (100.0, 100.0)]);
    assert_eq!(one.middle(), Point { x: 50.0, y: 50.0 });
    // Two: where they meet.
    let two =
        edge(&[(0.0, 0.0), (0.0, 10.0), (0.0, 20.0), (0.0, 30.0), (5.0, 40.0), (9.0, 50.0), (9.0, 60.0)]);
    assert_eq!(two.middle(), Point { x: 0.0, y: 30.0 });
    // Not a line at all: where it starts, or nowhere.
    assert_eq!(edge(&[(3.0, 4.0)]).middle(), Point { x: 3.0, y: 4.0 });
    assert_eq!(edge(&[]).middle(), Point { x: 0.0, y: 0.0 });
}
