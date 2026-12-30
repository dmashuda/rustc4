//! Apply or discard one proposal in the original local source files.
use crate::{fresh::Fresh, inputs, is_source, options};
use c4_model::{DiffAction, Projects, Source};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::Path;

pub(super) fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let usage = "use rustc4 diff <apply|discard> <name> <path>... [--project name] [--dry-run]";
    let [verb, name, rest @ ..] = args else { return Err(usage.into()) };
    let action = match verb.as_str() {
        "apply" => DiffAction::Apply,
        "discard" => DiffAction::Discard,
        _ => return Err(usage.into()),
    };
    let mut args = Vec::new();
    let mut dry = false;
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dry-run" => dry = true,
            "--project" => {
                args.push(arg.clone());
                args.push(it.next().ok_or(usage)?.clone());
            }
            _ if arg.starts_with('-') => return Err(usage.into()),
            _ => args.push(arg.clone()),
        }
    }
    let o = options(&args)?;
    // Never turn names supplied inside a bundle into write destinations.
    if o.paths.iter().any(|p| p.extension().is_some_and(|e| e == "json") && !inputs::config(p)) {
        return Err("Give local model files or directories, not JSON bundles.".into());
    }
    let input = inputs::read(&o.paths, o.project.as_deref(), err)?;
    // Edits require validation against every participating source.
    if let Some(error) = input.selection_errors.first() {
        return Err(error.to_string());
    }
    let sources = input.sources;
    let projects = Projects::new(&sources);
    let edits = projects.diff_edits(projects.first(), name, action)?;
    let mut changed = BTreeMap::new();
    for edit in edits.iter().rev() {
        let source = &sources[edit.file];
        let text = changed.entry(edit.file).or_insert_with(|| source.text.clone());
        text.replace_range(edit.range.clone(), &edit.text);
    }
    if dry {
        for edit in &edits {
            let src = &sources[edit.file];
            let line = src.text[..edit.range.start].bytes().filter(|b| *b == b'\n').count() + 1;
            writeln!(out, "{}:{line}", src.name).map_err(|e| e.to_string())?;
            for (prefix, text) in [("-", &src.text[edit.range.clone()]), ("+", edit.text.as_str())] {
                for line in text.lines() {
                    writeln!(out, "{prefix} {line}").map_err(|e| e.to_string())?;
                }
            }
        }
    } else {
        commit(&sources, &changed)?;
        for i in changed.keys() {
            let _ = writeln!(out, "{}", sources[*i].name);
        }
    }
    Ok(0)
}

fn staged(path: &Path, content: &str) -> Result<Fresh, String> {
    let meta = path.symlink_metadata().map_err(|e| format!("{}: {e}", path.display()))?;
    if !is_source(path) || inputs::linked(&meta) || !meta.is_file() || meta.permissions().readonly() {
        return Err(format!("Not a writable model file: {}", path.display()));
    }
    let (fresh, mut file) = Fresh::create(path)?;
    file.set_permissions(meta.permissions())
        .and_then(|()| file.write_all(content.as_bytes()))
        .map_err(|e| fresh.wrong(&e))?;
    Ok(fresh)
}

fn unchanged(src: &Source) -> Result<(), String> {
    if fs::read_to_string(&src.name).is_ok_and(|text| text == src.text) {
        Ok(())
    } else {
        Err(format!("{} changed during the edit. Read it again and retry.", src.name))
    }
}

/// Stage all replacements and rollback copies before the first rename.
/// Each rename is atomic; a multi-file edit has no filesystem transaction.
fn commit(sources: &[Source], changed: &BTreeMap<usize, String>) -> Result<(), String> {
    let mut pending = Vec::new();
    let mut seen = BTreeSet::new();
    for (&i, text) in changed {
        let src = &sources[i];
        let path = Path::new(&src.name);
        if !seen.insert(fs::canonicalize(path).map_err(|e| e.to_string())?) {
            return Err(format!("{} was supplied more than once.", src.name));
        }
        pending.push((src, text, staged(path, text)?, staged(path, &src.text)?));
    }
    for src in sources.iter().filter(|s| is_source(Path::new(&s.name)) || c4_model::is_config(&s.name)) {
        unchanged(src)?;
    }
    let mut done: Vec<(&Source, &String, Fresh)> = Vec::new();
    for (src, text, new, old) in pending {
        if let Err(mut error) = unchanged(src).and_then(|()| new.place()) {
            for (src, text, old) in done.into_iter().rev() {
                if !fs::read_to_string(&src.name).is_ok_and(|current| current == *text)
                    || old.place().is_err()
                {
                    error.push_str(&format!(" Could not restore {}.", src.name));
                }
            }
            return Err(error);
        }
        done.push((src, text, old));
    }
    Ok(())
}
