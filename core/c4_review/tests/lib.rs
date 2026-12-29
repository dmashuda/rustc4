use super::*;
use c4_model::Source;

fn comment(view: &str, on: &str, author: Author, text: &str) -> Change {
    Change::Comment {
        proposal: None,
        view: view.into(),
        on: Subject::parse(on).unwrap(),
        about: "About".into(),
        author,
        text: text.into(),
    }
}

#[test]
fn a_subject_is_written_as_the_viewer_names_things() {
    for id in ["view", "node.shop.api", "edge.shop.web->shop.api", "edge.a->b#2"] {
        assert_eq!(Subject::parse(id).unwrap().id(), id);
    }
    assert_eq!(Subject::parse("node.shop.api"), Some(Subject::Node("shop.api".into())));
    for not in ["", "node.", "edge.", "view.index", "canvas", "shop.api"] {
        assert_eq!(Subject::parse(not), None, "{not}");
    }
}

#[test]
fn a_place_is_a_view_and_what_in_it_as_one_name() {
    for name in ["index/view", "shop/node.shop.api", "shop/edge.shop.web->shop.api", "flow/edge.a->b#2"] {
        assert_eq!(Place::parse(name).unwrap().name(), name);
    }
    let place = Place::parse("shop/node.shop.api").unwrap();
    assert_eq!((place.view.as_str(), place.on), ("shop", Subject::Node("shop.api".into())));
    for not in ["", "shop", "/view", "shop/", "shop/api", "node.shop.api", "html > body > div"] {
        assert_eq!(Place::parse(not), None, "{not}");
    }
}

#[test]
fn threads_are_started_answered_and_settled() {
    let mut review = Review::default();
    assert_eq!(review.apply(&comment("index", "node.a", Author::Reviewer, "  Split this?\n")), Ok(Some(1)));
    assert_eq!(review.apply(&comment("index", "view", Author::Agent, "One actor or two?")), Ok(Some(2)));
    let first = review.thread(1).unwrap();
    assert_eq!(first.messages[0].text, "Split this?");
    // What the reviewer wrote is theirs until it is sent.
    assert_eq!((first.turn(), review.thread(2).unwrap().turn()), (Turn::Unsent, Turn::Reviewer));
    assert_eq!(review.apply(&Change::Send), Ok(None));
    assert_eq!(review.thread(1).unwrap().turn(), Turn::Agent);

    let reply = Change::Reply { thread: 1, author: Author::Agent, text: "Done.".into() };
    assert_eq!(review.apply(&reply), Ok(Some(1)));
    assert_eq!(review.thread(1).unwrap().turn(), Turn::Reviewer);
    assert_eq!(review.apply(&Change::Resolve { thread: 1 }), Ok(Some(1)));
    let first = review.thread(1).unwrap();
    assert!(!first.is_open() && first.turn() == Turn::Resolved && first.messages.len() == 2);
    assert_eq!(review.apply(&Change::Reopen { thread: 1 }), Ok(Some(1)));
    assert!(review.thread(1).unwrap().is_open());

    // A number is not used again while a later thread has a higher one.
    review.threads.remove(0);
    assert_eq!(review.apply(&comment("index", "view", Author::Reviewer, "More")), Ok(Some(3)));
}

