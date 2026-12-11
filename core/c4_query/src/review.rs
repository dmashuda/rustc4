//! The review of a design, in words: what has been said, on what, and
//! whose turn it is. And the other way: what someone who names a box or a
//! line of a view means to comment on.

use c4_model::{Model, plural};
use c4_review::{Author, Review, Subject, Thread, called};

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
fn thread_lines(thread: &Thread, attached: bool) -> String {
    let turn = match thread.waits_for() {
        Some(author) => format!("Waiting for {}.", who(author)),
        None => "Resolved.".to_string(),
    };
    let mut out = format!("#{}, {}. {turn}", thread.id, place(thread, attached));
    for message in &thread.messages {
        // What runs over several lines stays under who said it.
        out.push_str(&format!("\n  {}: {}", message.author.word(), message.text.replace('\n', "\n    ")));
    }
    out
}

/// What has been said in the review: the open threads, and with `all` the
/// resolved ones too.
pub fn comments(model: &Model, review: &Review, all: bool) -> String {
    if review.threads.is_empty() {
        return "Nothing has been said in the review yet.".into();
    }
    let waiting = |author| review.threads.iter().filter(|t| t.waits_for() == Some(author)).count();
    let (agent, reviewer) = (waiting(Author::Agent), waiting(Author::Reviewer));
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
    let unattached = review.unattached(model);
    let shown = review.threads.iter().filter(|t| all || t.is_open());
    let threads: Vec<String> = shown.map(|t| thread_lines(t, !unattached.contains(&t.id))).collect();
    if !threads.is_empty() {
        out.push_str("\n\n");
        out.push_str(&threads.join("\n"));
    }
    out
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
