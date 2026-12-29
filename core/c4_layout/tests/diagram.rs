use super::*;
use crate::graph::quality::{crossing, samples, turns};
use c4_model::{ComputedView, Direction};
use std::collections::BTreeMap;
use std::time::Instant;

fn edge(path: &[(f64, f64)]) -> Edge {
    Edge {
        id: "a->b".into(),
        source: "a".into(),
        target: "b".into(),
        deployed_ends: Vec::new(),
        path: path.iter().map(|&(x, y)| Point { x, y }).collect(),
        color: String::new(),
        line: LineStyle::Solid,
        markers: Vec::new(),
        caption_fill: None,
        description: String::new(),
        notes: String::new(),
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
            let right = n.behind.iter().map(|p| p.x).fold(n.x, f64::max) + n.width;
            let bottom = n.behind.iter().map(|p| p.y).fold(n.y, f64::max) + n.height;
            regions.push((n.id.as_str(), [n.x + 0.1, n.y + 0.1, right - 0.1, bottom - 0.1]));
        }
    }
    let titles = d.nodes.iter().filter(|n| n.group).flat_map(|n| &n.labels);
    for label in titles.chain(d.edges.iter().flat_map(|e| &e.labels)) {
        let width = crate::text::width(&label.text, label.size, label.bold);
        regions.push((label.text.as_str(), label.ink(width)));
    }
    for (i, &(owner, [l, t, r, b])) in regions.iter().enumerate() {
        for &(other, [x, y, u, v]) in &regions[..i] {
            assert!(
                // Adjacent lines of text can share a boundary to within one rounding error.
                r.min(u) - l.max(x) <= 1e-9 || b.min(v) - t.max(y) <= 1e-9,
                "{}: {owner} overlaps {other} by {} x {}",
                d.id,
                r.min(u) - l.max(x),
                b.min(v) - t.max(y)
            );
        }
    }
    for e in &d.edges {
        assert!(e.path.len() >= 4 && e.path.len() % 3 == 1, "{} lost {}", d.id, e.id);
        for &(owner, region) in &regions {
            assert!(
                !crate::graph::stroke::path_hits(&e.path, region),
                "{}: {} crosses {owner} {region:?}",
                d.id,
                e.id
            );
        }
    }
}

#[test]
fn quality_distinguishes_crossings_from_touches_and_turns_from_straights() {
    let line = samples(&edge(&[(0.0, 0.0), (0.0, 0.0), (8.0, 0.0), (8.0, 0.0)]));
    let other = |y| [Point { x: 4.0, y: -2.0 }, Point { x: 4.0, y: 0.0 }, Point { x: 4.0, y }];
    assert!(crossing(&line, &other(2.0)));
    assert!(!crossing(&line, &other(-2.0)));
    assert!(!crossing(&line, &other(2.0)[..2]));
    assert!(!crossing(&line, &line));
    assert_eq!(turns(&line), 0.0);
    assert_eq!(turns(&[line[0], line[4], other(2.0)[2]]), 1.0);
}

