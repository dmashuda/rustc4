use super::*;

const URI: &str = "file:///work/a%20model/shop.c4";

fn note(server: &mut Server, method: &str, params: Value) -> Vec<Value> {
    let (out, exit) = server.handle(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    assert!(!exit);
    out
}

fn request(server: &mut Server, id: u32, method: &str, params: Value) -> Value {
    let (out, _) = server.handle(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
    out.into_iter().find(|m| m["id"] == id).expect("a reply")
}

/// A server with no folders, so only what is open is the model.
fn started() -> Server {
    let mut server = Server::new(Vec::new());
    let reply = request(&mut server, 1, "initialize", json!({ "capabilities": {}, "rootUri": null }));
    assert_eq!(reply["result"]["capabilities"]["textDocumentSync"]["change"], 1);
    assert_eq!(reply["result"]["capabilities"]["documentSymbolProvider"], true);
    assert!(note(&mut server, "initialized", json!({})).is_empty());
    server
}

fn open(server: &mut Server, uri: &str, text: &str) -> Vec<Value> {
    note(
        server,
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "c4", "version": 1, "text": text } }),
    )
}

const TEXT: &str = "specification { element system }
model {
  shop = system 'Shop' {
    api = system
  }
  shop.api -> nowhere
}
views {
  view index { include * }
}
";

#[test]
fn problems_are_published_as_they_are_typed() {
    let mut server = started();
    let out = open(&mut server, URI, TEXT);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0]["method"], "textDocument/publishDiagnostics");
    // The editor's own URI, as it was given.
    assert_eq!(out[0]["params"]["uri"], URI);
    let d = &out[0]["params"]["diagnostics"][0];
    assert_eq!(d["severity"], 1);
    assert_eq!(d["source"], "rustc4");
    assert!(d["message"].as_str().unwrap().contains("nowhere"));
    // Lines from 0; 'nowhere' underlined.
    assert_eq!(
        d["range"],
        json!({ "start": { "line": 5, "character": 14 }, "end": { "line": 5, "character": 21 } })
    );

    // The same problems are not sent again.
    let edited = TEXT.replace("{ include * }", "{ include *  }");
    let changed =
        json!({ "textDocument": { "uri": URI, "version": 2 }, "contentChanges": [{ "text": edited }] });
    assert!(note(&mut server, "textDocument/didChange", changed).is_empty());

    // Fixed: told there are none.
    let fixed = TEXT.replace("nowhere", "shop");
    let changed =
        json!({ "textDocument": { "uri": URI, "version": 3 }, "contentChanges": [{ "text": fixed }] });
    let out = note(&mut server, "textDocument/didChange", changed);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0]["params"]["diagnostics"], json!([]));
}

#[test]
fn a_problem_in_another_file_is_published_for_that_file() {
    let mut server = started();
    open(&mut server, "file:///w/spec.c4", "specification { element system }\nmodel { a = system }\n");
    let out = open(&mut server, "file:///w/b.c4", "model {\n  b = system\n  b -> a\n  b -> c\n}\n");
    let uris: Vec<_> = out.iter().map(|m| m["params"]["uri"].as_str().unwrap()).collect();
    assert_eq!(uris, ["file:///w/b.c4"]);
    // Closing the file takes it out of the model, and its problems with it.
    let out =
        note(&mut server, "textDocument/didClose", json!({ "textDocument": { "uri": "file:///w/b.c4" } }));
    assert_eq!(out, [publish("file:///w/b.c4", json!([]))]);
}

