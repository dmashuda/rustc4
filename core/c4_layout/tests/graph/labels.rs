use super::*;
use crate::{LineStyle, Point};

fn line(path: &[(f64, f64)]) -> Edge {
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
fn words_nowhere_near_a_line_are_told_so_without_changing_any_answer() {
    // An arch, and a straight stretch after it. The arch's controls reach
    // down to 100 and the arch itself to 75: the bounds are the controls'.
    let edge = line(&[
        (0.0, 0.0),
        (0.0, 100.0),
        (200.0, 100.0),
        (200.0, 0.0),
        (220.0, 0.0),
        (280.0, 0.0),
        (300.0, 0.0),
    ]);
    let all = reach(&edge);
    assert_eq!(all, Bounds { left: 0.0, top: 0.0, right: 300.0, bottom: 100.0 });

    // Words of 20 by 10 everywhere on and around it, with every gap asked
    // of one: near or not is what going through the curves says.
    let (mut near_it, mut clear_of_it) = (0, 0);
    for x in (-60..=340).step_by(10) {
        for y in (-40..=140).step_by(5) {
            let (left, top) = (f64::from(x), f64::from(y));
            let words = Bounds { left, top, right: left + 20.0, bottom: top + 10.0 };
            for gap in [0.0, TEXT_CLEARANCE, LABEL_GAP + TEXT_CLEARANCE, 2.0 * LABEL_GAP] {
                let b = words.grown(gap);
                let in_full = path_hits(&edge.path, [b.left, b.top, b.right, b.bottom]);
                assert_eq!(near(&edge, all, words, gap), in_full, "{words:?} with {gap}");
                if in_full {
                    near_it += 1;
                } else {
                    clear_of_it += 1;
                }
            }
        }
    }
    assert!(near_it > 100 && clear_of_it > 100, "{near_it} near, {clear_of_it} clear");
    // Inside the arch's bounds, and clear of the arch.
    let inside = Bounds { left: 90.0, top: 85.0, right: 110.0, bottom: 95.0 };
    assert!(!all.apart(inside) && !near(&edge, all, inside, TEXT_CLEARANCE));
}
