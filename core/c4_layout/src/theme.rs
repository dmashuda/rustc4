//! Colors. A model names them (`primary`, `green`, or one it defined); a
//! diagram carries the actual values, so no renderer has a palette.

use std::collections::BTreeMap;

use crate::Diagram;

/// Round only after combining color alpha and group opacity.
pub(crate) fn opacity(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// Resolve page-dependent paints once the diagram and its legend are complete.
pub(crate) fn finish(diagram: &mut Diagram) {
    let background = diagram.background.as_deref();
    let gray = label_gray(background);
    for node in &mut diagram.nodes {
        let opacity = node.fill_opacity;
        let ink = (!node.group && opacity < 1.0).then(|| ink_on(&node.fill, opacity, background));
        let neutral = background.is_none()
            && (node.group || ink.is_some())
            && ink_on(&node.fill, opacity, Some("black")) == "#fff";
        for label in &mut node.labels {
            label.neutral = neutral;
            if node.group {
                let preferred = if gray == LABEL_GRAY { &label.color } else { gray };
                label.color = group_ink(preferred, &node.fill, opacity, background).to_owned();
            } else if background.is_some()
                && let Some(color) = ink
            {
                color.clone_into(&mut label.color);
            }
        }
        node.navigation_color = node
            .navigate_to
            .as_ref()
            .map(|_| if node.group { node.stroke.clone() } else { ink.unwrap_or("#fff").to_owned() });
    }
    for edge in &mut diagram.edges {
        if let Some(fill) = &edge.caption_fill
            && translucent(fill)
        {
            let ink = ink_on(fill, 1.0, background);
            let neutral = background.is_none() && ink_on(fill, 1.0, Some("black")) == "#fff";
            for label in &mut edge.labels {
                ink.clone_into(&mut label.color);
                label.neutral = neutral;
            }
        }
    }
    let frames = diagram.frames.iter_mut().flat_map(|frame| &mut frame.labels);
    let legend = diagram.legend.iter_mut().flat_map(|legend| &mut legend.labels);
    for label in frames.chain(legend) {
        gray.clone_into(&mut label.color);
        label.neutral = background.is_none();
    }
}

/// What one element color means on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Swatch {
    pub fill: String,
    pub stroke: String,
    /// Apply to the complete shape, so overlapping parts share one alpha.
    pub opacity: f64,
    /// Text on the fill: a title, and smaller print.
    pub text: String,
    pub text_soft: String,
}

/// Default lines and labels on a light page.
pub const LINE_GRAY: &str = "#586b83";
pub const LABEL_GRAY: &str = "#29384f";

/// Pick the neutral ink for a known page background. Keep the model's
/// own colours independent of the page.
fn label_gray(background: Option<&str>) -> &'static str {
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

/// A transparent export is displayed on a light page by default.
fn page(background: Option<&str>) -> (u8, u8, u8) {
    match background {
        Some(bg) if bg.eq_ignore_ascii_case("black") => (0, 0, 0),
        _ => background.and_then(c4_model::parse_hex).unwrap_or((255, 255, 255)),
    }
}

fn surface(fill: &str, opacity: f64, background: Option<&str>) -> f64 {
    let Some((r, g, b, a)) = c4_model::parse_rgba(fill) else { return 0.0 };
    luminance(mix(page(background), (r, g, b), opacity * f64::from(a) / 255.0))
}

fn contrast(a: f64, b: f64) -> f64 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Keep the group's heading color when it reads clearly against the tint.
fn group_ink<'a>(preferred: &'a str, fill: &str, opacity: f64, background: Option<&str>) -> &'a str {
    let light = surface(fill, opacity, background);
    if c4_model::parse_hex(preferred).is_some_and(|rgb| contrast(luminance(rgb), light) >= 4.5) {
        preferred
    } else if light > INK_THRESHOLD {
        "#000"
    } else {
        "#fff"
    }
}

/// Contrast for captions and boxes when the export specifies a background.
fn ink_on(fill: &str, opacity: f64, background: Option<&str>) -> &'static str {
    if surface(fill, opacity, background) > INK_THRESHOLD { "#000" } else { "#fff" }
}

/// Whether a caption's ink depends on the export background.
fn translucent(fill: &str) -> bool {
    c4_model::parse_rgba(fill).is_some_and(|(_, _, _, a)| a < 255)
}

pub fn caption_ink(fill: &str) -> &'static str {
    ink_on(fill, 1.0, None)
}

/// A header sits on a pale tint. Very light borders need darker type.
pub(crate) fn heading(stroke: &str) -> &str {
    if c4_model::parse_hex(stroke).is_some_and(|rgb| luminance(rgb) > 0.14) { LABEL_GRAY } else { stroke }
}

pub(crate) fn rgba(name: &str, custom: &BTreeMap<String, String>) -> (u8, u8, u8, u8) {
    const PRIMARY: (u8, u8, u8) = (0x24, 0x5d, 0xb5);
    let (r, g, b) = match name {
        "secondary" | "sky" => (0x03, 0x65, 0x96),
        "muted" | "slate" => (0x50, 0x62, 0x7a),
        "indigo" => (0x51, 0x47, 0xb5),
        "red" => (0xac, 0x4d, 0x39),
        "green" => (0x28, 0x6c, 0x42),
        "amber" => (0x93, 0x49, 0x1e),
        "gray" => (0x60, 0x62, 0x66),
        "primary" | "blue" => PRIMARY,
        other => {
            if let Some(color) = c4_model::parse_rgba(custom.get(other).map_or(other, String::as_str)) {
                return color;
            }
            PRIMARY
        }
    };
    (r, g, b, 255)
}

/// A single CSS paint for tags, icons, group borders and captions.
pub fn paint(name: &str, custom: &BTreeMap<String, String>) -> String {
    let (r, g, b, a) = rgba(name, custom);
    let rgb = hex((r, g, b));
    if a == 255 { rgb } else { format!("{rgb}{a:02x}") }
}

pub fn element(name: &str, custom: &BTreeMap<String, String>) -> Swatch {
    let (r, g, b, a) = rgba(name, custom);
    swatch((r, g, b), f64::from(a) / 255.0)
}

/// LikeC4 keeps the line and arrowheads solid even when its caption is translucent.
pub fn line(name: &str, custom: &BTreeMap<String, String>) -> String {
    match name {
        "gray" | "muted" | "slate" => LINE_GRAY.to_owned(),
        _ => {
            let (r, g, b, _) = rgba(name, custom);
            hex((r, g, b))
        }
    }
}

pub fn caption_fill(name: &str, custom: &BTreeMap<String, String>) -> String {
    match name {
        "gray" | "muted" | "slate" => LABEL_GRAY.to_owned(),
        _ => paint(name, custom),
    }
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
fn swatch(rgb: (u8, u8, u8), opacity: f64) -> Swatch {
    let visible = mix(page(None), rgb, opacity);
    let background = luminance(visible);
    let ink = if background > INK_THRESHOLD { (0, 0, 0) } else { (255, 255, 255) };
    // Subdue metadata only when small print still has 4.5:1 contrast.
    let soft = mix(visible, ink, 0.85);
    let foreground = luminance(soft);
    Swatch {
        fill: hex(rgb),
        opacity,
        stroke: hex(mix(rgb, (0, 0, 0), 0.25)),
        text: hex(ink),
        text_soft: hex(if contrast(foreground, background) >= 4.5 { soft } else { ink }),
    }
}

#[cfg(test)]
#[path = "../tests/theme.rs"]
mod tests;
