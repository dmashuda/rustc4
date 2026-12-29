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
//! What the reviewer writes is a draft until they send it
//! ([`Change::Send`] for the current design or [`Change::SendProposal`]
//! for one named proposal). The agent is not shown a draft
//! ([`Review::without_drafts`]), and is told when something is sent
//! ([`Review::sent`]).
//!
//! Nothing here knows what a diagram looks like; of the model it asks only
//! whether a view still shows what a thread is on.

use std::collections::{BTreeMap, BTreeSet};

use c4_model::{ComputedView, Model, Source};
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

/// Where a comment is: a view, and what in it. Written as one name,
/// `shop/node.shop.api` or `index/view`, for whoever else keeps comments
/// and needs to say where each is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub proposal: Option<String>,
    pub view: String,
    pub on: Subject,
}

impl Place {
    /// As [`Place::name`] writes one; `None` for anything else.
    pub fn parse(name: &str) -> Option<Place> {
        let (proposal, name) = match name.strip_prefix("diff/") {
            Some(rest) if rest.contains('/') => {
                let (id, name) = rest.split_once('/')?;
                if id.is_empty() {
                    return None;
                }
                (Some(id.to_string()), name)
            }
            _ => (None, name),
        };
        let (view, on) = name.split_once('/')?;
        let on = Subject::parse(on)?;
        (!view.is_empty()).then(|| Place { proposal, view: view.to_string(), on })
    }

    pub fn name(&self) -> String {
        let prefix = self.proposal.as_ref().map_or(String::new(), |id| format!("diff/{id}/"));
        format!("{prefix}{}/{}", self.view, self.on.id())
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

/// How far something said has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Delivery {
    /// Written by the reviewer and not sent: the agent is not shown it.
    Draft,
    /// Sent by the reviewer, and not yet given to the agent.
    Sent,
    /// With whoever it is for. What the agent says always is: the
    /// reviewer is looking at it. A file does not say so of each message.
    #[default]
    Seen,
}

impl Delivery {
    fn is_seen(&self) -> bool {
        *self == Delivery::Seen
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub author: Author,
    /// Markdown, as a description is.
    pub text: String,
    #[serde(default, skip_serializing_if = "Delivery::is_seen")]
    pub delivery: Delivery,
}

/// Where a thread stands: what is to happen to it next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Turn {
    /// The reviewer wrote something in it and has not sent it.
    Unsent,
    /// The reviewer is to say something: the agent spoke last.
    Reviewer,
    /// The agent is to.
    Agent,
    /// Nobody is: it is settled.
    Resolved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    /// Counted from 1.
    pub id: u32,
    /// Missing in original review files and on current-design threads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<String>,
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
    /// What is to happen to it next. Whoever did not speak last is to
    /// speak, unless the reviewer has still to send what they wrote.
    pub fn turn(&self) -> Turn {
        match (self.state, self.messages.last()) {
            (State::Resolved, _) | (_, None) => Turn::Resolved,
            _ if self.has(Delivery::Draft) => Turn::Unsent,
            (State::Open, Some(last)) => match last.author {
                Author::Reviewer => Turn::Agent,
                Author::Agent => Turn::Reviewer,
            },
        }
    }

    pub fn is_open(&self) -> bool {
        self.state == State::Open
    }

    /// Whether anything said in it has got this far and no further.
    pub fn has(&self, delivery: Delivery) -> bool {
        self.messages.iter().any(|m| m.delivery == delivery)
    }
}

/// Something done to a review. As JSON, what the viewer posts:
/// `{"do": "reply", "thread": 2, "author": "reviewer", "text": "Yes."}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Change {
    /// Starts a thread.
    Comment {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal: Option<String>,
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
    /// Send drafts from the current design only.
    Send,
    /// Send drafts from only this proposal.
    #[serde(rename = "sendProposal")]
    SendProposal {
        proposal: String,
    },
    /// The reviewer's: takes back what they wrote in a thread and have not
    /// sent. A thread with nothing else in it goes with it.
    Discard {
        thread: u32,
    },
    /// The reviewer's: the design is right as it stands. What changes
    /// after is shown against it. Whoever keeps the design as it was
    /// accepted does so; the review only has it to tell the agent.
    /// `design` is the [`fingerprint`] of the design the reviewer was
    /// looking at, for whoever keeps it to see that it is the one they
    /// have: one changed since has not been looked at.
    Accept {
        #[serde(default)]
        design: String,
    },
    /// The agent's: it has been given everything sent, and the news.
    Seen,
}

impl Change {
    /// The thread it is done to, by its number, if it is done to one that
    /// is already there.
    pub fn thread(&self) -> Option<u32> {
        match self {
            Change::Comment { .. }
            | Change::Send
            | Change::SendProposal { .. }
            | Change::Accept { .. }
            | Change::Seen => None,
            Change::Reply { thread, .. }
            | Change::Resolve { thread }
            | Change::Reopen { thread }
            | Change::Discard { thread } => Some(*thread),
        }
    }

