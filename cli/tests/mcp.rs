use super::*;

/// One message in; the reply to send, if it wants one. A call that would
/// wait is answered with what there is now.
fn handle(server: &mut Server, line: &str) -> Option<String> {
    match server.receive(line) {
        Received::Nothing => None,
        Received::Reply(reply) => Some(reply),
        Received::Wait(call) => {
            let answer = server.look(&call, call.limit);
            server.delivered();
            answer
        }
    }
}

fn call(server: &mut Server, message: Value) -> Value {
    serde_json::from_str(&handle(server, &message.to_string()).expect("a reply")).unwrap()
}

fn tool(server: &mut Server, name: &str, arguments: Value) -> (String, bool) {
    let reply = call(
        server,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": arguments } }),
    );
    assert_eq!(reply["id"], 7);
    let result = &reply["result"];
    assert_eq!(result["content"][0]["type"], "text");
    (result["content"][0]["text"].as_str().unwrap().to_string(), result["isError"].as_bool().unwrap())
}

#[test]
fn the_handshake_and_the_list() {
    let mut server = Server::new(vec![PathBuf::from("examples/shop.c4")], None);
    let reply = call(
        &mut server,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } }),
    );
    assert_eq!(reply["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(reply["result"]["serverInfo"]["name"], "rustc4");
    assert!(reply["result"]["capabilities"]["tools"].is_object());
    // A notification gets no reply.
    assert!(handle(&mut server, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    assert_eq!(
        call(&mut server, json!({ "jsonrpc": "2.0", "id": "a", "method": "ping" }))["result"],
        json!({})
    );

    let reply = call(&mut server, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    let tools = reply["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "overview",
            "search",
            "element",
            "neighbors",
            "path",
            "views",
            "view",
            "await_review",
            "comments",
            "changes",
            "comment",
            "reply"
        ]
    );
    assert!(
        tools
            .iter()
            .all(|t| t["inputSchema"]["type"] == "object" && t["description"].as_str().unwrap().len() > 20)
    );

    let reply = call(&mut server, json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" }));
    assert_eq!(reply["error"]["code"], -32601);
    let reply: Value = serde_json::from_str(&handle(&mut server, "{not json").unwrap()).unwrap();
    assert_eq!(reply["error"]["code"], -32700);
}

#[test]
fn tools_answer_in_text() {
    let mut server = Server::new(vec![PathBuf::from("examples/shop.c4")], None);
    let (text, failed) = tool(&mut server, "overview", json!({}));
    assert!(!failed && text.starts_with("14 elements, 15 relationships, 7 views."), "{text}");
    let (text, _) = tool(&mut server, "search", json!({ "query": "kafka" }));
    assert!(text.contains("shop.events (Order events, queue) [Kafka]"), "{text}");
    let (text, _) = tool(&mut server, "element", json!({ "name": "shop.events" }));
    assert!(text.contains("Written in: examples/shop.c4:"), "{text}");
    let (text, _) = tool(&mut server, "neighbors", json!({ "name": "shop", "direction": "used_by" }));
    assert!(
        text.contains("shop is used by:\nDirectly (1):\n- customer") && !text.contains("shop uses:"),
        "{text}"
    );
    let (text, _) = tool(&mut server, "path", json!({ "from": "customer", "to": "payments" }));
    assert!(text.starts_with("2 steps:"), "{text}");
    let (text, _) = tool(&mut server, "view", json!({ "id": "api" }));
    assert!(text.starts_with("api: Inside the API"), "{text}");
    assert!(tool(&mut server, "views", json!({})).0.contains("- orders: An order, end to end"));

    // What cannot be answered says why, and is marked.
    let (text, failed) = tool(&mut server, "element", json!({ "name": "shop.event" }));
    assert!(failed && text.contains("Did you mean:\n- shop.events"), "{text}");
    assert_eq!(tool(&mut server, "element", json!({})), ("'element' needs 'name', a string".into(), true));
    assert_eq!(tool(&mut server, "explode", json!({})), ("There is no tool 'explode'.".into(), true));
    assert!(tool(&mut server, "neighbors", json!({ "name": "shop", "direction": "sideways" })).1);
}

#[test]
fn answers_follow_the_files() {
    let dir = PathBuf::from(
        std::env::var("TEST_TMPDIR").unwrap_or_else(|_| std::env::temp_dir().display().to_string()),
    )
    .join("mcp-follow");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("m.c4"), "specification { element box } model { a = box 'A' }").unwrap();
    let mut server = Server::new(vec![dir.clone()], None);
    assert!(tool(&mut server, "overview", json!({})).0.starts_with("1 element, "));
    std::fs::write(
        dir.join("m.c4"),
        "specification { element box } model { a = box 'A'; b = box 'B'; a -> c }",
    )
    .unwrap();
    let (text, _) = tool(&mut server, "overview", json!({}));
    assert!(text.starts_with("2 elements, "), "{text}");
    assert!(text.contains("Note: the sources have 1 problem"), "{text}");
    assert!(text.contains("There is no element 'c'."), "{text}");
    // Unreadable for a moment: the last model stays.
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(tool(&mut server, "overview", json!({})).0.starts_with("2 elements, "));
}

#[test]
fn a_whole_session_over_the_wire() {
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"views"}}"#,
        "\n"
    );
    let mut output = Vec::new();
    serve(vec![PathBuf::from("examples/shop.c4")], None, input.as_bytes(), &mut output);
    let lines: Vec<Value> =
        String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 2, "one reply per request, none for the notification");
    assert_eq!(lines[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(lines[1]["result"]["content"][0]["text"].as_str().unwrap().starts_with("- index: Landscape"));
}

/// A model of its own, in a directory of its own.
fn reviewed(name: &str) -> (PathBuf, Server) {
    let dir = crate::tests::scratch(name);
    let model = "specification { element box }
        model { a = box 'Storefront'; b = box 'API'; a -> b 'calls' }
        views { view index { title 'Landscape'; include * } }";
    std::fs::write(dir.join("m.c4"), model).unwrap();
    let server = Server::new(vec![dir.clone()], None);
    (dir, server)
}

#[test]
fn the_review_is_read_and_answered() {
    let (dir, mut server) = reviewed("mcp-review");
    let file = dir.join("rustc4-review.json");
    assert_eq!(
        tool(&mut server, "comments", json!({})),
        ("Nothing has been said in the review yet.".into(), false)
    );
    assert!(!file.exists(), "asking writes nothing");

    // The agent starts a thread, on a box, a line and the view.
    let (text, failed) =
        tool(&mut server, "comment", json!({ "view": "index", "on": "b", "text": "One service or two?" }));
    assert_eq!(text, "Started thread #1 on node.b in view index. The reviewer sees it on the diagram.");
    assert!(!failed);
    let (text, _) =
        tool(&mut server, "comment", json!({ "view": " index", "on": "a -> b", "text": "HTTPS?" }));
    assert!(text.starts_with("Started thread #2 on edge.a->b in view index."), "{text}");
    let (text, _) = tool(&mut server, "comment", json!({ "view": "index", "text": "Is this all?" }));
    assert!(text.starts_with("Started thread #3 on view in view index."), "{text}");

    // The reviewer says something, as the page would through `serve`.
    let reviewer = Change::Reply { thread: 1, author: Author::Reviewer, text: "Two.".into() };
    review::change(&file, &[reviewer, Change::Resolve { thread: 3 }, Change::Send]).unwrap();
    let (text, _) = tool(&mut server, "comments", json!({}));
    assert!(text.starts_with("2 open threads: 1 waiting for the agent, 1 for the reviewer. 1 resolved (not listed: ask for all)."), "{text}");
    assert!(text.contains("#1, on b (“API”) in view index. Waiting for the agent.\n  agent: One service or two?\n  reviewer (new): Two."), "{text}");
    assert!(
        tool(&mut server, "comments", json!({ "all": true }))
            .0
            .contains("#3, on view index (“Landscape”) as a whole. Resolved.")
    );

    let (text, failed) =
        tool(&mut server, "reply", json!({ "thread": 1, "text": "Split into `b` and `c`." }));
    assert_eq!(text, "Said in thread #1. The reviewer sees it on the diagram, and resolves the thread.");
    assert!(!failed);
    let kept = review::read(&file).unwrap();
    assert_eq!(kept.thread(1).unwrap().messages.len(), 3);
    assert_eq!(kept.thread(1).unwrap().messages[2].author, Author::Agent);
    assert_eq!(kept.thread(2).unwrap().view, "index");
}

#[test]
fn what_cannot_be_said_says_why() {
    let (dir, mut server) = reviewed("mcp-review-errors");
    let failed = |server: &mut Server, name: &str, args: Value| {
        let (text, failed) = tool(server, name, args);
        assert!(failed, "{text}");
        text
    };
    assert_eq!(
        failed(&mut server, "comment", json!({ "view": "index" })),
        "'comment' needs 'text', a string"
    );
    assert_eq!(failed(&mut server, "comment", json!({ "text": "Hi" })), "'comment' needs 'view', a string");
    assert_eq!(
        failed(&mut server, "comment", json!({ "view": "index", "on": "c", "text": "Hi" })),
        "View 'index' does not show 'c'. It shows:\n- a\n- b"
    );
    assert!(
        failed(&mut server, "comment", json!({ "view": "nope", "text": "Hi" }))
            .starts_with("There is no view 'nope'.")
    );
    assert_eq!(
        failed(&mut server, "comment", json!({ "view": "index", "text": " " })),
        "A comment needs words."
    );
    assert_eq!(
        failed(&mut server, "reply", json!({ "text": "Hi" })),
        "'reply' needs 'thread', a thread's number"
    );
    // A number too big to be a thread's is not another thread's.
    let huge = json!({ "thread": 4294967297u64, "text": "Hi" });
    assert_eq!(failed(&mut server, "reply", huge), "'reply' needs 'thread', a thread's number");
    assert_eq!(
        failed(&mut server, "reply", json!({ "thread": 4, "text": "Hi" })),
        "There is no thread 4: nobody has commented yet."
    );
    assert!(!dir.join("rustc4-review.json").exists(), "nothing was said");

    // A file that is not a review is said to be, and left alone.
    std::fs::write(dir.join("rustc4-review.json"), "oops").unwrap();
    assert!(failed(&mut server, "comments", json!({})).contains("rustc4-review.json: not a review: "));
    assert!(failed(&mut server, "reply", json!({ "thread": 1, "text": "Hi" })).contains("not a review"));
    // The model is still there to ask about.
    assert!(!tool(&mut server, "views", json!({})).1);
}

/// What the reviewer does, as the page would through `serve`.
fn reviewer(dir: &std::path::Path, changes: &[Change]) {
    review::change(&dir.join("rustc4-review.json"), changes).unwrap();
}

fn writes(thread: u32, text: &str) -> Change {
    Change::Reply { thread, author: Author::Reviewer, text: text.into() }
}

#[test]
fn waiting_for_the_reviewer_gives_what_they_sent_once() {
    let (dir, mut server) = reviewed("mcp-await");
    tool(&mut server, "comment", json!({ "view": "index", "on": "b", "text": "One service or two?" }));
    // Asked without waiting: nothing came.
    let nothing = "The reviewer has sent nothing in 25 minutes. Call await_review again to keep waiting.";
    assert_eq!(tool(&mut server, "await_review", json!({})), (nothing.into(), false));
    assert_eq!(
        tool(&mut server, "await_review", json!({ "minutes": 1 })).0,
        "The reviewer has sent nothing in 1 minute. Call await_review again to keep waiting."
    );

    // Written is not sent.
    reviewer(&dir, &[writes(1, "Two.")]);
    assert_eq!(tool(&mut server, "await_review", json!({})).0, nothing);
    assert!(!tool(&mut server, "comments", json!({})).0.contains("Two."));

    reviewer(&dir, &[Change::Send]);
    let (text, failed) = tool(&mut server, "await_review", json!({}));
    assert!(!failed);
    assert!(text.starts_with("The reviewer sent 1 comment in 1 thread:\n\n#1, on b (“API”) in view index. Waiting for the agent.\n  agent: One service or two?\n  reviewer (new): Two.\n\nFor each thread, change the model"), "{text}");
    assert!(text.ends_with("call await_review again."), "{text}");
    // Told once: it is the agent's now, and the file says so.
    assert_eq!(tool(&mut server, "await_review", json!({})).0, nothing);
    assert!(!std::fs::read_to_string(dir.join("rustc4-review.json")).unwrap().contains("delivery"));
    assert!(tool(&mut server, "comments", json!({})).0.contains("\n  reviewer: Two."));

    // A file that is not a review: said, not waited on.
    std::fs::write(dir.join("rustc4-review.json"), "oops").unwrap();
    let (text, failed) = tool(&mut server, "await_review", json!({}));
    assert!(failed && text.contains("not a review"), "{text}");
}

#[test]
fn a_call_waits_while_the_rest_is_answered() {
    let (dir, mut server) = reviewed("mcp-await-steps");
    server.tell = Duration::ZERO;
    tool(&mut server, "comment", json!({ "view": "index", "text": "Is this all?" }));
    let mut waiting = None;
    let call = |id: u32, name: &str, meta: Value| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "_meta": meta } })
            .to_string()
    };
    let parsed = |replies: Vec<String>| -> Vec<Value> {
        replies.iter().map(|r| serde_json::from_str(r).unwrap()).collect()
    };

    // The call is not answered; the client that asked is told it waits.
    let replies =
        parsed(server.step(&call(1, "await_review", json!({ "progressToken": "t1" })), &mut waiting));
    assert!(waiting.is_some());
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["method"], "notifications/progress");
    assert_eq!(replies[0]["params"]["progressToken"], "t1");
    assert_eq!(replies[0]["params"]["message"], "Waiting for the reviewer to send comments");
    // Other calls are answered meanwhile; a second wait is refused.
    let replies = parsed(server.step(&call(2, "views", json!({})), &mut waiting));
    assert_eq!(replies[0]["id"], 2);
    assert!(replies[0]["result"]["content"][0]["text"].as_str().unwrap().starts_with("- index: Landscape"));
    let replies = parsed(server.step(&call(3, "await_review", json!({})), &mut waiting));
    assert_eq!(replies[0]["id"], 3);
    assert_eq!(replies[0]["result"]["isError"], true);
    assert!(waiting.is_some());

    // The reviewer sends: the next look answers the call that waited.
    reviewer(&dir, &[writes(1, "Yes."), Change::Send]);
    let replies = parsed(server.step("", &mut waiting));
    server.delivered();
    assert!(waiting.is_none());
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["id"], 1);
    let text = replies[0]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("reviewer (new): Yes."), "{text}");

    // A call the client cancels is dropped, and never answered.
    assert!(server.step(&call(4, "await_review", json!({})), &mut waiting).is_empty());
    let other = r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":9}}"#;
    assert!(server.step(other, &mut waiting).is_empty() && waiting.is_some());
    let cancel = r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":4}}"#;
    assert!(server.step(cancel, &mut waiting).is_empty() && waiting.is_none());
    reviewer(&dir, &[writes(1, "And more."), Change::Send]);
    assert!(server.step("", &mut waiting).is_empty());
    // What was sent is still there for the next call.
    assert!(tool(&mut server, "await_review", json!({})).0.contains("reviewer (new): And more."));
}

