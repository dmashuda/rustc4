//! The model, for an editor: a language server on stdio.
//!
//! The Language Server Protocol is JSON-RPC with a `Content-Length` header
//! before each message. What is answered here is the problems in every file
//! of the model, as the editor has them (unsaved changes count), the
//! outline of a file, and what a name means: its hover, its definition,
//! everywhere it is written, the edits that rename it, and what could be
//! written where the cursor is. What the
//! answers say comes from //core/c4_ide; this only converts positions (an
//! editor counts lines from 0 and columns in UTF-16 units) and speaks the
//! protocol.
//!
//! The model is every `.c4` file under the workspace's folders, or under
//! the paths given on the command line, and every file open in the editor.
//! The folders are read again when a file is saved, opened, closed, or
//! changed outside the editor.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use c4_ide::{CompletionKind, Range, SymbolKind, TokenKind};
use c4_model::{Severity, Source, Workspace};
use serde_json::{Value, json};

pub struct Server {
    /// Where to look for sources; from the command line, or else the
    /// workspace folders the editor names.
    roots: Vec<PathBuf>,
    /// The sources as saved.
    disk: Vec<Source>,
    selection_errors: Vec<c4_model::Diagnostic>,
    /// Files the editor has open, by name, and the URI it calls each by.
    open: BTreeMap<String, (String, String, Option<i64>)>,
    document_changes: bool,
    /// Set during initialize and consumed once the client is ready.
    register_snapshot_watcher: bool,
    /// The files the sources name (icons, descriptions, layouts), read once each;
    /// `None` for one that is not there.
    assets: BTreeMap<String, Option<Source>>,
    sources: Vec<Source>,
    owners: BTreeMap<String, Option<usize>>,
    workspaces: BTreeMap<Option<usize>, Workspace>,
    /// What was last published for each URI, so as to send only changes.
    published: BTreeMap<String, Value>,
}

impl Server {
    pub fn new(roots: Vec<PathBuf>) -> Server {
        Server {
            roots,
            disk: Vec::new(),
            selection_errors: Vec::new(),
            open: BTreeMap::new(),
            document_changes: false,
            register_snapshot_watcher: false,
            assets: BTreeMap::new(),
            sources: Vec::new(),
            owners: BTreeMap::new(),
            workspaces: BTreeMap::new(),
            published: BTreeMap::new(),
        }
    }

    /// Reads the folders again. A file that cannot be read just now is
    /// left out until the next time.
    fn read_disk(&mut self) {
        let mut files = Vec::new();
        for root in self.roots.iter().filter(|p| crate::inputs::local(p)) {
            // Absolute, as the editor names files.
            let root = std::path::absolute(root).unwrap_or_else(|_| root.clone());
            let _ = crate::inputs::collect(&root, &mut files, &mut drop);
        }
        self.selection_errors = crate::inputs::select_files(&self.roots, &mut files, &mut drop);
        files.sort();
        files.dedup();
        self.disk = files
            .into_iter()
            .filter_map(|file| {
                let text = std::fs::read_to_string(&file).ok()?;
                let name = crate::slashed(&file.display().to_string(), std::path::MAIN_SEPARATOR);
                Some(Source { name: drive(name), text })
            })
            .collect();
        self.assets.clear();
    }

