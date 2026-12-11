//! The model, for a language model to ask about: an MCP server on stdio.
//!
//! MCP is JSON-RPC, one message a line. The whole of it used here is
//! `initialize`, `tools/list` and `tools/call`; the tools are the questions
//! in //core/c4_query, which answer in text. The sources are read again
//! whenever they have changed, so the answers follow the files.
//!
//! Three of the tools are about the review of the model, kept in a file
//! beside it (`review.rs`): what the reviewer said on the diagrams that
//! `rustc4 serve --review` shows, and two to say something back.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use c4_model::{Source, Workspace, plural};
use c4_query::Direction;
use c4_review::{Author, Change, Review};
use serde_json::{Value, json};

use crate::review;

/// One question, however it was asked: at the command line or as a tool.
pub enum Question {
    Overview,
    Search {
        query: String,
        kind: Option<String>,
        tag: Option<String>,
        limit: usize,
    },
    Element {
        name: String,
    },
    Neighbors {
        name: String,
        direction: Direction,
        depth: usize,
    },
    Path {
        from: String,
        to: String,
    },
    Views,
    View {
        id: String,
    },
    /// What has been said in the review; `all`: the resolved threads too.
    Comments {
        all: bool,
    },
}

/// The answer, or what was wrong with the question. `said`: the review of
/// the model, for a question about it.
pub fn answer(ws: &Workspace, said: &Review, question: &Question) -> Result<String, String> {
    let model = &ws.model;
    match question {
        Question::Overview => {
            let mut text = c4_query::overview(model);
            if let Some(first) = ws.errors().next() {
                // Whoever reads the answers should know they may be missing something.
                text.push_str(&format!(
                    "\n\nNote: the sources have {}, so parts of the model may be missing. The first: {first}",
                    plural(ws.errors().count(), "problem", "problems"),
                ));
            }
            Ok(text)
        }
        Question::Search { query, kind, tag, limit } => {
            Ok(c4_query::search(model, query, kind.as_deref(), tag.as_deref(), *limit))
        }
        Question::Element { name } => c4_query::element(model, name),
        Question::Neighbors { name, direction, depth } => {
            c4_query::neighbors(model, name, *direction, *depth)
        }
        Question::Path { from, to } => c4_query::path(model, from, to),
        Question::Views => Ok(c4_query::views(model)),
        Question::View { id } => c4_query::view(model, id),
        Question::Comments { all } => Ok(c4_query::comments(model, said, *all)),
    }
}

/// A question from the command line: `search orders --kind service`.
pub fn question(args: &[String]) -> Result<Question, String> {
    let mut words: Vec<&str> = Vec::new();
    let (mut kind, mut tag) = (None, None);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--kind" => kind = Some(it.next().ok_or("--kind needs a value")?.clone()),
            "--tag" => tag = Some(it.next().ok_or("--tag needs a value")?.clone()),
            word => words.push(word),
        }
    }
    let need = |n: usize, what: &str| -> Result<String, String> {
        words.get(n).map(|w| w.to_string()).ok_or(format!("{} needs {what}", words[0]))
    };
    let depth = |n: usize| -> Result<usize, String> {
        match words.get(n) {
            None => Ok(1),
            Some(text) => text.parse().map_err(|_| format!("'{text}' is not a number of steps")),
        }
    };
    Ok(match words.first().copied() {
        Some("overview") => Question::Overview,
        Some("search") => Question::Search { query: words[1..].join(" "), kind, tag, limit: 20 },
        Some("element") => Question::Element { name: need(1, "an element's name")? },
        Some("uses") => Question::Neighbors {
            name: need(1, "an element's name")?,
            direction: Direction::Out,
            depth: depth(2)?,
        },
        Some("used-by") => Question::Neighbors {
            name: need(1, "an element's name")?,
            direction: Direction::In,
            depth: depth(2)?,
        },
        Some("path") => Question::Path { from: need(1, "two elements")?, to: need(2, "two elements")? },
        Some("views") => Question::Views,
        Some("view") => Question::View { id: need(1, "a view's id")? },
        Some("comments") => Question::Comments { all: words.get(1) == Some(&"all") },
        Some(other) => return Err(format!("unknown question '{other}' (try --help)")),
        None => {
            return Err(
                "ask something: overview, search, element, uses, used-by, path, views, view or comments"
                    .into(),
            );
        }
    })
}

