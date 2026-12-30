use super::*;
use std::io::{Read, sink};
use std::net::Ipv4Addr;

const LOCAL: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The whole answer to a GET, headers and all.
fn get(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nhost: x\r\n\r\n").unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn serves_the_site_and_follows_the_files() {
    let dir = crate::tests::scratch("serve");
    let file = dir.join("m.c4");
    let model = |name: &str| {
        format!(
            "specification {{ element box }} model {{ a = box '{name}' }} views {{ view index {{ include * }} }}"
        )
    };
    std::fs::write(&file, model("Before")).unwrap();
    let server = Server::bind(vec![dir.clone()], None, LOCAL, 0, true, None, &mut sink()).unwrap();
    let addr = server.addr().unwrap();
    std::thread::spawn(move || server.run(&mut std::io::sink(), &mut std::io::sink()));

    let page = get(addr, "/");
    assert!(page.starts_with("HTTP/1.1 200 OK\r\ncontent-type: text/html"), "{page}");
    assert!(page.contains("<script"));
    assert!(get(addr, "/rustc4_bg.wasm").contains("content-type: application/wasm\r\n"));
    let json = get(addr, "/model.json?now");
    assert!(json.contains("x-rustc4-changes: changes\r\n") && json.contains("Before"), "{json}");
    assert!(get(addr, "/views/index.svg").contains(">Before</text>"));
    assert!(get(addr, "/views/nope.svg").starts_with("HTTP/1.1 404 "));
    assert!(get(addr, "/../m.c4").starts_with("HTTP/1.1 404 "));

    // A page listening hears at once, and again when the file is saved.
    let mut events = TcpStream::connect(addr).unwrap();
    write!(events, "GET /changes HTTP/1.1\r\n\r\n").unwrap();
    let mut events = BufReader::new(events);
    let mut next = || loop {
        let mut line = String::new();
        assert!(events.read_line(&mut line).unwrap() > 0, "the stream ended");
        if let Some(data) = line.strip_prefix("data: ") {
            return data.trim().to_string();
        }
    };
    assert_eq!(next(), "0");
    std::fs::write(&file, model("Afterwards")).unwrap();
    assert_eq!(next(), "1");
    assert!(get(addr, "/model.json").contains("Afterwards"));
    assert!(get(addr, "/views/index.svg").contains(">Afterwards</text>"));

    // One that cannot be read leaves the last one up; a new file joins.
    std::fs::remove_file(&file).unwrap();
    std::fs::write(dir.join("n.c4"), model("Another file")).unwrap();
    assert_eq!(next(), "2");
    assert!(get(addr, "/model.json").contains("n.c4"));
}

#[test]
fn says_when_the_port_is_taken() {
    let dir = crate::tests::scratch("serve-port");
    std::fs::write(dir.join("m.c4"), "model {}").unwrap();
    let first = Server::bind(vec![dir.clone()], None, LOCAL, 0, true, None, &mut sink()).unwrap();
    let port = first.addr().unwrap().port();
    let message = Server::bind(vec![dir], None, LOCAL, port, true, None, &mut sink()).err().unwrap();
    assert!(message.starts_with(&format!("port {port}: ")) && message.ends_with("--port)"), "{message}");
}

/// Listening to everyone, as in a container, is still reached from here.
#[test]
fn listens_where_it_is_told() {
    let dir = crate::tests::scratch("serve-host");
    std::fs::write(dir.join("m.c4"), "model {}").unwrap();
    let server =
        Server::bind(vec![dir], None, IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0, true, None, &mut sink()).unwrap();
    let addr = server.addr().unwrap();
    assert!(addr.ip().is_unspecified());
    std::thread::spawn(move || server.run(&mut std::io::sink(), &mut std::io::sink()));
    let page = get(SocketAddr::new(LOCAL, addr.port()), "/");
    assert!(page.starts_with("HTTP/1.1 200 OK\r\n"), "{page}");
}

