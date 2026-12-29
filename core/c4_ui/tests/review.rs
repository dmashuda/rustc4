use super::*;
use crate::Span;
use c4_model::Source;
use c4_review::State;

const MODEL: &str = "specification { element box }
    model {
        a = box 'Storefront'
        b = box 'API' { inner = box 'Orders' }
        a -> b 'calls'
    }
    views {
        view index { title 'Landscape'; include a, b }
        view inside of b { title 'Inside the API'; include *, a }
    }";

fn ui() -> C4Ui {
    let mut ui = C4Ui::new(vec![Source { name: "m.c4".into(), text: MODEL.into() }], false);
    ui.set_review("");
    ui
}

fn review(ui: &C4Ui) -> &Review {
    &ui.review.as_ref().unwrap().said
}

/// Whoever keeps the review has what was done here, and gives the review
/// back as it is kept: with this model, as it is here.
fn keep(ui: &mut C4Ui) -> Screen {
    let kept = review(ui).write();
    ui.set_review(&kept)
}

/// The threads of a panel: what each is called, where it stands, and how
/// much was said in it.
fn threads(details: &Details) -> Vec<(String, String, usize)> {
    let said = details.discussion.as_ref().unwrap().threads.iter();
    said.map(|t| (t.title.clone(), t.status.clone(), t.messages.len())).collect()
}

/// What the agent says, as the review kept elsewhere comes back with it.
fn agent(ui: &mut C4Ui, change: Change) -> Screen {
    let mut kept = review(ui).clone();
    kept.apply(&change).unwrap();
    ui.set_review(&kept.write())
}

#[test]
fn nothing_of_a_review_shows_until_there_is_one() {
    let mut plain = C4Ui::new(vec![Source { name: "m.c4".into(), text: MODEL.into() }], false);
    let screen = plain.tap("node.a");
    assert!(screen.review.is_none() && screen.send.is_none() && screen.pins.is_empty());
    assert!(screen.details.unwrap().discussion.is_none());
    // Nor does anything of it do anything.
    assert!(plain.tap("review").details.is_some());
    plain.say("comment", "Hello");
    plain.tap("send");
    assert!(plain.take_changes().is_empty() && plain.screen().pins.is_empty());
    assert_eq!(plain.tap("canvas").selected, "");
    assert!(plain.tap("review").details.is_none());

    let screen = ui().screen();
    let button = screen.review.unwrap();
    assert_eq!(
        (button.id.as_str(), button.text.as_str(), button.detail.as_str()),
        ("review", "Comments", "")
    );
    assert_eq!(button.hint, "Comment on this view as a whole");
    assert!(screen.pins.is_empty());
    let send = screen.send.unwrap();
    assert_eq!(
        (send.id.as_str(), send.text.as_str(), send.detail.as_str(), send.enabled),
        ("send", "Send", "", false)
    );
    assert_eq!(send.hint, "Nothing to send: what you write waits here until you send it");
}

