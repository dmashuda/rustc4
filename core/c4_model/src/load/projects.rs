//! Project boundaries come from the names of supplied sources. A provider
//! contributes declarations, never its own imports, relationships or views.

use super::selection::{Selection, relative};
use super::{Builder, Diagnostic, Severity, Source, TreeKind, Workspace, ast, files, parser};
use std::collections::{BTreeMap, BTreeSet};

pub const CONFIG_FILES: [&str; 3] = [".likec4rc", ".likec4.config.json", "likec4.config.json"];

pub fn is_config(name: &str) -> bool {
    CONFIG_FILES.contains(&name.rsplit('/').next().unwrap_or_default())
}

pub(super) struct Config {
    pub file: String,
    name: String,
    pub aliases: BTreeMap<String, String>,
    pub implicit_views: bool,
    layouts: String,
    selection: Selection,
}

impl Config {
    fn read(source: &Source, diagnostics: &mut Vec<Diagnostic>) -> Result<Self, String> {
        let json: serde_json::Value =
            serde_json::from_str(&source.text).map_err(|e| format!("Invalid project JSON: {e}"))?;
        let name = json["name"].as_str().unwrap_or_default();
        if name.is_empty() || name == "default" || name.contains(['.', '@', '#', '/', '\\']) {
            return Err("Give the project a unique name without dots, @, # or slashes.".into());
        }
        let mut aliases = BTreeMap::from([("@".into(), "images".into())]);
        if let Some(value) = json.get("imageAliases") {
            for (key, value) in value.as_object().ok_or("Use an object for imageAliases.")? {
                let path = value.as_str().unwrap_or_default();
                if !key
                    .strip_prefix('@')
                    .is_some_and(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')))
                    || path.is_empty()
                    || path.starts_with('/')
                    || path.contains([':', '\\'])
                {
                    return Err(format!("Invalid image alias '{key}'. Use @name and a relative directory."));
                }
                aliases.insert(key.clone(), path.into());
            }
        }
        let implicit_views = match json.get("implicitViews") {
            None => false,
            Some(value) => value.as_bool().ok_or("Use true or false for implicitViews.")?,
        };
        let layouts = match json.get("manualLayouts").and_then(|v| v.get("outDir")) {
            None => ".likec4",
            Some(v) => v
                .as_str()
                .filter(|s| {
                    !s.is_empty()
                        && !s.starts_with('/')
                        && !s.contains([':', '\\', '\0'])
                        && !s.split('/').any(|part| part == "..")
                })
                .ok_or("Use a local directory inside the project for manualLayouts.outDir.")?,
        };
        Ok(Self {
            file: source.name.clone(),
            name: name.into(),
            aliases,
            implicit_views,
            layouts: layouts.into(),
            selection: Selection::read(&source.name, &json, diagnostics)?,
        })
    }
}

fn directory(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Index into the original source list. None is the unconfigured project.
/// Keeping the original file indices preserves spans across project boundaries.
pub struct Projects<'a> {
    pub(crate) sources: &'a [Source],
    roots: BTreeMap<&'a str, usize>,
    configs: BTreeMap<usize, Config>,
    diagnostics: Vec<Diagnostic>,
    members: BTreeMap<Option<usize>, Vec<usize>>,
}

impl<'a> Projects<'a> {
    pub fn new(sources: &'a [Source]) -> Self {
        let mut projects = Self {
            sources,
            roots: BTreeMap::new(),
            configs: BTreeMap::new(),
            diagnostics: Vec::new(),
            members: BTreeMap::new(),
        };
        let mut names = BTreeSet::new();
        for (i, file) in sources.iter().enumerate().filter(|(_, f)| is_config(&f.name)) {
            let dir = directory(&file.name);
            let message = if projects.roots.insert(dir, i).is_some() {
                "Use only one LikeC4 configuration per directory.".into()
            } else {
                match Config::read(file, &mut projects.diagnostics) {
                    Ok(config) if names.insert(config.name.clone()) => {
                        projects.configs.insert(i, config);
                        continue;
                    }
                    Ok(config) => {
                        format!("More than one project is named '{}'. Give each a unique name.", config.name)
                    }
                    Err(message) => message,
                }
            };
            projects.diagnostics.push(Diagnostic {
                file: file.name.clone(),
                line: 1,
                col: 1,
                severity: Severity::Error,
                message,
            });
        }
        for (i, file) in sources.iter().enumerate() {
            if !files::is_image(&file.name)
                && !is_config(&file.name)
                && !crate::is_snapshot(&file.name)
                && projects.accepts(&file.name)
            {
                let owner = projects.owner(&file.name);
                projects.members.entry(owner).or_default().push(i);
            }
        }
        projects.check_counts();
        projects
    }

