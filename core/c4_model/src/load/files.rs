//! The sources that are not the model's: an icon's image, a description's
//! text, and how a path written in one file names another.

use crate::lexer::Span;
use crate::model::{Severity, Source};

use super::Builder;

/// Whether a source is something the others may name (an icon's image, a
/// description's text), rather than part of the model.
pub(super) fn is_image(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".svg") || raster(&name).is_some() || is_text(&name)
}

/// What kind of image a file that is not text is, by its name: the ones an
/// icon may be besides an SVG.
fn raster(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    [
        (".png", "image/png"),
        (".jpg", "image/jpeg"),
        (".jpeg", "image/jpeg"),
        (".gif", "image/gif"),
        (".webp", "image/webp"),
    ]
    .iter()
    .find(|(ext, _)| name.ends_with(ext))
    .map(|(_, kind)| *kind)
}

/// Above this many characters of base64 an icon's image is said to be large:
/// it is in the diagram once for every box that has it.
const LARGE_IMAGE: usize = 350_000;

impl Source {
    /// A file as a source, for whoever reads files: its text, or for an
    /// image that is not text (`.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`)
    /// its bytes in base64. `None` for text that is not UTF-8.
    pub fn from_bytes(name: impl Into<String>, bytes: &[u8]) -> Option<Source> {
        let name = name.into();
        let text =
            if raster(&name).is_some() { base64(bytes) } else { String::from_utf8(bytes.to_vec()).ok()? };
        Some(Source { name, text })
    }
}

/// What a `descriptionFile` may be.
fn is_text(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".md", ".markdown", ".mdx", ".txt"].iter().any(|ext| name.ends_with(ext))
}

/// The name of the file a source means by a path written in it.
fn beside(source: &str, path: &str) -> String {
    let mut parts: Vec<&str> = source.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| !p.is_empty() && *p != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// An SVG's text as a URL that holds it.
fn data_url(svg: &str) -> String {
    format!("data:image/svg+xml;base64,{}", base64(svg.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for k in 0..4 {
            out.push(if k <= chunk.len() { DIGITS[(n >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

impl Builder<'_> {
    /// The text of a `descriptionFile`: a text file among the sources,
    /// named from the file that asks for it.
    pub(super) fn description_file(&mut self, path: &str, span: Span) -> Option<String> {
        if !is_text(path) {
            self.report(
                span,
                Severity::Warning,
                format!(
                    "A description from a file like '{path}' is not supported yet; use a .md or .txt file."
                ),
            );
            return None;
        }
        let source = self.sources.get(span.file).map(|s| s.name.as_str()).unwrap_or_default();
        let name = beside(source, path);
        match self.sources.iter().find(|s| s.name == name) {
            Some(file) => Some(file.text.clone()),
            None => {
                if !self.wanted.contains(&name) {
                    self.wanted.push(name.clone());
                }
                self.error(
                    span,
                    format!("There is no file '{name}' for this description: check the path, or write the text as its description."),
                );
                None
            }
        }
    }

    /// What an `icon` means: `Some(None)` for no icon (`icon none`),
    /// `None` when it could not be had, which is then reported.
    pub(super) fn icon(&mut self, value: &str, span: Span) -> Option<Option<String>> {
        if value == "none" {
            return Some(None);
        }
        let lower = value.to_ascii_lowercase();
        let source = self.sources.get(span.file).map(|s| s.name.as_str()).unwrap_or_default();
        let href = if ["https://", "http://", "data:image/"].iter().any(|p| lower.starts_with(p)) {
            value.to_string()
        } else if value.starts_with("@/") {
            self.report(
                span,
                Severity::Warning,
                "Image aliases ('@/...') are not supported yet; write the path from this file, like './images/logo.svg'.".into(),
            );
            return None;
        } else if value.starts_with("./") || value.starts_with("../") {
            let kind = raster(value);
            if kind.is_none() && !lower.ends_with(".svg") {
                self.report(
                    span,
                    Severity::Warning,
                    format!("An icon from a file like '{value}' is not supported yet; use an SVG, PNG, JPEG, GIF or WebP file, or a URL."),
                );
                return None;
            }
            let name = beside(source, value);
            match (self.sources.iter().find(|s| s.name == name), kind) {
                (Some(image), None) => data_url(&image.text),
                // Whoever read the file gave its bytes in base64.
                (Some(image), Some(kind)) => {
                    if image.text.len() > LARGE_IMAGE {
                        self.report(
                            span,
                            Severity::Warning,
                            format!(
                                "The image '{name}' is large ({} KB) and every box with this icon carries it: use a smaller one, or an SVG.",
                                image.text.len() / 4 * 3 / 1024
                            ),
                        );
                    }
                    format!("data:{kind};base64,{}", image.text)
                }
                (None, _) => {
                    if !self.wanted.contains(&name) {
                        self.wanted.push(name.clone());
                    }
                    self.error(
                        span,
                        format!("There is no file '{name}' for this icon: check the path, or use a URL."),
                    );
                    return None;
                }
            }
        } else {
            self.report(
                span,
                Severity::Warning,
                format!("Bundled icons ('{value}') are not supported yet; use a URL, or the path of an image file like './{}.svg'.", value.rsplit(':').next().unwrap_or(value)),
            );
            return None;
        };
        Some(Some(href))
    }
}