#[test]
fn a_client_that_does_not_ask_is_not_told() {
    let call = |token: Value, args: Value| Waiting::new(json!(1), &token, &args);
    let mut quiet = call(Value::Null, json!({}));
    assert_eq!(quiet.limit, QUIET_WAIT);
    assert_eq!(quiet.still(Duration::from_secs(60), Duration::from_secs(20)), None);
    let mut told = call(json!(7), json!({}));
    assert_eq!(told.limit, TOLD_WAIT);
    // Every so often, not at every look.
    assert_eq!(told.still(Duration::from_secs(19), Duration::from_secs(20)), None);
    let first: Value =
        serde_json::from_str(&told.still(Duration::from_secs(20), Duration::from_secs(20)).unwrap()).unwrap();
    assert_eq!(
        (first["params"]["progressToken"].clone(), first["params"]["progress"].clone()),
        (json!(7), json!(20))
    );
    assert_eq!(told.still(Duration::from_secs(39), Duration::from_secs(20)), None);
    assert!(told.still(Duration::from_secs(40), Duration::from_secs(20)).is_some());
    // As long as asked, up to a day.
    assert_eq!(call(json!(7), json!({ "minutes": 5 })).limit, Duration::from_secs(300));
    assert_eq!(call(Value::Null, json!({ "minutes": 99999 })).limit, Duration::from_secs(24 * 3600));
}

