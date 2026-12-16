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

fn check_clearance(d: &Diagram) {
    let mut regions = Vec::new();
    for n in &d.nodes {
        if n.group {
            if let Some(c) = n.navigation_center() {
                let h = Node::NAVIGATION_SIZE / 2.0;
                regions.push((n.id.as_str(), [c.x - h, c.y - h, c.x + h, c.y + h]));
            }
            if let Some(icon) = &n.icon {
                regions.push((n.id.as_str(), [icon.x, icon.y, icon.x + icon.width, icon.y + icon.height]));
            }
        } else {
            // Allow contact at a port, even after rounding to hundredths.
            regions.push((n.id.as_str(), [n.x + 0.1, n.y + 0.1, n.x + n.width - 0.1, n.y + n.height - 0.1]));
        }
    }
    let titles = d.nodes.iter().filter(|n| n.group).flat_map(|n| &n.labels);
    for label in titles.chain(d.edges.iter().flat_map(|e| &e.labels)) {
        let width = crate::text::width(&label.text, label.size, label.bold);
        let left = match label.anchor {
            Anchor::Start => label.x,
            Anchor::Middle => label.x - width / 2.0,
        };
        regions.push((
            label.text.as_str(),
            [left, label.y - label.size, left + width, label.y + label.size * 0.25],
        ));
    }
    for e in &d.edges {
        assert!(e.path.len() >= 4, "{} lost {}", d.id, e.id);
        for &(owner, region) in &regions {
            assert!(
                !crate::draw::path_hits(&e.path, region),
                "{}: {} crosses {owner} {region:?}",
                d.id,
                e.id
            );
        }
    }
}

#[test]
fn finished_example_curves_clear_boxes_and_text() {
    for source in [
        include_str!("../../../examples/shop.c4"),
        include_str!("../../../examples/bigbank.c4"),
        include_str!("../../../examples/library/library.c4"),
        include_str!("../../../examples/delivery/delivery.c4"),
    ] {
        let model =
            c4_model::load(&[c4_model::Source { name: "example.c4".into(), text: source.into() }]).model;
        assert!(!model.views.is_empty());
        for def in &model.views {
            let view = model.compute_view(&def.id).expect("example view");
            check_clearance(&crate::layout(&view, &model.colors));
        }
    }
}

#[test]
fn a_detour_never_enters_a_box_even_at_its_own_end() {
    for (direction, title, target, size) in [
        ("LeftRight", "Enterprise Platform Management System", "one", "medium"),
        ("RightLeft", "Customer management platform", "two", "xs"),
    ] {
        let source = format!(
            "specification {{ element block }}
            model {{
                user = block 'User'
                g = block '{title}' {{
                    one = block 'One'
                    two = block 'Two' {{ style {{ size {size} }} }}
                }}
                user -> g.{target}
            }}
            views {{ view index {{ include *, g.*; autoLayout {direction} }} }}"
        );
        let ws = c4_model::load(&[c4_model::Source { name: "ports.c4".into(), text: source }]);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        let d = crate::layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors);
        assert_eq!(d.edges.len(), 1);
        check_clearance(&d);
    }
}

#[test]
fn routes_into_a_group_clear_its_title_and_each_others_labels() {
    for direction in ["TopBottom", "BottomTop", "LeftRight", "RightLeft"] {
        let source = format!(
            "specification {{ element block }}
            model {{
                a = block 'a'
                b = block 'b'
                c = block 'c'
                g = block 'Enterprise Platform Management System' {{
                    one = block 'one'
                    two = block 'two' {{ style {{ size xs }} }}
                }}
                a -> g
                b -> g.two 'uses'
                c -> g.one
                a -> g.two
            }}
            views {{ view index {{ include *, g.*; autoLayout {direction} }} }}"
        );
        let ws = c4_model::load(&[c4_model::Source { name: "title.c4".into(), text: source }]);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        let d = crate::layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors);
        assert_eq!(d.edges.len(), 4);
        assert!(d.edges.iter().flat_map(|e| &e.labels).any(|l| l.text == "uses"));
        check_clearance(&d);
    }
}

#[test]
fn a_group_header_shares_space_between_the_icon_title_and_navigation() {
    for direction in ["TopBottom", "BottomTop", "LeftRight", "RightLeft"] {
        let source = format!(
            "specification {{ element block }}
            model {{
                users = block 'Users'
                platform = block 'Customer Identity and Access Management' {{
                    icon https://example.com/icon.svg
                    service = block 'Service'
                }}
                users -> platform.service 'uses'
            }}
            views {{
                view index {{ include users, platform, platform.*; autoLayout {direction} }}
                view detail of platform {{ include * }}
            }}"
        );
        let ws = c4_model::load(&[c4_model::Source { name: "header.c4".into(), text: source }]);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        let mut view = ws.model.compute_view("index").unwrap();
        let d = crate::layout(&view, &ws.model.colors);
        let group = d.nodes.iter().find(|n| n.group).unwrap();
        let icon = group.icon.as_ref().unwrap();
        let title = &group.labels[0];
        let end = title.x + crate::text::width(&title.text, title.size, title.bold);
        let center = group.navigation_center().unwrap();
        let half = Node::NAVIGATION_SIZE / 2.0;
        assert!(icon.x + icon.width < title.x);
        assert!(end < center.x - half, "{direction}: {title:?}");
        assert!(title.text.ends_with('…'));
        assert_eq!(group.title, "Customer Identity and Access Management");
        check_clearance(&d);

        view.nodes.iter_mut().find(|n| n.group).unwrap().navigate_to = None;
        let plain = crate::layout(&view, &ws.model.colors);
        let plain = plain.nodes.iter().find(|n| n.group).unwrap();
        assert!(plain.navigation_center().is_none());
        assert!(plain.labels[0].text.chars().count() > title.text.chars().count());
    }
}
