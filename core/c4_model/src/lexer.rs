//! Source text to tokens.

use crate::model::Severity;

/// Where something is in a source file. Lines and columns count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub file: usize,
    pub line: u32,
    pub col: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Str(String),
    /// `#name`: a tag, or a hex color.
    Hash(String),
    /// `10`, `0.5`, `10%`.
    Num(String),
    /// Something taken verbatim up to the next whitespace: a URL or a path.
    Raw(String),
    /// `->`
    Arrow,
    /// `<->`
    BiArrow,
    /// `<-`
    BackArrow,
    /// `-[`
    ArrowOpen,
    /// `]->`
    ArrowClose,
    Dot,
    Star,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Eq,
    Ne,
    Colon,
    Semi,
    Comma,
    Eof,
}

impl Tok {
    /// How a token reads in an error message.
    pub fn describe(&self) -> String {
        match self {
            Tok::Ident(s) => format!("'{s}'"),
            Tok::Str(_) => "a string".into(),
            Tok::Hash(s) => format!("'#{s}'"),
            Tok::Num(s) | Tok::Raw(s) => format!("'{s}'"),
            Tok::Arrow => "'->'".into(),
            Tok::BiArrow => "'<->'".into(),
            Tok::BackArrow => "'<-'".into(),
            Tok::ArrowOpen => "'-['".into(),
            Tok::ArrowClose => "']->'".into(),
            Tok::Dot => "'.'".into(),
            Tok::Star => "'*'".into(),
            Tok::LBrace => "'{'".into(),
            Tok::RBrace => "'}'".into(),
            Tok::LParen => "'('".into(),
            Tok::RParen => "')'".into(),
            Tok::LBracket => "'['".into(),
            Tok::RBracket => "']'".into(),
            Tok::Eq => "'='".into(),
            Tok::Ne => "'!='".into(),
            Tok::Colon => "':'".into(),
            Tok::Semi => "';'".into(),
            Tok::Comma => "','".into(),
            Tok::Eof => "the end of the file".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
    /// Just after its last character.
    pub end: Span,
    /// Whether whitespace (or a comment) came right before it.
    pub spaced: bool,
}

/// A comment, from its first character to just after its last.
pub struct Comment {
    pub span: Span,
    pub end: Span,
}

/// Something wrong with what is written, found while reading it. A warning
/// is something LikeC4 reads that is not drawn here yet: it is skipped, and
/// the rest is as it would be.
pub struct Problem {
    pub span: Span,
    pub severity: Severity,
    pub message: String,
}

impl Problem {
    pub fn error(span: Span, message: impl Into<String>) -> Problem {
        Problem { span, severity: Severity::Error, message: message.into() }
    }

    pub fn warning(span: Span, message: impl Into<String>) -> Problem {
        Problem { span, severity: Severity::Warning, message: message.into() }
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Never fails: what cannot be read is reported and skipped.
pub fn lex(file: usize, text: &str) -> (Vec<Token>, Vec<Problem>) {
    let (tokens, errors, _) = lex_with_comments(file, text);
    (tokens, errors)
}

/// The same, and where the comments are: for coloring the source.
#[expect(clippy::too_many_lines, reason = "longer than the limit when it was set: cut it into steps")]
pub fn lex_with_comments(file: usize, text: &str) -> (Vec<Token>, Vec<Problem>, Vec<Comment>) {
    let mut comments = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut errors = Vec::new();
    let (mut i, mut line, mut col) = (0usize, 1u32, 1u32);
    let mut spaced = true;

    macro_rules! advance {
        () => {{
            if chars[i] == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
            i += 1;
        }};
    }

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied().unwrap_or('\0');
        if c.is_whitespace() {
            advance!();
            spaced = true;
            continue;
        }
        if c == '/' && next == '/' {
            let start = Span { file, line, col };
            while i < chars.len() && chars[i] != '\n' {
                advance!();
            }
            comments.push(Comment { span: start, end: Span { file, line, col } });
            spaced = true;
            continue;
        }
        if c == '/' && next == '*' {
            let start = Span { file, line, col };
            advance!();
            advance!();
            let from = i;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    advance!();
                    advance!();
                    closed = true;
                    break;
                }
                advance!();
            }
            if !closed {
                errors.push(Problem::error(start, "This comment is never closed."));
            }
            comments.push(Comment { span: start, end: Span { file, line, col } });
            // How LikeC4's editor saves a view arranged by hand.
            if chars[from..i].iter().collect::<String>().contains("@likec4-generated") {
                errors.push(Problem::warning(
                    start,
                    "Manual layout is not supported yet; this view is laid out automatically.",
                ));
            }
            spaced = true;
            continue;
        }

        let span = Span { file, line, col };
        // Called once the token's characters are taken: where it ends is
        // where the lexer is.
        macro_rules! push {
            ($tok:expr) => {{
                tokens.push(Token { tok: $tok, span, end: Span { file, line, col }, spaced });
                spaced = false;
            }};
        }

        // Strings, in either quote, over as many lines as they like.
        if c == '\'' || c == '"' {
            // Three of them open a string that ends at the next three, so
            // that it can hold quotes of its own: Markdown, usually.
            let triple = chars.get(i + 1) == Some(&c) && chars.get(i + 2) == Some(&c);
            advance!();
            if triple {
                advance!();
                advance!();
            }
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let d = chars[i];
                if triple {
                    if d == c && chars.get(i + 1) == Some(&c) && chars.get(i + 2) == Some(&c) {
                        advance!();
                        advance!();
                        advance!();
                        closed = true;
                        break;
                    }
                    s.push(d);
                    advance!();
                    continue;
                }
                if d == '\\' && i + 1 < chars.len() {
                    advance!();
                    s.push(match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                    advance!();
                    continue;
                }
                advance!();
                if d == c {
                    closed = true;
                    break;
                }
                s.push(d);
            }
            if !closed {
                errors.push(Problem::error(span, "This string is never closed."));
            }
            push!(Tok::Str(s));
            continue;
        }

        // A URL (`https://...`) or a relative path (`./docs`, `../docs`), verbatim.
        let rest_starts =
            |at: usize, what: &str| what.chars().enumerate().all(|(k, w)| chars.get(at + k) == Some(&w));
        let scheme_end = {
            let mut k = i;
            while k < chars.len() && chars[k].is_ascii_alphabetic() {
                k += 1;
            }
            k
        };
        let is_url = scheme_end > i && rest_starts(scheme_end, "://");
        // `@/x.svg` is a path too: from wherever images are kept.
        let is_path = rest_starts(i, "./") || rest_starts(i, "../") || rest_starts(i, "@/");
        if is_url || is_path {
            let mut s = String::new();
            while i < chars.len() && !chars[i].is_whitespace() {
                s.push(chars[i]);
                advance!();
            }
            // `icon ./a.svg; color red`: what ends the line is not part of it.
            while s.ends_with([';', ',']) {
                s.pop();
            }
            push!(Tok::Raw(s));
            continue;
        }

        if is_ident_start(c) {
            let mut s = String::new();
            while i < chars.len() {
                let d = chars[i];
                // A hyphen belongs to the name only when the name goes on
                // after it: `api-gateway`, but not the `-` of `a->b`.
                let hyphen = d == '-' && chars.get(i + 1).is_some_and(|&e| is_ident_char(e));
                if !(is_ident_char(d) || hyphen) {
                    break;
                }
                s.push(d);
                advance!();
            }
            push!(Tok::Ident(s));
            continue;
        }

        if c.is_ascii_digit() {
            let mut s = String::new();
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '%')
            {
                s.push(chars[i]);
                advance!();
            }
            push!(Tok::Num(s));
            continue;
        }

        if c == '#' {
            advance!();
            let mut s = String::new();
            while i < chars.len() && (is_ident_char(chars[i]) || chars[i] == '-') {
                s.push(chars[i]);
                advance!();
            }
            push!(Tok::Hash(s));
            continue;
        }

        let (tok, len) = match (c, next) {
            ('-', '>') => (Tok::Arrow, 2),
            ('-', '[') => (Tok::ArrowOpen, 2),
            (']', '-') if chars.get(i + 2) == Some(&'>') => (Tok::ArrowClose, 3),
            ('<', '-') if chars.get(i + 2) == Some(&'>') => (Tok::BiArrow, 3),
            ('<', '-') => (Tok::BackArrow, 2),
            ('!', '=') => (Tok::Ne, 2),
            ('=', '=') => (Tok::Eq, 2),
            ('.', _) => (Tok::Dot, 1),
            ('*', _) => (Tok::Star, 1),
            ('{', _) => (Tok::LBrace, 1),
            ('}', _) => (Tok::RBrace, 1),
            ('(', _) => (Tok::LParen, 1),
            (')', _) => (Tok::RParen, 1),
            ('[', _) => (Tok::LBracket, 1),
            (']', _) => (Tok::RBracket, 1),
            ('=', _) => (Tok::Eq, 1),
            (':', _) => (Tok::Colon, 1),
            (';', _) => (Tok::Semi, 1),
            (',', _) => (Tok::Comma, 1),
            _ => {
                errors.push(Problem::error(span, format!("Unexpected character '{c}'.")));
                advance!();
                continue;
            }
        };
        for _ in 0..len {
            advance!();
        }
        push!(tok);
    }
    let end = Span { file, line, col };
    tokens.push(Token { tok: Tok::Eof, span: end, end, spaced: true });
    (tokens, errors, comments)
}

