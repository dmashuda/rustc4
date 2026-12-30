//! The model, for a language model to ask about: an MCP server on stdio.
//!
//! MCP is JSON-RPC, one message a line. The whole of it used here is
//! `initialize`, `tools/list` and `tools/call`; the tools are the questions
//! in //core/c4_query, which answer in text. The sources are read again
//! whenever they have changed, so the answers follow the files.
//!
//! Five of the tools are about the review of the model, kept in a file
//! beside it (`review.rs`): what the reviewer said on the diagrams that
//! `rustc4 serve --review` shows, two to say something back, what differs
//! from the design the reviewer last accepted, and one that waits until
//! the reviewer sends what they have written or accepts the design. That one is why
//! the input is read on a thread of its own: while it waits, the file is
//! looked at, and whatever else is asked is still answered.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use c4_model::{Workspace, plural};
use c4_query::Direction;
use c4_review::{Author, Change, Review};
use serde_json::{Value, json};

use crate::review;

/// How often the review's file is looked at while a call waits for it.
const LOOK: Duration = Duration::from_millis(250);
/// How often a client that asked is told a call still waits.
const TELL: Duration = Duration::from_secs(20);
/// How long a call waits where the client is not told it does: clients
/// give up on a call that says nothing (Claude Code after half an hour).
const QUIET_WAIT: Duration = Duration::from_secs(25 * 60);
/// And where it is told.
const TOLD_WAIT: Duration = Duration::from_secs(12 * 60 * 60);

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
    /// What differs from the design the reviewer last accepted.
    Changes,
}

/// What of a model's review a question is answered from: what was said,
/// and the design last accepted. Each is read only for a question about
/// it, so a model with no review, or one whose file is not one, can still
/// be asked about.
#[derive(Default)]
pub struct Reviewed {
    said: Review,
    accepted: Option<Workspace>,
}

impl Reviewed {
    /// What the question needs of the review kept in `file`.
    pub fn of(file: &Path, question: &Question) -> Result<Reviewed, String> {
        Ok(match question {
            Question::Comments { .. } => Reviewed { said: review::read(file)?, accepted: None },
            Question::Changes => {
                let accepted = review::accepted(file)?.map(|sources| c4_model::load(&sources));
                Reviewed { said: Review::default(), accepted }
            }
            _ => Reviewed::default(),
        })
    }
}

/// The answer, or what was wrong with the question. `said`: the review of
/// the model, for a question about it.
pub fn answer(ws: &Workspace, reviewed: &Reviewed, question: &Question) -> Result<String, String> {
    let model = &ws.model;
    match question {
        Question::Overview => {
            let mut text = c4_query::overview(model);
            for (name, diff) in &ws.diffs {
                let views = diff.model.view_ids().join(", ");
                text.push_str(&format!("\nProposal {name}: {} ({views})", diff.title));
            }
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
        Question::Comments { all } => Ok(c4_query::comments(ws, &reviewed.said, *all)),
        Question::Changes => Ok(match &reviewed.accepted {
            Some(accepted) => c4_query::changes(&accepted.model, model),
            None => "No design has been accepted yet, so there is nothing to compare this one with. The first one `rustc4 serve --review` shows is kept as that, until the reviewer accepts another.".to_string(),
        }),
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
        Some("changes") => Question::Changes,
        Some(other) => return Err(format!("unknown question '{other}' (try --help)")),
        None => {
            return Err(
                "ask something: overview, search, element, uses, used-by, path, views, view, comments or changes"
                    .into(),
            );
        }
    })
}

