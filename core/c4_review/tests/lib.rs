use super::*;
use c4_model::Source;

fn comment(view: &str, on: &str, author: Author, text: &str) -> Change {
    Change::Comment {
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
fn threads_are_started_answered_and_settled() {
    let mut review = Review::default();
    assert_eq!(review.apply(&comment("index", "node.a", Author::Reviewer, "  Split this?\n")), Ok(1));
    assert_eq!(review.apply(&comment("index", "view", Author::Agent, "One actor or two?")), Ok(2));
    let first = review.thread(1).unwrap();
    assert_eq!(first.messages[0].text, "Split this?");
    assert_eq!(
        (first.waits_for(), review.thread(2).unwrap().waits_for()),
        (Some(Author::Agent), Some(Author::Reviewer))
    );

    let reply = Change::Reply { thread: 1, author: Author::Agent, text: "Done.".into() };
    assert_eq!(review.apply(&reply), Ok(1));
    assert_eq!(review.thread(1).unwrap().waits_for(), Some(Author::Reviewer));
    assert_eq!(review.apply(&Change::Resolve { thread: 1 }), Ok(1));
    let first = review.thread(1).unwrap();
    assert!(!first.is_open() && first.waits_for().is_none() && first.messages.len() == 2);
    assert_eq!(review.apply(&Change::Reopen { thread: 1 }), Ok(1));
    assert!(review.thread(1).unwrap().is_open());

    // A number is not used again, whatever became of its thread.
    review.threads.remove(0);
    assert_eq!(review.apply(&comment("index", "view", Author::Reviewer, "More")), Ok(3));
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
    let text = review.write();
    assert!(text.ends_with("}\n"));
    assert!(text.contains(r#""on": "edge.shop.web->shop.api""#), "{text}");
    assert!(text.contains(r#""state": "open""#) && text.contains(r#""author": "reviewer""#), "{text}");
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
        {"do":"reply","thread":1,"author":"reviewer","text":"Yes"},{"do":"resolve","thread":1},{"do":"reopen","thread":1}]"#;
    let changes: Vec<Change> = serde_json::from_str(posted).unwrap();
    assert_eq!(changes[0], comment("index", "node.a", Author::Agent, "Hi"));
    assert_eq!(
        serde_json::from_str::<Vec<Change>>(&serde_json::to_string(&changes).unwrap()).unwrap(),
        changes
    );
    // Whoever it says it is from, a server knows who sent it.
    let by: Vec<Change> = changes.into_iter().map(|c| c.by(Author::Reviewer)).collect();
    assert_eq!(by[0], comment("index", "node.a", Author::Reviewer, "Hi"));
    assert_eq!(by[1], Change::Reply { thread: 1, author: Author::Reviewer, text: "Yes".into() });
    assert_eq!(by[2], Change::Resolve { thread: 1 });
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
        views { view index { title 'Landscape'; group 'Ours' { include a }; include b } }";
    let model = c4_model::load(&[Source { name: "m.c4".into(), text: source.into() }]).model;
    let view = model.compute_view("index").unwrap();
    let name = |id: &str| called(&view, &Subject::parse(id).unwrap());
    assert_eq!(name("view").as_deref(), Some("Landscape"));
    assert_eq!(name("node.a").as_deref(), Some("Storefront"));
    assert_eq!(name("edge.a->b").as_deref(), Some("Storefront → API"));
    assert_eq!((name("node.c"), name("edge.b->a")), (None, None));
    // The frame of a group is drawn, and is nothing of the model's.
    let frame = view.nodes.iter().find(|n| n.frame).unwrap();
    assert_eq!(called(&view, &Subject::Node(frame.id.clone())), None);
}
