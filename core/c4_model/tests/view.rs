use crate::{Arrow, Direction, IconPosition, Rank, Severity, Size, Source, load};

const SHOP: &str = "
        specification {
            element actor { style { shape person; color green } }
            element system
            element component
            relationship async { line dotted; color amber }
            tag next
        }
        model {
            customer = actor 'Customer'
            shop = system 'Shop' {
                ui = component 'Web app' 'What the customer sees' 'React' { style { shape browser } }
                api = component 'API' { #next }
                db = component 'Database' { style { shape storage } }
                ui -> api 'calls'
                api -> db 'reads and writes'
            }
            mail = system 'Mail' {
                smtp = component 'SMTP'
            }
            customer -> shop.ui 'browses'
            customer -> shop 'buys from'
            shop.api -[async]-> mail.smtp 'sends receipts'
            mail -> customer 'delivers'
        }
        views {
            view index { include * }
            view shop of shop { include * ; autoLayout LeftRight }
            view api of shop.api { include * }
            view styled extends index {
                exclude mail
                include shop.*
                style shop.* { color muted }
                style element.tag = #next { color red }
            }
            view picked {
                include -> shop.api ->, customer
                exclude -> mail
            }
        }";

fn shop() -> crate::Workspace {
    let ws = load(&[Source { name: "shop.c4".into(), text: SHOP.into() }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| d.to_string()).collect();
    assert!(messages.is_empty(), "{messages:#?}");
    ws
}

fn summary(view: &crate::ComputedView) -> (Vec<&str>, Vec<String>) {
    (
        view.nodes.iter().map(|n| n.id.as_str()).collect(),
        view.edges.iter().map(|e| format!("{} | {}", e.id, e.label)).collect(),
    )
}

#[test]
fn a_box_says_its_summary_and_keeps_the_description_for_later() {
    let source = SHOP
        .replace(
            "api = component 'API' { #next }",
            "api = component 'API' {
                    #next
                    summary 'Takes orders'
                    description 'Takes orders, checks them against the stock and hands them on.'
                }",
        )
        .replace(
            "include -> shop.api ->, customer",
            "include -> shop.api ->, customer, shop.ui with { summary 'Shop front' }",
        );
    let ws = load(&[Source { name: "shop.c4".into(), text: source }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let api = &ws.model.elements[ws.model.index_of("shop.api").unwrap()];
    assert_eq!(
        (api.summary.as_str(), api.description.as_str()),
        ("Takes orders", "Takes orders, checks them against the stock and hands them on.")
    );
    let view = ws.model.compute_view("picked").unwrap();
    let said = |id: &str| view.nodes.iter().find(|n| n.id == id).unwrap().description.as_str();
    assert_eq!(said("shop.api"), "Takes orders");
    // No summary: the description. One given in the view wins.
    assert_eq!(said("shop.ui"), "Shop front");
    assert_eq!(said("shop.db"), "");
}

#[test]
fn a_landscape_lifts_relationships_to_what_shows() {
    let ws = shop();
    let view = ws.model.compute_view("index").unwrap();
    let (nodes, edges) = summary(&view);
    assert_eq!(nodes, ["customer", "shop", "mail"]);
    // Two different things go from the customer to the shop.
    assert_eq!(edges, ["customer->shop | [...]", "shop->mail | sends receipts", "mail->customer | delivers"]);
    assert_eq!(view.title, "Landscape");
    assert_eq!(view.nodes[0].style.shape, crate::Shape::Person);
    assert_eq!(view.nodes[1].navigate_to.as_deref(), Some("shop"));
    assert_eq!(view.edges[1].style.line, crate::Line::Dotted);
    assert!(view.nodes.iter().all(|n| !n.group));
}

#[test]
fn a_view_of_an_element_shows_its_children_and_neighbours() {
    let ws = shop();
    let view = ws.model.compute_view("shop").unwrap();
    let (nodes, edges) = summary(&view);
    assert_eq!(nodes, ["customer", "shop", "shop.ui", "shop.api", "shop.db", "mail"]);
    assert_eq!(
        edges,
        [
            "shop.ui->shop.api | calls",
            "shop.api->shop.db | reads and writes",
            "customer->shop.ui | browses",
            "shop.api->mail | sends receipts",
        ]
    );
    assert!(view.nodes[1].group);
    assert_eq!(view.nodes[2].parent.as_deref(), Some("shop"));
    assert_eq!(view.nodes[1].navigate_to, None, "not to the view it is in");
    assert_eq!(view.nodes[3].navigate_to.as_deref(), Some("api"));
    assert_eq!(view.direction, crate::Direction::LeftRight);
    assert_eq!(view.title, "Shop");
}

#[test]
fn neighbours_are_as_far_out_as_they_can_be() {
    let ws = shop();
    let view = ws.model.compute_view("api").unwrap();
    let (nodes, edges) = summary(&view);
    // Siblings stay siblings; another system shows as the system.
    assert_eq!(nodes, ["shop.ui", "shop.api", "shop.db", "mail"]);
    assert_eq!(
        edges,
        [
            "shop.ui->shop.api | calls",
            "shop.api->shop.db | reads and writes",
            "shop.api->mail | sends receipts"
        ]
    );
}

#[test]
fn extending_excluding_and_styling() {
    let ws = shop();
    let view = ws.model.compute_view("styled").unwrap();
    let (nodes, _) = summary(&view);
    assert_eq!(nodes, ["customer", "shop", "shop.ui", "shop.api", "shop.db"]);
    let color = |id: &str| view.nodes.iter().find(|n| n.id == id).unwrap().style.color.as_str();
    assert_eq!(color("customer"), "green");
    assert_eq!(color("shop.ui"), "muted");
    assert_eq!(color("shop.api"), "red", "later rules win");

    let view = ws.model.compute_view("picked").unwrap();
    let (nodes, edges) = summary(&view);
    assert_eq!(nodes, ["customer", "shop", "shop.ui", "shop.api", "shop.db", "mail"]);
    assert!(!edges.iter().any(|e| e.contains("->mail")), "{edges:?}");
}

#[test]
fn a_dynamic_view_shows_its_steps_in_order() {
    let source = SHOP.replace(
        "view index { include * }",
        "view index { include * }
            dynamic view checkout {
                title 'Checking out'
                customer -> shop.ui 'presses Buy'
                shop.ui -> shop.api
                shop.api -> shop.db 'saves the order' 'SQL' { notes 'One transaction.' }
                parallel {
                    shop.api -[async]-> mail.smtp
                    shop.ui <- shop.api 'order number' { line solid }
                }
                customer <- shop.ui -> shop.api 'asks again'
                shop.api -> shop.api 'checks the stock'
                include shop
                variant sequence
                shop -> shop.api
                nobody -> shop
            }",
    );
    let ws = load(&[Source { name: "shop.c4".into(), text: source }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| d.to_string()).collect();
    assert_eq!(
        messages,
        [
            "shop.c4:41:17: error: A step cannot go between an element and something inside it: name two elements side by side, or one twice for a step it takes alone.",
            "shop.c4:42:17: error: There is no element 'nobody'.",
        ]
    );
    assert!(ws.model.view_ids().contains(&"checkout"));
    let view = ws.model.compute_view("checkout").unwrap();
    assert_eq!(view.kind, crate::ViewKind::Dynamic { sequence: true });
    assert_eq!((view.title.as_str(), view.direction), ("Checking out", crate::Direction::LeftRight));
    let (nodes, edges) = summary(&view);
    // The ends of every step, and the group that was asked for; not
    // everything the model has between them.
    assert_eq!(nodes, ["customer", "shop", "shop.ui", "shop.api", "shop.db", "mail.smtp"]);
    // Keep the requested group around the participants.
    let sequence = view.taking_part();
    assert_eq!(summary(&sequence).0, ["shop", "customer", "shop.ui", "shop.api", "shop.db", "mail.smtp"]);
    assert!(sequence.nodes[0].group);
    assert_eq!(sequence.nodes[2].parent.as_deref(), Some("shop"));
    assert_eq!(sequence.edges.len(), view.edges.len());
    assert_eq!(
        edges,
        [
            "customer->shop.ui#1 | 1. presses Buy",
            // Said as the model says it, where the step says nothing.
            "shop.ui->shop.api#2 | 2. calls",
            "shop.api->shop.db#3 | 3. saves the order",
            "shop.api->mail.smtp#4.1 | 4.1. sends receipts",
            "shop.api->shop.ui#4.2 | 4.2. order number",
            // An answer going back is not the relationship going forward.
            "shop.ui->customer#5 | 5",
            "shop.ui->shop.api#6 | 6. asks again",
            // A step it takes alone.
            "shop.api->shop.api#7 | 7. checks the stock",
        ]
    );
    assert_eq!(
        (view.edges[2].technology.as_str(), view.edges[2].notes.as_str()),
        ("SQL", "One transaction.")
    );
    assert_eq!(view.edges[3].style.line, crate::Line::Dotted);
    assert_eq!(view.edges[4].style.line, crate::Line::Solid);
    assert_eq!(view.edges[1].relations.len(), 1);
}

#[test]
fn names_resolve_from_where_they_are_written() {
    let ws = load(&[
        Source {
            name: "a.c4".into(),
            text: "specification { element box }
                       model { a = box { inner = box; inner -> other } }"
                .into(),
        },
        Source {
            name: "b.c4".into(),
            text: "model { b = box { other = box } extend a { extra = box { -> inner } } nowhere -> a }"
                .into(),
        },
    ]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| d.to_string()).collect();
    assert_eq!(messages, ["b.c4:1:71: error: There is no element 'nowhere'."]);
    let ends: Vec<_> = ws
        .model
        .relations
        .iter()
        .map(|r| (ws.model.elements[r.source].fqn.as_str(), ws.model.elements[r.target].fqn.as_str()))
        .collect();
    assert_eq!(ends, [("a.inner", "b.other"), ("a.extra", "a.inner")]);
    // No views written: a landscape is there anyway, and a way into
    // each element that has something inside.
    assert_eq!(ws.model.view_ids(), ["index"]);
    let landscape = ws.model.compute_view("index").unwrap();
    assert_eq!(landscape.nodes[0].navigate_to.as_deref(), Some("a"));
    let inside: Vec<_> = ws.model.compute_view("a").unwrap().nodes.iter().map(|n| n.id.clone()).collect();
    assert_eq!(inside, ["a", "a.inner", "b", "a.extra"]);
    assert_eq!(ws.model.compute_view("a").unwrap().title, "a");
}

#[test]
fn rank_names_what_the_view_shows() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element box }
model {
  a = box { inner = box }
  b = box
  c = box
}
views {
  view v {
    include *
    rank { a, b, a, nowhere }
    rank sink { c, a.inner }
    rank source { a.inner }
    rank sideways { a }
  }
  view w extends v { exclude b }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert!(messages[0].starts_with("10:") && messages[0].contains("nowhere"), "{messages:#?}");
    assert_eq!(messages[1], "13:Unknown rank 'sideways': use same, min, max, source or sink.");
    // Named twice counts once; what is not in the view is not named;
    // a block left with nothing is not there.
    let ranks = |id: &str| -> Vec<(Rank, Vec<String>)> {
        let view = ws.model.compute_view(id).unwrap();
        view.ranks.iter().map(|r| (r.rank, r.nodes.clone())).collect()
    };
    assert_eq!(
        ranks("v"),
        [(Rank::Same, vec!["a".to_string(), "b".to_string()]), (Rank::Sink, vec!["c".to_string()])]
    );
    assert_eq!(ranks("w"), [(Rank::Same, vec!["a".to_string()]), (Rank::Sink, vec!["c".to_string()])]);
}

#[test]
fn sizes_stacks_and_spacing_reach_the_view() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
  element box { style { size lg; multiple true; sizing fixed } }
  element odd { style { size huge; multiple yes; sizing huge } }
}
model {
  a = box
  b = box { style { size xsmall; padding xl; textSize small; multiple false; sizing auto } }
  c = odd
}
views {
  view v { include *, c with { textSize xl; sizing fixed }
    style a { padding sm }
    autoLayout BottomTop 90 30 }
  view w { include *; style a { sizing auto }
    autoLayout TopBottom 0 24 }
  view x { include *; autoLayout LeftRight 90 0 }
  view y { include *; autoLayout LeftRight 0 0 }
  view z { autoLayout TopBottom 2001 }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(
        messages,
        [
            "3:'huge' is not a size: use xsmall, small, medium, large or xlarge (or xs, sm, md, lg, xl).",
            "3:'yes' is not true or false: write 'multiple true'.",
            "3:'huge' is not a sizing: use auto or fixed.",
            "18:'2001' is not a distance: use a number of pixels, like 120.",
        ]
    );
    let gaps = |id| {
        let view = ws.model.compute_view(id).unwrap();
        (view.rank_gap, view.node_gap)
    };
    assert_eq!(gaps("w"), (None, Some(24.0)));
    assert_eq!(gaps("x"), (Some(90.0), None));
    assert_eq!(gaps("y"), (None, None));
    let view = ws.model.compute_view("v").unwrap();
    assert_eq!(
        (view.direction, view.rank_gap, view.node_gap),
        (Direction::BottomTop, Some(90.0), Some(30.0))
    );
    use crate::Sizing;
    assert_eq!(view.nodes[0].style.sizing, Sizing::Fixed);
    assert_eq!(view.nodes[1].style.sizing, Sizing::Auto);
    assert_eq!(view.nodes[2].style.sizing, Sizing::Fixed);
    assert_eq!(ws.model.compute_view("w").unwrap().nodes[0].style.sizing, Sizing::Auto);
    let looks: Vec<_> = view
        .nodes
        .iter()
        .map(|n| (n.style.size, n.style.padding, n.style.text_size, n.style.multiple))
        .collect();
    assert_eq!(
        looks,
        [
            (Size::Large, Size::Small, Size::Medium, true),
            (Size::XSmall, Size::XLarge, Size::Small, false),
            (Size::Medium, Size::Medium, Size::XLarge, false),
        ]
    );
}

#[test]
fn an_icon_is_a_url_or_an_svg_among_the_sources() {
    let model = Source {
        name: "shop/arch/m.c4".into(),
        text: "specification {
  element box { style { icon ./icons/box.svg; iconPosition top } }
}
model {
  a = box
  b = box { icon 'data:image/png;base64,iVBORw=='; style { iconSize xl; iconPosition right } }
  c = box { icon none }
  d = box { icon ../shared.svg }
  e = box { style { size lg } }
}
views {
  view v { include *, e with { icon ../shared.svg }
    style c { icon 'data:image/svg+xml;base64,PHN2Zy8+'; iconPosition bottom } }
}"
        .into(),
    };
    let image = |name: &str, text: &str| Source { name: name.into(), text: text.into() };
    // Without the images: each is asked for, by where it would be.
    let ws = load(std::slice::from_ref(&model));
    assert_eq!(ws.wanted, ["shop/arch/icons/box.svg", "shop/shared.svg"]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(
        messages,
        [
            "2:There is no file 'shop/arch/icons/box.svg' for this icon: check the path and the model roots.",
            "8:There is no file 'shop/shared.svg' for this icon: check the path and the model roots.",
            "12:There is no file 'shop/shared.svg' for this icon: check the path and the model roots.",
        ]
    );
    // With them, they are just more sources, and not read as a model.
    let ws =
        load(&[model, image("shop/arch/icons/box.svg", "<svg/>"), image("shop/shared.svg", "<svg>ab</svg>")]);
    assert!(ws.diagnostics.is_empty() && ws.wanted.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("v").unwrap();
    let icons: Vec<_> = view
        .nodes
        .iter()
        .map(|n| (n.style.icon.as_deref().unwrap_or("-"), n.style.icon_scale(), n.style.icon_position))
        .collect();
    let (boxed, shared) =
        ("data:image/svg+xml;base64,PHN2Zy8+", "data:image/svg+xml;base64,PHN2Zz5hYjwvc3ZnPg==");
    assert_eq!(
        icons,
        [
            (boxed, Size::Medium, IconPosition::Top),
            ("data:image/png;base64,iVBORw==", Size::XLarge, IconPosition::Right),
            // None of its own, then one from the view's style.
            ("data:image/svg+xml;base64,PHN2Zy8+", Size::Medium, IconPosition::Bottom),
            (shared, Size::Medium, IconPosition::Top),
            // As big as its box, unless it says.
            (shared, Size::Large, IconPosition::Top),
        ]
    );
}

#[test]
fn notation_is_the_kinds_unless_something_says_otherwise() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
  element box { notation 'A box' }
  element plain
  relationship async { notation 'Does not wait' }
}
model {
  a = box
  b = box { notation 'A special box' }
  c = plain
  a -[async]-> b
  a -> c { notation 'By hand' }
  b -> c
}
views {
  view v { include *, c with { notation 'In this view' } }
  dynamic view d { a -> b; a -[async]-> c; b -> c }
  view styled {
    include *, b with { notation 'Said last' }
    style a, b { notation 'Deprecated' }
    style c { color red }
  }
  view shared { include *; global style old }
}
global { style old element.kind = box { notation 'Old' } }"
            .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("v").unwrap();
    let nodes: Vec<_> = view.nodes.iter().map(|n| n.notation.as_str()).collect();
    assert_eq!(nodes, ["A box", "A special box", "In this view"]);
    let edges: Vec<_> = view.edges.iter().map(|e| e.notation.as_str()).collect();
    assert_eq!(edges, ["Does not wait", "By hand", ""]);
    // A step: its relationship's, or its own kind's.
    let steps = ws.model.compute_view("d").unwrap();
    let edges: Vec<_> = steps.edges.iter().map(|e| e.notation.as_str()).collect();
    assert_eq!(edges, ["Does not wait", "Does not wait", ""]);
    // A view's style says it over the kind; `with` over the style.
    let said = |id: &str| {
        let view = ws.model.compute_view(id).unwrap();
        view.nodes.iter().map(|n| n.notation.clone()).collect::<Vec<_>>()
    };
    assert_eq!(said("styled"), ["Deprecated", "Said last", ""]);
    assert_eq!(said("shared"), ["Old", "Old", ""]);
}

#[test]
fn the_rest_of_how_likec4_writes_a_model() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
  tag slow
  tag infra
  tag extra
  color brand rgb(255, 128, 0)
  color brand2 rgb(0 128 255)
  element box { #infra }
  relationship async {
    #slow
    title 'Asynchronous'
    description 'Does not wait'
    technology 'Kafka'
  }
}
model {
  a = box 'A' {
    #extra
    description '''
      Says \"hello\", and it's **bold**.
    '''
    metadata {
      owner 'core'
      regions ['us', 'eu']
    }
  }
  b = box 'B' { style { color brand } }
  c = box 'C'
  a <-> b 'talk'
  a -[async]<-> c
  b .async c 'by hand'
  b -> c 'opens' 'In a browser' 'HTTPS'
  b -> a 'two' 'Only a description'
  extend a.nothing
  extend a {
    #slow #extra
    metadata { regions 'ap' }
    link https://example.com 'More'
    inner = box
  }
  extend b -> c 'opens' {
    #slow
    metadata { latency '150ms' }
  }
}
views {
  view regions { include * where metadata.regions is 'eu' }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| d.to_string()).collect();
    assert_eq!(messages, ["m.c4:33:10: error: There is no element 'a.nothing' to extend."]);
    let m = &ws.model;
    let a = m.element("a").unwrap();
    assert_eq!(a.description, "Says \"hello\", and it's **bold**.");
    // Its kind's tags, its own, and what `extend` adds, once each.
    assert_eq!(a.tags, ["infra", "extra", "slow"]);
    let pairs = |list: &[(String, String)]| {
        list.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(pairs(&a.metadata), "owner=core regions=us regions=eu regions=ap");
    assert_eq!(a.links, [("https://example.com".to_string(), "More".to_string())]);
    assert!(m.element("a.inner").is_some());
    assert_eq!(m.colors["brand"], "#ff8000");
    assert_eq!(m.colors["brand2"], "#0080ff");

    let rel = |i: usize| &m.relations[i];
    // Both ways: a mark at each end.
    assert_eq!((rel(0).style.head, rel(0).style.tail), (Arrow::Normal, Arrow::Normal));
    assert_eq!((rel(1).kind.as_deref(), rel(1).style.tail), (Some("async"), Arrow::Normal));
    // What the kind says, unless the relationship does.
    assert_eq!(
        (rel(1).title.as_str(), rel(1).description.as_str(), rel(1).technology.as_str()),
        ("Asynchronous", "Does not wait", "Kafka")
    );
    assert_eq!((rel(2).kind.as_deref(), rel(2).title.as_str()), (Some("async"), "by hand"));
    assert_eq!(rel(2).tags, ["slow"]);
    // Title, description, technology, in that order.
    assert_eq!(
        (rel(3).title.as_str(), rel(3).description.as_str(), rel(3).technology.as_str()),
        ("opens", "In a browser", "HTTPS")
    );
    assert_eq!((rel(4).description.as_str(), rel(4).technology.as_str()), ("Only a description", ""));
    assert_eq!(rel(3).tags, ["slow"]);
    assert_eq!(pairs(&rel(3).metadata), "latency=150ms");
    // One of a list is enough.
    assert_eq!(shows(&ws, "regions"), "a");
}

#[test]
fn relationship_predicates_name_a_kind_and_groups_still_include() {
    let ws = load(&[Source {
        name: "fleet.c4".into(),
        text: format!(
            "{FLEET}
views {{
  view kinded {{ include api -[async]-> * }}
  view dotted {{ include * .async jobs }}
  view into {{ include -[async]-> jobs }}
  view both {{ include api -[async]-> * where tag is not #old }}
  view grouped {{
    group 'Front' {{
      color amber
      opacity 20%
      include web
      group {{ include api }}
    }}
    include db
  }}
}}"
        ),
    }]);
    assert_eq!(shows(&ws, "kinded"), "api jobs");
    assert_eq!(shows(&ws, "dotted"), "api jobs");
    assert_eq!(shows(&ws, "into"), "api jobs");
    assert_eq!(shows(&ws, "both"), "");
    // Each group is a frame of its own around what it includes.
    assert_eq!(shows(&ws, "grouped"), "@group1 web @group2 api db");
    assert_eq!(ws.diagnostics, []);
}

#[test]
fn more_that_is_read_and_not_drawn_is_a_warning() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
  color glass rgba(0, 0, 0, 50%)
  color glass2 #00000080
  tag t { color #f00 }
  deploymentNode vm { notation 'VM' }
  element box { link https://example.com }
  relationship r { multiple true }
}
model {
  a = box { descriptionFile ./a.docx; style { shape document } }
  b = box
  a -> b { multiple true; navigateTo v }
}
diff plan 'A plan' { remove { a } }
views {
  view v {
    link https://example.com
    order 2
    routing ortho
    rank same { a, b }
    group 'G' { include a }
    include a -> b with { navigateTo v }
  }
  dynamic view d {
    a -> b { metadata { k 'v' } }
    opt 'sometimes' { a -> b }
    alt { when 'x' { a -> b } else { b -> a } }
    try { a -> b } catch 'failed' { b -> a } finally { a -> a }
  }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert!(ws.diagnostics.iter().all(|d| d.severity == Severity::Warning), "{messages:#?}");
    assert_eq!(
        messages,
        ["10:A description from a file like './a.docx' is not supported yet; use a .md or .txt file."]
    );
    assert_eq!(ws.model.colors["glass"], "#00000080");
    assert_eq!(ws.model.colors["glass2"], ws.model.colors["glass"]);
    // And what could be drawn is: every step of every block, in order.
    assert_eq!(shows(&ws, "v"), "@group1 a b");
    let steps = ws.model.compute_view("d").unwrap();
    let said: Vec<&str> = steps.edges.iter().map(|e| e.step.as_str()).collect();
    assert_eq!(said, ["1", "2", "3", "4", "5", "6", "7"]);
    // A step's metadata is its own.
    assert_eq!(steps.edges[0].metadata, [("k".to_string(), "v".to_string())]);
    assert!(steps.edges[1].metadata.is_empty());
}

#[test]
fn a_line_is_what_its_view_says_with() {
    let ws = load(&[Source {
        name: "fleet.c4".into(),
        text: format!(
            "{FLEET}
views {{
  view restyled {{
    include *
    include web -> api with {{ title 'asks'; technology 'gRPC'; color red; line solid; head crow; tail vee }}
    include api -> * where kind is async with {{ color green; notation 'Queued' }}
    include -> legacy with {{ line none; head sideways; color nothing }}
  }}
  view plain {{ include * }}
}}"
        ),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| d.message.as_str()).collect();
    // What `with` says is checked like any relationship's looks.
    assert_eq!(
        messages,
        [
            "A relationship always has a line: use solid, dashed or dotted.",
            "Unknown arrow 'sideways': use none, normal, onormal, open, vee, crow, diamond, odiamond, dot or odot.",
            "Unknown color 'nothing'. Use one of primary, secondary, muted, slate, blue, indigo, sky, red, gray, green, amber, or define it: specification { color nothing #rrggbb }.",
        ]
    );
    let looks = |view: &str| {
        let view = ws.model.compute_view(view).unwrap();
        view.edges
            .iter()
            .map(|e| {
                format!(
                    "{} {:?} {} {} {:?} {:?}>{:?} {:?}",
                    e.id,
                    e.label,
                    e.technology,
                    e.style.color,
                    e.style.line,
                    e.style.tail,
                    e.style.head,
                    e.notation
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        looks("restyled"),
        [
            "web->api \"asks\" gRPC red Solid Vee>Crow \"\"",
            "api->db \"reads\"  gray Dashed None>Normal \"\"",
            "api->jobs \"queues\"  green Dashed None>Normal \"Queued\"",
            // What could not be read of it changed nothing.
            "jobs->legacy \"feeds\"  gray Dashed None>Normal \"\"",
        ]
    );
    // Only in the view that says so.
    assert_eq!(looks("plain")[0], "web->api \"calls\"  gray Dashed None>Normal \"\"");
}

#[test]
fn a_relationship_both_ways_is_one_from_either_end() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element box }
model {
  a = box; b = box; c = box; d = box
  a <-> b 'talk' { link https://example.com/talk 'How they talk'; link ./docs/talk.md }
  c -> d
  extend a <-> b 'talk' { link https://example.com/more }
}
views {
  view into_a { include -> a }
  view out_of_b { include b -> }
  view b_to_a { include b -> a }
  view into_c { include -> c }
  view cut { include *; exclude b -> a }
}"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    // `a <-> b` goes into a and out of b as much as the other way.
    assert_eq!(shows(&ws, "into_a"), "a b");
    assert_eq!(shows(&ws, "out_of_b"), "a b");
    assert_eq!(shows(&ws, "b_to_a"), "a b");
    // `c -> d` goes only one way.
    assert_eq!(shows(&ws, "into_c"), "");
    let cut = ws.model.compute_view("cut").unwrap();
    assert_eq!(cut.edges.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["c->d"]);
    let links: Vec<_> =
        ws.model.relations[0].links.iter().map(|(url, title)| format!("{url}|{title}")).collect();
    assert_eq!(
        links,
        ["https://example.com/talk|How they talk", "./docs/talk.md|", "https://example.com/more|"]
    );
}

/// The model the `where` and `global` tests ask about.
pub(crate) const FLEET: &str = "specification {
            element system
            element service
            element store
            relationship async
            tag old
            tag paid
        }
        model {
            web = service 'Web' { metadata { tier 'front' } }
            api = service 'API' { #paid; metadata { tier 'back'; owner 'core' } }
            jobs = service 'Jobs' { #old }
            db = store 'Database' { #paid }
            legacy = system 'Legacy' { #old }
            web -> api 'calls'
            api -> db 'reads'
            api -[async]-> jobs 'queues' { #old; metadata { via 'kafka' } }
            jobs -> legacy 'feeds'
        }";

fn fleet(views: &str) -> crate::Workspace {
    let ws = load(&[Source { name: "fleet.c4".into(), text: format!("{FLEET}\n{views}") }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| d.to_string()).collect();
    assert!(messages.is_empty(), "{messages:#?}");
    ws
}

fn shows(ws: &crate::Workspace, view: &str) -> String {
    let view = ws.model.compute_view(view).unwrap();
    view.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>().join(" ")
}

#[test]
fn where_keeps_the_elements_a_condition_holds_for() {
    let ws = fleet(
        "views {
                view kind { include * where kind is service }
                view not_kind { include * where kind is not service }
                view tag { include * where tag is #paid }
                view both { include * where kind is service and tag is not #old }
                view either { include * where kind == store or tag == #old }
                view grouped { include * where not (kind is service or kind is store) }
                view order { include * where kind is store or kind is service and tag is #old }
                view meta { include * where metadata.tier is 'back' }
                view has_meta { include * where metadata.tier }
                view no_meta { include * where not metadata.tier }
                view meta_ne { include * where metadata.tier != 'back' }
                view out {
                    include *
                    exclude * where tag is #old
                }
                view with_too { include * where kind is store with { color red } }
            }",
    );
    assert_eq!(shows(&ws, "kind"), "web api jobs");
    assert_eq!(shows(&ws, "not_kind"), "db legacy");
    assert_eq!(shows(&ws, "tag"), "api db");
    assert_eq!(shows(&ws, "both"), "web api");
    assert_eq!(shows(&ws, "either"), "jobs db legacy");
    assert_eq!(shows(&ws, "grouped"), "legacy");
    // `and` binds tighter than `or`.
    assert_eq!(shows(&ws, "order"), "jobs db");
    assert_eq!(shows(&ws, "meta"), "api");
    assert_eq!(shows(&ws, "has_meta"), "web api");
    assert_eq!(shows(&ws, "no_meta"), "jobs db legacy");
    // Not that value: whether it has another, or none.
    assert_eq!(shows(&ws, "meta_ne"), "web jobs db legacy");
    assert_eq!(shows(&ws, "out"), "web api db");
    let view = ws.model.compute_view("with_too").unwrap();
    assert_eq!((view.nodes.len(), view.nodes[0].style.color.as_str()), (1, "red"));
}

#[test]
fn where_after_a_relationship_asks_about_the_relationship() {
    let ws = fleet(
        "views {
                view kind { include api -> where kind is async }
                view tag { include -> api -> where tag is not #old }
                view ends { include * -> * where source.kind is service and target.tag is #old }
                view meta { include api -> * where metadata.via is 'kafka' }
                view direct { include web -> api where kind is async }
                view cut {
                    include *
                    exclude api -> where kind is async
                    exclude -> legacy where source.tag is #paid
                }
            }",
    );
    assert_eq!(shows(&ws, "kind"), "api jobs");
    assert_eq!(shows(&ws, "tag"), "web api db");
    assert_eq!(shows(&ws, "ends"), "api jobs legacy");
    assert_eq!(shows(&ws, "meta"), "api jobs");
    // Nothing between those two is async.
    assert_eq!(shows(&ws, "direct"), "");
    let view = ws.model.compute_view("cut").unwrap();
    let lines: Vec<&str> = view.edges.iter().map(|e| e.id.as_str()).collect();
    // The second exclude holds for nothing: jobs is not #paid.
    assert_eq!(lines, ["web->api", "api->db", "jobs->legacy"]);
}

#[test]
fn global_rules_are_asked_for_by_name() {
    let ws = fleet(
        "global {
                predicateGroup current {
                    include * where kind is service
                    exclude * where tag is #old
                }
                style quiet * { color muted }
                styleGroup marked {
                    style element.tag = #paid { color green }
                    style db { shape storage }
                }
            }
            views {
                view one {
                    global predicate current
                    include db
                    global style quiet
                    global style marked
                }
                view two {
                    include *
                    global style marked
                    global style quiet
                }
                view three extends one { exclude web }
            }
            views {
                global style quiet
                view shared { include api, jobs; style jobs { color red } }
            }",
    );
    let looks = |id: &str| {
        let view = ws.model.compute_view(id).unwrap();
        view.nodes.iter().map(|n| format!("{}:{}", n.id, n.style.color)).collect::<Vec<_>>().join(" ")
    };
    // In the order asked for: the later rule has the last word.
    assert_eq!(looks("one"), "web:muted api:green db:green");
    assert_eq!(looks("two"), "web:muted api:muted jobs:muted db:muted legacy:muted");
    assert_eq!(looks("three"), "api:green db:green");
    // Asked for by a whole `views` block: before each view's own rules.
    assert_eq!(looks("shared"), "api:muted jobs:red");
    let one = ws.model.compute_view("one").unwrap();
    assert_eq!(one.nodes.iter().find(|n| n.id == "db").unwrap().style.shape, crate::Shape::Storage);
}

#[test]
fn a_global_that_is_missing_or_given_twice_is_explained() {
    let ws = load(&[
        Source {
            name: "a.c4".into(),
            text: format!(
                "{FLEET}
global {{
  style quiet * {{ color muted }}
  predicateGroup all {{ include *, nothing }}
  theme x {{ }}
}}
views {{
  view v {{
    global style loud
    global predicate quiet
    global colour quiet
    include *
  }}
}}"
            ),
        },
        Source { name: "b.c4".into(), text: "global { styleGroup quiet { style * { color red } } }".into() },
    ]);
    let messages: Vec<_> =
        ws.diagnostics.iter().map(|d| format!("{}:{} {}", d.file, d.line, d.message)).collect();
    assert_eq!(
        messages,
        [
            "a.c4:22 There is no element 'nothing'.",
            "a.c4:23 Expected 'style', 'styleGroup' or 'predicateGroup', found 'theme'.",
            "a.c4:27 There is no global style 'loud'. The ones defined are: quiet.",
            "a.c4:28 There is no global predicate group 'quiet'. The ones defined are: all.",
            "a.c4:29 Expected 'style' or 'predicate' after 'global', found 'colour'.",
            "b.c4:1 There is already a global style 'quiet'.",
        ]
    );
    // What could be understood is still there.
    assert_eq!(shows(&ws, "v"), "web api jobs db legacy");
}

const DEPLOYED: &str = "specification {
  element system
  element component
  deploymentNode environment
  deploymentNode zone { notation 'Zone'; style { color green } }
  deploymentNode vm { technology 'VMware' }
  relationship streaming { line dotted }
  tag live
  tag next
}
model {
  customer = system 'Customer'
  cloud = system 'Cloud' {
    ui = component 'UI' 'What is seen' 'React' { #next }
    api = component 'API' { metadata { owner 'core' } }
    db = component 'Database' { log = component 'Log' }
    ui -> api 'calls'
    api -> db 'reads'
    api -> db.log 'appends to'
  }
  customer -> cloud.ui 'opens'
}
deployment {
  environment prod 'Production' {
    #live
    zone eu {
      zone zone1 {
        instanceOf cloud.ui
        instanceOf cloud.api
      }
      zone2 = zone 'Zone 2' {
        ui = instanceOf cloud.ui { #live }
        api = instanceOf cloud.api 'API, again' {
          technology 'Rust'
          metadata { owner 'edge' }
          style { color red }
        }
      }
      db = instanceOf cloud.db
    }
    vm backup {
      db = instanceOf cloud.db 'Standby'
    }
    eu.db -[streaming]-> backup.db 'replicates'
  }
}
views {
  deployment view all { include prod.** }
  deployment view rooted { include prod, prod.** }
  deployment view top { title 'From the top'; include * }
  deployment view zones {
    include prod.eu.zone1.*, zone2.*
    style zone2.api { color amber }
  }
  deployment view around {
    includeAncestors true
    include zone1.ui, backup.db
  }
  deployment view regroup {
    group 'Original' { include prod.eu }
    exclude prod.eu
    include prod.eu.*, prod.backup
  }
  deployment view tagged { include zone2.* where tag is #live }
  deployment view picked {
    include prod.** where tag is #live or kind is zone
    exclude zone1
  }
}";

pub(crate) fn deployed() -> crate::Workspace {
    let ws = load(&[Source { name: "d.c4".into(), text: DEPLOYED.into() }]);
    assert_eq!(ws.diagnostics, [], "{:#?}", ws.diagnostics);
    ws
}

fn deployment_shows(ws: &crate::Workspace, view: &str) -> (Vec<String>, Vec<String>) {
    let view = ws.model.compute_view(view).expect("the view is there");
    assert!(view.kind.is_deployment());
    (
        view.nodes.iter().map(|n| n.id.clone()).collect(),
        view.edges.iter().map(|e| format!("{} {}", e.id, e.label)).collect(),
    )
}

#[test]
fn a_deployment_view_shows_nodes_and_instances() {
    let ws = deployed();
    // Only an explicitly included root wraps the entire view.
    let (nodes, edges) = deployment_shows(&ws, "all");
    assert_eq!(nodes.len(), 10);
    let (rooted, links) = deployment_shows(&ws, "rooted");
    assert_eq!(rooted[0], "prod");
    assert_eq!(rooted[1..], nodes);
    assert_eq!(links, edges);
    assert_eq!(
        edges,
        [
            "prod.eu.db->prod.backup.db replicates",
            "prod.eu.zone1.ui->prod.eu.zone1.api calls",
            "prod.eu.zone2.ui->prod.eu.zone2.api calls",
            "prod.eu.zone1.api->prod.eu.db [...]",
            "prod.eu.zone2.api->prod.eu.db [...]",
        ]
    );
    let all = ws.model.compute_view("all").unwrap();
    let node = |id: &str| all.nodes.iter().find(|n| n.id == id).expect(id);
    assert!(node("prod.eu.zone1").group && !node("prod.eu.zone1.ui").group);
    assert_eq!(node("prod.eu.zone1").parent.as_deref(), Some("prod.eu"));
    assert_eq!(
        (node("prod.eu").notation.as_str(), node("prod.eu.zone2.api").style.color.as_str()),
        ("Zone", "red")
    );
    // Nothing is a view *of* a node: there is nowhere to go from one.
    assert!(all.nodes.iter().all(|n| n.navigate_to.is_none()));

    // `*`: the nodes at the top and what is in them; lines are lifted.
    let (nodes, edges) = deployment_shows(&ws, "top");
    assert_eq!(nodes, ["prod", "prod.eu", "prod.backup"]);
    assert_eq!(edges, ["prod.eu->prod.backup replicates"]);
    assert_eq!(ws.model.compute_view("top").unwrap().title, "From the top");

    // A node named for what is in it is drawn around them when another
    // is beside it; a part of a name may skip a level (`zone2.*`).
    let (nodes, edges) = deployment_shows(&ws, "zones");
    assert_eq!(
        nodes,
        [
            "prod.eu.zone1",
            "prod.eu.zone1.ui",
            "prod.eu.zone1.api",
            "prod.eu.zone2",
            "prod.eu.zone2.ui",
            "prod.eu.zone2.api"
        ]
    );
    assert_eq!(edges.len(), 2);
    let zones = ws.model.compute_view("zones").unwrap();
    assert_eq!(zones.nodes.iter().find(|n| n.id == "prod.eu.zone2.api").unwrap().style.color, "amber");

    let (nodes, _) = deployment_shows(&ws, "around");
    assert_eq!(
        nodes,
        ["prod", "prod.eu", "prod.eu.zone1", "prod.eu.zone1.ui", "prod.backup", "prod.backup.db"]
    );

    // A direct child selection keeps a matching instance even on its own.
    assert_eq!(deployment_shows(&ws, "tagged").0, ["prod.eu.zone2.ui"]);
    // No connected pair survives the recursive selector's filter.
    assert!(deployment_shows(&ws, "picked").0.is_empty());

    // The other views know nothing of it, nor it of them.
    assert_eq!(ws.model.generated_views.len(), 2);
    assert_eq!(ws.model.compute_view("cloud").unwrap().kind, crate::ViewKind::Element);
}

#[test]
fn playground_production_keeps_connected_branches_and_explicit_selections() {
    // Production topology without the styling. The operator is not deployed,
    // so the monitoring instance has no connection in this environment.
    let text = "specification { element service; deploymentNode host }
    model {
        gateway = service; orders = service; cart = service; pay = service
        inventory = service; shipping = service; alerts = service
        orderDb = service; payDb = service; stockDb = service
        cache = service; broker = service; monitoring = service; operator = service
        gateway -> orders; gateway -> cart; gateway -> pay
        orders -> orderDb; orders -> pay; orders -> inventory; orders -> broker 'publish'
        cart -> cache; pay -> payDb; pay -> broker
        inventory -> stockDb; inventory -> broker
        broker -> shipping; broker -> alerts; broker -> orders 'consume'
        operator -> monitoring
    }
    deployment {
        host prod {
            host region {
                host cluster {
                    host edge { instanceOf gateway }
                    host replicas { primary = instanceOf orders; replica = instanceOf orders }
                    host carts { instanceOf cart }
                    host payments { instanceOf pay }
                    host fulfilment { instanceOf inventory; instanceOf shipping }
                    host notifications { instanceOf alerts }
                }
                host databases { instanceOf orderDb; instanceOf payDb; instanceOf stockDb }
                host redis { instanceOf cache }
                host queue { instanceOf broker }
                host grafana { instanceOf monitoring }
                cluster -> databases
            }
        }
    }
    views {
        deployment view production { include prod.** }
        deployment view parents { include prod.**; includeAncestors true }
        deployment view named { include prod.region.grafana.monitoring, prod.** }
        deployment view later { include prod.**, prod.region.grafana.monitoring }
    }";
    let ws = load(&[Source { name: "production.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let (nodes, links) = deployment_shows(&ws, "production");
    assert_eq!((nodes.len(), links.len()), (23, 22));
    assert!(nodes.iter().all(|id| id.starts_with("prod.region.") && !id.contains("grafana")));
    assert!(nodes.iter().any(|id| id == "prod.region.queue"));
    let (parents, edges) = deployment_shows(&ws, "parents");
    assert_eq!(parents[..2], ["prod", "prod.region"]);
    assert_eq!(parents[2..], nodes);
    assert_eq!(edges, links);
    let named = deployment_shows(&ws, "named");
    assert_eq!(named, deployment_shows(&ws, "later"));
    assert_eq!(named.0.len(), 24);
    assert!(named.0.iter().any(|id| id == "prod.region.grafana.monitoring"));
    assert_eq!(named.1, links);
}

#[test]
fn reciprocal_deployment_links_share_an_arrow_only_for_the_same_label_and_description() {
    let text = "specification { deploymentNode host }
    deployment {
        host prod {
            host eu; host us; host backup
            us -> eu 'replicates'
            eu -> us 'replicates'
            eu -> backup 'writes'
            backup -> eu 'confirms'
            us -> backup 'sync'
            backup -> us 'sync'
        }
    }
    views { deployment view sync {
        include prod.**
        include prod.us -> prod.backup with { description 'Nightly' }
    } }";
    let ws = load(&[Source { name: "sync.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("sync").unwrap();
    assert_eq!(view.edges.len(), 5);
    assert_eq!(view.edges[3].description, "Nightly");
    assert!(view.edges[4].description.is_empty());
    let edge = &view.edges[0];
    assert_eq!(edge.id, "prod.eu->prod.us");
    assert_eq!(edge.relations.len(), 2);
    assert_eq!((edge.style.head, edge.style.tail), (Arrow::Normal, Arrow::Normal));
    assert!(view.edges[1..].iter().all(|e| e.style.tail == Arrow::None));
}

#[test]
fn what_is_wrong_with_a_deployment_is_said() {
    let ws = load(&[Source {
        name: "d.c4".into(),
        text: "specification { element box; deploymentNode vm }
model { a = box { part = box }; b = box; a -> b }
deployment {
  rack r1
  instanceOf a
  vm one {
    instanceOf a
    instanceOf a
    instanceOf missing
    x = instanceOf b { inner = vm }
  }
  vm two { b = instanceOf b }
  one.a.part -> two.b 'tells'
  one -> nowhere
  extend three { vm four }
}
views {
  deployment view d {
    include one.*, a
    global style quiet
    rank same { one.a, b }
  }
  view v { include one }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(
        messages,
        [
            "4:Unknown deployment node kind 'rack'. The kinds specified are: vm.",
            "5:An instance is deployed to a node: write 'instanceOf a' inside a deployment node.",
            "8:There is already a deployment node 'one.a'. Give this instance a name of its own: a2 = instanceOf a.",
            "9:There is no element 'missing'.",
            "10:A deployed instance has nothing inside it: what is inside the element comes with it. Deploy a part on its own with its own 'instanceOf'.",
            "14:There is no deployment node 'nowhere'.",
            "15:There is no deployment node 'three' to extend.",
            "20:LikeC4 has no global styles or predicates in a deployment view: this one is ignored. Write its rules in the view.",
            "23:There is no element 'one'.",
        ]
    );
    let warnings: Vec<u32> =
        ws.diagnostics.iter().filter(|d| d.severity == Severity::Warning).map(|d| d.line).collect();
    assert_eq!(warnings, [20]);
    // What could be understood is there, and drawn.
    let tree = &ws.model.deployment;
    assert_eq!(tree.elements.len(), 6);
    let said: Vec<String> = tree
        .relations
        .iter()
        .map(|r| format!("{} -> {} {}", tree.elements[r.source].fqn, tree.elements[r.target].fqn, r.title))
        .collect();
    // `a -> b` joins `a` to the `b` on its own node, not the one on `two`.
    assert_eq!(said, ["one.a -> two.b tells", "one.a -> one.x "]);
    let view = ws.model.compute_view("d").unwrap();
    assert_eq!(summary(&view).0, ["one.a", "one.x"]);
}

#[test]
fn an_element_in_a_deployment_rank_is_its_instances() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element box; deploymentNode vm }
model {
  a = box
  b = box
  a -> b
}
deployment {
  vm one { instanceOf a; instanceOf b }
  vm two { instanceOf a }
}
views {
  deployment view d {
    include one.*, two.*
    rank same { a }
    rank sink { one.b }
  }
}"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("d").unwrap();
    let ranks: Vec<(Rank, Vec<String>)> = view.ranks.iter().map(|r| (r.rank, r.nodes.clone())).collect();
    assert_eq!(
        ranks,
        [
            (Rank::Same, vec!["one.a".to_string(), "two.a".to_string()]),
            (Rank::Sink, vec!["one.b".to_string()])
        ]
    );
}

// ----------------------------------------------------------- groups --

const GROUPED: &str = "specification { element box; deploymentNode node; tag old }
model {
  user = box
  web = box
  api = box { core = box }
  db = box { #old }
  mail = box
  user -> web
  web -> api
  api.core -> db
  api -> mail
}
deployment {
  node prod {
    instanceOf web
    instanceOf api
    cache = node { instanceOf db }
  }
  node other { instanceOf mail }
}
global { predicateGroup stores { include * where tag is #old } }
views {
  view frames {
    include user
    group 'Ours' {
      color green
      opacity 30%
      border solid
      group 'Front' { include web, user }
      group { include api, api.core }
      group 'Nothing' { include api }
      include web
      global predicate stores
    }
    group 'Empty' { }
  }
  view moved {
    group 'One' {
      include web, api
      group 'Two' { exclude api; include api }
    }
    group 'Three' { include -> api }
  }
  view inside {
    include api
    group 'Parts' { include api.core, db }
  }
  deployment view layers {
    include prod
    group 'Layer 1' { include prod.web, prod.api }
    group 'Layer 2' { title 'Stores'; include prod.cache, prod.cache.db, other.mail }
  }
}";

/// Each node of a view, with what it is drawn in.
fn nested(ws: &crate::Workspace, view: &str) -> Vec<String> {
    let view = ws.model.compute_view(view).expect("the view is there");
    view.nodes
        .iter()
        .map(|n| {
            assert_eq!(n.frame, n.id.starts_with("@group"));
            assert!(!n.frame || n.group);
            match (&n.parent, n.frame) {
                (Some(p), true) => format!("{p} > {} '{}'", n.id, n.title),
                (None, true) => format!("{} '{}'", n.id, n.title),
                (Some(p), false) => format!("{p} > {}", n.id),
                (None, false) => n.id.clone(),
            }
        })
        .collect()
}

#[test]
fn a_group_is_a_frame_around_what_it_includes() {
    let ws = load(&[Source { name: "g.c4".into(), text: GROUPED.into() }]);
    assert_eq!(ws.diagnostics, [], "{:#?}", ws.diagnostics);
    // What was showing before a group includes it stays where it was
    // (`user`); an element is in the first group that includes it (`web`
    // in Front, `api` in the one without a name); a group with nothing
    // of its own in it is not drawn; what a global predicate brings is in
    // the group that asks for it. Parents come before what is in them.
    assert_eq!(
        nested(&ws, "frames"),
        [
            "user",
            "@group1 'Ours'",
            "@group1 > @group2 'Front'",
            "@group2 > web",
            "@group1 > @group3 ''",
            "@group3 > api",
            "api > api.core",
            "@group1 > db",
        ]
    );
    let frames = ws.model.compute_view("frames").unwrap();
    let frame = |id: &str| frames.nodes.iter().find(|n| n.id == id).unwrap();
    let ours = frame("@group1");
    assert_eq!(
        (ours.style.color.as_str(), ours.style.opacity, ours.style.border),
        ("green", Some(0.3), crate::Line::Solid)
    );
    assert_eq!((ours.kind.as_str(), &ours.navigate_to, ours.notation.as_str()), ("group", &None, ""));
    // One that says nothing of its looks is a quiet dashed frame.
    let front = frame("@group2");
    assert_eq!(
        (front.style.color.as_str(), front.style.opacity, front.style.border),
        ("gray", None, crate::Line::Dashed)
    );
    // The lines are between the elements, as ever.
    let lines: Vec<&str> = frames.edges.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(lines, ["user->web", "web->api", "api.core->db"]);

    // Excluded and included again, it is in the group that did that;
    // one that only finds things already showing has nothing in it.
    assert_eq!(
        nested(&ws, "moved"),
        ["@group1 'One'", "@group1 > web", "@group1 > @group2 'Two'", "@group2 > api"]
    );
    // What is drawn inside an element is in that, not in a group.
    assert_eq!(nested(&ws, "inside"), ["api", "api > api.core", "@group1 'Parts'", "@group1 > db"]);
}

#[test]
fn a_deployment_group_is_inside_the_node_its_members_share() {
    let ws = load(&[Source { name: "g.c4".into(), text: GROUPED.into() }]);
    // The instance comes with its node; what is in another node (`mail`)
    // is left where it is.
    assert_eq!(
        nested(&ws, "layers"),
        [
            "prod",
            "prod > @group1 'Layer 1'",
            "@group1 > prod.web",
            "@group1 > prod.api",
            "prod > @group2 'Stores'",
            "@group2 > prod.cache",
            "prod.cache > prod.cache.db",
            "other.mail",
        ]
    );
    let layers = ws.model.compute_view("layers").unwrap();
    assert!(layers.nodes[0].group);
}

#[test]
fn what_is_wrong_with_a_group_is_said() {
    let ws = load(&[Source {
        name: "g.c4".into(),
        text: "specification { element box; deploymentNode node }
model { a = box }
deployment { node n { instanceOf a } }
global { style quiet * { color muted } }
views {
  view v {
    group 'G' {
      color pink
      shape queue
      multiple true
      include a, nope
      global style quiet
      global predicate missing
    }
  }
  deployment view d {
    group { include n; global predicate missing }
  }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(
        messages,
        [
            "8:Unknown color 'pink'. Use one of primary, secondary, muted, slate, blue, indigo, sky, red, gray, green, amber, or define it: specification { color pink #rrggbb }.",
            "9:Expected 'include', 'exclude' or 'group', found 'shape'.",
            "11:There is no element 'nope'.",
            "12:A group holds what it includes: use 'global predicate' here, and 'global style' in the view itself.",
            "13:There is no global predicate group 'missing'. Define it in a 'global { }' block.",
            "17:LikeC4 has no global styles or predicates in a deployment view: this one is ignored. Write its rules in the view.",
        ]
    );
    // The valid properties still apply.
    let view = ws.model.compute_view("v").unwrap();
    assert!(view.nodes[0].style.multiple);
    assert_eq!((view.nodes[0].id.as_str(), view.nodes[0].style.color.as_str()), ("@group1", "gray"));
    assert_eq!(ws.model.compute_view("d").unwrap().nodes.len(), 2);
}

#[test]
fn every_shape_likec4_has_is_one_here() {
    let all = [
        "rectangle",
        "person",
        "browser",
        "mobile",
        "cylinder",
        "storage",
        "queue",
        "component",
        "document",
        "bucket",
        "agent",
    ];
    let kinds: String =
        all.iter().map(|s| format!("  element k_{s} {{ style {{ shape {s} }} }}\n")).collect();
    let elements: String = all.iter().map(|s| format!("  e_{s} = k_{s}\n")).collect();
    // A view's own style says them too.
    let text = format!(
        "specification {{\n{kinds}}}\nmodel {{\n{elements}}}\nviews {{\n  view index {{ include * }}\n  view turned {{\n    include *\n    style e_rectangle {{ shape agent }}\n    style e_agent {{ shape document }}\n    style e_person {{ shape bucket }}\n    style e_queue {{ shape component }}\n  }}\n}}\n"
    );
    let ws = load(&[Source { name: "a.c4".into(), text }]);
    assert_eq!(ws.diagnostics, []);
    use crate::Shape::*;
    let shapes = |view: &str| -> Vec<crate::Shape> {
        let view = ws.model.compute_view(view).unwrap();
        all.iter()
            .map(|s| view.nodes.iter().find(|n| n.id == format!("e_{s}")).unwrap().style.shape)
            .collect()
    };
    assert_eq!(
        shapes("index"),
        [Rectangle, Person, Browser, Mobile, Cylinder, Storage, Queue, Component, Document, Bucket, Agent]
    );
    assert_eq!(
        shapes("turned"),
        [Agent, Bucket, Browser, Mobile, Cylinder, Storage, Component, Component, Document, Bucket, Document]
    );
}

const FLOW: &str = "specification { element box }
model {
  a = box
  b = box
  c = box
}
views {
  dynamic view flow {
    a -> b
    alt {
      when 'ok' {
        b -> c
        opt 'if new' { c -> c }
      }
      if 'late' { b -> a }
      else { b -> b }
    }
    try { a -> c } catch 'on failure' { c -> a } finally { a -> a }
    par 'both' {
      a -> b
      loop { a -> c }
    }
    c -> a
  }
}
";

#[test]
fn blocks_of_steps_are_fragments_of_the_view() {
    let ws = load(&[Source { name: "a.c4".into(), text: FLOW.into() }]);
    assert_eq!(ws.diagnostics, []);
    let view = ws.model.compute_view("flow").unwrap();
    let steps: Vec<&str> = view.edges.iter().map(|e| e.step.as_str()).collect();
    // Only what is at once shares a number, whatever is inside it.
    assert_eq!(steps, ["1", "2", "3", "4", "5", "6", "7", "8", "9.1", "9.2", "10"]);
    type Part = (String, String, usize, usize);
    let shape: Vec<(String, usize, Vec<Part>)> = view
        .fragments
        .iter()
        .map(|f| {
            let sections = f.sections.iter().map(|s| (s.word().to_string(), s.title.clone(), s.first, s.end));
            (f.kind.name().to_string(), f.depth, sections.collect())
        })
        .collect();
    let part = |word: &str, title: &str, first, end| (word.to_string(), title.to_string(), first, end);
    assert_eq!(
        shape,
        [
            // Its branches, one after another; `if` is `when`.
            (
                "alt".to_string(),
                0,
                vec![part("", "ok", 1, 3), part("", "late", 3, 4), part("else", "", 4, 5)]
            ),
            ("opt".to_string(), 1, vec![part("", "if new", 2, 3)]),
            (
                "try".to_string(),
                0,
                vec![part("", "", 5, 6), part("catch", "on failure", 6, 7), part("finally", "", 7, 8)]
            ),
            ("parallel".to_string(), 0, vec![part("", "both", 8, 10)]),
            ("loop".to_string(), 1, vec![part("", "", 9, 10)]),
        ]
    );
}

#[test]
fn a_block_of_steps_in_the_wrong_place_is_said_and_still_drawn() {
    let text = FLOW
        .replace("    c -> a\n", "    else 'astray' { c -> a }\n    catch { c -> b }\n")
        .replace("      if 'late' { b -> a }", "      b -> a\n      loop { b -> a }")
        .replace("      loop { a -> c }", "      parallel { a -> c }\n      opt { nowhere -> c }");
    let ws = load(&[Source { name: "a.c4".into(), text }]);
    let messages: Vec<String> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(messages.len(), 6, "{messages:#?}");
    assert!(messages[0].starts_with("15:Only 'when' and 'else' go in an 'alt'"), "{messages:#?}");
    assert!(messages[1].starts_with("16:Only 'when' and 'else' go in an 'alt'"));
    assert!(messages[2].starts_with("22:A 'parallel' block cannot be directly inside another"));
    assert!(messages[3].starts_with("23:"), "{messages:#?}");
    assert!(messages[4].starts_with("25:'else' is a branch of 'alt'"));
    assert!(messages[5].starts_with("26:'catch' carries on a 'try'"));

    let view = ws.model.compute_view("flow").unwrap();
    assert_eq!(view.edges.len(), 13);
    // What was astray in the `alt` is a part of it; a block with no step
    // that could be read is not there; a branch alone is an `opt`.
    let alt = &view.fragments[0];
    assert_eq!(
        alt.sections.iter().map(|s| (s.first, s.end)).collect::<Vec<_>>(),
        [(1, 3), (3, 4), (4, 5), (5, 6)]
    );
    let kinds: Vec<(&str, usize)> = view.fragments.iter().map(|f| (f.kind.name(), f.depth)).collect();
    assert_eq!(
        kinds,
        [
            ("alt", 0),
            ("opt", 1),
            ("loop", 1),
            ("try", 0),
            ("parallel", 0),
            ("parallel", 1),
            ("opt", 0),
            ("opt", 0)
        ]
    );
}

#[test]
fn a_line_goes_to_the_view_its_relationship_names() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
  element box
  relationship r { navigateTo flow }
}
model {
  a = box { inner = box }
  b = box
  c = box
  a.inner -> b 'asks'
  a -> b 'uses' { navigateTo flow }
  b -> c { navigateTo nowhere }
  a -> c
}
views {
  view index { include a, b, c }
  view other {
    include a, b, c
    include a -> c with { navigateTo flow }
    include a -> b with { navigateTo other }
  }
  dynamic view flow {
    a -> b
    a <- b
    b -> c { navigateTo index }
  }
  dynamic view again { a -> b }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(
        messages,
        [
            "3:A relationship kind cannot go to a view: write 'navigateTo' on the relationships themselves.",
            "11:'navigateTo nowhere': there is no view 'nowhere'. Name a view written in 'views'.",
        ]
    );
    let goes = |view: &str| -> Vec<String> {
        let view = ws.model.compute_view(view).unwrap();
        view.edges.iter().map(|e| format!("{} {}", e.id, e.navigate_to.as_deref().unwrap_or("-"))).collect()
    };
    // The line drawn for several relationships goes where the one written
    // between its two ends does; one that names no view goes nowhere.
    assert_eq!(goes("index"), ["a->b flow", "b->c -", "a->c -"]);
    // A view says where its own lines go, but never to itself.
    assert_eq!(goes("other"), ["a->b flow", "b->c -", "a->c flow"]);
    // A step goes where it says, or where the relationship it speaks for
    // does: not to the view it is in, and not when it is an answer.
    assert_eq!(goes("flow"), ["a->b#1 -", "b->a#2 -", "b->c#3 index"]);
    assert_eq!(goes("again"), ["a->b#1 flow"]);
}

#[test]
fn what_a_view_says_wrongly_of_a_look_is_reported_and_not_drawn() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element box }
model {
  a = box { style { opacity 40%; multiple true } }
  b = box
  a -> b
}
views {
  view v {
    include * with { color red }
    include a -> b with { head crow; line none }
    style a { opacity 150%; multiple maybe; shape queue }
    style b { color pink }
  }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(
        messages,
        [
            "10:A relationship always has a line: use solid, dashed or dotted.",
            "11:'150%' is not an opacity: use 0% to 100%.",
            "11:'maybe' is not true or false: write 'multiple true'.",
            "12:Unknown color 'pink'. Use one of primary, secondary, muted, slate, blue, indigo, sky, red, gray, green, amber, or define it: specification { color pink #rrggbb }.",
        ]
    );
    // What was read is drawn; what was not leaves things as they were.
    let view = ws.model.compute_view("v").unwrap();
    let a = view.nodes.iter().find(|n| n.id == "a").unwrap();
    assert_eq!(
        (a.style.shape, a.style.opacity, a.style.multiple, a.style.color.as_str()),
        (crate::Shape::Queue, Some(0.4), true, "red")
    );
    assert_eq!(view.nodes.iter().find(|n| n.id == "b").unwrap().style.color, "red");
    assert_eq!((view.edges[0].style.head, view.edges[0].style.line), (Arrow::Crow, crate::Line::Dashed));
}

#[test]
fn a_view_that_extends_another_names_things_from_where_that_one_is() {
    // Two things are called `api`: which one a view means depends on what
    // the view is of, and `b` is of `shop` because `a` is.
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element system; element component }
model {
  shop = system 'Shop' { api = component 'API'; db = component 'DB' }
  bank = system 'Bank' { api = component 'API' }
}
views {
  view b extends a { exclude api }
  view a of shop { include * }
  view c extends a { exclude ledger }
}"
        .into(),
    }]);
    // What is said of a name is what is drawn: `api` is found, as it is
    // when the view is computed; `ledger` is nowhere.
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(messages, ["9:There is no element 'ledger'."]);
    assert_eq!(summary(&ws.model.compute_view("b").unwrap()).0, ["shop", "shop.db"]);
    // And the name is noted as meaning that one, for an editor.
    let api = ws.model.index_of("shop.api").unwrap();
    assert!(ws.references.iter().any(|r| r.line == 7 && r.to == crate::Target::Element(api)));
}

#[test]
fn filtered_links_keep_only_the_matching_declarations_and_their_style() {
    let ws = load(&[Source {
        name: "feeds.c4".into(),
        text: "
    specification { element service; relationship feed { line dotted } }
    model {
        source = service
        target = service
        source -> target 'reads'
        source -[feed]-> target 'publishes'
        target -> source 'replies'
    }
    views {
        view feeds { include * -[feed]-> * }
        view styled extends feeds { include source -[feed]-> target with { color red } }
        view both extends feeds { include target -> source }
        view again { include *; exclude target; include source -[feed]-> target }
        view cut extends feeds { exclude source -[feed]-> target }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("styled").unwrap();
    assert_eq!(summary(&view).1, ["source->target | publishes"]);
    assert_eq!(summary(&ws.model.compute_view("again").unwrap()).1, summary(&view).1);
    assert_eq!(view.edges[0].relations, [1]);
    assert_eq!(view.edges[0].style.line, crate::Line::Dotted);
    assert_eq!(view.edges[0].style.color, "red");
    assert_eq!(
        summary(&ws.model.compute_view("both").unwrap()).1,
        ["source->target | publishes", "target->source | replies"]
    );
    assert!(ws.model.compute_view("cut").unwrap().edges.is_empty());
}

#[test]
fn summaries_follow_surviving_detail_in_the_same_direction() {
    let ws = load(&[Source {
        name: "detail.c4".into(),
        text: "
    specification { element box }
    model {
        a = box { x = box }
        b = box { y = box; z = box }
        a -> b 'summary'
        b -> a 'return'
        a.x -> b.y 'detail'
        a.x -> b.z 'other'
    }
    views {
        view detail { include *, a.*, b.* }
        view one extends detail { exclude b.z }
        view none extends one { exclude a.x -> b.y }
        view hidden { include *; exclude b.y }
        view selected { include a.x -> b.y; include b.z }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let edges = |id| summary(&ws.model.compute_view(id).unwrap()).1;
    assert_eq!(edges("one"), ["b->a | return", "a.x->b.y | detail"]);
    assert_eq!(edges("none"), ["a->b | summary", "b->a | return"]);
    assert_eq!(ws.model.compute_view("hidden").unwrap().edges[0].relations, [0, 3]);
    assert_eq!(edges("selected"), ["a.x->b.y | detail", "a.x->b.z | other"]);
}

#[test]
fn a_parent_does_not_preselect_every_link_inside_it() {
    let ws = load(&[Source {
        name: "internal.c4".into(),
        text: "
    specification { element box }
    model { g = box { a = box; b = box; a -> b; b -> a } }
    views { view focus { include g; include g.a -> g.b } }
    "
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(summary(&ws.model.compute_view("focus").unwrap()).1, ["g.a->g.b | "]);
}

#[test]
fn an_implicit_deployment_parent_forgets_its_excluded_group() {
    let view = deployed().model.compute_view("regroup").unwrap();
    let eu = view.nodes.iter().find(|n| n.id == "prod.eu").unwrap();
    assert_eq!(eu.parent, None);
    assert!(view.nodes.iter().all(|n| n.title != "Original"));
}

#[test]
fn only_wildcard_exclusions_are_limited_to_visible_elements() {
    let ws = load(&[Source {
        name: "filtered.c4".into(),
        text: "
        specification { element box; element component; tag legacy }
        model {
            shop = box { old = component { #legacy } }
            other = box
            shop.old -> other 'sync'
        }
        views {
            view collapsed { include *; exclude * where tag is #legacy }
            view expanded { include *, shop.*; exclude * where tag is #legacy }
            view filtered { include *; exclude * where kind is component }
            view tagged { include *; exclude element.tag = #legacy }
            view components { include *; exclude element.kind = component }
        }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    for id in ["collapsed", "filtered"] {
        assert_eq!(summary(&ws.model.compute_view(id).unwrap()).1, ["shop->other | sync"], "{id}");
    }
    for id in ["expanded", "tagged", "components"] {
        let view = ws.model.compute_view(id).unwrap();
        assert_eq!(summary(&view).0, ["shop", "other"], "{id}");
        assert!(view.edges.is_empty(), "{id}");
    }
}

#[test]
fn shorthand_discovers_neighbours_only_on_an_empty_view() {
    let ws = load(&[Source {
        name: "neighbours.c4".into(),
        text: "
        specification { element box }
        model {
            a = box
            b = box
            c = box
            a -> b
            b -> c
        }
        views {
            view empty { include -> b -> }
            view anchored { include b; include -> b, b -> }
            view incoming { include a; include -> b }
            view outgoing { include c; include b -> }
            view both { include a; include -> b -> }
            view singlePass { include a; include -> element.kind = box }
            view explicit { include b; include * -> b, b -> * }
        }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let check = |id, nodes: &[&str], edges: &[&str]| {
        let view = ws.model.compute_view(id).unwrap();
        assert_eq!(summary(&view).0, nodes, "{id}");
        assert_eq!(view.edges.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), edges, "{id}");
    };
    check("empty", &["a", "b", "c"], &["a->b", "b->c"]);
    check("anchored", &["b"], &[]);
    check("incoming", &["a", "b"], &["a->b"]);
    check("outgoing", &["b", "c"], &["b->c"]);
    check("both", &["a", "b"], &["a->b"]);
    check("singlePass", &["a", "b"], &["a->b"]);
    check("explicit", &["a", "b", "c"], &["a->b", "b->c"]);
}

#[test]
fn explicit_disconnected_host_keeps_its_sibling_zone_in_either_order() {
    let text = "specification { deploymentNode host; element service }
        model { mon = service }
        deployment { host prod {
            host eu { host api; host db; api -> db }
            host obs { host m { instanceOf mon } }
        } }
        views {
            deployment view first { include prod.obs.m; include prod.** }
            deployment view last { include prod.**; include prod.obs.m }
        }";
    let ws = load(&[Source { name: "zones.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    for id in ["first", "last"] {
        let view = ws.model.compute_view(id).unwrap();
        assert_eq!(
            deployment_shows(&ws, id).0,
            ["prod.eu", "prod.eu.api", "prod.eu.db", "prod.obs", "prod.obs.m"]
        );
        assert_eq!(view.nodes.last().unwrap().parent.as_deref(), Some("prod.obs"));
    }
}

#[test]
fn expanding_a_target_does_not_move_unrelated_summary_links_to_its_children() {
    let ws = load(&[Source {
        name: "databases.c4".into(),
        text: "
    specification { element box }
    model {
        app = box { a = box; b = box }
        store = box { db = box }
        app.a -> store.db 'write'
        app.b -> store.db 'read'
    }
    views {
        view detail { include app.*, store; include app.a -> store.* }
        view all extends detail { include store.* }
        view collapsed { include app.a, app -> store }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let edges = |id| summary(&ws.model.compute_view(id).unwrap()).1;
    assert_eq!(edges("detail"), ["app.a->store.db | write"]);
    assert_eq!(edges("all"), ["app.a->store.db | write", "app.b->store.db | read"]);
    assert!(edges("collapsed").iter().any(|s| s.contains("write")));
}

#[test]
fn expanded_children_only_follow_links_to_the_previous_selection() {
    let ws = load(&[Source {
        name: "catalogue.c4".into(),
        text: "
    specification { element box }
    model {
        shop = box { web = box; cart = box; email = box; web -> cart; cart -> email }
    }
    views {
        view empty { include shop._ }
        view catalogue { include shop.web, shop._ }
        view explicit { include shop.email, shop.web, shop._ }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let ids = |id| ws.model.compute_view(id).unwrap().nodes.into_iter().map(|n| n.id).collect::<Vec<_>>();
    assert_eq!(ids("empty"), ["shop"]);
    assert_eq!(ids("catalogue"), ["shop", "shop.web", "shop.cart"]);
    assert_eq!(ids("explicit"), ["shop", "shop.web", "shop.cart", "shop.email"]);
}

#[test]
fn a_scoped_leaf_keeps_its_parent_but_only_connected_or_explicit_neighbours() {
    let ws = load(&[Source {
        name: "mobile.c4".into(),
        text: "
    specification { element box }
    model {
        user = box
        cloud = box { ui = box { mobile = box } }
        user -> cloud
        user -> cloud.ui.mobile
    }
    views {
        view mobile of cloud.ui.mobile { include *, cloud }
        view hidden of cloud.ui.mobile { include *; exclude * -> cloud.ui.mobile; include cloud }
        view explicit of cloud.ui.mobile { include user, *; exclude * -> cloud.ui.mobile; include cloud }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let hidden = ws.model.compute_view("hidden").unwrap();
    assert_eq!(summary(&hidden).0, ["cloud", "cloud.ui", "cloud.ui.mobile"]);
    assert_eq!(hidden.nodes[2].parent.as_deref(), Some("cloud.ui"));
    assert!(hidden.edges.is_empty());
    for id in ["mobile", "explicit"] {
        assert_eq!(
            summary(&ws.model.compute_view(id).unwrap()).0,
            ["user", "cloud", "cloud.ui", "cloud.ui.mobile"]
        );
    }
}

#[test]
fn a_cross_branch_link_boxes_visible_services_without_requiring_a_named_root() {
    let ws = load(&[Source {
        name: "platform.c4".into(),
        text: "
    specification { element box }
    model {
        user = box
        platform = box { edge = box; orders = box; edge -> orders }
        user -> platform.edge
    }
    views {
        view named { include user, platform.orders, platform.edge }
        view recursive { include platform.**, user }
        view alone { include platform.** }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    for id in ["named", "recursive"] {
        let v = ws.model.compute_view(id).unwrap();
        assert_eq!(summary(&v).0, ["user", "platform", "platform.edge", "platform.orders"]);
        assert!(v.nodes[2..].iter().all(|n| n.parent.as_deref() == Some("platform")));
    }
    assert_eq!(summary(&ws.model.compute_view("alone").unwrap()).0, ["platform.edge", "platform.orders"]);
}

#[test]
fn explicit_links_survive_expansion_at_either_end() {
    let ws = load(&[Source {
        name: "explicit.c4".into(),
        text: "
    specification { element box }
    model {
        customer = box
        shop = box { ui = box; api = box }
        store = box { db = box }
        customer -> shop.ui 'browses'
        shop.ui -> store.db 'writes'
    }
    views {
        view direct { include shop -> store; include shop.api, store.db }
        view incoming { include customer, shop.api; include -> shop }
        view outgoing { include store, shop.api; include shop -> }
        view both { include customer, store, shop.api; include -> shop -> }
        view refreshed { include store; include shop ->; include shop.api, store.db }
        view inferred { include shop.api, shop, customer; include customer -> }
        view repeated extends incoming { include customer -> }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let edges = |id| summary(&ws.model.compute_view(id).unwrap()).1;
    assert_eq!(edges("direct"), ["shop->store.db | writes"]);
    assert_eq!(edges("incoming"), ["customer->shop | browses"]);
    assert_eq!(edges("outgoing"), ["shop->store | writes"]);
    assert_eq!(edges("both"), ["customer->shop | browses", "shop->store | writes"]);
    assert_eq!(edges("refreshed"), ["shop->store.db | writes"]);
    assert_eq!(edges("inferred"), edges("incoming"));
    assert_eq!(edges("repeated"), edges("incoming"));
}

#[test]
fn shorthand_keeps_a_container_until_a_child_connects_outside_it() {
    let ws = load(&[Source {
        name: "boundary.c4".into(),
        text: "
    specification { element box }
    model {
        app = box { web = box; api = box { read = box; write = box } }
        store = box
        user = box
        log = box
        app.web -> store
        app.api.write -> store
        user -> app.api.write
        app.api.read -> app.web
        app.api.read -> log
    }
    views {
        view incoming { include -> store; include app.api.read }
        view outgoing { include user ->; include app.web }
        view both { include -> store ->; include app.api.read }
        view internal extends outgoing { include app.api.read }
        view external extends incoming { include log }
        view excluded extends external { exclude app.api.read -> log }
        view detail { include -> store; include app.web }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let links = |id| ws.model.compute_view(id).unwrap().edges.into_iter().map(|e| e.id).collect::<Vec<_>>();
    assert_eq!(links("incoming"), ["app->store"]);
    assert_eq!(links("outgoing"), ["user->app"]);
    assert_eq!(links("both"), ["app->store"]);
    assert_eq!(links("internal"), ["user->app", "app.api.read->app.web"]);
    assert_eq!(links("external"), ["app.api.read->log"]);
    assert_eq!(links("excluded"), ["app->store"]);
    assert_eq!(links("detail"), ["app.web->store"]);
}

#[test]
fn a_description_belongs_to_the_view_or_step_that_overrides_it() {
    let ws = load(&[Source {
        name: "views.c4".into(),
        text: "specification { element box }
        model { a = box; b = box; a -> b 'calls' { description 'Original' } }
        views {
            view custom { include a -> b with { description: '''**Local**''' } }
            view plain { include * }
            dynamic view flow {
                a -> b { description 'First' notes '''**Note**''' }
                a -> b { notes 'Next' description '''*Second*''' }
                a -> b { description 'Only' }
                a -> b { notes 'Last' }
            }
        }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let custom = ws.model.compute_view("custom").unwrap();
    assert_eq!(custom.edges[0].description, "**Local**");
    assert!(custom.edges[0].description.is_markdown());
    assert_eq!(ws.model.compute_view("plain").unwrap().edges[0].description, "Original");
    assert_eq!(ws.model.relations[0].description, "Original");
    let flow = ws.model.compute_view("flow").unwrap();
    let text: Vec<_> =
        flow.edges.iter().map(|edge| (edge.description.as_str(), edge.notes.as_str())).collect();
    assert_eq!(text, [("First", "**Note**"), ("*Second*", "Next"), ("Only", ""), ("Original", "Last")]);
    assert!(flow.edges[0].notes.is_markdown());
    assert!(flow.edges[1].description.is_markdown());
}

#[test]
fn merged_lines_use_the_one_distinct_description_in_either_order() {
    let ws = load(&[Source {
        name: "merged.c4".into(),
        text: "specification { element box }
        model {
            a = box; b = box; c = box
            a -> b 'reads' { description 'Reads rows' }
            a -> b 'writes'
            b -> c 'writes'
            b -> c 'reads' { description 'Reads rows' }
            a -> c 'reads' { description 'Reads rows' }
            a -> c 'writes' { description 'Writes rows' }
        }
        views {
            view index { include * }
            view custom { include a -> c with { description 'Both' } }
        }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("index").unwrap();
    assert_eq!(view.edges.len(), 3);
    assert_eq!(view.edges[0].description, "Reads rows");
    assert_eq!(view.edges[1].description, "Reads rows");
    assert!(view.edges[2].description.is_empty());
    assert_eq!(ws.model.compute_view("custom").unwrap().edges[0].description, "Both");
}

#[test]
fn inequality_with_two_equals_in_selectors_and_filters() {
    let ws = load(&[Source {
        name: "filter.c4".into(),
        text: "specification { element box; element db }
        model { api- = box; store = db; api-->store }
        views {
            view select { include element.kind !== db }
            view filter { include * where kind !== box }
            view edge { include api- -> store where target.kind !== box }
        }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = |id| ws.model.compute_view(id).unwrap();
    assert_eq!(summary(&view("select")).0, ["api-"]);
    assert_eq!(summary(&view("filter")).0, ["store"]);
    assert_eq!(view("edge").edges[0].source, "api-");
}

#[test]
fn only_views_with_bodies_produce_diagrams() {
    let ws = load(&[Source {
        name: "headers.c4".into(),
        text: "specification { element box } model { a = box }
        views {
            view overview
            view child extends base
            view grandchild extends child { include * }
            view of a
            view detail of a
            dynamic view flow
            deployment view prod
            view base { include * }
            view a {}
        }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.views.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["index", "base", "a"]);
    assert_eq!(summary(&ws.model.compute_view("base").unwrap()).0, ["a"]);
    assert!(ws.model.compute_view("a").unwrap().nodes.is_empty());

    let ws = load(&[Source {
        name: "fallback.c4".into(),
        text: "specification { element box } model { a = box } views { view index }".into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(summary(&ws.model.compute_view("index").unwrap()).0, ["a"]);
}

#[test]
fn bodyless_views_still_validate_their_references() {
    let ws = load(&[Source {
        name: "headers.c4".into(),
        text: "views { view one of unknown; view two extends missing }".into(),
    }]);
    assert_eq!(ws.diagnostics.len(), 2);
    assert!(ws.diagnostics[0].message.contains("no element 'unknown'"));
    assert!(ws.diagnostics[1].message.contains("extends 'missing'"));
}

#[test]
fn child_selectors_fall_back_to_the_leaf_in_element_views() {
    let ws = load(&[Source {
        name: "leaf.c4".into(),
        text: "
    specification { element box element db }
    model { a = box; b = db; a -> b 'reads' }
    views {
        view children { include a.* }
        view descendants { include a.** }
        view filtered { include a.** where kind is db }
        view direct { include a.* -> b.** }
        view swapped { include a.** -> b.* }
        view styled { include a.* with { title 'Child' } }
        view excluded { include *; exclude a.* }
        view excludedLink { include *; exclude a.** -> b.* }
        view both { include -> b.* -> }
        view outgoing { include a.** -> }
        view incoming { include -> b.* }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = |id| ws.model.compute_view(id).unwrap();
    for id in ["children", "descendants"] {
        assert_eq!(summary(&view(id)).0, ["a"]);
    }
    for id in ["direct", "swapped", "both"] {
        assert_eq!(summary(&view(id)).1, ["a->b | reads"]);
    }
    for id in ["filtered", "outgoing", "incoming"] {
        assert!(view(id).nodes.is_empty());
    }
    assert_eq!(view("styled").nodes[0].title, "a");
    assert_eq!(summary(&view("excluded")).0, ["b"]);
    assert!(view("excludedLink").edges.is_empty());
}

#[test]
fn recursive_relationships_keep_endpoints_and_only_the_containers_that_add_context() {
    let ws = load(&[Source {
        name: "recursive.c4".into(),
        text: "
    specification { element box element worker }
    model {
        app = box { api = box { write = worker; read = box }; web = box }
        store = box { cluster = box { db = box } }
        app.api.write -> store.cluster.db 'writes'
        app.web -> store 'uses'
    }
    views {
        view direct { include app.** -> store.cluster.db }
        view outgoing { include app.** -> where source.kind is worker }
        view incoming { include -> store.** }
        view both { include -> store.** -> }
        view deep { include app.** -> store.** }
        view named { include app.api, app.** -> store.cluster.db }
        view siblings { include app.** -> store }
        view collapsed { include app.* -> store }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = |id| ws.model.compute_view(id).unwrap();
    for id in ["direct", "deep"] {
        let v = view(id);
        assert_eq!(summary(&v).0, ["app.api.write", "store.cluster.db"]);
        assert_eq!(summary(&v).1, ["app.api.write->store.cluster.db | writes"]);
    }
    assert_eq!(summary(&view("outgoing")).0, ["app.api.write", "store"]);
    for id in ["incoming", "both"] {
        assert_eq!(summary(&view(id)).0, ["app", "store.cluster.db"]);
    }
    assert_eq!(summary(&view("named")).0, ["app.api", "app.api.write", "store.cluster.db"]);
    let siblings = view("siblings");
    assert_eq!(summary(&siblings).0, ["app.api", "app.api.write", "app.web", "store"]);
    assert_eq!(siblings.nodes[1].parent.as_deref(), Some("app.api"));
    assert_eq!(summary(&view("collapsed")).0, ["app.api", "app.web", "store"]);
}

#[test]
fn direct_queries_skip_pairs_where_one_end_contains_the_other() {
    let ws = load(&[Source {
        name: "nested.c4".into(),
        text: "
    specification { element box }
    model {
        app = box { api = box { client = box; server = box } }
        app.api.client -> app.api.server 'uses'
    }
    views {
        view leaf { include app.api.client.* -> app }
        view children { include app.api.* -> app }
        view reverse { include app -> app.api.server.** }
        view explicit { include app, app.api.client.* -> app }
        view siblings { include app.** -> app.** }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = |id| ws.model.compute_view(id).unwrap();
    for id in ["leaf", "children", "reverse"] {
        let v = view(id);
        assert!(v.nodes.is_empty() && v.edges.is_empty(), "{id}: {:?}", summary(&v));
    }
    assert_eq!(summary(&view("explicit")).0, ["app"]);
    let siblings = view("siblings");
    assert_eq!(summary(&siblings).0, ["app.api.client", "app.api.server"]);
    assert_eq!(summary(&siblings).1, ["app.api.client->app.api.server | uses"]);
}

#[test]
fn rank_selectors_use_visible_boxes_once_and_do_not_expand_the_view() {
    let ws = load(&[Source {
        name: "ranks.c4".into(),
        text: "
    specification { element box; element db; tag hot }
    model {
        a = box { b = box { c = db { #hot } }; d = db }
        e = box { #hot }
        hidden = db { #hot }
    }
    views {
        view index {
            include a.**, e
            rank same { a.*, e, a.b.c }
            rank min { element.kind = db, a.d }
            rank max { element.tag = #hot }
            rank sink { e.*, e.** }
            rank source { element.kind != db }
        }
        view narrow extends index { exclude a.d; rank same { * } }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let v = ws.model.compute_view("index").unwrap();
    assert_eq!(v.ranks.len(), 4);
    assert_eq!(v.ranks[0].nodes, ["a.b", "a.b.c", "a.d", "e"]);
    assert_eq!(v.ranks[1].nodes, ["a.b.c", "a.d"]);
    assert_eq!(v.ranks[2].nodes, ["a.b.c", "e"]);
    assert_eq!(v.ranks[3].nodes, ["a.b", "e"]);
    let narrow = ws.model.compute_view("narrow").unwrap();
    assert_eq!(narrow.ranks[1].nodes, ["a.b.c"]);
    assert_eq!(narrow.ranks[4].nodes, ["a.b", "a.b.c", "e"]);
}

#[test]
fn multiple_splits_only_matching_relationships_and_false_wins_in_either_order() {
    let ws = load(&[Source {
        name: "multiple.c4".into(),
        text: "
    specification { element box; relationship event { multiple true; color amber }; relationship call }
    model {
        a = box
        b = box
        a .event b 'one'
        a .call b 'two'
        a .event b 'three'
        a -> b 'four'
    }
    views {
        view index { include * }
        view some extends index { include a -[call]-> b with { multiple true; color red } }
        view all { include a -> b with { multiple true } }
        view merged extends all { include a -> b with { multiple false } }
        view stillMerged extends merged { include a -> b with { multiple true } }
        view filtered extends all { exclude a -[event]-> b }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = |id| ws.model.compute_view(id).unwrap();
    let index = view("index");
    assert_eq!(summary(&index).1, ["a->b#one:event | one", "a->b | [...]", "a->b#three:event | three"]);
    assert_eq!(index.edges[1].relations, [1, 3]);
    let some = view("some");
    assert_eq!(some.edges.len(), 4);
    assert_eq!(some.edges[0].style.color, "amber");
    assert_eq!(some.edges[1].style.color, "red");
    assert_eq!(some.edges[3].style.color, "gray");
    let all = view("all");
    assert_eq!(
        summary(&all).1,
        ["a->b#one:event | one", "a->b#two:call | two", "a->b#three:event | three", "a->b#four | four"]
    );
    for (i, edge) in all.edges.iter().enumerate() {
        assert_eq!(edge.relations, [i]);
    }
    for id in ["merged", "stillMerged"] {
        assert_eq!(summary(&view(id)).1, ["a->b | [...]"]);
    }
    let filtered = view("filtered");
    assert_eq!(filtered.edges.len(), 2);
    assert_eq!(filtered.edges[0].relations, [1]);
    assert_eq!(filtered.edges[1].relations, [3]);
}

#[test]
fn deployment_ranks_and_separate_relationships_use_visible_instances() {
    let ws = load(&[Source {
        name: "instances.c4".into(),
        text: "
    specification { element box; relationship call { multiple true }; deploymentNode host }
    model { a = box; b = box; a .call b 'one'; a .call b 'two' }
    deployment { host one { host zone { instanceOf a }; instanceOf b } }
    views {
        deployment view prod {
            include one.*, one.zone.*
            rank same { one.* }
            rank min { one.**, a }
        }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let v = ws.model.compute_view("prod").unwrap();
    assert_eq!(v.ranks[0].nodes, ["one.zone", "one.b"]);
    assert_eq!(v.ranks[1].nodes, ["one.zone", "one.zone.a", "one.b"]);
    assert_eq!(summary(&v).1, ["one.zone.a->one.b#one:call | one", "one.zone.a->one.b#two:call | two"]);
}

#[test]
fn a_declaration_can_override_multiple_and_invalid_values_are_reported() {
    let ws = load(&[Source {
        name: "calls.c4".into(),
        text: "
    specification { element box; relationship event { multiple true } }
    model {
        a = box
        b = box
        a .event b 'one' { multiple false }
        a -> b 'two'
        a -> b 'three' { multiple true }
    }
    views { view index { include a -> b with { multiple maybe } } }"
            .into(),
    }]);
    assert_eq!(ws.diagnostics.len(), 1);
    assert_eq!(ws.diagnostics[0].message, "'maybe' is not true or false: write 'multiple true'.");
    let v = ws.model.compute_view("index").unwrap();
    assert_eq!(summary(&v).1, ["a->b | [...]", "a->b#three | three"]);
}

#[test]
fn split_ids_disambiguate_equal_titles_before_filtering_and_view_overrides() {
    let ws = load(&[Source {
        name: "ids.c4".into(),
        text: "
    specification { element box; relationship async; tag hide }
    model {
        a = box { x = box; y = box }
        b = box
        a.x -> b 'send' { #hide }
        a.x -> b 'send'
        a.y -> b 'send'
        a -> b 'send'
        a .async b 'send'
        a -> b 'send:async'
        a -> b 'send~2'
        a -> b 'a/b #1'
        a -> b
        a -> b
    }
    views {
        view index { include a -> b with { multiple true; title 'same' } }
        view filtered extends index { exclude a -> b where tag is #hide }
    }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let ids = |id| ws.model.compute_view(id).unwrap().edges.into_iter().map(|e| e.id).collect::<Vec<_>>();
    let all = ids("index");
    assert_eq!(
        all,
        [
            "a->b#send@a.x:b",
            "a->b#send@a.x:b~2",
            "a->b#send@a.y:b",
            "a->b#send",
            "a->b#send:async",
            "a->b#send%3Aasync",
            "a->b#send%7E2",
            "a->b#a%2Fb%20%231",
            "a->b#~",
            "a->b#~~2",
        ]
    );
    assert_eq!(ids("filtered"), all[1..]);
}

#[test]
fn not_consumes_the_remaining_filter_until_a_closing_parenthesis() {
    let text = "specification { element box element db tag red }
        model { a = box { #red } b = db a -> b }
        views {
            view both { include * where not kind is box and kind is db }
            view inner { include * where not (kind is box) and kind is db }
            view tags { include * where not tag is #red and kind is db }
            view either { include * where not kind is box or kind is db }
            view limited { include * where (not kind is box) and kind is db }
            view comparison { include * where kind is not box and kind is db }
            view edge { include a -> b where not source.kind is box and target.kind is box }
            view noedge { include a -> b where (not source.kind is box) and target.kind is box }
            view nested { include * where kind is box and not kind is db or tag is #red }
        }";
    let ws = load(&[Source { name: "filters.c4".into(), text: text.into() }]);
    let warnings = &ws.diagnostics;
    assert_eq!(warnings.iter().map(|d| d.line).collect::<Vec<_>>(), [4, 5, 6, 7, 10, 12]);
    for d in warnings {
        assert_eq!(d.severity, Severity::Warning);
        let op = if matches!(d.line, 7 | 12) { "or" } else { "and" };
        assert!(d.message.contains(&format!("not (A {op} B)")));
        assert!(d.message.contains(&format!("(not A) {op} B")));
        let line = text.lines().nth(d.line as usize - 1).unwrap();
        assert!(line[d.col as usize - 1..].starts_with("not "));
    }
    for id in ["both", "inner", "tags", "edge"] {
        assert_eq!(shows(&ws, id), "a b", "{id}");
        assert_eq!(ws.model.compute_view(id).unwrap().edges.len(), 1, "{id}");
    }
    for id in ["either", "noedge", "nested"] {
        assert_eq!(shows(&ws, id), "", "{id}");
    }
    for id in ["limited", "comparison"] {
        assert_eq!(shows(&ws, id), "b", "{id}");
    }
}

#[test]
fn view_notes_keep_markdown_and_follow_view_inheritance() {
    let ws = load(&[Source {
        name: "notes.c4".into(),
        text: "specification { element box }
        model { a = box b = box a -> b 'calls' }
        views {
            view base {
                include a with { notes: '''**Box**''' }
                include a -> b with { notes '''*Line*''' description 'Details' }
            }
            view child extends base {
                include a with { color red }
                include a -> b with { notes 'Only here' }
            }
            view cleared extends base {
                include a with { notes '' }
                include a -> b with { notes '' }
            }
        }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let base = ws.model.compute_view("base").unwrap();
    assert_eq!(base.nodes[0].notes, "**Box**");
    assert!(base.nodes[0].notes.is_markdown());
    assert!(base.nodes[1].notes.is_empty());
    assert_eq!(base.edges[0].notes, "*Line*");
    assert!(base.edges[0].notes.is_markdown());
    let child = ws.model.compute_view("child").unwrap();
    assert_eq!(child.nodes[0].notes, base.nodes[0].notes);
    assert_eq!(child.edges[0].notes, "Only here");
    assert!(!child.edges[0].notes.is_markdown());
    assert_eq!(child.edges[0].description, "Details");
    for id in ["index", "cleared"] {
        let view = ws.model.compute_view(id).unwrap();
        assert!(view.nodes.iter().all(|n| n.notes.is_empty()));
        assert!(view.edges[0].notes.is_empty());
    }
}

#[test]
fn deployed_components_keep_identity_while_selectors_use_the_drawn_instances() {
    let text = "specification { element box deploymentNode vm tag marked }
        model { app = box { api = box { read = box } jobs = box } db = box { data = box } }
        deployment {
            vm prod { x = instanceOf app y = instanceOf db
                x.read -> y.data 'reads'
                x.jobs -> y 'writes'
                extend x.api.read -> y.data { #marked }
            }
        }
        views {
            deployment view details {
                include prod.x.api.read -> prod.y.data with { notes 'Read and write' }
                style prod.x.api { color red }
            }
            deployment view hidden { include prod.** exclude prod.x.jobs -> prod.y }
        }";
    let load_model = |s: &str| load(&[Source { name: "deployment.c4".into(), text: s.into() }]);
    let ws = load_model(text);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let links = &ws.model.deployment.relations;
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].source_element, ws.model.find("app.api.read"));
    assert_eq!(links[0].target_element, ws.model.find("db.data"));
    assert_eq!(links[0].tags, ["marked"]);
    assert!(links[1].tags.is_empty());
    assert_eq!(links[1].target_element, None);
    let view = ws.model.compute_view("details").unwrap();
    assert_eq!(view.nodes.len(), 2);
    assert_eq!(view.nodes[0].style.color, "red");
    assert_eq!(view.edges.len(), 1);
    let line = &view.edges[0];
    assert_eq!(line.id, "prod.x->prod.y");
    assert_eq!(line.notes, "Read and write");
    assert_eq!(
        line.deployed_ends,
        [("prod.x.api.read".into(), "prod.y.data".into()), ("prod.x.jobs".into(), "prod.y".into()),]
    );
    assert!(ws.model.compute_view("hidden").unwrap().edges.is_empty());
    assert!(load_model(&text.replace("x.jobs -> y 'writes'", "x.typo -> y 'writes'")).has_errors());
    assert!(load_model(&text.replace("include prod.**", "include prod.x.jobs")).has_errors());
}

#[test]
fn deployment_arrows_with_distinct_notes_stay_separate() {
    let ws = load(&[Source {
        name: "both.c4".into(),
        text: "specification { deploymentNode vm } deployment { vm a vm b a -> b b -> a }
        views { deployment view both {
            include a -> b with { notes 'Forward' }
            include b -> a with { notes 'Reverse' }
        } }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let both = ws.model.compute_view("both").unwrap();
    assert_eq!(both.edges.iter().map(|e| e.notes.as_str()).collect::<Vec<_>>(), ["Forward", "Reverse"]);
}

#[test]
fn separate_lines_from_deployed_parts_keep_their_ids_when_reordered() {
    let ids = |calls: &str| {
        let text = format!(
            "specification {{ element box deploymentNode vm }}
            model {{ a = box {{ read = box write = box }} b = box }}
            deployment {{ vm prod {{ x = instanceOf a y = instanceOf b {calls} }} }}
            views {{ deployment view live {{ include prod.x -> prod.y with {{ multiple true }} }} }}"
        );
        let ws = load(&[Source { name: "parts.c4".into(), text }]);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        let v = ws.model.compute_view("live").unwrap();
        v.edges
            .into_iter()
            .map(|e| (e.deployed_ends[0].0.clone(), e.id))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let a = ids("x.read -> y 'call' x.write -> y 'call'");
    assert_eq!(a.len(), 2);
    assert_ne!(a["prod.x.read"], a["prod.x.write"]);
    assert_eq!(a, ids("x.write -> y 'call' x.read -> y 'call'"));
}

#[test]
fn routing_is_inherited_independently_of_direction_and_spacing() {
    use crate::Routing::{Ortho, Spline};
    let ws = load(&[Source {
        name: "routing.c4".into(),
        text: "
        specification { element box }
        model { a = box b = box a -> b }
        views {
            view plain { include * }
            view base { include * autoLayout LeftRight 120 40 60 ortho }
            view turn extends base { autoLayout BottomTop }
            view smooth extends turn { routing: spline }
            view explicit { routing ortho include * autoLayout TopBottom spline }
            view reset extends base { autoLayout TopBottom spline }
        }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = |id| ws.model.compute_view(id).unwrap();
    assert_eq!(view("plain").routing, Spline);
    assert_eq!(view("base").routing, Ortho);
    assert_eq!(view("base").compound_gap, Some(60.0));
    assert_eq!(view("turn").routing, Ortho);
    assert_eq!(view("turn").direction, Direction::BottomTop);
    assert_eq!(view("smooth").routing, Spline);
    assert_eq!(view("explicit").routing, Ortho);
    assert_eq!(view("reset").routing, Spline);
}
