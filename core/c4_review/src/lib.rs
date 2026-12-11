//! What is said about a design while it is reviewed.
//!
//! A [`Review`] is threads of comments. Each [`Thread`] is on something a
//! view shows (the view itself, a box of it or a line of it) and is
//! between two: the reviewer, who looks at the diagrams, and the agent,
//! who writes the model. Either may start one. It is kept as a file beside
//! the model, which [`Review::read`] and [`Review::write`] are the only
//! readers and writers of, and changed only by [`Review::apply`], so the
//! viewer, the server it posts to and the MCP server all do the same thing
//! with the same [`Change`].
//!
//! Nothing here knows what a diagram looks like; of the model it asks only
//! whether a view still shows what a thread is on.

use std::collections::BTreeSet;

use c4_model::{ComputedView, Model};
use serde::{Deserialize, Serialize};

/// Who wrote something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Author {
    /// Whoever looks at the diagrams and says what should change.
    Reviewer,
    /// Whoever writes the model.
    Agent,
}

impl Author {
    /// The one this one is talking to.
    pub fn other(self) -> Author {
        match self {
            Author::Reviewer => Author::Agent,
            Author::Agent => Author::Reviewer,
        }
    }

    /// As a file has it: `reviewer`.
    pub fn word(self) -> &'static str {
        match self {
            Author::Reviewer => "reviewer",
            Author::Agent => "agent",
        }
    }
}

/// What in a view a thread is on. Written as the viewer's ids are:
/// `view`, `node.shop.api`, `edge.shop.web->shop.api`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Subject {
    /// The view as a whole: something is missing, or it shows too much.
    View,
    /// A box, by its id in the view: an element's full name.
    Node(String),
    /// A line, by its id in the view.
    Edge(String),
}

impl Subject {
    /// As [`Subject::id`] writes one; `None` for anything else.
    pub fn parse(id: &str) -> Option<Subject> {
        match id.split_once('.') {
            None if id == "view" => Some(Subject::View),
            Some(("node", node)) if !node.is_empty() => Some(Subject::Node(node.to_string())),
            Some(("edge", edge)) if !edge.is_empty() => Some(Subject::Edge(edge.to_string())),
            _ => None,
        }
    }

    pub fn id(&self) -> String {
        match self {
            Subject::View => "view".to_string(),
            Subject::Node(node) => format!("node.{node}"),
            Subject::Edge(edge) => format!("edge.{edge}"),
        }
    }
}

impl TryFrom<String> for Subject {
    type Error = String;

    fn try_from(id: String) -> Result<Subject, String> {
        Subject::parse(&id).ok_or(format!(
            "'{id}' is not something a comment can be on: use 'view', 'node.<name>' or 'edge.<source>-><target>'"
        ))
    }
}

impl From<Subject> for String {
    fn from(subject: Subject) -> String {
        subject.id()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Still being talked about.
    Open,
    /// Settled: kept, and no longer shown on the diagram.
    Resolved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub author: Author,
    /// Markdown, as a description is.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    /// Counted from 1, and never used again.
    pub id: u32,
    /// The view it was made in: the same box in another view is another
    /// place to comment.
    pub view: String,
    pub on: Subject,
    /// What that was called when the thread was started, for when it is
    /// no longer there to ask.
    pub about: String,
    pub state: State,
    /// The first is what started it; never empty.
    pub messages: Vec<Message>,
}

impl Thread {
    /// Whose turn it is to say something: whoever did not speak last.
    /// Nobody's, once it is resolved.
    pub fn waits_for(&self) -> Option<Author> {
        match self.state {
            State::Open => self.messages.last().map(|m| m.author.other()),
            State::Resolved => None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.state == State::Open
    }
}

/// Something done to a review. As JSON, what the viewer posts:
/// `{"do": "reply", "thread": 2, "author": "reviewer", "text": "Yes."}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Change {
    /// Starts a thread.
    Comment {
        view: String,
        on: Subject,
        about: String,
        author: Author,
        text: String,
    },
    Reply {
        thread: u32,
        author: Author,
        text: String,
    },
    Resolve {
        thread: u32,
    },
    Reopen {
        thread: u32,
    },
}

impl Change {
    /// The thread it is done to, by its number, if it is done to one that
    /// is already there.
    pub fn thread(&self) -> Option<u32> {
        match self {
            Change::Comment { .. } => None,
            Change::Reply { thread, .. } | Change::Resolve { thread } | Change::Reopen { thread } => {
                Some(*thread)
            }
        }
    }

