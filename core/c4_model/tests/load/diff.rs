use crate::{Delta, Source, load};

fn source(name: &str, text: &str) -> Source {
    Source { name: name.into(), text: text.into() }
}

const BASE: &str = "specification { element service; relationship calls; tag next }
    model {
        shop = service 'Shop'
        mail = service 'Email'
        shop -> mail 'Sends receipt'
    }
    views { view checkout { include * } }";

#[test]
fn parts_across_files_share_one_proposal_and_never_change_the_base_or_a_sibling() {
    let ws = load(&[
        source("base.c4", BASE),
        source(
            "changes.c4",
            "diff asyncReceipts 'Queue receipts' {
            description: '''Send **later**'''
            remove { shop -> mail 'Sends receipt' }
            add { shop -> queue 'Publishes order' }
            views { dynamic view delivery { shop -> queue 'Send'; queue -> mail 'Deliver' } }
        }
        diff retire { remove { mail } }",
        ),
        source(
            "queue.c4",
            "diff asyncReceipts {
            add { queue = service 'Queue'; queue -> mail 'Delivers order' }
        }",
        ),
    ]);
    assert_eq!(ws.errors().count(), 0, "{:?}", ws.diagnostics);
    assert_eq!(ws.diffs["retire"].overlaps.len(), 1);
    assert_eq!(ws.diffs.len(), 2);
    let proposal = &ws.diffs["asyncReceipts"];
    assert_eq!(proposal.title, "Queue receipts");
    assert!(proposal.description.is_markdown());
    let after = &proposal.model;
    let change = after.compare_view(&ws.model, "checkout").unwrap();
    assert_eq!(change.count(), 4);
    assert_eq!(change.nodes["queue"].delta, Delta::Added);
    assert_eq!(change.edges["shop->mail"].delta, Delta::Removed);
    assert_eq!(change.edges["shop->queue"].delta, Delta::Added);
    assert_eq!(change.edges["queue->mail"].delta, Delta::Added);
    assert_eq!(after.compute_view("delivery").unwrap().edges.len(), 2);
    assert_eq!(ws.model.relations.len(), 1);
    assert_eq!(ws.model.elements.len(), 2);
    assert!(ws.model.view_def("delivery").is_none());
    let sibling = &ws.diffs["retire"].model;
    assert_eq!(sibling.elements.len(), 1);
    assert!(sibling.relations.is_empty());
    assert!(sibling.view_def("delivery").is_none());
}

#[test]
fn removing_a_subtree_preserves_the_other_indices_and_recomputes_deployments() {
    let ws = load(&[source(
        "remove.c4",
        "specification { element box; deploymentNode vm }
        model {
            old = box { db = box }
            app = box { api = box }
            store = box
            app.api -> old.db
            app -> store
        }
        deployment { host = vm { instanceOf app; instanceOf store } }
        views { view oldService of old { include * } }
        diff retire { remove { old } }
        diff disconnect { remove { app -> store } }",
    )]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let after = &ws.diffs["retire"].model;
    assert!(after.element("old.db").is_none());
    assert!(after.view_def("oldService").is_none());
    assert_eq!(after.element("app.api").unwrap().parent, Some(0));
    assert_eq!(after.elements[0].children, [1]);
    assert_eq!(after.relations.len(), 1);
    assert_eq!(after.elements[after.relations[0].target].fqn, "store");
    assert_eq!(after.deployment.element("host.store").unwrap().instance_of, Some(2));
    assert_eq!(after.deployment.relations.len(), 1);
    assert!(ws.diffs["disconnect"].model.deployment.relations.is_empty());
}

#[test]
fn exact_removal_includes_kind_title_and_direction_and_reversed_bidirectional_ends() {
    let ws = load(&[source(
        "match.c4",
        &format!(
            "{BASE}
        model {{
            shop -[calls]-> mail 'Sends receipt'
            shop <-> mail 'Sync'
            mail -> shop 'Sync'
        }}
        diff plan {{
            remove {{ shop -[calls]-> mail 'Sends receipt'; mail <-> shop 'Sync' }}
            add {{ extend shop {{ #next; metadata {{ team 'Sales' }}; link https://example.org }} }}
        }}"
        ),
    )]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let after = &ws.diffs["plan"].model;
    assert_eq!(after.relations.len(), 2);
    assert!(after.relations.iter().all(|r| r.kind.is_none() && !r.both));
    let compared = after.compare_view(&ws.model, "checkout").unwrap();
    assert_eq!(compared.nodes["shop"].what, ["tags", "links", "metadata"]);
}

#[test]
fn a_stale_removal_or_an_unknown_addition_is_reported_at_its_source() {
    let ws = load(&[
        source("base.c4", BASE),
        source(
            "bad.c4",
            "diff plan {
            remove { shop -> mail }
            add { shop -> missing }
        }",
        ),
    ]);
    assert_eq!(
        ws.errors().map(|d| (d.file.as_str(), d.line)).collect::<Vec<_>>(),
        [("bad.c4", 2), ("bad.c4", 3)]
    );
    assert_eq!(ws.diffs["plan"].model.relations.len(), 1);
}

#[test]
fn proposal_metadata_overrides_existing_keys_and_extensions_cannot_rewrite_words() {
    let ws = load(&[source(
        "overlay.c4",
        "specification { element box; relationship uses { title 'Uses' } }
        model { a = box { metadata { owner 'Old' } }; b = box; a -[uses]-> b }
        diff plan {
            remove { a -[uses]-> b }
            add { extend a { metadata { owner 'New' } } }
        }
        diff invalid {
            add {
                extend a { technology 'Rust' }
                extend a -[uses]-> b { #extra }
            }
        }",
    )]);
    assert_eq!(ws.errors().map(|d| d.line).collect::<Vec<_>>(), [9, 10]);
    assert!(ws.diffs["invalid"].model.elements[0].technology.is_empty());
    assert_eq!(ws.model.elements[0].metadata[0].1, "Old");
    let after = &ws.diffs["plan"].model;
    assert_eq!(after.elements[0].metadata, [("owner".to_string(), "New".to_string())]);
    assert!(after.relations.is_empty());
}
