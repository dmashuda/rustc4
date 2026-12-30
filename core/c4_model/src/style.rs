//! How things look: the words a `style { }` takes and what each means, how
//! a box and a line are drawn, and what one `style { }` says of either.
//!
//! Each word is written here once. The model reads it with `parse`;
//! whoever offers the words to someone writing (an editor) has `NAMES`.

/// Collections recognized in LikeC4 library declarations.
pub const ICON_COLLECTIONS: &[&str] = &["aws", "azure", "bootstrap", "gcp", "md", "tech"];

/// An enum whose values are written as words: `Variant = "word"`, and
/// after `|` a shorter way of writing the same.
macro_rules! words {
    (
        $(#[$meta:meta])*
        $name:ident { $($(#[$on:meta])* $variant:ident = $word:literal $(| $short:literal)?,)* }
    ) => {
        $(#[$meta])*
        pub enum $name {
            $($(#[$on])* $variant,)*
        }

        impl $name {
            /// Each, as it is written in full.
            // Not every list of words is one somebody is offered.
            #[allow(dead_code)]
            pub const NAMES: &'static [&'static str] = &[$($word),*];

            pub fn parse(value: &str) -> Option<$name> {
                match value {
                    $($word $(| $short)? => Some($name::$variant),)*
                    _ => None,
                }
            }

            /// As it is written in full.
            pub fn name(self) -> &'static str {
                match self {
                    $($name::$variant => $word,)*
                }
            }
        }
    };
}
pub(crate) use words;

words! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    Shape {
        #[default]
        Rectangle = "rectangle",
        Person = "person",
        Browser = "browser",
        Mobile = "mobile",
        Cylinder = "cylinder",
        Storage = "storage",
        Queue = "queue",
        Component = "component",
        Document = "document",
        Bucket = "bucket",
        Agent = "agent",
    }
}

words! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    Line {
        #[default]
        Solid = "solid",
        Dashed = "dashed",
        Dotted = "dotted",
        /// Not drawn: `border none`, for a box. A relationship always has a line.
        None = "none",
    }
}

words! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    Arrow {
        #[default]
        None = "none",
        /// A filled triangle.
        Normal = "normal",
        /// A hollow triangle.
        ONormal = "onormal",
        /// Two strokes.
        Open = "open",
        /// A filled arrowhead with a notch in its back.
        Vee = "vee",
        /// A crow's foot: three lines spreading to the end.
        Crow = "crow",
        Diamond = "diamond",
        ODiamond = "odiamond",
        Dot = "dot",
        ODot = "odot",
    }
}

words! {
    /// One of five steps, for a box's `size`, `padding` and `textSize`:
    /// `small` or `sm`, and so on.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    Size {
        XSmall = "xsmall" | "xs",
        Small = "small" | "sm",
        #[default]
        Medium = "medium" | "md",
        Large = "large" | "lg",
        XLarge = "xlarge" | "xl",
    }
}

words! {
    /// Whether the box can grow to accommodate its contents.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    Sizing {
        #[default]
        Auto = "auto",
        Fixed = "fixed",
    }
}

words! {
    /// Which side of a box's words its icon is on.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    IconPosition {
        #[default]
        Left = "left",
        Right = "right",
        Top = "top",
        Bottom = "bottom",
    }
}

/// The colors there are without a specification naming any.
pub const THEME_COLORS: &[&str] =
    &["primary", "secondary", "muted", "slate", "blue", "indigo", "sky", "red", "gray", "green", "amber"];

/// Words as a choice: `a, b or c`.
pub(crate) fn one_of(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [only] => only.to_string(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}

/// How an element is drawn. A color is a theme name (`primary`, `green`...)
/// or one from `specification { color name #hex }`.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementStyle {
    pub shape: Shape,
    pub color: String,
    pub border: Line,
    /// Group fill opacity, 0 to 1. An omitted value uses the depth tint.
    pub opacity: Option<f64>,
    /// How big its box is at the least. At `XSmall` it says only its title.
    pub size: Size,
    pub sizing: Sizing,
    /// How much room its box leaves around its words.
    pub padding: Size,
    pub text_size: Size,
    /// Drawn as a stack: there are several of it.
    pub multiple: bool,
    /// An image to show with its words: an `https:` URL, or a `data:` URL
    /// holding the file the source named.
    pub icon: Option<String>,
    /// The named color for an SVG icon's currentColor paint.
    pub icon_color: Option<String>,
    /// How big the icon is; as `size`, unless it says.
    pub icon_size: Option<Size>,
    pub icon_position: IconPosition,
    /// What a legend says of it, where a style says: `style a { notation
    /// 'Deprecated' }`. Otherwise its own, or its kind's.
    pub notation: Option<String>,
}

