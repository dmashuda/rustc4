//! How big things are: each box from its words, in the type and with the
//! room its size, padding and text size ask for, and the words beside a
//! line and on a frame.

use std::collections::BTreeMap;

use c4_model::{ComputedView, IconPosition, Shape, Size, ViewEdge, ViewNode, ViewSection};

use crate::{TextRole, graph, sequence, text};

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

const GROUP_BASELINE: f64 = 27.0;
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
const GROUP_ICON: f64 = 16.0;
const GROUP_ICON_GAP: f64 = 6.0;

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

/// A block of wrapped text in local coordinates. Adding a line advances
/// the cursor and records its baseline together, including any leading gap.
#[derive(Default)]
pub(crate) struct TextBlock {
    pub lines: Vec<Line>,
    pub w: f64,
    pub h: f64,
}

pub(crate) struct Line {
    pub text: String,
    pub role: TextRole,
    pub size: f64,
    pub baseline: f64,
    pub width: f64,
}

impl TextBlock {
    fn push(&mut self, text: String, role: TextRole, size: f64, height: f64, gap: f64) {
        if text.is_empty() {
            return;
        }
        let width = text::width(&text, size, role == TextRole::Title);
        self.w = self.w.max(width);
        self.h += gap;
        let baseline = self.h + height / 2.0 + size * 0.35;
        self.lines.push(Line { text, role, size, baseline, width });
        self.h += height;
    }
}

fn box_text(node: &ViewNode) -> TextBlock {
    let mut block = TextBlock::default();
    let scale = text_scale(node.style.text_size);
    let width = TEXT_MAX * size_scale(node.style.size) * scale;
    let wrap =
        |value: &str, size, bold, count| text::clamp_lines(text::wrap(value, width, size, bold), count);
    for line in wrap(&node.title, TITLE_SIZE * scale, true, 3) {
        block.push(line, TextRole::Title, TITLE_SIZE * scale, TITLE_LINE * scale, 0.0);
    }
    if node.style.size != Size::XSmall {
        let tech = text::fit(node.technology.trim(), width, TECH_SIZE * scale, false);
        block.push(tech, TextRole::Technology, TECH_SIZE * scale, TECH_LINE * scale, 2.0);
        for (i, line) in wrap(&node.description, DESC_SIZE * scale, false, 4).into_iter().enumerate() {
            block.push(
                line,
                TextRole::Description,
                DESC_SIZE * scale,
                DESC_LINE * scale,
                if i == 0 { 6.0 } else { 0.0 },
            );
        }
    }
    block
}

/// Space the outline reserves around its content, left, right, top and bottom.
fn insets(shape: Shape) -> [f64; 4] {
    match shape {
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
    }
}

/// The front shape, its text origin (middle, top) and its icon, all
/// relative to its top left. The graph can now place them as a unit.
pub(crate) struct Sized {
    pub w: f64,
    pub h: f64,
    pub words: TextBlock,
    pub centre: f64,
    pub top: f64,
    pub icon: Option<graph::Rect>,
}

fn size(node: &ViewNode) -> Sized {
    let look = &node.style;
    let words = box_text(node);
    let big = size_scale(look.size);
    let pad = padding_scale(look.padding);
    let [left, right, above, below] = insets(look.shape);
    let side = if look.icon.is_some() { icon_side(look.icon_scale()) } else { 0.0 };
    let beside = matches!(look.icon_position, IconPosition::Left | IconPosition::Right);
    let space = if side == 0.0 { 0.0 } else { side + ICON_GAP };
    let (cw, ch) =
        if beside { (words.w + space, words.h.max(side)) } else { (words.w.max(side), words.h + space) };
    let w = ((cw + 2.0 * PAD_X * pad).max(MIN_W * big) + left + right).ceil();
    let h = ((ch + 2.0 * PAD_Y * pad).max(MIN_H * big) + above + below).ceil();
    let (x, y) = ((w + left - right) / 2.0, (h + above - below) / 2.0);
    let mut centre = x;
    let mut top = y - words.h / 2.0;
    let icon = look.icon.as_ref().map(|_| {
        let sign = match look.icon_position {
            IconPosition::Left | IconPosition::Top => 1.0,
            IconPosition::Right | IconPosition::Bottom => -1.0,
        };
        let (mut ix, mut iy) = (x - side / 2.0, y - side / 2.0);
        if beside {
            centre += sign * space / 2.0;
            ix -= sign * (words.w + ICON_GAP) / 2.0;
        } else {
            top += sign * space / 2.0;
            iy -= sign * (words.h + ICON_GAP) / 2.0;
        }
        graph::Rect { x: ix, y: iy, w: side, h: side }
    });
    Sized { w, h, words, centre, top, icon }
}

