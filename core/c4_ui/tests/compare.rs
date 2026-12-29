use super::*;
use crate::Details;

const BEFORE: &str = "specification { element box }
    model {
        app = box 'App'
        api = box 'API' { orders = box 'Orders' }
        old = box 'Catalogue'
        app -> api 'asks'
        api -> old 'reads'
    }
    views {
        view index { title 'Landscape'; include * }
        view inside of api { title 'Inside the API'; include * }
        view dropped { title 'Dropped'; include app }
    }";

const NOW: &str = "specification { element box }
    model {
        app = box 'App'
        api = box 'Gateway' { orders = box 'Orders' }
        store = box 'Store'
        app -> api 'asks'
        api -> store 'writes'
    }
    views {
        view index { title 'Landscape'; include * }
        view inside of api { title 'Inside the API'; include * }
        view fresh { title 'Fresh'; include app }
    }";

fn sources(text: &str) -> Vec<Source> {
    vec![Source { name: "m.c4".into(), text: text.into() }]
}

/// A review of the design as it was accepted, then changed.
fn changed() -> C4Ui {
    let mut ui = C4Ui::new(sources(BEFORE), false);
    ui.set_review("");
    ui.set_baseline(sources(BEFORE));
    ui.set_sources(sources(NOW), false);
    ui
}

/// How each box and line of the diagram showing is marked.
fn marks(screen: &Screen) -> Vec<(String, Option<Delta>)> {
    let diagram = screen.diagram.as_ref().unwrap();
    let nodes = diagram.nodes.iter().map(|n| (n.id.clone(), n.mark.as_ref().map(|m| m.delta)));
    let edges = diagram.edges.iter().map(|e| (e.id.clone(), e.mark.as_ref().map(|m| m.delta)));
    nodes.chain(edges).collect()
}

fn rows<'a>(panel: &'a Details, section: &str) -> Vec<(&'a str, &'a str, &'a str)> {
    let section = panel.sections.iter().find(|s| s.title == section);
    let rows = section.into_iter().flat_map(|s| &s.rows);
    rows.map(|r| (r.id.as_str(), r.text.as_str(), r.detail.as_str())).collect()
}

#[test]
fn nothing_is_compared_until_there_is_something_to_compare_with() {
    let mut ui = C4Ui::new(sources(NOW), false);
    let screen = ui.set_review("");
    assert!(screen.changes.is_none() && screen.accept.is_none());
    assert!(screen.views.iter().all(|v| v.detail.is_empty()));
    ui.tap("accept");
    // Nor is there anything that differs to list.
    assert!(ui.tap("changes").details.is_none());
    ui.tap("marks");
    assert!(ui.take_changes().is_empty());

    // The design as it was accepted: nothing differs, nothing to accept.
    let screen = ui.set_baseline(sources(NOW));
    assert!(screen.changes.is_none());
    let accept = screen.accept.clone().unwrap();
    assert_eq!((accept.id.as_str(), accept.text.as_str(), accept.enabled), ("accept", "Accept", false));
    assert_eq!(accept.hint, "Nothing differs from the design you last accepted");
    assert!(marks(&screen).iter().all(|(_, mark)| mark.is_none()));
    ui.tap("accept");
    assert!(ui.take_changes().is_empty());
}

#[test]
fn what_differs_is_marked_and_listed() {
    let mut ui = changed();
    let screen = ui.screen();
    let mark = |id: &str, delta| (id.to_string(), Some(delta));
    assert_eq!(
        marks(&screen),
        [
            ("app".to_string(), None),
            mark("api", Delta::Changed),
            mark("store", Delta::Added),
            mark("old", Delta::Removed),
            ("app->api".to_string(), None),
            mark("api->store", Delta::Added),
            mark("api->old", Delta::Removed),
        ]
    );
    let changes = screen.changes.clone().unwrap();
    assert_eq!(
        (changes.id.as_str(), changes.text.as_str(), changes.detail.as_str(), changes.selected),
        ("changes", "Changes", "5", false)
    );
    assert_eq!(changes.hint, "What differs from the design you last accepted, in this view");
    let accept = screen.accept.clone().unwrap();
    assert!(accept.enabled);
    assert_eq!(
        accept.hint,
        "Accept the design as it stands, with what differs in 4 views: what changes after is shown against it"
    );
    // Each view says in the list whether it differs.
    let views: Vec<_> = screen.views.iter().map(|v| (v.text.as_str(), v.detail.as_str())).collect();
    assert_eq!(views, [("Landscape", "changed"), ("Inside the API", "changed"), ("Fresh", "new")]);

    // The panel about the view lists it; what is still there is to tap.
    let panel = ui.tap("review").details.unwrap();
    assert_eq!(
        rows(&panel, "Changed since accepted"),
        [
            ("node.api", "Gateway", "changed: title"),
            ("", "Catalogue", "removed"),
            ("node.store", "Store", "added"),
            ("", "Gateway → Catalogue", "removed"),
            ("edge.api->store", "Gateway → Store", "added"),
        ]
    );
    assert_eq!(rows(&panel, "Views removed since"), [("", "Dropped", "removed")]);
    // A view that is new says so, and marks nothing in itself.
    let screen = ui.tap("view.fresh");
    assert!(marks(&screen).iter().all(|(_, mark)| mark.is_none()));
    assert_eq!(screen.changes.as_ref().unwrap().detail, "new");
    assert_eq!(rows(screen.details.as_ref().unwrap(), "Changed since accepted"), [("", "This view", "new")]);
}

