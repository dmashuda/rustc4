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
/// are kept. Written as the review is: whole or not at all, and by one
/// writer at a time.
pub(crate) fn accept(file: &Path, sources: &[Source]) -> Result<Vec<Source>, String> {
    let bundle = site::bundle(sources)?;
    let _held = Lock::take(file)?;
    Fresh::write(&baseline_for(file), &bundle)?.place()?;
    site::unbundle(&bundle)
}

/// Does these things to the review, the accepting of a design among them,
/// and keeps these sources as that design: both or neither. Returns the
/// review, and the design as it is kept.
///
/// Both are written beside their files before either is put in its place,
/// so that what can go wrong (a thread that is not there, a disk that is
/// full) does while nothing has changed yet, and there is nothing to put
/// back.
pub(crate) fn change_accepting(
    file: &Path,
    changes: &[Change],
    sources: &[Source],
) -> Result<(Review, Vec<Source>), Failed> {
    let bundle = site::bundle(sources).map_err(Failed::Refused)?;
    let accepted = site::unbundle(&bundle).map_err(Failed::Refused)?;
    let _held = Lock::take(file)?;
    let design = Fresh::write(&baseline_for(file), &bundle).map_err(Failed::Refused)?;
    let (review, said) = changed(file, |review| {
        changes.iter().try_for_each(|c| review.apply(c).map(|_| ()))?;
        Ok(review.clone())
    })?;
    design.place().map_err(Failed::Refused)?;
    said.map_or(Ok(()), Fresh::place).map_err(Failed::Refused)?;
    Ok((review, accepted))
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

/// Why the review could not be changed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failed {
    /// It will not be, however often it is asked: what was asked cannot
    /// be done to it, or its file is not one that can be written.
    Refused(String),
    /// Not just now: someone else has been writing it. Asked again, it
    /// may be.
    Busy(String),
}

impl From<Failed> for String {
    fn from(failed: Failed) -> String {
        match failed {
            Failed::Refused(why) | Failed::Busy(why) => why,
        }
    }
}

/// How long a writer waits for another to finish before giving up.
const WAIT: Duration = Duration::from_secs(5);

/// Held while the review's file is read, changed and written. `serve` and
/// `mcp` are two processes with one file: without it, whichever wrote
/// second would put back the file as it read it, and what the other had
/// just written would be gone with nobody told.
///
/// It is the operating system's lock on a file beside the review, which
/// is let go when its holder closes the file, dies included: there is
/// nothing left behind to be judged stale and broken. The file it is on
/// stays, empty; removing it would let two hold what they each think is
/// the one lock.
struct Lock(std::fs::File);

impl Lock {
    /// Takes the lock beside `file`, waiting for whoever has it.
    fn take(file: &Path) -> Result<Lock, Failed> {
        let beside = file.with_extension("json.lock");
        let wrong = |e: std::io::Error| Failed::Refused(format!("{}: {e}", beside.display()));
        let options = std::fs::OpenOptions::new().write(true).create(true).truncate(false).clone();
        let lock = options.open(&beside).map_err(wrong)?;
        let started = Instant::now();
        loop {
            match lock.try_lock() {
                Ok(()) => return Ok(Lock(lock)),
                Err(std::fs::TryLockError::WouldBlock) if started.elapsed() < WAIT => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(std::fs::TryLockError::WouldBlock) => {
                    let why = format!("{}: something else has been writing it for too long", file.display());
                    return Err(Failed::Busy(why));
                }
                Err(std::fs::TryLockError::Error(e)) => return Err(wrong(e)),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// What a file is to hold next, written beside it under a name of this
/// process's own and then put in its place: whole or not at all, so that
/// a reader never finds half of it. One that is not put there is taken
/// away again.
struct Fresh {
    written: PathBuf,
    file: PathBuf,
}

impl Fresh {
    fn write(file: &Path, holds: &[u8]) -> Result<Fresh, String> {
        let written = file.with_extension(format!("json.{}.tmp", std::process::id()));
        let fresh = Fresh { written, file: file.to_path_buf() };
        std::fs::write(&fresh.written, holds).map_err(|e| fresh.wrong(&e))?;
        Ok(fresh)
    }

    fn place(self) -> Result<(), String> {
        std::fs::rename(&self.written, &self.file).map_err(|e| self.wrong(&e))
    }

    fn wrong(&self, e: &std::io::Error) -> String {
        format!("{}: {e}", self.file.display())
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        // Not there any more if it was put in the file's place.
        let _ = std::fs::remove_file(&self.written);
    }
}

/// Does something to the review as the file has it now, and writes it
/// back if that could be done. Returns what doing it gave.
pub(crate) fn update<T>(
    file: &Path,
    change: impl FnOnce(&mut Review) -> Result<T, String>,
) -> Result<T, Failed> {
    let _held = Lock::take(file)?;
    let (done, fresh) = changed(file, change)?;
    fresh.map_or(Ok(()), Fresh::place).map_err(Failed::Refused)?;
    Ok(done)
}

/// What `update` does short of putting the review in its file's place,
/// for whoever holds the lock: what doing it gave, and the review to put
/// there, if it is not as it was.
fn changed<T>(
    file: &Path,
    change: impl FnOnce(&mut Review) -> Result<T, String>,
) -> Result<(T, Option<Fresh>), Failed> {
    let before = read(file).map_err(Failed::Refused)?;
    let mut review = before.clone();
    let done = change(&mut review).map_err(Failed::Refused)?;
    let fresh = match review == before {
        true => None,
        false => Some(Fresh::write(file, review.write().as_bytes()).map_err(Failed::Refused)?),
    };
    Ok((done, fresh))
}

/// Does these things to the review as the file has it now, all or none.
/// Returns it, with the thread each was done to, if it was to one.
pub(crate) fn change(file: &Path, changes: &[Change]) -> Result<(Review, Vec<Option<u32>>), Failed> {
    update(file, |review| {
        let threads = changes.iter().map(|c| review.apply(c)).collect::<Result<Vec<_>, String>>()?;
        Ok((review.clone(), threads))
    })
}

#[cfg(test)]
#[path = "../tests/review.rs"]
mod tests;