/// A piece of source as the lexer reads it: what an editor colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lexeme {
    /// (line, column), from 1, in characters.
    pub start: (u32, u32),
    /// Just after its last character; on a later line for a string or a
    /// comment over several.
    pub end: (u32, u32),
    pub kind: LexemeKind,
    /// Whether whitespace or a comment came right before it.
    pub spaced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LexemeKind {
    /// A name or a keyword: which, only what is around it says.
    Word(String),
    Str,
    Number,
    /// A URL or a path, written without quotes.
    Path,
    /// `#name`: a tag, or a hex color.
    Hash(String),
    /// `->`, `<->`, `<-`, `-[`, `]->`, `=`, `!=`, `*`
    Operator,
    Dot,
    /// Brackets, `:`, `;`, `,`
    Punctuation,
    Comment,
}

/// Every token and comment of `text`, in order.
pub fn lexemes(text: &str) -> Vec<Lexeme> {
    let (tokens, _, comments) = lex_with_comments(0, text);
    let at = |s: Span| (s.line, s.col);
    let mut out: Vec<Lexeme> = tokens
        .into_iter()
        .filter(|t| t.tok != Tok::Eof)
        .map(|t| Lexeme {
            start: at(t.span),
            end: at(t.end),
            spaced: t.spaced,
            kind: match t.tok {
                Tok::Ident(s) => LexemeKind::Word(s),
                Tok::Str(_) => LexemeKind::Str,
                Tok::Num(_) => LexemeKind::Number,
                Tok::Raw(_) => LexemeKind::Path,
                Tok::Hash(s) => LexemeKind::Hash(s),
                Tok::Arrow
                | Tok::BiArrow
                | Tok::BackArrow
                | Tok::ArrowOpen
                | Tok::ArrowClose
                | Tok::Eq
                | Tok::Ne
                | Tok::Star => LexemeKind::Operator,
                Tok::Dot => LexemeKind::Dot,
                _ => LexemeKind::Punctuation,
            },
        })
        .collect();
    out.extend(comments.into_iter().map(|c| Lexeme {
        start: at(c.span),
        end: at(c.end),
        kind: LexemeKind::Comment,
        spaced: true,
    }));
    out.sort_by_key(|l| l.start);
    out
}

#[cfg(test)]
#[path = "../tests/lexer.rs"]
mod tests;
