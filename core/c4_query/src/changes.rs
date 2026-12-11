//! How a model differs from what it was, view by view, in words: what a
//! diagram of each would mark as added, changed or gone.

use c4_model::{Comparison, Delta, Difference, Model, plural};

use crate::listed;

/// One thing that differs: `changed: api (Gateway): title, technology`.
fn line(what: String, difference: &Difference) -> String {
    match difference.delta {
        Delta::Changed => format!("- changed: {what}: {}", difference.what.join(", ")),
        other => format!("- {}: {what}", other.word()),
    }
}

/// What differs in one view: its boxes, then its lines, then the steps
/// that are gone.
fn view_lines(compared: &Comparison) -> Vec<String> {
    let mut lines = Vec::new();
    for (id, difference) in &compared.nodes {
        let title = compared.view.nodes.iter().find(|n| n.id == *id).map_or("", |n| n.title.as_str());
        lines.push(line(format!("{id} ({title})"), difference));
    }
    for (id, difference) in &compared.edges {
        // A step is a line with its number after it.
        let what = if id.contains('#') { "the step" } else { "the line" };
        lines.push(line(format!("{what} {id}"), difference));
    }
    lines.extend(compared.gone_steps.iter().map(|step| format!("- removed: the step “{step}”")));
    lines
}

/// How `now` differs from `before` in the views that are written: each
/// view with something added to it, changed in it or gone from it, and
/// the views that are new or gone themselves.
pub fn changes(before: &Model, now: &Model) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut differing = 0;
    for view in &now.views {
        match now.compare_view(before, &view.id) {
            Some(compared) if compared.count() > 0 => {
                differing += 1;
                parts.push(format!(
                    "{} ({}), {}:\n{}",
                    view.id,
                    view.title,
                    plural(compared.count(), "difference", "differences"),
                    listed(view_lines(&compared))
                ));
            }
            Some(_) => {}
            None => {
                differing += 1;
                parts.push(format!("{} ({}) is a new view.", view.id, view.title));
            }
        }
    }
    for view in before.views.iter().filter(|v| now.view_def(&v.id).is_none()) {
        differing += 1;
        parts.push(format!("{} ({}) is gone: the view was removed.", view.id, view.title));
    }
    if parts.is_empty() {
        return "No view differs from what it was.".into();
    }
    let differ = plural(differing, "view differs from what it was", "views differ from what they were");
    format!("{differ}.\n\n{}", parts.join("\n\n"))
}

#[cfg(test)]
#[path = "../tests/changes.rs"]
mod tests;