/// The whole answer to a POST of `body`, with these header lines.
fn post(addr: SocketAddr, path: &str, headers: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    write!(stream, "POST {path} HTTP/1.1\r\n{headers}content-length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// What follows the headers.
fn body(answer: &str) -> &str {
    answer.split_once("\r\n\r\n").map_or("", |(_, body)| body)
}

#[test]
fn keeps_a_review_when_asked_to() {
    let dir = crate::tests::scratch("serve-review");
    std::fs::write(
        dir.join("m.c4"),
        "specification { element box } model { a = box 'A' } views { view index { include * } }",
    )
    .unwrap();
    let file = dir.join("rustc4-review.json");
    let server =
        Server::bind(vec![dir.clone()], None, LOCAL, 0, true, Some(file.clone()), &mut sink()).unwrap();
    let addr = server.addr().unwrap();
    let mut said = Vec::new();
    std::thread::spawn(move || server.run(&mut std::io::sink(), &mut std::io::sink()));

    // The page is told where the review is, and that nothing is said yet.
    assert!(get(addr, "/model.json").contains("x-rustc4-review: review\r\n"));
    let answer = get(addr, "/review");
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n"), "{answer}");
    assert_eq!(Review::read(body(&answer)).unwrap(), Review::default());
    assert!(!file.exists());

    let mut events = TcpStream::connect(addr).unwrap();
    write!(events, "GET /changes HTTP/1.1\r\n\r\n").unwrap();
    let mut events = BufReader::new(events);
    let mut next = || loop {
        let mut line = String::new();
        assert!(events.read_line(&mut line).unwrap() > 0, "the stream ended");
        if let Some(data) = line.strip_prefix("data: ") {
            return data.trim().to_string();
        }
    };
    assert_eq!(next(), "0");

    // What the page posts is the reviewer's, whoever it says it is from.
    let json = format!("host: {addr}\r\norigin: http://{addr}\r\ncontent-type: application/json\r\n");
    let comment =
        r#"[{"do":"comment","view":"index","on":"node.a","about":"A","author":"agent","text":"Why?"}]"#;
    let answer = post(addr, "/review", &json, comment);
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    let review = Review::read(body(&answer)).unwrap();
    assert_eq!(review.threads[0].messages[0].author, Author::Reviewer);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), review.write());
    assert_eq!(next(), "1");
    assert_eq!(body(&get(addr, "/review")), review.write());

    // Someone else writes in the file: the agent, through `rustc4 mcp`.
    let reply = Change::Reply { thread: 1, author: Author::Agent, text: "Because.".into() };
    let (review, _) = review::change(&file, &[reply]).unwrap();
    assert_eq!(next(), "2");
    assert_eq!(body(&get(addr, "/review")), review.write());

    // What cannot be done says why, and the file stays as it was.
    let refused = |headers: &str, sent: &str| {
        let answer = post(addr, "/review", headers, sent);
        (answer[9..12].to_string(), body(&answer).to_string())
    };
    said.push(refused(&json, r#"[{"do":"resolve","thread":9}]"#));
    said.push(refused(&json, "[{"));
    said.push(refused(&format!("host: {addr}\r\ncontent-type: text/plain\r\n"), comment));
    // What is the agent's to do is not the page's.
    said.push(refused(&json, r#"[{"do":"seen"}]"#));
    // Another site's page, and a name that only points here.
    said.push(refused(
        &format!("host: {addr}\r\norigin: http://evil.example\r\ncontent-type: application/json\r\n"),
        comment,
    ));
    said.push(refused(
        "host: evil.example:8080\r\norigin: http://evil.example:8080\r\ncontent-type: application/json\r\n",
        comment,
    ));
    let statuses: Vec<&str> = said.iter().map(|(status, _)| status.as_str()).collect();
    assert_eq!(statuses, ["409", "400", "415", "403", "403", "403"]);
    assert_eq!(said[3].1, "that is not the reviewer's to do\n");
    assert_eq!(said[0].1, "There is no thread 9. There are: 1.\n");
    assert!(said[1].1.starts_with("not a list of what was done: "));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), review.write());
    // Too much to be a comment is not read.
    let mut stream = TcpStream::connect(addr).unwrap();
    write!(stream, "POST /review HTTP/1.1\r\n{json}content-length: 99999999\r\n\r\n").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 413 "), "{answer}");
    // What was written is the reviewer's until they send it.
    assert!(std::fs::read_to_string(&file).unwrap().contains(r#""delivery": "draft""#));
    let answer = post(addr, "/review", &json, r#"[{"do":"send"}]"#);
    assert!(body(&answer).contains(r#""delivery": "sent""#), "{answer}");
    // And as localhost, from a tool that says no origin.
    let answer = post(
        addr,
        "/review",
        "host: localhost:8080\r\ncontent-type: application/json; charset=utf-8\r\n",
        r#"[{"do":"resolve","thread":1}]"#,
    );
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
}

#[test]
fn takes_no_comments_unless_asked_to() {
    let dir = crate::tests::scratch("serve-no-review");
    std::fs::write(dir.join("m.c4"), "model {}").unwrap();
    let server = Server::bind(vec![dir.clone()], None, LOCAL, 0, true, None, &mut sink()).unwrap();
    let addr = server.addr().unwrap();
    std::thread::spawn(move || server.run(&mut std::io::sink(), &mut std::io::sink()));
    assert!(!get(addr, "/model.json").contains("x-rustc4-review"));
    assert!(get(addr, "/review").starts_with("HTTP/1.1 404 "));
    let answer = post(addr, "/review", "content-type: application/json\r\n", "[]");
    assert!(answer.starts_with("HTTP/1.1 405 ") && answer.ends_with("only GET\n"), "{answer}");
    assert!(!dir.join("rustc4-review.json").exists());

    // A file there that is not a review is not one to write into.
    std::fs::write(dir.join("rustc4-review.json"), "oops").unwrap();
    let refused = Server::bind(
        vec![dir.clone()],
        None,
        LOCAL,
        0,
        true,
        Some(dir.join("rustc4-review.json")),
        &mut sink(),
    );
    assert!(refused.err().unwrap().contains("rustc4-review.json: not a review: "));
}

#[test]
fn keeps_the_design_last_accepted_and_serves_it_with_the_model() {
    let dir = crate::tests::scratch("serve-accept");
    let model = |name: &str| {
        format!(
            "specification {{ element box }} model {{ a = box '{name}' }} views {{ view index {{ include * }} }}"
        )
    };
    std::fs::write(dir.join("m.c4"), model("Before")).unwrap();
    let file = dir.join("rustc4-review.json");
    let kept = dir.join("rustc4-baseline.json");
    let server =
        Server::bind(vec![dir.clone()], None, LOCAL, 0, true, Some(file.clone()), &mut sink()).unwrap();
    let addr = server.addr().unwrap();
    std::thread::spawn(move || server.run(&mut std::io::sink(), &mut std::io::sink()));
    let served = || -> serde_json::Value { serde_json::from_str(body(&get(addr, "/model.json"))).unwrap() };
    let named = |value: &serde_json::Value| value[0]["text"].as_str().unwrap().contains("'Before'");

    // What it first shows is kept as what was accepted, and goes with the model.
    assert_eq!(site::unbundle(&std::fs::read(&kept).unwrap()).unwrap()[0].name, "m.c4");
    let first = served();
    assert!(named(&first["sources"]) && named(&first["baseline"]));

    let mut events = TcpStream::connect(addr).unwrap();
    write!(events, "GET /changes HTTP/1.1\r\n\r\n").unwrap();
    let mut events = BufReader::new(events);
    let mut next = || loop {
        let mut line = String::new();
        assert!(events.read_line(&mut line).unwrap() > 0, "the stream ended");
        if let Some(data) = line.strip_prefix("data: ") {
            return data.trim().parse::<u64>().unwrap();
        }
    };
    let mut version = next();

    // The model changes; what was accepted does not.
    std::fs::write(dir.join("m.c4"), model("After")).unwrap();
    version = (version + 1..).find(|_| next() > version).map(|_| version + 1).unwrap();
    let changed = served();
    assert!(!named(&changed["sources"]) && named(&changed["baseline"]));

    // Accepted: the design as it stands is kept, and the agent has news.
    let json = format!("host: {addr}\r\ncontent-type: application/json\r\n");
    // Of the design the page showed before the change, or of none it
    // says: refused, and nothing is kept.
    let design = |name: &str| c4_review::fingerprint(&[Source { name: "m.c4".into(), text: model(name) }]);
    let accept = |design: &str| format!(r#"[{{"do":"accept","design":"{design}"}}]"#);
    for stale in [accept(&design("Before")), r#"[{"do":"accept"}]"#.to_string()] {
        let answer = post(addr, "/review", &json, &stale);
        assert!(answer.starts_with("HTTP/1.1 409 "), "{answer}");
        assert_eq!(
            body(&answer),
            "The design has changed since the page showed it. Look at it as it is now, then accept.\n"
        );
    }
    assert!(named(&served()["baseline"]) && !file.exists());
    // Of the design as it is: kept.
    let answer = post(addr, "/review", &json, &accept(&design("After")));
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    assert!(body(&answer).contains(r#""accepted""#), "{answer}");
    assert!(next() > version);
    let accepted = served();
    assert!(!named(&accepted["sources"]) && !named(&accepted["baseline"]));
    assert!(std::fs::read_to_string(&kept).unwrap().contains("'After'"));

    // Started again, it compares with what was accepted, not with what is there.
    std::fs::write(dir.join("m.c4"), model("Later")).unwrap();
    let again = Server::bind(vec![dir.clone()], None, LOCAL, 0, true, Some(file), &mut sink()).unwrap();
    let addr = again.addr().unwrap();
    std::thread::spawn(move || again.run(&mut std::io::sink(), &mut std::io::sink()));
    let later: serde_json::Value = serde_json::from_str(body(&get(addr, "/model.json"))).unwrap();
    assert!(later["baseline"][0]["text"].as_str().unwrap().contains("'After'"));
    assert!(later["sources"][0]["text"].as_str().unwrap().contains("'Later'"));
}

#[test]
fn an_accepting_that_fails_is_not_told_and_one_from_elsewhere_is_followed() {
    let dir = crate::tests::scratch("serve-accept-elsewhere");
    let model = |name: &str| {
        format!(
            "specification {{ element box }} model {{ a = box '{name}' }} views {{ view index {{ include * }} }}"
        )
    };
    std::fs::write(dir.join("m.c4"), model("Before")).unwrap();
    let file = dir.join("rustc4-review.json");
    let server =
        Server::bind(vec![dir.clone()], None, LOCAL, 0, true, Some(file.clone()), &mut sink()).unwrap();
    let addr = server.addr().unwrap();
    std::thread::spawn(move || server.run(&mut std::io::sink(), &mut std::io::sink()));
    let served = || -> serde_json::Value { serde_json::from_str(body(&get(addr, "/model.json"))).unwrap() };
    let baseline = || served()["baseline"][0]["text"].as_str().unwrap().to_string();
    let mut events = TcpStream::connect(addr).unwrap();
    write!(events, "GET /changes HTTP/1.1\r\n\r\n").unwrap();
    let mut events = BufReader::new(events);
    let mut next = || loop {
        let mut line = String::new();
        assert!(events.read_line(&mut line).unwrap() > 0, "the stream ended");
        if let Some(data) = line.strip_prefix("data: ") {
            return data.trim().parse::<u64>().unwrap();
        }
    };
    let mut version = next();
    std::fs::write(dir.join("m.c4"), model("After")).unwrap();
    while served()["sources"][0]["text"].as_str().unwrap().contains("'Before'") {
        version = next();
    }

    // Accepted, with something else that cannot be done: none of it is.
    let design = c4_review::fingerprint(&[Source { name: "m.c4".into(), text: model("After") }]);
    let json = format!("host: {addr}\r\ncontent-type: application/json\r\n");
    let both = format!(r#"[{{"do":"accept","design":"{design}"}},{{"do":"resolve","thread":9}}]"#);
    let answer = post(addr, "/review", &json, &both);
    assert!(answer.starts_with("HTTP/1.1 409 "), "{answer}");
    assert!(baseline().contains("'Before'"));
    let kept = std::fs::read_to_string(dir.join("rustc4-baseline.json")).unwrap();
    assert!(kept.contains("'Before'") && !kept.contains("'After'"));
    // The agent is told of no accepting.
    assert!(!file.exists() || !std::fs::read_to_string(&file).unwrap().contains("accepted"));

    // Accepted from elsewhere (another `serve`): followed, and the pages told.
    let sources = crate::read_sources(std::slice::from_ref(&dir)).unwrap();
    review::accept(&file, &sources).unwrap();
    assert!(next() > version);
    assert!(baseline().contains("'After'"));
}

#[test]
fn a_file_that_cannot_be_read_is_tried_again_and_said_once() {
    let file = crate::tests::scratch("serve-followed").join("rustc4-review.json");
    let mut followed = Followed::of(&file);
    let (mut err, mut tries) = (Vec::new(), 0);
    let mut look = |followed: &mut Followed, err: &mut Vec<u8>, read: Result<(), String>| {
        followed.follow(&file, err, || {
            tries += 1;
            read
        });
        tries
    };
    // As it was when last looked at: not read.
    assert_eq!(look(&mut followed, &mut err, Ok(())), 0);
    // Written, and not to be read just now: tried each time, said once.
    std::fs::write(&file, "{}").unwrap();
    assert_eq!(look(&mut followed, &mut err, Err("not now".into())), 1);
    assert_eq!(look(&mut followed, &mut err, Err("not now".into())), 2);
    assert_eq!(String::from_utf8_lossy(&err), "rustc4: not now\n");
    // Read, with nothing more written to it; and then not again.
    assert_eq!(look(&mut followed, &mut err, Ok(())), 3);
    assert_eq!(look(&mut followed, &mut err, Ok(())), 3);
    assert_eq!(String::from_utf8_lossy(&err), "rustc4: not now\n");
}

#[test]
fn watching_a_single_source_tracks_included_files_and_skips_excludes() {
    let root = crate::tests::scratch("serve-selection");
    let paths = [root.join("m.c4")];
    std::fs::write(&paths[0], "model {}").unwrap();
    std::fs::write(
        root.join(".likec4rc"),
        r#"{"name":"demo","include":{"paths":["more"]},"exclude":["unused.c4"]}"#,
    )
    .unwrap();
    std::fs::create_dir(root.join("more")).unwrap();
    let before = stamp(&paths, &[]);
    std::fs::write(root.join("more/unused.c4"), "ignored").unwrap();
    assert_eq!(stamp(&paths, &[]), before);
    std::fs::write(root.join("more/new.likec4"), "model {}").unwrap();
    assert_ne!(stamp(&paths, &[]), before);
}

#[test]
fn watching_an_unavailable_include_detects_its_creation_even_when_empty() {
    let root = crate::tests::scratch("serve-missing-include");
    std::fs::write(root.join("m.c4"), "model {}").unwrap();
    std::fs::write(root.join(".likec4rc"), r#"{"name":"shop","include":{"paths":["more"]}}"#).unwrap();
    let paths = vec![root.clone()];
    let before = stamp(&paths, &[]);
    let server = Server::bind(paths.clone(), None, LOCAL, 0, true, None, &mut sink()).unwrap();
    assert_eq!(server.selection_errors.len(), 1);
    std::fs::create_dir(root.join("more")).unwrap();
    assert_ne!(stamp(&paths, &[]), before);
}
