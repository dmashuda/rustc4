//! The list of views, in folders as LikeC4 has them: those of a
//! `views "Payments" { }` block, and those a title names, `Cards / Refunds`.
//! In each folder its folders come first, in the order of their names, then
//! its views, in the order they are written.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use c4_model::{View, plural};
use serde::Serialize;

use crate::{C4Ui, Item};

/// A folder of views in the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Folder {
    /// Opens or closes it: `selected` while it is open. While it is closed,
    /// `detail` says whether the views in it differ from the design last
    /// accepted, as a view's own does: `new` or `changed`.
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

/// The ids of a folder and of those it is in, the outermost first.
fn folder_ids(folder: &[String]) -> Vec<String> {
    (1..=folder.len()).map(|n| folder_id(&folder[..n])).collect()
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

    /// What is in a folder `depth` deep, given every view in it: each view
    /// is looked at once, however many folders there are.
    fn level(&self, views: &[&View], depth: usize) -> (Vec<Folder>, Vec<Item>) {
        let mut here = Vec::new();
        // The folders this deep, by name, each with its views in the order
        // they are written.
        let mut folders: BTreeMap<&str, Vec<&View>> = BTreeMap::new();
        for &view in views {
            match view.folder.get(depth) {
                Some(name) => folders.entry(name.as_str()).or_default().push(view),
                None => here.push(self.view_item(view)),
            }
        }
        let mut folders: Vec<(&str, Vec<&View>)> = folders.into_iter().collect();
        folders.sort_by(|(a, _), (b, _)| natural(a, b).then_with(|| a.cmp(b)));
        let folders = folders.iter().map(|(_, inside)| self.folder(inside, depth)).collect();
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
        item = item.detail(self.views_change(inside));
        Folder { item, folders: Vec::new(), views: Vec::new() }
    }

    /// Opens a folder of views (`folder.<id>`), or closes it.
    pub(crate) fn tap_folder(&mut self, id: &str) {
        // Opened or closed by hand, it is no longer the view's to close.
        self.opened_for_view.remove(id);
        if self.open.contains(id) {
            self.open.remove(id);
        } else if self.workspace.model.views.iter().any(|v| folder_ids(&v.folder).iter().any(|f| f == id)) {
            self.open.insert(id.to_string());
        }
    }

    /// Forgets that the folders the view showing was in were open, those no
    /// view is in any more: renamed while it shows, a folder leaves no name
    /// behind that a later one would come up open under. Other folders that
    /// are gone are kept, as one may be for a moment while it is typed.
    fn forget_folders_left(&mut self, folder: &[String]) {
        for id in folder_ids(folder) {
            if !self.workspace.model.views.iter().any(|v| folder_ids(&v.folder).contains(&id)) {
                self.open.remove(&id);
            }
        }
    }

    /// The view showing and the folders it is in; `None` for none.
    pub(crate) fn where_listed(&self) -> Option<(String, Vec<String>)> {
        let view = self.workspace.model.view_def(&self.view)?;
        Some((view.id.clone(), view.folder.clone()))
    }

    /// Opens the folders the view showing is in, so that it is seen in the
    /// list, noting those that were closed.
    fn open_folders_of_view(&mut self) {
        let Some(view) = self.workspace.model.view_def(&self.view) else { return };
        for id in folder_ids(&view.folder) {
            if self.open.insert(id.clone()) {
                self.opened_for_view.insert(id);
            }
        }
    }

    /// Another view comes to show: its folders open. Those opened for the
    /// one before stay as they are.
    pub(crate) fn list_view_showing(&mut self) {
        self.opened_for_view.clear();
        self.open_folders_of_view();
    }

    /// The view showing is in other folders now, `left` among them no
    /// longer, as its title is typed: the folders opened only for it that it
    /// has left close again, those of `left` no view is in are forgotten,
    /// and its folders now open. Typed a letter at a time, a title passes
    /// through folders it opens and closes, and leaves them as they were.
    pub(crate) fn follow_view_moved(&mut self, left: &[String]) {
        let now: BTreeSet<String> = match self.workspace.model.view_def(&self.view) {
            Some(view) => folder_ids(&view.folder).into_iter().collect(),
            None => BTreeSet::new(),
        };
        let behind: Vec<String> =
            self.opened_for_view.iter().filter(|id| !now.contains(*id)).cloned().collect();
        for id in behind {
            self.open.remove(&id);
            self.opened_for_view.remove(&id);
        }
        self.forget_folders_left(left);
        self.open_folders_of_view();
    }
}

#[cfg(test)]
#[path = "../tests/folders.rs"]
mod tests;
