//! How big things are: each box from its words, in the type and with the
//! room its size, padding and text size ask for, and the words beside a
//! line and on a frame.

use std::collections::BTreeMap;

use c4_model::{ComputedView, IconPosition, Size, Sizing, ViewEdge, ViewNode, ViewSection};

use crate::{TextRole, graph, sequence, shape, text};

pub(crate) const TITLE_SIZE: f64 = 15.0;
pub(crate) const TITLE_LINE: f64 = 19.0;
pub(crate) const TECH_SIZE: f64 = 11.5;
pub(crate) const TECH_LINE: f64 = 15.0;
pub(crate) const DESC_SIZE: f64 = 12.5;
pub(crate) const DESC_LINE: f64 = 16.5;
pub(crate) const TEXT_MAX: f64 = 220.0;
pub(crate) const PAD_X: f64 = 18.0;
pub(crate) const PAD_Y: f64 = 16.0;
pub(crate) const MIN_W: f64 = 150.0;
pub(crate) const MIN_H: f64 = 76.0;
const FIXED_MIN_TITLE: f64 = 12.0;
const FIXED_MIN_DETAIL: f64 = 10.0;
const FIXED_LEADING: f64 = 1.25;

const GROUP_BASELINE: f64 = 27.0;
pub(crate) const GROUP_TITLE_SIZE: f64 = 14.0;
pub(crate) const EDGE_SIZE: f64 = 12.0;
pub(crate) const EDGE_LINE: f64 = 15.0;
pub(crate) const EDGE_TECH_SIZE: f64 = 11.0;
/// What a frame round a block of steps says: its size, the room on
/// either side of it, and how long it may be.
pub(crate) const FRAME_TEXT_SIZE: f64 = 11.0;
pub(crate) const FRAME_TEXT_PAD: f64 = 8.0;
pub(crate) const FRAME_TEXT_MAX: f64 = 260.0;
pub(crate) const EDGE_MAX: f64 = 150.0;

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
const GROUP_ICON_GAP: f64 = 8.0;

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

/// Baseline of a line centered in its allotted height, before rounding.
pub(crate) fn baseline(top: f64, height: f64, size: f64) -> f64 {
    top + height / 2.0 + size * 0.35
}

impl TextBlock {
    pub(crate) fn wrapped(value: &str, role: TextRole, width: f64, size: f64, height: f64) -> Self {
        let mut block = Self::default();
        for line in text::clamp_lines(text::wrap(value, width, size, role == TextRole::Title), 3) {
            block.push(line, role, size, height, 0.0);
        }
        block
    }

    /// Enlarge default type by up to 12%, spending at most half of each
    /// default inset and staying inside any fixed content area.
    fn enlarge(&mut self, width: f64, height: f64) {
        if self.w == 0.0 {
            return;
        }
        let scale = 1.12_f64
            .min(1.0 + PAD_X / self.w)
            .min(1.0 + PAD_Y / self.h)
            .min(width / self.w)
            .min(height / self.h)
            .max(1.0);
        self.w *= scale;
        self.h *= scale;
        for line in &mut self.lines {
            line.width *= scale;
            line.size *= scale;
            line.baseline *= scale;
        }
    }

    fn push(&mut self, text: String, role: TextRole, size: f64, height: f64, gap: f64) {
        if text.is_empty() {
            return;
        }
        let width = text::width(&text, size, role == TextRole::Title);
        self.w = self.w.max(width);
        self.h += gap;
        let baseline = baseline(self.h, height, size);
        self.lines.push(Line { text, role, size, baseline, width });
        self.h += height;
    }
}

fn box_text(node: &ViewNode, width: f64, scale: f64) -> TextBlock {
    let mut block =
        TextBlock::wrapped(&node.title, TextRole::Title, width, TITLE_SIZE * scale, TITLE_LINE * scale);
    if node.style.size != Size::XSmall {
        let tech = text::fit(node.technology.trim(), width, TECH_SIZE * scale, false);
        block.push(tech, TextRole::Technology, TECH_SIZE * scale, TECH_LINE * scale, 2.0);
        let size = DESC_SIZE * scale;
        let mut lines = text::wrap(&node.description, width, size, false);
        if lines.len() > 5 {
            // Grow a little only if the whole description then fits.
            let wider = text::wrap(&node.description, width * 1.1, size, false);
            lines = if wider.len() <= 5 { wider } else { text::clamp_lines(lines, 4) };
        }
        for (i, line) in lines.into_iter().enumerate() {
            block.push(line, TextRole::Description, size, DESC_LINE * scale, if i == 0 { 6.0 } else { 0.0 });
        }
    }
    block
}

