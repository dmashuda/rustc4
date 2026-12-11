use super::*;
use c4_model::Source;

const BEFORE: &str = "specification { element box }
    model {
        app = box 'App'
        api = box 'API'
        old = box 'Catalogue'
        app -> api 'asks'
        api -> old 'reads'
    }
    views {
        view index { title 'Landscape'; group 'Ours' { include app, api }; include old }
        view other { title 'Another'; include app }
        dynamic view flow { title 'A flow'; app -> api 'asks'; api -> app 'answers' }
    }";

fn sources(text: &str) -> Vec<Source> {
    vec![Source { name: "m.c4".into(), text: text.into() }]
}

fn ui() -> C4Ui {
    C4Ui::new(sources(BEFORE), false)
}

fn spot(ui: &C4Ui, id: &str) -> (String, String, String) {
    let spot = ui.spot(id).unwrap();
    (spot.anchor, spot.label, spot.detail)
}

fn said(anchor: &str, label: &str, detail: &str) -> (String, String, String) {
    (anchor.to_string(), label.to_string(), detail.to_string())
}

#[test]
fn a_tap_names_a_place_to_comment() {
    let mut ui = ui();
    assert_eq!(
        spot(&ui, "node.api"),
        said("index/node.api", "API · Landscape", "The box api, as view index shows it. Written at m.c4:4.")
    );
    assert_eq!(
        spot(&ui, "edge.api->old"),
        said("index/edge.api->old", "API → Catalogue · Landscape", "The line api->old in view index.")
    );
    // Anywhere else is the view as a whole: the canvas, the frame of a
    // group, something the view does not draw, anything unknown.
    let whole = said("index/view", "Landscape (the whole view)", "View index as a whole.");
    let frame = ui.screen().diagram.unwrap().nodes.iter().find(|n| n.kind.is_empty()).map(|n| n.id.clone());
    for id in ["canvas", "node.nope", "edge.app->old", "legend", ""] {
        assert_eq!(spot(&ui, id), whole, "{id}");
    }
    if let Some(frame) = frame {
        assert_eq!(spot(&ui, &format!("node.{frame}")), whole);
    }
    // The same box in another view is another place; a step is a step.
    ui.tap("view.other");
    assert_eq!(spot(&ui, "node.app").0, "other/node.app");
    ui.tap("view.flow");
    assert_eq!(
        spot(&ui, "edge.api->app#2"),
        said("flow/edge.api->app#2", "API → App · A flow", "The step api->app#2 in view flow.")
    );
    // With no view showing there is nowhere to comment.
    assert!(C4Ui::new(sources("model {}"), false).spot("canvas").is_none());
}

#[test]
fn a_name_says_where_its_pin_belongs() {
    let mut ui = ui();
    let diagram = ui.screen().diagram.unwrap();
    let node = diagram.nodes.iter().find(|n| n.id == "api").unwrap();
    let edge = diagram.edges.iter().find(|e| e.id == "api->old").unwrap();
    assert_eq!(ui.place("index/node.api"), Some(Point { x: node.x + node.width, y: node.y }));
    assert_eq!(ui.place("index/edge.api->old"), Some(edge.middle()));
    assert_eq!(ui.place("index/view"), Some(Point { x: 0.0, y: 0.0 }));
    // In another view, on nothing drawn, or not a name of these: nowhere.
    for nowhere in ["other/node.app", "index/node.nope", "nope/view", "html > body", ""] {
        assert_eq!(ui.place(nowhere), None, "{nowhere}");
    }
    ui.tap("view.other");
    assert!(ui.place("other/node.app").is_some());
    assert_eq!(ui.place("index/node.api"), None);
}

#[test]
fn a_name_is_shown_by_going_to_what_it_is_on() {
    let mut ui = ui();
    let screen = ui.reveal("other/node.app");
    assert_eq!((screen.view.as_str(), screen.selected.as_str()), ("other", "node.app"));
    assert_eq!(screen.back.unwrap().id, "back");
    let screen = ui.reveal("index/edge.api->old");
    assert_eq!((screen.view.as_str(), screen.selected.as_str()), ("index", "edge.api->old"));
    // The view as a whole, or something no longer in it: the view alone.
    assert_eq!(ui.reveal("flow/view").selected, "");
    assert_eq!(ui.reveal("index/node.nope").selected, "");
    assert_eq!(ui.screen().view, "index");
    // What is no name, or names no view, changes nothing.
    ui.tap("node.api");
    for unknown in ["html > body", "nope/view", ""] {
        let screen = ui.reveal(unknown);
        assert_eq!((screen.view.as_str(), screen.selected.as_str()), ("index", "node.api"), "{unknown}");
    }
}

#[test]
fn what_is_gone_can_still_be_commented_on_while_it_is_drawn() {
    let now = BEFORE
        .replace("old = box 'Catalogue'", "")
        .replace("api -> old 'reads'", "")
        .replace("; include old", "");
    let mut ui = ui();
    ui.set_baseline(sources(BEFORE));
    let screen = ui.set_sources(sources(&now), false);
    // Compared without a review: marked, and nothing of a review offered.
    assert!(screen.review.is_none() && screen.send.is_none() && screen.accept.is_none());
    assert_eq!(screen.changes.as_ref().unwrap().detail, "2");
    assert_eq!(
        spot(&ui, "node.old"),
        said(
            "index/node.old",
            "Catalogue (removed) · Landscape",
            "The box old, as view index shows it. It has been removed since the design was last accepted."
        )
    );
    assert_eq!(spot(&ui, "edge.api->old").1, "API → Catalogue (removed) · Landscape");
    assert!(ui.place("index/node.old").is_some());
    // Shown by its view: there is nothing of it to select.
    assert_eq!(ui.reveal("index/node.old").selected, "");
    // With what differs hidden it is not drawn, and has no place.
    ui.tap("changes");
    assert_eq!(ui.place("index/node.old"), None);
    assert_eq!(spot(&ui, "node.old").0, "index/view");
    // Nobody keeps a review here, so there is nothing to accept.
    ui.tap("changes");
    ui.tap("accept");
    assert_eq!(ui.screen().changes.unwrap().detail, "2");
}

#[test]
fn a_spot_crosses_as_json() {
    let ui = ui();
    let spot = serde_json::to_value(ui.spot("node.api")).unwrap();
    assert_eq!(spot["anchor"], "index/node.api");
    assert_eq!(spot["label"], "API · Landscape");
    assert_eq!(
        serde_json::to_value(ui.place("index/view")).unwrap(),
        serde_json::json!({ "x": 0.0, "y": 0.0 })
    );
    assert_eq!(serde_json::to_value(ui.place("nope")).unwrap(), serde_json::Value::Null);
}