#[test]
fn the_outline_of_a_file() {
    let mut server = started();
    open(&mut server, URI, TEXT);
    let reply =
        request(&mut server, 2, "textDocument/documentSymbol", json!({ "textDocument": { "uri": URI } }));
    let symbols = reply["result"].as_array().unwrap();
    let names: Vec<_> =
        symbols.iter().map(|s| (s["name"].as_str().unwrap(), s["kind"].as_u64().unwrap())).collect();
    assert_eq!(names, [("shop", 5), ("index", 11)]);
    assert_eq!(symbols[0]["detail"], "system · Shop");
    assert_eq!(
        symbols[0]["range"],
        json!({ "start": { "line": 2, "character": 0 }, "end": { "line": 4, "character": 3 } })
    );
    assert_eq!(
        symbols[0]["selectionRange"],
        json!({ "start": { "line": 2, "character": 2 }, "end": { "line": 2, "character": 6 } })
    );
    assert_eq!(symbols[0]["children"][0]["name"], "api");
    // A file it does not know has nothing in it.
    let reply = request(
        &mut server,
        3,
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": "file:///x.c4" } }),
    );
    assert_eq!(reply["result"], json!([]));
}

#[test]
fn columns_are_counted_in_utf16() {
    let lines = ["  '😀' -> x"];
    assert_eq!(position(&lines, (1, 5)), json!({ "line": 0, "character": 5 }));
    assert_eq!(position(&lines, (1, 3)), json!({ "line": 0, "character": 2 }));
}

#[test]
fn the_folders_are_read() {
    let examples = std::path::absolute("examples").unwrap();
    let mut server = Server::new(Vec::new());
    let folder = path_uri(&drive(crate::slashed(&examples.display().to_string(), std::path::MAIN_SEPARATOR)));
    request(
        &mut server,
        1,
        "initialize",
        json!({ "workspaceFolders": [{ "uri": folder, "name": "examples" }] }),
    );
    assert!(!server.disk.is_empty());
    assert!(!server.workspace.model.elements.is_empty());
    // An open file is the one on disk, with the editor's text.
    let file = &server.disk[0].name.clone();
    let uri = path_uri(file);
    assert_eq!(uri_name(&uri), *file);
    let count = server.sources.len();
    open(&mut server, &uri, "model {\n  oops\n}\n");
    assert_eq!(server.sources.len(), count);
    assert!(server.published.contains_key(&uri), "{:?}", server.published.keys());
}

#[test]
fn uris_and_names() {
    assert_eq!(uri_name("file:///work/a%20model/shop.c4"), "/work/a model/shop.c4");
    assert_eq!(uri_name("file:///c%3A/Users/x.c4"), "c:/Users/x.c4");
    assert_eq!(uri_name("file:///C:/Users/x.c4"), "c:/Users/x.c4");
    assert_eq!(uri_name("untitled:Untitled-1"), "untitled:Untitled-1");
    assert_eq!(path_uri("/work/a model/shop.c4"), "file:///work/a%20model/shop.c4");
    assert_eq!(path_uri("c:/Users/x.c4"), "file:///c%3A/Users/x.c4");
    assert_eq!(uri_name(&path_uri("/a/ünï.c4")), "/a/ünï.c4");
    assert_eq!(drive("C:/x".into()), "c:/x");
}

#[test]
fn messages_are_framed() {
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"shutdown"}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;
    let ping = r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#;
    let input = format!(
        "Content-Length: {}\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{body}Content-Length: {}\r\n\r\n{exit}Content-Length: {}\r\n\r\n{ping}",
        body.len(),
        exit.len(),
        ping.len()
    );
    let mut output = Vec::new();
    serve(Vec::new(), &mut input.as_bytes(), &mut output);
    let reply = r#"{"id":1,"jsonrpc":"2.0","result":null}"#;
    // Answered, then stopped at 'exit': nothing after it is read.
    assert_eq!(String::from_utf8(output).unwrap(), format!("Content-Length: {}\r\n\r\n{reply}", reply.len()));
}

#[test]
fn an_unknown_request_is_an_error_and_an_unknown_notification_is_not() {
    let mut server = started();
    let reply = request(&mut server, 9, "textDocument/completion", json!({}));
    assert_eq!(reply["error"]["code"], -32601);
    assert!(note(&mut server, "$/cancelRequest", json!({ "id": 3 })).is_empty());
}

#[test]
fn an_unsaved_buffer_has_its_problems_too() {
    let mut server = started();
    let out = open(&mut server, "untitled:Untitled-1", "model {\n  a -> b\n}\n");
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0]["params"]["uri"], "untitled:Untitled-1");
}