    /// The same change, as this author's: what a server makes of one it
    /// was sent, whoever the sender said they were. `None` for one that
    /// is not this author's to make.
    pub fn by(self, author: Author) -> Option<Change> {
        match self {
            Change::Comment { proposal, view, on, about, text, .. } => {
                Some(Change::Comment { proposal, view, on, about, author, text })
            }
            Change::Reply { thread, text, .. } => Some(Change::Reply { thread, author, text }),
            other @ (Change::Resolve { .. } | Change::Reopen { .. }) => Some(other),
            other @ (Change::Send
            | Change::SendProposal { .. }
            | Change::Discard { .. }
            | Change::Accept { .. }) => (author == Author::Reviewer).then_some(other),
            Change::Seen => (author == Author::Agent).then_some(Change::Seen),
        }
    }
}

/// A design, as a few letters that are the same for the same sources and
/// as good as never the same for others: each source's name and text, in
/// order. Nothing is kept of it anywhere; two who each have a design work
/// it out and see whether they have the same one.
pub fn fingerprint(sources: &[Source]) -> String {
    // FNV-1a, 64 bits: the same on every target, which a hasher of the
    // standard library's does not promise to be.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut take = |bytes: &[u8]| {
        for byte in bytes {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for source in sources {
        // With what no name or text has in it between them, so that where
        // one ends and the next begins is part of what is hashed.
        take(source.name.as_bytes());
        take(&[0]);
        take(source.text.as_bytes());
        take(&[0]);
    }
    format!("{hash:016x}")
}

/// Something the agent is to be told that is not said in any thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum News {
    /// The reviewer accepted the design as it stood.
    Accepted,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    /// In the order they were started.
    #[serde(default)]
    pub threads: Vec<Thread>,
    /// What the agent has not been told yet, each thing once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub news: Vec<News>,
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
    /// if it was done to one, or says why it could not be.
    pub fn apply(&mut self, change: &Change) -> Result<Option<u32>, String> {
        // What the reviewer writes waits to be sent; the agent's is read
        // as it is written.
        let said = |author: Author, text: &str| -> Result<Message, String> {
            let text = text.trim();
            if text.is_empty() {
                return Err("A comment needs words.".to_string());
            }
            let delivery = match author {
                Author::Reviewer => Delivery::Draft,
                Author::Agent => Delivery::Seen,
            };
            Ok(Message { author, text: text.to_string(), delivery })
        };
        match change {
            Change::Comment { proposal, view, on, about, author, text } => {
                let id = self.threads.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                self.threads.push(Thread {
                    id,
                    proposal: proposal.clone(),
                    view: view.clone(),
                    on: on.clone(),
                    about: about.clone(),
                    state: State::Open,
                    messages: vec![said(*author, text)?],
                });
                Ok(Some(id))
            }
            Change::Reply { thread, author, text } => {
                let message = said(*author, text)?;
                self.thread_mut(*thread)?.messages.push(message);
                Ok(Some(*thread))
            }
            Change::Resolve { thread } => {
                self.thread_mut(*thread)?.state = State::Resolved;
                Ok(Some(*thread))
            }
            Change::Reopen { thread } => {
                self.thread_mut(*thread)?.state = State::Open;
                Ok(Some(*thread))
            }
            Change::Discard { thread } => {
                self.thread_mut(*thread)?.messages.retain(|m| m.delivery != Delivery::Draft);
                self.threads.retain(|t| !t.messages.is_empty());
                Ok(Some(*thread))
            }
            Change::Send | Change::SendProposal { .. } => {
                let scope = match change {
                    Change::SendProposal { proposal } => Some(proposal),
                    _ => None,
                };
                // What is sent is said now: after whatever the agent said
                // in the thread while it was still unsent, so that the
                // last to speak is the one not yet answered.
                for thread in self.threads.iter_mut().filter(|t| t.proposal.as_ref() == scope) {
                    let all = std::mem::take(&mut thread.messages);
                    let (mut unsent, said): (Vec<_>, Vec<_>) =
                        all.into_iter().partition(|m| m.delivery == Delivery::Draft);
                    for message in &mut unsent {
                        message.delivery = Delivery::Sent;
                    }
                    thread.messages = said;
                    thread.messages.extend(unsent);
                }
                Ok(None)
            }
            Change::Accept { .. } => {
                if !self.news.contains(&News::Accepted) {
                    self.news.push(News::Accepted);
                }
                Ok(None)
            }
            Change::Seen => {
                self.deliver(Delivery::Sent, Delivery::Seen);
                self.news.clear();
                Ok(None)
            }
        }
    }

    /// Everything that has got as far as `from` gets to `to`.
    fn deliver(&mut self, from: Delivery, to: Delivery) {
        let messages = self.threads.iter_mut().flat_map(|t| &mut t.messages);
        messages.filter(|m| m.delivery == from).for_each(|m| m.delivery = to);
    }

    /// How many things the reviewer has written and not sent.
    pub fn drafts(&self) -> usize {
        self.threads.iter().flat_map(|t| &t.messages).filter(|m| m.delivery == Delivery::Draft).count()
    }

    pub fn in_design<'a>(&'a self, proposal: Option<&'a str>) -> impl Iterator<Item = &'a Thread> {
        self.threads.iter().filter(move |t| t.proposal.as_deref() == proposal)
    }

    pub fn drafts_in(&self, proposal: Option<&str>) -> usize {
        self.in_design(proposal).flat_map(|t| &t.messages).filter(|m| m.delivery == Delivery::Draft).count()
    }

    /// The threads in which something was sent that the agent has not
    /// been given yet.
    pub fn sent(&self) -> impl Iterator<Item = &Thread> {
        self.threads.iter().filter(|t| t.has(Delivery::Sent))
    }

    /// The review as the agent is shown it: without what the reviewer has
    /// not sent, and so without the threads that are nothing else.
    pub fn without_drafts(&self) -> Review {
        let mut shown = self.clone();
        for thread in &mut shown.threads {
            thread.messages.retain(|m| m.delivery != Delivery::Draft);
        }
        shown.threads.retain(|t| !t.messages.is_empty());
        shown
    }

    /// The threads whose view no longer shows what they are on: the view
    /// is gone, or the box or line was renamed or removed. They are kept,
    /// and have nowhere on a diagram to be.
    pub fn unattached(&self, model: &Model) -> BTreeSet<u32> {
        let anchors = self.anchors(model);
        self.threads.iter().map(|t| t.id).filter(|id| !anchors.contains_key(id)).collect()
    }

    /// Where each attached thread appears on the current diagrams.
    /// The stored subject retains its direction if a shared arrow splits.
    pub fn anchors(&self, model: &Model) -> BTreeMap<u32, Subject> {
        self.anchors_in(model, None)
    }

    /// Resolve a thread only in its own design. A removed proposal cannot
    /// fall back to an identically named view in the base model.
    pub fn unattached_in(&self, ws: &c4_model::Workspace) -> BTreeSet<u32> {
        let mut missing = self.unattached(&ws.model);
        let proposals: BTreeSet<_> = self.threads.iter().filter_map(|t| t.proposal.as_deref()).collect();
        for id in proposals {
            if let Some(diff) = ws.diffs.get(id) {
                for key in self.anchors_in(&diff.model, Some(id)).keys() {
                    missing.remove(key);
                }
            }
        }
        missing
    }

    pub fn anchors_in(&self, model: &Model, proposal: Option<&str>) -> BTreeMap<u32, Subject> {
        let mut out = BTreeMap::new();
        let views: BTreeSet<&str> = self.in_design(proposal).map(|t| t.view.as_str()).collect();
        for id in views {
            let Some(view) = model.compute_view(id) else { continue };
            for thread in self.in_design(proposal).filter(|t| t.view == id) {
                match &thread.on {
                    Subject::Edge(id) => {
                        if let Some(edge) =
                            view.edges.iter().find(|e| e.directions().iter().any(|d| d.id == *id))
                        {
                            out.insert(thread.id, Subject::Edge(edge.id.clone()));
                        }
                    }
                    on if called(&view, on).is_some() => {
                        out.insert(thread.id, on.clone());
                    }
                    _ => {}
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
        Subject::View => Some(view.named()),
        Subject::Node(node) => title(node).map(str::to_string),
        Subject::Edge(edge) => {
            let edge = view.edges.iter().flat_map(|e| e.directions()).find(|e| e.id == *edge)?;
            Some(format!("{} → {}", title(&edge.source)?, title(&edge.target)?))
        }
    }
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