#[test]
fn a_comment_is_on_what_is_selected_and_is_passed_on() {
    let mut ui = ui();
    // Nothing selected: nowhere to say it.
    ui.say("comment", "Lost");
    assert!(ui.take_changes().is_empty());

    let panel = ui.tap("node.b").details.unwrap();
    let discussion = panel.discussion.unwrap();
    assert_eq!(discussion.title, "Comments");
    assert!(discussion.threads.is_empty() && discussion.resolved.is_none());
    assert_eq!(discussion.compose.id, "comment");
    assert_eq!(
        (discussion.compose.placeholder.as_str(), discussion.compose.send.as_str()),
        ("What should change here?", "Comment")
    );

    let screen = ui.say("comment", "Split **this**?");
    // Until whoever keeps the review has it, it has only the number this
    // gave it: it is there to read, and nothing is done to it by number.
    let thread = &screen.details.as_ref().unwrap().discussion.as_ref().unwrap().threads[0];
    assert_eq!(
        (thread.status.as_str(), thread.reply.is_none(), thread.actions.len()),
        ("Not kept yet", true, 0)
    );
    ui.say("reply.1", "Too soon");
    ui.tap("resolve.1");
    assert_eq!((review(&ui).threads[0].messages.len(), review(&ui).threads[0].is_open()), (1, true));
    let screen = keep(&mut ui);
    let thread = &screen.details.as_ref().unwrap().discussion.as_ref().unwrap().threads[0];
    assert_eq!(
        (thread.id.as_str(), thread.title.as_str(), thread.status.as_str()),
        ("thread.1", "#1", "Not sent yet")
    );
    assert_eq!(thread.turn, Turn::Unsent);
    let first = &thread.messages[0];
    assert_eq!((first.who.as_str(), first.author), ("You", Author::Reviewer));
    assert_eq!((first.delivery, first.note.as_str()), (Delivery::Draft, "not sent yet"));
    // What was said is Markdown.
    let Block::Paragraph { spans } = &first.text[0] else { panic!("a paragraph") };
    assert!(matches!(&spans[1], Span::Strong { .. }), "{spans:?}");
    assert_eq!(thread.reply.as_ref().unwrap().id, "reply.1");
    let actions: Vec<_> = thread.actions.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(actions, ["discard.1", "resolve.1"]);
    let changes = ui.take_changes();
    assert_eq!(
        changes,
        [Change::Comment {
            proposal: None,
            view: "index".into(),
            on: Subject::Node("b".into()),
            about: "API".into(),
            author: Author::Reviewer,
            text: "Split **this**?".into(),
        }]
    );
    // Taken once.
    assert!(ui.take_changes().is_empty());

    // On a line, and on the view as a whole.
    ui.tap("edge.a->b");
    ui.say("comment", "Why?");
    let screen = ui.tap("review");
    assert_eq!(screen.selected, "review");
    assert!(screen.review.as_ref().unwrap().selected && screen.related.is_empty());
    let panel = screen.details.unwrap();
    assert_eq!((panel.title.as_str(), panel.subtitle.as_str()), ("Landscape", "view · index"));
    assert_eq!(panel.discussion.as_ref().unwrap().compose.placeholder, "What should change in this view?");
    ui.say("comment", "Too bare");
    // No words, or somewhere unknown: nothing.
    ui.say("comment", "  ");
    ui.say("reply.9", "Nobody");
    ui.say("elsewhere", "Nobody");
    let about: Vec<_> = review(&ui).threads.iter().map(|t| (t.on.id(), t.about.clone())).collect();
    assert_eq!(
        about,
        [
            ("node.b".to_string(), "API".to_string()),
            ("edge.a->b".to_string(), "Storefront → API".to_string()),
            ("view".to_string(), "Landscape".to_string())
        ]
    );
    assert_eq!(ui.take_changes().len(), 2);
    // Again hides it.
    assert!(ui.tap("review").details.is_none());
}

#[test]
fn what_is_written_waits_until_it_is_sent() {
    let mut ui = ui();
    ui.tap("node.a");
    ui.say("comment", "One");
    ui.tap("node.b");
    let screen = ui.say("comment", "Two");
    let send = screen.send.unwrap();
    assert_eq!((send.detail.as_str(), send.enabled), ("2", true));
    assert_eq!(send.hint, "Send 2 comments to the agent");
    assert!(screen.pins.iter().all(|p| p.turn == Turn::Unsent));
    assert_eq!(screen.pins[0].hint, "1 comment thread, not sent yet");

    // Not while the thread has only the number this gave it.
    ui.tap("discard.2");
    assert_eq!(ui.screen().pins.len(), 2);
    keep(&mut ui);
    // One taken back: the thread it was all of goes with it.
    let screen = ui.tap("discard.2");
    assert!(screen.details.unwrap().discussion.unwrap().threads.is_empty());
    assert_eq!(screen.send.unwrap().hint, "Send 1 comment to the agent");
    assert_eq!(screen.pins.len(), 1);

    let screen = ui.tap("send");
    assert!(!screen.send.unwrap().enabled);
    assert_eq!(screen.pins[0].turn, Turn::Agent);
    let thread = &ui.tap("node.a").details.unwrap().discussion.unwrap().threads[0];
    assert_eq!((thread.status.as_str(), thread.turn), ("Sent, not read yet", Turn::Agent));
    assert_eq!(
        (thread.messages[0].delivery, thread.messages[0].note.as_str()),
        (Delivery::Sent, "sent, not read yet")
    );
    // Nothing left to take back.
    assert_eq!(thread.actions.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["resolve.1"]);
    assert_eq!(ui.take_changes()[2..], [Change::Discard { thread: 2 }, Change::Send]);
    // With nothing to send, sending is nothing.
    ui.tap("send");
    assert!(ui.take_changes().is_empty());

    // The agent has it, and answers; a reply to that waits to be sent too.
    let screen = agent(&mut ui, Change::Seen);
    let thread = &screen.details.unwrap().discussion.unwrap().threads[0];
    assert_eq!((thread.status.as_str(), thread.messages[0].note.as_str()), ("Waiting for the agent", ""));
    agent(&mut ui, Change::Reply { thread: 1, author: Author::Agent, text: "Done".into() });
    let screen = ui.say("reply.1", "Not quite");
    let thread = &screen.details.as_ref().unwrap().discussion.as_ref().unwrap().threads[0];
    assert_eq!((thread.status.as_str(), thread.messages.len()), ("Not sent yet", 3));
    assert_eq!(thread.actions[0].id, "discard.1");
    // Taken back, the thread is the agent's answer again.
    let screen = ui.tap("discard.1");
    assert_eq!(
        threads(screen.details.as_ref().unwrap()),
        [("#1".to_string(), "Waiting for you".to_string(), 2)]
    );
}