/// The server on its own thread, as a client has it: lines in, lines out.
#[test]
fn a_waiting_call_is_answered_over_the_wire_when_the_reviewer_sends() {
    let (dir, server) = reviewed("mcp-await-wire");
    let (from_client, mut to_server) = std::io::pipe().unwrap();
    let (from_server, mut to_client) = std::io::pipe().unwrap();
    let running =
        std::thread::spawn(move || server.run(std::io::BufReader::new(from_client), &mut to_client));
    let mut replies = std::io::BufReader::new(from_server);
    let mut next = || -> Value {
        let mut line = String::new();
        assert!(replies.read_line(&mut line).unwrap() > 0, "the server stopped");
        serde_json::from_str(&line).unwrap()
    };
    let call = |id: u32, name: &str, arguments: Value| {
        let params = json!({ "name": name, "arguments": arguments });
        format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params }))
    };

    to_server
        .write_all(call(1, "comment", json!({ "view": "index", "text": "Is this all?" })).as_bytes())
        .unwrap();
    assert_eq!(next()["id"], 1);
    to_server.write_all(call(2, "await_review", json!({})).as_bytes()).unwrap();
    // Still answering while it waits.
    to_server.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n").unwrap();
    assert_eq!(next()["id"], 3);
    reviewer(&dir, &[writes(1, "No: add the warehouse."), Change::Send]);
    let answer = next();
    assert_eq!(answer["id"], 2);
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("reviewer (new): No: add the warehouse."), "{text}");

    // The client goes away while a call waits: so does the server.
    to_server.write_all(call(4, "await_review", json!({})).as_bytes()).unwrap();
    drop(to_server);
    running.join().unwrap();
}

