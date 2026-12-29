use super::*;
use crate::{Source, load};

fn model(text: &str) -> Model {
    let ws = load(&[Source { name: "m.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    ws.model
}

const SPEC: &str = "specification { element box; element person { style { shape person } } }";

/// What differs, in words, by id.
fn said(differences: &BTreeMap<String, Difference>) -> Vec<(String, String)> {
    differences.iter().map(|(id, d)| (id.clone(), d.words())).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn the_same_view_twice_differs_in_nothing() {
    let text =
        format!("{SPEC} model {{ a = box; b = box; a -> b 'calls' }} views {{ view index {{ include * }} }}");
    let compared = model(&text).compare_view(&model(&text), "index").unwrap();
    assert_eq!(compared.count(), 0);
    assert_eq!(compared.view.nodes.len(), 2);
    // A view only one of them has is not compared.
    let other = model(&format!("{SPEC} model {{ a = box }} views {{ view other {{ include * }} }}"));
    assert!(model(&text).compare_view(&other, "other").is_none());
    assert!(other.compare_view(&model(&text), "other").is_none());
    // The generated landscape can be compared to an authored index.
    assert!(model(&text).compare_view(&other, "index").is_some());
}

#[test]
fn boxes_and_lines_are_added_changed_and_removed() {
    let before = model(&format!(
        "{SPEC} model {{
            user = person 'User'
            api = box 'API' 'One front door' 'Rust'
            old = box 'Catalogue'
            db = box 'Database'
            user -> api 'uses'
            api -> old 'asks'
            api -> db 'reads'
        }} views {{ view index {{ include * }} }}"
    ));
    let now = model(&format!(
        "{SPEC} model {{
            user = person 'User'
            api = box 'Gateway' 'One front door' 'Go' {{ #edge }}
            orders = box 'Orders'
            db = box 'Database' {{ style {{ shape cylinder }} }}
            user -> api 'uses'
            api -> orders 'asks'
            api -> db 'reads and writes' {{ technology 'SQL' }}
        }} specification {{ tag edge }} views {{ view index {{ include * }} }}"
    ));
    let compared = now.compare_view(&before, "index").unwrap();
    assert_eq!(
        said(&compared.nodes),
        pairs(&[
            ("api", "changed: title, technology, tags"),
            ("db", "changed: look"),
            ("old", "removed"),
            ("orders", "added"),
        ])
    );
    assert_eq!(
        said(&compared.edges),
        pairs(&[
            ("api->db", "changed: label, technology"),
            ("api->old", "removed"),
            ("api->orders", "added")
        ])
    );
    assert_eq!(compared.count(), 7);
    assert!(compared.gone_steps.is_empty());
    // What is gone is put back, after what is there, to be drawn.
    let ids: Vec<&str> = compared.view.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["user", "api", "orders", "db", "old"]);
    let gone = compared.view.edges.last().unwrap();
    assert_eq!((gone.id.as_str(), gone.label.as_str()), ("api->old", "asks"));
    // It stood for a relationship of the model that was.
    assert!(gone.relations.is_empty());
    // The other way round, what was added is what is removed.
    let back = before.compare_view(&now, "index").unwrap();
    assert_eq!(back.nodes["orders"].delta, Delta::Removed);
    assert_eq!(back.nodes["old"].delta, Delta::Added);
}

#[test]
fn what_is_gone_is_put_back_inside_what_it_was_inside() {
    let before = model(&format!(
        "{SPEC} model {{
            shop = box 'Shop' {{ web = box; api = box; web -> api }}
            bank = box 'Bank' {{ ledger = box }}
            shop.api -> bank.ledger
        }} views {{ view index {{ include *, shop.*, bank.* }} }}"
    ));
    let now = model(&format!(
        "{SPEC} model {{ shop = box 'Shop' {{ web = box }} }} views {{ view index {{ include *, shop.* }} }}"
    ));
    let compared = now.compare_view(&before, "index").unwrap();
    let inside: Vec<_> =
        compared.view.nodes.iter().map(|n| (n.id.as_str(), n.parent.as_deref(), n.group)).collect();
    assert_eq!(
        inside,
        [
            ("shop", None, true),
            ("shop.web", Some("shop"), false),
            ("shop.api", Some("shop"), false),
            ("bank", None, true),
            ("bank.ledger", Some("bank"), false),
        ]
    );
    assert_eq!(
        said(&compared.nodes),
        pairs(&[("bank", "removed"), ("bank.ledger", "removed"), ("shop.api", "removed")])
    );
    // Lines between what is put back are put back with it.
    assert_eq!(
        said(&compared.edges),
        pairs(&[("shop.api->bank.ledger", "removed"), ("shop.web->shop.api", "removed")])
    );

    // A box that had something inside it, and has nothing drawn in it now,
    // is drawn around what is gone.
    let emptied =
        model(&format!("{SPEC} model {{ shop = box 'Shop' }} views {{ view index {{ include * }} }}"));
    let was = model(&format!(
        "{SPEC} model {{ shop = box 'Shop' {{ web = box }} }} views {{ view index {{ include *, shop.* }} }}"
    ));
    let compared = emptied.compare_view(&was, "index").unwrap();
    assert!(compared.view.nodes[0].group);
    assert_eq!(said(&compared.nodes), pairs(&[("shop.web", "removed")]));

    // A box moved from one thing into another says so; the frame of a
    // view's `group` is not something it is inside.
    let moved = model(&format!(
        "{SPEC} model {{ a = box {{ x = box }}; b = box }} views {{ view index {{ include *, a.* }} }}"
    ));
    let framed = model(&format!(
        "{SPEC} model {{ a = box {{ x = box }}; b = box }}
         views {{ view index {{ group 'Ours' {{ include a, a.* }}; include b }} }}"
    ));
    assert_eq!(framed.compare_view(&moved, "index").unwrap().count(), 0);
    let elsewhere = model(&format!(
        "{SPEC} model {{ a = box; b = box {{ x = box }} }} views {{ view index {{ include *, b.* }} }}"
    ));
    let compared = elsewhere.compare_view(&moved, "index").unwrap();
    assert_eq!(said(&compared.nodes), pairs(&[("a.x", "removed"), ("b.x", "added")]));
}