#[test]
fn what_is_gone_is_shown_and_not_touched() {
    let mut ui = changed();
    // Neither the box that is gone nor its line can be selected.
    assert_eq!(ui.tap("node.old").selected, "");
    assert_eq!(ui.tap("edge.api->old").selected, "");
    assert_eq!(ui.tap("edge.api->store").selected, "edge.api->store");

    // A thread on what is gone has nowhere to be, though it is drawn.
    let mut ui = C4Ui::new(sources(BEFORE), false);
    ui.set_review("");
    ui.set_baseline(sources(BEFORE));
    ui.tap("node.old");
    ui.say("comment", "Do we need this?");
    assert_eq!(ui.screen().pins.len(), 1);
    let screen = ui.set_sources(sources(NOW), false);
    assert!(screen.pins.is_empty());
    assert!(screen.diagram.as_ref().unwrap().nodes.iter().any(|n| n.id == "old"));
    // What was selected is gone; the thread is with the view.
    assert_eq!(screen.selected, "");
    assert_eq!(
        ui.tap("review").details.unwrap().discussion.unwrap().threads[0].title,
        "#1 · was on “Catalogue” in “Landscape”"
    );

    // Something selected from a list and not drawn here is not something
    // to comment on from here.
    let mut ui = changed();
    ui.tap("view.fresh");
    assert!(ui.tap("node.app").details.unwrap().discussion.is_some());
    let panel = ui.tap("node.api").details.unwrap();
    assert_eq!(panel.title, "Gateway");
    assert!(panel.discussion.is_none());
    ui.say("comment", "Lost");
    assert!(ui.take_changes().is_empty());
}

#[test]
fn what_differs_is_listed_from_its_button_and_can_be_hidden() {
    let mut ui = changed();
    // The button opens the panel about the view, which lists it.
    let screen = ui.tap("changes");
    assert_eq!(screen.selected, "review");
    assert!(screen.changes.as_ref().unwrap().selected);
    let panel = screen.details.unwrap();
    assert_eq!(rows(&panel, "Changed since accepted").len(), 5);
    let hide = &panel.actions[0];
    assert_eq!((hide.id.as_str(), hide.text.as_str()), ("marks", "Hide the marks"));
    assert_eq!(hide.hint, "Show the diagram as it is, with nothing marked");

    // The view as it is: nothing marked, and what is gone not put back.
    let screen = ui.tap("marks");
    assert_eq!(marks(&screen).len(), 5);
    assert!(marks(&screen).iter().all(|(_, mark)| mark.is_none()));
    // Still said in words, and the marks can be had back.
    assert_eq!(screen.views[0].detail, "changed");
    let panel = screen.details.unwrap();
    assert_eq!(rows(&panel, "Changed since accepted").len(), 5);
    assert_eq!(panel.actions[0].text, "Show the marks");
    assert_eq!(marks(&ui.tap("marks")).len(), 7);
    // Again closes it.
    let screen = ui.tap("changes");
    assert!(screen.details.is_none() && !screen.changes.unwrap().selected);

    // Hidden, then accepted: what differs next is marked again.
    ui.tap("marks");
    ui.tap("accept");
    let screen = ui.set_sources(sources(&NOW.replace("'Store'", "'Warehouse'")), false);
    assert_eq!(marks(&screen).iter().filter(|(_, mark)| mark.is_some()).count(), 1);
    assert_eq!(ui.tap("changes").details.unwrap().actions[0].text, "Hide the marks");
}

#[test]
fn what_differs_is_listed_where_no_review_is_kept() {
    let mut ui = C4Ui::new(sources(BEFORE), false);
    ui.set_baseline(sources(BEFORE));
    // Nothing differs: nothing to open.
    assert!(ui.tap("changes").details.is_none());
    let flow = |steps: &str| sources(&format!("{BEFORE} views {{ dynamic view flow {{ {steps} }} }}"));
    let mut ui = C4Ui::new(flow("app -> api 'asks'; api -> old 'reads'"), false);
    ui.set_baseline(flow("app -> api 'asks'; api -> old 'reads'"));
    ui.set_sources(flow("app -> api 'asks'"), false);
    ui.tap("view.flow");
    let screen = ui.tap("changes");
    assert!(screen.review.is_none() && screen.accept.is_none());
    let panel = screen.details.unwrap();
    assert_eq!((panel.title.as_str(), panel.subtitle.as_str()), ("flow", "view · flow"));
    // No comments are kept here; what differs is all there is to say,
    // the step that is gone and drawn nowhere included.
    assert!(panel.discussion.is_none());
    assert_eq!(
        rows(&panel, "Changed since accepted"),
        [("", "Catalogue", "removed"), ("", "API → Catalogue: reads", "removed")]
    );
    assert_eq!(panel.actions[0].id, "marks");
    // Accepted elsewhere, nothing differs and the panel has nothing to be about.
    let screen = ui.set_baseline(flow("app -> api 'asks'"));
    assert!(screen.details.is_none() && screen.changes.is_none());
}