/// Try the requested type first, then the smaller theme steps. At the
/// smallest step keep the title and only the secondary lines that fit.
fn fixed_text(node: &ViewNode, width: f64, height: f64) -> TextBlock {
    let mut block = TextBlock::default();
    for step in [Size::XLarge, Size::Large, Size::Medium, Size::Small, Size::XSmall] {
        let scale = text_scale(step);
        if scale > text_scale(node.style.text_size) {
            continue;
        }
        let smallest = step == Size::XSmall;
        let title = (TITLE_SIZE * scale).max(FIXED_MIN_TITLE);
        let limit = if smallest && height < 2.0 * FIXED_LEADING * title { 1 } else { 2 };
        let lines = text::wrap(&node.title, width, title, true);
        block = TextBlock::default();
        for line in text::clamp_lines(lines, limit) {
            // The ellipsis added by clamp_lines also needs to fit.
            let line = text::fit(&line, width, title, true);
            block.push(line, TextRole::Title, title, FIXED_LEADING * title, 0.0);
        }
        if node.style.size != Size::XSmall {
            for (role, value, size, gap) in [
                (TextRole::Technology, node.technology.as_str(), TECH_SIZE, 2.0),
                (TextRole::Description, node.description.as_str(), DESC_SIZE, 3.0),
            ] {
                let size = (size * scale).max(FIXED_MIN_DETAIL);
                if smallest && block.h + gap + FIXED_LEADING * size > height {
                    break;
                }
                let lines = text::wrap(value, width, size, false);
                if let Some(line) = text::clamp_lines(lines, 1).first() {
                    block.push(text::fit(line, width, size, false), role, size, FIXED_LEADING * size, gap);
                }
            }
        }
        if block.h <= height {
            break;
        }
    }
    if node.style.text_size == Size::Medium {
        block.enlarge(width, height);
    }
    block
}

/// The front shape, its text origin (middle, top) and its icon, all
/// relative to its top left. The graph can now place them as a unit.
pub(crate) struct Sized {
    pub w: f64,
    pub h: f64,
    pub stack: f64,
    pub words: TextBlock,
    pub centre: f64,
    pub side_icon: bool,
    pub top: f64,
    pub icon: Option<graph::Rect>,
}

