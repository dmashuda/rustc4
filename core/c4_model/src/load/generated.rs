//! Names for anonymous views and the diagrams added by the model.

use super::{Builder, Source};
use crate::ast::ViewDef;
use crate::model::View;
use std::collections::BTreeSet;
use std::fmt::Write;

/// A single file uses LikeC4 fromSource's fixed URI. For fromSources,
/// strip the common directory of this project's files. Moving the
/// project or loading another one alongside it leaves the IDs intact.
pub(super) fn view_root(sources: &[Source], members: &[usize]) -> Option<usize> {
    let (&first, rest) = members.split_first()?;
    let path = sources[first].name.as_bytes();
    let common = rest
        .iter()
        .map(|&i| path.iter().zip(sources[i].name.as_bytes()).take_while(|(a, b)| a == b).count())
        .min()?;
    Some(path[..common].iter().rposition(|&b| b == b'/').map_or(0, |i| i + 1))
}

impl Builder<'_> {
    pub(super) fn anonymous_id(&self, def: &ViewDef, position: usize, scope: &str) -> String {
        let file = &self.sources[def.span.file].name;
        let path = self.view_root.map_or("source.c4", |offset| &file[offset..]);
        let mut uri = String::from("virtual:/workspace/");
        for byte in path.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
                uri.push(char::from(byte));
            } else {
                write!(uri, "%{byte:02X}").unwrap();
            }
        }
        // LikeC4 1.62 uses the document URI, AST path and resolved viewOf.
        // Match JavaScript's UTF-16 code units and unsigned 32-bit arithmetic.
        write!(uri, ":::/views@{}/views@{position}:::{scope}", def.block).unwrap();
        let mut hash = uri.encode_utf16().fold(5381u32, |h, c| h.wrapping_mul(33) ^ u32::from(c));
        let mut digits = String::new();
        loop {
            digits.insert(0, char::from_digit(hash % 36, 36).unwrap());
            hash /= 36;
            if hash == 0 {
                return format!("view_{digits}");
            }
        }
    }

    pub(super) fn generated_views(&mut self) {
        // Only diagrams with bodies remain after inheritance is resolved.
        if self.model.view_def("index").is_none() {
            self.model.views.insert(0, View::of_everything("index".into(), "Landscape view".into(), None));
        }
        let mut ids: BTreeSet<_> = self.model.views.iter().map(|v| v.id.clone()).collect();
        let mut scoped: BTreeSet<_> = self.model.views.iter().filter_map(|v| v.of).collect();
        if self.config.is_some_and(|c| c.implicit_views) {
            self.implicit_views(&mut ids, &mut scoped);
        }
        // Keep rustc4's unlisted drill-downs for containers with no listed view.
        for i in 0..self.model.elements.len() {
            let el = &self.model.elements[i];
            if el.children.is_empty() || scoped.contains(&i) {
                continue;
            }
            let mut id = el.fqn.replace('.', "_");
            while !ids.insert(id.clone()) {
                id.push('_');
            }
            let view = View::of_everything(id, el.title.clone(), Some(i));
            self.model.generated_views.push(view);
        }
    }

    /// LikeC4's opt-in, listed views include leaves but exclude imported elements.
    fn implicit_views(&mut self, ids: &mut BTreeSet<String>, scoped: &mut BTreeSet<usize>) {
        let mut elements: Vec<_> = (0..self.model.elements.len()).collect();
        elements.sort_by_key(|&i| self.model.depth(i));
        for i in elements {
            let el = &self.model.elements[i];
            if el.fqn.starts_with('@') || scoped.contains(&i) {
                continue;
            }
            let id = format!("__{}", el.fqn.replace('.', "_"));
            if ids.insert(id.clone()) {
                scoped.insert(i);
                let mut view = View::of_everything(id, el.title.replace('\n', " "), Some(i));
                view.folder.push("Auto".into());
                self.model.views.push(view);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/load/generated.rs"]
mod tests;
