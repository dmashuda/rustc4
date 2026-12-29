use super::*;
use c4_model::{Source, load};

fn shop() -> Model {
    let text = include_str!("../../../examples/shop.c4").to_string();
    let ws = load(&[Source { name: "shop/arch/shop.c4".into(), text }]);
    assert!(ws.diagnostics.is_empty());
    ws.model
}

#[test]
fn an_overview_to_start_from() {
    let text = overview(&shop());
    assert!(text.starts_with("14 elements, 15 relationships, 7 views.\nKinds: service 5, "), "{text}");
    assert!(text.contains("\n- shop (Shop, system), 9 inside: Sells things online"), "{text}");
    assert!(text.contains("\n- customer (Customer, actor): Browses the catalogue and places orders"));
}

#[test]
fn search_ranks_names_over_mentions() {
    let model = shop();
    let text = search(&model, "orders", None, None, 10);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].ends_with("elements:"), "{text}");
    assert_eq!(lines[1], "- shop.api.orders (Orders, service): Takes an order from basket to doorstep");
    // Mentioned in descriptions, further down.
    assert!(text.contains("- customer (Customer, actor): Browses the catalogue and places orders"), "{text}");
    assert!(
        text.contains("- shop.db (Database, database) [PostgreSQL]: Products, customers, orders"),
        "{text}"
    );

    // By technology, by tag, by kind alone, and by what a relationship says.
    assert!(search(&model, "kafka", None, None, 10).contains("shop.events"));
    assert_eq!(
        search(&model, "", None, Some("#next"), 10),
        "1 element:\n- shop.fulfilment (Fulfilment, service) [Rust]: Tells the warehouse what to ship"
    );
    assert!(search(&model, "", Some("actor"), None, 10).starts_with("2 elements:"));
    let cards = search(&model, "cards", None, None, 10);
    assert!(
        cards.contains("1 relationship:\n- shop.api.orders -> payments: charges cards through [HTTPS]"),
        "{cards}"
    );
    assert!(search(&model, "zebra", None, None, 10).starts_with("Nothing matches 'zebra'."));
    assert!(search(&model, "service", None, None, 2).ends_with("more."), "the rest are counted");
}

#[test]
fn an_element_in_full() {
    let model = shop();
    let text = element(&model, "shop.api").unwrap();
    assert!(text.starts_with(
            "shop.api (API, service)\nTechnology: Rust\nSummary: One front door for every client\nWritten in: shop/arch/shop.c4:"
        ));
    assert!(text.contains("\nInside: shop (Shop, system)"));
    assert!(text.contains("\nIn views: shop, api, orders"), "{text}");
    assert!(text.contains("\n\nContains:\n- shop.api.catalogue (Catalogue, service)"));
    assert!(text.contains(
        "- payments (Payment provider, external): charges cards through [HTTPS] (through shop.api.orders)"
    ));
    assert!(text.contains("\n\nUsed by:\n- shop.web (Storefront, app): calls [HTTPS, JSON]"));
    // A short name that only one element has is enough.
    assert!(element(&model, "fulfilment").unwrap().starts_with("shop.fulfilment (Fulfilment, service)"));
    let missing = element(&model, "shop.order").unwrap_err();
    assert!(
        missing.starts_with("There is no element 'shop.order'. Did you mean:\n- shop.api.orders"),
        "{missing}"
    );
}

#[test]
fn following_dependencies_at_the_level_asked() {
    let model = shop();
    // A whole system: what its parts reach are other top-level things.
    let text = neighbors(&model, "shop", Direction::Both, 3).unwrap();
    assert!(text.contains("shop uses:\nDirectly (3):\n- payments (Payment provider, external): charges cards through [HTTPS]"), "{text}");
    assert!(
        text.contains("\n2 steps away (1):\n- customer (Customer, actor): emails (through mail)"),
        "{text}"
    );
    assert!(
        text.contains("shop is used by:\nDirectly (1):\n- customer (Customer, actor): shops with"),
        "{text}"
    );

    // One part: only its own, and as parts.
    let text = neighbors(&model, "shop.events", Direction::Out, 5).unwrap();
    assert!(
        text.contains("Directly (1):\n- shop.fulfilment (Fulfilment, service) [Rust]")
            || text.contains("- shop.fulfilment (Fulfilment, service): delivers"),
        "{text}"
    );
    assert!(text.contains("2 steps away (2):\n- mail (Email service, external): sends updates through (through shop.fulfilment)"), "{text}");
    let text = neighbors(&model, "payments", Direction::Out, 2).unwrap();
    assert!(text.ends_with("payments uses:\nNothing: it uses nothing outside itself."), "{text}");
}

#[test]
fn how_one_thing_reaches_another() {
    let model = shop();
    let text = path(&model, "customer", "payments").unwrap();
    assert!(text.starts_with("2 steps:\ncustomer (Customer, actor)\n  -> shops with  (customer -> shop.web)\nshop (Shop, system)\n"), "{text}");
    assert!(text.ends_with("  -> charges cards through [HTTPS]  (shop.api.orders -> payments)\npayments (Payment provider, external)"), "{text}");
    // Between parts, part by part.
    let text = path(&model, "shop.web", "shop.fulfilment").unwrap();
    assert!(text.starts_with("3 steps:"), "{text}");
    assert!(text.contains("shop.events (Order events, queue)"));
    // Only the other way round.
    let text = path(&model, "payments", "shop.web").unwrap();
    assert!(text.starts_with("Nothing leads from payments to shop.web, but the other way round"), "{text}");
    assert!(path(&model, "shop", "shop.api").unwrap().contains("one is part of the other"));
    assert!(path(&model, "payments", "staff").unwrap().starts_with("No chain of relationships"));
    assert!(path(&model, "nope", "shop").is_err());
}