fn size(node: &ViewNode, saved: Option<&c4_model::SavedBox>) -> Sized {
    let look = &node.style;
    let big = size_scale(look.size);
    let pad = padding_scale(look.padding);
    let [left, right, above, below] = shape::insets(look.shape);
    let stack = if look.multiple { STACK } else { 0.0 };
    let mut side = look.icon.as_ref().map(|_| icon_side(look.icon_scale()));
    // Direction from the words to the icon. On the other axis they share a centre.
    let (dx, dy) = match look.icon_position {
        IconPosition::Left => (-1.0, 0.0),
        IconPosition::Right => (1.0, 0.0),
        IconPosition::Top => (0.0, -1.0),
        IconPosition::Bottom => (0.0, 1.0),
    };
    let mut gap = ICON_GAP;
    let (cw, ch, words) = if saved.is_some() || look.sizing == Sizing::Fixed {
        // Reserve the icon first, keeping at least half the space for type.
        // Tight padding leaves more room but never changes the outline.
        let (w, h) = saved.map_or((MIN_W * big, MIN_H * big), |r| {
            ((r.width - left - right).max(32.0), (r.height - above - below).max(40.0))
        });
        let inner_w = w - 2.0 * (PAD_X * pad).min(w * 0.2);
        let inner_h = h - 2.0 * (PAD_Y * pad / 2.0).min(h * 0.2);
        let along = if dx == 0.0 { inner_h } else { inner_w };
        gap = gap.min(along * 0.1);
        // Leave space for at least one 12 px title line, even with a
        // vertical icon on the smallest box.
        let icon_limit = (along * 0.4).min(inner_h).min(along - gap - FIXED_LEADING * FIXED_MIN_TITLE);
        side = side.map(|s| s.min(icon_limit));
        let reserved = side.map_or(0.0, |s| s + gap);
        let room_w = inner_w - if dx == 0.0 { 0.0 } else { reserved };
        let room_h = inner_h - if dy == 0.0 { 0.0 } else { reserved };
        (w, h, fixed_text(node, room_w, room_h))
    } else {
        let font = text_scale(look.text_size);
        let mut words = box_text(node, TEXT_MAX * big * font, font);
        let extent = |text: f64, direction: f64| match side {
            None => text,
            Some(side) if direction == 0.0 => text.max(side),
            Some(side) => text + (side + ICON_GAP),
        };
        // Fit type against the default footprint so changing padding never
        // changes the font. Spend at most half of each inset on the words.
        let default_w = extent(words.w, dx) + 2.0 * PAD_X;
        let default_h = extent(words.h, dy) + 2.0 * PAD_Y;
        if look.text_size == Size::Medium {
            words.enlarge(default_w, default_h);
        }
        // Scale the space left around the enlarged text and icon together.
        let padded = |content: f64, default: f64| content + (default - content) * pad;
        let cw = padded(extent(words.w, dx), default_w).max(MIN_W * big);
        let ch = padded(extent(words.h, dy), default_h).max(MIN_H * big);
        (cw, ch, words)
    };
    let dimension = |n: f64| if saved.is_some() { n } else { n.ceil() };
    let w = dimension(cw + left + right);
    let h = dimension(ch + above + below);
    // Centre within the usable area after rounding the front outline.
    let (x, y) = ((w + left - right) / 2.0, (h + above - below) / 2.0);
    let shift = side.map_or(0.0, |side| (side + gap) / 2.0);
    let centre = x - dx * shift;
    let top = y - words.h / 2.0 - dy * shift;
    let icon = side.map(|side| graph::Rect {
        x: x - side / 2.0 + dx * (words.w + gap) / 2.0,
        y: y - side / 2.0 + dy * (words.h + gap) / 2.0,
        w: side,
        h: side,
    });
    Sized { w, h, stack, words, centre, top, icon, side_icon: side.is_some() && dx != 0.0 }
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
    pub size: Size,
    pub padding: Size,
    pub text_size: Size,
    pub stack: f64,
}

pub(crate) struct PlacedHeader {
    pub font: f64,
    pub icon: graph::Rect,
    pub x: f64,
    pub baseline: f64,
    pub room: f64,
    pub band: graph::Rect,
    pub text: graph::Rect,
    pub navigation: Option<graph::Rect>,
}

impl Header {
    pub fn pad(self) -> f64 {
        (graph::GROUP_PAD * size_scale(self.size) * padding_scale(self.padding)).round()
    }

    fn font(self) -> f64 {
        GROUP_TITLE_SIZE * text_scale(self.text_size)
    }

    pub fn band_height(self) -> f64 {
        let extra = (self.font() - GROUP_TITLE_SIZE) * 1.3 + (self.pad() - graph::GROUP_PAD) / 2.0;
        graph::GROUP_PAD_TITLE + extra.round()
    }

    pub fn place(self, rect: graph::Rect) -> PlacedHeader {
        use graph::Rect;
        let inset = (self.pad() * 0.75).min(18.0);
        let gap = (self.pad() - inset).min(6.0);
        let right = rect.x + rect.w - self.stack;
        let navigation = self.navigate.then(|| {
            let center = crate::diagram::navigation_center(right, rect.y, true);
            let side = crate::Node::NAVIGATION_SIZE;
            Rect { x: center.x - side / 2.0, y: center.y - side / 2.0, w: side, h: side }
        });
        let end = navigation.map_or(right - inset, |target| target.x - gap);
        let x = rect.x + inset + self.prefix;
        let room = (end - x).max(0.0);
        let font = self.font();
        let height = self.band_height();
        let baseline = rect.y
            + GROUP_BASELINE
            + (height - graph::GROUP_PAD_TITLE) / 2.0
            + (font - GROUP_TITLE_SIZE) * 0.35;
        let icon = Rect { x: rect.x + inset, y: baseline - 12.5, w: GROUP_ICON, h: GROUP_ICON };
        let band = Rect { w: x - rect.x + self.title.min(room) + gap, h: height, ..rect };
        // Labels need the full band. Lines may use the padding above
        // the type and below its descenders, up to the port stubs.
        let top = baseline - font - 6.0;
        let text = Rect { y: top, h: baseline + (font * 0.35).max(5.0) - top, ..band };
        PlacedHeader { font, icon, x, baseline, room, band, text, navigation }
    }
}

