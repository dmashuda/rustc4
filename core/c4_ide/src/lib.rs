//! What an editor asks about a source file, answered in lines and columns.
//!
//! Positions here count as the model's do: lines and columns from 1, a
//! column being a character (not a byte, not a UTF-16 unit). Whoever speaks
//! to an editor converts at the edge. Every answer takes the text of the
//! file as the editor has it, which may not be what was saved.

mod complete;
mod tokens;

pub use complete::{Completion, CompletionKind, completions};
pub use tokens::{Token, TokenKind, tokens};

use c4_model::{Model, Reference, Severity, Target, Tree, Workspace};

/// From `start` up to, not including, `end`. Each is (line, column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: (u32, u32),
    pub end: (u32, u32),
}

/// A diagnostic with the stretch of text it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub range: Range,
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Element,
    View,
}

/// One entry in a file's outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    /// As it is written: an element's name, a view's id.
    pub name: String,
    /// What else to say beside it: an element's kind and title.
    pub detail: String,
    pub kind: SymbolKind,
    /// All of it, from its first line to its closing `}`.
    pub range: Range,
    /// Its name, where it is written.
    pub selection: Range,
    /// The elements written inside it, in this file.
    pub children: Vec<Symbol>,
}

/// The problems in one file. A diagnostic points at a position; it is
/// widened to the word there, so an editor has something to underline.
pub fn problems(ws: &Workspace, file: &str, text: &str) -> Vec<Problem> {
    let lines: Vec<&str> = text.lines().collect();
    ws.diagnostics
        .iter()
        .filter(|d| d.file == file)
        .map(|d| Problem {
            range: word_at(&lines, d.line, d.col),
            severity: d.severity,
            message: d.message.clone(),
        })
        .collect()
}

/// What `file` defines, nested as it is written: elements inside the
/// elements they are written in, deployment nodes and the instances in
/// them the same way, and the views.
pub fn outline(model: &Model, file: &str, text: &str) -> Vec<Symbol> {
    let lines: Vec<&str> = text.lines().collect();
    let mut symbols = Vec::new();
    for tree in [&model.logical, &model.deployment] {
        let here = |i: usize| tree.elements[i].origin.file == file;
        // An element at the top of this file: written here, with its parent
        // (if any) written somewhere else, as by `extend`.
        symbols.extend(
            (0..tree.elements.len())
                .filter(|&i| here(i) && tree.elements[i].parent.is_none_or(|p| !here(p)))
                .map(|i| element(tree, i, file, &lines)),
        );
    }
    // In the order written, whichever block came first.
    symbols.sort_by_key(|s| s.range.start);
    for view in &model.views {
        let Some(origin) = view.origin.as_ref().filter(|o| o.file == file) else { continue };
        symbols.push(Symbol {
            name: view.id.clone(),
            detail: if view.title == view.id { String::new() } else { view.title.clone() },
            kind: SymbolKind::View,
            range: lines_range(&lines, origin.line, origin.end),
            selection: name_on(&lines, origin.line, &view.id),
            children: Vec::new(),
        });
    }
    symbols
}

fn element(model: &Tree, i: usize, file: &str, lines: &[&str]) -> Symbol {
    let el = &model.elements[i];
    let detail = if el.title.is_empty() || el.title == el.name {
        el.kind.clone()
    } else {
        format!("{} · {}", el.kind, el.title)
    };
    Symbol {
        name: el.name.clone(),
        detail,
        kind: SymbolKind::Element,
        range: lines_range(lines, el.origin.line, el.origin.end),
        selection: name_on(lines, el.origin.line, &el.name),
        children: el
            .children
            .iter()
            .filter(|&&c| model.elements[c].origin.file == file)
            .map(|&c| element(model, c, file, lines))
            .collect(),
    }
}

fn line_length(lines: &[&str], line: u32) -> u32 {
    let text = lines.get(line as usize - 1).copied().unwrap_or_default();
    text.trim_end_matches('\r').chars().count() as u32
}

/// Whole lines, from the start of `first` to the end of `last`.
fn lines_range(lines: &[&str], first: u32, last: u32) -> Range {
    Range { start: (first, 1), end: (last, line_length(lines, last) + 1) }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `name` as a word on `line`, or the start of the line if it is not there.
fn name_on(lines: &[&str], line: u32, name: &str) -> Range {
    let text: Vec<char> = lines.get(line as usize - 1).copied().unwrap_or_default().chars().collect();
    let wanted: Vec<char> = name.chars().collect();
    let found = (0..text.len()).find(|&i| {
        text[i..].starts_with(&wanted)
            && (i == 0 || !is_word(text[i - 1]))
            && text.get(i + wanted.len()).is_none_or(|&c| !is_word(c))
    });
    match found {
        Some(i) => Range { start: (line, i as u32 + 1), end: (line, (i + wanted.len()) as u32 + 1) },
        None => Range { start: (line, 1), end: (line, 1) },
    }
}

/// The word that starts at `col` on `line`; one character if it is not
/// the start of a word, and nothing past the end of the line.
fn word_at(lines: &[&str], line: u32, col: u32) -> Range {
    let text: Vec<char> = lines
        .get((line as usize).wrapping_sub(1))
        .copied()
        .unwrap_or_default()
        .trim_end_matches('\r')
        .chars()
        .collect();
    let at = col.saturating_sub(1) as usize;
    let length = match text.get(at) {
        None => 0,
        Some(&c) if !is_word(c) => 1,
        Some(_) => text[at..].iter().take_while(|&&c| is_word(c)).count(),
    };
    Range { start: (line, col), end: (line, col + length as u32) }
}

/// A place in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub range: Range,
}