    /// The model again, from what is saved and what is open.
    fn rebuild(&mut self) {
        let mut sources: Vec<Source> = self
            .disk
            .iter()
            .map(|s| match self.open.get(&s.name) {
                Some((_, text, _)) => Source { name: s.name.clone(), text: text.clone() },
                None => s.clone(),
            })
            .collect();
        for (name, (_, text, _)) in &self.open {
            if !self.disk.iter().any(|s| &s.name == name) {
                sources.push(Source { name: name.clone(), text: text.clone() });
            }
        }
        let projects = c4_model::Projects::new(&sources);
        self.owners.clear();
        self.workspaces.clear();
        for source in &sources {
            let owner = projects.owner(&source.name);
            self.owners.insert(source.name.clone(), owner);
            self.workspaces.entry(owner).or_insert_with(|| projects.load(owner));
        }
        // The assets and snapshots the sources name, then the model
        // again with them.
        let assets = crate::inputs::Assets::new(&self.roots);
        let wanted: std::collections::BTreeSet<_> =
            self.workspaces.values().flat_map(|ws| ws.wanted.iter().chain(&ws.layout_files)).collect();
        let before = sources.len();
        for name in wanted {
            if self.open.contains_key(name) {
                continue;
            }
            let found = self.assets.entry(name.clone()).or_insert_with(|| assets.read(name));
            if let Some(asset) = found {
                sources.push(asset.clone());
            }
        }
        if sources.len() != before {
            let projects = c4_model::Projects::new(&sources);
            for (&owner, ws) in &mut self.workspaces {
                *ws = projects.load(owner);
            }
            for file in &sources[before..] {
                if c4_model::is_snapshot(&file.name) {
                    self.owners.insert(file.name.clone(), projects.owner(&file.name));
                }
            }
        }
        let extras = sources.split_off(before);
        sources.extend(extras.into_iter().filter(|s| c4_model::is_snapshot(&s.name)));
        for diagnostic in &self.selection_errors {
            let mut diagnostic = diagnostic.clone();
            diagnostic.file = drive(diagnostic.file);
            if let Some(owner) = self.owners.get(&diagnostic.file)
                && let Some(ws) = self.workspaces.get_mut(owner)
            {
                ws.diagnostics.push(diagnostic);
            }
        }
        self.sources = sources;
    }

    fn workspace(&self, file: &str) -> &Workspace {
        &self.workspaces[&self.owners[file]]
    }

    /// `textDocument/publishDiagnostics` for each file whose problems are
    /// not what the editor was last told.
    fn diagnostics(&mut self) -> Vec<Value> {
        let mut now: BTreeMap<String, Value> = BTreeMap::new();
        for source in &self.sources {
            if !c4_model_file(&source.name)
                && !c4_model::is_config(&source.name)
                && !c4_model::is_snapshot(&source.name)
                && !self.open.contains_key(&source.name)
            {
                continue;
            }
            let problems = c4_ide::problems(self.workspace(&source.name), &source.name, &source.text);
            if problems.is_empty() {
                continue;
            }
            let lines: Vec<&str> = source.text.lines().collect();
            let list: Vec<Value> = problems
                .iter()
                .map(|p| {
                    json!({
                        "range": range(&lines, p.range),
                        "severity": if p.severity == Severity::Error { 1 } else { 2 },
                        "source": "rustc4",
                        "message": p.message,
                    })
                })
                .collect();
            now.insert(self.uri(&source.name), Value::Array(list));
        }
        let mut out = Vec::new();
        // A file that had problems and has none now is told so.
        for uri in self.published.keys() {
            if !now.contains_key(uri) {
                out.push(publish(uri, json!([])));
            }
        }
        for (uri, list) in &now {
            if self.published.get(uri) != Some(list) {
                out.push(publish(uri, list.clone()));
            }
        }
        self.published = now;
        out
    }

    /// The URI the editor knows a file by.
    fn uri(&self, name: &str) -> String {
        match self.open.get(name) {
            Some((uri, _, _)) => uri.clone(),
            None => path_uri(name),
        }
    }

    /// A file the model has, by its URI, and its lines.
    fn source(&self, uri: &str) -> Option<(String, Vec<&str>)> {
        let name = uri_name(uri);
        let source = self.sources.iter().find(|s| s.name == name)?;
        Some((name, source.text.lines().collect()))
    }

    fn hover(&self, uri: &str, at: &Value) -> Value {
        let Some((name, lines)) = self.source(uri) else { return Value::Null };
        match c4_ide::hover(self.workspace(&name), &name, from_position(&lines, at)) {
            Some(hover) => json!({
                "contents": { "kind": "markdown", "value": hover.markdown },
                "range": range(&lines, hover.range),
            }),
            None => Value::Null,
        }
    }

    fn definition(&self, uri: &str, at: &Value) -> Value {
        let Some((name, lines)) = self.source(uri) else { return Value::Null };
        let Some(found) = c4_ide::definition(self.workspace(&name), &name, from_position(&lines, at)) else {
            return Value::Null;
        };
        // Its range is counted in the lines of the file it is in.
        let Some(there) = self.sources.iter().find(|s| s.name == found.file) else { return Value::Null };
        let there: Vec<&str> = there.text.lines().collect();
        json!({ "uri": self.uri(&found.file), "range": range(&there, found.range) })
    }