pub(crate) fn measure(node: &ViewNode, saved: Option<&c4_model::SavedBox>) -> Measured {
    if node.group {
        let mut header = Header {
            prefix: if node.style.icon.is_some() { GROUP_ICON + GROUP_ICON_GAP } else { 0.0 },
            navigate: node.navigate_to.is_some(),
            ..Header::default()
        };
        // An expanded element keeps its own box style for collapsed views.
        // A view group specifies the style of the frame itself.
        if node.frame {
            header.size = node.style.size;
            header.padding = node.style.padding;
            header.text_size = node.style.text_size;
            header.stack = if node.style.multiple { STACK } else { 0.0 };
        }
        header.title = text::width(&node.title, header.font(), true);
        Measured::Group(header)
    } else {
        Measured::Box(size(node, saved))
    }
}

/// Translate rank constraints to the same indices as the measured boxes.
pub(crate) fn ranks(view: &ComputedView, index: &BTreeMap<&str, usize>) -> Vec<graph::InRank> {
    view.ranks
        .iter()
        .map(|r| graph::InRank {
            rank: r.rank,
            nodes: r.nodes.iter().filter_map(|id| index.get(id.as_str()).copied()).collect(),
        })
        .collect()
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
                    graph::InNode { parent, w: s.w + s.stack, h: s.h + s.stack, header: None }
                }
                Measured::Group(header) => graph::InNode {
                    parent,
                    w: header.prefix + header.title.min(TEXT_MAX) + 2.0 * header.pad() + header.stack,
                    h: 0.0,
                    header: Some(*header),
                },
            }
        })
        .collect()
}

/// The words beside a line, and the room they take.
pub(crate) fn edge_text(edge: &ViewEdge) -> TextBlock {
    let mut block = TextBlock::wrapped(&edge.label, TextRole::EdgeLabel, EDGE_MAX, EDGE_SIZE, EDGE_LINE);
    if !edge.technology.trim().is_empty() {
        let tech = text::fit(&format!("[{}]", edge.technology.trim()), EDGE_MAX, EDGE_TECH_SIZE, false);
        block.push(tech, TextRole::EdgeLabel, EDGE_TECH_SIZE, EDGE_LINE, 0.0);
    }
    block.w = block.w.ceil();
    block
}

/// What one part of a frame says: its word, then when it happens.
fn part_text(section: &ViewSection) -> String {
    let words = match (section.word(), section.title.as_str()) {
        (word, "") => word.to_owned(),
        ("", title) => format!("[{title}]"),
        (word, title) => format!("{word} [{title}]"),
    };
    text::fit(&words, FRAME_TEXT_MAX, FRAME_TEXT_SIZE, false)
}

/// Keep the fitted words that determined the width. Only the first
/// section shares its line with the tab.
pub(crate) fn frames(view: &ComputedView) -> Vec<sequence::InFrame> {
    view.fragments
        .iter()
        .map(|fragment| {
            let tab = fragment.kind.name();
            let tab_width = (text::width(tab, FRAME_TEXT_SIZE, true) + 2.0 * FRAME_TEXT_PAD).ceil();
            let mut width = tab_width;
            let mut parts = Vec::new();
            for section in &fragment.sections {
                let words = part_text(section);
                let offset = if parts.is_empty() { tab_width } else { 0.0 };
                if !words.is_empty() {
                    let room = text::width(&words, FRAME_TEXT_SIZE, false).ceil() + 2.0 * FRAME_TEXT_PAD;
                    width = width.max(offset + room);
                }
                parts.push((section.first, offset, words));
            }
            sequence::InFrame {
                depth: fragment.depth,
                first: parts.first().map_or(0, |p| p.0),
                end: fragment.sections.last().map_or(0, |s| s.end),
                tab,
                tab_width,
                width,
                parts,
            }
        })
        .collect()
}
