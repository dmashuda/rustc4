//! How big things are: each box from its words, in the type and with the
//! room its size, padding and text size ask for, and the words beside a
//! line and on a frame.

use std::collections::BTreeMap;

use c4_model::{ComputedView, IconPosition, Shape, Size, ViewEdge, ViewNode, ViewSection};

use crate::{graph, sequence, text};

pub(crate) const TITLE_SIZE: f64 = 15.0;
pub(crate) const TITLE_LINE: f64 = 19.0;
pub(crate) const TECH_SIZE: f64 = 11.0;
pub(crate) const TECH_LINE: f64 = 15.0;
pub(crate) const DESC_SIZE: f64 = 12.5;
pub(crate) const DESC_LINE: f64 = 16.5;
pub(crate) const TEXT_MAX: f64 = 220.0;
pub(crate) const PAD_X: f64 = 18.0;
pub(crate) const PAD_Y: f64 = 16.0;
pub(crate) const MIN_W: f64 = 150.0;
pub(crate) const MIN_H: f64 = 76.0;

pub(crate) const GROUP_TITLE_SIZE: f64 = 13.0;
pub(crate) const EDGE_LABEL_SIZE: f64 = 12.0;
pub(crate) const EDGE_LABEL_LINE: f64 = 15.0;
pub(crate) const EDGE_TECH_SIZE: f64 = 10.5;
/// What a frame round a block of steps says: its size, the room on
/// either side of it, and how long it may be.
pub(crate) const FRAME_TEXT_SIZE: f64 = 11.0;
pub(crate) const FRAME_TEXT_PAD: f64 = 8.0;
pub(crate) const FRAME_TEXT_MAX: f64 = 260.0;
pub(crate) const EDGE_LABEL_MAX: f64 = 150.0;

/// How far behind and to the side each further one of a stack shows.
pub(crate) const STACK: f64 = 8.0;

/// What `size` multiplies a box's least width and height by, `padding` the
/// room around its words, and `textSize` its type.
pub(crate) fn size_scale(size: Size) -> f64 {
    match size {
        Size::XSmall => 0.6,
        Size::Small => 0.8,
        Size::Medium => 1.0,
        Size::Large => 1.3,
        Size::XLarge => 1.6,
    }
}

pub(crate) fn padding_scale(size: Size) -> f64 {
    match size {
        Size::XSmall => 0.5,
        Size::Small => 0.75,
        Size::Medium => 1.0,
        Size::Large => 1.5,
        Size::XLarge => 2.0,
    }
}

pub(crate) fn text_scale(size: Size) -> f64 {
    match size {
        Size::XSmall => 0.75,
        Size::Small => 0.875,
        Size::Medium => 1.0,
        Size::Large => 1.2,
        Size::XLarge => 1.45,
    }
}

/// Between an icon and the words it is with.
pub(crate) const ICON_GAP: f64 = 12.0;
/// Before a group's title: the icon's side, and the gap after it.
pub(crate) const GROUP_ICON: f64 = 16.0;
pub(crate) const GROUP_ICON_GAP: f64 = 6.0;

/// The side of the square an icon is drawn in.
pub(crate) fn icon_side(size: Size) -> f64 {
    match size {
        Size::XSmall => 20.0,
        Size::Small => 28.0,
        Size::Medium => 36.0,
        Size::Large => 48.0,
        Size::XLarge => 64.0,
    }
}

/// A box's text, wrapped, and the size the box needs for it.
pub(crate) struct Sized {
    /// Of the shape itself: a stack takes `STACK` more each way.
    pub(crate) w: f64,
    pub(crate) h: f64,
    /// What its type is multiplied by.
    pub(crate) scale: f64,
    pub(crate) title: Vec<String>,
    pub(crate) technology: String,
    pub(crate) description: Vec<String>,
    pub(crate) text_w: f64,
    pub(crate) text_h: f64,
    /// The side of its icon's square, or zero.
    pub(crate) icon: f64,
    /// Its words and icon together.
    pub(crate) content_w: f64,
    pub(crate) content_h: f64,
    /// Parts of the shape text keeps out of: left, right, top, bottom.
    pub(crate) inset: [f64; 4],
}

