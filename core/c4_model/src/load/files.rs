//! The sources that are not the model's: an icon's image, a description's
//! text, and how a path written in one file names another.

use crate::lexer::Span;
use crate::model::Source;
use crate::text::Text;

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
pub(super) fn beside(source: &str, path: &str) -> String {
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

/// A collection is just a directory beside the declaring source. Neither
/// component of a symbolic name can introduce path separators or traversal.
fn named_icon(value: &str) -> Option<String> {
    let (collection, name) = value.split_once(':')?;
    let valid =
        |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'));
    (valid(collection) && valid(name)).then(|| format!("icons/{collection}/{name}.svg"))
}

impl Builder<'_> {
    pub(super) fn request(&mut self, name: &str) {
        if !self.wanted.iter().any(|path| path == name) {
            self.wanted.push(name.to_owned());
        }
    }

    /// The text of a `descriptionFile`: a text file among the sources,
    /// named from the file that asks for it.
    pub(super) fn description_file(&mut self, path: &str, span: Span) -> Option<Text> {
        if !is_text(path) {
            self.warn(
                span,
                format!(
                    "A description from a file like '{path}' is not supported yet; use a .md or .txt file."
                ),
            );
            return None;
        }
        let source = self.sources.get(span.file).map(|s| s.name.as_str()).unwrap_or_default();
        let name = beside(source, path);
        match self.sources.iter().find(|s| s.name == name) {
            // A `.txt` says what it says; any other is Markdown.
            Some(file) if name.to_ascii_lowercase().ends_with(".txt") => Some(Text::plain(&file.text)),
            Some(file) => Some(Text::markdown(&file.text)),
            None => {
                self.request(&name);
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
        if lower.starts_with("http://") || lower.starts_with("https://") {
            self.warn(
                span,
                "Remote icons are not supported. Save the image locally or use a data:image URL.".into(),
            );
            return Some(None);
        }
        let href = if lower.starts_with("data:image/") {
            value.to_string()
        } else {
            let alias = value.split_once('/').filter(|(key, _)| key.starts_with('@'));
            let named = named_icon(value);
            let path = named.as_deref().unwrap_or(value);
            let kind = raster(path);
            if alias.is_none() && named.is_none() && !value.starts_with("./") && !value.starts_with("../") {
                self.warn(
                    span,
                    format!("Invalid icon '{value}'. Use collection:name, a relative image path or a data:image URL."),
                );
                return None;
            }
            if kind.is_none() && !path.to_ascii_lowercase().ends_with(".svg") {
                self.warn(span, format!("An icon from a file like '{value}' is not supported yet; use an SVG, PNG, JPEG, GIF or WebP file, or a data:image URL."));
                return None;
            }
            let name = if let Some((key, tail)) = alias {
                let Some((config, dir)) = self.config.and_then(|c| c.aliases.get(key).map(|dir| (c, dir)))
                else {
                    self.warn(span, format!("Unknown image alias '{key}'. Define it in imageAliases in the project configuration."));
                    return None;
                };
                beside(&config.file, &format!("{dir}/{tail}"))
            } else {
                beside(source, path)
            };
            let Some(image) = self.sources.iter().find(|s| s.name == name) else {
                self.request(&name);
                if named.is_some() {
                    self.warn(
                        span,
                        format!("No local SVG for '{value}'. Supply './{path}' beside this source."),
                    );
                } else {
                    self.error(
                        span,
                        format!(
                            "There is no file '{name}' for this icon: check the path and the model roots."
                        ),
                    );
                }
                return None;
            };
            if let Some(kind) = kind {
                // Whoever read the file gave its bytes in base64.
                if image.text.len() > LARGE_IMAGE {
                    self.warn(span, format!(
                        "The image '{name}' is large ({} KB) and every box with this icon carries it: use a smaller one, or an SVG.",
                        image.text.len() / 4 * 3 / 1024
                    ));
                }
                format!("data:{kind};base64,{}", image.text)
            } else {
                data_url(&image.text)
            }
        };
        Some(Some(href))
    }
}

/// Decode an SVG only when a view asks for a tint. A local file and a
/// supplied data URL have the same representation by this point.
fn svg_text(href: &str) -> Option<String> {
    let (header, data) = href.split_once(',')?;
    let mut fields = header.split(';');
    if !fields.next()?.eq_ignore_ascii_case("data:image/svg+xml") {
        return None;
    }
    let mut bytes = Vec::with_capacity(data.len());
    let mut input = data.bytes();
    while let Some(b) = input.next() {
        bytes.push(if b == b'%' {
            let high = char::from(input.next()?).to_digit(16)?;
            let low = char::from(input.next()?).to_digit(16)?;
            (high * 16 + low) as u8
        } else {
            b
        });
    }
    if fields.any(|field| field.eq_ignore_ascii_case("base64")) {
        bytes = decode_base64(&bytes)?;
    }
    String::from_utf8(bytes).ok()
}

fn decode_base64(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let (mut bits, mut count) = (0u16, 0);
    let mut padding = 0;
    for &byte in data {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                padding += 1;
                continue;
            }
            b if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        if padding != 0 {
            return None;
        }
        bits = (bits << 6) | u16::from(digit);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    (count < 6 && (padding == 0 || padding == count / 2)).then_some(out)
}

/// SVG images are separate documents. Give their currentColor paints the
/// requested color without changing fixed paints, text or fragment IDs.
pub fn tinted_svg(href: &str, color: &str) -> Option<String> {
    crate::parse_rgba(color)?;
    let svg = svg_text(href)?;
    let lower = svg.to_ascii_lowercase();
    let mut result = String::new();
    let mut start = 0;
    for (at, word) in lower.match_indices("currentcolor") {
        let before = lower[..at].trim_end();
        let property = before.trim_end_matches(['\'', '"']).trim_end();
        let Some(prefix) = property.strip_suffix(['=', ':']) else { continue };
        let key = prefix.trim_end().rsplit([' ', '\t', '\n', '\r', ';', '{', '"', '\'']).next();
        let end = at + word.len();
        if matches!(key, Some("fill" | "stroke" | "stop-color" | "flood-color"))
            && lower[end..].trim_start().starts_with(['\'', '"', ';', '}', '!'])
        {
            result.push_str(&svg[start..at]);
            result.push_str(color);
            start = end;
        }
    }
    if start == 0 {
        return None;
    }
    result.push_str(&svg[start..]);
    Some(data_url(&result))
}

#[cfg(test)]
#[path = "../../tests/load/files.rs"]
mod tests;
