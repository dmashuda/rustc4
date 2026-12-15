//! The list of views, in folders as LikeC4 has them: those of a
//! `views "Payments" { }` block, and those a title names, `Cards / Refunds`.
//! In each folder its folders come first, in the order of their names, then
//! its views, in the order they are written.

use std::cmp::Ordering;

use c4_model::{View, plural};
use serde::Serialize;

use crate::{C4Ui, Item};

/// A folder of views in the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Folder {
    /// Opens or closes it: `selected` while it is open. While it is closed,
    /// `detail` says that a view in it differs from the design last
    /// accepted.
    pub item: Item,
    /// What is in it, drawn under it: nothing while it is closed.
    pub folders: Vec<Folder>,
    pub views: Vec<Item>,
}

/// A folder's id, by its path: `Payments/Cards`, a slash in a name written
/// `\/` and a backslash `\\`, so that no two paths have the same id.
fn folder_id(path: &[String]) -> String {
    let part = |name: &String| name.replace('\\', "\\\\").replace('/', "\\/");
    path.iter().map(part).collect::<Vec<_>>().join("/")
}

/// The ids of the folders a view is in, the outermost first.
fn folders_of(view: &View) -> Vec<String> {
    (1..=view.folder.len()).map(|n| folder_id(&view.folder[..n])).collect()
}

/// `Area 2` before `Area 10`: a run of digits by the number it is, the rest
/// letter by letter, whatever their case.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let order = match (a.peek(), b.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (n, m) = (number(&mut a), number(&mut b));
                n.len().cmp(&m.len()).then(n.cmp(&m))
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                a.next();
                b.next();
                order
            }
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// The digits from here on, without the zeros they start with.
fn number(chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut digits = String::new();
    while let Some(c) = chars.next_if(char::is_ascii_digit) {
        if !(digits.is_empty() && c == '0') {
            digits.push(c);
        }
    }
    digits
}

impl C4Ui {
    /// What the list holds at the top: its folders, then the views in none.
    pub(crate) fn listed(&self) -> (Vec<Folder>, Vec<Item>) {
        let views: Vec<&View> = self.workspace.model.views.iter().collect();
        self.level(&views, 0)
    }

    /// What is in a folder `depth` deep, given every view in it.
    fn level(&self, views: &[&View], depth: usize) -> (Vec<Folder>, Vec<Item>) {
        let here = views.iter().filter(|v| v.folder.len() == depth).map(|v| self.view_item(v)).collect();
        let deeper: Vec<&View> = views.iter().copied().filter(|v| v.folder.len() > depth).collect();
        let mut names: Vec<&str> = Vec::new();
        for view in &deeper {
            if !names.contains(&view.folder[depth].as_str()) {
                names.push(&view.folder[depth]);
            }
        }
        names.sort_by(|a, b| natural(a, b));
        let folders = names
            .into_iter()
            .map(|name| {
                let inside: Vec<&View> = deeper.iter().copied().filter(|v| v.folder[depth] == name).collect();
                self.folder(&inside, depth)
            })
            .collect();
        (folders, here)
    }

    /// The folder `depth` deep that holds `inside`, and no other view.
    fn folder(&self, inside: &[&View], depth: usize) -> Folder {
        let path = &inside[0].folder[..=depth];
        let id = folder_id(path);
        let open = self.open.contains(&id);
        let mut item =
            Item::new(format!("folder.{id}"), &path[depth]).hint(plural(inside.len(), "view", "views"));
        item.selected = open;
        if open {
            let (folders, views) = self.level(inside, depth + 1);
            return Folder { item, folders, views };
        }
        if inside.iter().any(|v| !self.view_change(&v.id).is_empty()) {
            item = item.detail("changed");
        }
        Folder { item, folders: Vec::new(), views: Vec::new() }
    }

    /// Opens a folder of views (`folder.<id>`), or closes it.
    pub(crate) fn tap_folder(&mut self, id: &str) {
        if let Some(at) = self.open.iter().position(|open| open == id) {
            self.open.remove(at);
        } else if self.workspace.model.views.iter().any(|v| folders_of(v).iter().any(|f| f == id)) {
            self.open.push(id.to_string());
        }
    }

    /// The view showing and the folders it is in; `None` for none.
    pub(crate) fn where_listed(&self) -> Option<(String, Vec<String>)> {
        let view = self.workspace.model.view_def(&self.view)?;
        Some((view.id.clone(), view.folder.clone()))
    }

    /// Opens the folders the view showing is in, so that it is seen in the
    /// list.
    pub(crate) fn open_folders_of_view(&mut self) {
        let Some(view) = self.workspace.model.view_def(&self.view) else { return };
        for id in folders_of(view) {
            if !self.open.contains(&id) {
                self.open.push(id);
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/folders.rs"]
mod tests;