/// The tools about the review: one to read it, two to say something in it.
fn review_tools() -> Vec<Value> {
    vec![
        json!({
            "name": "comments",
            "description": "What the reviewer and you have said about the design, thread by thread: each is on a view, or on a box or a line of one, and says whose turn it is. Read it before changing the model for a review, and after: the reviewer comments on the diagrams in a browser.",
            "inputSchema": {
                "type": "object",
                "properties": { "all": { "type": "boolean", "description": "Also the resolved threads (default: only the open ones)." } }
            }
        }),
        json!({
            "name": "comment",
            "description": "Start a thread of your own for the reviewer to answer: a question about the design, or a choice you made that they should look at. It shows as a pin on the diagram. To answer something the reviewer said, use reply instead.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "view": { "type": "string", "description": "The view it is about: a view's id, from views." },
                    "on": { "type": "string", "description": "What in that view: an element's full name as the view shows it ('shop.api'), or a line as 'source->target' (a step of a dynamic view: 'source->target#2'). Leave out to comment on the view as a whole." },
                    "text": { "type": "string", "description": "What to say, in Markdown. [[shop.api]] names an element the reviewer can tap." }
                },
                "required": ["view", "text"]
            }
        }),
        json!({
            "name": "reply",
            "description": "Answer in a thread. After changing the model for what a thread asks, reply there saying what you changed, or why not: the reviewer reads it on the diagram and resolves the thread. You do not resolve threads.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "thread": { "type": "integer", "description": "The thread's number, from comments: 3 for #3." },
                    "text": { "type": "string", "description": "What to say, in Markdown." }
                },
                "required": ["thread", "text"]
            }
        }),
    ]
}

/// What a client is told there is to call.
fn tools() -> Value {
    let mut tools = questions();
    tools.extend(review_tools());
    Value::Array(tools)
}

/// The tools that ask about the model.
fn questions() -> Vec<Value> {
    let name = json!({ "type": "string", "description": "An element's full name, like 'shop.api', as other answers give it. A short name works if only one element has it." });
    vec![
        json!({
            "name": "overview",
            "description": "Start here. What the architecture model contains: how much, of what kinds, and the top-level systems and people with a line on each.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "search",
            "description": "Find elements (systems, services, components, people, data stores) by words in their name, title, description, technology or tags; also finds relationships by what they say. Use it to turn a topic ('refunds', 'kafka') into element names.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Words to look for. May be empty when filtering by kind or tag alone." },
                    "kind": { "type": "string", "description": "Only elements of this kind, e.g. 'service'. The overview lists the kinds." },
                    "tag": { "type": "string", "description": "Only elements with this tag." },
                    "limit": { "type": "integer", "description": "How many to list (default 20)." }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "element",
            "description": "Everything about one element: description, technology, tags, the file and line it is written at (which says which repository owns it), what it contains, and each thing it uses and is used by.",
            "inputSchema": { "type": "object", "properties": { "name": name }, "required": ["name"] }
        }),
        json!({
            "name": "neighbors",
            "description": "Follow dependencies out from an element, several steps if asked: what it uses (its dependencies), what uses it (what a change to it could break), or both. Followed at the level of the element named: for a service, in services.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": name,
                    "direction": { "type": "string", "enum": ["uses", "used_by", "both"], "description": "Default 'both'." },
                    "depth": { "type": "integer", "description": "How many steps to follow (default 1, at most 10)." }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "path",
            "description": "How one element reaches another: the shortest chain of relationships from one to the other, with what each step is.",
            "inputSchema": { "type": "object", "properties": { "from": name, "to": name }, "required": ["from", "to"] }
        }),
        json!({
            "name": "views",
            "description": "The diagrams (views) the model defines, with their ids.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "view",
            "description": "One view as text: the elements it shows, nested as they are drawn, and the relationships between them. Every element with something inside it also has a view, named after it with '_' for '.'.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string", "description": "A view's id, from views." } },
                "required": ["id"]
            }
        }),
    ]
}

/// A tool call as a question.
fn tool_question(name: &str, args: &Value) -> Result<Question, String> {
    let text = |key: &str| -> Result<String, String> {
        args[key].as_str().map(str::to_string).ok_or(format!("'{name}' needs '{key}', a string"))
    };
    let optional = |key: &str| args[key].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let number = |key: &str, default: usize| args[key].as_u64().map(|n| n as usize).unwrap_or(default);
    Ok(match name {
        "overview" => Question::Overview,
        "search" => Question::Search {
            query: args["query"].as_str().unwrap_or_default().to_string(),
            kind: optional("kind"),
            tag: optional("tag"),
            limit: number("limit", 20),
        },
        "element" => Question::Element { name: text("name")? },
        "neighbors" => Question::Neighbors {
            name: text("name")?,
            direction: match args["direction"].as_str().unwrap_or("both") {
                "uses" => Direction::Out,
                "used_by" => Direction::In,
                "both" => Direction::Both,
                other => return Err(format!("direction is 'uses', 'used_by' or 'both', not '{other}'")),
            },
            depth: number("depth", 1),
        },
        "path" => Question::Path { from: text("from")?, to: text("to")? },
        "views" => Question::Views,
        "view" => Question::View { id: text("id")? },
        "comments" => Question::Comments { all: args["all"].as_bool().unwrap_or(false) },
        other => return Err(format!("There is no tool '{other}'.")),
    })
}

pub struct Server {
    paths: Vec<PathBuf>,
    sources: Vec<Source>,
    workspace: Workspace,
    /// The file the review is kept in.
    review: PathBuf,
}