    /// What could be written at `at`, for the editor to narrow to what
    /// has been typed.
    fn completion(&self, uri: &str, at: &Value) -> Value {
        let name = uri_name(uri);
        let Some(source) = self.sources.iter().find(|s| s.name == name) else { return json!([]) };
        let lines: Vec<&str> = source.text.lines().collect();
        let found =
            c4_ide::completions(self.workspace(&name), &name, &source.text, from_position(&lines, at));
        let items = found.iter().map(|c| {
            let mut item = json!({
                "label": c.label,
                // What an editor has icons for.
                "kind": match c.kind {
                    CompletionKind::Keyword => 14,
                    CompletionKind::Property => 10,
                    CompletionKind::Value => 20,
                    CompletionKind::Element => 7,
                    CompletionKind::Kind => 22,
                    CompletionKind::View => 9,
                    CompletionKind::Tag => 21,
                    CompletionKind::Global => 3,
                },
            });
            if !c.detail.is_empty() {
                item["detail"] = json!(c.detail);
            }
            item
        });
        Value::Array(items.collect())
    }

    /// Places in any file of the model, each counted in its own lines:
    /// (URI, range).
    fn locations(&self, found: &[c4_ide::Location]) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        for place in found {
            let Some(there) = self.sources.iter().find(|s| s.name == place.file) else { continue };
            let there: Vec<&str> = there.text.lines().collect();
            out.push((self.uri(&place.file), range(&there, place.range)));
        }
        out
    }

    /// A declaration has the same source position in every project that
    /// imports it. Check every affected project before returning rename edits.
    fn all_uses(
        &self,
        file: &str,
        at: (u32, u32),
        declaration: bool,
        new: Option<&str>,
    ) -> Result<Vec<c4_ide::Location>, String> {
        let ws = self.workspace(file);
        let uses = |ws: &Workspace, file: &str, pos| match new {
            Some(name) => c4_ide::rename(ws, file, pos, name),
            None => Ok(c4_ide::references(ws, file, pos, declaration)),
        };
        let mut found = uses(ws, file, at)?;
        if self.workspaces.len() > 1
            && let Some(origin) = c4_ide::definition(ws, file, at)
        {
            for other in self.workspaces.values() {
                if !std::ptr::eq(ws, other)
                    && c4_ide::definition(other, &origin.file, origin.range.start).as_ref() == Some(&origin)
                {
                    found.extend(uses(other, &origin.file, origin.range.start)?);
                }
            }
            found.sort_by(|a, b| (&a.file, a.range.start).cmp(&(&b.file, b.range.start)));
            found.dedup();
        }
        Ok(found)
    }

    fn references(&self, uri: &str, at: &Value, declaration: bool) -> Value {
        let Some((name, lines)) = self.source(uri) else { return json!([]) };
        let Ok(found) = self.all_uses(&name, from_position(&lines, at), declaration, None) else {
            return json!([]);
        };
        let list =
            self.locations(&found).into_iter().map(|(uri, range)| json!({ "uri": uri, "range": range }));
        Value::Array(list.collect())
    }

    /// The name to rename, for the editor to show before it asks for
    /// another; an error saying why, where there is nothing to rename.
    fn prepare_rename(&self, uri: &str, at: &Value) -> Result<Value, Value> {
        let Some((name, lines)) = self.source(uri) else { return Ok(Value::Null) };
        match c4_ide::renamable(self.workspace(&name), &name, from_position(&lines, at)) {
            Ok(found) => Ok(range(&lines, found)),
            Err(why) => Err(failed(why)),
        }
    }

    /// The edits, by file, that give what is named at `at` another name.
    fn rename(&self, uri: &str, at: &Value, new: &str) -> Result<Value, Value> {
        let Some((name, lines)) = self.source(uri) else { return Ok(Value::Null) };
        let found = self.all_uses(&name, from_position(&lines, at), true, Some(new)).map_err(failed)?;
        let mut changes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (uri, range) in self.locations(&found) {
            changes.entry(uri).or_default().push(json!({ "range": range, "newText": new }));
        }
        Ok(json!({ "changes": changes }))
    }

    /// The file's colors, as the protocol packs them: five numbers a token,
    /// its line and start relative to the token before, its length, its
    /// type (an index into the legend) and its modifiers (bits).
    fn semantic_tokens(&self, uri: &str) -> Value {
        let name = uri_name(uri);
        let Some(source) = self.sources.iter().find(|s| s.name == name) else { return json!({ "data": [] }) };
        let lines: Vec<&str> = source.text.lines().collect();
        let mut data = Vec::new();
        let (mut last_line, mut last_start) = (0, 0);
        for token in c4_ide::tokens(self.workspace(&name), &name, &source.text) {
            let text = lines.get(token.line as usize - 1).copied().unwrap_or_default();
            let units =
                |chars: u32| -> u32 { text.chars().take(chars as usize).map(|c| c.len_utf16() as u32).sum() };
            let (line, start) = (token.line - 1, units(token.col - 1));
            let length = units(token.col - 1 + token.len) - start;
            let kind = TokenKind::ALL.iter().position(|k| *k == token.kind).expect("every kind is in ALL");
            let delta_start = if line == last_line { start - last_start } else { start };
            data.extend([line - last_line, delta_start, length, kind as u32, u32::from(token.declaration)]);
            (last_line, last_start) = (line, start);
        }
        json!({ "data": data })
    }

    fn formatting(&self, uri: &str, options: &Value) -> Value {
        let name = uri_name(uri);
        let Some(source) = self.sources.iter().find(|s| s.name == name) else { return json!([]) };
        let text = &source.text;
        let indent = if options["insertSpaces"] == false {
            String::from("\t")
        } else {
            let width = options["tabSize"].as_u64().unwrap_or(2).clamp(1, 32);
            " ".repeat(width as usize)
        };
        let formatting = c4_ide::FormatOptions {
            trim_trailing_whitespace: options["trimTrailingWhitespace"] == true,
            trim_final_newlines: options["trimFinalNewlines"] == true,
            insert_final_newline: options["insertFinalNewline"] == true,
        };
        let formatted = c4_ide::format_document(text, &indent, formatting);
        if &formatted == text {
            return json!([]);
        }
        // A final newline puts the end at column zero on the next line.
        let line = text.bytes().filter(|&b| b == b'\n').count();
        let character = text.rsplit('\n').next().unwrap_or_default().encode_utf16().count();
        json!([{
            "range": { "start": { "line": 0, "character": 0 }, "end": { "line": line, "character": character } },
            "newText": formatted,
        }])
    }

    fn code_actions(&self, params: &Value) -> Value {
        use c4_model::DiffAction::{Apply, Discard};
        let name = uri_name(params["textDocument"]["uri"].as_str().unwrap_or_default());
        let Some(file) = self.sources.iter().position(|s| s.name == name) else { return json!([]) };
        if let Some(only) = params["context"]["only"].as_array()
            && !only
                .iter()
                .filter_map(Value::as_str)
                .any(|kind| matches!(kind, "refactor" | "refactor.rewrite" | ""))
        {
            return json!([]);
        }
        let lines: Vec<_> = self.sources[file].text.lines().collect();
        let start = from_position(&lines, &params["range"]["start"]);
        let end = from_position(&lines, &params["range"]["end"]);
        let mut actions = Vec::new();
        let ws = self.workspace(&name);
        if ws.diffs.is_empty() {
            return json!([]);
        }
        let mut sources = self.sources.clone();
        for asset in &ws.wanted {
            if let Some(Some(source)) = self.assets.get(asset) {
                sources.push(source.clone());
            }
        }
        let projects = c4_model::Projects::new(&sources);
        for (id, diff) in &ws.diffs {
            if !diff.intersects(file, start, end) {
                continue;
            }
            for (title, action) in [("Apply", Apply), ("Discard", Discard)] {
                let mut item = json!({"title":format!("{title} diff '{id}'"),"kind":"refactor.rewrite"});
                match projects.diff_edits(self.owners[&name], id, action) {
                    Ok(edits) => item["edit"] = self.workspace_edit(edits),
                    Err(reason) => item["disabled"] = json!({"reason":reason}),
                }
                actions.push(item);
            }
        }
        json!(actions)
    }

    fn workspace_edit(&self, edits: Vec<c4_model::SourceEdit>) -> Value {
        let mut changes = BTreeMap::<String, Vec<Value>>::new();
        for edit in edits {
            let source = &self.sources[edit.file];
            let at = |offset| {
                let prefix: &str = &source.text[..offset];
                let line = prefix.bytes().filter(|b| *b == b'\n').count();
                let character = prefix.rsplit('\n').next().unwrap_or_default().encode_utf16().count();
                json!({"line":line,"character":character})
            };
            changes.entry(self.uri(&source.name)).or_default().push(json!({
                "range":{"start":at(edit.range.start),"end":at(edit.range.end)},"newText":edit.text
            }));
        }
        if !self.document_changes {
            return json!({"changes":changes});
        }
        let documents: Vec<_> = changes
            .into_iter()
            .map(|(uri, edits)| {
                let version = self.open.get(&uri_name(&uri)).and_then(|v| v.2);
                json!({"textDocument":{"uri":uri,"version":version},"edits":edits})
            })
            .collect();
        json!({"documentChanges":documents})
    }

    fn outline(&self, uri: &str) -> Value {
        let name = uri_name(uri);
        let Some(source) = self.sources.iter().find(|s| s.name == name) else { return json!([]) };
        let lines: Vec<&str> = source.text.lines().collect();
        fn symbol(s: &c4_ide::Symbol, lines: &[&str]) -> Value {
            json!({
                "name": s.name,
                "detail": s.detail,
                // Class and Interface: what an editor has icons for.
                "kind": match s.kind { SymbolKind::Element => 5, SymbolKind::View => 11 },
                "range": range(lines, s.range),
                "selectionRange": range(lines, s.selection),
                "children": s.children.iter().map(|c| symbol(c, lines)).collect::<Vec<_>>(),
            })
        }
        let symbols = c4_ide::outline(&self.workspace(&name).model, &name, &source.text);
        Value::Array(symbols.iter().map(|s| symbol(s, &lines)).collect())
    }

    /// One message in; the messages to send back (requests, replies, notifications),
    /// and whether to stop.
    pub fn handle(&mut self, message: &Value) -> (Vec<Value>, bool) {
        let params = &message["params"];
        // Responses to server requests, including failed registrations,
        // never get a reply. Normal saves still refresh diagnostics.
        let Some(method) = message["method"].as_str() else { return (Vec::new(), false) };
        let id = message.get("id").filter(|id| !id.is_null()).cloned();
        let mut out = Vec::new();
        let result = match method {
            "initialize" => Ok(self.initialize(params)),
            "initialized" => {
                if std::mem::take(&mut self.register_snapshot_watcher) {
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "id": "rustc4-watch-snapshots",
                        "method": "client/registerCapability",
                        "params": { "registrations": [{
                            "id": "rustc4-snapshots",
                            "method": "workspace/didChangeWatchedFiles",
                            "registerOptions": { "watchers": [{ "globPattern": "**/*.likec4.snap" }] }
                        }]}
                    }));
                }
                out.extend(self.diagnostics());
                return (out, false);
            }
            "shutdown" => Ok(Value::Null),
            "exit" => return (out, true),
            "textDocument/didOpen" | "textDocument/didChange" => {
                self.changed(method, params);
                return (self.diagnostics(), false);
            }
            "textDocument/didClose" | "textDocument/didSave" | "workspace/didChangeWatchedFiles" => {
                if method == "textDocument/didClose" {
                    self.open.remove(&uri_name(params["textDocument"]["uri"].as_str().unwrap_or_default()));
                }
                self.read_disk();
                self.rebuild();
                return (self.diagnostics(), false);
            }
            other => self.answer(other, params),
        };
        // A notification is never answered.
        if let Some(id) = id {
            out.push(match result {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
            });
        }
        (out, false)
    }

    /// The folders to read, and what this server can be asked.
    fn initialize(&mut self, params: &Value) -> Value {
        self.register_snapshot_watcher =
            params["capabilities"]["workspace"]["didChangeWatchedFiles"]["dynamicRegistration"] == true;
        self.document_changes =
            params["capabilities"]["workspace"]["workspaceEdit"]["documentChanges"] == true;
        if self.roots.is_empty() {
            let folders = params["workspaceFolders"].as_array().cloned().unwrap_or_default();
            let uris: Vec<&str> = if folders.is_empty() {
                params["rootUri"].as_str().into_iter().collect()
            } else {
                folders.iter().filter_map(|f| f["uri"].as_str()).collect()
            };
            self.roots =
                uris.into_iter().filter(|u| u.starts_with("file:")).map(|u| uri_name(u).into()).collect();
        }
        self.read_disk();
        self.rebuild();
        json!({
            "capabilities": {
                "textDocumentSync": { "openClose": true, "change": 1, "save": { "includeText": false } },
                "documentSymbolProvider": true,
                "documentFormattingProvider": true,
                "codeActionProvider": {"codeActionKinds":["refactor.rewrite"]},
                "hoverProvider": true,
                "definitionProvider": true,
                "referencesProvider": true,
                // After a dot, what is inside; after `#`, the tags.
                "completionProvider": { "triggerCharacters": [".", "#", ":"] },
                "renameProvider": { "prepareProvider": true },
                "semanticTokensProvider": {
                    "legend": {
                        "tokenTypes": TokenKind::ALL.map(token_type),
                        "tokenModifiers": ["declaration"],
                    },
                    "full": true,
                },
            },
            "serverInfo": { "name": "rustc4", "version": "0.1.0" },
        })
    }

    /// A document was opened or typed in: its text is what the editor has.
    fn changed(&mut self, method: &str, params: &Value) {
        let document = &params["textDocument"];
        let uri = document["uri"].as_str().unwrap_or_default().to_string();
        // A whole document each time: the server asked for that.
        let text = if method == "textDocument/didOpen" {
            document["text"].as_str()
        } else {
            params["contentChanges"].as_array().and_then(|c| c.last()).and_then(|c| c["text"].as_str())
        };
        if let Some(text) = text {
            self.open.insert(uri_name(&uri), (uri, text.to_string(), document["version"].as_i64()));
        }
        if method == "textDocument/didOpen" {
            self.read_disk();
        }
        self.rebuild();
    }

    /// What a request is answered with, or the error.
    fn answer(&mut self, method: &str, params: &Value) -> Result<Value, Value> {
        let document = &params["textDocument"];
        match method {
            "textDocument/codeAction" => Ok(self.code_actions(params)),
            "textDocument/formatting" => {
                Ok(self.formatting(document["uri"].as_str().unwrap_or_default(), &params["options"]))
            }
            "textDocument/documentSymbol" => Ok(self.outline(document["uri"].as_str().unwrap_or_default())),
            "textDocument/hover" => {
                Ok(self.hover(document["uri"].as_str().unwrap_or_default(), &params["position"]))
            }
            "textDocument/semanticTokens/full" => {
                Ok(self.semantic_tokens(document["uri"].as_str().unwrap_or_default()))
            }
            "textDocument/definition" => {
                Ok(self.definition(document["uri"].as_str().unwrap_or_default(), &params["position"]))
            }
            "textDocument/completion" => {
                Ok(self.completion(document["uri"].as_str().unwrap_or_default(), &params["position"]))
            }
            "textDocument/references" => Ok(self.references(
                document["uri"].as_str().unwrap_or_default(),
                &params["position"],
                params["context"]["includeDeclaration"].as_bool().unwrap_or(true),
            )),
            "textDocument/prepareRename" => {
                self.prepare_rename(document["uri"].as_str().unwrap_or_default(), &params["position"])
            }
            "textDocument/rename" => self.rename(
                document["uri"].as_str().unwrap_or_default(),
                &params["position"],
                params["newName"].as_str().unwrap_or_default(),
            ),
            other => Err(json!({ "code": -32601, "message": format!("no method '{other}'") })),
        }
    }
}