/// The tools about the review: one to wait for the reviewer, one to read
/// it, two to say something in it.
fn review_tools() -> Vec<Value> {
    vec![
        json!({
            "name": "await_review",
            "description": "Wait for the reviewer. They comment on the diagrams in a browser and send what they wrote when they are ready, or accept the design as it stands; this returns then, with each thread that has something new in it. Call it whenever you have nothing left to answer: after writing a design for review, and again after replying to every thread of the last round. It returns at once if something was sent already, and with nothing after a long while: then call it again.",
            "inputSchema": {
                "type": "object",
                "properties": { "minutes": { "type": "integer", "description": "How long to wait before returning with nothing. Leave out to wait as long as the call can stay open." } }
            }
        }),
        json!({
            "name": "comments",
            "description": "Everything the reviewer and you have said about the design, thread by thread: each is on a view, or on a box or a line of one, and says whose turn it is. What the reviewer has written and not sent yet is not in it. To be told when they send something, use await_review.",
            "inputSchema": {
                "type": "object",
                "properties": { "all": { "type": "boolean", "description": "Also the resolved threads (default: only the open ones)." } }
            }
        }),
        json!({
            "name": "changes",
            "description": "What differs from the design the reviewer last accepted: each thing their diagrams mark as added, changed or gone, once, with the views that show it. Check it after changing the model, to see what the reviewer will be shown.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "comment",
            "description": "Start a thread of your own for the reviewer to answer: a question about the design, or a choice you made that they should look at. It shows as a pin on the diagram. To answer something the reviewer said, use reply instead.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "proposal": { "type": "string", "description": "The named diff to discuss. Omit for the current design." },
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
        "changes" => Question::Changes,
        other => return Err(format!("There is no tool '{other}'.")),
    })
}

pub struct Server {
    paths: Vec<PathBuf>,
    project: Option<String>,
    inputs: crate::inputs::Inputs,
    workspace: Workspace,
    /// The file the review is kept in.
    review: PathBuf,
    /// How often a client that asked is told a call still waits.
    tell: Duration,
    /// The review as it was when a waiting call was last answered with
    /// what the reviewer sent: that is the agent's to have seen once the
    /// answer has gone out.
    told: Option<Review>,
}

impl Server {
    pub fn new(paths: Vec<PathBuf>, project: Option<String>) -> Server {
        let review = review::file_for(&paths);
        let mut server = Server {
            paths,
            project,
            inputs: Default::default(),
            workspace: Workspace::default(),
            review,
            tell: TELL,
            told: None,
        };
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
            let proposal = args.get("proposal").map(|_| text("proposal")).transpose()?;
            let model = match proposal {
                Some(name) => {
                    &self
                        .workspace
                        .diffs
                        .get(name)
                        .ok_or_else(|| format!("There is no proposal '{name}'."))?
                        .model
                }
                None => &self.workspace.model,
            };
            let (on, about) = c4_query::subject(model, text("view")?, on)?;
            // By the view's own id, however it was asked for.
            let view = text("view")?.trim().to_string();
            Change::Comment { proposal: proposal.map(str::to_owned), view, on, about, author, text: said }
        };
        let thread = review::update(&self.review, |review| {
            // As the agent is shown it: a thread that is only what the
            // reviewer has not sent is not there to answer, or to name.
            review.without_drafts().apply(&change)?;
            review.apply(&change)
        })?;
        let thread = thread.expect("said in a thread");
        Ok(match change {
            Change::Comment { on, view, proposal, .. } => {
                let context = proposal.map_or(String::new(), |name| format!(" of proposal {name}"));
                format!(
                    "Started thread #{thread} on {} in view {view}{context}. The reviewer sees it on the diagram.",
                    on.id()
                )
            }
            _ => {
                format!(
                    "Said in thread #{thread}. The reviewer sees it on the diagram, and resolves the thread."
                )
            }
        })
    }

    /// What a tool says when called: an answer about the model or its
    /// review, or what was said in the review.
    fn call(&self, tool: &str, args: &Value) -> Result<String, String> {
        if matches!(tool, "comment" | "reply") {
            return self.say(tool, args);
        }
        let question = tool_question(tool, args)?;
        answer(&self.workspace, &Reviewed::of(&self.review, &question)?, &question)
    }

    /// Reads the sources again, and the model if any of them changed. If
    /// they cannot be read just now (a file half written, a checkout in
    /// progress), the last model that could be stays.
    fn refresh(&mut self) {
        let Ok(inputs) = crate::inputs::read(&self.paths, self.project.as_deref(), &mut std::io::sink())
        else {
            return;
        };
        let same = inputs.selection_errors == self.inputs.selection_errors
            && inputs.sources.len() == self.inputs.sources.len()
            && inputs
                .sources
                .iter()
                .zip(&self.inputs.sources)
                .all(|(a, b)| a.name == b.name && a.text == b.text);
        if !same {
            self.workspace = inputs.workspace();
            self.inputs = inputs;
        }
    }

    /// One message in: what is to be done about it.
    fn receive(&mut self, line: &str) -> Received {
        let message: Value = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(e) => {
                let error = json!({ "code": -32700, "message": format!("not JSON: {e}") });
                return Received::Reply(json!({ "jsonrpc": "2.0", "id": null, "error": error }).to_string());
            }
        };
        // No id: a notification, which is never answered.
        let Some(id) = message.get("id").filter(|id| !id.is_null()).cloned() else {
            return Received::Nothing;
        };
        let params = &message["params"];
        let empty = json!({});
        let args = if params["arguments"].is_object() { &params["arguments"] } else { &empty };
        let result = match message["method"].as_str().unwrap_or_default() {
            "initialize" => Ok(json!({
                // The version the client speaks, if it said; nothing used
                // here differs between them.
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "rustc4", "version": "0.1.0" },
                "instructions": "The architecture of the systems here, as a C4 model: people, systems, the services and components inside them, and what uses what. Ask it before assuming how services connect or which one owns something. Start with overview or search; every answer names elements by full name, which the other tools take. When the design is being reviewed, the reviewer comments on the diagrams: await_review waits for them to send what they wrote, reply answers a thread once the model is changed for it, comment asks the reviewer something, comments lists everything said."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" if params["name"] == "await_review" => {
                return Received::Wait(Waiting::new(id, &params["_meta"]["progressToken"], args));
            }
            "tools/call" => {
                self.refresh();
                Ok(said(self.call(params["name"].as_str().unwrap_or_default(), args)))
            }
            other => Err(json!({ "code": -32601, "message": format!("no method '{other}'") })),
        };
        Received::Reply(
            match result {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
            }
            .to_string(),
        )
    }

    /// Looks whether a call that waits has what it waits for: what the
    /// reviewer sent. Its answer, once there is one: that, or after
    /// `waited` its limit, that nothing came. What it told is the agent's
    /// to have seen only once the answer has gone out ([`Self::delivered`]).
    fn look(&mut self, call: &Waiting, waited: Duration) -> Option<String> {
        self.refresh();
        let sent = review::read(&self.review).map(|review| {
            let sent = c4_query::sent(&self.workspace, &review);
            (sent, review)
        });
        let answer = match sent {
            Ok((Some(sent), review)) => {
                // What to do next depends on whether anything was said:
                // news alone, that the design was accepted, asks for
                // nothing.
                let asked = review.sent().next().is_some();
                self.told = Some(review);
                Ok(match asked {
                    true => format!(
                        "{sent}\n\nFor each thread, change the model, then reply in it saying what you changed, or why not. When every one is answered, call await_review again."
                    ),
                    false => format!(
                        "{sent}\n\nNothing is asked of you. Call await_review again if the review goes on."
                    ),
                })
            }
            Ok((None, _)) if waited >= call.limit => Ok(format!(
                "The reviewer has sent nothing in {}. Call await_review again to keep waiting.",
                plural((waited.as_secs() / 60) as usize, "minute", "minutes")
            )),
            Ok((None, _)) => return None,
            Err(why) => Err(why),
        };
        Some(json!({ "jsonrpc": "2.0", "id": call.id, "result": said(answer) }).to_string())
    }

    /// The answers so far have gone out: what the last of them told of the
    /// review is the agent's to have seen. Not if more was sent since it
    /// was read: then nothing is marked, and the next call tells it all
    /// again, since told twice is better than marked and never told.
    fn delivered(&mut self) {
        let Some(told) = self.told.take() else { return };
        // What the reviewer has written since and not sent changes
        // nothing about what the agent was told.
        let told = told.without_drafts();
        let _ = review::update(&self.review, |review| {
            if review.without_drafts() == told {
                review.apply(&Change::Seen)?;
            }
            Ok(())
        });
    }

    /// Answers messages from `input` on `output` until `input` ends. While
    /// a call waits for the reviewer, the others are still answered.
    pub fn run(mut self, input: impl BufRead + Send, output: &mut dyn Write) {
        let (lines, incoming) = mpsc::channel::<String>();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                // Until the input ends, or nobody is left to read it to.
                let _ = input.lines().map_while(Result::ok).try_for_each(|line| lines.send(line));
            });
            let mut waiting: Option<(Waiting, Instant)> = None;
            loop {
                let line = match &waiting {
                    Some(_) => match incoming.recv_timeout(LOOK) {
                        Ok(line) => line,
                        Err(RecvTimeoutError::Timeout) => String::new(),
                        Err(RecvTimeoutError::Disconnected) => return,
                    },
                    None => match incoming.recv() {
                        Ok(line) => line,
                        Err(_) => return,
                    },
                };
                let replies = self.step(line.trim(), &mut waiting);
                for reply in replies {
                    // An answer nobody got told nobody anything.
                    if writeln!(output, "{reply}").and_then(|_| output.flush()).is_err() {
                        return;
                    }
                }
                self.delivered();
            }
        });
    }

    /// What to send after a line came in (or, with a call waiting, after a
    /// moment in which none did): the reply to it, and the waiting call's
    /// answer or that it still waits.
    fn step(&mut self, line: &str, waiting: &mut Option<(Waiting, Instant)>) -> Vec<String> {
        let mut replies = Vec::new();
        if waiting.as_ref().is_some_and(|(call, _)| call.cancelled_by(line)) {
            // A cancelled call is not answered.
            *waiting = None;
        } else if !line.is_empty() {
            match self.receive(line) {
                Received::Nothing => {}
                Received::Reply(reply) => replies.push(reply),
                Received::Wait(call) if waiting.is_some() => replies.push(call.refused()),
                Received::Wait(call) => *waiting = Some((call, Instant::now())),
            }
        }
        if let Some((call, since)) = waiting {
            if let Some(answer) = self.look(call, since.elapsed()) {
                replies.push(answer);
                *waiting = None;
            } else {
                replies.extend(call.still(since.elapsed(), self.tell));
            }
        }
        replies
    }
}