impl ElementStyle {
    /// How big its icon is: what it says, or as big as its box.
    pub fn icon_scale(&self) -> Size {
        self.icon_size.unwrap_or(self.size)
    }
}

impl Default for ElementStyle {
    fn default() -> Self {
        ElementStyle {
            shape: Shape::Rectangle,
            color: "primary".into(),
            border: Line::Solid,
            opacity: None,
            size: Size::Medium,
            sizing: Sizing::Auto,
            padding: Size::Medium,
            text_size: Size::Medium,
            multiple: false,
            icon: None,
            icon_color: None,
            icon_size: None,
            icon_position: IconPosition::Left,
            notation: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RelationStyle {
    pub color: String,
    pub line: Line,
    pub head: Arrow,
    pub tail: Arrow,
    /// Draw this relationship separately from others with the same ends.
    pub multiple: bool,
}

impl Default for RelationStyle {
    fn default() -> Self {
        RelationStyle {
            color: "gray".into(),
            line: Line::Dashed,
            head: Arrow::Normal,
            tail: Arrow::None,
            multiple: false,
        }
    }
}

/// What one `style { }` says of a box: each thing it says, already read and
/// found to mean something, and nothing where it is silent. The model reads
/// a block into this once, where it is written and can say what is wrong
/// with it; from then on it is only laid over a style.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ElementPatch {
    pub shape: Option<Shape>,
    pub color: Option<String>,
    pub border: Option<Line>,
    pub opacity: Option<f64>,
    pub size: Option<Size>,
    pub sizing: Option<Sizing>,
    pub padding: Option<Size>,
    pub text_size: Option<Size>,
    pub multiple: Option<bool>,
    /// `Some(None)`: `icon none`, which takes an icon away.
    pub icon: Option<Option<String>>,
    pub icon_color: Option<String>,
    pub icon_size: Option<Size>,
    pub icon_position: Option<IconPosition>,
    pub notation: Option<String>,
}

impl ElementPatch {
    /// Whatever it says, over what the style had.
    pub fn apply(&self, style: &mut ElementStyle) {
        fn over<T: Clone>(said: &Option<T>, had: &mut T) {
            if let Some(value) = said {
                *had = value.clone();
            }
        }
        over(&self.shape, &mut style.shape);
        over(&self.color, &mut style.color);
        over(&self.border, &mut style.border);
        style.opacity = self.opacity.or(style.opacity);
        over(&self.size, &mut style.size);
        over(&self.sizing, &mut style.sizing);
        over(&self.padding, &mut style.padding);
        over(&self.text_size, &mut style.text_size);
        over(&self.multiple, &mut style.multiple);
        over(&self.icon, &mut style.icon);
        if self.icon_color.is_some() {
            style.icon_color.clone_from(&self.icon_color);
        }
        over(&self.icon_position, &mut style.icon_position);
        if self.icon_size.is_some() {
            style.icon_size = self.icon_size;
        }
        if self.notation.is_some() {
            style.notation = self.notation.clone();
        }
    }
}

/// What one `style { }` says of a line, as [`ElementPatch`] is of a box.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RelationPatch {
    pub color: Option<String>,
    /// Never `Line::None`: a relationship always has a line.
    pub line: Option<Line>,
    pub head: Option<Arrow>,
    pub tail: Option<Arrow>,
    pub multiple: Option<bool>,
}

impl RelationPatch {
    pub fn apply(&self, style: &mut RelationStyle) {
        if let Some(color) = &self.color {
            style.color = color.clone();
        }
        style.line = self.line.unwrap_or(style.line);
        style.head = self.head.unwrap_or(style.head);
        style.tail = self.tail.unwrap_or(style.tail);
        style.multiple = self.multiple.unwrap_or(style.multiple);
    }
}

/// A three-, six- or eight-digit hex color. Alpha is last, as in CSS.
pub fn parse_rgba(value: &str) -> Option<(u8, u8, u8, u8)> {
    let hex = value.strip_prefix('#')?;
    if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    let rgba = match hex.len() {
        3 => {
            let channel = |shift: u32| ((n >> shift) as u8 & 15) * 17;
            return Some((channel(8), channel(4), channel(0), 255));
        }
        6 => n << 8 | 0xff,
        8 => n,
        _ => return None,
    };
    let [r, g, b, a] = rgba.to_be_bytes();
    Some((r, g, b, a))
}

#[cfg(test)]
#[path = "../tests/style.rs"]
mod tests;
