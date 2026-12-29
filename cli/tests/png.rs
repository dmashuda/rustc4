use super::*;

/// A drawing as a PNG.
fn png(renderer: &Renderer, svg: &str, scale: f32) -> Vec<u8> {
    let mut png = Vec::new();
    renderer.render(svg, scale, &mut png).unwrap();
    png
}

/// The pixels of a PNG, four bytes each, and how many across.
fn pixels(png: &[u8]) -> (Vec<u8>, usize) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.color_type, info.bit_depth), (png::ColorType::Rgba, png::BitDepth::Eight));
    (pixels, info.width as usize)
}

fn pixel(png: &[u8], x: usize, y: usize) -> [u8; 4] {
    let (pixels, width) = pixels(png);
    pixels[(y * width + x) * 4..][..4].try_into().unwrap()
}

/// A blue square of 20, as an icon's file would be.
const ICON: &str = "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyMCAyMCI+PHJlY3Qgd2lkdGg9IjIwIiBoZWlnaHQ9IjIwIiBmaWxsPSIjMDBmIi8+PC9zdmc+";

/// A circle, a line at a slant, a box half solid, and an icon.
fn drawing() -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 200" width="60" height="200"><circle cx="30" cy="100" r="28" fill="#f00"/><path d="M3 4L57 196" fill="none" stroke="#0a0" stroke-width="3"/><rect x="5" y="150" width="30" height="30" rx="6" fill="#00f" fill-opacity="0.5"/><image href="{ICON}" x="35" y="20" width="20" height="20"/></svg>"##
    )
}

/// Upright boxes, one of them half solid and one with a border, and an
/// icon: whatever the bands, some of their edges cut each.
fn boxes() -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 200" width="60" height="200"><rect x="4" y="3" width="30" height="90" fill="#f00"/><rect x="20" y="50" width="36" height="120" fill="#00f" fill-opacity="0.5"/><rect x="8.5" y="120.5" width="20" height="70" fill="none" stroke="#0a0" stroke-width="3"/><image href="{ICON}" x="35" y="20" width="20" height="20"/></svg>"##
    )
}

#[test]
fn a_picture_in_bands_is_the_picture_in_one() {
    let renderer = Renderer::new();
    let whole = png(&renderer, &boxes(), 2.0);
    assert_eq!(&whole[..8], b"\x89PNG\r\n\x1a\n");
    let (all, width) = pixels(&whole);
    assert_eq!((width, all.len()), (120, 120 * 400 * 4));
    // 7 rows at a time, which does not divide the 400 there are; and a row
    // at a time, when not even one fits. (Of upright boxes, which are the
    // same to the last pixel: where a band cuts a slant or a curve,
    // tiny-skia smooths its edge a shade differently, as it does every
    // 8191 pixels of a large picture anyway.)
    for band_bytes in [120 * 4 * 7, 1] {
        let mut banded = Vec::new();
        renderer.render_in_bands(&boxes(), 2.0, band_bytes, &mut banded).unwrap();
        assert!(pixels(&banded).0 == all, "bands of {band_bytes} bytes");
    }
}

#[test]
fn colors_are_as_written_however_solid() {
    let png = png(&Renderer::new(), &drawing(), 1.0);
    assert_eq!(pixel(&png, 12, 100), [255, 0, 0, 255]);
    // Half solid: the blue is whole, not halved with it.
    assert_eq!(pixel(&png, 20, 172), [0, 0, 255, 128]);
    assert_eq!(pixel(&png, 58, 2), [0, 0, 0, 0]);
}

#[test]
fn an_icon_is_drawn_where_it_is_and_nowhere_else() {
    let png = png(&Renderer::new(), &drawing(), 1.0);
    assert_eq!(pixel(&png, 45, 30), [0, 0, 255, 255]);
    assert_eq!(pixel(&png, 36, 21), [0, 0, 255, 255]);
    assert_eq!(pixel(&png, 54, 39), [0, 0, 255, 255]);
    // Beside it, above it and under it: nothing.
    for (x, y) in [(33, 30), (57, 30), (45, 17), (45, 42)] {
        assert_eq!(pixel(&png, x, y)[3], 0, "at {x},{y}");
    }
}

#[test]
fn an_icon_partly_off_the_picture_is_drawn_as_far_as_it_shows() {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 30" width="30" height="30"><image href="{ICON}" x="20" y="-10" width="20" height="20"/><image href="{ICON}" x="100" y="100" width="20" height="20"/></svg>"##
    );
    let png = png(&Renderer::new(), &svg, 1.0);
    assert_eq!(pixel(&png, 25, 5), [0, 0, 255, 255]);
    assert_eq!(pixel(&png, 15, 5)[3], 0);
    assert_eq!(pixel(&png, 25, 15)[3], 0);
}

#[test]
fn a_picture_too_large_says_how_large_and_what_to_do() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="3000" height="10"/>"#;
    let renderer = Renderer::new();
    let mut written = Vec::new();
    assert_eq!(
        renderer.render(svg, 8000.0, &mut written).unwrap_err(),
        "24000000 x 80000 pixels is too large for a PNG: use a lower --scale"
    );
    assert_eq!(written, [0; 0], "not even a PNG's first bytes");
    // A scale of a millionth rounds up to one pixel, not down to none.
    assert_eq!(pixels(&png(&renderer, svg, 0.000_001)).0.len(), 4);
}

#[test]
fn alpha_and_icon_color_are_applied_once_in_the_png() {
    let ws = c4_model::load(&[
        c4_model::Source {
            name: "m.c4".into(),
            text: "specification {
            color glass rgba(255,0,0,50%) color azure #0000ff
            element service { style { shape browser; color glass; iconColor green; icon ./logo.svg } }
        }
        model { a = service 'API' }
        views { view index { include *; style a { iconColor azure } } }"
                .into(),
        },
        c4_model::Source {
            name: "logo.svg".into(),
            text: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20">
            <rect width="10" height="20" fill="currentColor"/>
            <rect x="10" width="10" height="20" fill="#00ff00"/>
        </svg>"##
                .into(),
        },
    ]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("index").unwrap();
    let diagram = c4_layout::layout(&view, &ws.model.colors);
    let svg = c4_render::svg(&diagram, &Default::default());
    let png = png(&Renderer::new(), &svg, 1.0);
    let node = &diagram.nodes[0];
    let icon = node.icon.as_ref().unwrap();
    let y = (icon.y + icon.height * 0.5) as usize;
    assert_eq!(pixel(&png, node.x as usize + 10, y), [255, 0, 0, 128]);
    assert_eq!(pixel(&png, (icon.x + icon.width * 0.25) as usize, y), [0, 0, 255, 255]);
    assert_eq!(pixel(&png, (icon.x + icon.width * 0.75) as usize, y), [0, 255, 0, 255]);
}
