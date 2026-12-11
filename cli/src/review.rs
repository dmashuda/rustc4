//! Where a review is kept: one file beside the model, which `serve` writes
//! what the reviewer says into and `mcp` what the agent does. Each reads
//! it again before adding to it and puts the new one in its place whole,
//! holding a lock beside it meanwhile, so neither needs to know the other
//! is running and neither undoes what the other just wrote.
//!
//! Beside it, the design the reviewer last accepted: a bundle of the
//! sources as they were then, which what changes after is shown against.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use c4_model::Source;
use c4_review::{Change, Review};

use crate::site;

/// The review of the model at these paths: beside the first of them.
/// `shop.c4` has `shop.review.json`; a directory has `rustc4-review.json`
/// in it.
pub(crate) fn file_for(paths: &[PathBuf]) -> PathBuf {
    let first = paths.first().map(PathBuf::as_path).unwrap_or(Path::new("."));
    if first.is_dir() {
        return first.join("rustc4-review.json");
    }
    let stem = first.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    first.with_file_name(format!("{stem}.review.json"))
}

/// Where the design last accepted is kept, for a review kept in `file`:
/// `rustc4-baseline.json` beside `rustc4-review.json`, `shop.baseline.json`
/// beside `shop.review.json`.
pub(crate) fn baseline_for(file: &Path) -> PathBuf {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let stem = name.strip_suffix("review.json").unwrap_or(name);
    file.with_file_name(format!("{stem}baseline.json"))
}

/// The design last accepted, if one has been: as a bundle has it.
pub(crate) fn accepted(file: &Path) -> Result<Option<Vec<Source>>, String> {
    let kept = baseline_for(file);
    match std::fs::read(&kept) {
        Ok(bytes) => site::unbundle(&bytes).map(Some).map_err(|e| format!("{}: {e}", kept.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", kept.display())),
    }
}

/// Keeps these sources as the design last accepted. Returns them as they
/// are kept.
pub(crate) fn accept(file: &Path, sources: &[Source]) -> Result<Vec<Source>, String> {
    let kept = baseline_for(file);
    let bundle = site::bundle(sources)?;
    std::fs::write(&kept, &bundle).map_err(|e| format!("{}: {e}", kept.display()))?;
    site::unbundle(&bundle)
}

/// The file's text; none if there is no file yet.
pub(crate) fn text(file: &Path) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

pub(crate) fn read(file: &Path) -> Result<Review, String> {
    Review::read(&text(file)?).map_err(|e| format!("{}: {e}", file.display()))
}

/// How long a writer waits for another to finish before giving up.
const WAIT: Duration = Duration::from_secs(5);
/// A lock this old was left by a writer that died: nobody holds one for
/// longer than it takes to write a small file.
const STALE: Duration = Duration::from_secs(10);

/// Held while the review's file is read, changed and written. `serve` and
/// `mcp` are two processes with one file: without it, whichever wrote
/// second would put back the file as it read it, and what the other had
/// just written would be gone with nobody told.
struct Lock(PathBuf);

impl Lock {
    /// Takes the lock beside `file`, waiting for whoever has it.
    fn take(file: &Path) -> Result<Lock, String> {
        let lock = file.with_extension("json.lock");
        let started = Instant::now();
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&lock) {
                Ok(_) => return Ok(Lock(lock)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("{}: {e}", lock.display())),
            }
            let age =
                std::fs::metadata(&lock).and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok());
            if age.is_some_and(|age| age > STALE) {
                // Whoever took it is gone. Another waiter may remove it
                // too: then one of the two takes it next time round.
                let _ = std::fs::remove_file(&lock);
            } else if started.elapsed() > WAIT {
                return Err(format!(
                    "{}: something else has been writing it for too long. If nothing is, remove {}",
                    file.display(),
                    lock.display()
                ));
            } else {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Does something to the review as the file has it now, and writes it
/// back if that could be done. Returns what doing it gave.
pub(crate) fn update<T>(
    file: &Path,
    change: impl FnOnce(&mut Review) -> Result<T, String>,
) -> Result<T, String> {
    let _held = Lock::take(file)?;
    let before = read(file)?;
    let mut review = before.clone();
    let done = change(&mut review)?;
    if review != before {
        // Whole or not at all: a reader never finds half of it. Written
        // under a name of this process's own first, then put in the
        // file's place.
        let fresh = file.with_extension(format!("json.{}.tmp", std::process::id()));
        let written = std::fs::write(&fresh, review.write()).and_then(|()| std::fs::rename(&fresh, file));
        written.map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(done)
}

/// Does these things to the review as the file has it now, all or none.
/// Returns it, with the thread each was done to, if it was to one.
pub(crate) fn change(file: &Path, changes: &[Change]) -> Result<(Review, Vec<Option<u32>>), String> {
    update(file, |review| {
        let threads = changes.iter().map(|c| review.apply(c)).collect::<Result<Vec<_>, String>>()?;
        Ok((review.clone(), threads))
    })
}

#[cfg(test)]
#[path = "../tests/review.rs"]
mod tests;
