//! Names for anonymous views and the diagrams added by the model.

use super::{Builder, Source};
use crate::ast::{File, ViewDef};
use crate::model::View;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Use the filename for both single-file and multi-file loads. Only
/// anonymous views in identically named files need directory components.
/// Dropping their shared prefix keeps IDs stable in portable bundles.
pub(super) fn anonymous_paths<'a>(sources: &'a [Source], files: &[File]) -> Vec<&'a str> {
    fn directory(path: &str) -> &str {
        path.trim_end_matches('/').rfind('/').map_or("", |i| &path[..=i])
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (i, file) in files.iter().enumerate() {
        if let Some(def) = file.views.iter().find(|v| v.id.is_none() && v.has_body) {
            let name = sources[def.span.file].name.as_str();
            groups.entry(name.rsplit('/').next().unwrap()).or_default().push((i, name));
        }
    }
    let mut paths = vec![""; files.len()];
    for group in groups.values() {
        let mut prefix = directory(group[0].1);
        for &(_, name) in group {
            while !name.starts_with(prefix) {
                prefix = directory(prefix);
            }
        }
        for &(i, name) in group {
            paths[i] = &name[prefix.len()..];
        }
    }
    paths
}

pub(super) fn anonymous_id(path: &str, def: &ViewDef, position: usize, scope: &str) -> String {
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

impl Builder<'_> {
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
        // Sort only after anonymous IDs, inheritance and generated views
        // are settled. Equal and missing orders retain declaration order.
        if self.model.views.iter().any(|v| v.order.is_some()) {
            self.model.views.sort_by(View::navigation_order);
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
