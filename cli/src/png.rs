//! SVG to PNG, with resvg. The one place a real font is needed: text is
//! drawn with whichever of the fonts the diagram asks for the machine has.
//!
//! A large picture is drawn and written a band of rows at a time. A diagram
//! of a few hundred boxes is tens of thousands of pixels each way: all of
//! it at once is gigabytes, a band of it the same however large the diagram.
//! Nor is the PNG held: each band goes to where it is written.

use std::io::Write;

use resvg::{tiny_skia, usvg};

/// The pixels held at once, in bytes. resvg goes through the whole drawing
/// for each band, whatever of it is there: with a quarter of this a large
/// diagram takes two thirds longer to draw, with four times this no less.
const BAND_BYTES: usize = 128 << 20;

/// The most pixels across or down. Where a band begins is said in an f32,
/// which past this no longer counts in ones.
const MAX_SIDE: u32 = 1 << 24;

pub struct Renderer {
    options: usvg::Options<'static>,
}

impl Renderer {
    pub fn new() -> Renderer {
        // resvg draws a picture inside the picture, as a box's icon is, on a
        // canvas of its own as large as the one it is given, and lays all
        // of that over it: each icon costs what the whole diagram does.
        // What is set apart like this is given a canvas of its own size
        // first. Only here: the SVG that is exported says nothing of it.
        let apart = "image { isolation: isolate; }";
        let mut options = usvg::Options { style_sheet: Some(apart.into()), ..Default::default() };
        // Icons have already been embedded by the input loader. Never let
        // the SVG parser resolve another path from the working directory.
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let fonts = options.fontdb_mut();
        fonts.load_system_fonts();
        // What "sans-serif" means if none of the named fonts is installed.
        for family in ["Helvetica", "Arial", "Liberation Sans", "DejaVu Sans", "Noto Sans"] {
            let query =
                usvg::fontdb::Query { families: &[usvg::fontdb::Family::Name(family)], ..Default::default() };
            if fonts.query(&query).is_some() {
                fonts.set_sans_serif_family(family);
                break;
            }
        }
        Renderer { options }
    }

    /// Writes the picture as a PNG, as it is drawn.
    pub fn render(&self, svg: &str, scale: f32, png: &mut dyn Write) -> Result<(), String> {
        self.render_in_bands(svg, scale, BAND_BYTES, png)
    }

    /// The picture, never holding more of its pixels than `band_bytes`
    /// (or one row, if that is more).
    fn render_in_bands(
        &self,
        svg: &str,
        scale: f32,
        band_bytes: usize,
        png: &mut dyn Write,
    ) -> Result<(), String> {
        let tree =
            usvg::Tree::from_str(svg, &self.options).map_err(|e| format!("could not read the SVG: {e}"))?;
        let size = tree.size();
        let side = |length: f32| ((length * scale).ceil() as u32).max(1);
        let (w, h) = (side(size.width()), side(size.height()));
        let too_large = || format!("{w} x {h} pixels is too large for a PNG: use a lower --scale");
        if w > MAX_SIDE || h > MAX_SIDE {
            return Err(too_large());
        }
        let rows = (band_bytes / (w as usize * 4)).clamp(1, h as usize) as u32;
        let mut band = tiny_skia::Pixmap::new(w, rows).ok_or_else(too_large)?;

        let mut encoder = png::Encoder::new(png, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut file = encoder.write_header().map_err(|e| e.to_string())?;
        let mut writer = file.stream_writer().map_err(|e| e.to_string())?;
        for top in (0..h).step_by(rows as usize) {
            band.fill(tiny_skia::Color::TRANSPARENT);
            let placed = tiny_skia::Transform::from_scale(scale, scale).post_translate(0.0, -(top as f32));
            resvg::render(&tree, placed, &mut band.as_mut());
            // The last band may reach past the picture's end.
            let drawn = (h - top).min(rows) as usize * w as usize * 4;
            let pixels = &mut band.data_mut()[..drawn];
            unpremultiply(pixels);
            writer.write_all(pixels).map_err(|e| e.to_string())?;
        }
        writer.finish().map_err(|e| e.to_string())?;
        file.finish().map_err(|e| e.to_string())
    }
}

/// tiny-skia keeps each color multiplied by how solid it is, and a PNG does
/// not. As tiny-skia's own `encode_png` does it, but where the pixels are:
/// that one copies the whole picture first.
fn unpremultiply(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        // Wholly solid or wholly clear, as most of a diagram is, is the same
        // either way.
        if alpha == 0 || alpha == u8::MAX {
            continue;
        }
        let solid = f64::from(alpha) / 255.0;
        for channel in &mut pixel[..3] {
            *channel = (f64::from(*channel) / solid + 0.5) as u8;
        }
    }
}

#[cfg(test)]
#[path = "../tests/png.rs"]
mod tests;
