//! A diagram, laid out: what every front end draws.
//!
//! Everything is decided here: where each box is, what color it is, where
//! each line of text goes and where it breaks, the curve of each line and
//! the outline of its arrowhead. A renderer draws shapes, paths and text
//! at the coordinates given, and decides nothing.
//!
//! Coordinates are pixels from the top left of the diagram.

use crate::draw::round;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// The model's shapes are the diagram's: one more is a line in
/// `c4_model/src/style.rs`, the room it keeps clear (`measure.rs`), and
/// its drawing.
pub use c4_model::Shape;

/// A shape as a diagram written out has it: by its name, `Person`.
fn shape_name<S: serde::Serializer>(shape: &Shape, to: S) -> Result<S::Ok, S::Error> {
    to.collect_str(&format_args!("{shape:?}"))
}

/// How something differs from what it was: the model's word for it.
pub use c4_model::Delta;

/// As a diagram written out has it: by its name, `Added`.
fn delta_name<S: serde::Serializer>(delta: &Delta, to: S) -> Result<S::Ok, S::Error> {
    to.collect_str(&format_args!("{delta:?}"))
}

/// That a box or a line is not as it was in the design this one is
/// compared with, and how to show so. A line is already drawn in the
/// mark's color; round a box, draw `outline` in it. Either is drawn as
/// faint as `opacity` says: what is gone is still there to see, and no
/// more.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mark {
    #[serde(serialize_with = "delta_name")]
    pub delta: Delta,
    pub color: String,
    /// How much of the thing itself shows, from 0 to 1.
    pub opacity: f64,
    /// Round a box, a little outside its own edge. A line has none.
    pub outline: Option<Outline>,
}

/// A rectangle with round corners, to draw as a line with nothing in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outline {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Of its corners.
    pub radius: f64,
    /// Dashed round what is gone.
    pub line: LineStyle,
    /// How thick the line is.
    pub thickness: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LineStyle {
    Solid,
    Dashed,
    Dotted,
    /// Not drawn at all: a box with no border. Never an edge's.
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Anchor {
    Start,
    Middle,
}

/// What a piece of text is, for a renderer that styles by meaning (a web
/// page whose labels follow its light or dark theme).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TextRole {
    Title,
    Technology,
    Description,
    GroupTitle,
    EdgeLabel,
    /// In the legend: its title, and what each sample means.
    Legend,
}

/// One line of text. `y` is its baseline; `x` its start or its middle,
/// by `anchor`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Label {
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub size: f64,
    pub bold: bool,
    pub color: String,
    /// On a transparent page, follow the viewer's text color in dark mode.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub neutral: bool,
    pub anchor: Anchor,
    pub role: TextRole,
}

/// An image to draw, whole and undistorted, in the middle of this
/// rectangle.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Icon {
    /// Where the image is: an `https:` URL to fetch, or a `data:` URL that
    /// holds it.
    pub href: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn note_text<S: serde::Serializer>(notes: &c4_model::Text, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(notes.as_str())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// The element's fully qualified name.
    pub id: String,
    pub parent: Option<String>,
    pub kind: String,
    /// The whole title, for accessibility: `labels` has it as drawn.
    pub title: String,
    /// Preserve Markdown for selection, export the original text.
    #[serde(serialize_with = "note_text", skip_serializing_if = "c4_model::Text::is_empty")]
    pub notes: c4_model::Text,
    #[serde(serialize_with = "shape_name")]
    pub shape: Shape,
    /// Drawn as a titled border around other nodes, not as a shape.
    pub group: bool,
    /// How many groups it is inside.
    pub depth: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub fill: String,
    pub stroke: String,
    pub fill_opacity: f64,
    pub border: LineStyle,
    /// For a stack (`multiple`): where the top left of each further one
    /// is. The same shape, the same size, drawn first.
    pub behind: Vec<Point>,
    /// Drawn over the shape, under the words.
    pub icon: Option<Icon>,
    pub labels: Vec<Label>,
    /// A view of this element, to open from here.
    pub navigate_to: Option<String>,
    /// Stroke and hit area of the magnifying glass, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub navigation_color: Option<String>,
    /// How it differs from the design it is compared with, if it is and
    /// it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
}

impl Node {
    /// Side of the square target around the magnifying glass.
    pub const NAVIGATION_SIZE: f64 = 24.0;

    /// Center of the magnifying glass for a closer view.
    pub fn navigation_center(&self) -> Option<Point> {
        self.navigate_to.as_ref()?;
        Some(navigation_center(self.x + self.width, self.y, self.group))
    }
}

pub(crate) fn navigation_center(right: f64, top: f64, group: bool) -> Point {
    Point { x: right - 17.0, y: top + if group { 22.0 } else { 16.0 } }
}

/// An arrowhead or other end mark.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marker {
    /// An outline to close and draw; for a circle, its center alone.
    pub points: Vec<Point>,
    /// Zero unless this is a circle.
    pub radius: f64,
    /// Filled with the line's color, or left open.
    pub filled: bool,
    /// Whether the outline's last point joins its first.
    pub closed: bool,
}

