//! Colors. A model names them (`primary`, `green`, or one it defined); a
//! diagram carries the actual values, so no renderer has a palette.

use std::collections::BTreeMap;

/// What one element color means on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Swatch {
    pub fill: String,
    pub stroke: String,
    /// Text on the fill: a title, and smaller print.
    pub text: String,
    pub text_soft: String,
}

/// Default lines and labels on a light page.
pub const LINE_GRAY: &str = "#586b83";
pub const LABEL_GRAY: &str = "#29384f";

/// Pick the neutral ink for a known page background. Keep the model's
/// own colours independent of the page.
pub fn label_gray(background: Option<&str>) -> &'static str {
    match background {
        Some(bg)
            if bg.eq_ignore_ascii_case("black")
                || c4_model::parse_hex(bg).is_some_and(|rgb| luminance(rgb) < 0.25) =>
        {
            "#d1d9e6"
        }
        _ => LABEL_GRAY,
    }
}

/// Black and white have equal contrast at sqrt(1.05 * 0.05) - 0.05.
const INK_THRESHOLD: f64 = 0.179;

/// Use the higher-contrast of black and white on a solid caption.
pub fn caption_ink(fill: &str) -> &'static str {
    if c4_model::parse_hex(fill).is_some_and(|rgb| luminance(rgb) > INK_THRESHOLD) { "#000" } else { "#fff" }
}

/// A header sits on a pale tint. Very light borders need darker type.
pub(crate) fn heading(stroke: &str) -> &str {
    if c4_model::parse_hex(stroke).is_some_and(|rgb| luminance(rgb) > 0.14) { LABEL_GRAY } else { stroke }
}

pub(crate) fn rgb(name: &str, custom: &BTreeMap<String, String>) -> (u8, u8, u8) {
    const PRIMARY: (u8, u8, u8) = (0x24, 0x5d, 0xb5);
    match name {
        "secondary" | "sky" => (0x03, 0x65, 0x96),
        "muted" | "slate" => (0x50, 0x62, 0x7a),
        "indigo" => (0x51, 0x47, 0xb5),
        "red" => (0xac, 0x4d, 0x39),
        "green" => (0x28, 0x6c, 0x42),
        "amber" => (0x93, 0x49, 0x1e),
        "gray" => (0x60, 0x62, 0x66),
        "primary" | "blue" => PRIMARY,
        other => c4_model::parse_hex(custom.get(other).map_or(other, String::as_str)).unwrap_or(PRIMARY),
    }
}

pub fn element(name: &str, custom: &BTreeMap<String, String>) -> Swatch {
    from_rgb(rgb(name, custom))
}

/// Neutral captions are darker than their strokes. Colored relationships
/// use the same solid color for both.
fn relationship(name: &str, custom: &BTreeMap<String, String>, neutral: &str) -> String {
    match name {
        "gray" | "muted" | "slate" => neutral.to_owned(),
        _ => hex(rgb(name, custom)),
    }
}

pub fn line(name: &str, custom: &BTreeMap<String, String>) -> String {
    relationship(name, custom, LINE_GRAY)
}

pub fn caption_fill(name: &str, custom: &BTreeMap<String, String>) -> String {
    relationship(name, custom, LABEL_GRAY)
}

/// The color that says how something differs from what it was. Each reads
/// on a light page and a dark one, and beside every element color.
pub fn delta(delta: c4_model::Delta) -> &'static str {
    match delta {
        c4_model::Delta::Added => "#1a9f53",
        c4_model::Delta::Changed => "#d98200",
        c4_model::Delta::Removed => "#d6336c",
    }
}

fn hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let ch = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    (ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

fn luminance(rgb: (u8, u8, u8)) -> f64 {
    let linear = |c: u8| {
        let c = c as f64 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(rgb.0) + 0.7152 * linear(rgb.1) + 0.0722 * linear(rgb.2)
}

/// A swatch around a color someone picked: a darker border, and text in
/// whichever of light and dark stands out against it.
fn from_rgb(rgb: (u8, u8, u8)) -> Swatch {
    let background = luminance(rgb);
    let ink = if background > INK_THRESHOLD { (0, 0, 0) } else { (255, 255, 255) };
    // Subdue metadata only when small print still has 4.5:1 contrast.
    let soft = mix(rgb, ink, 0.85);
    let foreground = luminance(soft);
    let contrast = (foreground.max(background) + 0.05) / (foreground.min(background) + 0.05);
    Swatch {
        fill: hex(rgb),
        stroke: hex(mix(rgb, (0, 0, 0), 0.25)),
        text: hex(ink),
        text_soft: hex(if contrast >= 4.5 { soft } else { ink }),
    }
}

#[cfg(test)]
#[path = "../tests/theme.rs"]
mod tests;