#[test]
fn accepting_makes_the_design_as_it_stands_the_one_to_compare_with() {
    let mut ui = changed();
    let screen = ui.tap("accept");
    assert!(marks(&screen).iter().all(|(_, mark)| mark.is_none()));
    assert_eq!(marks(&screen).len(), 5);
    assert!(screen.changes.is_none());
    assert!(!screen.accept.unwrap().enabled);
    assert!(screen.views.iter().all(|v| v.detail.is_empty()));
    // Told as the design that was showing: the one accepted.
    assert_eq!(ui.take_changes(), [Change::Accept { design: c4_review::fingerprint(&sources(NOW)) }]);

    // What changes after is shown against it.
    let screen = ui.set_sources(sources(&NOW.replace("'Store'", "'Warehouse'")), false);
    assert_eq!(
        marks(&screen).into_iter().filter(|(_, mark)| mark.is_some()).collect::<Vec<_>>(),
        [("store".to_string(), Some(Delta::Changed))]
    );
    // Whoever keeps what was accepted says so too, and it is the same.
    let screen = ui.set_baseline(sources(NOW));
    assert_eq!(screen.changes.unwrap().detail, "1");
}

#[test]
fn the_screen_crosses_as_json_with_what_differs() {
    let ui = changed();
    let screen = serde_json::to_value(ui.screen()).unwrap();
    assert_eq!(screen["changes"]["detail"], "5");
    assert_eq!(screen["accept"]["enabled"], true);
    assert_eq!(screen["views"][2]["detail"], "new");
}

const PROPOSALS: &str = "
    diff plan 'Move to queue' {
        remove { app -> api 'asks' }
        add { queue = box; app -> queue; queue -> api }
        views { dynamic view send { app -> queue 'Send' } }
    }
    diff retire { remove { old } }";

#[test]
fn a_proposal_can_be_previewed_without_a_review_and_survives_a_reload() {
    let text = format!("{BEFORE}{PROPOSALS}");
    let mut ui = C4Ui::new(sources(&text), true);
    assert!(ui.screen().changes.is_none());
    let screen = ui.tap("diff.plan");
    let options = &screen.proposals.as_ref().unwrap().rows;
    assert!(options[1].selected && options[1].text == "Move to queue");
    assert_eq!(screen.changes.as_ref().unwrap().detail, "4");
    assert!(marks(&screen).contains(&("app->api".into(), Some(Delta::Removed))));
    assert!(marks(&screen).contains(&("queue".into(), Some(Delta::Added))));
    let panel = ui.tap("changes").details.unwrap();
    assert_eq!(rows(&panel, "Proposed changes").len(), 4);
    let clean = ui.tap("marks");
    assert!(marks(&clean).iter().all(|(id, m)| id != "app->api" && m.is_none()));
    ui.tap("marks");
    let added = ui.tap("view.send");
    assert_eq!(added.view, "send");
    assert_eq!(marks(&added).len(), 3);
    assert!(marks(&added).iter().all(|(_, m)| *m == Some(Delta::Added)));
    assert_eq!(ui.set_source(0, &format!("{text}\n")).view, "send");
    let other = ui.tap("diff.retire");
    assert_eq!(other.view, "index");
    assert!(marks(&other).contains(&("old".into(), Some(Delta::Removed))));
    assert!(!ui.view_ids().contains(&"send".to_string()));
    let base = ui.set_source(0, BEFORE);
    assert!(base.changes.is_none() && base.proposals.is_none());
    assert!(marks(&base).iter().all(|(_, m)| m.is_none()));
}

#[test]
fn preview_never_accepts_a_proposal_or_overwrites_a_live_baseline() {
    let mut ui = C4Ui::new(sources(&format!("{BEFORE}{PROPOSALS}")), false);
    ui.set_review("");
    ui.set_baseline(sources(BEFORE));
    let preview = ui.tap("diff.plan");
    assert!(preview.accept.is_none());
    ui.tap("accept");
    assert!(ui.take_changes().is_empty());
    assert_eq!(marks(&ui.set_baseline(sources(NOW))), marks(&preview));
    let current = ui.tap("base");
    assert!(current.accept.unwrap().enabled);
    assert_eq!(current.changes.unwrap().detail, "5");
}