/// Whether a source is a model file, rather than one a model file names.
fn c4_model_file(name: &str) -> bool {
    crate::is_source(std::path::Path::new(name))
}

/// The protocol's error for a request that was understood and cannot be
/// done (`RequestFailed`); an editor shows the message.
fn failed(why: String) -> Value {
    json!({ "code": -32803, "message": why })
}

fn publish(uri: &str, diagnostics: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": { "uri": uri, "diagnostics": diagnostics },
    })
}

/// A position as an editor counts: lines from 0, columns in UTF-16 units.
fn position(lines: &[&str], (line, col): (u32, u32)) -> Value {
    let text = lines.get((line as usize).wrapping_sub(1)).copied().unwrap_or_default();
    let character: usize = text.chars().take(col.saturating_sub(1) as usize).map(char::len_utf16).sum();
    json!({ "line": line.saturating_sub(1), "character": character })
}

/// The protocol's name for a kind of token: the standard ones, so that
/// every editor's theme has a color for each.
fn token_type(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::Keyword => "keyword",
        TokenKind::Property => "property",
        TokenKind::Value => "enumMember",
        TokenKind::Element => "class",
        TokenKind::Kind => "type",
        TokenKind::View => "namespace",
        TokenKind::Tag => "decorator",
        TokenKind::Global => "function",
        TokenKind::String => "string",
        TokenKind::Number => "number",
        TokenKind::Comment => "comment",
        TokenKind::Operator => "operator",
    }
}