    fn check_counts(&mut self) {
        for (&id, config) in &self.configs {
            let Some(files) = self.members.get(&Some(id)) else { continue };
            let limit = config.selection.threshold;
            for dir in &config.selection.dirs {
                let count = files.iter().filter(|&&i| relative(dir, &self.sources[i].name).is_some()).count();
                if count > limit {
                    self.diagnostics.push(Diagnostic {
                        file: config.file.clone(),
                        line: 1,
                        col: 1,
                        severity: Severity::Warning,
                        message: format!(
                            "Loaded {count} files from '{dir}', above include.fileThreshold ({limit}). Narrow include.paths or raise the threshold."
                        ),
                    });
                }
            }
        }
    }

    /// Disk readers need a common path base before they can filter a
    /// mixture of relative and absolute inputs.
    pub fn selects_files(&self) -> bool {
        self.configs.values().any(|c| c.selection.configured())
    }

    /// Directories requested by disk configurations, relative to the same
    /// workspace as the supplied sources. The caller enforces local roots.
    pub fn include_dirs(&self) -> impl Iterator<Item = (&str, &str, usize)> {
        self.configs.values().flat_map(|config| {
            config
                .selection
                .dirs
                .iter()
                .map(move |dir| (config.file.as_str(), dir.as_str(), config.selection.depth))
        })
    }

    /// Whether a model source is selected. Assets are resolved separately.
    pub fn accepts(&self, name: &str) -> bool {
        self.owner(name)
            .and_then(|id| self.configs.get(&id))
            .is_none_or(|config| config.selection.accepts(directory(&config.file), name))
    }

    /// Projects with model files, including the unconfigured group if present.
    pub fn ids(&self) -> impl ExactSizeIterator<Item = Option<usize>> + '_ {
        self.members.keys().copied()
    }

    pub fn name(&self, id: Option<usize>) -> &str {
        id.and_then(|i| self.configs.get(&i)).map_or("default", |c| &c.name)
    }

    pub fn owner(&self, name: &str) -> Option<usize> {
        let mut dir = directory(name);
        loop {
            if let Some(i) = self.roots.get(dir)
                && !(dir.is_empty() && name.starts_with("../"))
            {
                return Some(*i);
            }
            if dir.is_empty() {
                break;
            }
            dir = directory(dir);
        }
        // A project's own files always win. For overlapping include paths,
        // prefer the most specific directory, then a stable config name.
        self.configs
            .iter()
            .filter_map(|(&id, c)| {
                let len = c
                    .selection
                    .dirs
                    .iter()
                    .filter(|dir| relative(dir, name).is_some())
                    .map(String::len)
                    .max()?;
                Some((len, std::cmp::Reverse(&c.file), id))
            })
            .max()
            .map(|(_, _, id)| id)
    }

    pub fn named(&self, name: &str) -> Option<usize> {
        self.configs.iter().find_map(|(&i, c)| (c.name == name).then_some(i))
    }

    /// A source to put first when selecting this project for the viewer.
    /// The default project has no configuration, so keep its first model file.
    pub fn entry(&self, name: &str) -> Option<usize> {
        if name == "default" {
            self.members.get(&None)?.first().copied()
        } else {
            self.named(name).filter(|&i| self.members.contains_key(&Some(i)))
        }
    }

    /// Ignore configurations with no model files when choosing a project.
    pub fn first(&self) -> Option<usize> {
        self.sources
            .iter()
            .filter(|s| !files::is_image(&s.name) && !crate::is_snapshot(&s.name))
            .map(|s| self.owner(&s.name))
            .find(|id| self.members.contains_key(id))
            .flatten()
    }

    fn declarations(&self, project: Option<usize>) -> (Builder<'_>, Vec<ast::File>) {
        let mut b = Builder::new(self.sources, project.and_then(|i| self.configs.get(&i)));
        let mut files = Vec::new();
        for &i in self.members.get(&project).into_iter().flatten() {
            let (mut file, errors) = parser::parse(i, &self.sources[i].text);
            for e in errors {
                b.report(e.span, e.severity, e.message);
            }
            b.model.library_icons.extend(file.library_icons.drain(..));
            files.push(file);
        }
        b.colors(&files);
        b.kinds(&files);
        b.logical_elements(&files);
        (b, files)
    }

