use super::*;
use c4_model::Source;
use c4_review::Change;

fn model() -> Model {
    let source = "specification { element box }
        model { a = box 'Storefront'; b = box 'API'; a -> b 'calls'; b -> a 'answers' }
        views {
            view index { title 'Landscape'; include * }
            dynamic view flow { a -> b 'asks'; b -> a 'tells'; a -> b 'asks again' }
            view bare { include a }
        }";
    c4_model::load(&[Source { name: "m.c4".into(), text: source.into() }]).model
}

#[test]
fn a_subject_is_named_as_a_view_shows_it() {
    let model = model();
    let found = |view: &str, on: &str| subject(&model, view, on).map(|(on, about)| (on.id(), about));
    let ok = |id: &str, about: &str| Ok((id.to_string(), about.to_string()));
    assert_eq!(found("index", ""), ok("view", "Landscape"));
    assert_eq!(found(" index ", "view"), ok("view", "Landscape"));
    assert_eq!(found("index", "a"), ok("node.a", "Storefront"));
    assert_eq!(found("index", "node.a"), ok("node.a", "Storefront"));
    assert_eq!(found("index", "a -> b"), ok("edge.a->b", "Storefront → API"));
    assert_eq!(found("index", "edge.b->a"), ok("edge.b->a", "API → Storefront"));
    // A step, by its number, or without where it is the only one between the two.
    assert_eq!(found("flow", "a->b#3"), ok("edge.a->b#3", "Storefront → API"));
    assert_eq!(found("flow", "b->a"), ok("edge.b->a#2", "API → Storefront"));

    assert!(
        found("nope", "a")
            .unwrap_err()
            .starts_with("There is no view 'nope'. The views are:\n- index: Landscape")
    );
    assert_eq!(found("bare", "b").unwrap_err(), "View 'bare' does not show 'b'. It shows:\n- a");
    assert_eq!(found("bare", "a->b").unwrap_err(), "View 'bare' shows no lines, so none is 'a->b'.");
    assert_eq!(
        found("flow", "a->b").unwrap_err(),
        "View 'flow' has no line 'a->b'. Its lines are:\n- a->b#1\n- b->a#2\n- a->b#3"
    );
}

#[test]
fn an_element_called_edge_or_node_is_named_as_any_other() {
    let source = "specification { element box }
        model { edge = box 'Edge' { cdn = box 'CDN' }; node = box 'Node'; web = box 'Web'; edge.cdn -> node }
        views { view index { include *, edge.* } }";
    let model = c4_model::load(&[Source { name: "m.c4".into(), text: source.into() }]).model;
    let found = |on: &str| subject(&model, "index", on).map(|(on, about)| (on.id(), about));
    let ok = |id: &str, about: &str| Ok((id.to_string(), about.to_string()));
    // By its own name, which starts as an id of the viewer's does.
    assert_eq!(found("edge.cdn"), ok("node.edge.cdn", "CDN"));
    assert_eq!(found("edge"), ok("node.edge", "Edge"));
    assert_eq!(found("node"), ok("node.node", "Node"));
    assert_eq!(found("edge.cdn->node"), ok("edge.edge.cdn->node", "CDN → Node"));
    // And still as the viewer has it.
    assert_eq!(found("node.edge.cdn"), ok("node.edge.cdn", "CDN"));
    assert_eq!(found("node.web"), ok("node.web", "Web"));
    assert_eq!(found("edge.edge.cdn->node"), ok("edge.edge.cdn->node", "CDN → Node"));
    // What is there under neither reading says what is.
    let nope = found("edge.nope").unwrap_err();
    assert_eq!(nope, "View 'index' does not show 'nope'. It shows:\n- edge\n- edge.cdn\n- node\n- web");
}