#[test]
fn a_step_is_the_same_step_by_what_it_says() {
    let flow = |steps: &str| {
        model(&format!(
            "{SPEC} model {{ a = box 'App'; b = box 'API'; c = box 'Store' }}
             views {{ dynamic view flow {{ {steps} }} }}"
        ))
    };
    let before = flow("a -> b 'asks'; b -> c 'reads'; b -> a 'answers'");
    // One put in front, one taken out, one said otherwise.
    let now = flow("a -> b 'logs in'; a -> b 'asks'; b -> a 'answers' { technology 'JSON' }");
    let compared = now.compare_view(&before, "flow").unwrap();
    assert_eq!(said(&compared.edges), pairs(&[("a->b#1", "added"), ("b->a#3", "changed: technology")]));
    assert_eq!(compared.gone_steps, ["API → Store: reads"]);
    // Whoever no longer takes part is still put back, to be seen.
    assert_eq!(said(&compared.nodes), pairs(&[("c", "removed")]));
    assert_eq!(compared.view.edges.len(), 3);
    assert_eq!(compared.count(), 4);
    // The same steps in another order are the same steps.
    let shuffled = flow("b -> a 'answers'; a -> b 'asks'; b -> c 'reads'");
    assert_eq!(shuffled.compare_view(&before, "flow").unwrap().count(), 0);
}

#[test]
fn sharing_an_arrow_preserves_both_line_ids_and_changes() {
    let source = "specification { deploymentNode host }
        deployment { host a; host b; a -> b 'sync'; b -> a 'sync' }
        views { deployment view index { include * } }";
    let now = model(source).compute_view("index").unwrap();
    assert_eq!(now.edges.len(), 1);
    let mut separate = now.clone();
    separate.edges = now.edges[0].directions().to_vec();
    assert_eq!(separate.edges.len(), 2);
    assert_eq!(compare(&separate, &now).count(), 0);
    assert_eq!(compare(&now, &separate).count(), 0);
    let before = model(&source.replace("b -> a 'sync'", "b -> a 'ack'")).compute_view("index").unwrap();
    let changed = compare(&before, &now);
    assert_eq!(said(&changed.edges), pairs(&[("b->a", "changed: label")]));
    assert!(changed.view.edges.iter().any(|e| e.id == "b->a"));
}

#[test]
fn a_step_description_and_its_notes_change_independently() {
    let source = format!(
        "{SPEC} model {{ a = box; b = box }} views {{
        dynamic view flow {{
            a -> b 'one' {{ description 'original' notes 'keep' }}
            a -> b 'two' {{ description 'keep' notes 'original' }}
        }}
    }}"
    );
    let now = model(&source.replace("original", "new"));
    let compared = now.compare_view(&model(&source), "flow").unwrap();
    assert_eq!(
        said(&compared.edges),
        pairs(&[("a->b#1", "changed: description"), ("a->b#2", "changed: notes")])
    );
}

#[test]
fn inserting_or_removing_a_split_line_only_changes_that_line() {
    let source = format!(
        "{SPEC} model {{
        web = box; api = box
        web -> api 'calls'
        web -> api 'polls'
        web -> api 'streams'
    }} views {{ view index {{ include web -> api with {{ multiple true }} }} }}"
    );
    let before = model(&source);
    let after = model(&source.replace("'calls'", "'calls'; web -> api 'pings'"));
    let added = after.compare_view(&before, "index").unwrap();
    assert_eq!(said(&added.edges), pairs(&[("web->api#pings", "added")]));
    let removed = before.compare_view(&after, "index").unwrap();
    assert_eq!(said(&removed.edges), pairs(&[("web->api#pings", "removed")]));
}

#[test]
fn view_notes_and_deployment_endpoints_are_compared() {
    let source = "specification { element box deploymentNode vm }
        model { a = box { x = box y = box } b = box a -> b }
        deployment { vm prod { first = instanceOf a second = instanceOf b first.x -> second } }
        views {
            view index { include a with { notes 'Old' } include a -> b with { notes 'Old' } }
            deployment view live { include prod.** }
        }";
    let before = model(source);
    let now = model(&source.replace("Old", "New").replace("first.x", "first.y"));
    let diff = now.compare_view(&before, "index").unwrap();
    assert_eq!(said(&diff.nodes), pairs(&[("a", "changed: notes")]));
    assert_eq!(said(&diff.edges), pairs(&[("a->b", "changed: notes")]));
    let live = now.compare_view(&before, "live").unwrap();
    assert_eq!(said(&live.edges), pairs(&[("prod.first->prod.second", "changed: endpoints")]));
}
