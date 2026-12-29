//! A [`Diagram`] as SVG.
//!
//! The same text is an exported image and the web app's drawing: every
//! node and line is a `<g>` with its id in `data-id`, which a page can
//! listen on and an image viewer ignores. Nothing is decided here that the
//! diagram has not already decided; this only spells it in SVG.

use std::fmt::Write;

use c4_layout::shape::*;
use c4_layout::{Anchor, Diagram, Edge, Label, Legend, LineStyle, Mark, Node, Shape};

#[derive(Debug, Clone, Default)]
pub struct SvgOptions {
    /// A color to paint behind the diagram; `None` leaves it transparent.
    pub background: Option<String>,
}

fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// A number as SVG wants it: no trailing zeros.
fn n(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn dash(line: LineStyle) -> &'static str {
    match line {
        LineStyle::Solid => "",
        LineStyle::Dashed => r#" stroke-dasharray="6 4""#,
        LineStyle::Dotted => r#" stroke-dasharray="1.5 4" stroke-linecap="round""#,
        // No border: the same shape, with nothing drawn around it.
        LineStyle::Hidden => r#" stroke-dasharray="0 1""#,
    }
}

fn page_text(out: &mut String, label: &Label, gray: &str) {
    if label.color == c4_layout::theme::LABEL_GRAY {
        write_text(out, label, gray, r#" data-neutral="true""#);
    } else {
        write_text(out, label, &label.color, "");
    }
}

fn write_text(out: &mut String, label: &Label, fill: &str, neutral: &str) {
    let anchor = match label.anchor {
        Anchor::Start => "",
        Anchor::Middle => r#" text-anchor="middle""#,
    };
    let weight = if label.bold { r#" font-weight="700""# } else { "" };
    let _ = write!(
        out,
        r#"<text class="{role:?}" x="{x}" y="{y}" font-size="{size}"{weight}{anchor} fill="{fill}"{neutral}>{text}</text>"#,
        role = label.role,
        x = n(label.x),
        y = n(label.y),
        size = n(label.size),
        fill = esc(fill),
        text = esc(&label.text),
    );
}

/// Where a shape's outline goes and what it is drawn in.
#[derive(Clone, Copy)]
struct Outline<'a> {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    fill: &'a str,
    stroke: &'a str,
    /// The dashes of its border, as an attribute.
    border: &'a str,
    /// Fill, stroke and border together, as attributes.
    paint: &'a str,
}

/// The outline of a node's shape, with its top left at `x`, `y`; `behind`
/// for one of a stack that another is drawn over.
fn shape(out: &mut String, node: &Node, [x, y, w, h]: [f64; 4], behind: bool) {
    let (fill, stroke) = (esc(&node.fill), esc(&node.stroke));
    let border = dash(node.border);
    let paint = format!(r#"fill="{fill}" stroke="{stroke}" stroke-width="1.25"{border}"#);
    let at = Outline { x, y, w, h, fill: &fill, stroke: &stroke, border, paint: &paint };
    match node.shape {
        Shape::Rectangle => rectangle(out, &at),
        Shape::Person => person(out, &at),
        Shape::Browser => browser(out, &at),
        Shape::Mobile => mobile(out, &at),
        Shape::Cylinder | Shape::Storage => cylinder(out, &at),
        Shape::Component => component(out, &at),
        Shape::Document => document(out, &at),
        Shape::Bucket => bucket(out, &at),
        Shape::Agent => agent(out, &at, behind),
        Shape::Queue => queue(out, &at),
    }
}

/// A box with its corners rounded.
fn rectangle(out: &mut String, at: &Outline) {
    let Outline { x, y, w, h, paint, .. } = *at;
    let _ =
        write!(out, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="6" {paint}/>"#, n(x), n(y), n(w), n(h));
}

/// Shoulders, with a head over them.
fn person(out: &mut String, at: &Outline) {
    let Outline { x, y, w, h, paint, .. } = *at;
    // Shoulders, then a head overlapping them.
    let _ = write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="18" {paint}/><circle cx="{}" cy="{}" r="19" {paint}/>"#,
        n(x),
        n(y + SHOULDER_TOP),
        n(w),
        n(h - SHOULDER_TOP),
        n(x + w / 2.0),
        n(y + 19.75),
    );
}

/// A screen inside a rounded frame, with space for the controls.
fn screen(out: &mut String, at: &Outline, [left, right, top, bottom]: [f64; 4], outer: u8, inner: u8) {
    let Outline { x, y, w, h, fill, stroke, border, .. } = *at;
    let _ = write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{outer}" fill="{stroke}" stroke="{stroke}" stroke-width="1.25"{border}/>"#,
        n(x),
        n(y),
        n(w),
        n(h)
    );
    let _ = write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{inner}" fill="{fill}"/>"#,
        n(x + left),
        n(y + top),
        n(w - (left + right)),
        n(h - (top + bottom))
    );
}

