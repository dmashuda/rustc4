//! The architecture model and its language.
//!
//! Source files (the LikeC4 dialect: `specification`, `model`, `deployment`,
//! `views`) are
//! read into one [`Model`] by [`load`], and [`Model::compute_view`] works out
//! what a view shows. Nothing here knows how a diagram is laid out or drawn,
//! and nothing here depends on another crate.

mod ast;
mod lexer;
mod model;
mod parser;
mod view;

pub use ast::{Direction, Rank};
pub use lexer::{Lexeme, LexemeKind, lexemes};
pub use model::{
    Arrow, Diagnostic, Element, ElementStyle, IconPosition, Kind, Line, Model, Origin, Reference, Relation,
    RelationStyle, Severity, Shape, Size, Source, Target, Tree, View, Workspace, load,
};
pub use view::{ComputedView, ViewEdge, ViewFragment, ViewNode, ViewRank, ViewSection};

/// `#rrggbb` or `#rgb` as red, green and blue.
pub fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    model::parse_hex(value)
}