/// What a tool call gives back: what it said, marked if it could not do
/// what was asked, so the model reads it and asks better.
fn said(answered: Result<String, String>) -> Value {
    let (text, failed) = match answered {
        Ok(text) => (text, false),
        Err(text) => (text, true),
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
}

/// What is to be done about a message.
enum Received {
    /// A notification: nothing.
    Nothing,
    Reply(String),
    /// A call to `await_review`: answered when the reviewer sends.
    Wait(Waiting),
}

/// A call to `await_review` that is not answered yet.
struct Waiting {
    /// What to answer it by.
    id: Value,
    /// What the client wants told how it is going against, if it asked.
    token: Value,
    /// How long before the answer is that nothing came.
    limit: Duration,
    /// When the client was last told it still waits, as time waited.
    told: Duration,
}

impl Waiting {
    fn new(id: Value, token: &Value, args: &Value) -> Waiting {
        // A client that is told the call still waits keeps it open; one
        // that is not gives up on a call that says nothing.
        let limit = match args["minutes"].as_u64() {
            Some(minutes) => Duration::from_secs(minutes.min(24 * 60) * 60),
            None if token.is_null() => QUIET_WAIT,
            None => TOLD_WAIT,
        };
        Waiting { id, token: token.clone(), limit, told: Duration::ZERO }
    }

    /// Whether this line says the client no longer wants the answer.
    fn cancelled_by(&self, line: &str) -> bool {
        serde_json::from_str::<Value>(line).is_ok_and(|message| {
            message["method"] == "notifications/cancelled" && message["params"]["requestId"] == self.id
        })
    }

    /// The answer to a second call while this one waits.
    fn refused(&self) -> String {
        let answer = Err("A call to await_review is already waiting for the reviewer.".to_string());
        json!({ "jsonrpc": "2.0", "id": self.id, "result": said(answer) }).to_string()
    }

    /// That it still waits, for a client that asked to be told, if it is
    /// `every` this long since it last was.
    fn still(&mut self, waited: Duration, every: Duration) -> Option<String> {
        if self.token.is_null() || waited < self.told + every {
            return None;
        }
        self.told = waited;
        let params = json!({
            "progressToken": self.token,
            "progress": waited.as_secs(),
            "message": "Waiting for the reviewer to send comments"
        });
        Some(json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": params }).to_string())
    }
}

/// Answers messages from `input` on `output` until `input` ends.
pub fn serve(
    paths: Vec<PathBuf>,
    project: Option<String>,
    input: impl BufRead + Send,
    output: &mut dyn Write,
) {
    Server::new(paths, project).run(input, output);
}

#[cfg(test)]
#[path = "../tests/mcp.rs"]
mod tests;