fn browser(out: &mut String, at: &Outline) {
    screen(out, at, [4.0, 4.0, BROWSER_BAR, 4.0], 6, 3);
    let Outline { x, y, .. } = *at;
    for i in 0..3 {
        let _ = write!(
            out,
            r##"<circle cx="{}" cy="{}" r="3.5" fill="#fff" fill-opacity="0.55"/>"##,
            n(x + 13.0 + 12.0 * i as f64),
            n(y + BROWSER_BAR / 2.0)
        );
    }
}

/// A phone: a screen, and a button beside it.
fn mobile(out: &mut String, at: &Outline) {
    let Outline { x, y, w, h, fill, .. } = *at;
    let (left, right) = MOBILE_BEZELS;
    screen(out, at, [left, right, 5.0, 5.0], 10, 4);
    let _ = write!(
        out,
        r#"<circle cx="{}" cy="{}" r="5" fill="{fill}"/>"#,
        n(x + w - right / 2.0),
        n(y + h / 2.0),
    );
}

/// A drum, seen from a little above.
fn cylinder(out: &mut String, at: &Outline) {
    let Outline { x, y, w, h, stroke, paint, .. } = *at;
    let (rx, ry) = (w / 2.0, RIM_RADIUS);
    let _ = write!(
        out,
        r#"<path d="M{x0} {top}A{rx} {ry} 0 0 1 {x1} {top}V{bottom}A{rx} {ry} 0 0 1 {x0} {bottom}Z" {paint}/><path d="M{x0} {top}A{rx} {ry} 0 0 0 {x1} {top}" fill="none" stroke="{stroke}" stroke-width="1.25"/>"#,
        x0 = n(x),
        x1 = n(x + w),
        top = n(y + ry),
        bottom = n(y + h - ry),
        rx = n(rx),
        ry = n(ry),
    );
}

/// A box with two tabs across its left edge.
fn component(out: &mut String, at: &Outline) {
    let Outline { x, y, w, h, paint, .. } = *at;
    // The box, then two tabs across its left edge.
    let _ = write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="6" {paint}/>"#,
        n(x + TAB_WIDTH / 2.0),
        n(y),
        n(w - TAB_WIDTH / 2.0),
        n(h)
    );
    for i in 0..2 {
        let _ = write!(
            out,
            r#"<rect x="{}" y="{}" width="{TAB_WIDTH}" height="10" rx="2" {paint}/>"#,
            n(x),
            n(y + 14.0 + 18.0 * i as f64),
        );
    }
}

/// A page whose lower edge is a wave.
fn document(out: &mut String, at: &Outline) {
    let Outline { x, y, w, h, paint, .. } = *at;
    // A page whose lower edge is a wave.
    let _ = write!(
        out,
        r#"<path d="M{x0} {base}V{y1}Q{x0} {y0} {x1} {y0}H{x2}Q{x3} {y0} {x3} {y1}V{base}C{c1} {low} {c2} {high} {x0} {base}Z" {paint}/>"#,
        x0 = n(x),
        x1 = n(x + 6.0),
        x2 = n(x + w - 6.0),
        x3 = n(x + w),
        y0 = n(y),
        y1 = n(y + 6.0),
        base = n(y + h - WAVE_HEIGHT / 2.0),
        c1 = n(x + w * 0.75),
        c2 = n(x + w * 0.5),
        low = n(y + h + 10.0),
        high = n(y + h - (WAVE_HEIGHT + 10.0)),
    );
}

