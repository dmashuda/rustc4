use super::*;

#[test]
fn edge_labels_use_the_measured_width_at_either_anchor() {
    let edge = ViewEdge { label: "calls".into(), ..ViewEdge::default() };
    let words = edge_text(&edge);
    let rect = graph::Rect { x: 10.0, y: 20.0, w: 80.0, h: 30.0 };
    for (horizontal, left) in [(false, 10.0), (true, 35.0)] {
        let labels = edge_labels(&words, Some(rect), horizontal, "black");
        let ink = labels[0].ink(30.0);
        assert_eq!((ink[0], ink[2]), (left, left + 30.0));
    }
}
