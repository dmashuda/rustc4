use super::*;

fn draw(text: &str) -> Diagram {
    let ws = c4_model::load(&[c4_model::Source { name: "plan.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    layout_with(&ws.model.compute_view("index").unwrap(), &ws.model.colors, Options::default())
}

#[test]
fn only_proper_intersections_count_when_ranking_drafts() {
    let p = |x, y| Point { x, y };
    let (a, b, c, d) = (p(0., 0.), p(2., 2.), p(0., 2.), p(2., 0.));
    assert!(crosses(a, b, c, d));
    assert!(!crosses(a, b, b, c));
    assert!(!crosses(a, b, b, a));
    assert!(!crosses(a, a, c, d));
}

#[test]
fn explicit_directions_and_ranks_survive_container_packing() {
    for direction in ["TopBottom", "BottomTop", "LeftRight", "RightLeft"] {
        let d = draw(&format!(
            "specification {{ element box }}
        model {{ g = box {{ x = box; y = box }} h = box {{ a = box; b = box }}
        g.x -> h.a; g.x -> h.b; g.y -> h.a }}
        views {{ view index {{ include *, g.*, h.*; rank same {{ g.x, g.y }}; autoLayout {direction} }} }}"
        ));
        let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
        let (x, y, a) = (node("g.x"), node("g.y"), node("h.a"));
        match direction {
            "TopBottom" => assert!(x.y == y.y && x.y < a.y),
            "BottomTop" => assert!(x.y == y.y && x.y > a.y),
            "LeftRight" => assert!(x.x == y.x && x.x < a.x),
            _ => assert!(x.x == y.x && x.x > a.x),
        }
    }
}

#[test]
fn large_fans_preserve_every_endpoint_without_pairwise_search() {
    let nodes = (0..65).map(|i| format!("b{i} = box\na -> b{i}\n")).collect::<String>();
    let d = draw(&format!(
        "specification {{ element box }} model {{ a = box\n{nodes} }}
        views {{ view index {{ include * }} }}"
    ));
    assert_eq!(d.nodes.len(), 66);
    assert_eq!(d.edges.len(), 65);
    assert!(d.edges.iter().all(|e| e.source == "a" && !e.path.is_empty()));
}

#[test]
fn empty_views_have_a_finite_canvas() {
    let d =
        draw("specification { element box } model { a = box } views { view index { include *; exclude * } }");
    assert!(d.nodes.is_empty() && d.width.is_finite() && d.height.is_finite());
}

#[test]
fn a_dense_pipeline_competes_with_the_routed_flow() {
    // Every service calls every later one except 1 -> 3 and 1 -> 5.
    // Centre chords underestimate the crossings after folding this column.
    let mut model = String::from(
        "specification { element sys; element box }
        model { o0 = box 'o0'; c = sys 'C' {\n",
    );
    for i in 0..7 {
        model.push_str(&format!("n{i} = box 'Service {i}'\n"));
    }
    model.push_str("}\n");
    for i in 0..7 {
        for j in i + 1..7 {
            if i != 1 || !matches!(j, 3 | 5) {
                model.push_str(&format!("c.n{i} -> c.n{j} 'uses'\n"));
            }
        }
    }
    model.push_str("o0 -> c.n0 'uses'\n} views { view index { include *, c.* } }");
    let diagram = draw(&model);
    assert_eq!(diagram.edges.len(), 20);
    let quality = planning::measure(&diagram);
    assert!(!quality.obscured);
    assert!(quality.crossings() <= 5, "{} crossings", quality.crossings());
}

#[test]
fn a_clean_packing_that_stretches_the_view_still_competes_with_horizontal_flow() {
    // The compact vertical drafts have crossings. The first clean packing
    // needs 789px of height, while horizontal flow needs only 451px.
    let d = draw(
        "specification { element sys; element box }
        model {
            g0 = sys 'G0' { n2 = box 'g0.n2'; n1 = box 'g0.n1'; n0 = box 'g0.n0' }
            g1 = sys 'G1' { n0 = box 'g1.n0'; n2 = box 'g1.n2'; n1 = box 'g1.n1' }
            g0.n0 -> g1.n1; g1.n1 -> g0.n0
            g0.n1 -> g0.n2; g0.n1 -> g1.n2
            g0.n0 -> g0.n1; g0.n2 -> g1.n2; g0.n1 -> g1.n1
        }
        views { view index { include *, g0.*, g1.* } }",
    );
    let q = planning::measure(&d);
    assert_eq!(q.crossings(), 0);
    assert!(!q.obscured);
    assert!(planning::fit(d.width, d.height) < 500.0, "{} x {}", d.width, d.height);
}

#[test]
fn equal_route_quality_favors_a_larger_display_scale() {
    let small = draw(
        "specification { element box } model { a = box; b = box; a -> b }
        views { view index { include * } }",
    );
    let mut large = small.clone();
    large.width *= 2.0;
    large.height *= 2.0;
    let a = Drawing { quality: planning::measure(&large), diagram: large };
    let b = Drawing { quality: planning::measure(&small), diagram: small };
    assert!(a.prefers(&b));
    assert!(!b.prefers(&a));
}