#[test]
fn pins_are_where_the_open_threads_are() {
    let mut ui = ui();
    ui.tap("node.b");
    ui.say("comment", "One");
    ui.say("comment", "Two");
    ui.tap("edge.a->b");
    ui.say("comment", "Three");
    ui.tap("review");
    ui.say("comment", "On the view: no pin");
    let screen = ui.tap("send");
    let diagram = screen.diagram.as_ref().unwrap();
    let (node, edge) = (diagram.nodes.iter().find(|n| n.id == "b").unwrap(), &diagram.edges[0]);
    let pins: Vec<_> = screen.pins.iter().map(|p| (p.id.as_str(), p.text.as_str(), p.x, p.y)).collect();
    assert_eq!(
        pins,
        [("node.b", "2", node.x + node.width, node.y), ("edge.a->b", "1", edge.middle().x, edge.middle().y)]
    );
    assert_eq!(screen.pins[0].hint, "2 comment threads, waiting for the agent");
    assert_eq!(screen.pins[0].turn, Turn::Agent);
    let button = screen.review.unwrap();
    assert_eq!((button.detail.as_str(), button.hint.as_str()), ("4", "4 open threads, none waiting for you"));

    // The agent answers one: the reviewer's turn there, and so the pin's.
    let screen = agent(&mut ui, Change::Reply { thread: 2, author: Author::Agent, text: "Done".into() });
    assert_eq!(screen.pins[0].turn, Turn::Reviewer);
    assert_eq!(screen.pins[0].hint, "2 comment threads, waiting for you");
    assert_eq!(screen.pins[1].hint, "1 comment thread, waiting for the agent");
    assert_eq!(screen.review.unwrap().hint, "4 open threads, 1 waiting for you");
    // Something written there and not sent does not hide that.
    ui.tap("node.b");
    assert_eq!(ui.say("reply.1", "More").pins[0].turn, Turn::Reviewer);
    ui.tap("discard.1");

    // A pin is in the view its thread was made in, and gone when resolved.
    assert!(ui.tap("view.inside").pins.is_empty());
    ui.tap("back");
    ui.tap("resolve.1");
    let screen = ui.tap("resolve.2");
    assert_eq!(screen.pins.len(), 1);
    assert_eq!(screen.pins[0].id, "edge.a->b");
}

