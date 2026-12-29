//! The review of a design, in words: what has been said, on what, and
//! whose turn it is. And the other way: what someone who names a box or a
//! line of a view means to comment on.

use c4_model::{Model, plural};
use c4_review::{Author, Delivery, News, Review, Subject, Thread, Turn, called};

use crate::{listed, views};

/// `the agent`, as a turn is taken.
fn who(author: Author) -> &'static str {
    match author {
        Author::Reviewer => "the reviewer",
        Author::Agent => "the agent",
    }
}

/// Where a thread is: `on shop.api (“API”) in view shop`.
fn place(thread: &Thread, attached: bool) -> String {
    let (on, view, about) = (if attached { "on" } else { "was on" }, &thread.view, &thread.about);
    let gone = if attached { "" } else { ", which no longer shows it" };
    match &thread.on {
        Subject::View if attached => format!("on view {view} (“{about}”) as a whole"),
        Subject::View => format!("was on view {view} (“{about}”), which is gone"),
        Subject::Node(node) => format!("{on} {node} (“{about}”) in view {view}{gone}"),
        Subject::Edge(edge) => format!("{on} the line {edge} (“{about}”) in view {view}{gone}"),
    }
}

/// A thread: where it is and whose turn, then each thing said, by whom.
/// What was sent and has not been given to the agent yet says it is new.
fn thread_lines(thread: &Thread, attached: bool) -> String {
    let turn = match thread.turn() {
        Turn::Reviewer | Turn::Unsent => format!("Waiting for {}.", who(Author::Reviewer)),
        Turn::Agent => format!("Waiting for {}.", who(Author::Agent)),
        Turn::Resolved => "Resolved.".to_string(),
    };
    let proposal = thread.proposal.as_ref().map_or(String::new(), |id| format!("proposal {id}, "));
    let mut out = format!("#{}, {proposal}{}. {turn}", thread.id, place(thread, attached));
    for message in &thread.messages {
        let new = if message.delivery == Delivery::Sent { " (new)" } else { "" };
        // What runs over several lines stays under who said it.
        let said = message.text.replace('\n', "\n    ");
        out.push_str(&format!("\n  {}{new}: {said}", message.author.word()));
    }
    out
}

/// That the reviewer has written things and not sent them, if so: they
/// are not shown until they are.
fn unsent(review: &Review) -> Option<String> {
    let drafts = review.drafts();
    (drafts > 0).then(|| {
        format!(
            "The reviewer has written {} and not sent {} yet.",
            plural(drafts, "more comment", "more comments"),
            if drafts == 1 { "it" } else { "them" }
        )
    })
}

/// What has been said in the review: the open threads, and with `all` the
/// resolved ones too. Not what the reviewer has written and not sent.
pub fn comments(ws: &c4_model::Workspace, review: &Review, all: bool) -> String {
    let unsent = unsent(review);
    let review = review.without_drafts();
    if review.threads.is_empty() {
        let nothing = "Nothing has been said in the review yet.".to_string();
        return unsent.map_or(nothing.clone(), |unsent| format!("{nothing} {unsent}"));
    }
    let waiting = |turn| review.threads.iter().filter(|t| t.turn() == turn).count();
    let (agent, reviewer) = (waiting(Turn::Agent), waiting(Turn::Reviewer));
    let resolved = review.threads.len() - agent - reviewer;
    let mut out = match agent + reviewer {
        0 => "No thread is open.".to_string(),
        open => format!(
            "{}: {agent} waiting for the agent, {reviewer} for the reviewer.",
            plural(open, "open thread", "open threads")
        ),
    };
    if resolved > 0 {
        let hidden = if all { "" } else { " (not listed: ask for all)" };
        out.push_str(&format!(" {resolved} resolved{hidden}."));
    }
    if let Some(unsent) = unsent {
        out.push_str(&format!(" {unsent}"));
    }
    let unattached = review.unattached_in(ws);
    let shown = review.threads.iter().filter(|t| all || t.is_open());
    let threads: Vec<String> = shown.map(|t| thread_lines(t, !unattached.contains(&t.id))).collect();
    if !threads.is_empty() {
        out.push_str("\n\n");
        out.push_str(&threads.join("\n"));
    }
    out
}