/// A drum that narrows to its base.
fn bucket(out: &mut String, at: &Outline) {
    let Outline { x, y, w, h, stroke, paint, .. } = *at;
    // A cylinder that narrows to its base.
    let (rx, ry, lean) = (w / 2.0, RIM_RADIUS, BUCKET_LEAN);
    let _ = write!(
        out,
        r#"<path d="M{x0} {top}A{rx} {ry} 0 0 1 {x1} {top}L{b1} {bottom}A{brx} {bry} 0 0 1 {b0} {bottom}Z" {paint}/><path d="M{x0} {top}A{rx} {ry} 0 0 0 {x1} {top}" fill="none" stroke="{stroke}" stroke-width="1.25"/>"#,
        x0 = n(x),
        x1 = n(x + w),
        b0 = n(x + lean),
        b1 = n(x + w - lean),
        top = n(y + ry),
        bottom = n(y + h - 8.0),
        rx = n(rx),
        ry = n(ry),
        brx = n(rx - lean),
        bry = n(8.0),
    );
}

/// A head with ears and an antenna.
fn agent(out: &mut String, at: &Outline, behind: bool) {
    let Outline { x, y, w, h, stroke, paint, .. } = *at;
    // Ears and an antenna first, so the head covers where they
    // join; one of a stack behind another is only the head.
    if !behind {
        let ear = (h - ANTENNA_HEIGHT) * 0.4;
        let _ = write!(
            out,
            r#"<g fill="{stroke}"><rect x="{}" y="{ear_y}" width="12" height="{ear_h}" rx="3"/><rect x="{}" y="{ear_y}" width="12" height="{ear_h}" rx="3"/><rect x="{}" y="{}" width="4" height="10"/><circle cx="{}" cy="{}" r="5"/></g>"#,
            n(x),
            n(x + w - 12.0),
            n(x + w / 2.0 - 2.0),
            n(y + ANTENNA_HEIGHT / 2.0),
            n(x + w / 2.0),
            n(y + 5.75),
            ear_y = n(y + ANTENNA_HEIGHT + (h - ANTENNA_HEIGHT - ear) / 2.0),
            ear_h = n(ear),
        );
    }
    let _ = write!(
        out,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="6" {paint}/>"#,
        n(x + EAR_OVERHANG),
        n(y + ANTENNA_HEIGHT),
        n(w - 2.0 * EAR_OVERHANG),
        n(h - ANTENNA_HEIGHT)
    );
}

/// A drum on its side.
fn queue(out: &mut String, at: &Outline) {
    let Outline { x, y, w, h, stroke, paint, .. } = *at;
    let (rx, ry) = (RIM_RADIUS, h / 2.0);
    let _ = write!(
        out,
        r#"<path d="M{left} {y0}H{right}A{rx} {ry} 0 0 1 {right} {y1}H{left}A{rx} {ry} 0 0 1 {left} {y0}Z" {paint}/><path d="M{right} {y0}A{rx} {ry} 0 0 0 {right} {y1}" fill="none" stroke="{stroke}" stroke-width="1.25"/>"#,
        left = n(x + rx),
        right = n(x + w - rx),
        y0 = n(y),
        y1 = n(y + h),
        rx = n(rx),
        ry = n(ry),
    );
}

