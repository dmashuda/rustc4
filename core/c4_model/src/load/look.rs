//! What a `style { }` says, read into a patch where it is written, and
//! what is wrong with it said there.

use crate::ast::StyleProps;
use crate::lexer::Span;
use crate::style::{
    Arrow, ElementPatch, IconPosition, Line, RelationPatch, Shape, Size, THEME_COLORS, one_of, parse_hex,
};
use crate::text::{Text, tidy_text};
use crate::view::{ElementWith, RelationWith};

use super::{Builder, tidy};

/// A color as `#rrggbb`, and whether it is solid: from `#rgb`, `#rrggbb`,
/// `#rrggbbaa`, `rgb(r,g,b)` or `rgba(r,g,b,a)` (as the parser leaves them).
pub(super) fn parse_color(value: &str) -> Option<(String, bool)> {
    if let Some(hex) = value.strip_prefix('#') {
        if hex.len() == 8 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some((format!("#{}", &hex[..6]), hex[6..].eq_ignore_ascii_case("ff")));
        }
        return parse_hex(value).map(|(r, g, b)| (format!("#{r:02x}{g:02x}{b:02x}"), true));
    }
    let inside = value.strip_prefix("rgba(").or(value.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<&str> = inside.split(',').collect();
    if !(3..=4).contains(&parts.len()) {
        return None;
    }
    let mut rgb = [0u8; 3];
    for (channel, part) in rgb.iter_mut().zip(&parts) {
        *channel = part.parse::<f64>().ok().filter(|n| (0.0..=255.0).contains(n))?.round() as u8;
    }
    let solid = match parts.get(3) {
        None => true,
        Some(a) => match a.strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok()? >= 100.0,
            None => a.parse::<f64>().ok()? >= 1.0,
        },
    };
    Some((format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]), solid))
}

/// Said where a view gives a box or a line `notes`.
const NOTES: &str =
    "Notes on a box or a line in a view are not supported yet; they are not shown. A step's notes are.";

