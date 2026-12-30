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
    assert_eq!(reply["result"]["capabilities"]["documentFormattingProvider"], true);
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
    let examples = crate::tests::scratch("lsp-folder");
    std::fs::copy("examples/shop.c4", examples.join("shop.c4")).unwrap();
    let mut server = Server::new(Vec::new());
    let folder = path_uri(&drive(crate::slashed(&examples.display().to_string(), std::path::MAIN_SEPARATOR)));
    request(
        &mut server,
        1,
        "initialize",
        json!({ "workspaceFolders": [{ "uri": folder, "name": "examples" }] }),
    );
    assert!(!server.disk.is_empty());
    assert!(!server.workspaces[&None].model.elements.is_empty());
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
    let reply = request(&mut server, 9, "textDocument/unknown", json!({}));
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
fn colors_are_semantic_tokens() {
    let mut server = Server::new(Vec::new());
    let reply = request(&mut server, 1, "initialize", json!({ "capabilities": {} }));
    let provider = &reply["result"]["capabilities"]["semanticTokensProvider"];
    assert_eq!(provider["full"], true);
    let types: Vec<&str> =
        provider["legend"]["tokenTypes"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
    assert_eq!(types.len(), TokenKind::ALL.len());
    assert_eq!(provider["legend"]["tokenModifiers"], json!(["declaration"]));

    // An emoji before a name: two UTF-16 units, one character.
    open(
        &mut server,
        "file:///w/a.c4",
        "specification { element system }\nmodel {\n  /*😀*/ shop = system\n}\n",
    );
    let reply = request(
        &mut server,
        2,
        "textDocument/semanticTokens/full",
        json!({ "textDocument": { "uri": "file:///w/a.c4" } }),
    );
    let data: Vec<u64> =
        reply["result"]["data"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect();
    let index = |name: &str| types.iter().position(|t| *t == name).unwrap() as u64;
    // Five numbers a token: line and start relative to the one before,
    // length, type, modifiers.
    let tokens: Vec<&[u64]> = data.chunks(5).collect();
    assert_eq!(
        tokens,
        [
            &[0, 0, 13, index("keyword"), 0][..],
            &[0, 16, 7, index("keyword"), 0],
            &[0, 8, 6, index("type"), 1],
            &[1, 0, 5, index("keyword"), 0],
            // `/*😀*/` is six units long, and `shop` starts at unit 9.
            &[1, 2, 6, index("comment"), 0],
            &[0, 7, 4, index("class"), 1],
            &[0, 5, 1, index("operator"), 0],
            &[0, 2, 6, index("type"), 0],
        ]
    );
    // A file it does not have: no tokens.
    let reply = request(
        &mut server,
        3,
        "textDocument/semanticTokens/full",
        json!({ "textDocument": { "uri": "file:///x.c4" } }),
    );
    assert_eq!(reply["result"]["data"], json!([]));
}

#[test]
fn every_use_is_found_and_renamed_across_files() {
    let mut server = started();
    let reply = request(&mut server, 1, "initialize", json!({ "capabilities": {} }));
    assert_eq!(reply["result"]["capabilities"]["referencesProvider"], true);
    assert_eq!(reply["result"]["capabilities"]["renameProvider"], json!({ "prepareProvider": true }));
    open(
        &mut server,
        "file:///w/spec.c4",
        "specification { element system }\nmodel {\n  shop = system 'Shop' {\n    api = system\n  }\n}\n",
    );
    // An emoji before the name: two UTF-16 units, one character.
    open(&mut server, "file:///w/b.c4", "model {\n  bank = system\n  '😀' bank -> shop.api\n}\n");
    let at = |line: u32, character: u32| json!({ "textDocument": { "uri": "file:///w/b.c4" }, "position": { "line": line, "character": character } });
    let there = json!({ "start": { "line": 3, "character": 4 }, "end": { "line": 3, "character": 7 } });
    let here = json!({ "start": { "line": 2, "character": 20 }, "end": { "line": 2, "character": 23 } });

    let mut asked = at(2, 21);
    asked["context"] = json!({ "includeDeclaration": true });
    let reply = request(&mut server, 2, "textDocument/references", asked.clone());
    assert_eq!(
        reply["result"],
        json!([{ "uri": "file:///w/b.c4", "range": here }, { "uri": "file:///w/spec.c4", "range": there }])
    );
    asked["context"] = json!({ "includeDeclaration": false });
    let reply = request(&mut server, 3, "textDocument/references", asked);
    assert_eq!(reply["result"], json!([{ "uri": "file:///w/b.c4", "range": here }]));

    assert_eq!(request(&mut server, 4, "textDocument/prepareRename", at(2, 21))["result"], here);
    let mut asked = at(2, 21);
    asked["newName"] = json!("gateway");
    let reply = request(&mut server, 5, "textDocument/rename", asked.clone());
    assert_eq!(
        reply["result"],
        json!({ "changes": {
            "file:///w/b.c4": [{ "range": here, "newText": "gateway" }],
            "file:///w/spec.c4": [{ "range": there, "newText": "gateway" }],
        } })
    );

    // What cannot be done is an error the editor shows.
    asked["newName"] = json!("two words");
    let reply = request(&mut server, 6, "textDocument/rename", asked);
    assert_eq!(reply["error"]["code"], -32803);
    assert!(reply["error"]["message"].as_str().unwrap().contains("cannot be a name"));
    let reply = request(&mut server, 7, "textDocument/prepareRename", at(0, 2));
    assert!(reply["error"]["message"].as_str().unwrap().contains("no element's name"));
    // Nothing there: no uses, not an error.
    assert_eq!(request(&mut server, 8, "textDocument/references", at(0, 2))["result"], json!([]));
}

#[test]
fn what_could_be_written_is_suggested_as_it_is_typed() {
    let mut server = started();
    let reply = request(&mut server, 1, "initialize", json!({ "capabilities": {} }));
    assert_eq!(
        reply["result"]["capabilities"]["completionProvider"],
        json!({ "triggerCharacters": [".", "#", ":"] })
    );
    open(
        &mut server,
        "file:///w/spec.c4",
        "specification { element system }\nmodel {\n  shop = system 'Shop' {\n    api = system\n  }\n}\n",
    );
    let text = "model {\n  bank = system\n  '😀' bank -> shop.\n}\n";
    open(&mut server, "file:///w/b.c4", text);
    let at = |line: u32, character: u32| json!({ "textDocument": { "uri": "file:///w/b.c4" }, "position": { "line": line, "character": character } });
    // After the dot, past an emoji: what is inside `shop`, from the other file.
    let reply = request(&mut server, 2, "textDocument/completion", at(2, 20));
    assert_eq!(reply["result"], json!([{ "label": "api", "kind": 7, "detail": "system" }]));
    // The unsaved text is what counts.
    let changed = json!({
        "textDocument": { "uri": "file:///w/b.c4", "version": 2 },
        "contentChanges": [{ "text": "model {\n  bank = \n}\n" }],
    });
    note(&mut server, "textDocument/didChange", changed);
    let reply = request(&mut server, 3, "textDocument/completion", at(1, 9));
    assert_eq!(reply["result"], json!([{ "label": "system", "kind": 22, "detail": "element kind" }]));
    let reply = request(&mut server, 4, "textDocument/completion", at(3, 0));
    assert_eq!(reply["result"][0], json!({ "label": "specification", "kind": 14 }));
    // A file the model does not have: nothing, not an error.
    let other =
        json!({ "textDocument": { "uri": "file:///w/none.c4" }, "position": { "line": 0, "character": 0 } });
    assert_eq!(request(&mut server, 5, "textDocument/completion", other)["result"], json!([]));
}

#[test]
fn a_library_in_another_file_completes_the_name_after_the_colon() {
    let mut server = started();
    open(&mut server, "file:///w/icons.c4", "likec4lib { icons { tech:rust aws:lambda } }");
    let uri = "file:///w/app.c4";
    let text = "specification { element box }\nmodel { a = box { icon tech:";
    open(&mut server, uri, text);
    let at = json!({ "textDocument": { "uri": uri }, "position": {
        "line": 1, "character": text.lines().last().unwrap().len()
    }});
    let reply = request(&mut server, 2, "textDocument/completion", at);
    assert_eq!(reply["result"], json!([{ "label": "rust", "kind": 20, "detail": "local icon" }]));
}

#[test]
fn assets_stay_under_the_workspace_roots() {
    let root = crate::tests::scratch("lsp-assets");
    let dir = root.join("model");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(root.join("private.txt"), "private").unwrap();
    std::fs::write(
        dir.join("m.c4"),
        "specification { element box }
        model { a = box { descriptionFile ../private.txt } }",
    )
    .unwrap();
    let mut server = Server::new(vec![dir]);
    server.read_disk();
    server.rebuild();
    assert_eq!(server.sources.len(), 1);
    assert_eq!(server.workspaces[&None].wanted.len(), 1);
}

#[test]
fn formatting_uses_the_unsaved_buffer_and_utf16_end() {
    let mut server = started();
    let params = json!({"textDocument":{"uri":URI},"options":{
        "insertSpaces":false,"tabSize":4,"trimTrailingWhitespace":true,"insertFinalNewline":true
    }});
    let format = |s: &mut Server| request(s, 3, "textDocument/formatting", params.clone())["result"].clone();
    assert_eq!(format(&mut server), json!([]));
    open(&mut server, URI, TEXT);
    let change = |s: &mut Server, text: &str| {
        note(
            s,
            "textDocument/didChange",
            json!({"textDocument":{"uri":URI},"contentChanges":[{"text":text}]}),
        );
    };
    change(&mut server, "model{  \r\na=system 'A'\r\n} // 😀");
    let expected = "model {\r\n\ta = system 'A'\r\n} // 😀\r\n";
    assert_eq!(
        format(&mut server),
        json!([{
            "range":{"start":{"line":0,"character":0},"end":{"line":2,"character":7}},
            "newText":expected
        }])
    );
    change(&mut server, expected);
    assert_eq!(format(&mut server), json!([]));
}

#[test]
fn formatting_preserves_one_final_newline_and_uses_the_requested_width() {
    let mut server = started();
    open(&mut server, URI, "model {\na=system\n}\n\n");
    let params = json!({"textDocument":{"uri":URI},"options":{
        "insertSpaces":true,"tabSize":4,"trimFinalNewlines":true
    }});
    let reply = request(&mut server, 4, "textDocument/formatting", params);
    let edit = &reply["result"][0];
    assert_eq!(edit["range"]["end"], json!({"line":4,"character":0}));
    assert_eq!(edit["newText"], "model {\n    a = system\n}\n");
}

#[test]
fn cross_project_definitions_and_renames_use_the_provider_declaration() {
    let mut server = started();
    let provider = "file:///work/lib/main.c4";
    let consumer = "file:///work/shop/main.c4";
    open(&mut server, "file:///work/lib/.likec4rc", r#"{"name":"lib"}"#);
    open(&mut server, "file:///work/shop/likec4.config.json", r#"{"name":"shop"}"#);
    open(&mut server, provider, "specification { element box } model { db = box }");
    open(
        &mut server,
        consumer,
        "import db from 'lib'\nspecification { element box } model { web = box web -> db }",
    );
    let at = json!({"textDocument":{"uri":consumer},"position":{"line":0,"character":7}});
    let reply = request(&mut server, 2, "textDocument/definition", at.clone());
    assert_eq!(reply["result"]["uri"], provider);
    let mut rename = at;
    rename["newName"] = json!("storage");
    let reply = request(&mut server, 3, "textDocument/rename", rename);
    let changes = &reply["result"]["changes"];
    assert_eq!(changes[provider].as_array().unwrap().len(), 1);
    assert_eq!(changes[consumer].as_array().unwrap().len(), 2);
}

#[test]
fn diff_actions_return_versioned_workspace_edits_using_unsaved_unicode_sources() {
    let mut server = Server::new(Vec::new());
    let init = request(
        &mut server,
        1,
        "initialize",
        json!({"capabilities":{"workspace":{"workspaceEdit":{"documentChanges":true}}}}),
    );
    assert_eq!(
        init["result"]["capabilities"]["codeActionProvider"]["codeActionKinds"][0],
        "refactor.rewrite"
    );
    let base = "specification { element box } model { a = box '🦀'; b = box; a -> b }";
    open(&mut server, URI, base);
    let plan = "file:///work/a%20model/plan.c4";
    open(&mut server, plan, "diff x { remove { a -> b } add { a -> b 'new' } } diff y { add { c = box } }");
    let reply = request(
        &mut server,
        2,
        "textDocument/codeAction",
        json!({"textDocument":{"uri":plan},"range":{"start":{"line":0},"end":{"line":0}}}),
    );
    let actions = reply["result"].as_array().unwrap();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0]["title"], "Apply diff 'x'");
    let docs = actions[0]["edit"]["documentChanges"].as_array().unwrap();
    assert_eq!(docs.len(), 2);
    let removal = docs.iter().find(|d| d["textDocument"]["uri"] == URI).unwrap();
    assert_eq!(removal["textDocument"]["version"], 1);
    assert_eq!(
        removal["edits"][0]["range"]["start"]["character"],
        base.split("a -> b").next().unwrap().encode_utf16().count()
    );
    assert_eq!(actions[1]["edit"]["documentChanges"].as_array().unwrap().len(), 1);
    assert_eq!(actions[1]["edit"]["documentChanges"][0]["edits"][0]["newText"], "");
}

#[test]
fn snapshot_diagnostics_refresh_when_the_file_changes() {
    let root = crate::tests::scratch("lsp-manual");
    std::fs::write(root.join("m.c4"), "specification { element box } model { a = box }").unwrap();
    std::fs::create_dir(root.join(".likec4")).unwrap();
    let path = root.join(".likec4/index.likec4.snap");
    std::fs::write(&path, "{id:'index',nodes:[]}").unwrap();
    let mut server = Server::new(vec![root]);
    let refresh = |s: &mut Server| note(s, "workspace/didChangeWatchedFiles", json!({}));
    let out = refresh(&mut server);
    assert_eq!(out.len(), 1);
    assert!(out[0]["params"]["uri"].as_str().unwrap().ends_with("/.likec4/index.likec4.snap"));
    assert_eq!(out[0]["params"]["diagnostics"][0]["severity"], 2);
    std::fs::write(&path, "{id:'index',nodes:[{id:'a',x:0,y:0,width:180,height:90}]}").unwrap();
    assert_eq!(refresh(&mut server)[0]["params"]["diagnostics"], json!([]));
}

#[test]
fn register_snapshot_watching_once_after_initialization_if_supported() {
    for supported in [false, true] {
        let mut server = Server::new(Vec::new());
        let params =
            json!({"capabilities":{"workspace":{"didChangeWatchedFiles":{"dynamicRegistration":supported}}}});
        let (out, _) = server.handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":params}));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["id"], 1);
        let out = note(&mut server, "initialized", json!({}));
        if !supported {
            assert!(out.is_empty());
            continue;
        }
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["method"], "client/registerCapability");
        let registration = &out[0]["params"]["registrations"][0];
        assert!(registration["id"].is_string());
        assert_eq!(registration["method"], "workspace/didChangeWatchedFiles");
        assert_eq!(registration["registerOptions"]["watchers"], json!([{"globPattern":"**/*.likec4.snap"}]));
        assert!(!out[0]["id"].is_null());
        for reply in [json!({"result":null}), json!({"error":{"code":-32603,"message":"Unavailable"}})] {
            let mut response = reply;
            response["id"] = out[0]["id"].clone();
            response["jsonrpc"] = json!("2.0");
            assert_eq!(server.handle(&response), (vec![], false));
        }
        assert!(note(&mut server, "initialized", json!({})).is_empty());
    }
}

#[test]
fn the_editor_resolves_shared_sources_and_ignores_excluded_buffers() {
    let root = crate::tests::scratch("lsp-project-selection");
    let shop = root.join("shop");
    let shared = root.join("shared");
    std::fs::create_dir_all(&shop).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(
        shop.join(".likec4rc"),
        r#"{"name":"shop","include":{"paths":["../shared"]},"exclude":["retired.*"]}"#,
    )
    .unwrap();
    std::fs::write(shop.join("m.c4"), "specification {element service} model { a = service a -> api }")
        .unwrap();
    std::fs::write(shared.join("api.c4"), "model { api = service }").unwrap();
    let old = shared.join("retired.likec4");
    std::fs::write(&old, "unparsed").unwrap();
    let mut server = Server::new(vec![shop]);
    let out = note(&mut server, "workspace/didChangeWatchedFiles", json!({}));
    assert!(out.iter().any(|m| m["params"]["diagnostics"].to_string().contains("include.paths")));
    server.roots.push(shared);
    let out = note(&mut server, "workspace/didChangeWatchedFiles", json!({}));
    assert!(out.iter().all(|m| m["params"]["diagnostics"] == json!([])), "{out:?}");
    assert_eq!(server.workspaces.len(), 1);
    assert_eq!(server.workspaces.values().next().unwrap().model.relations.len(), 1);
    let uri = path_uri(&crate::slashed(&old.display().to_string(), std::path::MAIN_SEPARATOR));
    assert!(open(&mut server, &uri, "model { api = service }").is_empty());
}
