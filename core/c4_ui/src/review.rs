//! The review of a design, on the screen: where the comments are, what
//! each thread says, and what typing into one does.
//!
//! A front end draws a [`Pin`] at the point given, a [`Discussion`] in the
//! panel, and for each [`Compose`] somewhere to type with a button beside
//! it, which reports [`C4Ui::say`] with the id and what was typed. What it
//! is then to send wherever the review is kept comes from
//! [`C4Ui::take_changes`]; what is kept there comes back by
//! [`C4Ui::set_review`].

use std::collections::BTreeSet;

use c4_layout::Diagram;
use c4_model::{Text, plural};
use c4_review::{Author, Change, Review, Subject, Thread};
use serde::Serialize;

use crate::{Block, C4Ui, Details, Item, Screen, Section, Selection};

/// A review going on here.
#[derive(Default)]
pub(crate) struct Reviewing {
    /// What has been said.
    pub(crate) said: Review,
    /// The threads with nowhere on a diagram to be.
    unattached: BTreeSet<u32>,
    /// What was done here and has not been taken yet.
    outbox: Vec<Change>,
    show_resolved: bool,
    /// What to tell the reviewer that is not in any thread: that
    /// something they did was not kept. Empty for nothing.
    notice: String,
    /// The threads started here that whoever keeps the review has not
    /// been heard to have: each has only the number this gave it, which
    /// there may be another thread's. Nothing is done to one by number
    /// until the review comes back with it.
    unkept: BTreeSet<u32>,
}

/// Where on the diagram there is something said: one for each box and
/// line with a thread still open. Tapping one is tapping what it is on.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    /// The box or line it is on, as a tap reports it.
    pub id: String,
    /// Its middle, in the diagram's coordinates.
    pub x: f64,
    pub y: f64,
    /// How many threads are open there.
    pub text: String,
    pub hint: String,
    /// Whose turn it is: the reviewer's, if any thread there waits for
    /// them.
    pub waits_for: Author,
}

/// Somewhere to type. `id` is what to pass to [`C4Ui::say`] with the text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Compose {
    pub id: String,
    /// What it says while it is empty.
    pub placeholder: String,
    /// What the button beside it says.
    pub send: String,
}

/// One thing somebody said.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Said {
    /// Who, in words.
    pub who: String,
    pub author: Author,
    pub text: Vec<Block>,
}

/// A thread, as the panel shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    /// `thread.<n>`.
    pub id: String,
    /// Its number, and where it was if that is nowhere now.
    pub title: String,
    /// Whose turn it is, or that it is resolved.
    pub status: String,
    pub waits_for: Option<Author>,
    pub messages: Vec<Said>,
    /// `None` once it is resolved.
    pub reply: Option<Compose>,
    /// Resolves it, or opens it again.
    pub actions: Vec<Item>,
}

/// What is said about what the panel shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Discussion {
    pub title: String,
    pub threads: Vec<Conversation>,
    /// Starts a thread.
    pub compose: Compose,
    /// Shows the resolved threads, or hides them; `None` when there is
    /// none.
    pub resolved: Option<Item>,
}

/// Whose turn it is, as the reviewer reads it.
fn status(thread: &Thread) -> &'static str {
    match thread.waits_for() {
        Some(Author::Reviewer) => "Waiting for you",
        Some(Author::Agent) => "Waiting for the agent",
        None => "Resolved",
    }
}

/// The start of what was said first, for a row or a tooltip.
fn opening(thread: &Thread) -> String {
    let line = thread.messages.first().and_then(|m| m.text.lines().next()).unwrap_or_default();
    if line.chars().count() > 80 {
        format!("{}…", line.chars().take(79).collect::<String>())
    } else {
        line.to_string()
    }
}

/// Where a box or a line of a diagram has a pin: the corner of a box, the
/// middle of a line.
fn pin_point(diagram: &Diagram, subject: &Subject) -> Option<(f64, f64)> {
    match subject {
        Subject::View => None,
        Subject::Node(id) => diagram.nodes.iter().find(|n| n.id == *id).map(|n| (n.x + n.width, n.y)),
        Subject::Edge(id) => diagram.edges.iter().find(|e| e.id == *id).map(|e| {
            let middle = e.middle();
            (middle.x, middle.y)
        }),
    }
}