/// The exact endpoints behind a line that names a part of an instance.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeployedEnds {
    pub source: String,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub id: String,
    pub source: String,
    pub target: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deployed_ends: Vec<DeployedEnds>,
    /// A start point, then three points for each cubic Bézier segment.
    pub path: Vec<Point>,
    pub color: String,
    pub line: LineStyle,
    pub markers: Vec<Marker>,
    /// Solid background behind the relationship text, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption_fill: Option<String>,
    pub labels: Vec<Label>,
    /// The whole label, for accessibility.
    pub title: String,
    /// The description shown on selection, and any separate line or step notes.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// A view that shows more of what this line stands for, to open from
    /// here.
    pub navigate_to: Option<String>,
    /// How it differs from the design it is compared with, if it is and
    /// it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
}

/// In a sequence: the line down from a participant, which its steps
/// start and end on. Drawn behind everything else, and not something to
/// tap.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lifeline {
    /// The participant: a node's id.
    pub node: String,
    pub from: Point,
    pub to: Point,
    pub color: String,
    pub line: LineStyle,
}

/// In a sequence: a frame round the steps of a block (`opt`, `loop`,
/// `alt` and the like), with a tab at its top left that says which, and
/// a line across over each further part (an `else`, a `catch`). Drawn
/// over the lines down and under the steps, and not something to tap.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub color: String,
    /// The tab, from the frame's top left corner: its lower right corner
    /// is cut off.
    pub tab_width: f64,
    pub tab_height: f64,
    /// The lines across, each from the left side to the right.
    pub dividers: Vec<Divider>,
    /// What the tab says, and when each part happens.
    pub labels: Vec<Label>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Divider {
    pub from: Point,
    pub to: Point,
}

/// What the looks in the diagram mean: a sample of each, with the words
/// its kind's `notation` gives it. Inside the diagram's own width and
/// height, above everything else.
///
/// Draw the frame's outline (no fill), then the samples exactly as any
/// node or edge is drawn, then the text. A sample is not something to tap,
/// select or fade: its id is empty.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Legend {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The frame's outline.
    pub stroke: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// The title, then what each sample means.
    pub labels: Vec<Label>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagram {
    /// The page behind the drawing. Omitted for a transparent viewer page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    pub id: String,
    pub title: String,
    pub description: String,
    pub width: f64,
    pub height: f64,
    /// The font the text was measured for.
    pub font_family: String,
    /// Groups before what is inside them: draw in this order.
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Empty unless this is a sequence.
    pub lifelines: Vec<Lifeline>,
    /// Empty unless this is a sequence with blocks of steps.
    pub frames: Vec<Frame>,
    /// There when it was asked for and the view has something to explain.
    pub legend: Option<Legend>,
}

impl Diagram {
    /// Export the viewer's diagram on a fixed page without laying it out again.
    pub fn on_background(&self, background: String) -> Self {
        let mut diagram = self.clone();
        diagram.background = Some(background);
        crate::theme::finish(&mut diagram);
        diagram
    }

    /// Moves everything drawn so far down, and makes the diagram that
    /// much higher. A legend stays where it is: it is put over the rest.
    pub(crate) fn move_down(&mut self, by: f64) {
        let label = |l: &mut Label| l.y = round(l.y + by);
        let point = |p: &mut Point| p.y = round(p.y + by);
        for node in &mut self.nodes {
            node.y = round(node.y + by);
            node.behind.iter_mut().for_each(point);
            node.labels.iter_mut().for_each(label);
            if let Some(icon) = &mut node.icon {
                icon.y = round(icon.y + by);
            }
        }
        for edge in &mut self.edges {
            edge.path.iter_mut().for_each(point);
            edge.labels.iter_mut().for_each(label);
            for marker in &mut edge.markers {
                marker.points.iter_mut().for_each(point);
            }
        }
        for lifeline in &mut self.lifelines {
            point(&mut lifeline.from);
            point(&mut lifeline.to);
        }
        for frame in &mut self.frames {
            frame.y = round(frame.y + by);
            frame.labels.iter_mut().for_each(label);
            for divider in &mut frame.dividers {
                point(&mut divider.from);
                point(&mut divider.to);
            }
        }
        self.height += by;
    }
}

impl Edge {
    /// Stroke shared by the line and its markers.
    pub const STROKE_WIDTH: f64 = 1.75;

    /// Combined text bounds (left, top, right, bottom) for placement and rendering.
    pub fn label_bounds(&self) -> Option<[f64; 4]> {
        self.labels
            .iter()
            .map(|l| l.ink(crate::text::width(&l.text, l.size, l.bold)))
            .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
    }

    /// The point half way along the line, for something to be put on it.
    pub fn middle(&self) -> Point {
        let segments = self.path.len().saturating_sub(1) / 3;
        let Some(first) = self.path.first() else { return Point { x: 0.0, y: 0.0 } };
        if segments == 0 {
            return *first;
        }
        let at = 3 * (segments / 2);
        if segments.is_multiple_of(2) {
            // Where the two middle curves meet.
            return self.path[at];
        }
        // Half way along the middle curve.
        let [a, b, c, d] = [self.path[at], self.path[at + 1], self.path[at + 2], self.path[at + 3]];
        let half = |a: f64, b: f64, c: f64, d: f64| round((a + 3.0 * b + 3.0 * c + d) / 8.0);
        Point { x: half(a.x, b.x, c.x, d.x), y: half(a.y, b.y, c.y, d.y) }
    }
}

#[cfg(test)]
#[path = "../tests/diagram.rs"]
mod tests;