#[test]
fn what_the_reviewer_writes_is_a_draft_until_it_is_sent() {
    let mut review = Review::default();
    review.apply(&comment("index", "node.a", Author::Reviewer, "One")).unwrap();
    review.apply(&comment("index", "node.b", Author::Agent, "A question")).unwrap();
    let answer = Change::Reply { thread: 2, author: Author::Reviewer, text: "An answer".into() };
    review.apply(&answer).unwrap();
    let delivery = |review: &Review| -> Vec<Delivery> {
        review.threads.iter().flat_map(|t| &t.messages).map(|m| m.delivery).collect()
    };
    assert_eq!(delivery(&review), [Delivery::Draft, Delivery::Seen, Delivery::Draft]);
    assert_eq!(review.drafts(), 2);
    assert_eq!(review.sent().count(), 0);

    // The agent is shown neither draft, nor the thread that is only one.
    let shown = review.without_drafts();
    assert_eq!(shown.threads.len(), 1);
    let only = &shown.threads[0];
    assert_eq!((only.id, only.messages.len(), only.turn()), (2, 1, Turn::Reviewer));

    // One taken back: a draft goes, and a thread that was nothing else.
    review.apply(&comment("index", "view", Author::Reviewer, "Never mind")).unwrap();
    assert_eq!(review.apply(&Change::Discard { thread: 3 }), Ok(Some(3)));
    assert_eq!(review.apply(&Change::Discard { thread: 2 }), Ok(Some(2)));
    assert_eq!(review.threads.iter().map(|t| (t.id, t.messages.len())).collect::<Vec<_>>(), [(1, 1), (2, 1)]);
    assert_eq!(
        review.apply(&Change::Discard { thread: 3 }).unwrap_err(),
        "There is no thread 3. There are: 1, 2."
    );

    // Sent, all at once; then given to the agent.
    review.apply(&answer).unwrap();
    review.apply(&Change::Send).unwrap();
    assert_eq!(delivery(&review), [Delivery::Sent, Delivery::Seen, Delivery::Sent]);
    assert_eq!(review.drafts(), 0);
    assert_eq!(review.sent().map(|t| t.id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(review.without_drafts(), review);
    review.apply(&Change::Seen).unwrap();
    assert_eq!(delivery(&review), [Delivery::Seen; 3]);
    assert_eq!(review.sent().count(), 0);
    // Nothing to send, nothing to have seen: nothing happens.
    let before = review.clone();
    review.apply(&Change::Send).unwrap();
    review.apply(&Change::Seen).unwrap();
    assert_eq!(review, before);
}

#[test]
fn what_is_sent_is_said_after_what_the_agent_said_meanwhile() {
    let mut review = Review::default();
    review.apply(&comment("index", "node.a", Author::Reviewer, "First")).unwrap();
    review.apply(&Change::Send).unwrap();
    review.apply(&Change::Seen).unwrap();
    // The reviewer writes more; the agent, who is not shown it, answers
    // what it was sent.
    review.apply(&Change::Reply { thread: 1, author: Author::Reviewer, text: "And more".into() }).unwrap();
    review.apply(&Change::Reply { thread: 1, author: Author::Agent, text: "Done.".into() }).unwrap();
    assert_eq!(review.thread(1).unwrap().turn(), Turn::Unsent);
    review.apply(&Change::Send).unwrap();
    let thread = review.thread(1).unwrap();
    let said: Vec<_> = thread.messages.iter().map(|m| (m.text.as_str(), m.delivery)).collect();
    assert_eq!(said, [("First", Delivery::Seen), ("Done.", Delivery::Seen), ("And more", Delivery::Sent)]);
    // It is the agent that has something to answer.
    assert_eq!(thread.turn(), Turn::Agent);
    assert_eq!(review.sent().count(), 1);
}

#[test]
fn what_cannot_be_done_says_why_and_changes_nothing() {
    let mut review = Review::default();
    let reply = |thread| Change::Reply { thread, author: Author::Agent, text: "Yes".into() };
    assert_eq!(review.apply(&reply(1)).unwrap_err(), "There is no thread 1: nobody has commented yet.");
    assert_eq!(
        review.apply(&comment("index", "view", Author::Reviewer, " \n")).unwrap_err(),
        "A comment needs words."
    );
    assert!(review.threads.is_empty());
    review.apply(&comment("index", "view", Author::Reviewer, "One")).unwrap();
    review.apply(&comment("index", "view", Author::Reviewer, "Two")).unwrap();
    assert_eq!(review.apply(&reply(7)).unwrap_err(), "There is no thread 7. There are: 1, 2.");
    assert_eq!(
        review.apply(&Change::Resolve { thread: 7 }).unwrap_err(),
        "There is no thread 7. There are: 1, 2."
    );
    let empty = Change::Reply { thread: 1, author: Author::Agent, text: String::new() };
    assert_eq!(review.apply(&empty).unwrap_err(), "A comment needs words.");
    assert_eq!(review.thread(1).unwrap().messages.len(), 1);
}

#[test]
fn a_review_is_a_file_and_a_change_is_a_message() {
    let mut review = Review::default();
    review.apply(&comment("shop", "edge.shop.web->shop.api", Author::Reviewer, "Why HTTPS?")).unwrap();
    review.apply(&Change::Reply { thread: 1, author: Author::Agent, text: "Because.".into() }).unwrap();
    let text = review.write();
    assert!(text.ends_with("}\n"));
    assert!(text.contains(r#""on": "edge.shop.web->shop.api""#), "{text}");
    assert!(text.contains(r#""state": "open""#) && text.contains(r#""author": "reviewer""#), "{text}");
    // How far a thing has got is said only while it is on its way.
    assert_eq!(text.matches("\"delivery\"").count(), 1);
    assert!(text.contains(r#""delivery": "draft""#), "{text}");
    assert_eq!(Review::read(&text).unwrap(), review);

    // No file yet, or an empty one: nothing said.
    assert_eq!(Review::read("").unwrap(), Review::default());
    assert_eq!(Review::read(" \n").unwrap(), Review::default());
    assert_eq!(Review::read("{}").unwrap(), Review::default());
    let wrong = Review::read("{ threads: 3 }").unwrap_err();
    assert!(
        wrong.starts_with("not a review: ") && wrong.ends_with("Put it right, or remove the file"),
        "{wrong}"
    );
    let wrong = Review::read(
        r#"{"threads":[{"id":1,"view":"v","on":"box","about":"","state":"open","messages":[]}]}"#,
    );
    assert!(wrong.unwrap_err().contains("'box' is not something a comment can be on"));

    // What the viewer posts.
    let posted = r#"[{"do":"comment","view":"index","on":"node.a","about":"About","author":"agent","text":"Hi"},
        {"do":"reply","thread":1,"author":"reviewer","text":"Yes"},{"do":"resolve","thread":1},
        {"do":"reopen","thread":1},{"do":"discard","thread":1},{"do":"send"},{"do":"seen"}]"#;
    let changes: Vec<Change> = serde_json::from_str(posted).unwrap();
    assert_eq!(changes[0], comment("index", "node.a", Author::Agent, "Hi"));
    assert_eq!(changes[4..], [Change::Discard { thread: 1 }, Change::Send, Change::Seen]);
    let again: Vec<Change> = serde_json::from_str(&serde_json::to_string(&changes).unwrap()).unwrap();
    assert_eq!(again, changes);
    // Whoever it says it is from, a server knows who sent it, and what
    // is theirs to do.
    let by = |author| -> Vec<Option<Change>> { changes.iter().cloned().map(|c| c.by(author)).collect() };
    let reviewer = by(Author::Reviewer);
    assert_eq!(reviewer[0], Some(comment("index", "node.a", Author::Reviewer, "Hi")));
    assert_eq!(reviewer[1], Some(Change::Reply { thread: 1, author: Author::Reviewer, text: "Yes".into() }));
    assert_eq!(reviewer[2..6], changes[2..6].iter().cloned().map(Some).collect::<Vec<_>>());
    assert_eq!(reviewer[6], None);
    let agent = by(Author::Agent);
    assert_eq!(agent[1], Some(Change::Reply { thread: 1, author: Author::Agent, text: "Yes".into() }));
    assert_eq!(agent[4..], [None, None, Some(Change::Seen)]);
}

#[test]
fn accepting_is_news_for_the_agent_until_it_is_told() {
    let mut review = Review::default();
    let accept = || Change::Accept { design: "0123456789abcdef".into() };
    assert_eq!(review.apply(&accept()), Ok(None));
    review.apply(&accept()).unwrap();
    assert_eq!(review.news, [News::Accepted]);
    let text = review.write();
    assert!(text.contains(r#""news": ["#) && text.contains(r#""accepted""#), "{text}");
    assert_eq!(Review::read(&text).unwrap(), review);
    review.apply(&Change::Seen).unwrap();
    assert!(review.news.is_empty());
    // With nothing to tell, a file says nothing of it.
    assert!(!review.write().contains("news"));
    // It is the reviewer's to accept.
    assert_eq!(accept().by(Author::Reviewer), Some(accept()));
    assert_eq!(accept().by(Author::Agent), None);
    // It says which design: the one the reviewer was looking at.
    let posted = r#"{"do":"accept","design":"0123456789abcdef"}"#;
    assert_eq!(serde_json::from_str::<Change>(posted).unwrap(), accept());
    assert_eq!(serde_json::to_string(&accept()).unwrap(), posted);
    // One that does not say is of no design anyone has.
    let unsaid = serde_json::from_str::<Change>(r#"{"do":"accept"}"#).unwrap();
    assert_eq!(unsaid, Change::Accept { design: String::new() });
}

#[test]
fn a_design_has_a_fingerprint_that_is_its_sources() {
    let source = |name: &str, text: &str| Source { name: name.into(), text: text.into() };
    let design = [source("a.c4", "model {}"), source("b.c4", "views {}")];
    let print = fingerprint(&design);
    assert_eq!(print.len(), 16);
    assert!(print.chars().all(|c| c.is_ascii_hexdigit()));
    // The same sources, the same letters, wherever it is worked out.
    assert_eq!(print, fingerprint(&design.clone()));
    assert_eq!(fingerprint(&[]), "cbf29ce484222325");
    // Any other sources, others: a word, a name, their order, or where
    // one ends and the next begins.
    for other in [
        vec![source("a.c4", "model { }"), source("b.c4", "views {}")],
        vec![source("c.c4", "model {}"), source("b.c4", "views {}")],
        vec![source("b.c4", "views {}"), source("a.c4", "model {}")],
        vec![source("a.c4", "model {}b.c4"), source("", "views {}")],
        vec![source("a.c4", "model {}")],
    ] {
        assert_ne!(fingerprint(&other), print, "{other:?}");
    }
}

#[test]
fn a_thread_whose_subject_is_gone_is_unattached() {
    let source = "specification { element box }
        model { a = box; b = box; a -> b }
        views { view index { include * }; view other { include a } }";
    let model = c4_model::load(&[Source { name: "m.c4".into(), text: source.into() }]).model;
    let mut review = Review::default();
    for (view, on) in [
        ("index", "view"),
        ("index", "node.a"),
        ("index", "edge.a->b"),
        ("index", "node.c"),
        ("other", "node.b"),
        ("other", "edge.a->b"),
        ("gone", "view"),
        ("gone", "node.a"),
    ] {
        review.apply(&comment(view, on, Author::Reviewer, "x")).unwrap();
    }
    assert_eq!(review.unattached(&model).into_iter().collect::<Vec<_>>(), [4, 5, 6, 7, 8]);
    assert!(Review::default().unattached(&model).is_empty());
}

#[test]
fn a_view_says_what_a_subject_is_called() {
    let source = "specification { element box }
        model { a = box 'Storefront'; b = box 'API'; a -> b }
        views 'Shop' { view index { title 'Landscape'; group 'Ours' { include a }; include b } }";
    let model = c4_model::load(&[Source { name: "m.c4".into(), text: source.into() }]).model;
    let view = model.compute_view("index").unwrap();
    let name = |id: &str| called(&view, &Subject::parse(id).unwrap());
    // A view by its folders too: another may be called the same elsewhere.
    assert_eq!(name("view").as_deref(), Some("Shop / Landscape"));
    assert_eq!(name("node.a").as_deref(), Some("Storefront"));
    assert_eq!(name("edge.a->b").as_deref(), Some("Storefront → API"));
    assert_eq!((name("node.c"), name("edge.b->a")), (None, None));
    // The frame of a group is drawn, and is nothing of the model's.
    let frame = view.nodes.iter().find(|n| n.frame).unwrap();
    assert_eq!(called(&view, &Subject::Node(frame.id.clone())), None);
}

#[test]
fn a_thread_on_a_split_line_follows_the_relationship_across_view_edits() {
    let source = "specification { element box; tag hide }
        model { web = box; api = box
            web -> api 'calls' { #hide }
            web -> api 'polls'
            web -> api 'streams' { #hide }
        }
        views { view index { include web -> api with { multiple true } } }";
    let model = |text| c4_model::load(&[Source { name: "m.c4".into(), text }]).model;
    let view = model(source.into()).compute_view("index").unwrap();
    let id = &view.edges[1].id;
    let mut review = Review::default();
    review.apply(&comment("index", &format!("edge.{id}"), Author::Reviewer, "Why poll?")).unwrap();
    for text in [
        source.replace("web -> api 'polls'", "web -> api 'pings'; web -> api 'polls'"),
        source.replace("multiple true }", "multiple true }; exclude web -> api where tag is #hide"),
    ] {
        let current = model(text);
        let on = review.anchors(&current);
        assert_eq!(on.get(&1), Some(&Subject::Edge(id.clone())));
        let view = current.compute_view("index").unwrap();
        assert_eq!(view.edges.iter().find(|e| e.id == *id).unwrap().label, "polls");
    }
    let removed = model(source.replace("web -> api 'polls'", ""));
    assert!(review.unattached(&removed).contains(&1));
}

#[test]
fn sending_proposal_drafts_round_trips_without_publishing_other_designs() {
    let mut review = Review::default();
    let base = comment("index", "node.shop", Author::Reviewer, "Private");
    review.apply(&base).unwrap();
    let mut proposed = serde_json::to_value(base).unwrap();
    assert!(proposed.get("proposal").is_none());
    for name in ["first", "second"] {
        proposed["proposal"] = name.into();
        proposed["text"] = name.into();
        let change: Change = serde_json::from_value(proposed.clone()).unwrap();
        review.apply(&change.by(Author::Reviewer).unwrap()).unwrap();
    }
    let mut review = Review::read(&review.write()).unwrap();
    let send: Change = serde_json::from_str(r#"{"do":"sendProposal","proposal":"second"}"#).unwrap();
    assert!(send.clone().by(Author::Agent).is_none());
    review.apply(&send.by(Author::Reviewer).unwrap()).unwrap();
    let seen = review.without_drafts();
    assert_eq!(seen.threads.len(), 1);
    assert_eq!(seen.threads[0].proposal.as_deref(), Some("second"));
    review.apply(&Change::Send).unwrap();
    assert_eq!(review.drafts(), 1);
    assert_eq!(review.drafts_in(Some("first")), 1);
}
