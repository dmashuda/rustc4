//! The architecture model and its language.
//!
//! Source files (the LikeC4 dialect: `specification`, `model`, `deployment`,
//! `views`) are
//! read into one [`Model`] by [`load`], and [`Model::compute_view`] works out
//! what a view shows. Nothing here knows how a diagram is laid out or drawn,
//! and even project configurations are supplied as in-memory sources.

mod ast;
mod compare;
mod edit;
mod lexer;
mod load;
mod manual;
pub use manual::{ManualLayout, SavedBox, SavedEdge, is_snapshot};
mod model;
mod parser;
mod style;
mod text;
mod view;

pub use ast::{Direction, GlobalKind, Rank, Routing, StepWord, Variant, ViewKind};
pub use compare::{Comparison, Delta, Difference, compare};
pub use edit::{DiffAction, SourceEdit};
pub use lexer::{Lexeme, LexemeKind, lexemes};
pub use load::{CONFIG_FILES, Projects, is_config, load, tinted_svg};
pub use model::{
    Diagnostic, Diff, Element, Kind, Model, Origin, Reference, Relation, Severity, Source, Target, Tree,
    TreeKind, View, Workspace, compare_folder_names, named,
};
pub use style::{
    Arrow, ElementStyle, ICON_COLLECTIONS, IconPosition, Line, RelationStyle, Shape, Size, Sizing,
    THEME_COLORS, parse_rgba,
};
pub use text::{Linked, Text};
pub use view::{Branch, ComputedView, FragmentKind, ViewEdge, ViewFragment, ViewNode, ViewRank, ViewSection};

/// RGB channels of a hex color, ignoring any alpha channel.
pub fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    parse_rgba(value).map(|(r, g, b, _)| (r, g, b))
}

/// A count with the word for what is counted: `1 view`, `3 views`.
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