impl Server {
    pub fn new(paths: Vec<PathBuf>) -> Server {
        let review = review::file_for(&paths);
        let mut server = Server { paths, sources: Vec::new(), workspace: Workspace::default(), review };
        server.refresh();
        server
    }

    /// Says something in the review as the agent: starts a thread
    /// (`comment`) or adds to one (`reply`). What was done, in words.
    fn say(&self, tool: &str, args: &Value) -> Result<String, String> {
        let text = |key: &str| -> Result<&str, String> {
            args[key].as_str().ok_or(format!("'{tool}' needs '{key}', a string"))
        };
        let (author, said) = (Author::Agent, text("text")?.to_string());
        let change = if tool == "reply" {
            let thread = args["thread"].as_u64().and_then(|n| u32::try_from(n).ok());
            let thread = thread.ok_or("'reply' needs 'thread', a thread's number")?;
            Change::Reply { thread, author, text: said }
        } else {
            let on = args["on"].as_str().unwrap_or_default();
            let (on, about) = c4_query::subject(&self.workspace.model, text("view")?, on)?;
            // By the view's own id, however it was asked for.
            let view = text("view")?.trim().to_string();
            Change::Comment { view, on, about, author, text: said }
        };
        let (_, threads) = review::change(&self.review, std::slice::from_ref(&change))?;
        Ok(match change {
            Change::Comment { on, view, .. } => {
                format!(
                    "Started thread #{} on {} in view {view}. The reviewer sees it on the diagram.",
                    threads[0],
                    on.id()
                )
            }
            _ => format!(
                "Said in thread #{}. The reviewer sees it on the diagram, and resolves the thread.",
                threads[0]
            ),
        })
    }

    /// What a tool says when called: an answer about the model or its
    /// review, or what was said in the review.
    fn call(&self, tool: &str, args: &Value) -> Result<String, String> {
        if matches!(tool, "comment" | "reply") {
            return self.say(tool, args);
        }
        let question = tool_question(tool, args)?;
        // Only a question about the review needs its file to be one.
        let said = match question {
            Question::Comments { .. } => review::read(&self.review)?,
            _ => Review::default(),
        };
        answer(&self.workspace, &said, &question)
    }

    /// Reads the sources again, and the model if any of them changed. If
    /// they cannot be read just now (a file half written, a checkout in
    /// progress), the last model that could be stays.
    fn refresh(&mut self) {
        let Ok(sources) = crate::read_sources(&self.paths) else { return };
        let same = sources.len() == self.sources.len()
            && sources.iter().zip(&self.sources).all(|(a, b)| a.name == b.name && a.text == b.text);
        if !same {
            self.workspace = c4_model::load(&sources);
            self.sources = sources;
        }
    }

    /// One message in; the reply to send, if it wants one.
    pub fn handle(&mut self, line: &str) -> Option<String> {
        let message: Value = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(e) => {
                let error = json!({ "code": -32700, "message": format!("not JSON: {e}") });
                return Some(json!({ "jsonrpc": "2.0", "id": null, "error": error }).to_string());
            }
        };
        // No id: a notification, which is never answered.
        let id = message.get("id").filter(|id| !id.is_null())?.clone();
        let params = &message["params"];
        let result = match message["method"].as_str().unwrap_or_default() {
            "initialize" => Ok(json!({
                // The version the client speaks, if it said; nothing used
                // here differs between them.
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "rustc4", "version": "0.1.0" },
                "instructions": "The architecture of the systems here, as a C4 model: people, systems, the services and components inside them, and what uses what. Ask it before assuming how services connect or which one owns something. Start with overview or search; every answer names elements by full name, which the other tools take. When the design is being reviewed, the reviewer comments on the diagrams: comments lists what was said, reply answers a thread once the model is changed for it, comment asks the reviewer something."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" => {
                self.refresh();
                let empty = json!({});
                let args = if params["arguments"].is_object() { &params["arguments"] } else { &empty };
                let answered = self.call(params["name"].as_str().unwrap_or_default(), args);
                // A question that cannot be answered is still an answer,
                // marked so the model reads it and asks better.
                let (text, failed) = match answered {
                    Ok(text) => (text, false),
                    Err(text) => (text, true),
                };
                Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
            }
            other => Err(json!({ "code": -32601, "message": format!("no method '{other}'") })),
        };
        Some(
            match result {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
            }
            .to_string(),
        )
    }
}

/// Answers messages from `input` on `output` until `input` ends.
pub fn serve(paths: Vec<PathBuf>, input: &mut dyn BufRead, output: &mut dyn Write) {
    let mut server = Server::new(paths);
    let mut line = String::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle(line.trim())
            && writeln!(output, "{reply}").and_then(|_| output.flush()).is_err()
        {
            return;
        }
    }
}

#[cfg(test)]
#[path = "../tests/mcp.rs"]
mod tests;