/// What a `<g>` says of how its box or line differs from what it was:
/// which way, and how faint to draw it.
fn marked(out: &mut String, mark: Option<&Mark>) {
    let Some(mark) = mark else { return };
    let _ = write!(out, r#" data-delta="{}""#, format!("{:?}", mark.delta).to_lowercase());
    if mark.opacity < 1.0 {
        let _ = write!(out, r#" opacity="{}""#, n(mark.opacity));
    }
}

/// The outline round a box that differs from what it was, as the diagram
/// gives it. Not inside the box's `<g>`: it is not faint when the box is.
fn outline(out: &mut String, node: &Node) {
    let Some(mark) = &node.mark else { return };
    let Some(outline) = &mark.outline else { return };
    let _ = write!(
        out,
        r#"<rect class="mark" x="{}" y="{}" width="{}" height="{}" rx="{}" fill="none" stroke="{}" stroke-width="{}"{}/>"#,
        n(outline.x),
        n(outline.y),
        n(outline.width),
        n(outline.height),
        n(outline.radius),
        esc(&mark.color),
        n(outline.thickness),
        dash(outline.line),
    );
}

/// Give the back face of a stack a single, slightly offset silhouette.
/// Keep it inside the node so it fades with selection in the viewer.
fn faces(out: &mut String, node: &Node) {
    let rect = |x, y| [x, y, node.width, node.height];
    if node.mark.is_none() {
        let (x, y) = node.behind.last().map_or((node.x, node.y), |p| (p.x, p.y));
        out.push_str(r#"<g class="shadow" opacity="0.16" pointer-events="none">"#);
        shape(out, node, rect(x, y + 2.5), true);
        out.push_str("</g>");
    }
    for corner in &node.behind {
        shape(out, node, rect(corner.x, corner.y), true);
    }
    shape(out, node, rect(node.x, node.y), false);
}

/// The viewer can change its page color without asking for another SVG.
fn dark_ink(fill: &str, opacity: f64, background: Option<&str>) -> &'static str {
    if background.is_none() && c4_layout::theme::ink_on(fill, opacity, Some("black")) == "#fff" {
        r#" data-neutral="true""#
    } else {
        ""
    }
}

/// Composite the complete silhouette once. Overlapping parts (for example
/// the screen inside a browser) must not build up layers of the same tint.
fn painted(out: &mut String, opacity: f64, draw: impl FnOnce(&mut String)) {
    if opacity < 1.0 {
        let _ = write!(out, r#"<g class="faces" opacity="{opacity}">"#);
    }
    draw(out);
    if opacity < 1.0 {
        out.push_str("</g>");
    }
}

fn node(out: &mut String, node: &Node, gray: &str, background: Option<&str>) {
    let class = if node.group { "node group" } else { "node" };
    let _ = write!(out, r#"<g class="{class}" data-id="{}" data-kind="{}""#, esc(&node.id), esc(&node.kind));
    if let Some(view) = &node.navigate_to {
        let _ = write!(out, r#" data-view="{}""#, esc(view));
    }
    marked(out, node.mark.as_ref());
    let _ = write!(out, "><title>{}</title>", esc(&node.title));
    if node.group {
        // Only the exposed edges of a back frame should show through
        // the translucent front. Round its corners like the front rect.
        for back in &node.behind {
            let right = back.x + node.width;
            let bottom = back.y + node.height;
            let edge = format!(
                "M{} {} q8 0 8 8 V{} q0 8 -8 8 H{} q-8 0 -8 -8",
                n(right - 8.0),
                n(back.y),
                n(bottom - 8.0),
                n(back.x + 8.0),
            );
            // Tint the exposed strip even when the border is hidden.
            let _ = write!(
                out,
                r#"<path d="{edge} H{} q8 0 8 -8 Z" fill="{}" fill-opacity="{}"/><path d="{edge}" fill="none" stroke="{}" stroke-opacity="0.42" stroke-width="1.5"{}/>"#,
                n(node.x + node.width - 8.0),
                esc(&node.fill),
                node.fill_opacity,
                esc(&node.stroke),
                dash(node.border),
            );
        }
        let _ = write!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="8" fill="{}" fill-opacity="{}" stroke="{}" stroke-opacity="0.42" stroke-width="1.5"{}/>"#,
            n(node.x),
            n(node.y),
            n(node.width),
            n(node.height),
            esc(&node.fill),
            node.fill_opacity,
            esc(&node.stroke),
            dash(node.border),
        );
    } else {
        painted(out, node.fill_opacity, |out| faces(out, node));
    }
    if let Some(icon) = &node.icon {
        let _ = write!(
            out,
            r#"<image href="{}" x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="xMidYMid meet"/>"#,
            esc(&icon.href),
            n(icon.x),
            n(icon.y),
            n(icon.width),
            n(icon.height),
        );
    }
    let ink = (!node.group && node.fill_opacity < 1.0)
        .then(|| c4_layout::theme::ink_on(&node.fill, node.fill_opacity, background));
    let neutral =
        if node.group || ink.is_some() { dark_ink(&node.fill, node.fill_opacity, background) } else { "" };
    for label in &node.labels {
        let fill = if node.group {
            let preferred = if gray == c4_layout::theme::LABEL_GRAY { &label.color } else { gray };
            c4_layout::theme::group_ink(preferred, &node.fill, node.fill_opacity, background)
        } else if background.is_some() {
            ink.unwrap_or(&label.color)
        } else {
            &label.color
        };
        write_text(out, label, fill, neutral);
    }
    if let Some(center) = node.navigation_center() {
        // A magnifying glass in the corner: there is a closer view. Under
        // it, something larger to point at: the glass alone is two thin
        // strokes.
        let (cx, cy) = (center.x, center.y);
        let side = Node::NAVIGATION_SIZE;
        let color = if node.group { esc(&node.stroke) } else { ink.unwrap_or("#fff").to_string() };
        let _ = write!(
            out,
            r#"<g class="open" fill="none" stroke="{color}" stroke-opacity="0.85" stroke-width="1.6" stroke-linecap="round"><rect class="hit" x="{}" y="{}" width="{side}" height="{side}" fill="{color}" fill-opacity="0" stroke="none"/><circle cx="{}" cy="{}" r="4.5"/><path d="M{} {}l4 4"/></g>"#,
            n(cx - side / 2.0),
            n(cy - side / 2.0),
            n(cx),
            n(cy),
            n(cx + 3.4),
            n(cy + 3.4),
        );
    }
    out.push_str("</g>");
}

fn edge(out: &mut String, edge: &Edge) {
    let _ = write!(
        out,
        r#"<g class="edge" data-id="{}" data-source="{}" data-target="{}""#,
        esc(&edge.id),
        esc(&edge.source),
        esc(&edge.target),
    );
    if let Some(view) = &edge.navigate_to {
        let _ = write!(out, r#" data-view="{}""#, esc(view));
    }
    marked(out, edge.mark.as_ref());
    let _ = write!(out, "><title>{}</title>", esc(&edge.title));
    line(out, edge, true);
    out.push_str("</g>");
}

/// What the looks in the diagram mean. Its samples are the same shapes and
/// lines as the diagram's, without ids: there is nothing to tap.
fn legend(out: &mut String, legend: &Legend, gray: &str) {
    let _ = write!(
        out,
        r#"<g class="legend"><rect x="{}" y="{}" width="{}" height="{}" rx="8" fill="none" stroke="{}" stroke-opacity="0.30" stroke-width="1"/>"#,
        n(legend.x),
        n(legend.y),
        n(legend.width),
        n(legend.height),
        esc(&legend.stroke),
    );
    // Draw at twice the sample size so fixed details such as heads,
    // tabs and bezels shrink with the outline. Leave text and arrows at 1:1.
    if !legend.nodes.is_empty() {
        out.push_str(r#"<g transform="scale(0.5)">"#);
        for node in &legend.nodes {
            let rect = [node.x, node.y, node.width, node.height];
            painted(out, node.fill_opacity, |out| shape(out, node, rect.map(|v| v * 2.0), false));
        }
        out.push_str("</g>");
    }
    for edge in &legend.edges {
        line(out, edge, false);
    }
    for label in &legend.labels {
        page_text(out, label, gray);
    }
    out.push_str("</g>");
}

/// An edge's curve and end marks. `hit`: with something wide to point at.
fn line(out: &mut String, edge: &Edge, hit: bool) {
    let width = Edge::STROKE_WIDTH;
    let color = esc(&edge.color);
    if let Some(start) = edge.path.first() {
        let mut d = format!("M{} {}", n(start.x), n(start.y));
        for curve in edge.path[1..].as_chunks::<3>().0 {
            let _ = write!(
                d,
                "C{} {} {} {} {} {}",
                n(curve[0].x),
                n(curve[0].y),
                n(curve[1].x),
                n(curve[1].y),
                n(curve[2].x),
                n(curve[2].y)
            );
        }
        // A wide invisible stroke first: something to point at.
        if hit {
            let _ = write!(
                out,
                r#"<path class="hit" d="{d}" fill="none" stroke="{color}" stroke-opacity="0" stroke-width="14"/>"#
            );
        }
        let _ = write!(
            out,
            r#"<path d="{d}" fill="none" stroke="{color}" stroke-width="{width}"{}/>"#,
            dash(edge.line)
        );
    }
    for marker in &edge.markers {
        let fill = if marker.filled { color.as_str() } else { "none" };
        if marker.radius > 0.0 {
            let _ = write!(
                out,
                r#"<circle cx="{}" cy="{}" r="{}" fill="{fill}" stroke="{color}" stroke-width="{width}"/>"#,
                n(marker.points[0].x),
                n(marker.points[0].y),
                n(marker.radius)
            );
        } else {
            let points: Vec<String> =
                marker.points.iter().map(|p| format!("{},{}", n(p.x), n(p.y))).collect();
            let tag = if marker.closed { "polygon" } else { "polyline" };
            let _ = write!(
                out,
                r#"<{tag} points="{}" fill="{fill}" stroke="{color}" stroke-width="{width}" stroke-linejoin="round" stroke-linecap="round"/>"#,
                points.join(" ")
            );
        }
    }
}

fn edge_caption(out: &mut String, item: &Edge, background: Option<&str>) {
    if let (Some(fill), Some([left, top, right, bottom])) = (&item.caption_fill, item.label_bounds()) {
        let _ = write!(out, r#"<g class="edge-label" data-id="{}""#, esc(&item.id));
        marked(out, item.mark.as_ref());
        out.push('>');
        let _ = write!(
            out,
            r#"<rect class="caption" x="{}" y="{}" width="{}" height="{}" rx="4" fill="{}"/>"#,
            n(left - 3.0),
            n(top - 1.5),
            n(right - left + 6.0),
            n(bottom - top + 3.0),
            esc(fill)
        );
        let translucent = c4_layout::theme::translucent(fill);
        let ink = translucent.then(|| c4_layout::theme::ink_on(fill, 1.0, background));
        let neutral = if translucent { dark_ink(fill, 1.0, background) } else { "" };
        for label in &item.labels {
            write_text(out, label, ink.unwrap_or(&label.color), neutral);
        }
        out.push_str("</g>");
    }
}

pub fn svg(diagram: &Diagram, options: &SvgOptions) -> String {
    let mut out = String::new();
    let gray = c4_layout::theme::label_gray(options.background.as_deref());
    let (w, h) = (n(diagram.width), n(diagram.height));
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="{}" data-view="{}"><title>{}</title>"#,
        esc(&diagram.font_family),
        esc(&diagram.id),
        esc(&diagram.title),
    );
    if let Some(background) = &options.background {
        let _ = write!(out, r#"<rect width="{w}" height="{h}" fill="{}"/>"#, esc(background));
    }
    // A sequence's lines down, behind everything.
    for line in &diagram.lifelines {
        let _ = write!(
            out,
            r#"<path class="lifeline" d="M{} {}L{} {}" fill="none" stroke="{}" stroke-width="1.2"{}/>"#,
            n(line.from.x),
            n(line.from.y),
            n(line.to.x),
            n(line.to.y),
            esc(&line.color),
            dash(line.line)
        );
    }
    // The frames round blocks of its steps, over those.
    for frame in &diagram.frames {
        let (x, y, color) = (frame.x, frame.y, esc(&frame.color));
        let _ = write!(
            out,
            r#"<g class="frame"><rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="none" stroke="{color}" stroke-width="1.2"/>"#,
            n(x),
            n(y),
            n(frame.width),
            n(frame.height),
        );
        // The tab: its lower right corner cut off.
        let cut = 6.0;
        let _ = write!(
            out,
            r#"<path d="M{} {}H{}V{}L{} {}H{}Z" fill="{color}" fill-opacity="0.16" stroke="{color}" stroke-width="1.2" stroke-linejoin="round"/>"#,
            n(x),
            n(y),
            n(x + frame.tab_width),
            n(y + frame.tab_height - cut),
            n(x + frame.tab_width - cut),
            n(y + frame.tab_height),
            n(x),
        );
        for divider in &frame.dividers {
            let _ = write!(
                out,
                r#"<path d="M{} {}L{} {}" fill="none" stroke="{color}" stroke-width="1.2" stroke-dasharray="6 4"/>"#,
                n(divider.from.x),
                n(divider.from.y),
                n(divider.to.x),
                n(divider.to.y),
            );
        }
        for label in &frame.labels {
            page_text(&mut out, label, gray);
        }
        out.push_str("</g>");
    }
    // Groups at the back, then lines, then boxes, then the words on lines.
    for item in diagram.nodes.iter().filter(|x| x.group) {
        node(&mut out, item, gray, options.background.as_deref());
        outline(&mut out, item);
    }
    for item in &diagram.edges {
        edge(&mut out, item);
    }
    for item in diagram.nodes.iter().filter(|x| !x.group) {
        node(&mut out, item, gray, options.background.as_deref());
        outline(&mut out, item);
    }
    for item in &diagram.edges {
        edge_caption(&mut out, item, options.background.as_deref());
    }
    if let Some(item) = &diagram.legend {
        legend(&mut out, item, gray);
    }
    out.push_str("</svg>");
    out
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