impl C4Ui {
    /// The review as it is kept, in the text of its file: from now on the
    /// screen shows it and offers to add to it. Text that is not a review
    /// is one in which nothing has been said.
    pub fn set_review(&mut self, text: &str) -> Screen {
        let reviewing = self.review.get_or_insert_default();
        reviewing.said = Review::read(text).unwrap_or_default();
        // As it is kept: every thread in it has the number it has there.
        reviewing.unkept.clear();
        self.review_changed();
        self.screen()
    }

    /// What has been done to the review here since this was last asked,
    /// for whoever keeps it: each a [`Change`] to apply there too.
    pub fn take_changes(&mut self) -> Vec<Change> {
        self.review.as_mut().map(|r| std::mem::take(&mut r.outbox)).unwrap_or_default()
    }

    /// Whoever keeps the review would not have these, which were done
    /// here and taken with [`C4Ui::take_changes`]; `why`, in its words.
    /// The screen says so until the notice is tapped, with what was
    /// written, so that it is not lost with the saying of it. Call it
    /// after [`C4Ui::set_review`] with the review as it is kept.
    pub fn not_kept(&mut self, changes: &[Change], why: &str) -> Screen {
        let written: Vec<String> = changes
            .iter()
            .filter_map(|change| match change {
                Change::Comment { text, .. } | Change::Reply { text, .. } => {
                    Some(format!("“{}”", text.trim()))
                }
                _ => None,
            })
            .collect();
        let what = match written.is_empty() {
            true => "What you did was not kept.".to_string(),
            false => format!("What you wrote was not kept: {}.", written.join(", ")),
        };
        if let Some(reviewing) = &mut self.review
            && !changes.is_empty()
        {
            // After what is already said and not yet dismissed: that was
            // lost too, and is not lost again to this.
            let said = format!("{what} {}", why.trim()).trim().to_string();
            reviewing.notice = match reviewing.notice.is_empty() {
                true => said,
                false => format!("{}\n{said}", reviewing.notice),
            };
        }
        self.screen()
    }

    /// The notice that something was not kept, if there is one: tapping
    /// it takes it away.
    pub(crate) fn notice_item(&self) -> Option<Item> {
        let notice = &self.review.as_ref()?.notice;
        (!notice.is_empty()).then(|| Item::new("notice.close", notice).hint("Dismiss"))
    }

    /// The user typed `text` into the [`Compose`] with this id and sent
    /// it. Unknown ids and no words do nothing.
    pub fn say(&mut self, id: &str, text: &str) -> Screen {
        let change = match id.split_once('.') {
            None if id == "comment" => self.subject().and_then(|on| {
                let view = self.workspace.model.compute_view(&self.view)?;
                let about = c4_review::called(&view, &on)?;
                let (view, author, text) = (view.id, Author::Reviewer, text.to_string());
                Some(Change::Comment { view, on, about, author, text })
            }),
            Some(("reply", thread)) => thread.parse().ok().map(|thread| Change::Reply {
                thread,
                author: Author::Reviewer,
                text: text.to_string(),
            }),
            _ => None,
        };
        if let Some(change) = change {
            self.change(change);
        }
        self.screen()
    }

    /// What of a tap is the review's; the rest do nothing.
    pub(crate) fn tap_review(&mut self, id: &str) {
        let Some(reviewing) = &mut self.review else { return };
        let number = |text: &str| text.parse::<u32>().ok();
        match id.split_once('.') {
            None if id == "review" => {
                self.selected =
                    if self.selected == Selection::View { Selection::Nothing } else { Selection::View };
            }
            None if id == "resolved" => reviewing.show_resolved = !reviewing.show_resolved,
            Some(("notice", "close")) => reviewing.notice.clear(),
            Some(("thread", n)) => {
                if let Some(n) = number(n) {
                    self.go_to_thread(n);
                }
            }
            Some(("resolve", n)) => {
                if let Some(thread) = number(n) {
                    self.change(Change::Resolve { thread });
                }
            }
            Some(("reopen", n)) => {
                if let Some(thread) = number(n) {
                    self.change(Change::Reopen { thread });
                }
            }
            _ => {}
        }
    }

    /// Does something to the review here, and remembers it for whoever
    /// keeps the review. What cannot be done is not passed on.
    fn change(&mut self, change: Change) {
        let Some(reviewing) = &mut self.review else { return };
        // Not to a thread that is known by a number of this's own making.
        if change.thread().is_some_and(|thread| reviewing.unkept.contains(&thread)) {
            return;
        }
        if let Ok(thread) = reviewing.said.apply(&change) {
            if matches!(change, Change::Comment { .. }) {
                reviewing.unkept.insert(thread);
            }
            reviewing.outbox.push(change);
            self.review_changed();
        }
    }