fn quality(name: &str, view: &ComputedView, colors: &BTreeMap<String, String>) {
    let run = || crate::layout_with(view, colors, crate::Options { legend: false, background: None });
    let d = run();
    if crate::has_legend(view) {
        check_clearance(&crate::layout(view, colors));
    }
    assert_eq!(d.edges.len(), view.edges.len(), "{name} lost edges");
    check_clearance(&d);
    let mut times = [0; 5];
    for time in &mut times {
        let start = Instant::now();
        let again = run();
        *time = start.elapsed().as_micros();
        assert!(d == again, "{name} layout changed between runs");
    }
    times.sort_unstable();
    let boxes: Vec<_> = d.nodes.iter().filter(|n| !n.group).collect();
    let area: f64 = boxes.iter().map(|n| n.width * n.height).sum();
    let aligned = boxes
        .iter()
        .filter(|a| {
            boxes.iter().any(|b| {
                a.id != b.id
                    && ((a.x + a.width / 2.0 - b.x - b.width / 2.0).abs() <= 1.0
                        || (a.y + a.height / 2.0 - b.y - b.height / 2.0).abs() <= 1.0)
            })
        })
        .count();
    let lines: Vec<_> = d.edges.iter().map(samples).collect();
    assert!(lines.iter().all(|p| p.len() > 1), "{name} has a collapsed edge");
    let mut pairs = Vec::new();
    for (i, a) in lines.iter().enumerate() {
        for (j, b) in lines[..i].iter().enumerate() {
            if crossing(a, b) {
                pairs.push((&d.edges[i].id, &d.edges[j].id));
            }
        }
    }
    let crossings = pairs.len();
    let bends: f64 = lines.iter().map(|p| turns(p)).sum();
    let fill = 100.0 * area / (d.width * d.height);
    assert!(fill.is_finite() && bends.is_finite(), "{name} invalid geometry");
    println!(
        "{name:32} {:5} {:5} {crossings:5} {bends:6.1} {aligned:7} {fill:5.1} {:9}",
        boxes.len(),
        lines.len(),
        times[2]
    );
    // Per-view ceilings for the examples. A reduction in one
    // view must not hide a new crossing in a different one.
    let limit = match name {
        "bigbank/apiApp" => 3,
        "delivery/rows" | "shop/production" | "delivery/index" | "delivery/current" => 1,
        _ => 0,
    };
    assert!(crossings <= limit, "{name} exceeds {limit} crossing pairs: {pairs:?}");
    // These simple graphs have known good layouts in all four directions.
    if name.starts_with("chain/") {
        assert!(aligned == 4 && bends < 0.01 && fill >= 35.0, "{name} should be a compact straight line");
    }
    if name.starts_with("diamond/") {
        assert!(aligned == 4 && bends < 5.0 && fill >= 24.0, "{name} lost symmetry or compactness");
    }
}

#[test]
fn diagram_quality() {
    println!("\n{:32} boxes edges pairs  turns aligned fill% median_us", "case");
    for (suite, source) in [
        ("shop", include_str!("../../../examples/shop.c4")),
        ("bigbank", include_str!("../../../examples/bigbank.c4")),
        ("library", include_str!("../../../examples/library/library.c4")),
        ("delivery", include_str!("../../../examples/delivery/delivery.c4")),
    ] {
        let model =
            c4_model::load(&[c4_model::Source { name: "example.c4".into(), text: source.into() }]).model;
        assert!(!model.views.is_empty());
        for def in &model.views {
            let view = model.compute_view(&def.id).expect("example view");
            quality(&format!("{suite}/{}", def.id), &view, &model.colors);
        }
    }

    for (case, edges) in [
        ("chain", "a -> b\nb -> c\nc -> d"),
        ("diamond", "a -> b 'read'\na -> c 'write'\nb -> d\nc -> d"),
        ("cycle", "a -> b\nb -> c 'process'\nc -> a\nc -> d"),
        ("loop", "a -> b\nb -> b 'retry'\nb -> c\nc -> d"),
    ] {
        let text = format!(
            "specification {{ element box }}
            model {{ a = box; b = box; c = box; d = box }}
            views {{ dynamic view index {{ autoLayout TopBottom
            {edges}
            }} }}"
        );
        all_directions(case, text);
    }
    all_directions(
        "nested",
        "specification { element box }
        model {
            a = box
            g = box 'Payments' { h = box 'Processing' { b = box; c = box } }
            d = box
            a -> g.h.b 'submit'
            g.h.b -> g.h.c 'validate'
            g.h.c -> d 'send'
        }
        views { view index { include *, g.*, g.h.*; rank same { g.h.b, g.h.c } } }"
            .into(),
    );
}