/// What to show over a name: Markdown, and the name it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hover {
    pub range: Range,
    pub markdown: String,
}

/// The name written at `at` (or ending there, as a cursor just after a
/// word is), if it means an element or a kind.
fn reference_at<'a>(ws: &'a Workspace, file: &str, (line, col): (u32, u32)) -> Option<&'a Reference> {
    let here = ws.references.iter().filter(|r| r.file == file && r.line == line);
    let mut found = None;
    for r in here {
        if r.col <= col && col < r.col + r.len {
            return Some(r);
        }
        if col == r.col + r.len {
            found = Some(r);
        }
    }
    found
}

fn range_of(r: &Reference) -> Range {
    Range { start: (r.line, r.col), end: (r.line, r.col + r.len) }
}

/// Where what is named at `at` is defined: an element's name in its
/// definition (a deployment node's or a named instance's likewise), a
/// kind's in the specification.
pub fn definition(ws: &Workspace, file: &str, at: (u32, u32)) -> Option<Location> {
    defined(ws, &reference_at(ws, file, at)?.to)
}

fn defined(ws: &Workspace, to: &Target) -> Option<Location> {
    let model = &ws.model;
    let (origin, name) = match to {
        Target::Element(i) => (&model.elements[*i].origin, &model.elements[*i].name),
        Target::Kind(k) => (&model.kinds.get(k)?.origin, k),
        Target::Node(i) => (&model.deployment.elements[*i].origin, &model.deployment.elements[*i].name),
        Target::NodeKind(k) => (&model.node_kinds.get(k)?.origin, k),
    };
    let length = name.chars().count() as u32;
    Some(Location {
        file: origin.file.clone(),
        range: Range { start: (origin.line, origin.col), end: (origin.line, origin.col + length) },
    })
}

/// Every target that goes by the name `to` does: an element, and with it
/// the instances that have no name of their own (`instanceOf shop.api` is
/// `api` because the element is), from whichever of them was pointed at.
fn namesakes(ws: &Workspace, to: &Target) -> Vec<Target> {
    let model = &ws.model;
    // Named where the element is: that place means the element.
    let unnamed = |node: usize| {
        let el = &model.deployment.elements[node];
        el.instance_of.filter(|of| {
            ws.references.iter().any(|r| {
                r.to == Target::Element(*of)
                    && (r.file.as_str(), r.line, r.col)
                        == (el.origin.file.as_str(), el.origin.line, el.origin.col)
            })
        })
    };
    let element = match to {
        Target::Element(i) => *i,
        Target::Node(i) => match unnamed(*i) {
            Some(of) => of,
            None => return vec![to.clone()],
        },
        Target::Kind(_) | Target::NodeKind(_) => return vec![to.clone()],
    };
    let mut all = vec![Target::Element(element)];
    all.extend(
        (0..model.deployment.elements.len()).filter(|&n| unnamed(n) == Some(element)).map(Target::Node),
    );
    all
}

/// Everywhere what is named at `at` is written, in every file, in the
/// order of the files and down each: an element's name wherever it is
/// part of a name, a kind's wherever something is of that kind. With
/// `declaration`, where it is defined is one of them.
pub fn references(ws: &Workspace, file: &str, at: (u32, u32), declaration: bool) -> Vec<Location> {
    let Some(reference) = reference_at(ws, file, at) else { return Vec::new() };
    let all = namesakes(ws, &reference.to);
    // Of the element, for an instance named as it is.
    let defined = if declaration { None } else { defined(ws, &all[0]) };
    let mut found: Vec<Location> = ws
        .references
        .iter()
        .filter(|r| all.contains(&r.to))
        .map(|r| Location { file: r.file.clone(), range: range_of(r) })
        .filter(|l| defined.as_ref() != Some(l))
        .collect();
    // An instance with no name of its own is written where the element is.
    found.dedup();
    found
}

/// The name at `at`, if it can be given another: an element's, a
/// deployment node's or an instance's. Otherwise, why not.
pub fn renamable(ws: &Workspace, file: &str, at: (u32, u32)) -> Result<Range, String> {
    let Some(reference) = reference_at(ws, file, at) else {
        return Err("There is no element's name here to rename.".into());
    };
    match &reference.to {
        Target::Element(_) | Target::Node(_) => Ok(range_of(reference)),
        // A view's `where kind is ...` names a kind too, and is not known
        // as a place it is written.
        Target::Kind(k) | Target::NodeKind(k) => Err(format!(
            "Renaming a kind is not supported yet; change '{k}' in the specification and wherever the problems then point."
        )),
    }
}