#[test]
fn says_what_differs_from_the_design_last_accepted() {
    let (dir, mut server) = reviewed("mcp-changes");
    let (text, failed) = tool(&mut server, "changes", json!({}));
    assert!(!failed && text.starts_with("No design has been accepted yet"), "{text}");

    // As `serve --review` keeps it when it first shows the model.
    let sources = crate::read_sources(std::slice::from_ref(&dir)).unwrap();
    review::accept(&dir.join("rustc4-review.json"), &sources).unwrap();
    assert_eq!(tool(&mut server, "changes", json!({})).0, "No view differs from what it was.");

    let model = std::fs::read_to_string(dir.join("m.c4")).unwrap();
    std::fs::write(dir.join("m.c4"), model.replace("'API'", "'Gateway'")).unwrap();
    assert_eq!(
        tool(&mut server, "changes", json!({})).0,
        "1 thing differs from what it was, in 1 view:\n- changed: b (Gateway): title. In view index."
    );
    // The reviewer accepts: news for a call that waits, once.
    reviewer(&dir, &[Change::Accept { design: String::new() }]);
    let (text, _) = tool(&mut server, "await_review", json!({}));
    assert_eq!(
        text,
        "The reviewer accepted the design as it stands. What you change from here is shown to them against it.\n\nNothing is asked of you. Call await_review again if the review goes on."
    );
    assert!(tool(&mut server, "await_review", json!({})).0.starts_with("The reviewer has sent nothing"));

    // What is kept there is not a design: said, and the rest still answers.
    std::fs::write(dir.join("rustc4-baseline.json"), "oops").unwrap();
    let (text, failed) = tool(&mut server, "changes", json!({}));
    assert!(failed && text.contains("rustc4-baseline.json: not a bundle"), "{text}");
    assert!(!tool(&mut server, "views", json!({})).1);
}