/// The other way: the model's line and column of an editor's position.
fn from_position(lines: &[&str], at: &Value) -> (u32, u32) {
    let line = at["line"].as_u64().unwrap_or_default() as usize;
    let character = at["character"].as_u64().unwrap_or_default() as usize;
    let text = lines.get(line).copied().unwrap_or_default();
    let (mut units, mut col) = (0, 1);
    for c in text.chars() {
        if units >= character {
            break;
        }
        units += c.len_utf16();
        col += 1;
    }
    (line as u32 + 1, col)
}

fn range(lines: &[&str], r: Range) -> Value {
    json!({ "start": position(lines, r.start), "end": position(lines, r.end) })
}

/// The name a file has in the model, from the URI an editor gives it: its
/// path, with `/` between the parts. Anything but a file (an unsaved
/// buffer) is named by its URI.
pub fn uri_name(uri: &str) -> String {
    let Some(path) = uri.strip_prefix("file://") else { return uri.to_string() };
    // `file://host/share`: a path on another machine, as Windows writes it.
    let path = if path.starts_with('/') { decode(path) } else { format!("//{}", decode(path)) };
    // `/c:/x` is the Windows path `c:/x`.
    let bytes = path.as_bytes();
    if bytes.len() > 2 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        drive(path[1..].to_string())
    } else {
        path
    }
}