    /// After the review or the model changed: which threads have nowhere
    /// to be.
    pub(crate) fn review_changed(&mut self) {
        if let Some(reviewing) = &mut self.review {
            reviewing.unattached = reviewing.said.unattached(&self.workspace.model);
        }
    }

    /// What a new comment would be on.
    fn subject(&self) -> Option<Subject> {
        match &self.selected {
            Selection::Nothing => None,
            Selection::View => Some(Subject::View),
            Selection::Node(fqn) => Some(Subject::Node(fqn.clone())),
            Selection::Edge(id) => Some(Subject::Edge(id.clone())),
        }
    }

    /// Shows what a thread is on: its view, with its box or line
    /// selected. One with nowhere to be is in the panel about the view.
    fn go_to_thread(&mut self, id: u32) {
        let Some(reviewing) = &self.review else { return };
        let Some(thread) = reviewing.said.thread(id) else { return };
        if reviewing.unattached.contains(&id) {
            self.selected = Selection::View;
            return;
        }
        let (view, on) = (thread.view.clone(), thread.on.clone());
        self.show(&view);
        self.selected = match on {
            Subject::View => Selection::View,
            Subject::Node(fqn) => Selection::Node(fqn),
            Subject::Edge(edge) => Selection::Edge(edge),
        };
    }

    /// Whether a thread has nowhere on a diagram to be.
    fn unattached(&self, thread: &Thread) -> bool {
        self.review.as_ref().is_some_and(|r| r.unattached.contains(&thread.id))
    }

    /// The button that opens the comments on the view; says how many
    /// threads are open in all.
    pub(crate) fn review_item(&self) -> Option<Item> {
        let review = &self.review.as_ref()?.said;
        let open = review.threads.iter().filter(|t| t.is_open()).count();
        let mine = review.threads.iter().filter(|t| t.waits_for() == Some(Author::Reviewer)).count();
        let mut item = Item::new("review", "Comments").hint(match (open, mine) {
            (0, _) => "Comment on this view as a whole".to_string(),
            (_, 0) => format!("{}, none waiting for you", plural(open, "open thread", "open threads")),
            _ => format!("{}, {mine} waiting for you", plural(open, "open thread", "open threads")),
        });
        if open > 0 {
            item = item.detail(open.to_string());
        }
        item.selected = self.selected == Selection::View;
        Some(item)
    }

    pub(crate) fn pins(&self) -> Vec<Pin> {
        let (Some(reviewing), Some(diagram)) = (&self.review, &self.diagram) else { return Vec::new() };
        let mut pins: Vec<Pin> = Vec::new();
        for thread in reviewing.said.threads.iter().filter(|t| t.view == self.view && t.is_open()) {
            let Some((x, y)) = pin_point(diagram, &thread.on) else { continue };
            let waits_for = thread.waits_for().unwrap_or(Author::Agent);
            let id = thread.on.id();
            match pins.iter_mut().find(|p| p.id == id) {
                Some(pin) => {
                    pin.text = (pin.text.parse::<usize>().unwrap_or(1) + 1).to_string();
                    if waits_for == Author::Reviewer {
                        pin.waits_for = waits_for;
                    }
                }
                None => pins.push(Pin { id, x, y, text: "1".into(), hint: String::new(), waits_for }),
            }
        }
        for pin in &mut pins {
            let threads = plural(pin.text.parse().unwrap_or(1), "comment thread", "comment threads");
            pin.hint = match pin.waits_for {
                Author::Reviewer => format!("{threads}, waiting for you"),
                Author::Agent => format!("{threads}, waiting for the agent"),
            };
        }
        pins
    }