#[test]
fn a_thread_is_answered_resolved_and_opened_again() {
    let mut ui = ui();
    ui.tap("node.a");
    ui.say("comment", "First");
    keep(&mut ui);
    ui.say("reply.1", "And another thing");
    let screen = ui.tap("send");
    assert_eq!(
        threads(screen.details.as_ref().unwrap()),
        [("#1".to_string(), "Sent, not read yet".to_string(), 2)]
    );

    let screen = ui.tap("resolve.1");
    let discussion = screen.details.unwrap().discussion.unwrap();
    assert!(discussion.threads.is_empty());
    let toggle = discussion.resolved.unwrap();
    assert_eq!(
        (toggle.id.as_str(), toggle.text.as_str(), toggle.selected),
        ("resolved", "1 resolved", false)
    );
    assert_eq!(review(&ui).threads[0].state, State::Resolved);
    assert_eq!(screen.review.unwrap().detail, "");

    let discussion = ui.tap("resolved").details.unwrap().discussion.unwrap();
    assert!(discussion.resolved.unwrap().selected);
    let thread = &discussion.threads[0];
    assert_eq!((thread.status.as_str(), thread.turn), ("Resolved", Turn::Resolved));
    assert!(thread.reply.is_none());
    assert_eq!((thread.actions[0].id.as_str(), thread.actions[0].text.as_str()), ("reopen.1", "Reopen"));

    let screen = ui.tap("reopen.1");
    assert_eq!(threads(screen.details.as_ref().unwrap())[0].1, "Sent, not read yet");
    assert_eq!(
        ui.take_changes()[1..],
        [
            Change::Reply { thread: 1, author: Author::Reviewer, text: "And another thing".into() },
            Change::Send,
            Change::Resolve { thread: 1 },
            Change::Reopen { thread: 1 }
        ]
    );
    // What is not a thread: nothing.
    for nothing in ["resolve.x", "resolve.7", "thread.7", "discard.7", "discard.x"] {
        ui.tap(nothing);
    }
    assert!(ui.take_changes().is_empty());
}

#[test]
fn the_panel_about_a_view_says_where_the_rest_is() {
    let mut ui = ui();
    ui.tap("node.b");
    ui.say("comment", "About the API\nand more");
    ui.tap("view.inside");
    ui.tap("node.b.inner");
    ui.say("comment", "About orders");
    ui.tap("send");
    ui.tap("node.a");
    ui.say("comment", "About the storefront");
    let panel = ui.tap("review").details.unwrap();
    let rows: Vec<_> = panel
        .sections
        .iter()
        .flat_map(|s| {
            let row = |r: &Item| (r.id.clone(), r.text.clone(), r.detail.clone(), r.hint.clone());
            s.rows.iter().map(move |r| (s.title.as_str(), row(r)))
        })
        .collect();
    let row = |id: &str, text: &str, detail: &str, hint: &str| {
        (id.to_string(), text.to_string(), detail.to_string(), hint.to_string())
    };
    assert_eq!(
        rows,
        [
            ("On this diagram", row("thread.2", "Orders", "Sent, not read yet", "About orders")),
            ("On this diagram", row("thread.3", "Storefront", "Not sent yet", "About the storefront")),
            ("In other views", row("thread.1", "API", "Landscape · Sent, not read yet", "About the API")),
        ]
    );

    // A row goes to what its thread is on.
    let screen = ui.tap("thread.1");
    assert_eq!((screen.view.as_str(), screen.selected.as_str()), ("index", "node.b"));
    assert_eq!(threads(screen.details.as_ref().unwrap()).len(), 1);
    let screen = ui.tap("thread.2");
    assert_eq!((screen.view.as_str(), screen.selected.as_str()), ("inside", "node.b.inner"));
    // The panel about a view stays open from one view to the next.
    ui.tap("review");
    let screen = ui.tap("view.index");
    assert_eq!(screen.selected, "review");
    assert_eq!(screen.details.unwrap().title, "Landscape");
    // One on a view as a whole is called by the view alone.
    ui.say("comment", "About the landscape");
    let panel = ui.tap("view.inside").details.unwrap();
    let other = &panel.sections.iter().find(|s| s.title == "In other views").unwrap().rows;
    assert_eq!((other[1].text.as_str(), other[1].detail.as_str()), ("Landscape", "Not sent yet"));
}

