//! Reading the sources into the model: `load`, and the `Builder` that every
//! part of it works on. What is read from the specification, the two
//! trees, how things look and the views each have a file beside this one.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::{self, Ref};
use crate::lexer::Span;
use crate::model::{Diagnostic, Model, Origin, Reference, Severity, Source, Target, TreeKind, Workspace};
use crate::parser;

mod diff;
mod extend;
mod files;
pub use files::tinted_svg;
mod generated;
mod look;
mod projects;
mod selection;
pub use projects::{CONFIG_FILES, Projects, is_config};
mod specification;
mod tree;
mod views;

use specification::{KindSpec, RelKindSpec};

/// Where something is written, which is where the names in it are looked
/// for from: in one of the trees, inside one of the things in it or at the
/// top. A place in one tree means nothing in the other, so the two are
/// never apart.
#[derive(Debug, Clone, Copy)]
struct Scope {
    tree: TreeKind,
    inside: Option<usize>,
}

impl Scope {
    /// Among the elements, inside none of them.
    const ELEMENTS: Scope = Scope { tree: TreeKind::Logical, inside: None };
    /// At the top of the deployment model.
    const DEPLOYMENT: Scope = Scope { tree: TreeKind::Deployment, inside: None };

    /// Inside the thing at `index`, of the same tree.
    fn within(self, index: usize) -> Scope {
        Scope { inside: Some(index), ..self }
    }
}

struct Builder<'a> {
    sources: &'a [Source],
    config: Option<&'a projects::Config>,
    model: Model,
    bindings: crate::edit::Bindings,
    diagnostics: Vec<Diagnostic>,
    kinds: BTreeMap<String, KindSpec>,
    node_kinds: BTreeMap<String, KindSpec>,
    rel_kinds: BTreeMap<String, RelKindSpec>,
    wanted: Vec<String>,
    references: Vec<Reference>,
    /// Every `navigateTo` of a relationship or a step, and where it is
    /// written: checked once every view is known.
    goes_to: Vec<(String, Span)>,
    /// Which words each element, node and relationship says itself, or an
    /// `extend` of it said: an extend may give only those not said.
    said: BTreeSet<(extend::Owner, usize, extend::Given)>,
}

/// Reads the project of the first model or config source. All other supplied
/// projects are available for imports. Unconfigured files share one project.
pub fn load(sources: &[Source]) -> Workspace {
    let projects = Projects::new(sources);
    projects.load(projects.first())
}

impl<'a> Builder<'a> {
    fn new(sources: &'a [Source], config: Option<&'a projects::Config>) -> Self {
        Self {
            sources,
            config,
            model: Model::default(),
            bindings: Default::default(),
            diagnostics: Vec::new(),
            kinds: BTreeMap::new(),
            node_kinds: BTreeMap::new(),
            rel_kinds: BTreeMap::new(),
            references: Vec::new(),
            wanted: Vec::new(),
            goes_to: Vec::new(),
            said: BTreeSet::new(),
        }
    }

    fn finish(mut self, files: &[ast::File]) -> Workspace {
        self.logical_relations(files);
        let diffs = self.diffs(files);
        self.deployment(files);
        self.globals(files);
        self.views(files);
        if !files.is_empty() {
            self.generated_views();
        }
        self.check_goes_to();
        self.diagnostics.sort_by(|x, y| (&x.file, x.line, x.col).cmp(&(&y.file, y.line, y.col)));
        // A name checked once for each view that uses it is noted once.
        self.references.sort();
        self.references.dedup();
        Workspace {
            model: self.model,
            diffs,
            diagnostics: self.diagnostics,
            wanted: self.wanted,
            layout_files: Vec::new(),
            references: self.references,
        }
    }
}

/// `a` or `an`, before a word.
fn article(word: &str) -> &'static str {
    if word.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }
}

/// More tags for something: each of them it does not have yet, once.
fn add_tags(tags: &mut Vec<String>, more: &[String]) {
    for tag in more {
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
}

/// Metadata a kind gives, and what something of the kind gives itself: a
/// key of its own is instead of the kind's.
fn merged(kind: &[(String, String)], own: &[(String, String)]) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> =
        kind.iter().filter(|(key, _)| !own.iter().any(|(k, _)| k == key)).cloned().collect();
    all.extend(own.iter().cloned());
    all
}

/// What an `extend` gives in metadata, added to what something has: a key
/// it gives is instead of the kind's, as one the thing gives itself is.
fn extend_metadata(
    metadata: &mut Vec<(String, String)>,
    kind: &[(String, String)],
    more: &[(String, String)],
) {
    metadata.retain(|pair| !(more.iter().any(|(k, _)| *k == pair.0) && kind.contains(pair)));
    metadata.extend(more.iter().cloned());
}

/// Links as the model has them: one written with no title has an empty one.
fn links(written: &[(String, Option<String>)]) -> impl Iterator<Item = (String, String)> + '_ {
    written.iter().map(|(url, title)| (url.clone(), title.clone().unwrap_or_default()))
}

