//! A file written whole or not at all.

use std::fs::File;
use std::path::{Path, PathBuf};

/// What a file is to hold next, written beside it under a name of this
/// process's own and then put in its place: whole or not at all, so that
/// a reader never finds half of it. One that is not put there is taken
/// away again.
pub(crate) struct Fresh {
    written: PathBuf,
    file: PathBuf,
}

impl Fresh {
    /// Nothing written yet: `create` gives what to write it into.
    pub(crate) fn beside(file: &Path) -> Fresh {
        let mut name = file.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.tmp", std::process::id()));
        Fresh { written: file.with_file_name(name), file: file.to_path_buf() }
    }

    /// For what is too large to hold whole before it is written.
    pub(crate) fn create(&self) -> Result<File, String> {
        File::create(&self.written).map_err(|e| self.wrong(&e))
    }

    pub(crate) fn write(file: &Path, holds: &[u8]) -> Result<Fresh, String> {
        let fresh = Fresh::beside(file);
        std::fs::write(&fresh.written, holds).map_err(|e| fresh.wrong(&e))?;
        Ok(fresh)
    }

    pub(crate) fn place(self) -> Result<(), String> {
        std::fs::rename(&self.written, &self.file).map_err(|e| self.wrong(&e))
    }

    /// What went wrong, of the file it went wrong for.
    pub(crate) fn wrong(&self, e: &dyn std::fmt::Display) -> String {
        format!("{}: {e}", self.file.display())
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        // Not there any more if it was put in the file's place.
        let _ = std::fs::remove_file(&self.written);
    }
}

#[cfg(test)]
#[path = "../tests/fresh.rs"]
mod tests;
