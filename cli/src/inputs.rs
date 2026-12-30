//! A model may ask for assets in any of the supplied directories. A single
//! model file names its parent as a root. Bundles bring their own assets.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use c4_model::{Projects, Source};

use crate::{is_source, site, slashed};

pub(crate) fn local(path: &Path) -> bool {
    !path.to_string_lossy().replace('\\', "/").starts_with("//")
}

// Windows directory junctions are reparse points too.
pub(crate) fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

pub(crate) fn config(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(c4_model::is_config)
}

/// The top-level path is an explicit input. Never follow links discovered
/// by walking a directory, including loops and links to other models.
pub(crate) fn collect(
    path: &Path,
    found: &mut Vec<PathBuf>,
    skipped: &mut dyn FnMut(PathBuf),
) -> Result<(), String> {
    if !local(path) {
        return Err("network paths are not supported".into());
    }
    let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.is_file() {
        if is_source(path) {
            for name in c4_model::CONFIG_FILES {
                let sibling = path.with_file_name(name);
                if sibling.symlink_metadata().is_ok_and(|m| !linked(&m) && m.is_file()) {
                    found.push(sibling);
                }
            }
        }
        found.push(path.to_path_buf());
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort_by(|a, b| (!config(a), a).cmp(&(!config(b), b)));
    for entry in entries {
        let Ok(meta) = entry.symlink_metadata() else { continue };
        if linked(&meta) {
            skipped(entry);
            continue;
        }
        let hidden = entry
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.') || n == "node_modules");
        if meta.is_dir() && !hidden {
            collect(&entry, found, skipped)?;
        } else if meta.is_file() && (is_source(&entry) || config(&entry)) {
            found.push(entry);
        }
    }
    Ok(())
}

pub(crate) struct Assets(Vec<PathBuf>);

impl Assets {
    pub(crate) fn new(paths: &[PathBuf]) -> Self {
        let roots = paths.iter().filter(|p| local(p)).filter_map(|p| {
            let path = std::path::absolute(p).ok()?;
            if path.is_dir() {
                Some(path)
            } else if is_source(&path) {
                Some(path.parent()?.to_owned())
            } else {
                None
            }
        });
        Self(roots.collect())
    }

    /// Walk down from an authorized root. Check each component before
    /// descending so an asset cannot redirect the lookup through a link.
    pub(crate) fn file(&self, name: &str) -> Option<PathBuf> {
        if !local(Path::new(name)) {
            return None;
        }
        let path = std::path::absolute(name).ok()?;
        self.0.iter().find_map(|root| {
            let mut file = root.clone();
            for component in path.strip_prefix(root).ok()?.components() {
                let Component::Normal(part) = component else { return None };
                if part.to_string_lossy().contains([':', '\\']) {
                    return None;
                }
                file.push(part);
                if linked(&file.symlink_metadata().ok()?) {
                    return None;
                }
            }
            file.is_file().then_some(file)
        })
    }

    pub(crate) fn read(&self, name: &str) -> Option<Source> {
        Source::from_bytes(name, &fs::read(self.file(name)?).ok()?)
    }
}

pub(crate) struct Inputs {
    pub sources: Vec<Source>,
    /// Only disk models can request files or add them to the watch list.
    pub watched: Vec<String>,
}

// Keep the chosen project first for consumers of the plain source list,
// including the WebAssembly viewer.
fn select(sources: &mut [Source], project: Option<&str>) -> Result<(), String> {
    if let Some(name) = project {
        let i = Projects::new(sources)
            .entry(name)
            .ok_or_else(|| format!("no project named '{name}' in the supplied inputs"))?;
        sources[..=i].rotate_right(1);
    }
    Ok(())
}

fn wanted(sources: &[Source], project: Option<&str>) -> Vec<String> {
    let projects = Projects::new(sources);
    let files = |id| {
        let ws = projects.load(id);
        ws.wanted.into_iter().chain(ws.layout_files)
    };
    if project.is_some() || projects.ids().len() < 2 {
        return files(projects.first()).collect();
    }
    projects.ids().flat_map(files).collect::<BTreeSet<_>>().into_iter().collect()
}

pub(crate) fn read(paths: &[PathBuf], project: Option<&str>, err: &mut dyn Write) -> Result<Inputs, String> {
    read_models(paths, project.map_or(Selection::Single, Selection::Named), err)
}

pub(crate) enum Selection<'a> {
    All,
    Single,
    Named(&'a str),
}

pub(crate) fn read_models(
    paths: &[PathBuf],
    selection: Selection<'_>,
    err: &mut dyn Write,
) -> Result<Inputs, String> {
    let mut saved = None;
    let mut links = BTreeSet::new();
    let mut sources = Vec::new();
    let mut disk = Vec::new();
    let mut configs = BTreeSet::new();
    for path in paths {
        if !local(path) {
            return Err("network paths are not supported".into());
        }
        if !config(path) && path.extension().is_some_and(|e| e == "json") {
            let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let (bundled, project) =
                site::unbundle_with_project(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            if paths.len() == 1 {
                saved = project;
            }
            sources.extend(bundled);
            continue;
        }
        let mut files = Vec::new();
        collect(path, &mut files, &mut |link| {
            links.insert(link);
        })?;
        for file in files {
            if config(&file) && !configs.insert(file.clone()) {
                continue;
            }
            let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let name = slashed(&file.display().to_string(), std::path::MAIN_SEPARATOR);
            disk.push(sources.len());
            sources.push(Source { name, text });
        }
    }
    // Even a directory containing only links should explain the empty model.
    // Never inspect their targets to prepare the warning.
    if !links.is_empty() {
        let _ = writeln!(
            err,
            "warning: skipped links while scanning for models. Pass each target as a separate input path to include it."
        );
        for link in links {
            let _ = writeln!(err, "  {link:?}");
        }
    }
    if sources.iter().all(|s| c4_model::is_config(&s.name) || c4_model::is_snapshot(&s.name)) {
        return Err("no .c4 files found".into());
    }
    let project = match (selection, saved.as_deref()) {
        (Selection::All, _) => None,
        (Selection::Named(name), _) | (Selection::Single, Some(name)) => Some(name),
        (Selection::Single, None) => {
            let projects = Projects::new(&sources);
            if projects.ids().len() > 1 {
                let names: Vec<_> = projects.ids().map(|id| projects.name(id)).collect();
                return Err(format!(
                    "{} projects ({}): choose one with --project <name>",
                    names.len(),
                    names.join(", ")
                ));
            }
            None
        }
    };
    // A bundle must never supply config or model text to disk asset discovery.
    let mut disk_only =
        (disk.len() != sources.len()).then(|| disk.iter().map(|&i| sources[i].clone()).collect::<Vec<_>>());
    select(&mut sources, project)?;
    let watched = match &mut disk_only {
        None => wanted(&sources, project),
        Some(models) => select(models, project).map(|()| wanted(models, project)).unwrap_or_default(),
    };
    let assets = Assets::new(paths);
    let supplied: BTreeSet<_> = disk_only
        .as_deref()
        .unwrap_or(&sources)
        .iter()
        .filter(|s| c4_model::is_snapshot(&s.name))
        .map(|s| s.name.clone())
        .collect();
    sources
        .extend(watched.iter().filter(|name| !supplied.contains(*name)).filter_map(|name| assets.read(name)));
    Ok(Inputs { sources, watched })
}

#[cfg(test)]
#[path = "../tests/inputs.rs"]
mod tests;