#[test]
fn views_as_text() {
    let model = shop();
    assert!(views(&model).starts_with(
        "- index: Landscape. The shop and everything around it\n- shop: Inside the shop (of shop)"
    ));
    let text = view(&model, "index").unwrap();
    assert!(text.starts_with(
        "index: Landscape\nThe shop and everything around it\nLinks: Architecture notes <https://example.com/shop/architecture>\n\n5 elements:\n- customer (Customer, actor)"
    ));
    assert!(text.contains("- shop (Shop, system) (closer: view shop)"));
    assert!(
        text.contains("- shop -> payments: charges cards through [HTTPS] (more: view checkout)"),
        "{text}"
    );
    assert!(text.contains("\n\n5 relationships:\n- customer -> shop: shops with"), "{text}");
    let text = view(&model, "shop").unwrap();
    assert!(
        text.contains("- shop (Shop, system)\n  - shop.web (Storefront, app) [TypeScript, React]"),
        "{text}"
    );
    assert!(text.contains("- shop.api -> shop.db: reads; reads and writes"), "{text}");
    assert!(
        view(&model, "nope").unwrap_err().starts_with("There is no view 'nope'. The views are:\n- index")
    );
}

#[test]
fn where_things_are_deployed() {
    let model = shop();
    assert!(overview(&model).ends_with("\n\nDeployment: 7 nodes, 7 deployed instances."));
    assert!(
        views(&model)
            .contains("- production: Production (deployment: where things run). Where the shop runs")
    );
    let text = element(&model, "shop.db").unwrap();
    assert!(
        text.contains("\nDeployed as: prod.eu.primary, prod.us.replica\nIn views: shop, api, orders"),
        "{text}"
    );
    let text = view(&model, "production").unwrap();
    assert!(
        text.starts_with(
            "production: Production\nWhere the shop runs\n\n13 deployment nodes and instances:\n- prod.edge (CDN, host)\n  - prod.edge.web (Storefront, app) [TypeScript, React] (instance of shop.web)"
        ),
        "{text}"
    );
    assert!(
        text.contains("\n\n7 relationships:\n- prod.eu.primary -> prod.us.replica: replicates to"),
        "{text}"
    );
    assert!(text.contains("- prod.us.k8s.api -> prod.us.replica: reads; reads and writes"), "{text}");
}

#[test]
fn a_group_of_a_view_is_said_without_a_name() {
    let text = "specification { element box }
        model { a = box; b = box; c = box }
        views { view index { group 'Pair' { include a; group { include b } }; include c } }";
    let ws = load(&[Source { name: "m.c4".into(), text: text.into() }]);
    assert_eq!(
        view(&ws.model, "index").unwrap(),
        "index: Landscape\n\n3 elements:\n- group 'Pair':\n  - a (a, box)\n  - group:\n    - b (b, box)\n- c (c, box)"
    );
}

#[test]
fn a_step_says_which_blocks_it_is_in() {
    let text = view(&shop(), "checkoutSequence").unwrap();
    assert!(
        text.contains("\n- 3. shop.api.orders -> payments: charges the card [HTTPS] (more: view checkout)\n"),
        "{text}"
    );
    assert!(text.contains("\n- 4. payments -> shop.api.orders: approved {alt the card is good}\n"), "{text}");
    assert!(text.contains(": saves the order {alt the card is good > parallel}\n"), "{text}");
    assert!(text.contains(": refused {alt else the card is refused}\n"), "{text}");
    let text = view(&shop(), "checkout").unwrap();
    assert!(
        text.contains("\n- 4. shop.api.orders -> payments: charges the card [HTTPS] (metadata: timeout=30s)"),
        "{text}"
    );
}

#[test]
fn shared_deployment_arrows_report_technology_in_each_direction() {
    let text = "specification { deploymentNode host }
        deployment {
            host api; host cache
            api -> cache 'sync' { technology 'TCP' }
            cache -> api 'sync' { technology 'UDP' }
        }
        views { deployment view sync { include * } }";
    let ws = load(&[Source { name: "sync.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.compute_view("sync").unwrap().edges.len(), 1);
    let answer = view(&ws.model, "sync").unwrap();
    assert!(
        answer.ends_with("2 relationships:\n- api -> cache: sync [TCP]\n- cache -> api: sync [UDP]"),
        "{answer}"
    );
}

#[test]
fn view_reports_a_relationship_override_and_separates_notes_from_descriptions() {
    let source = "specification { element box }
        model { a = box; b = box; a -> b 'calls' }
        views {
            view index { include a -> b with { description 'Local' } }
            dynamic view flow { a -> b { notes 'Explain' description 'Details' } }
        }";
    let ws = load(&[Source { name: "m.c4".into(), text: source.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert!(view(&ws.model, "index").unwrap().ends_with("calls (description: Local)"));
    assert!(view(&ws.model, "flow").unwrap().ends_with("calls (description: Details) (notes: Explain)"));
}

#[test]
fn view_lists_notes_and_the_parts_behind_an_instance_relationship() {
    let source = "specification { element box deploymentNode vm }
        model { a = box { sub = box } b = box }
        deployment { vm prod { x = instanceOf a y = instanceOf b x.sub -> y 'calls' } }
        views { deployment view live {
            include prod.x with { notes 'Box' }
            include prod.x -> prod.y with { description 'Details' notes 'Line' }
        } }";
    let ws = load(&[Source { name: "m.c4".into(), text: source.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let output = view(&ws.model, "live").unwrap();
    assert!(output.contains("prod.x (a, box) (notes: Box)"));
    assert!(output.ends_with("calls (prod.x.sub -> prod.y) (description: Details) (notes: Line)"));
}