    /// The same change, as this author's: what a server makes of one it
    /// was sent, whoever the sender said they were.
    pub fn by(self, author: Author) -> Change {
        match self {
            Change::Comment { view, on, about, text, .. } => {
                Change::Comment { view, on, about, author, text }
            }
            Change::Reply { thread, text, .. } => Change::Reply { thread, author, text },
            other @ (Change::Resolve { .. } | Change::Reopen { .. }) => other,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    /// In the order they were started.
    #[serde(default)]
    pub threads: Vec<Thread>,
}

impl Review {
    /// A review as its file has it. No text is a review nobody has said
    /// anything in yet.
    pub fn read(text: &str) -> Result<Review, String> {
        if text.trim().is_empty() {
            return Ok(Review::default());
        }
        serde_json::from_str(text).map_err(|e| format!("not a review: {e}. Put it right, or remove the file"))
    }

    /// The text of its file.
    pub fn write(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("a review is plain data");
        text.push('\n');
        text
    }

    pub fn thread(&self, id: u32) -> Option<&Thread> {
        self.threads.iter().find(|t| t.id == id)
    }

    fn thread_mut(&mut self, id: u32) -> Result<&mut Thread, String> {
        if self.thread(id).is_none() {
            let ids: Vec<String> = self.threads.iter().map(|t| t.id.to_string()).collect();
            return Err(match ids.len() {
                0 => format!("There is no thread {id}: nobody has commented yet."),
                _ => format!("There is no thread {id}. There are: {}.", ids.join(", ")),
            });
        }
        Ok(self.threads.iter_mut().find(|t| t.id == id).expect("just found"))
    }

    /// Does one thing to it. Returns the id of the thread it was done to,
    /// or says why it could not be.
    pub fn apply(&mut self, change: &Change) -> Result<u32, String> {
        let words = |text: &str| -> Result<String, String> {
            let text = text.trim();
            if text.is_empty() { Err("A comment needs words.".to_string()) } else { Ok(text.to_string()) }
        };
        match change {
            Change::Comment { view, on, about, author, text } => {
                let id = self.threads.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                self.threads.push(Thread {
                    id,
                    view: view.clone(),
                    on: on.clone(),
                    about: about.clone(),
                    state: State::Open,
                    messages: vec![Message { author: *author, text: words(text)? }],
                });
                Ok(id)
            }
            Change::Reply { thread, author, text } => {
                let text = words(text)?;
                self.thread_mut(*thread)?.messages.push(Message { author: *author, text });
                Ok(*thread)
            }
            Change::Resolve { thread } => {
                self.thread_mut(*thread)?.state = State::Resolved;
                Ok(*thread)
            }
            Change::Reopen { thread } => {
                self.thread_mut(*thread)?.state = State::Open;
                Ok(*thread)
            }
        }
    }

    /// The threads whose view no longer shows what they are on: the view
    /// is gone, or the box or line was renamed or removed. They are kept,
    /// and have nowhere on a diagram to be.
    pub fn unattached(&self, model: &Model) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        let views: BTreeSet<&str> = self.threads.iter().map(|t| t.view.as_str()).collect();
        for id in views {
            let view = model.compute_view(id);
            for thread in self.threads.iter().filter(|t| t.view == id) {
                if view.as_ref().and_then(|view| called(view, &thread.on)).is_none() {
                    out.insert(thread.id);
                }
            }
        }
        out
    }
}

/// What a view calls something a thread could be on: its own title, a
/// box's, or for a line the two it is between. `None` if the view does
/// not show it; the frame of a view's `group` is not something to comment
/// on.
pub fn called(view: &ComputedView, on: &Subject) -> Option<String> {
    let title = |id: &str| view.nodes.iter().find(|n| n.id == id && !n.frame).map(|n| n.title.as_str());
    match on {
        Subject::View => Some(view.title.clone()),
        Subject::Node(node) => title(node).map(str::to_string),
        Subject::Edge(edge) => {
            let edge = view.edges.iter().find(|e| e.id == *edge)?;
            Some(format!("{} → {}", title(&edge.source)?, title(&edge.target)?))
        }
    }
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