pub(crate) fn size(node: &ViewNode) -> Sized {
    let look = &node.style;
    let (big, pad, scale) = (size_scale(look.size), padding_scale(look.padding), text_scale(look.text_size));
    // A bigger box, or bigger type, has longer lines before they break.
    let text_max = TEXT_MAX * big * scale;
    let title = text::clamp_lines(text::wrap(&node.title, text_max, TITLE_SIZE * scale, true), 3);
    // The smallest says only what it is called.
    let terse = look.size == Size::XSmall;
    let technology = match terse {
        true => String::new(),
        false => text::fit(node.technology.trim(), text_max, TECH_SIZE * scale, false),
    };
    let description = match terse {
        true => Vec::new(),
        false => text::clamp_lines(text::wrap(&node.description, text_max, DESC_SIZE * scale, false), 4),
    };
    let mut text_h = title.len() as f64 * TITLE_LINE * scale;
    if !technology.is_empty() {
        text_h += 2.0 + TECH_LINE * scale;
    }
    if !description.is_empty() {
        text_h += 6.0 + description.len() as f64 * DESC_LINE * scale;
    }
    let mut text_w: f64 = 0.0;
    for line in &title {
        text_w = text_w.max(text::width(line, TITLE_SIZE * scale, true));
    }
    text_w = text_w.max(text::width(&technology, TECH_SIZE * scale, false));
    for line in &description {
        text_w = text_w.max(text::width(line, DESC_SIZE * scale, false));
    }
    let inset = match look.shape {
        Shape::Rectangle => [0.0, 0.0, 0.0, 0.0],
        // A head above the shoulders.
        Shape::Person => [0.0, 0.0, 34.0, 0.0],
        // The bar with its three dots.
        Shape::Browser => [0.0, 0.0, 22.0, 0.0],
        // The bezel, with the home button's side wider.
        Shape::Mobile => [12.0, 22.0, 0.0, 0.0],
        // The lid, and the curve of the base.
        Shape::Cylinder | Shape::Storage => [0.0, 0.0, 20.0, 6.0],
        // A cylinder on its side.
        Shape::Queue => [6.0, 22.0, 0.0, 0.0],
        // The two tabs on its left side, half out of it.
        Shape::Component => [24.0, 0.0, 0.0, 0.0],
        // The wave of its torn edge.
        Shape::Document => [0.0, 0.0, 0.0, 14.0],
        // The lid, and sides that lean in to a narrower base.
        Shape::Bucket => [14.0, 14.0, 20.0, 6.0],
        // An ear on each side and an antenna above.
        Shape::Agent => [10.0, 10.0, 16.0, 0.0],
    };
    let icon = if look.icon.is_some() { icon_side(look.icon_scale()) } else { 0.0 };
    let (content_w, content_h) = match look.icon_position {
        _ if icon == 0.0 => (text_w, text_h),
        IconPosition::Left | IconPosition::Right => (icon + ICON_GAP + text_w, text_h.max(icon)),
        IconPosition::Top | IconPosition::Bottom => (text_w.max(icon), icon + ICON_GAP + text_h),
    };
    let w = (content_w + 2.0 * PAD_X * pad).max(MIN_W * big) + inset[0] + inset[1];
    let h = (content_h + 2.0 * PAD_Y * pad).max(MIN_H * big) + inset[2] + inset[3];
    Sized {
        w: w.ceil(),
        h: h.ceil(),
        scale,
        title,
        technology,
        description,
        text_w,
        text_h,
        icon,
        content_w,
        content_h,
        inset,
    }
}