pub(crate) enum Measured {
    Box(Sized),
    Group(Header),
}

/// A header is measured before its group has a width. Once the border
/// is known, drawing and routing use the same space for its contents.
#[derive(Clone, Copy, Default)]
pub(crate) struct Header {
    pub prefix: f64,
    pub title: f64,
    pub navigate: bool,
}

pub(crate) struct PlacedHeader {
    pub icon: graph::Rect,
    pub x: f64,
    pub baseline: f64,
    pub room: f64,
    pub band: graph::Rect,
    pub text: graph::Rect,
    pub navigation: Option<graph::Rect>,
}

impl Header {
    pub fn place(self, rect: graph::Rect) -> PlacedHeader {
        use graph::Rect;
        let inset = 16.0;
        let gap = graph::GROUP_PAD - inset;
        let right = rect.x + rect.w;
        let navigation = self.navigate.then(|| {
            let center = crate::diagram::navigation_center(right, rect.y, true);
            let side = crate::Node::NAVIGATION_SIZE;
            Rect { x: center.x - side / 2.0, y: center.y - side / 2.0, w: side, h: side }
        });
        let end = navigation.map_or(right - inset, |target| target.x - gap);
        let x = rect.x + inset + self.prefix;
        let room = (end - x).max(0.0);
        let baseline = rect.y + GROUP_BASELINE;
        let icon = Rect { x: rect.x + inset, y: baseline - 12.5, w: GROUP_ICON, h: GROUP_ICON };
        let band = Rect { w: x - rect.x + self.title.min(room) + gap, h: graph::GROUP_PAD_TITLE, ..rect };
        // Labels need the full band. Lines may use the padding above
        // the type and below its descenders, up to the port stubs.
        let top = baseline - GROUP_TITLE_SIZE - 6.0;
        let text = Rect { y: top, h: baseline + 5.0 - top, ..band };
        PlacedHeader { icon, x, baseline, room, band, text, navigation }
    }
}

pub(crate) fn measure(node: &ViewNode) -> Measured {
    if node.group {
        Measured::Group(Header {
            prefix: if node.style.icon.is_some() { GROUP_ICON + GROUP_ICON_GAP } else { 0.0 },
            title: text::width(&node.title, GROUP_TITLE_SIZE, true),
            navigate: node.navigate_to.is_some(),
        })
    } else {
        Measured::Box(size(node))
    }
}

/// What the layout is told of each node: how big a box is, with room for
/// the ones behind it if it is a stack, and how wide a group is at least.
pub(crate) fn boxes(
    view: &ComputedView,
    index: &BTreeMap<&str, usize>,
    sized: &[Measured],
) -> Vec<graph::InNode> {
    view.nodes
        .iter()
        .zip(sized)
        .map(|(node, sized)| {
            let parent = node.parent.as_deref().and_then(|p| index.get(p).copied());
            match sized {
                Measured::Box(s) => {
                    // Room for the ones behind, so nothing is laid over them.
                    let behind = if node.style.multiple { STACK } else { 0.0 };
                    graph::InNode { parent, w: s.w + behind, h: s.h + behind, header: None }
                }
                Measured::Group(header) => graph::InNode {
                    parent,
                    w: header.prefix + header.title.min(TEXT_MAX) + 2.0 * graph::GROUP_PAD,
                    h: 0.0,
                    header: Some(*header),
                },
            }
        })
        .collect()
}

/// The words beside a line, and the room they take.
pub(crate) fn edge_text(edge: &ViewEdge) -> TextBlock {
    let mut block = TextBlock::default();
    for line in text::clamp_lines(text::wrap(&edge.label, EDGE_LABEL_MAX, EDGE_LABEL_SIZE, false), 3) {
        block.push(line, TextRole::EdgeLabel, EDGE_LABEL_SIZE, EDGE_LABEL_LINE, 0.0);
    }
    if !edge.technology.trim().is_empty() {
        let tech = text::fit(&format!("[{}]", edge.technology.trim()), EDGE_LABEL_MAX, EDGE_TECH_SIZE, false);
        block.push(tech, TextRole::EdgeLabel, EDGE_TECH_SIZE, EDGE_LABEL_LINE, 0.0);
    }
    block.w = block.w.ceil();
    block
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
