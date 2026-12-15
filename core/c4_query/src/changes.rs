//! How a model differs from what it was, in words: each thing a diagram
//! would mark as added, changed or gone, said once, with the views that
//! show it so. One element is in many views, and a change to it is one
//! change.

use c4_model::{Comparison, Delta, Difference, Model, plural};

use crate::listed;

/// No line names more views than this; the rest are counted.
const MAX_VIEWS: usize = 6;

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
        // A dynamic view's lines are its steps.
        let what = if compared.view.kind.is_dynamic() { "the step" } else { "the line" };
        lines.push(line(format!("{what} {id}"), difference));
    }
    lines.extend(compared.gone_steps.iter().map(|step| format!("- removed: the step “{step}”")));
    lines
}

/// The views that show something: `In views shop, api and 3 more.`
fn shown_in(views: &[&str]) -> String {
    let named = views.iter().take(MAX_VIEWS).copied().collect::<Vec<_>>().join(", ");
    let word = if views.len() == 1 { "view" } else { "views" };
    match views.len().saturating_sub(MAX_VIEWS) {
        0 => format!("In {word} {named}."),
        more => format!("In {word} {named} and {more} more."),
    }
}

/// How `now` differs from `before` in the views that are written: each
/// thing added, changed or gone, once, with the views it is so in, and
/// then the views that are new or gone themselves. Something that differs
/// one way in one view and another way in another is said for each.
pub fn changes(before: &Model, now: &Model) -> String {
    // What differs, as it is said, with the views that show it, in the
    // order first met.
    let mut differing: Vec<(String, Vec<&str>)> = Vec::new();
    let mut views = 0;
    let mut whole: Vec<String> = Vec::new();
    for view in &now.views {
        match now.compare_view(before, &view.id) {
            Some(compared) if compared.count() > 0 => {
                views += 1;
                for said in view_lines(&compared) {
                    match differing.iter_mut().find(|(line, _)| *line == said) {
                        Some((_, shown)) => shown.push(&view.id),
                        None => differing.push((said, vec![&view.id])),
                    }
                }
            }
            Some(_) => {}
            None => whole.push(format!("{} ({}) is a new view.", view.id, view.path())),
        }
    }
    for view in before.views.iter().filter(|v| now.view_def(&v.id).is_none()) {
        whole.push(format!("{} ({}) is gone: the view was removed.", view.id, view.path()));
    }
    let mut parts: Vec<String> = Vec::new();
    if !differing.is_empty() {
        let (things, were) = match differing.len() {
            1 => ("1 thing differs".to_string(), "it was"),
            many => (format!("{many} things differ"), "they were"),
        };
        let lines = differing.iter().map(|(said, shown)| format!("{said}. {}", shown_in(shown)));
        parts.push(format!(
            "{things} from what {were}, in {}:\n{}",
            plural(views, "view", "views"),
            listed(lines.collect())
        ));
    }
    if !whole.is_empty() {
        parts.push(whole.join("\n"));
    }
    if parts.is_empty() {
        return "No view differs from what it was.".into();
    }
    parts.join("\n\n")
}

#[cfg(test)]
#[path = "../tests/changes.rs"]
mod tests;