/// What the layout is told of each node: how big a box is, with room for
/// the ones behind it if it is a stack, and how wide a group is at least.
pub(crate) fn boxes(
    view: &ComputedView,
    index: &BTreeMap<&str, usize>,
    sized: &[Option<Sized>],
) -> Vec<graph::InNode> {
    view.nodes
        .iter()
        .zip(sized)
        .map(|(node, sized)| {
            let parent = node.parent.as_deref().and_then(|p| index.get(p).copied());
            match sized {
                Some(s) => {
                    // Room for the ones behind, so nothing is laid over them.
                    let behind = if node.style.multiple { STACK } else { 0.0 };
                    graph::InNode { parent, group: false, w: s.w + behind, h: s.h + behind, title: 0.0 }
                }
                None => {
                    // Room for at least the start of the title; all of it
                    // is drawn where there is room.
                    let title = text::width(&node.title, GROUP_TITLE_SIZE, true);
                    let icon = if node.style.icon.is_some() { GROUP_ICON + GROUP_ICON_GAP } else { 0.0 };
                    graph::InNode {
                        parent,
                        group: true,
                        w: icon + title.min(TEXT_MAX) + 2.0 * graph::GROUP_PAD,
                        h: 0.0,
                        title: icon + title + 2.0 * graph::GROUP_PAD,
                    }
                }
            }
        })
        .collect()
}

/// The words beside a line, and the room they take.
pub(crate) struct EdgeText {
    pub(crate) lines: Vec<String>,
    pub(crate) technology: String,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

pub(crate) fn edge_text(edge: &ViewEdge) -> EdgeText {
    let lines = text::clamp_lines(text::wrap(&edge.label, EDGE_LABEL_MAX, EDGE_LABEL_SIZE, false), 3);
    let technology = if edge.technology.trim().is_empty() {
        String::new()
    } else {
        text::fit(&format!("[{}]", edge.technology.trim()), EDGE_LABEL_MAX, EDGE_TECH_SIZE, false)
    };
    let mut w: f64 = text::width(&technology, EDGE_TECH_SIZE, false);
    for line in &lines {
        w = w.max(text::width(line, EDGE_LABEL_SIZE, false));
    }
    let h = (lines.len() + usize::from(!technology.is_empty())) as f64 * EDGE_LABEL_LINE;
    EdgeText { lines, technology, w: w.ceil(), h }
}

/// What one part of a frame says: its word, then when it happens.
pub(crate) fn part_text(section: &ViewSection) -> String {
    let when = if section.title.is_empty() { String::new() } else { format!("[{}]", section.title) };
    let words = [section.word(), when.as_str()]
        .iter()
        .filter(|w| !w.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    text::fit(&words, FRAME_TEXT_MAX, FRAME_TEXT_SIZE, false)
}

/// How wide the tab that says a frame's kind is.
pub(crate) fn tab_width(kind: &str) -> f64 {
    (text::width(kind, FRAME_TEXT_SIZE, true) + 2.0 * FRAME_TEXT_PAD).ceil()
}

/// The room a part's words take in a frame's head.
fn part_room(words: &str) -> f64 {
    match words {
        "" => 0.0,
        _ => text::width(words, FRAME_TEXT_SIZE, false).ceil() + 2.0 * FRAME_TEXT_PAD,
    }
}

/// What the layout of a sequence is told of each block of steps.
pub(crate) fn frames(view: &ComputedView) -> Vec<sequence::InFrame> {
    view.fragments
        .iter()
        .map(|fragment| {
            let sections = &fragment.sections;
            sequence::InFrame {
                depth: fragment.depth,
                first: sections.first().map_or(0, |s| s.first),
                end: sections.last().map_or(0, |s| s.end),
                head_w: tab_width(fragment.kind.name()) + part_room(&part_text(&sections[0])),
                parts: sections[1..].iter().map(|s| (s.first, part_room(&part_text(s)))).collect(),
            }
        })
        .collect()
}