#[test]
fn a_hover_and_a_definition() {
    let mut server = started();
    let reply = request(&mut server, 1, "initialize", json!({ "capabilities": {} }));
    assert_eq!(reply["result"]["capabilities"]["hoverProvider"], true);
    assert_eq!(reply["result"]["capabilities"]["definitionProvider"], true);
    open(
        &mut server,
        "file:///w/spec.c4",
        "specification { element system }\nmodel {\n  shop = system 'Shop' {\n    api = system\n  }\n}\n",
    );
    // An emoji before the name: two UTF-16 units, one character.
    open(&mut server, "file:///w/b.c4", "model {\n  '😀'\n  bank = system\n  bank -> shop.api\n}\n");
    let at = |line: u32, character: u32| json!({ "textDocument": { "uri": "file:///w/b.c4" }, "position": { "line": line, "character": character } });

    let reply = request(&mut server, 2, "textDocument/definition", at(3, 16));
    assert_eq!(
        reply["result"],
        json!({ "uri": "file:///w/spec.c4", "range": { "start": { "line": 3, "character": 4 }, "end": { "line": 3, "character": 7 } } })
    );
    let reply = request(&mut server, 3, "textDocument/hover", at(3, 11));
    assert_eq!(reply["result"]["contents"]["kind"], "markdown");
    assert!(reply["result"]["contents"]["value"].as_str().unwrap().starts_with("**Shop** · system"));
    assert_eq!(
        reply["result"]["range"],
        json!({ "start": { "line": 3, "character": 10 }, "end": { "line": 3, "character": 14 } })
    );
    // Nothing there: null, not an error.
    assert_eq!(request(&mut server, 4, "textDocument/hover", at(1, 3))["result"], Value::Null);
    assert_eq!(request(&mut server, 5, "textDocument/definition", at(0, 0))["result"], Value::Null);
}

#[test]
fn editor_positions_become_the_models() {
    let lines = ["a '😀' b"];
    // 'b' is the 6th character, at UTF-16 unit 6.
    assert_eq!(from_position(&lines, &json!({ "line": 0, "character": 6 })), (1, 6));
    assert_eq!(from_position(&lines, &json!({ "line": 0, "character": 0 })), (1, 1));
    // Past the end, and past the last line.
    assert_eq!(from_position(&lines, &json!({ "line": 0, "character": 99 })), (1, 8));
    assert_eq!(from_position(&lines, &json!({ "line": 5, "character": 2 })), (6, 1));
}

#[test]
fn an_editor_that_watches_is_told_when_the_sources_change() {
    let mut server = Server::new(Vec::new());
    let options = json!({ "capabilities": {}, "initializationOptions": { "sources": true } });
    request(&mut server, 1, "initialize", options);
    let changed = |out: &[Value]| out.iter().filter(|m| m["method"] == "rustc4/sourcesChanged").count();

    let out =
        open(&mut server, "file:///w/m/a.c4", "specification { element system }\nmodel { a = system }\n");
    assert_eq!(changed(&out), 1);
    let out = open(&mut server, "file:///w/m/views/b.c4", "views { view index { include * } }\n");
    assert_eq!(changed(&out), 1);
    // Saving what is open changes nothing.
    let saved =
        note(&mut server, "textDocument/didSave", json!({ "textDocument": { "uri": "file:///w/m/a.c4" } }));
    assert_eq!(changed(&saved), 0);

    // The sources, named from the directory they share.
    let reply = request(&mut server, 2, "rustc4/sources", json!(null));
    let names: Vec<_> =
        reply["result"]["sources"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["a.c4", "views/b.c4"]);
    assert!(reply["result"]["sources"][0]["text"].as_str().unwrap().contains("a = system"));

    // An editor that did not ask is not told.
    let mut quiet = started();
    assert_eq!(changed(&open(&mut quiet, "file:///w/a.c4", "model { }\n")), 0);
}