    fn conversation(&self, thread: &Thread) -> Conversation {
        let title = if self.unattached(thread) {
            let model = &self.workspace.model;
            let view = model.view_def(&thread.view).map_or(thread.view.as_str(), |v| v.title.as_str());
            match &thread.on {
                Subject::View => format!("#{} · was on “{view}”, which is gone", thread.id),
                _ => format!("#{} · was on “{}” in “{view}”", thread.id, thread.about),
            }
        } else {
            format!("#{}", thread.id)
        };
        let messages = thread
            .messages
            .iter()
            .map(|m| Said {
                who: match m.author {
                    Author::Reviewer => "You".into(),
                    Author::Agent => "Agent".into(),
                },
                author: m.author,
                text: self.reader().blocks(&Text::markdown(&m.text)),
            })
            .collect();
        let (reply, action) = if thread.is_open() {
            let reply = Compose {
                id: format!("reply.{}", thread.id),
                placeholder: "Reply…".into(),
                send: "Reply".into(),
            };
            let resolve = Item::new(format!("resolve.{}", thread.id), "Resolve")
                .hint("Settled: take it off the diagram, and keep what was said");
            (Some(reply), resolve)
        } else {
            (None, Item::new(format!("reopen.{}", thread.id), "Reopen").hint("Not settled after all"))
        };
        // Until it is kept, there is nothing more to do to it: only to
        // read it, and to wait.
        let kept = !self.review.as_ref().is_some_and(|r| r.unkept.contains(&thread.id));
        Conversation {
            id: format!("thread.{}", thread.id),
            title,
            status: if kept { status(thread) } else { "Not kept yet" }.to_string(),
            waits_for: thread.waits_for(),
            messages,
            reply: reply.filter(|_| kept),
            actions: if kept { vec![action] } else { Vec::new() },
        }
    }

    /// What is said about the thing selected, and somewhere to say more.
    pub(crate) fn discussion(&self) -> Option<Discussion> {
        let reviewing = self.review.as_ref()?;
        let on = self.subject()?;
        // Those on what is selected; and with the view, those with nowhere
        // to be, whatever view they were made in.
        let here = |t: &&Thread| match self.unattached(t) {
            true => on == Subject::View,
            false => t.view == self.view && t.on == on,
        };
        let mut threads: Vec<&Thread> = reviewing.said.threads.iter().filter(here).collect();
        threads.sort_by_key(|t| self.unattached(t));
        let show_resolved = reviewing.show_resolved;
        let resolved = threads.iter().filter(|t| !t.is_open()).count();
        let shown = threads.iter().filter(|t| t.is_open() || show_resolved);
        Some(Discussion {
            title: "Comments".into(),
            threads: shown.map(|t| self.conversation(t)).collect(),
            compose: Compose {
                id: "comment".into(),
                placeholder: match on {
                    Subject::View => "What should change in this view?".into(),
                    Subject::Node(_) | Subject::Edge(_) => "What should change here?".into(),
                },
                send: "Comment".into(),
            },
            resolved: (resolved > 0).then(|| {
                let mut item = Item::new("resolved", format!("{resolved} resolved")).hint(if show_resolved {
                    "Hide what is settled"
                } else {
                    "Show what is settled"
                });
                item.selected = show_resolved;
                item
            }),
        })
    }

    /// The panel about the view as a whole: what is said of it, and where
    /// everything else that is still open is.
    pub(crate) fn view_details(&self) -> Option<Details> {
        let review = &self.review.as_ref()?.said;
        let model = &self.workspace.model;
        let view = model.view_def(&self.view)?;
        let row = |thread: &Thread, detail: String| {
            Item::new(format!("thread.{}", thread.id), &thread.about).detail(detail).hint(opening(thread))
        };
        let elsewhere = |t: &&Thread| t.is_open() && !self.unattached(t);
        let here: Vec<Item> = review
            .threads
            .iter()
            .filter(elsewhere)
            .filter(|t| t.view == self.view && t.on != Subject::View)
            .map(|t| row(t, status(t).to_string()))
            .collect();
        let other: Vec<Item> = review
            .threads
            .iter()
            .filter(elsewhere)
            .filter(|t| t.view != self.view)
            .map(|t| {
                let title = model.view_def(&t.view).map_or(t.view.as_str(), |v| v.title.as_str());
                // One on a view as a whole is already called by the view.
                match t.on {
                    Subject::View => row(t, status(t).to_string()),
                    _ => row(t, format!("{title} · {}", status(t))),
                }
            })
            .collect();
        let mut sections = Vec::new();
        if !here.is_empty() {
            sections.push(Section { title: "On this diagram".into(), rows: here });
        }
        if !other.is_empty() {
            sections.push(Section { title: "In other views".into(), rows: other });
        }
        Some(Details {
            title: view.title.clone(),
            subtitle: format!("view · {}", view.id),
            technology: String::new(),
            description: self.reader().blocks(&view.description),
            tags: Vec::new(),
            links: Vec::new(),
            actions: Vec::new(),
            sections,
            discussion: None,
            close: Item::new("details.close", "Close"),
        })
    }
}

#[cfg(test)]
#[path = "../tests/review.rs"]
mod tests;
