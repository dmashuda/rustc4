//! What each piece of a file is, for an editor to color it.
//!
//! A name the model resolved is colored by what it means: an element, or an
//! element kind, and marked where it is declared. Any other word is
//! colored by what it is in the language (a keyword, a property, a style
//! value) or by where it stands (the name of a view after `view`, a
//! relationship kind inside `-[ ]->`). Strings, numbers, comments and
//! operators are what the lexer says they are. Brackets and other
//! punctuation are left as they are.

use std::collections::BTreeMap;

use c4_model::{Lexeme, LexemeKind, Target, Workspace, lexemes};

/// What a token is. The order is the order of [`TokenKind::ALL`], which an
/// editor is told once and then given indexes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Keyword,
    /// `title`, `color`, `technology`: what something has.
    Property,
    /// `person`, `dashed`, `LeftRight`: a value a property or rule takes.
    Value,
    Element,
    /// An element kind, or a relationship kind.
    Kind,
    View,
    Tag,
    /// The name of a `global` style or predicate group.
    Global,
    String,
    Number,
    Comment,
    Operator,
}

impl TokenKind {
    pub const ALL: [TokenKind; 12] = [
        TokenKind::Keyword,
        TokenKind::Property,
        TokenKind::Value,
        TokenKind::Element,
        TokenKind::Kind,
        TokenKind::View,
        TokenKind::Tag,
        TokenKind::Global,
        TokenKind::String,
        TokenKind::Number,
        TokenKind::Comment,
        TokenKind::Operator,
    ];
}

/// A colored stretch of one line: from (line, col), `len` characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub line: u32,
    pub col: u32,
    pub len: u32,
    pub kind: TokenKind,
    /// Where an element, a kind, a view or a tag is defined, not used.
    pub declaration: bool,
}

pub(crate) const KEYWORDS: &[&str] = &[
    "specification",
    "model",
    "views",
    "view",
    "dynamic",
    "deployment",
    "deploymentNode",
    "instanceOf",
    "global",
    "predicate",
    "extend",
    "extends",
    "of",
    "include",
    "exclude",
    "style",
    "styleGroup",
    "predicateGroup",
    "dynamicPredicateGroup",
    "where",
    "with",
    "and",
    "or",
    "not",
    "is",
    "autoLayout",
    "includeAncestors",
    "rank",
    "parallel",
    "par",
    "opt",
    "loop",
    "alt",
    "when",
    "if",
    "else",
    "break",
    "try",
    "catch",
    "finally",
    "critical",
    "variant",
    "element",
    "relationship",
    "tag",
    "import",
    "from",
    "group",
    "this",
    "it",
    "source",
    "target",
];

pub(crate) const PROPERTIES: &[&str] = &[
    "title",
    "description",
    "summary",
    "technology",
    "notation",
    "notes",
    "metadata",
    "link",
    "icon",
    "iconPosition",
    "iconColor",
    "iconSize",
    "descriptionFile",
    "navigateTo",
    "shape",
    "color",
    "border",
    "opacity",
    "size",
    "textSize",
    "padding",
    "multiple",
    "line",
    "head",
    "tail",
    "kind",
    "sizing",
    "order",
];

pub(crate) const VALUES: &[&str] = &[
    "rectangle",
    "person",
    "browser",
    "mobile",
    "cylinder",
    "storage",
    "queue",
    "bucket",
    "document",
    "component",
    "agent",
    "solid",
    "dashed",
    "dotted",
    "none",
    "normal",
    "onormal",
    "open",
    "diamond",
    "odiamond",
    "dot",
    "odot",
    "vee",
    "crow",
    "xsmall",
    "small",
    "medium",
    "large",
    "xlarge",
    "xs",
    "sm",
    "md",
    "lg",
    "xl",
    "primary",
    "secondary",
    "muted",
    "slate",
    "blue",
    "indigo",
    "sky",
    "red",
    "gray",
    "green",
    "amber",
    "top",
    "bottom",
    "left",
    "right",
    "true",
    "false",
    "TopBottom",
    "BottomTop",
    "LeftRight",
    "RightLeft",
    "same",
    "min",
    "max",
    "sink",
    "sequence",
    "diagram",
    "ortho",
    "spline",
    "rgb",
    "rgba",
    "fixed",
];