#[test]
fn a_thread_with_nowhere_to_be_is_kept_with_the_view() {
    let mut ui = ui();
    ui.tap("node.a");
    ui.say("comment", "About the storefront");
    ui.tap("edge.a->b");
    ui.say("comment", "About the call");
    ui.tap("view.inside");
    ui.tap("review");
    ui.say("comment", "About the inside");
    keep(&mut ui);
    ui.tap("send");
    ui.take_changes();

    // The storefront is renamed, and the view of the inside removed.
    let renamed = MODEL
        .replace("a = box 'Storefront'", "web = box 'Storefront'")
        .replace("a -> b", "web -> b")
        .replace("include a, b", "include web, b")
        .replace("view inside of b { title 'Inside the API'; include *, a }", "");
    let screen = ui.set_sources(vec![Source { name: "m.c4".into(), text: renamed }], false);
    assert_eq!(screen.view, "index");
    assert!(screen.pins.is_empty());
    // Still counted, and found from the button.
    assert_eq!(screen.review.as_ref().unwrap().detail, "3");
    assert_eq!(screen.selected, "review");
    let panel = screen.details.unwrap();
    assert!(panel.sections.is_empty());
    let sent = "Sent, not read yet".to_string();
    assert_eq!(
        threads(&panel),
        [
            ("#1 · was on “Storefront” in “Landscape”".to_string(), sent.clone(), 1),
            ("#2 · was on “Storefront → API” in “Landscape”".to_string(), sent.clone(), 1),
            ("#3 · was on “inside”, which is gone".to_string(), sent, 1),
        ]
    );
    // Going to one opens that panel, wherever it was asked from.
    ui.tap("node.b");
    assert_eq!(ui.tap("thread.2").selected, "review");
    // They can still be answered and settled.
    ui.say("reply.1", "It is called web now");
    let screen = ui.tap("resolve.2");
    assert_eq!(threads(screen.details.as_ref().unwrap()).len(), 2);
    assert_eq!(ui.take_changes().len(), 2);

    // Put back, they are where they were.
    let screen = ui.set_sources(vec![Source { name: "m.c4".into(), text: MODEL.into() }], false);
    assert_eq!(screen.pins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["node.a"]);
}

#[test]
fn the_review_kept_elsewhere_replaces_the_one_here() {
    let mut ui = ui();
    ui.tap("node.a");
    ui.say("comment", "Mine");
    let mut kept = Review::default();
    for text in ["Theirs", "Theirs too"] {
        kept.apply(&Change::Comment {
            proposal: None,
            view: "index".into(),
            on: Subject::Node("a".into()),
            about: "Storefront".into(),
            author: Author::Agent,
            text: text.into(),
        })
        .unwrap();
    }
    let screen = ui.set_review(&kept.write());
    let panel = screen.details.unwrap();
    assert_eq!(threads(&panel).len(), 2);
    let first = &panel.discussion.unwrap().threads[0];
    assert_eq!((first.messages[0].who.as_str(), first.status.as_str()), ("Agent", "Waiting for you"));
    // What is not a review is one with nothing in it.
    let screen = ui.set_review("{ not json");
    assert!(screen.review.is_some() && screen.pins.is_empty());
}

#[test]
fn the_screen_crosses_as_json_with_its_review() {
    let mut ui = ui();
    ui.tap("node.a");
    ui.say("comment", "Hello");
    let screen = serde_json::to_value(keep(&mut ui)).unwrap();
    assert_eq!(screen["pins"][0]["id"], "node.a");
    assert_eq!(screen["pins"][0]["turn"], "unsent");
    assert_eq!(screen["review"]["detail"], "1");
    assert_eq!(screen["send"]["detail"], "1");
    let thread = &screen["details"]["discussion"]["threads"][0];
    assert_eq!(thread["turn"], "unsent");
    assert_eq!(thread["messages"][0]["author"], "reviewer");
    assert_eq!(thread["messages"][0]["delivery"], "draft");
    assert_eq!(thread["reply"]["placeholder"], "Reply…");
    assert_eq!(screen["details"]["discussion"]["compose"]["send"], "Comment");
}

#[test]
fn what_was_not_kept_is_said_until_it_is_dismissed() {
    let mut ui = ui();
    assert!(ui.screen().notice.is_none());
    ui.tap("node.a");
    ui.say("comment", "Split this?");
    keep(&mut ui);
    ui.say("reply.1", "And that");
    ui.tap("resolve.1");
    let lost = ui.take_changes();
    // Whoever keeps the review would not have it: it is as it was there.
    ui.set_review("");
    let screen = ui.not_kept(&lost, "There is no thread 1.\n");
    let notice = screen.notice.unwrap();
    assert_eq!((notice.id.as_str(), notice.hint.as_str()), ("notice.close", "Dismiss"));
    assert_eq!(notice.text, "What you wrote was not kept: “Split this?”, “And that”. There is no thread 1.");
    // It stays through whatever else happens, until it is tapped.
    assert!(ui.tap("node.b").notice.is_some());
    assert!(ui.set_review("").notice.is_some());
    // More that is not kept is said after it, not in its place.
    let screen = ui.not_kept(&[Change::Resolve { thread: 4 }], "There is no thread 4.");
    assert_eq!(
        screen.notice.unwrap().text,
        "What you wrote was not kept: “Split this?”, “And that”. There is no thread 1.\nWhat you did was not kept. There is no thread 4."
    );
    assert!(ui.tap("notice.close").notice.is_none());

    // Something done, with nothing written; and nothing at all.
    let screen = ui.not_kept(&[Change::Resolve { thread: 1 }], "");
    assert_eq!(screen.notice.unwrap().text, "What you did was not kept.");
    ui.tap("notice.close");
    assert!(ui.not_kept(&[], "Nothing").notice.is_none());
    // Where nobody is reviewing there is nobody to tell.
    let mut plain = C4Ui::new(vec![Source { name: "m.c4".into(), text: MODEL.into() }], false);
    assert!(plain.not_kept(&lost, "Why").notice.is_none());
}

