//! A model may ask for assets in any of the supplied directories. A single
//! model file names its parent as a root. Bundles bring their own assets.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use c4_model::{Diagnostic, Projects, Severity, Source};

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
    scan(path, found, skipped, usize::MAX)
}

fn hidden(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|n| n.starts_with('.') || n == "node_modules")
}

fn scan(
    path: &Path,
    found: &mut Vec<PathBuf>,
    skipped: &mut dyn FnMut(PathBuf),
    depth: usize,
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
        let hidden = entry.file_name().is_some_and(hidden);
        if meta.is_dir() && !hidden && depth > 0 {
            scan(&entry, found, skipped, depth - 1)?;
        } else if meta.is_file() && (is_source(&entry) || config(&entry)) {
            found.push(entry);
        }
    }
    Ok(())
}

// Normalize explicit inputs only. Unix absolute() preserves parent components,
// which would separate a sibling input from the same path named by a config.
fn absolute(path: &Path) -> std::io::Result<PathBuf> {
    #[cfg(unix)]
    if let Some(parent) = path.ancestors().find(|p| p.components().next_back() == Some(Component::ParentDir))
    {
        // Resolve only through the last "..", never the file or a link below it.
        return Ok(fs::canonicalize(parent)?.join(path.strip_prefix(parent).unwrap()));
    }
    std::path::absolute(path)
}

fn name(file: &Path) -> String {
    slashed(&file.display().to_string(), std::path::MAIN_SEPARATOR)
}

pub(crate) struct Assets(Vec<PathBuf>);

impl Assets {
    pub(crate) fn new(paths: &[PathBuf]) -> Self {
        let mut roots = Vec::new();
        for input in paths.iter().filter(|p| local(p)) {
            let Ok(mut path) = std::path::absolute(input) else { continue };
            if !path.is_dir() {
                if !is_source(&path) {
                    continue;
                }
                path.pop();
            }
            if let Ok(resolved) = absolute(&path)
                && resolved != path
            {
                roots.push(resolved);
            }
            roots.push(path);
        }
        Self(roots)
    }

    /// Walk down from an authorized root. Check each component before
    /// descending so an asset cannot redirect the lookup through a link.
    fn locate(&self, name: &str) -> Option<PathBuf> {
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
            Some(file)
        })
    }

    fn directory(&self, name: &str) -> Option<PathBuf> {
        let path = self.locate(name)?;
        let visible =
            self.0.iter().any(|root| path.strip_prefix(root).is_ok_and(|suffix| !suffix.iter().any(hidden)));
        (visible && path.is_dir()).then_some(path)
    }

    pub(crate) fn file(&self, name: &str) -> Option<PathBuf> {
        self.locate(name).filter(|p| p.is_file())
    }

    pub(crate) fn read(&self, name: &str) -> Option<Source> {
        Source::from_bytes(name, &fs::read(self.file(name)?).ok()?)
    }
}

/// Plan disk reads before opening model files. Only configurations found
/// on disk can request scans. A JSON bundle never enters this index.
pub(crate) fn select_files(
    paths: &[PathBuf],
    files: &mut Vec<PathBuf>,
    skipped: &mut dyn FnMut(PathBuf),
) -> Vec<Diagnostic> {
    let mut seen = BTreeSet::new();
    files.retain(|file| seen.insert(file.clone()));
    let mut configs: Vec<_> = files
        .iter()
        .filter(|file| config(file))
        .filter_map(|file| Some(Source { name: name(file), text: fs::read_to_string(file).ok()? }))
        .collect();
    if configs.is_empty() || !Projects::new(&configs).selects_files() {
        return Vec::new();
    }
    // Use the same base even for a mix of relative and absolute inputs.
    for file in files.iter_mut() {
        if let Ok(path) = absolute(file) {
            *file = path;
        }
    }
    for source in &mut configs {
        if let Ok(path) = absolute(Path::new(&source.name)) {
            source.name = name(&path);
        }
    }
    seen.clear();
    files.retain(|file| seen.insert(file.clone()));
    let mut names = BTreeSet::new();
    configs.retain(|source| names.insert(source.name.clone()));
    let index = Projects::new(&configs);
    let mut problems = Vec::new();
    let roots = Assets::new(paths);
    let scanned: Vec<_> =
        paths.iter().filter(|p| local(p) && p.is_dir()).filter_map(|p| absolute(p).ok()).collect();
    for (file, dir, depth) in index.include_dirs() {
        let Some(folder) = roots.directory(dir) else {
            problems.push(Diagnostic {
                file: file.into(),
                line: 1,
                col: 1,
                severity: Severity::Error,
                message: format!(
                    "Cannot read include.paths directory '{dir}'. Supply a visible local directory as a model root and avoid symbolic links."
                ),
            });
            continue;
        };
        // Directory inputs were scanned already. A single source input
        // also authorizes a scan of a requested directory under its parent.
        if scanned.iter().any(|root| folder.starts_with(root)) {
            continue;
        }
        let mut extra = Vec::new();
        if let Err(message) = scan(&folder, &mut extra, skipped, depth) {
            problems.push(Diagnostic {
                file: file.into(),
                line: 1,
                col: 1,
                severity: Severity::Error,
                message,
            });
        }
        // An additional search must not absorb another project's sources.
        let nested: Vec<_> = extra
            .iter()
            .filter(|p| config(p) && !seen.contains(*p))
            .filter_map(|p| p.parent().map(Path::to_owned))
            .collect();
        files.extend(
            extra.into_iter().filter(|f| {
                is_source(f) && !nested.iter().any(|d| f.starts_with(d)) && seen.insert(f.clone())
            }),
        );
    }
    files.retain(|file| !is_source(file) || index.accepts(&name(file)));
    problems
}

#[derive(Default)]
pub(crate) struct Inputs {
    /// File selection problems are local to this read, never part of a bundle.
    pub selection_errors: Vec<Diagnostic>,
    pub sources: Vec<Source>,
    /// Only disk models can request files or add them to the watch list.
    pub watched: Vec<String>,
}

impl Inputs {
    pub fn workspace(&self) -> c4_model::Workspace {
        let mut ws = c4_model::load(&self.sources);
        ws.diagnostics.extend_from_slice(&self.selection_errors);
        ws
    }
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
    let mut files = Vec::new();
    let mut skip = |link| {
        links.insert(link);
    };
    for path in paths {
        collect(path, &mut files, &mut skip)?;
    }
    let selection_errors = select_files(paths, &mut files, &mut skip);
    for file in files {
        if !config(&file) && file.extension().is_some_and(|e| e == "json") {
            let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let (bundled, project) =
                site::unbundle_with_project(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            if paths.len() == 1 {
                saved = project;
            }
            // Older bundles may still contain files excluded by their
            // configuration. Filter them without consulting the disk.
            let configs: Vec<_> = bundled.iter().filter(|s| c4_model::is_config(&s.name)).cloned().collect();
            let index = Projects::new(&configs);
            sources.extend(
                bundled.into_iter().filter(|s| !is_source(Path::new(&s.name)) || index.accepts(&s.name)),
            );
            continue;
        }
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        disk.push(sources.len());
        sources.push(Source { name: name(&file), text });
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
        return Err(selection_errors
            .first()
            .map_or_else(|| "no .c4 files found".into(), ToString::to_string));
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
    Ok(Inputs { sources, watched, selection_errors })
}

#[cfg(test)]
#[path = "../tests/inputs.rs"]
mod tests;