/// What to write `name` over, in every file, for what is named at `at` to
/// be called `name` everywhere. Nothing is changed if the model could not
/// stay as it is: `name` is not a name, or something beside it has it.
pub fn rename(ws: &Workspace, file: &str, at: (u32, u32), name: &str) -> Result<Vec<Location>, String> {
    renamable(ws, file, at)?;
    let mut chars = name.chars();
    let starts = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_');
    if !starts || !chars.all(|c| is_word(c) || c == '-') || name.ends_with('-') || name.contains("--") {
        return Err(format!(
            "'{name}' cannot be a name: use letters, digits, '_' and '-', starting with a letter or '_'."
        ));
    }
    let Some(reference) = reference_at(ws, file, at) else { return Ok(Vec::new()) };
    for target in namesakes(ws, &reference.to) {
        let (tree, i) = match target {
            Target::Element(i) => (&ws.model.logical, i),
            Target::Node(i) => (&ws.model.deployment, i),
            Target::Kind(_) | Target::NodeKind(_) => continue,
        };
        let el = &tree.elements[i];
        let taken = tree
            .elements
            .iter()
            .enumerate()
            .find(|(j, other)| *j != i && other.parent == el.parent && other.name == name);
        if let Some((_, other)) = taken {
            return Err(format!("There is already a '{}'; choose another name.", other.fqn));
        }
    }
    Ok(references(ws, file, at, true))
}

/// What is named at `at`, in a few lines.
pub fn hover(ws: &Workspace, file: &str, at: (u32, u32)) -> Option<Hover> {
    let reference = reference_at(ws, file, at)?;
    let model = &ws.model;
    let markdown = match &reference.to {
        Target::Element(i) => element_card(model, &model.logical, *i),
        Target::Kind(k) => kind_card(model, k, false)?,
        Target::Node(i) => element_card(model, &model.deployment, *i),
        Target::NodeKind(k) => kind_card(model, k, true)?,
    };
    Some(Hover { range: range_of(reference), markdown })
}

/// An element of the model, or a node or an instance of its deployment.
fn element_card(whole: &Model, model: &Tree, i: usize) -> String {
    let el = &model.elements[i];
    let mut parts = Vec::new();
    let title = if el.title.is_empty() { &el.name } else { &el.title };
    parts.push(format!("**{}** · {}", escape(title), escape(&el.kind)));
    let mut line = format!("`{}`", el.fqn);
    if let Some(of) = el.instance_of {
        line.push_str(&format!(" · instance of `{}`", whole.elements[of].fqn));
    }
    if !el.technology.is_empty() {
        line.push_str(&format!(" · {}", escape(&el.technology)));
    }
    parts.push(line);
    // The description is Markdown already.
    let text = if el.description.is_empty() { &el.summary } else { &el.description };
    if !text.is_empty() {
        parts.push(text.clone());
    }
    let uses = model.relations.iter().filter(|r| r.source == i).count();
    let used = model.relations.iter().filter(|r| r.target == i).count();
    let mut facts = Vec::new();
    if !el.children.is_empty() {
        facts.push(count(el.children.len(), "element", "inside"));
    }
    if uses > 0 {
        facts.push(format!("uses {}", count(uses, "element", "")));
    }
    if used > 0 {
        facts.push(format!("used by {}", count(used, "element", "")));
    }
    if !facts.is_empty() {
        let mut text = facts.join(", ");
        text[..1].make_ascii_uppercase();
        parts.push(text);
    }
    if !el.tags.is_empty() {
        parts.push(el.tags.iter().map(|t| format!("`#{t}`")).collect::<Vec<_>>().join(" "));
    }
    parts.join("\n\n")
}

fn kind_card(model: &Model, name: &str, node: bool) -> Option<String> {
    let (kinds, tree, what) = if node {
        (&model.node_kinds, &model.deployment, "deployment node")
    } else {
        (&model.kinds, &model.logical, "element")
    };
    let kind = kinds.get(name)?;
    let mut parts = vec![format!("**{}** · {what} kind", escape(name))];
    if !kind.notation.is_empty() {
        parts.push(escape(&kind.notation));
    }
    if !kind.technology.is_empty() {
        parts.push(format!("Technology: {}", escape(&kind.technology)));
    }
    let n = tree.elements.iter().filter(|e| e.kind == name && (!node || e.instance_of.is_none())).count();
    parts.push(
        format!("{} of this kind", count(n, if node { "node" } else { "element" }, "")).trim().to_string(),
    );
    if !kind.tags.is_empty() {
        parts.push(kind.tags.iter().map(|t| format!("`#{t}`")).collect::<Vec<_>>().join(" "));
    }
    Some(parts.join("\n\n"))
}

/// `3 elements inside`, `1 element`.
fn count(n: usize, what: &str, after: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {what}{s} {after}").trim_end().to_string()
}

/// Plain text, so that Markdown shows it as written.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\`*_[]<>#|".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