fn all_directions(case: &str, text: String) {
    let ws = c4_model::load(&[c4_model::Source { name: "quality.c4".into(), text }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let mut view = ws.model.compute_view("index").unwrap();
    for dir in [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft] {
        view.direction = dir;
        quality(&format!("{case}/{dir:?}"), &view, &ws.model.colors);
    }
}

#[test]
fn a_detour_places_words_beside_the_long_leg_instead_of_doubling_back() {
    let source = "specification { element block }
        model {
          g = block 'Internet Banking System' {
            n0 = block 'n0'
            n1 = block 'n1'
            n2 = block 'n2'
            n3 = block 'n3'
            n4 = block 'n4'
          }
          a = block 'a'
          b = block 'b'
          c = block 'c'
          a -> g.n0
          b -> g.n1
          g.n2 -> g.n3
          b -> a
          a -> c 'publishes all messages'
        }
        views { view index { include *, g.*; rank same { b, g.n1 }
            autoLayout TopBottom } }";
    let ws = c4_model::load(&[c4_model::Source { name: "detour.c4".into(), text: source.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let d = crate::layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors);
    check_clearance(&d);
    let group = d.nodes.iter().find(|n| n.id == "g").unwrap();
    let edge = d.edges.iter().find(|e| e.id == "a->c").unwrap();
    assert!(edge.labels[0].y > group.y + group.height);
}

#[test]
fn a_rounded_detour_stays_clear_of_the_navigation_icon() {
    let source = "specification { element block }
        model {
          a = block 'a'
          b = block 'b'
          g = block 'Customer management platform' {
            n0 = block 'n0' { style { size small } }
            n1 = block 'n1'
            n2 = block 'n2' { style { size xs } }
          }
          a -> g
          a -> g.n0 'uses'
          b -> g.n1
          a -> g.n1
          g.n0 -> b
          g.n1 -> b 'uses'
          a -> b
          g.n1 -> g.n2 'uses'
          g.n2 -> g.n0 'calls'
        }
        views { view index { include *, g.*; rank same { b, g.n1 }
            autoLayout TopBottom } }";
    let ws = c4_model::load(&[c4_model::Source { name: "detour.c4".into(), text: source.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let d = crate::layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors);
    check_clearance(&d);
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
                d = block 'd'
                g = block 'Enterprise Platform Management System' {{
                    one = block 'one'
                    two = block 'two' {{ style {{ size xs }} }}
                }}
                a -> g
                b -> g.two 'uses'
                c -> g.one
                d -> g.two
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
                    icon 'data:image/svg+xml;base64,PHN2Zy8+'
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

#[test]
fn a_caption_follows_the_visible_line_after_clipping_at_a_group() {
    let source = "specification { element block }
        model {
          a = block 'a'
          b = block 'b'
          g = block 'Enterprise Platform Management System' {
            n0 = block 'n0'
            n1 = block 'n1'
            n2 = block 'n2'
          }
          a -> g 'publishes all messages'
        }
        views { view index { include *, g.*; rank same { a,b,g.n0 }
            autoLayout TopBottom } }";
    let ws = c4_model::load(&[c4_model::Source { name: "clip.c4".into(), text: source.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let d = crate::layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors);
    check_clearance(&d);
    let group = d.nodes.iter().find(|n| n.id == "g").unwrap();
    let owner = &d.edges[0];
    let label = &owner.labels[0];
    let [l, t, r, b] = label.ink(crate::text::width(&label.text, label.size, label.bold));
    assert!(r < group.x);
    assert!(crate::graph::stroke::path_hits(&owner.path, [l - 11.0, t - 11.0, r + 11.0, b + 11.0]));
}

#[test]
fn crowded_labels_read_with_their_own_arrow() {
    for (source, view, id) in [
        (include_str!("../../../examples/bigbank.c4"), "index", "customer->bigbank.supportStaff"),
        (include_str!("../../../examples/bigbank.c4"), "support", "customer->bigbank.supportStaff"),
        (include_str!("../../../examples/shop.c4"), "checkout", "shop.api.orders->shop.db#6.1"),
    ] {
        let model =
            c4_model::load(&[c4_model::Source { name: "example.c4".into(), text: source.into() }]).model;
        let d = crate::layout(&model.compute_view(view).unwrap(), &model.colors);
        let owner = d.edges.iter().find(|e| e.id == id).unwrap();
        let label = &owner.labels[0];
        let [l, t, r, b] = label.ink(crate::text::width(&label.text, label.size, label.bold));
        let near = |edge: &Edge, gap: f64| {
            crate::graph::stroke::path_hits(&edge.path, [l - gap, t - gap, r + gap, b + gap])
        };
        assert!(near(owner, 11.0) && !near(owner, 2.0), "{id}");
        for other in d.edges.iter().filter(|e| e.id != id) {
            assert!(!near(other, 13.0), "{id} reads with {}", other.id);
        }
    }
}

#[test]
fn clear_labels_on_the_mobile_app_fan_stay_aligned() {
    let model = c4_model::load(&[c4_model::Source {
        name: "bigbank.c4".into(),
        text: include_str!("../../../examples/bigbank.c4").into(),
    }])
    .model;
    let d = crate::layout(&model.compute_view("mobileApp").unwrap(), &model.colors);
    let row: Vec<_> = d
        .edges
        .iter()
        .flat_map(|e| &e.labels)
        .filter(|l| l.text == "Makes API calls to")
        .map(|l| l.y)
        .collect();
    assert_eq!(row.len(), 3);
    assert!(row.iter().all(|y| *y == row[0]));
}

#[test]
fn parallel_workflows_can_share_a_column_without_a_rank_rule() {
    let text = "specification { element stage }
    model {
        p = stage 'Publishing' { draft = stage; edit = stage; review = stage }
        q = stage 'Localization' { translate = stage; proofread = stage; approve = stage }
        p.draft -> p.edit
        p.edit -> p.review
        q.translate -> q.proofread
        q.proofread -> q.approve
        p.edit -> q.translate 'Send copy'
        p.review -> q.approve 'Sync'
        p.edit -> q.proofread
    }
    views { view index { include *, p.**, q.**; autoLayout LeftRight } }";
    let ws = c4_model::load(&[c4_model::Source { name: "workflows.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let v = ws.model.compute_view("index").unwrap();
    let d = crate::layout(&v, &ws.model.colors);
    check_clearance(&d);
    let x = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap().x;
    assert!(x("p.edit") <= x("q.translate"));
    assert_eq!(x("p.review"), x("q.proofread"));
    assert!(x("p.draft") < x("p.edit") && x("p.edit") < x("p.review"));
    assert!(x("q.translate") < x("q.proofread") && x("q.proofread") < x("q.approve"));
}

#[test]
fn captions_follow_connections_across_nested_containers() {
    all_directions(
        "handoff",
        "specification { element task }
        model {
            p = task 'Print' { a = task; b = task; c = task }
            q = task 'Shipping' { team = task 'Dispatch' { x = task; y = task } }
            p.a -> p.b
            p.b -> p.c
            q.team.x -> q.team.y
            p.b -> q.team 'Send order'
            p.c -> q.team.y 'Confirm'
        }
        views { view index { include *, p.**, q.** } }"
            .into(),
    );
}

#[test]
fn shared_entry_leads_both_regions_on_a_widescreen_and_replication_takes_the_short_route() {
    let model = c4_model::load(&[c4_model::Source {
        name: "shop.c4".into(),
        text: include_str!("../../../examples/shop.c4").into(),
    }])
    .model;
    let d = crate::layout(&model.compute_view("production").unwrap(), &model.colors);
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
    let (entry, eu, us) = (node("prod.edge"), node("prod.eu"), node("prod.us"));
    assert!(entry.x + entry.width < eu.x.min(us.x));
    let center = |n: &Node| n.y + n.height / 2.0;
    let upper = center(node("prod.eu.k8s.api"));
    let lower = center(node("prod.us.k8s.api"));
    assert!((center(entry) - (upper + lower) / 2.0).abs() < entry.height / 2.0);
    let edge =
        d.edges.iter().find(|e| e.source == "prod.eu.primary" && e.target == "prod.us.replica").unwrap();
    let line = samples(edge);
    let distance = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
    let length: f64 = line.windows(2).map(|p| distance(p[0], p[1])).sum();
    assert!(length < 1.1 * distance(line[0], *line.last().unwrap()));
}

#[test]
fn a_tight_caption_clears_its_diagonal_without_losing_the_line() {
    let model = c4_model::load(&[c4_model::Source {
        name: "shop.c4".into(),
        text: include_str!("../../../examples/shop.c4").into(),
    }])
    .model;
    let d = crate::layout(&model.compute_view("index").unwrap(), &model.colors);
    let owner = d.edges.iter().find(|e| e.id == "customer->shop").unwrap();
    let [l, t, r, b] = owner.label_bounds().unwrap();
    let near = |gap: f64| crate::graph::stroke::path_hits(&owner.path, [l - gap, t - gap, r + gap, b + gap]);
    assert!(!near(3.0) && near(11.0));
}

#[test]
fn banking_services_can_exchange_events_across_two_columns() {
    let text = "specification { element service }
    model {
        bus = service { requests = service; events = service }
        apps = service { accounts = service; alerts = service }
        bus.requests -> apps.accounts
        apps.accounts -> bus.events
        bus.events -> apps.alerts
        bus.requests -> apps.alerts
    }
    views { view index { include *, bus.**, apps.**; autoLayout LeftRight } }";
    let ws = c4_model::load(&[c4_model::Source { name: "services.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("index").unwrap();
    let d = crate::layout(&view, &ws.model.colors);
    check_clearance(&d);
    let x = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap().x;
    assert_eq!(x("bus.requests"), x("bus.events"));
    assert_eq!(x("apps.accounts"), x("apps.alerts"));
    assert_eq!(d.edges.len(), 4);
    assert!(d.edges.iter().any(|e| e.source == "apps.accounts" && e.target == "bus.events"));
}

#[test]
fn boutique_checkout_and_cart_keep_their_fans_together() {
    let text = "specification { element service }
    model {
        user = service
        shop = service {
            mail = service
            checkout = service
            cart = service
            log = service
            pay = service
            ship = service
            catalog = service
            web = service
            db = service
        }
        user -> shop.web 'Visit'
        shop.checkout -> shop.pay 'Pay'
        shop.checkout -> shop.ship 'Ship'
        shop.checkout -> shop.mail 'Confirm'
        shop.checkout -> shop.log 'Record'
        shop.cart -> shop.catalog 'Browse'
        shop.cart -> shop.log 'Record'
        shop.pay -> shop.db 'Update'
        shop.ship -> shop.db 'Save'
        shop.catalog -> shop.db 'Read'
        shop.web -> shop.cart 'Add'
        shop.web -> shop.catalog 'Search'
        shop.web -> shop.pay 'Rates'
        shop.web -> shop.checkout 'Order'
        shop.web -> shop.ship 'Quote'
    }
    views { view index { include *, shop.*; autoLayout TopBottom } }";
    let ws = c4_model::load(&[c4_model::Source { name: "store.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let v = ws.model.compute_view("index").unwrap();
    let d = crate::layout(&v, &ws.model.colors);
    // Already balanced fans should retain their parallel service rows.
    let y = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap().y;
    assert_eq!(y("shop.cart"), y("shop.checkout"));
    assert_eq!(y("shop.mail"), y("shop.ship"));
    check_clearance(&d);
    let lines: Vec<_> = d.edges.iter().map(samples).collect();
    let pairs: usize = lines
        .iter()
        .enumerate()
        .map(|(i, l)| lines[..i].iter().filter(|other| crossing(l, other)).count())
        .sum();
    assert!(pairs <= 1, "{pairs} crossing pairs");
}

#[test]
fn banking_observability_keeps_the_application_outside_and_reads_forward() {
    let text = "specification { element service }
    model {
        app = service
        monitoring = service {
            metrics = service
            dashboard = service
            traces = service
            collector = service
        }
        monitoring.metrics -> app 'Scrape'
        monitoring.dashboard -> monitoring.metrics 'Query'
        monitoring.dashboard -> monitoring.traces 'Query'
        app -> monitoring.collector 'Trace'
        monitoring.collector -> monitoring.traces 'Export'
    }
    views { view index { include *, monitoring.*; autoLayout TopBottom } }";
    let ws = c4_model::load(&[c4_model::Source { name: "monitoring.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("index").unwrap();
    let d = crate::layout(&view, &ws.model.colors);
    check_clearance(&d);
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
    let group = node("monitoring");
    let app = node("app");
    assert!(app.x + app.width <= group.x || group.x + group.width <= app.x);
    assert_eq!(node("monitoring.dashboard").y, node("monitoring.metrics").y);
    assert!(node("monitoring.dashboard").x < node("monitoring.metrics").x);
    assert!(node("monitoring.metrics").x < app.x);
    assert!(node("monitoring.metrics").y < node("monitoring.collector").y);
    assert!(node("monitoring.collector").y < node("monitoring.traces").y);
}

#[test]
fn banking_pods_keep_database_arrivals_apart() {
    let text = "specification { element service }
    model {
        bus = service
        worker = service {
            auth = service
            accounts = service
            transfers = service
            alerts = service
            db = service
            cache = service
        }
        bus -> worker.auth 'Auth'
        bus -> worker.accounts 'Account'
        bus -> worker.transfers 'Transfer'
        bus -> worker.alerts 'Notify'
        worker.auth -> worker.db 'Users'
        worker.accounts -> worker.db 'Balances'
        worker.transfers -> worker.db 'Transactions'
        worker.alerts -> worker.db 'Notifications'
        worker.auth -> worker.cache 'Sessions'
        worker.accounts -> worker.cache 'Lookup'
        worker.transfers -> worker.cache 'Send'
        worker.alerts -> worker.cache 'Subscribe'
    }
    views { view index { include *, worker.*; autoLayout TopBottom } }";
    let ws = c4_model::load(&[c4_model::Source { name: "pods.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let d = crate::layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors);
    check_clearance(&d);
    for target in ["worker.db", "worker.cache"] {
        let mut tips: Vec<_> =
            d.edges.iter().filter(|e| e.target == target).map(|e| e.path.last().unwrap().x).collect();
        tips.sort_by(f64::total_cmp);
        assert_eq!(tips.len(), 4);
        assert!(tips.windows(2).all(|p| p[1] - p[0] >= 11.99), "{tips:?}");
    }
}

#[test]
fn routes_leaving_a_container_do_not_cross_their_internal_siblings() {
    let text = "specification { element sys; element box }
        model {
            o0 = box; o1 = box
            c = sys 'C' {
                n0 = box 'c.n0'; n1 = box 'c.n1'; n2 = box 'c.n2'
            }
            c.n0 -> o1
            c.n2 -> c.n0
            c.n2 -> c.n1
            c.n2 -> o0
            c.n2 -> o1
            o0 -> c.n1
        }
        views { view index { include *, c.* } }";
    let ws = c4_model::load(&[c4_model::Source { name: "fan.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let d = crate::layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors);
    let path = |id| samples(d.edges.iter().find(|edge| edge.id == id).unwrap());
    assert!(!crossing(&path("c.n2->c.n1"), &path("c.n2->o1")));
    check_clearance(&d);
}

#[test]
fn playground_production_keeps_replicas_together_inside_the_cluster() {
    // Reduced deployment topology, including the group-to-group link
    // and the feedback loop from the broker to both order services.
    let text = "specification { deploymentNode host }
    deployment {
      host eks {
        host edge { host gateway }
        host ordering { host primary; host replica }
        host cart { host basket }
        host payments { host pay }
        host fulfilment { host inventory; host shipping }
        host notifications { host alerts }
      }
      host rds { host orderDb; host payDb; host stockDb }
      host cache { host redis }
      host queue { host broker }
      eks -> rds 'subnet'
      primary -> orderDb; replica -> orderDb; basket -> redis
      pay -> payDb; inventory -> stockDb
      gateway -> basket; gateway -> primary; gateway -> replica; gateway -> pay
      primary -> inventory; replica -> inventory; primary -> pay 'authorise payment'; replica -> pay
      primary -> broker 'publish'; replica -> broker 'publish'
      pay -> broker; inventory -> broker; broker -> shipping; broker -> alerts
      broker -> primary 'consume'; broker -> replica 'consume'
    }
    views {
        deployment view production { include *, eks.**, rds.*, cache.*, queue.* }
        deployment view vertical { include *, eks.**, rds.*, cache.*, queue.*; autoLayout TopBottom }
        deployment view ranked { include *, eks.**, rds.*, cache.*, queue.*; rank same { primary, replica } }
    }";
    let ws = c4_model::load(&[c4_model::Source { name: "production.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    for id in ["production", "vertical", "ranked"] {
        let d = crate::layout(&ws.model.compute_view(id).unwrap(), &ws.model.colors);
        assert_eq!((d.nodes.len(), d.edges.len()), (23, 22));
        check_clearance(&d);
        let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
        let primary = node("eks.ordering.primary");
        let replica = node("eks.ordering.replica");
        let gateway = node("eks.edge.gateway");
        let cluster = node("eks");
        if id == "production" {
            assert!(d.width > d.height);
            assert_eq!(primary.x, replica.x);
            assert!(gateway.x < primary.x);
            assert!(cluster.x + cluster.width <= node("rds").x);
            assert!(cluster.x + cluster.width <= node("queue").x);
            assert!(d.edges.iter().any(|e| e.source == "queue.broker" && e.target == primary.id));
        } else {
            assert_eq!(primary.y, replica.y);
            assert!(gateway.y < primary.y);
            assert!(cluster.y + cluster.height <= node("rds").y);
        }
    }
}

fn check_ortho(d: &Diagram) {
    check_clearance(d);
    for edge in &d.edges {
        for leg in edge.path.windows(4).step_by(3) {
            assert!(
                leg.iter().all(|p| p.x == leg[0].x) || leg.iter().all(|p| p.y == leg[0].y),
                "{}: {} has a diagonal {leg:?}",
                d.id,
                edge.id
            );
            assert_ne!(leg[0], leg[3], "{}: {} collapsed a leg", d.id, edge.id);
        }
    }
}

#[test]
fn orthogonal_routing_clears_examples() {
    for source in [
        include_str!("../../../examples/shop.c4"),
        include_str!("../../../examples/bigbank.c4"),
        include_str!("../../../examples/library/library.c4"),
        include_str!("../../../examples/delivery/delivery.c4"),
    ] {
        let model =
            c4_model::load(&[c4_model::Source { name: "example.c4".into(), text: source.into() }]).model;
        for def in &model.views {
            let mut view = model.compute_view(&def.id).unwrap();
            view.routing = c4_model::Routing::Ortho;
            for dir in
                [Direction::TopBottom, Direction::BottomTop, Direction::LeftRight, Direction::RightLeft]
            {
                view.direction = dir;
                view.explicit_direction = true;
                check_ortho(&crate::layout(&view, &model.colors));
            }
        }
    }
}

#[test]
fn orthogonal_detours_leave_space_for_both_markers_in_every_direction() {
    for direction in ["TopBottom", "BottomTop", "LeftRight", "RightLeft"] {
        let source = format!(
            "specification {{ element box }}
        model {{
            a = box b = box c = box d = box
            a -> b 'call'
            b -> c 'save'
            a -> d 'ask'
            d -> c 'send'
            a -> c 'bypass' {{ head diamond tail normal }}
        }}
        views {{ view index {{ include * autoLayout {direction} ortho }} }}"
        );
        let ws = c4_model::load(&[c4_model::Source { name: "detour.c4".into(), text: source }]);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        let view = ws.model.compute_view("index").unwrap();
        let diagram = crate::layout(&view, &ws.model.colors);
        check_ortho(&diagram);
        assert_eq!(diagram, crate::layout(&view, &ws.model.colors));
        let bypass = diagram.edges.iter().find(|e| e.title == "bypass").unwrap();
        assert!(bypass.path.len() > 4);
        assert_eq!(bypass.markers.len(), 2);
        for (marker, port) in bypass.markers.iter().zip([bypass.path[0], *bypass.path.last().unwrap()]) {
            let tip = marker.points[0];
            assert!((tip.x == port.x) ^ (tip.y == port.y));
        }
    }
}

#[test]
fn orthogonal_api_calls_from_different_apps_stay_distinct() {
    let model = c4_model::load(&[c4_model::Source {
        name: "bigbank.c4".into(),
        text: include_str!("../../../examples/bigbank.c4").into(),
    }])
    .model;
    let mut view = model.compute_view("apiApp").unwrap();
    view.routing = c4_model::Routing::Ortho;
    let d = crate::layout(&view, &model.colors);
    check_ortho(&d);

    // Two independent calls used to look like branches of the same line.
    // Compare rendered runs so the test doesn't depend on port positions.
    fn runs(e: &Edge) -> impl Iterator<Item = (bool, f64, f64, f64)> {
        e.path.windows(4).step_by(3).map(|leg| {
            let (a, b) = (leg[0], leg[3]);
            if a.x == b.x {
                (true, a.x, a.y.min(b.y), a.y.max(b.y))
            } else {
                (false, a.y, a.x.min(b.x), a.x.max(b.x))
            }
        })
    }
    for (i, e) in d.edges.iter().enumerate() {
        if e.labels.iter().any(|l| l.text == "Makes API calls to") {
            let [l, t, r, b] = e.label_bounds().unwrap();
            let near = |edge: &Edge| {
                crate::graph::stroke::path_hits(&edge.path, [l - 10.0, t - 10.0, r + 10.0, b + 10.0])
            };
            assert!(near(e), "{} lost its caption", e.id);
            assert!(
                !d.edges.iter().any(|other| other.id != e.id && near(other)),
                "{} has an ambiguous caption",
                e.id
            );
        }
        for other in &d.edges[..i] {
            if e.source == other.source
                || e.target == other.target
                || e.source == other.target
                || e.target == other.source
            {
                continue;
            }
            for (vertical, axis, start, end) in runs(e) {
                for (v, offset, lo, hi) in runs(other) {
                    if v == vertical && (axis - offset).abs() <= 2.0 {
                        assert!(end.min(hi) - start.max(lo) <= 20.0, "{} overlaps {}", e.id, other.id);
                    }
                }
            }
        }
    }
}