    /// Load a project selected by owner or name. Only build a provider once,
    /// even when several files import from it. Circular imports terminate
    /// because only locally declared roots can be imported.
    pub fn load(&self, project: Option<usize>) -> Workspace {
        let (mut b, files) = self.declarations(project);
        b.diagnostics.extend_from_slice(&self.diagnostics);
        let mut providers = BTreeMap::new();
        for import in files.iter().flat_map(|file| &file.imports) {
            let Some((from, span)) = &import.project else {
                for name in &import.names {
                    if b.resolve(name, super::Scope::ELEMENTS).is_none() {
                        b.error(name.span, format!("There is no element '{}' to import.", name.text()));
                    }
                }
                continue;
            };
            let Some(id) = self.named(from) else {
                b.error(*span, format!("There is no project '{from}'. Include its directory in the inputs."));
                continue;
            };
            if Some(id) == project {
                b.error(*span, format!("Project '{from}' cannot import itself."));
                continue;
            }
            let provider = providers.entry(id).or_insert_with(|| {
                let (provider, _) = self.declarations(Some(id));
                b.diagnostics.extend(provider.diagnostics);
                for path in provider.wanted {
                    b.request(&path);
                }
                provider.model
            });
            for name in &import.names {
                b.import_root(from, provider, name);
            }
        }
        let mut ws = b.finish(&files);
        self.layouts(project, &mut ws);
        ws
    }

    fn layouts(&self, project: Option<usize>, ws: &mut Workspace) {
        let Some(first) = self.members.get(&project).and_then(|ids| ids.first()) else { return };
        let config = project.and_then(|i| self.configs.get(&i));
        let snapshots: BTreeMap<_, _> = self
            .sources
            .iter()
            .filter(|s| crate::is_snapshot(&s.name) && self.owner(&s.name) == project)
            .map(|s| (s.name.as_str(), s))
            .collect();
        for view in ws.model.all_views() {
            if view.origin.is_none()
                && ws.model.elements.is_empty()
                && ws.model.deployment.elements.is_empty()
            {
                continue;
            }
            if view.id.is_empty() || view.id.contains(['/', ':', '\\', '\0']) {
                continue;
            }
            let (file, dir) = match config {
                Some(c) => (&c.file, c.layouts.as_str()),
                None => (view.origin.as_ref().map_or(&self.sources[*first].name, |o| &o.file), ".likec4"),
            };
            let path = files::beside(file, &format!("{dir}/{}.likec4.snap", view.id));
            if self.owner(&path) == project {
                ws.layout_files.push(path);
            }
        }
        for name in &ws.layout_files {
            if let Some(snapshot) = snapshots.get(name.as_str())
                && let Err(reason) = ws.model.apply_snapshot(snapshot)
            {
                ws.diagnostics.push(Diagnostic {
                    file: name.clone(),
                    line: 1,
                    col: 1,
                    severity: Severity::Warning,
                    message: format!("Cannot use manual layout: {reason}. Using automatic layout."),
                });
            }
        }
    }
}

impl Builder<'_> {
    fn import_root(&mut self, project: &str, provider: &crate::Model, name: &ast::Ref) {
        let text = name.text();
        let Some(root) = provider.child(None, &text).filter(|_| name.parts.len() == 1) else {
            self.error(name.span, format!("Project '{project}' has no top-level element '{text}'."));
            return;
        };
        let fqn = format!("@{project}.{text}");
        if let Some(i) = self.model.child(None, &text) {
            if self.model.elements[i].fqn == fqn {
                self.refer(TreeKind::Logical, name, i);
            } else {
                self.error(name.span, format!("Cannot import '{fqn}'. The name '{text}' is already in use."));
            }
            return;
        }
        let i = self.copy_element(project, provider, root, None);
        self.model.logical.by_fqn.insert(text, i);
        self.refer(TreeKind::Logical, name, i);
    }

    fn copy_element(
        &mut self,
        project: &str,
        provider: &crate::Model,
        at: usize,
        parent: Option<usize>,
    ) -> usize {
        let mut element = provider.elements[at].clone();
        element.fqn = format!("@{project}.{}", element.fqn);
        element.parent = parent;
        if let Some(hex) = provider.colors.get(&element.style.color) {
            element.style.color.clone_from(hex);
        }
        if let Some(color) = &mut element.style.icon_color
            && let Some(hex) = provider.colors.get(color)
        {
            color.clone_from(hex);
        }
        let children = std::mem::take(&mut element.children);
        let tree = &mut self.model.logical;
        let i = tree.elements.len();
        self.references.push(crate::Reference {
            file: element.origin.file.clone(),
            line: element.origin.line,
            col: element.origin.col,
            len: element.name.chars().count() as u32,
            to: crate::Target::Element(i),
        });
        tree.by_fqn.insert(element.fqn.clone(), i);
        tree.elements.push(element);
        for child in children {
            let index = self.copy_element(project, provider, child, Some(i));
            self.model.logical.elements[i].children.push(index);
        }
        i
    }
}

#[cfg(test)]
#[path = "../../tests/load/projects.rs"]
mod tests;
