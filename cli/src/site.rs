//! A static site: the web viewer, the model it shows, and each view as an
//! SVG for linking to or embedding elsewhere. Any file server will do.

use std::path::Path;

use c4_model::{Source, Workspace};
use c4_render::SvgOptions;

/// The viewer, as built by //apps/web:viewer.
pub(crate) const VIEWER: [(&str, &[u8]); 4] = [
    ("index.html", include_bytes!(concat!(env!("VIEWER_DIR"), "/index.html"))),
    ("style.css", include_bytes!(concat!(env!("VIEWER_DIR"), "/style.css"))),
    ("main.js", include_bytes!(concat!(env!("VIEWER_DIR"), "/main.js"))),
    ("rustc4_bg.wasm", include_bytes!(concat!(env!("VIEWER_DIR"), "/rustc4_bg.wasm"))),
];

/// Names sources by where they are among themselves, not on this machine:
/// the common directory is dropped.
fn relative_names(sources: &[Source]) -> Vec<String> {
    let dirs: Vec<Vec<&str>> = sources
        .iter()
        .map(|s| {
            let mut parts: Vec<&str> = s.name.split(['/', '\\']).collect();
            parts.pop();
            parts
        })
        .collect();
    let mut common = dirs.first().cloned().unwrap_or_default();
    for dir in &dirs {
        let same = common.iter().zip(dir).take_while(|(a, b)| a == b).count();
        common.truncate(same);
    }
    sources
        .iter()
        .map(|s| s.name.split(['/', '\\']).skip(common.len()).collect::<Vec<_>>().join("/"))
        .collect()
}

/// The sources as a page that loaded their bundle has them: each named by
/// where it is among them.
pub(crate) fn as_bundled(sources: &[Source]) -> Vec<Source> {
    let names = relative_names(sources);
    sources.iter().zip(names).map(|(s, name)| Source { name, text: s.text.clone() }).collect()
}

/// Sources as a bundle lists them, each by where it is among them.
fn listed(sources: &[Source]) -> serde_json::Value {
    let names = relative_names(sources);
    sources.iter().zip(&names).map(|(s, name)| serde_json::json!({ "name": name, "text": s.text })).collect()
}

/// The sources as one file: what the viewer loads, and what every command
/// here reads back in place of the files it was made from.
pub fn bundle(sources: &[Source]) -> Result<Vec<u8>, String> {
    encode(sources, None)
}

/// A bundle that also has the design the sources are compared with, as
/// `baseline`: what the viewer of a review loads.
pub(crate) fn bundle_beside(sources: &[Source], baseline: &[Source]) -> Result<Vec<u8>, String> {
    encode(sources, Some(baseline))
}

fn encode(sources: &[Source], baseline: Option<&[Source]>) -> Result<Vec<u8>, String> {
    let mut model = serde_json::json!({ "sources": listed(sources) });
    if let Some(baseline) = baseline {
        model["baseline"] = listed(baseline);
    }
    // Record the choice explicitly. A list of sources alone does not say
    // whether its order was intentional or just directory traversal order.
    let projects = c4_model::Projects::new(sources);
    if projects.ids().len() > 1 {
        model["project"] = projects.name(projects.first()).into();
    }
    serde_json::to_vec(&model).map_err(|e| e.to_string())
}

/// The sources in a bundle.
pub fn unbundle(bytes: &[u8]) -> Result<Vec<Source>, String> {
    unbundle_with_project(bytes).map(|(sources, _)| sources)
}

pub(crate) fn unbundle_with_project(bytes: &[u8]) -> Result<(Vec<Source>, Option<String>), String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("not a bundle: {e}"))?;
    let sources = value["sources"].as_array().ok_or("not a bundle: it has no \"sources\"")?;
    let sources = sources
        .iter()
        .map(|s| match (s["name"].as_str(), s["text"].as_str()) {
            (Some(name), Some(text)) => Ok(Source { name: name.into(), text: text.into() }),
            _ => Err("not a bundle: a source needs a \"name\" and a \"text\"".to_string()),
        })
        .collect::<Result<_, _>>()?;
    Ok((sources, value["project"].as_str().map(String::from)))
}

/// One view as the site has it, if there is such a view.
pub(crate) fn svg(ws: &Workspace, id: &str, legend: bool) -> Option<String> {
    let view = ws.model.compute_view(id)?;
    let diagram = c4_layout::layout_with(&view, &ws.model.colors, c4_layout::Options { legend });
    Some(c4_render::svg(&diagram, &SvgOptions::default()))
}

/// Writes the site into `dir`; returns how many files. `legend`: whether
/// the SVGs have one (the viewer shows and hides its own). `baseline`: the
/// design the sources are compared with, if the viewer is to show what
/// has changed since.
pub fn write(
    dir: &Path,
    sources: &[Source],
    ws: &Workspace,
    legend: bool,
    baseline: Option<&[Source]>,
) -> Result<usize, String> {
    let put = |name: &str, bytes: &[u8]| -> Result<(), String> {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    };
    let mut count = 0;
    for (name, bytes) in VIEWER {
        put(name, bytes)?;
        count += 1;
    }
    // What the viewer loads: the sources themselves. It reads them with the
    // same code this does, so the site shows exactly what was checked here.
    let model = match baseline {
        Some(baseline) => bundle_beside(sources, baseline)?,
        None => bundle(sources)?,
    };
    put("model.json", &model)?;
    count += 1;
    for id in ws.model.view_ids() {
        let drawn = svg(ws, id, legend).expect("listed views exist");
        put(&format!("views/{id}.svg"), drawn.as_bytes())?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
#[path = "../tests/site.rs"]
mod tests;
