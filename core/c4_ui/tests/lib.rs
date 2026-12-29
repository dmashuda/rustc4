use super::*;

const SHOP: &str = include_str!("../../../examples/shop.c4");

fn shop(editable: bool) -> C4Ui {
    C4Ui::new(vec![Source { name: "shop.c4".into(), text: SHOP.into() }], editable)
}

#[test]
fn the_legend_shows_and_hides_where_there_is_one() {
    // The shop's specification gives no kind a notation.
    let ui = shop(false);
    let screen = ui.screen();
    assert!(screen.legend.is_none() && screen.diagram.unwrap().legend.is_none());

    let source = "specification { element box { notation 'A box' }; element plain }
            model { a = box; b = plain }
            views { view index { include * }; view bare { include b } }";
    let mut ui = C4Ui::new(vec![Source { name: "m.c4".into(), text: source.into() }], false);
    let screen = ui.screen();
    let button = screen.legend.unwrap();
    // It starts showing.
    assert_eq!((button.id.as_str(), button.text.as_str(), button.selected), ("legend", "Legend", true));
    assert_eq!(button.hint, "Hide what the shapes and lines mean");
    assert_eq!(screen.diagram.unwrap().legend.unwrap().nodes.len(), 1);

    let screen = ui.tap("legend");
    let button = screen.legend.unwrap();
    assert!(!button.selected);
    assert_eq!(button.hint, "Show what the shapes and lines mean");
    assert!(screen.diagram.unwrap().legend.is_none());
    // What is exported is what shows.
    assert!(ui.diagram_of("index").unwrap().legend.is_none());

    // A view with nothing to explain has no legend and no button.
    ui.tap("legend");
    let screen = ui.tap("view.bare");
    assert!(screen.legend.is_none() && screen.diagram.unwrap().legend.is_none());
    assert!(ui.tap("back").diagram.unwrap().legend.is_some());
}