impl Builder<'_> {
    pub(super) fn color(&mut self, value: &str, span: Span) -> Option<String> {
        if THEME_COLORS.contains(&value) || self.model.colors.contains_key(value) {
            return Some(value.to_string());
        }
        self.error(
            span,
            format!(
                "Unknown color '{value}'. Use one of {}, or define it: specification {{ color {value} #rrggbb }}.",
                THEME_COLORS.join(", ")
            ),
        );
        None
    }

    /// `border`: whether it is a box's border, which may be `none`.
    fn line(&mut self, value: &str, span: Span, border: bool) -> Option<Line> {
        match Line::parse(value) {
            Some(Line::None) if !border => {
                self.error(span, "A relationship always has a line: use solid, dashed or dotted.".into());
                None
            }
            Some(line) => Some(line),
            None => {
                let or_none = if border { ", or none" } else { "" };
                self.error(span, format!("Unknown line '{value}': use solid, dashed or dotted{or_none}."));
                None
            }
        }
    }

    /// What a box's `style { }` says. Whatever is wrong in it is reported
    /// here, where it is written, and is then not said.
    pub(super) fn element_patch(&mut self, props: &StyleProps) -> ElementPatch {
        let mut patch = ElementPatch::default();
        for (key, value, span) in &props.0 {
            self.element_prop(&mut patch, key, value, *span);
        }
        patch
    }

    /// One property of a box's style, into what its block says.
    fn element_prop(&mut self, patch: &mut ElementPatch, key: &str, value: &str, span: Span) {
        let not_a_size = |value: &str| {
            format!("'{value}' is not a size: use {} (or xs, sm, md, lg, xl).", one_of(Size::NAMES))
        };
        match key {
            "shape" => match Shape::parse(value) {
                Some(shape) => patch.shape = Some(shape),
                None => self.error(span, format!("Unknown shape '{value}': use {}.", one_of(Shape::NAMES))),
            },
            "color" => {
                if let Some(color) = self.color(value, span) {
                    patch.color = Some(color);
                }
            }
            "border" => {
                if let Some(line) = self.line(value, span, true) {
                    patch.border = Some(line);
                }
            }
            "opacity" => match value.trim_end_matches('%').parse::<f64>() {
                Ok(n) if (0.0..=100.0).contains(&n) => patch.opacity = Some(n / 100.0),
                _ => self.error(span, format!("'{value}' is not an opacity: use 0% to 100%.")),
            },
            "size" | "padding" | "textSize" | "iconSize" => match Size::parse(value) {
                Some(size) => {
                    let said = match key {
                        "size" => &mut patch.size,
                        "padding" => &mut patch.padding,
                        "textSize" => &mut patch.text_size,
                        _ => &mut patch.icon_size,
                    };
                    *said = Some(size);
                }
                None => self.error(span, not_a_size(value)),
            },
            "multiple" => match value {
                "true" => patch.multiple = Some(true),
                "false" => patch.multiple = Some(false),
                _ => self.error(span, format!("'{value}' is not true or false: write 'multiple true'.")),
            },
            "icon" => {
                if let Some(icon) = self.icon(value, span) {
                    patch.icon = Some(icon);
                }
            }
            "notation" => patch.notation = Some(tidy(value)),
            "iconPosition" => match IconPosition::parse(value) {
                Some(position) => patch.icon_position = Some(position),
                None => {
                    self.error(span, format!("'{value}' is not a side: use {}.", one_of(IconPosition::NAMES)))
                }
            },
            // Only some of the icons LikeC4 bundles take a color.
            "iconColor" => {
                if self.color(value, span).is_some() {
                    self.warn(
                        span,
                        "'iconColor' is not supported yet; an icon is drawn in its own colors.".into(),
                    );
                }
            }
            "sizing" => match value {
                "auto" => {}
                "fixed" => self
                    .warn(span, "'sizing fixed' is not supported yet; a box grows to fit its words.".into()),
                _ => self.error(span, format!("'{value}' is not a sizing: use auto or fixed.")),
            },
            _ => self.error(span, format!("Unknown style property '{key}'.")),
        }
    }

    /// The view a relationship's or a step's `navigateTo` names, noted to
    /// be checked when every view is known.
    pub(super) fn goes_to(&mut self, props: &StyleProps) -> Option<String> {
        let (_, view, span) = props.0.iter().rev().find(|(key, ..)| key == "navigateTo")?;
        self.goes_to.push((view.clone(), *span));
        Some(view.clone())
    }

    /// What a line's `style { }` says, as `element_patch` for a box's.
    pub(super) fn relation_patch(&mut self, props: &StyleProps) -> RelationPatch {
        let mut patch = RelationPatch::default();
        for (key, value, span) in &props.0 {
            self.relation_prop(&mut patch, key, value, *span);
        }
        patch
    }

    fn relation_prop(&mut self, patch: &mut RelationPatch, key: &str, value: &str, span: Span) {
        match key {
            "color" => {
                if let Some(color) = self.color(value, span) {
                    patch.color = Some(color);
                }
            }
            "line" => {
                if let Some(line) = self.line(value, span, false) {
                    patch.line = Some(line);
                }
            }
            "head" | "tail" => match Arrow::parse(value) {
                Some(arrow) if key == "head" => patch.head = Some(arrow),
                Some(arrow) => patch.tail = Some(arrow),
                None => {
                    self.error(span, format!("Unknown arrow '{value}': use {}.", one_of(Arrow::NAMES)))
                }
            },
            // Not looks: what a legend says, and see `goes_to`.
            "notation" | "navigateTo" => {}
            "multiple" => self.warn(span, "'multiple' on a relationship is not supported yet; relationships between the same two boxes are drawn as one line.".into(),
            ),
            _ => self.error(span, format!("Unknown relationship property '{key}'.")),
        }
    }

    /// What `include a with { }` says of the boxes it names, in one view:
    /// their words as written, and looks as a `style { }` has them.
    pub(super) fn element_with(&mut self, props: &StyleProps) -> Option<ElementWith> {
        if props.0.is_empty() {
            return None;
        }
        let mut with = ElementWith::default();
        for (key, value, span) in &props.0 {
            match key.as_str() {
                "title" => with.title = Some(value.clone()),
                "description" | "summary" => with.description = Some(value.clone()),
                "technology" => with.technology = Some(value.clone()),
                "notation" => with.notation = Some(value.clone()),
                "notes" => self.warn(*span, NOTES.into()),
                // Whether there is such a view is seen when it is drawn.
                "navigateTo" => with.navigate_to = Some(value.clone()),
                _ => self.element_prop(&mut with.look, key, value, *span),
            }
        }
        Some(with)
    }

    /// What `include a -> b with { }` says of the lines it draws.
    pub(super) fn relation_with(
        &mut self,
        props: &StyleProps,
        description: Option<&Text>,
    ) -> Option<RelationWith> {
        if props.0.is_empty() && description.is_none() {
            return None;
        }
        let mut with = RelationWith {
            description: description.map(|text| tidy_text(Some(text))),
            ..RelationWith::default()
        };
        for (key, value, span) in &props.0 {
            match key.as_str() {
                "title" => with.title = Some(value.trim().to_string()),
                "technology" => with.technology = Some(value.trim().to_string()),
                "notation" => with.notation = Some(value.trim().to_string()),
                "notes" => self.warn(*span, NOTES.into()),
                _ => self.relation_prop(&mut with.look, key, value, *span),
            }
        }
        with.navigate_to = self.goes_to(props);
        Some(with)
    }
}
