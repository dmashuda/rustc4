//! Source edits shared by the CLI and language server. Only edit ranges
//! identified by the parser and bound to the selected project.
use crate::{
    Diagnostic, Diff, Model, Origin, Projects, Source,
    ast::{DiffDef, File, Span},
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffAction {
    Apply,
    Discard,
}

/// A replacement in the original file, in UTF-8 bytes.
#[derive(Debug)]
pub struct SourceEdit {
    pub file: usize,
    pub range: Range<usize>,
    pub text: String,
}

/// The base declarations affected by a removal or a metadata override.
/// Element and line indices here always refer to the uncompacted tree.
#[derive(Default)]
pub(crate) struct Bindings {
    pub elements: Vec<(Span, usize)>,
    pub lines: Vec<(Span, Vec<usize>)>,
    pub metadata: BTreeMap<(usize, String), Vec<Range<Span>>>,
}

impl Bindings {
    pub fn metadata(&mut self, i: usize, def: &crate::ast::ElementDef) {
        for (key, range) in &def.metadata_ranges {
            self.metadata.entry((i, key.clone())).or_default().push(range.clone());
        }
    }
}

#[derive(Debug)]
struct Block {
    range: Range<Span>,
    promoted: Vec<(&'static str, Range<Span>)>,
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    blocks: Vec<Block>,
    remove: Vec<Range<Span>>,
    incomplete: bool,
    missing: Option<String>,
}

impl Plan {
    pub(crate) fn new(
        sources: &[Source],
        files: &[File],
        parts: &[&DiffDef],
        base: &Model,
        elements: &BTreeSet<usize>,
        lines: &BTreeSet<usize>,
        bindings: (&Bindings, &Bindings),
    ) -> Self {
        let mut plan = Plan::default();
        for part in parts {
            plan.blocks.push(Block { range: part.block.clone(), promoted: part.promoted.clone() });
            plan.incomplete |= !part.complete;
        }
        let declarations: BTreeMap<_, _> = files
            .iter()
            .flat_map(|f| &f.declarations)
            .map(|(key, range)| ((sources[key.file].name.as_str(), key.line, key.col), range))
            .collect();
        let mut remove = |origin: &Origin| {
            if let Some(range) = declarations.get(&(origin.file.as_str(), origin.line, origin.col)) {
                plan.remove.push((*range).clone());
            } else {
                plan.missing = Some(format!("Cannot edit an imported declaration at {origin}."));
            }
        };
        let gone = |i| elements.iter().any(|&parent| base.is_ancestor_or_self(parent, i));
        for (i, el) in base.elements.iter().enumerate() {
            if gone(i) {
                remove(&el.origin);
            }
        }
        for (i, r) in base.relations.iter().enumerate() {
            if lines.contains(&i) || gone(r.source) || gone(r.target) {
                remove(&r.origin);
            }
        }
        let (original, added) = bindings;
        for (span, i) in &original.elements {
            if gone(*i) {
                remove(&origin(sources, *span));
            }
        }
        for (span, indices) in &original.lines {
            if indices.iter().all(|&i| {
                let r = &base.relations[i];
                lines.contains(&i) || gone(r.source) || gone(r.target)
            }) {
                remove(&origin(sources, *span));
            }
        }
        // Ordinary extends append values, while a proposal replaces the
        // entire key. Leave only the winning declaration after promotion.
        for key in added.metadata.keys() {
            if let Some(ranges) = original.metadata.get(key) {
                plan.remove.extend_from_slice(ranges);
            }
        }
        plan
    }

    fn edits(&self, sources: &[Source], action: DiffAction) -> Result<Vec<SourceEdit>, String> {
        if self.incomplete {
            return Err("Fix the syntax of the diff block before editing it.".into());
        }
        let mut edits = Vec::new();
        if action == DiffAction::Apply {
            if let Some(message) = &self.missing {
                return Err(message.clone());
            }
            for range in &self.remove {
                edits.push(replace(sources, range, String::new()));
            }
        }
        for Block { range: block, promoted } in &self.blocks {
            let source = &sources[block.start.file].text;
            let mut text = Vec::new();
            if action == DiffAction::Apply {
                for (keyword, range) in promoted {
                    let body = &source[bytes(source, range)];
                    text.push(format!("{keyword} {}", unindent(body)));
                }
            }
            let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
            edits.push(replace(sources, block, text.join(newline)));
        }
        // A subtree may already contain lines or children marked for deletion.
        edits.sort_by_key(|e| (e.file, e.range.start, std::cmp::Reverse(e.range.end)));
        let mut last = None;
        edits.retain(|e| {
            if last.is_some_and(|(file, end)| file == e.file && end >= e.range.end) {
                return false;
            }
            last = Some((e.file, e.range.end));
            true
        });
        if edits
            .windows(2)
            .any(|pair| pair[0].file == pair[1].file && pair[0].range.end > pair[1].range.start)
        {
            return Err("Cannot safely separate the affected declarations.".into());
        }
        // Several removals can empty a line together. Keep comments and
        // existing blank lines between declarations intact.
        edits.dedup_by(|next, prev| {
            if prev.file != next.file || !prev.text.is_empty() || !next.text.is_empty() {
                return false;
            }
            let gap = &sources[prev.file].text[prev.range.end..next.range.start];
            if gap.contains('\n') || !gap.trim().is_empty() {
                return false;
            }
            prev.range.end = next.range.end;
            true
        });
        for edit in edits.iter_mut().filter(|e| e.text.is_empty()) {
            expand_line(&sources[edit.file].text, &mut edit.range);
        }
        Ok(edits)
    }
}

// A promoted block moves out one level. Use the indentation of its
// closing brace and leave the contents of multiline strings untouched.
fn unindent(body: &str) -> String {
    let Some((_, last)) = body.rsplit_once('\n') else { return body.to_owned() };
    let Some(indent) = last.strip_suffix('}').filter(|s| !s.is_empty() && s.trim().is_empty()) else {
        return body.to_owned();
    };
    let (tokens, _) = crate::lexer::lex(0, body);
    let mut literal = BTreeSet::new();
    for token in tokens {
        literal.extend(token.span.line + 1..=token.end.line);
    }
    body.split_inclusive('\n')
        .enumerate()
        .map(
            |(i, line)| {
                if literal.contains(&(i as u32 + 1)) {
                    line
                } else {
                    line.strip_prefix(indent).unwrap_or(line)
                }
            },
        )
        .collect()
}

fn origin(sources: &[Source], span: Span) -> Origin {
    Origin { file: sources[span.file].name.clone(), line: span.line, col: span.col, end: span.line }
}

fn offset(source: &str, line: u32, col: u32) -> usize {
    let start = source.split_inclusive('\n').take(line as usize - 1).map(str::len).sum::<usize>();
    start + source[start..].chars().take(col as usize - 1).map(char::len_utf8).sum::<usize>()
}

fn bytes(source: &str, range: &Range<Span>) -> Range<usize> {
    let at = |span: Span| offset(source, span.line, span.col);
    at(range.start)..at(range.end)
}

fn replace(sources: &[Source], block: &Range<Span>, text: String) -> SourceEdit {
    let file = block.start.file;
    let source = &sources[file].text;
    let mut range = bytes(source, block);
    if text.is_empty() && source[range.end..].starts_with([';', ',']) {
        range.end += 1;
    }
    SourceEdit { file, range, text }
}

fn expand_line(source: &str, range: &mut Range<usize>) {
    let line = source[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let end = source[range.end..].find('\n').map_or(source.len(), |i| range.end + i + 1);
    if source[line..range.start].trim().is_empty() && source[range.end..end].trim().is_empty() {
        *range = line..end;
    }
}

// The caller still has the original sources. Undo edits from left to right
// so each successive range starts at its original byte offset.
fn original_error(error: &Diagnostic, before: &[Source], after: &[Source], edits: &[SourceEdit]) -> String {
    let Some(file) = edits.iter().map(|e| e.file).find(|&i| before[i].name == error.file) else {
        return error.to_string();
    };
    let mut at = offset(&after[file].text, error.line, error.col);
    for edit in edits.iter().filter(|e| e.file == file) {
        if at < edit.range.start {
            break;
        }
        if at < edit.range.start + edit.text.len() {
            // A generated replacement has no exact source position.
            return format!("After the edit, {} would have this error. {}", error.file, error.message);
        }
        at = at - edit.text.len() + edit.range.len();
    }
    let prefix = &before[file].text[..at];
    let line = prefix.bytes().filter(|b| *b == b'\n').count() as u32 + 1;
    let col = prefix.rsplit('\n').next().unwrap_or_default().chars().count() as u32 + 1;
    Diagnostic { line, col, ..error.clone() }.to_string()
}

// Resolve endpoints by name, since source order can change their indices.
fn relationships(model: &Model) -> Vec<(&str, &str, &Option<String>, &str, bool)> {
    let mut lines: Vec<_> = model
        .relations
        .iter()
        .map(|r| {
            (
                model.elements[r.source].fqn.as_str(),
                model.elements[r.target].fqn.as_str(),
                &r.kind,
                r.title.as_str(),
                r.both,
            )
        })
        .collect();
    lines.sort_unstable();
    lines
}

impl Diff {
    /// Whether the selection intersects a block of this proposal.
    pub fn intersects(&self, file: usize, first: (u32, u32), last: (u32, u32)) -> bool {
        self.plan.blocks.iter().any(|Block { range: block, .. }| {
            let start = (block.start.line, block.start.col);
            let end = (block.end.line, block.end.col);
            block.start.file == file && first < end && (start < last || start == first)
        })
    }
}

impl Projects<'_> {
    /// Re-read the same snapshot for planning and validation. Never publish
    /// partial edits if applying would leave a dangling reference.
    pub fn diff_edits(
        &self,
        project: Option<usize>,
        name: &str,
        action: DiffAction,
    ) -> Result<Vec<SourceEdit>, String> {
        let ws = self.load(project);
        let proposal =
            ws.diffs.get(name).ok_or_else(|| format!("There is no diff '{name}' in this project."))?;
        if action == DiffAction::Apply {
            if let Some(message) = proposal.overlaps.first() {
                return Err(message.clone());
            }
            if let Some(error) = ws.errors().next() {
                return Err(error.to_string());
            }
        }
        let edits = proposal.plan.edits(self.sources, action)?;
        let mut after = self.sources.to_vec();
        for edit in edits.iter().rev() {
            after[edit.file].text.replace_range(edit.range.clone(), &edit.text);
        }
        let result = Projects::new(&after).load(project);
        if let Some(error) = result.errors().next() {
            let problem = original_error(error, self.sources, &after, &edits);
            return Err(format!("The edit would leave an invalid model. {problem}"));
        }
        if result.diffs.contains_key(name) {
            return Err(format!("Could not remove every block of '{name}'."));
        }
        if action == DiffAction::Apply {
            if result.model.elements.len() != proposal.model.elements.len()
                || relationships(&result.model) != relationships(&proposal.model)
            {
                return Err("The resulting elements or relationships would differ from the preview.".into());
            }
            for expected in &proposal.model.elements {
                let Some(actual) = result.model.element(&expected.fqn) else {
                    return Err(format!("Cannot preserve '{}' when applying this proposal.", expected.fqn));
                };
                if actual.metadata != expected.metadata {
                    return Err(format!(
                        "Reconcile metadata on '{}' before applying this proposal.",
                        expected.fqn
                    ));
                }
            }
        }
        Ok(edits)
    }
}

#[cfg(test)]
#[path = "../tests/edit.rs"]
mod tests;