#[test]
fn what_was_sent_is_seen_only_once_its_answer_has_gone_out() {
    let (dir, mut server) = reviewed("mcp-await-delivery");
    tool(&mut server, "comment", json!({ "view": "index", "text": "Is this all?" }));
    reviewer(&dir, &[writes(1, "No."), Change::Send]);
    let call = Waiting::new(json!(1), &Value::Null, &json!({}));
    let kept = || std::fs::read_to_string(dir.join("rustc4-review.json")).unwrap();

    // Answered, and the answer never went out: it is told again.
    assert!(server.look(&call, Duration::ZERO).unwrap().contains("reviewer (new): No."));
    server.told = None;
    assert!(kept().contains(r#""delivery": "sent""#));
    assert!(server.look(&call, Duration::ZERO).unwrap().contains("reviewer (new): No."));

    // More is sent before the answer is out: nothing is marked, and the
    // next answer has both.
    reviewer(&dir, &[writes(1, "Add the warehouse."), Change::Send]);
    server.delivered();
    let both = server.look(&call, Duration::ZERO).unwrap();
    assert!(
        both.contains("reviewer (new): No.") && both.contains("reviewer (new): Add the warehouse."),
        "{both}"
    );

    // Something written and not sent meanwhile is no reason to tell it again.
    reviewer(&dir, &[writes(1, "Still thinking")]);
    server.delivered();
    assert!(!kept().contains(r#""delivery": "sent""#));
    assert!(kept().contains(r#""delivery": "draft""#));
    assert!(server.look(&call, Duration::ZERO).is_none());
}

#[test]
fn a_thread_the_reviewer_has_not_sent_is_not_the_agents_to_know() {
    let (dir, mut server) = reviewed("mcp-unsent-thread");
    tool(&mut server, "comment", json!({ "view": "index", "text": "Is this all?" }));
    // A thread of the reviewer's own, not sent yet.
    let unsent = Change::Comment {
        proposal: None,
        view: "index".into(),
        on: c4_review::Subject::View,
        about: "Landscape".into(),
        author: Author::Reviewer,
        text: "Thinking aloud".into(),
    };
    reviewer(&dir, &[unsent]);
    let (text, failed) = tool(&mut server, "reply", json!({ "thread": 2, "text": "Hello" }));
    assert!(failed);
    assert_eq!(text, "There is no thread 2. There are: 1.");
    assert_eq!(review::read(&dir.join("rustc4-review.json")).unwrap().thread(2).unwrap().messages.len(), 1);
    // Sent, it is.
    reviewer(&dir, &[Change::Send]);
    assert!(!tool(&mut server, "reply", json!({ "thread": 2, "text": "Hello" })).1);
}

#[test]
fn proposal_comments_resolve_against_their_own_model_and_keep_their_scope() {
    let (dir, mut server) = reviewed("proposal-review");
    let plan = dir.join("proposal.c4");
    std::fs::write(&plan, "diff plan { add { queue = box 'Queue' } }").unwrap();
    let args = json!({"view":"index","on":"queue","proposal":"plan","text":"Queue?"});
    let (answer, failed) = tool(&mut server, "comment", args.clone());
    assert!(!failed && answer.contains("proposal plan"), "{answer}");
    reviewer(&dir, &[writes(1, "Yes"), Change::SendProposal { proposal: "plan".into() }]);
    let (report, failed) = tool(&mut server, "comments", json!({}));
    assert!(!failed && report.contains("proposal plan, on queue") && report.contains("Yes"), "{report}");
    std::fs::write(&plan, "model { queue = box 'Queue' }").unwrap();
    let (report, _) = tool(&mut server, "comments", json!({}));
    assert!(report.contains("proposal plan, was on queue"), "{report}");
    assert!(tool(&mut server, "comment", args).1);
}

#[test]
fn refresh_clears_include_errors_even_when_sources_are_unchanged() {
    let root = crate::tests::scratch("mcp-missing-include");
    std::fs::write(root.join("m.c4"), "model {}").unwrap();
    std::fs::write(root.join(".likec4rc"), r#"{"name":"shop","include":{"paths":["more"]}}"#).unwrap();
    let mut server = Server::new(vec![root.clone()], None);
    assert!(server.workspace.errors().any(|d| d.message.contains("include.paths")));
    std::fs::create_dir(root.join("more")).unwrap();
    server.refresh();
    assert_eq!(server.workspace.errors().count(), 0);
}
