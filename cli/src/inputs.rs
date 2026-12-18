//! A model may ask for assets in any of the supplied directories. A single
//! model file names its parent as a root. Bundles bring their own assets.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use c4_model::Source;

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
        found.push(path.to_path_buf());
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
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
        } else if meta.is_file() && is_source(&entry) {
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

pub(crate) fn read(paths: &[PathBuf], err: &mut dyn Write) -> Result<Inputs, String> {
    let mut links = BTreeSet::new();
    let mut sources = Vec::new();
    let mut disk = Vec::new();
    for path in paths {
        if !local(path) {
            return Err("network paths are not supported".into());
        }
        if path.extension().is_some_and(|e| e == "json") {
            let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            sources.extend(site::unbundle(&bytes).map_err(|e| format!("{}: {e}", path.display()))?);
            continue;
        }
        let mut files = Vec::new();
        collect(path, &mut files, &mut |link| {
            links.insert(link);
        })?;
        for file in files {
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
    if sources.is_empty() {
        return Err("no .c4 files found".into());
    }
    let watched = if disk.is_empty() {
        Vec::new()
    } else if disk.len() == sources.len() {
        c4_model::load(&sources).wanted
    } else {
        let models: Vec<_> = disk.into_iter().map(|i| sources[i].clone()).collect();
        c4_model::load(&models).wanted
    };
    let assets = Assets::new(paths);
    sources.extend(watched.iter().filter_map(|name| assets.read(name)));
    Ok(Inputs { sources, watched })
}

#[cfg(test)]
#[path = "../tests/inputs.rs"]
mod tests;
