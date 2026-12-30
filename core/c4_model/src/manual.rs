//! Only geometry crosses from a saved LikeC4 diagram into the current
//! model. In particular, a snapshot can never supply links or asset paths.
mod json;

use crate::{Model, Source, ViewKind};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub fn is_snapshot(name: &str) -> bool {
    name.ends_with(".likec4.snap")
}

#[derive(Clone, Debug)]
pub struct ManualLayout {
    pub bounds: Option<SavedBox>,
    pub nodes: BTreeMap<String, SavedBox>,
    pub edges: Vec<SavedEdge>,
}

impl ManualLayout {
    /// Comparisons can add removed boxes after the original view was computed.
    pub fn matches(&self, view: &crate::ComputedView) -> bool {
        !view.kind.is_sequence()
            && self.nodes.len() == view.nodes.len()
            && view.nodes.iter().all(|n| self.nodes.contains_key(&n.id))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SavedBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug)]
pub struct SavedEdge {
    pub source: String,
    pub target: String,
    pub points: Vec<(f64, f64)>,
    pub controls: Vec<(f64, f64)>,
    pub label: Option<SavedBox>,
}

fn number(v: &Value) -> Result<f64, String> {
    v.as_f64().filter(|n| n.abs() <= 1_000_000.0).ok_or_else(|| "missing or out-of-range coordinate".into())
}

fn rect(v: &Value) -> Result<SavedBox, String> {
    let r = SavedBox {
        x: number(&v["x"])?,
        y: number(&v["y"])?,
        width: number(&v["width"])?,
        height: number(&v["height"])?,
    };
    if r.width < 0.0 || r.height < 0.0 {
        return Err("negative size".into());
    }
    Ok(r)
}

fn optional_rect(v: &Value) -> Result<Option<SavedBox>, String> {
    (!v.is_null()).then(|| rect(v)).transpose()
}

fn node_id(v: &Value) -> Result<String, String> {
    let id = v.as_str().ok_or("missing node ID")?;
    // Keep rustc4's own group IDs stable for reviews.
    if let Some(index) = id.strip_prefix("@gr").filter(|s| s.parse::<usize>().is_ok()) {
        return Ok(format!("@group{index}"));
    }
    Ok(id.to_string())
}

fn points(v: &Value) -> Result<Vec<(f64, f64)>, String> {
    if v.is_null() {
        return Ok(Vec::new());
    }
    let list = v.as_array().ok_or("expected a list of points")?;
    if list.len() > 4096 {
        return Err("too many points on an edge".into());
    }
    list.iter()
        .map(|p| {
            let (x, y) = if p.is_object() { (&p["x"], &p["y"]) } else { (&p[0], &p[1]) };
            Ok((number(x)?, number(y)?))
        })
        .collect()
}

fn edge(v: &Value) -> Result<SavedEdge, String> {
    let mut points = points(&v["points"])?;
    let mut controls = self::points(&v["controlPoints"])?;
    if v["dir"] == "back" {
        points.reverse();
        controls.reverse();
    }
    Ok(SavedEdge {
        source: node_id(&v["source"])?,
        target: node_id(&v["target"])?,
        points,
        controls,
        label: optional_rect(&v["labelBBox"])?,
    })
}

impl Model {
    pub(crate) fn apply_snapshot(&mut self, source: &Source) -> Result<(), String> {
        let root = json::read(&source.text)?;
        let id = root["id"].as_str().ok_or("missing view ID")?;
        let file = source.name.rsplit('/').next().unwrap_or_default();
        if file.strip_suffix(".likec4.snap") != Some(id) {
            return Err("view ID does not match the snapshot filename".into());
        }
        let (view, groups) = self.compute_view_with_group_count(id).ok_or("unknown view")?;
        let kind = match view.kind {
            ViewKind::Dynamic { sequence: true } => return Err("sequence views use lifelines".into()),
            ViewKind::Dynamic { .. } => "dynamic",
            ViewKind::Deployment => "deployment",
            ViewKind::Element => "element",
        };
        if !root["_type"].is_null() && root["_type"] != kind {
            return Err("the view kind has changed".into());
        }
        // LikeC4 saves an empty frame when an earlier include already
        // selected its members. Only omit frames declared but not drawn.
        let mut omitted: BTreeSet<_> = (1..=groups).map(|i| format!("@group{i}")).collect();
        for frame in view.nodes.iter().filter(|n| n.frame) {
            omitted.remove(&frame.id);
        }
        let mut nodes = BTreeMap::new();
        for node in root["nodes"].as_array().ok_or("missing nodes")? {
            let name = node_id(&node["id"])?;
            if omitted.remove(&name)
                && (node.get("children").is_none() || node["children"].as_array().is_some_and(Vec::is_empty))
            {
                continue;
            }
            let r = rect(node)?;
            if r.width < 1.0 || r.height < 1.0 || nodes.insert(name.clone(), r).is_some() {
                return Err(format!("invalid size or duplicate node '{name}'"));
            }
        }
        let edges = match &root["edges"] {
            Value::Null => Vec::new(),
            Value::Array(list) => list.iter().map(edge).collect::<Result<_, _>>()?,
            _ => return Err("expected an array of edges".into()),
        };
        let layout = ManualLayout { bounds: optional_rect(&root["bounds"])?, nodes, edges };
        if !layout.matches(&view) {
            return Err("the nodes have changed, save the layout again".into());
        }
        self.layouts.insert(id.to_string(), layout.into());
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/manual.rs"]
mod tests;