#[test]
fn a_reverse_thread_stays_on_the_shared_deployment_arrow() {
    let text = "specification { deploymentNode host }
        deployment { host a; host b; a -> b 'sync'; b -> a 'sync' }
        views { deployment view sync { include * } }";
    let mut ui = C4Ui::new(vec![Source { name: "sync.c4".into(), text: text.into() }], false);
    ui.set_review("");
    ui.tap("view.sync");
    ui.tap("edge.a->b");
    ui.say("comment", "Check the reverse link");
    let mut saved = review(&ui).clone();
    saved.threads[0].on = Subject::Edge("b->a".into());
    let screen = ui.set_review(&saved.write());
    assert_eq!(screen.pins[0].id, "edge.a->b");
    let screen = ui.tap("thread.1");
    assert_eq!(threads(screen.details.as_ref().unwrap()).len(), 1);
    assert_eq!(review(&ui).threads[0].on, saved.threads[0].on);

    let before = text.replace("b -> a 'sync'", "b -> a 'ack'");
    let screen = ui.set_baseline(vec![Source { name: "sync.c4".into(), text: before }]);
    assert_eq!(screen.pins[0].id, "edge.b->a");
    let screen = ui.tap("thread.1");
    assert_eq!(threads(screen.details.as_ref().unwrap()).len(), 1);
}

#[test]
fn proposal_threads_drafts_and_external_pins_are_scoped_even_on_identical_subjects() {
    let mut ui = ui();
    ui.set_sources(
        vec![Source {
            name: "m.c4".into(),
            text: format!("{MODEL} diff p {{ add {{ c = box }} }} diff q {{ add {{ d = box }} }}"),
        }],
        false,
    );
    ui.tap("node.a");
    ui.say("comment", "Base draft");
    keep(&mut ui);
    let base = ui.spot("node.a").unwrap();
    assert_eq!(base.anchor, "index/node.a");
    let p = ui.tap("diff.p");
    assert!(p.pins.is_empty() && !p.send.unwrap().enabled);
    assert!(ui.place(&base.anchor).is_none());
    let proposal = ui.spot("node.a").unwrap();
    assert_eq!(proposal.anchor, "diff/p/index/node.a");
    ui.tap("node.a");
    ui.say("comment", "Plan draft");
    keep(&mut ui);
    assert_eq!(ui.tap("send").review.unwrap().detail, "1");
    assert_eq!(review(&ui).thread(1).unwrap().turn(), Turn::Unsent);
    assert_eq!(review(&ui).thread(2).unwrap().turn(), Turn::Agent);
    assert_eq!(review(&ui).thread(2).unwrap().proposal.as_deref(), Some("p"));
    let q = ui.tap("diff.q");
    assert!(q.pins.is_empty());
    assert!(ui.place(&proposal.anchor).is_none());
    assert!(ui.tap("review").details.unwrap().discussion.unwrap().threads.is_empty());
    ui.tap("resolve.2");
    assert!(review(&ui).thread(2).unwrap().is_open());
    assert_eq!(ui.reveal(&proposal.anchor).selected, "node.a");
    assert!(ui.place(&proposal.anchor).is_some());
    let screen = ui.reveal(&base.anchor);
    assert_eq!(screen.pins.len(), 1);
    assert!(screen.send.unwrap().enabled);
    assert_eq!(threads(&screen.details.unwrap())[0].0, "#1");
}