/// A Windows path with its drive letter in lower case, as an editor's URIs
/// have it, so that one file has one name.
fn drive(mut name: String) -> String {
    if name.as_bytes().get(1) == Some(&b':') {
        name[..1].make_ascii_lowercase();
    }
    name
}

/// The URI of a file the model names by its path.
pub fn path_uri(name: &str) -> String {
    if name.contains("://") || name.starts_with("untitled:") {
        return name.to_string();
    }
    let absolute = if name.starts_with('/') { name.to_string() } else { format!("/{name}") };
    let mut uri = String::from("file://");
    for byte in absolute.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(Some(high)), Some(Some(low))) =
                (bytes.get(i + 1).map(|&b| hex(b)), bytes.get(i + 2).map(|&b| hex(b)))
        {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One message, or `None` when the input has ended.
fn read_message(input: &mut dyn BufRead) -> Option<Result<Value, String>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            if length.is_some() {
                break;
            }
            continue;
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0; length?];
    input.read_exact(&mut body).ok()?;
    Some(serde_json::from_slice(&body).map_err(|e| e.to_string()))
}

fn write_message(output: &mut dyn Write, message: &Value) -> std::io::Result<()> {
    let body = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()
}

/// Answers messages from `input` on `output` until `input` ends or the
/// editor says to stop.
pub fn serve(roots: Vec<PathBuf>, input: &mut dyn BufRead, output: &mut dyn Write) {
    let mut server = Server::new(roots);
    while let Some(message) = read_message(input) {
        let replies = match message {
            Ok(message) => {
                let (replies, exit) = server.handle(&message);
                if exit {
                    return;
                }
                replies
            }
            Err(e) => vec![json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": format!("not JSON: {e}") },
            })],
        };
        for reply in replies {
            if write_message(output, &reply).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/lsp.rs"]
mod tests;