/// What the reviewer has sent and the agent has not been given yet: each
/// thread any of it is in, whole, with what is new marked, and the news
/// that is in no thread. `None` when there is nothing.
pub fn sent(ws: &c4_model::Workspace, review: &Review) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for news in &review.news {
        parts.push(match news {
            News::Accepted => "The reviewer accepted the design as it stands. What you change from here is shown to them against it.".to_string(),
        });
    }
    let review = review.without_drafts();
    let threads: Vec<&Thread> = review.sent().collect();
    if !threads.is_empty() {
        let new = threads.iter().flat_map(|t| &t.messages).filter(|m| m.delivery == Delivery::Sent).count();
        let unattached = review.unattached_in(ws);
        let lines: Vec<String> =
            threads.iter().map(|t| thread_lines(t, !unattached.contains(&t.id))).collect();
        parts.push(format!(
            "The reviewer sent {} in {}:\n\n{}",
            plural(new, "comment", "comments"),
            plural(threads.len(), "thread", "threads"),
            lines.join("\n")
        ));
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// What a comment is to be on, and what the view calls it. `on` names a
/// box of the view by its full name or a line as `source->target` (a step
/// of a dynamic view with `#` and its number after); empty, it is the view
/// as a whole. What the view does not show cannot be commented on, and
/// the answer says what it does show.
pub fn subject(model: &Model, view: &str, on: &str) -> Result<(Subject, String), String> {
    let Some(computed) = model.compute_view(view.trim()) else {
        return Err(format!("There is no view '{view}'. The views are:\n{}", views(model)));
    };
    let on: String = on.split_whitespace().collect();
    // As it is written, if the view shows that: an element may itself be
    // called `edge` or `node`. Else as the viewer's ids have it, with
    // what kind of thing it is before a dot.
    let named = |on: &str| {
        let kind =
            if on.contains("->") { Subject::Edge(on.to_string()) } else { Subject::Node(on.to_string()) };
        called(&computed, &kind).is_some()
    };
    let on = match on.strip_prefix("node.").or(on.strip_prefix("edge.")) {
        Some(rest) if !named(&on) => rest,
        _ => on.as_str(),
    };
    let subject = if on.is_empty() || on == "view" {
        Subject::View
    } else if on.contains("->") {
        // A step may be named without its number where only one is between the two.
        let steps: Vec<&str> = computed
            .edges
            .iter()
            .filter(|e| e.id.strip_prefix(on).is_some_and(|rest| rest.starts_with('#')))
            .map(|e| e.id.as_str())
            .collect();
        Subject::Edge(if steps.len() == 1 { steps[0].to_string() } else { on.to_string() })
    } else {
        Subject::Node(on.to_string())
    };
    match called(&computed, &subject) {
        Some(about) => Ok((subject, about)),
        None if matches!(subject, Subject::Edge(_)) => {
            let lines = computed.edges.iter().map(|e| format!("- {}", e.id)).collect::<Vec<_>>();
            Err(match lines.len() {
                0 => format!("View '{}' shows no lines, so none is '{on}'.", computed.id),
                _ => format!("View '{}' has no line '{on}'. Its lines are:\n{}", computed.id, listed(lines)),
            })
        }
        None => {
            let boxes = computed.nodes.iter().filter(|n| !n.frame).map(|n| format!("- {}", n.id));
            Err(format!(
                "View '{}' does not show '{on}'. It shows:\n{}",
                computed.id,
                listed(boxes.collect())
            ))
        }
    }
}

#[cfg(test)]
#[path = "../tests/review.rs"]
mod tests;
