//! A file written whole or not at all.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// What a file is to hold next, written beside it under a name of its own
/// and then put in its place: whole or not at all, so that a reader never
/// finds half of it. One that is not put there is taken away again.
pub(crate) struct Fresh {
    /// Until it is put in the file's place: after that the name is not
    /// this one's to take away.
    written: Option<PathBuf>,
    file: PathBuf,
}

/// The next number for a name: no two of this process's are alike, even
/// two for one file that are both yet to be put in its place.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// What the `number`th of this process is written as, for `file`.
fn beside(file: &Path, number: u64) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.{number}.tmp", std::process::id()));
    file.with_file_name(name)
}

impl Fresh {
    /// A new file beside `file`, to write what `file` is to hold into.
    /// For what is too large to hold whole before it is written.
    pub(crate) fn create(file: &Path) -> Result<(Fresh, File), String> {
        loop {
            let written = beside(file, NEXT.fetch_add(1, Ordering::Relaxed));
            // Never one that is there already: it is another's, if only of
            // a process that had this one's number and did not live to
            // take it away. Only what was made here is taken away here.
            match File::create_new(&written) {
                Ok(new) => return Ok((Fresh { written: Some(written), file: file.to_path_buf() }, new)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("{}: {e}", file.display())),
            }
        }
    }

    pub(crate) fn write(file: &Path, holds: &[u8]) -> Result<Fresh, String> {
        let (fresh, mut new) = Fresh::create(file)?;
        new.write_all(holds).map_err(|e| fresh.wrong(&e))?;
        Ok(fresh)
    }

    pub(crate) fn place(mut self) -> Result<(), String> {
        let Some(written) = self.written.take() else { return Ok(()) };
        std::fs::rename(&written, &self.file).map_err(|e| {
            let _ = std::fs::remove_file(&written);
            self.wrong(&e)
        })
    }

    /// What went wrong, of the file it went wrong for.
    pub(crate) fn wrong(&self, e: &dyn std::fmt::Display) -> String {
        format!("{}: {e}", self.file.display())
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        if let Some(written) = &self.written {
            let _ = std::fs::remove_file(written);
        }
    }
}

#[cfg(test)]
#[path = "../tests/fresh.rs"]
mod tests;