/// Text as it was meant: a string written over several indented lines
/// loses the indentation and the empty lines around it.
pub(crate) fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    let last = lines.iter().rposition(|l| !l.is_empty()).map_or(first, |i| i + 1);
    lines[first..last].join("\n")
}

impl Builder<'_> {
    /// What a relationship or a step says it goes to has to be a view,
    /// which is known once every view is.
    fn check_goes_to(&mut self) {
        for (view, span) in std::mem::take(&mut self.goes_to) {
            if self.model.view_def(&view).is_none() {
                self.error(
                    span,
                    format!(
                        "'navigateTo {view}': there is no view '{view}'. Name a view written in 'views'."
                    ),
                );
            }
        }
    }

    fn report(&mut self, span: Span, severity: Severity, message: String) {
        let file = self.file_name(span);
        self.diagnostics.push(Diagnostic { file, line: span.line, col: span.col, severity, message });
    }

    fn warn(&mut self, span: Span, message: String) {
        self.report(span, Severity::Warning, message);
    }

    /// Notes that `name`, written at `span`, means `to`.
    fn note(&mut self, span: Span, name: &str, to: Target) {
        let file = self.file_name(span);
        let len = name.chars().count() as u32;
        self.references.push(Reference { file, line: span.line, col: span.col, len, to });
    }

    fn origin(&self, span: Span, end: u32) -> Origin {
        Origin { file: self.file_name(span), line: span.line, col: span.col, end: end.max(span.line) }
    }

    fn file_name(&self, span: Span) -> String {
        self.sources.get(span.file).map(|s| s.name.clone()).unwrap_or_default()
    }

    /// Notes that `reference` means `found` of `tree`: each of its parts, the
    /// element it names on the way down. A part that skips a level
    /// (`eu.db`) is still the one above the next.
    fn refer(&mut self, tree: TreeKind, reference: &Ref, found: usize) {
        let mut at = Some(found);
        for (part, span) in reference.parts.iter().zip(&reference.spans).rev() {
            while let Some(i) = at
                && self.model.tree(tree).elements[i].name != *part
            {
                at = self.model.tree(tree).elements[i].parent;
            }
            let Some(i) = at else { break };
            self.note(*span, part, tree.target(i));
            at = self.model.tree(tree).elements[i].parent;
        }
    }

    /// `Tree::resolve`, noting what was found.
    fn resolve(&mut self, reference: &Ref, scope: Scope) -> Option<usize> {
        let found = self.model.tree(scope.tree).resolve(&reference.parts, scope.inside);
        if let Some(i) = found {
            self.refer(scope.tree, reference, i);
        }
        found
    }

    fn error(&mut self, span: Span, message: String) {
        self.report(span, Severity::Error, message);
    }

    /// A deployment relationship may name a logical element inside an
    /// instance. Record both parts for editor navigation and return the
    /// split point so selectors can match the instance that is drawn.
    fn deployed_part(&mut self, reference: &Ref, scope: Scope) -> Option<(usize, usize, usize)> {
        if scope.tree != TreeKind::Deployment {
            return None;
        }
        let (instance, element, cut) = self.model.deployed_part(&reference.parts, scope.inside)?;
        let mut head = reference.clone();
        let tail = Ref {
            span: reference.spans[cut],
            parts: head.parts.split_off(cut),
            spans: head.spans.split_off(cut),
        };
        self.refer(TreeKind::Deployment, &head, instance);
        self.refer(TreeKind::Logical, &tail, element);
        Some((instance, element, cut))
    }

    /// Relationship endpoints keep the deployment node for layout and
    /// the precise logical element for links, queries and extensions.
    fn relation_end(&mut self, reference: &Ref, scope: Scope) -> Option<(usize, Option<usize>)> {
        if let Some((instance, part, _)) = self.deployed_part(reference, scope) {
            return Some((instance, Some(part)));
        }
        self.find(reference, scope).map(|i| (i, None))
    }

    /// What a name means where it is written; if nothing, that is said.
    fn find(&mut self, reference: &Ref, scope: Scope) -> Option<usize> {
        let found = self.resolve(reference, scope);
        if found.is_none() {
            let name = reference.text();
            let last = reference.parts.last().expect("a reference has a part");
            let similar: Vec<_> = self
                .model
                .tree(scope.tree)
                .elements
                .iter()
                .filter(|e| e.name == *last)
                .map(|e| e.fqn.clone())
                .take(3)
                .collect();
            let hint = if similar.is_empty() {
                String::new()
            } else {
                format!(" Did you mean {}?", similar.join(" or "))
            };
            let what = scope.tree.noun();
            self.error(reference.span, format!("There is no {what} '{name}'.{hint}"));
        }
        found
    }
}

#[cfg(test)]
#[path = "../tests/load.rs"]
mod tests;