#[test]
fn a_line_shows_the_links_and_descriptions_of_its_relationships() {
    let source = "specification { element box }
            model {
                a = box { inner = box }
                b = box
                a -> b 'one' { description 'First only'; link https://example.com/one 'One' }
                a.inner -> b 'two' { link https://example.com/two; link https://example.com/one }
            }
            views { view index { include a, b } }";
    let mut ui = C4Ui::new(vec![Source { name: "m.c4".into(), text: source.into() }], false);
    let details = ui.tap("edge.a->b").details.unwrap();
    assert_eq!(said(&details.description), "First only");
    let rows = &details.sections[0].rows;
    assert_eq!(rows[0].hint, "First only");
    assert!(rows[1].hint.is_empty());
    let links: Vec<_> = details.links.iter().map(|l| (l.text.as_str(), l.url.as_str())).collect();
    assert_eq!(
        links,
        [("One", "https://example.com/one"), ("https://example.com/two", "https://example.com/two")]
    );
}

/// What a text of plain paragraphs says, one to a line.
fn said(blocks: &[Block]) -> String {
    let lines = blocks.iter().map(|block| match block {
        Block::Paragraph { spans } => spans
            .iter()
            .map(|span| match span {
                Span::Text { text } => text.as_str(),
                other => panic!("not plain text: {other:?}"),
            })
            .collect::<String>(),
        other => panic!("not a paragraph: {other:?}"),
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn texts(items: &[Item]) -> Vec<&str> {
    items.iter().map(|i| i.text.as_str()).collect()
}

#[test]
fn opens_on_the_landscape() {
    let ui = shop(false);
    let screen = ui.screen();
    assert_eq!((screen.title.as_str(), screen.view.as_str()), ("Landscape", "index"));
    assert_eq!(screen.description, "The shop and everything around it");
    let link =
        Link { url: "https://example.com/shop/architecture".into(), text: "Architecture notes".into() };
    assert_eq!(screen.links, [link]);
    assert_eq!(
        texts(&screen.views),
        [
            "Landscape",
            "Inside the shop",
            "Inside the API",
            "An order, end to end",
            "Placing an order",
            "Placing an order, as a sequence",
            "Production"
        ]
    );
    assert_eq!(screen.views.iter().filter(|v| v.selected).count(), 1);
    assert!(screen.views[0].selected && screen.views[0].id == "view.index");
    assert_eq!(screen.status, "14 elements · 15 relationships · 7 views");
    assert!(screen.back.is_none() && screen.details.is_none() && screen.editor.is_none());
    assert!(screen.problems.is_empty() && screen.problems_title.is_empty() && screen.empty.is_empty());
    // Five elements, and the frame of the view's one group.
    assert_eq!(screen.diagram.as_ref().unwrap().nodes.len(), 6);
    assert_eq!(screen.exports[0].file_name, "index.svg");
    assert_eq!(screen.exports[1].kind, ExportKind::Png);
}

#[test]
fn moving_between_views_and_back() {
    let mut ui = shop(false);
    let screen = ui.tap("open.shop");
    assert_eq!(screen.view, "shop");
    let back = screen.back.expect("somewhere to go back to");
    assert_eq!((back.id.as_str(), back.hint.as_str()), ("back", "Back to Landscape"));
    let screen = ui.tap("view.orders");
    assert_eq!(screen.title, "An order, end to end");
    assert_eq!(ui.tap("back").view, "shop");
    let screen = ui.tap("back");
    assert_eq!(screen.view, "index");
    assert!(screen.back.is_none());
    // Nowhere to go, nothing happens; the same for ids nobody knows.
    assert_eq!(ui.tap("back").view, "index");
    assert_eq!(ui.tap("view.nope").view, "index");
    assert_eq!(ui.tap("open.customer").view, "index");
    assert_eq!(ui.tap("whatever").view, "index");
    // Showing the view already showing is not a step to go back over.
    assert!(ui.tap("view.index").back.is_none());
}

#[test]
fn selecting_an_element_says_what_it_is() {
    let mut ui = shop(false);
    ui.tap("view.shop");
    let screen = ui.tap("node.shop.api");
    assert_eq!(screen.selected, "node.shop.api");
    let details = screen.details.expect("details");
    assert_eq!(details.title, "API");
    assert_eq!(details.subtitle, "service · shop.api");
    assert_eq!(details.technology, "Rust");
    assert_eq!(said(&details.description), "One front door for every client");
    assert_eq!(texts(&details.actions), ["Open “Inside the API”"]);
    assert_eq!(details.actions[0].id, "open.shop.api");
    let titles: Vec<_> = details.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Uses", "Used by", "Contains", "Also in"]);
    let uses = &details.sections[0].rows;
    assert_eq!(
        texts(uses),
        ["→ Database", "→ Database", "→ Database", "→ Order events", "→ Payment provider"]
    );
    assert_eq!(uses[0].detail, "reads · via Catalogue");
    assert_eq!(uses[4].detail, "charges cards through · HTTPS · via Orders");
    assert_eq!(uses[4].id, "node.payments");
    assert_eq!(texts(&details.sections[1].rows), ["← Storefront", "← Mobile app"]);
    assert_eq!(texts(&details.sections[2].rows), ["Catalogue", "Orders", "Accounts"]);
    assert_eq!(
        texts(&details.sections[3].rows),
        ["Inside the API", "An order, end to end", "Placing an order"]
    );

    // From a row to another element, to another view, and it stays selected there.
    // A tag is shown in the color its specification gives it.
    let tags = ui.tap("node.shop.fulfilment").details.unwrap().tags;
    let swatch = c4_layout::theme::element("amber", &Default::default());
    assert_eq!(tags, [Tag { name: "next".into(), fill: swatch.fill, text: swatch.text }]);
    let screen = ui.tap("view.orders");
    assert_eq!(screen.selected, "node.shop.fulfilment");
    // Not where it does not show.
    assert_eq!(ui.tap("view.api").selected, "");
    assert!(ui.tap("node.nope").details.is_none());
    ui.tap("node.shop.api.orders");
    assert!(ui.tap("canvas").details.is_none());
    ui.tap("node.shop.api.orders");
    assert!(ui.tap("details.close").details.is_none());
}

#[test]
fn selecting_a_line_lists_what_it_stands_for() {
    let mut ui = shop(false);
    ui.tap("view.shop");
    let details = ui.tap("edge.shop.api->shop.db").details.expect("details");
    assert_eq!(details.title, "API → Database");
    assert_eq!(details.subtitle, "3 relationships");
    let rows = &details.sections[0].rows;
    assert_eq!(texts(rows), ["reads", "reads and writes", "reads and writes"]);
    assert_eq!(rows[1].detail, "Orders → Database");
    assert!(rows.iter().all(|r| r.id.is_empty()));
    assert_eq!(details.sections[1].rows[1].id, "node.shop.db");
    assert!(ui.tap("edge.nope->nope").details.is_some(), "an unknown line changes nothing");
}

#[test]
fn editing_redraws_and_reports() {
    let mut ui = shop(true);
    let editor = ui.screen().editor.expect("an editor");
    assert_eq!((editor.title.as_str(), editor.file, texts(&editor.files)), ("Source", 0, vec!["shop.c4"]));
    assert_eq!(editor.text, SHOP);
    ui.tap("view.api");
    ui.tap("node.shop.api.orders");

    // A typo: everything else still draws, and the problem is listed.
    let broken =
        SHOP.replace("orders -> accounts 'checks the customer'", "orders -> acounts 'checks the customer'");
    let screen = ui.set_source(0, &broken);
    assert_eq!(screen.view, "api");
    assert_eq!(screen.selected, "node.shop.api.orders");
    assert_eq!(screen.problems_title, "1 problem");
    assert_eq!(screen.status, "1 problem");
    let problem = &screen.problems[0];
    assert_eq!(problem.text, "There is no element 'acounts'.");
    assert!(problem.error && problem.file == "shop.c4" && problem.line > 40);
    assert_eq!(screen.diagram.unwrap().edges.len(), ui.diagram_of("api").unwrap().edges.len());

    // The showing view is deleted: the landscape takes its place.
    let without = SHOP.replace("view api of shop.api", "view other of shop.api");
    let screen = ui.set_source(0, &without);
    assert_eq!(screen.view, "index");
    assert!(screen.problems.is_empty());
    assert_eq!(screen.selected, "node.shop.api.orders", "the element is still in the model");

    // Nothing left at all.
    let screen = ui.set_source(0, "");
    assert_eq!(screen.view, "index");
    assert!(screen.diagram.unwrap().nodes.is_empty());
    assert!(screen.exports.is_empty());
    assert!(screen.empty.starts_with("Nothing to draw yet."));
    assert_eq!(screen.selected, "");
    let screen = ui.set_source(0, "model {");
    assert!(screen.empty.starts_with("Nothing to draw until"));
    // And back.
    assert_eq!(ui.set_source(0, SHOP).view, "index");
    assert_eq!(ui.set_source(7, "ignored").view, "index");
}

#[test]
fn selecting_picks_out_what_is_connected() {
    let mut ui = shop(false);
    ui.tap("view.shop");
    assert!(ui.screen().related.is_empty(), "nothing selected, nothing faded");
    let mut related = ui.tap("node.shop.events").related;
    related.sort();
    assert_eq!(
        related,
        [
            "edge.shop.api->shop.events",
            "edge.shop.events->shop.fulfilment",
            "node.shop",
            "node.shop.api",
            "node.shop.events",
            "node.shop.fulfilment",
        ]
    );
    // A group: everything in it, and what its members reach outside.
    let related = ui.tap("node.shop").related;
    assert!(related.contains(&"node.customer".to_string()) && related.contains(&"node.shop.db".to_string()));
    assert!(related.contains(&"edge.shop.web->shop.api".to_string()));
    assert!(!related.contains(&"edge.mail->customer".to_string()));
    // A line: itself and its two ends (and the group around them).
    let mut related = ui.tap("edge.customer->shop.web").related;
    related.sort();
    assert_eq!(related, ["edge.customer->shop.web", "node.customer", "node.shop", "node.shop.web"]);
    assert!(ui.tap("canvas").related.is_empty());
}

#[test]
fn everything_with_something_inside_can_be_gone_into() {
    // No view of `shop.api` is written here, only of the landscape.
    let text = SHOP.split("views {").next().unwrap().replace("navigateTo checkout", "")
        + "views { view index { include * } }";
    let mut ui = C4Ui::new(vec![Source { name: "shop.c4".into(), text }], false);
    let screen = ui.screen();
    assert_eq!(texts(&screen.views), ["Landscape"], "generated views are not listed");
    assert_eq!(screen.status, "14 elements · 15 relationships · 1 view");
    let screen = ui.tap("open.shop");
    assert_eq!((screen.view.as_str(), screen.title.as_str()), ("shop", "Shop"));
    let screen = ui.tap("open.shop.api");
    assert_eq!((screen.view.as_str(), screen.title.as_str()), ("shop_api", "API"));
    assert_eq!(ui.tap("back").view, "shop");
    assert_eq!(ui.tap("view.shop_api").view, "shop_api", "and by its id, as a link would");
}

#[test]
fn a_model_can_be_split_over_files() {
    // A model with no specification: every kind is unknown.
    let model = "model { a = box 'A'; b = box 'B'; a -> b }";
    let mut ui = C4Ui::new(vec![Source { name: "model.c4".into(), text: model.into() }], true);
    let screen = ui.screen();
    assert_eq!(screen.problems.len(), 2);
    let editor = screen.editor.unwrap();
    assert_eq!((editor.add.id.as_str(), editor.remove), ("file.add", None));

    // The specification goes in a second file, as in a LikeC4 project.
    let editor = ui.tap("file.add").editor.unwrap();
    assert_eq!(texts(&editor.files), ["model.c4", "file-2.c4"]);
    assert_eq!((editor.file, editor.text.as_str()), (1, ""));
    assert_eq!(editor.remove.unwrap().hint, "Remove file-2.c4");
    let screen = ui.set_source(1, "specification { element box }");
    assert!(screen.problems.is_empty());
    assert_eq!(screen.status, "2 elements · 1 relationship · 1 view");
    assert_eq!(ui.sources()[1].text, "specification { element box }");

    // Back to the first file, and the second can go again.
    assert_eq!(ui.tap("file.0").editor.unwrap().text, model);
    ui.tap("file.1");
    let screen = ui.tap("file.remove");
    assert_eq!(screen.problems.len(), 2);
    let editor = screen.editor.unwrap();
    assert_eq!((editor.file, texts(&editor.files)), (0, vec!["model.c4"]));
    // The only file stays, and a model that is only shown cannot be added to.
    assert_eq!(ui.tap("file.remove").editor.unwrap().files.len(), 1);
    let mut shown = shop(false);
    shown.tap("file.add");
    assert_eq!(shown.sources().len(), 1);
}

#[test]
fn opening_another_model_replaces_this_one() {
    let mut ui = shop(true);
    ui.tap("view.shop");
    let other = Source {
        name: "other.c4".into(),
        text: "specification { element box } model { a = box 'A' }".into(),
    };
    let screen = ui.set_sources(vec![other.clone()], false);
    assert_eq!(
        (screen.view.as_str(), screen.status.as_str()),
        ("index", "1 element · 0 relationships · 1 view")
    );
    assert!(screen.editor.is_none() && screen.back.is_none());
    // A viewer shown nothing says how to be shown something.
    let waiting = C4Ui::new(Vec::new(), false).screen();
    assert!(waiting.empty.starts_with("No model is open."), "{}", waiting.empty);
    assert!(C4Ui::new(Vec::new(), true).screen().empty.starts_with("Nothing to draw yet."));
    // The same again changes nothing, selection included.
    ui.tap("node.a");
    assert_eq!(ui.set_sources(vec![other], false).selected, "node.a");
    // The files changed on disk: what is showing stays.
    ui.set_sources(vec![Source { name: "shop.c4".into(), text: SHOP.into() }], false);
    ui.tap("view.api");
    let edited = SHOP.replace("'Catalogue'", "'Products'");
    let screen = ui.set_sources(vec![Source { name: "shop.c4".into(), text: edited }], false);
    assert_eq!(screen.view, "api");
    assert!(screen.diagram.unwrap().nodes.iter().any(|n| n.title == "Products"));
}

#[test]
fn the_screen_is_json_without_the_diagram() {
    let mut ui = shop(true);
    let value: serde_json::Value = serde_json::to_value(ui.tap("node.customer")).unwrap();
    let mut keys: Vec<_> = value.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "accept",
            "back",
            "changes",
            "controls",
            "description",
            "details",
            "editor",
            "empty",
            "exports",
            "folders",
            "legend",
            "links",
            "notice",
            "pins",
            "problems",
            "problemsTitle",
            "proposals",
            "related",
            "review",
            "selected",
            "send",
            "status",
            "title",
            "view",
            "views",
            "viewsTitle"
        ]
    );
    assert_eq!(value["exports"][0]["fileName"], "index.svg");
    assert_eq!(value["exports"][0]["kind"], "Svg");
    assert_eq!(value["details"]["close"]["id"], "details.close");
    assert_eq!(
        ui.view_ids(),
        ["index", "shop", "api", "orders", "checkout", "checkoutSequence", "production"]
    );
}

#[test]
fn a_step_of_a_dynamic_view_says_which_it_is() {
    let mut ui = shop(false);
    ui.tap("view.checkout");
    let diagram = ui.diagram().expect("a diagram");
    let labels: Vec<String> = diagram.edges.iter().map(|e| e.title.clone()).collect();
    assert_eq!(labels[0], "1. presses Buy");
    assert_eq!(labels[2], "3. checks prices", "said as the model says it");
    assert_eq!(labels[5], "6.1. saves the order");
    // An answer going back points back.
    assert_eq!(
        (diagram.edges[4].source.as_str(), diagram.edges[4].target.as_str()),
        ("payments", "shop.api.orders")
    );
    let screen = ui.tap("edge.shop.api.orders->payments#4");
    assert_eq!(screen.selected, "edge.shop.api.orders->payments#4");
    let details = screen.details.expect("details");
    assert_eq!(details.subtitle, "Step 4");
    assert_eq!(said(&details.description), "charges the card");
    assert_eq!(details.sections[0].title, "Relationships");
    assert_eq!(details.sections[1].title, "Metadata");
    assert_eq!(
        (details.sections[1].rows[0].text.as_str(), details.sections[1].rows[0].detail.as_str()),
        ("timeout", "30s")
    );
    // Nothing in the model goes from the provider back to the shop.
    let details = ui.tap("edge.payments->shop.api.orders#5").details.expect("details");
    assert_eq!(details.sections.len(), 1);
}

#[test]
fn a_deployment_view_selects_nodes_and_instances() {
    let mut ui = shop(false);
    ui.tap("view.production");
    // The same name as an element's means nothing here...
    assert!(ui.tap("node.shop.db").details.is_none());
    // ...and an instance says what it is an instance of.
    let screen = ui.tap("node.prod.us.replica");
    assert_eq!(screen.selected, "node.prod.us.replica");
    let details = screen.details.expect("details");
    assert_eq!(details.title, "Read replica");
    assert_eq!(details.subtitle, "database · prod.us.replica · instance of shop.db");
    assert_eq!(said(&details.description), "A copy to read from, a moment behind");
    assert!(details.actions.is_empty());
    let titles: Vec<_> = details.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Used by"]);
    // What the deployment says, then what the model does, between instances.
    let rows = &details.sections[0].rows;
    assert_eq!(texts(rows), ["← Primary database", "← API", "← API", "← API"]);
    assert_eq!((rows[0].detail.as_str(), rows[0].id.as_str()), ("replicates to", "node.prod.eu.primary"));
    assert_eq!(rows[1].hint, "prod.us.k8s.api");

    let node = ui.tap("node.prod.eu.k8s").details.expect("details");
    assert_eq!((node.subtitle.as_str(), node.technology.as_str()), ("cluster · prod.eu.k8s", "Kubernetes"));
    assert_eq!(texts(&node.sections.last().unwrap().rows), ["API", "Fulfilment"]);

    let line = ui.tap("edge.prod.eu.primary->prod.us.replica").details.expect("details");
    assert_eq!(
        (line.title.as_str(), line.subtitle.as_str()),
        ("Primary database → Read replica", "1 relationship")
    );
    assert_eq!(texts(&line.sections[0].rows), ["replicates to"]);

    // Back among the elements, a node is nothing.
    assert_eq!(ui.tap("view.shop").selected, "");
    assert!(ui.tap("node.prod.eu.k8s").details.is_none());
}

#[test]
fn the_frame_of_a_group_is_not_faded_over_what_is_in_it() {
    let source = "specification { element box }
        model { a = box; b = box; c = box; a -> b }
        views { view index { group 'Pair' { include a; group { include b } }; include c } }";
    let mut ui = C4Ui::new(vec![Source { name: "m.c4".into(), text: source.into() }], false);
    let diagram = ui.screen().diagram.expect("a diagram");
    let frames: Vec<_> =
        diagram.nodes.iter().filter(|n| n.group).map(|n| (n.id.as_str(), n.title.as_str())).collect();
    assert_eq!(frames, [("@group1", "Pair"), ("@group2", "")]);
    // Selecting what is in a frame keeps the frames around it.
    let mut related = ui.tap("node.b").related;
    related.sort();
    assert_eq!(related, ["edge.a->b", "node.@group1", "node.@group2", "node.a", "node.b"]);
    let mut related = ui.tap("edge.a->b").related;
    related.sort();
    assert_eq!(related, ["edge.a->b", "node.@group1", "node.@group2", "node.a", "node.b"]);
    assert_eq!(ui.tap("node.c").related, ["node.c"]);
    // A frame is not an element: there is nothing to select.
    ui.tap("canvas");
    let screen = ui.tap("node.@group1");
    assert!(screen.selected.is_empty() && screen.details.is_none());
}

#[test]
fn a_line_opens_the_view_its_relationship_names() {
    let mut ui = shop(false);
    // What the shop does with the payment provider is a view of its own.
    let screen = ui.tap("edge.shop->payments");
    let details = screen.details.expect("details");
    assert_eq!(texts(&details.actions), ["Open “Placing an order”"]);
    assert_eq!(details.actions[0].id, "open.shop->payments");
    let diagram = ui.diagram().expect("a diagram");
    let line = diagram.edges.iter().find(|e| e.id == "shop->payments").unwrap();
    assert_eq!(line.navigate_to.as_deref(), Some("checkout"));
    let screen = ui.tap("open.shop->payments");
    assert_eq!(screen.view, "checkout");
    assert_eq!(screen.back.expect("a way back").hint, "Back to Landscape");
    // There, the step that is that relationship goes nowhere: it is here.
    let details = ui.tap("edge.shop.api.orders->payments#4").details.expect("details");
    assert!(details.actions.is_empty());
    assert_eq!(ui.tap("open.shop.api.orders->payments#4").view, "checkout");
    // A line that names no view opens nothing.
    ui.tap("back");
    assert!(ui.tap("edge.customer->shop").details.expect("details").actions.is_empty());
    assert_eq!(ui.tap("open.customer->shop").view, "index");
}

#[test]
fn a_description_in_markdown_is_read_for_the_panel_and_the_box() {
    let source = "
specification { element system }
model {
  shop = system 'Shop' {
    description '''
      ## What it is

      Sells **things**, paid for at [[bank]].
      See [[view:money|where the money goes]].
    '''
  }
  bank = system 'Bank' '**Not** Markdown'
  shop -> bank
}
views {
  view index { include * }
  view money of bank { include * }
}
";
    let mut ui = C4Ui::new(vec![Source { name: "a.c4".into(), text: source.into() }], false);
    let screen = ui.tap("node.shop");
    assert_eq!(screen.problems, []);
    // The box says it in words alone, the names by their titles.
    let diagram = screen.diagram.expect("a diagram");
    let words = |id: &str| {
        let node = diagram.nodes.iter().find(|n| n.id == id).expect("a box");
        let said = node.labels.iter().filter(|l| l.role == c4_layout::TextRole::Description);
        said.map(|l| l.text.as_str()).collect::<Vec<_>>().join(" / ")
    };
    assert_eq!(words("shop"), "What it is / Sells things, paid for at Bank. See / where the money goes.");
    assert_eq!(words("bank"), "**Not** Markdown");
    // The panel has it as it is meant.
    let description = screen.details.expect("details").description;
    let [Block::Heading { level: 2, .. }, Block::Paragraph { spans }] = description.as_slice() else {
        panic!("{description:?}")
    };
    assert_eq!(spans[1], Span::Strong { spans: vec![Span::Text { text: "things".into() }] });
    let taps: Vec<&Item> =
        spans.iter().filter_map(|s| if let Span::Tap { item } = s { Some(item) } else { None }).collect();
    assert_eq!(
        taps.iter().map(|item| (item.id.as_str(), item.text.as_str())).collect::<Vec<_>>(),
        [("node.bank", "Bank"), ("view.money", "where the money goes")]
    );
    // A name tapped is that element's panel, then that view.
    let details = ui.tap("node.bank").details.expect("details");
    assert_eq!((details.title.as_str(), said(&details.description).as_str()), ("Bank", "**Not** Markdown"));
    assert_eq!(ui.tap("view.money").view, "money");
}

#[test]
fn selecting_a_line_shows_its_description_and_any_step_notes() {
    let source = "specification { element box }
        model { a = box; b = box; a -> b 'calls' }
        views {
            view index { include a -> b with { description 'In this view' } }
            dynamic view flow { a -> b { description 'Technical' notes 'For the reader' } }
        }";
    let mut ui = C4Ui::new(vec![Source { name: "m.c4".into(), text: source.into() }], false);
    let details = ui.tap("edge.a->b").details.unwrap();
    assert_eq!(said(&details.description), "In this view");
    let diagram = ui.tap("view.flow").diagram.unwrap();
    let edge = &diagram.edges[0];
    assert_eq!((edge.description.as_str(), edge.notes.as_str()), ("Technical", "For the reader"));
    let details = ui.tap("edge.a->b#1").details.unwrap();
    assert_eq!(said(&details.description[..2]), "calls\nTechnical");
    assert!(
        matches!(&details.description[2], Block::Heading { spans, .. } if spans == &[Span::Text { text: "Notes".into() }])
    );
    assert_eq!(said(&details.description[3..]), "For the reader");
}

#[test]
fn selecting_a_parallel_line_shows_only_its_own_relationship() {
    let source = "specification { element box }
            model {
                a = box { x = box; y = box }
                b = box
                a.x -> b 'save' { description 'First'; link https://example.com/one }
                a.y -> b 'send' { description 'Second'; link https://example.com/two }
            }
            views { view index { include a -> b with { multiple true } } }";
    let mut ui = C4Ui::new(vec![Source { name: "m.c4".into(), text: source.into() }], false);
    for (id, description, url) in [
        ("edge.a->b#save@a.x:b", "First", "https://example.com/one"),
        ("edge.a->b#send@a.y:b", "Second", "https://example.com/two"),
    ] {
        let details = ui.tap(id).details.unwrap();
        assert_eq!(said(&details.description), description);
        assert_eq!(details.sections[0].rows.len(), 1);
        assert_eq!(details.links.len(), 1);
        assert_eq!(details.links[0].url, url);
    }
}

#[test]
fn selecting_a_box_or_line_shows_its_view_notes_and_exact_deployment_ends() {
    let source = "specification { element box deploymentNode vm }
        model { a = box { sub = box } b = box }
        deployment { vm prod { x = instanceOf a y = instanceOf b x.sub -> y 'calls' } }
        views { deployment view live {
            include prod.x with { notes '''**Box**''' }
            include prod.x -> prod.y with { description 'Details' notes 'Line' }
        } }";
    let mut ui = C4Ui::new(vec![Source { name: "m.c4".into(), text: source.into() }], false);
    ui.tap("view.live");
    let details = ui.tap("node.prod.x").details.unwrap();
    assert!(matches!(&details.description[0], Block::Heading { .. }));
    let Block::Paragraph { spans } = &details.description[1] else { panic!() };
    assert_eq!(spans, &[Span::Strong { spans: vec![Span::Text { text: "Box".into() }] }]);
    let details = ui.tap("edge.prod.x->prod.y").details.unwrap();
    assert_eq!(said(&details.description[..1]), "Details");
    assert!(matches!(&details.description[1], Block::Heading { .. }));
    assert_eq!(said(&details.description[2..]), "Line");
    assert_eq!(details.sections[0].rows[0].detail, "prod.x.sub → prod.y");
}