#[test]
fn the_review_is_said_in_words() {
    let ws = c4_model::Workspace { model: model(), ..Default::default() };
    let model = &ws.model;
    let mut review = Review::default();
    assert_eq!(comments(&ws, &review, false), "Nothing has been said in the review yet.");
    let start = |review: &mut Review, view: &str, on: &str, author, text: &str| {
        let (on, about) = match subject(model, view, on) {
            Ok(found) => found,
            // What was there once.
            Err(_) => (Subject::Node(on.into()), "Gone".into()),
        };
        review
            .apply(&Change::Comment {
                proposal: None,
                view: view.into(),
                on,
                about,
                author,
                text: text.into(),
            })
            .unwrap()
    };
    start(&mut review, "index", "b", Author::Reviewer, "Split this?\nIt does two things.");
    start(&mut review, "index", "a->b", Author::Agent, "Is this HTTPS?");
    start(&mut review, "flow", "", Author::Reviewer, "Too long");
    start(&mut review, "index", "old", Author::Reviewer, "About what was");
    start(&mut review, "gone", "", Author::Reviewer, "About a view");
    review.threads[4].on = Subject::View;
    // Until it is sent, what the reviewer wrote is not shown: only that there is some.
    assert_eq!(
        comments(&ws, &review, false),
        "1 open thread: 0 waiting for the agent, 1 for the reviewer. The reviewer has written 4 more comments and not sent them yet.

#2, on the line a->b (“Storefront → API”) in view index. Waiting for the reviewer.
  agent: Is this HTTPS?"
    );
    assert_eq!(sent(&ws, &review), None);

    review.apply(&Change::Send).unwrap();
    review.apply(&Change::Resolve { thread: 3 }).unwrap();
    let new = sent(&ws, &review).unwrap();
    assert!(new.starts_with("The reviewer sent 4 comments in 4 threads:\n\n#1, on b (“API”) in view index. Waiting for the agent.\n  reviewer (new): Split this?\n    It does two things.\n#3, "), "{new}");
    assert!(
        new.contains("#3, on view flow (“flow”) as a whole. Resolved.\n  reviewer (new): Too long"),
        "{new}"
    );
    assert!(!new.contains("#2"), "{new}");

    review.apply(&Change::Seen).unwrap();
    assert_eq!(sent(&ws, &review), None);
    review.apply(&Change::Reply { thread: 1, author: Author::Agent, text: "Done.".into() }).unwrap();
    assert_eq!(
        comments(&ws, &review, false),
        "4 open threads: 2 waiting for the agent, 2 for the reviewer. 1 resolved (not listed: ask for all).

#1, on b (“API”) in view index. Waiting for the reviewer.
  reviewer: Split this?
    It does two things.
  agent: Done.
#2, on the line a->b (“Storefront → API”) in view index. Waiting for the reviewer.
  agent: Is this HTTPS?
#4, was on old (“Gone”) in view index, which no longer shows it. Waiting for the agent.
  reviewer: About what was
#5, was on view gone (“Gone”), which is gone. Waiting for the agent.
  reviewer: About a view"
    );
    let all = comments(&ws, &review, true);
    assert!(
        all.starts_with("4 open threads: 2 waiting for the agent, 2 for the reviewer. 1 resolved.\n\n#1, ")
    );
    assert!(
        all.contains("\n#3, on view flow (“flow”) as a whole. Resolved.\n  reviewer: Too long\n#4"),
        "{all}"
    );

    // A reply not sent leaves its thread as the agent last saw it; one sent is new.
    review.apply(&Change::Reply { thread: 1, author: Author::Reviewer, text: "Not quite.".into() }).unwrap();
    let shown = comments(&ws, &review, false);
    assert!(shown.contains("The reviewer has written 1 more comment and not sent it yet.\n\n#1, on b (“API”) in view index. Waiting for the reviewer.\n  reviewer: Split this?"), "{shown}");
    assert!(!shown.contains("Not quite."), "{shown}");
    review.apply(&Change::Send).unwrap();
    assert_eq!(
        sent(&ws, &review).unwrap(),
        "The reviewer sent 1 comment in 1 thread:

#1, on b (“API”) in view index. Waiting for the agent.
  reviewer: Split this?
    It does two things.
  agent: Done.
  reviewer (new): Not quite."
    );

    for id in [1, 2, 4, 5] {
        review.apply(&Change::Resolve { thread: id }).unwrap();
    }
    assert_eq!(comments(&ws, &review, false), "No thread is open. 5 resolved (not listed: ask for all).");
    // Nothing but what is not sent.
    let mut review = Review::default();
    start(&mut review, "index", "b", Author::Reviewer, "Hm");
    assert_eq!(
        comments(&ws, &review, false),
        "Nothing has been said in the review yet. The reviewer has written 1 more comment and not sent it yet."
    );
}
