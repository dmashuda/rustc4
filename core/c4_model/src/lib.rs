//! The architecture model and its language.
//!
//! Source files (the LikeC4 dialect: `specification`, `model`, `deployment`,
//! `views`) are
//! read into one [`Model`] by [`load`], and [`Model::compute_view`] works out
//! what a view shows. Nothing here knows how a diagram is laid out or drawn,
//! and nothing here depends on another crate.

mod ast;
mod lexer;
mod load;
pub mod markdown;
mod model;
mod parser;
mod style;
mod view;

pub use ast::{Direction, GlobalKind, Rank, StepWord, Variant, ViewKind};
pub use lexer::{Lexeme, LexemeKind, lexemes};
pub use load::load;
pub use markdown::Text;
pub use model::{
    Diagnostic, Element, Kind, Linked, Model, Origin, Reference, Relation, Severity, Source, Target, Tree,
    TreeKind, View, Workspace,
};
pub use style::{Arrow, ElementStyle, IconPosition, Line, RelationStyle, Shape, Size, THEME_COLORS};
pub use view::{Branch, ComputedView, FragmentKind, ViewEdge, ViewFragment, ViewNode, ViewRank, ViewSection};

/// `#rrggbb` or `#rgb` as red, green and blue.
pub fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    style::parse_hex(value)
}

/// A count with the word for what is counted: `1 view`, `3 views`.
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