/// Every colored stretch of `file`, in order, one line each.
pub fn tokens(ws: &Workspace, file: &str, text: &str) -> Vec<Token> {
    let model = &ws.model;
    let lines: Vec<&str> = text.lines().collect();
    let names: BTreeMap<(u32, u32), &Target> =
        ws.references.iter().filter(|r| r.file == file).map(|r| ((r.line, r.col), &r.to)).collect();
    let pieces = lexemes(text);
    // The words before each piece, comments skipped: what it follows.
    let mut before: Vec<Option<&str>> = Vec::new();
    let mut out = Vec::new();
    for (k, piece) in pieces.iter().enumerate() {
        let back = |n: usize| before.len().checked_sub(n).and_then(|i| before[i]);
        let (prev, prev2, prev3) = (back(1), back(2), back(3));
        // What comes next, comments skipped.
        let next = pieces[k + 1..].iter().find(|p| p.kind != LexemeKind::Comment).map(|p| &p.kind);
        let found: Option<(TokenKind, bool)> = match &piece.kind {
            LexemeKind::Comment => Some((TokenKind::Comment, false)),
            LexemeKind::Str | LexemeKind::Path => Some((TokenKind::String, false)),
            LexemeKind::Number => Some((TokenKind::Number, false)),
            LexemeKind::Operator => Some((TokenKind::Operator, false)),
            LexemeKind::Dot | LexemeKind::Punctuation => None,
            LexemeKind::Hash(name) => {
                let hex = matches!(name.len(), 3 | 6 | 8) && name.chars().all(|c| c.is_ascii_hexdigit());
                if hex && (prev == Some("color") || prev2 == Some("color")) {
                    Some((TokenKind::Number, false))
                } else {
                    Some((TokenKind::Tag, false))
                }
            }
            LexemeKind::Word(word) => {
                let w = word.as_str();
                if let Some(target) = names.get(&piece.start) {
                    let origin = match target {
                        Target::Element(i) => Some(&model.elements[*i].origin),
                        Target::Kind(k) => model.kinds.get(k).map(|k| &k.origin),
                        Target::Node(i) => Some(&model.deployment.elements[*i].origin),
                        Target::NodeKind(k) => model.node_kinds.get(k).map(|k| &k.origin),
                    };
                    let declared = origin.is_some_and(|o| o.file == file && (o.line, o.col) == piece.start);
                    let kind = if matches!(target, Target::Element(_) | Target::Node(_)) {
                        TokenKind::Element
                    } else {
                        TokenKind::Kind
                    };
                    Some((kind, declared))
                } else if KEYWORDS.contains(&w) {
                    Some((TokenKind::Keyword, false))
                } else if matches!(prev, Some("view") | Some("extends")) {
                    Some((TokenKind::View, prev == Some("view")))
                } else if matches!(prev, Some("styleGroup" | "predicateGroup" | "dynamicPredicateGroup")) {
                    Some((TokenKind::Global, true))
                } else if prev2 == Some("global")
                    && matches!(prev, Some("style" | "predicate" | "styleGroup"))
                {
                    Some((TokenKind::Global, false))
                } else if prev == Some("style")
                    && matches!(next, Some(LexemeKind::Word(_)) | Some(LexemeKind::Operator))
                {
                    // `style quiet element.tag = #old { }` in a `global`
                    // block: a name, then what it styles.
                    Some((TokenKind::Global, true))
                } else if (prev == Some("is") && prev2 == Some("kind"))
                    || (prev == Some("not") && prev2 == Some("is") && prev3 == Some("kind"))
                {
                    // `where kind is async`: an element or relationship kind.
                    Some((TokenKind::Kind, false))
                } else if prev == Some("relationship") {
                    Some((TokenKind::Kind, true))
                } else if prev == Some("tag") {
                    // `tag next` in a specification.
                    Some((TokenKind::Tag, true))
                } else if prev.is_some_and(|p| PROPERTIES.contains(&p) && p != "kind") {
                    // `shape person`: the value of a property, even when an
                    // element kind has the same name.
                    Some((TokenKind::Value, false))
                } else if after_arrow_open(&pieces, &lines, k)
                    || after_spaced_dot(&pieces, k)
                    || model.kinds.contains_key(w)
                    || model.node_kinds.contains_key(w)
                {
                    // `a -[async]-> b`, `a .async b`, or a kind named where
                    // a rule says which.
                    Some((TokenKind::Kind, false))
                } else if PROPERTIES.contains(&w)
                    || (k > 1
                        && pieces[k - 1].kind == LexemeKind::Dot
                        && pieces[k - 2].kind == LexemeKind::Word("metadata".into()))
                    || matches!(next, Some(LexemeKind::Str) | Some(LexemeKind::Punctuation))
                        && text_at(&lines, pieces[k].end).trim_start().starts_with(['\'', '"', '['])
                {
                    // A property of the language, or a metadata key: one
                    // named in `metadata.key`, or one with its value after it.
                    Some((TokenKind::Property, false))
                } else if VALUES.contains(&w) || model.colors.contains_key(w) || prev == Some("color") {
                    // A value of the language, or a color the specification names.
                    Some((TokenKind::Value, false))
                } else {
                    None
                }
            }
        };
        match &piece.kind {
            LexemeKind::Comment => {}
            LexemeKind::Word(w) => before.push(Some(w)),
            _ => before.push(None),
        }
        if let Some((kind, declaration)) = found {
            split(&lines, piece.start, piece.end, kind, declaration, &mut out);
        }
    }
    out
}

/// `-[kind]->`: the word after `-[`.
fn after_arrow_open(pieces: &[Lexeme], lines: &[&str], k: usize) -> bool {
    k > 0
        && pieces[k - 1].kind == LexemeKind::Operator
        && text_at(lines, pieces[k - 1].start).starts_with("-[")
}

/// `a .kind b`: the word after a dot written after a space.
fn after_spaced_dot(pieces: &[Lexeme], k: usize) -> bool {
    k > 0
        && pieces[k - 1].kind == LexemeKind::Dot
        && pieces[k - 1].spaced
        && pieces[k - 1].end == pieces[k].start
}

/// The text of a line from a position on.
fn text_at(lines: &[&str], (line, col): (u32, u32)) -> String {
    lines.get(line as usize - 1).copied().unwrap_or_default().chars().skip(col as usize - 1).collect()
}

fn line_length(lines: &[&str], line: u32) -> u32 {
    lines.get(line as usize - 1).copied().unwrap_or_default().trim_end_matches('\r').chars().count() as u32
}

/// A piece as one token per line it is on: an editor's tokens do not span
/// lines.
fn split(
    lines: &[&str],
    start: (u32, u32),
    end: (u32, u32),
    kind: TokenKind,
    declaration: bool,
    out: &mut Vec<Token>,
) {
    for line in start.0..=end.0 {
        let from = if line == start.0 { start.1 } else { 1 };
        let to = if line == end.0 { end.1 } else { line_length(lines, line) + 1 };
        if to > from {
            out.push(Token { line, col: from, len: to - from, kind, declaration });
        }
    }
}

#[cfg(test)]
#[path = "../tests/tokens.rs"]
mod tests;
