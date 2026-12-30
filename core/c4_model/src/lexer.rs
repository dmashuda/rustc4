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
    /// A string in three quotes: Markdown.
    pub markdown: bool,
    /// A string with a `\/` in it, as it is with that kept: in a view's
    /// title a slash that does not separate folders, as LikeC4 has it.
    /// `None` for any other token.
    pub slashes_kept: Option<String>,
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
pub fn lex_with_comments(file: usize, text: &str) -> (Vec<Token>, Vec<Problem>, Vec<Comment>) {
    let mut lexer = Lexer {
        file,
        chars: text.chars().collect(),
        i: 0,
        line: 1,
        col: 1,
        spaced: true,
        markdown: false,
        slashes_kept: None,
        tokens: Vec::new(),
        errors: Vec::new(),
        comments: Vec::new(),
    };
    while lexer.i < lexer.chars.len() {
        lexer.token();
    }
    let end = lexer.here();
    let eof = Token { tok: Tok::Eof, span: end, end, spaced: true, markdown: false, slashes_kept: None };
    lexer.tokens.push(eof);
    (lexer.tokens, lexer.errors, lexer.comments)
}

/// A string in three quotes with its escapes read, as LikeC4 reads a
/// view's title there: `\/` a slash between folders, `\\/` one in a name.
pub(crate) fn unescaped(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next().map(escaped)),
            c => out.push(c),
        }
    }
    out
}

/// What a character after a `\` in a string stands for, as LikeC4 reads it.
fn escaped(c: char) -> char {
    match c {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'b' => '\u{8}',
        'f' => '\u{c}',
        'v' => '\u{b}',
        '0' => '\0',
        other => other,
    }
}

/// The text, how far into it the reading is, and what was read so far.
struct Lexer {
    file: usize,
    chars: Vec<char>,
    i: usize,
    line: u32,
    col: u32,
    /// Whether whitespace or a comment came right before here.
    spaced: bool,
    /// Whether the string just read was in three quotes.
    markdown: bool,
    /// The string just read with its `\/` kept, if it had one.
    slashes_kept: Option<String>,
    tokens: Vec<Token>,
    errors: Vec<Problem>,
    comments: Vec<Comment>,
}

impl Lexer {
    fn here(&self) -> Span {
        Span { file: self.file, line: self.line, col: self.col }
    }

    /// The character `ahead` of here, if the text goes on that far.
    fn at(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.i + ahead).copied()
    }

    fn more(&self) -> bool {
        self.i < self.chars.len()
    }

    /// Whether `what` is written `ahead` of here.
    fn starts(&self, ahead: usize, what: &str) -> bool {
        what.chars().enumerate().all(|(k, w)| self.at(ahead + k) == Some(w))
    }

    fn advance(&mut self) {
        if self.chars[self.i] == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        self.i += 1;
    }

    /// Takes characters for as long as `wanted` says, and gives them.
    fn take_while(&mut self, mut wanted: impl FnMut(&Lexer) -> bool) -> String {
        let mut s = String::new();
        while self.more() && wanted(self) {
            s.push(self.chars[self.i]);
            self.advance();
        }
        s
    }

    /// Called once the token's characters are taken: where it ends is
    /// where the lexer is.
    fn push(&mut self, tok: Tok, span: Span) {
        let markdown = std::mem::take(&mut self.markdown);
        let slashes_kept = self.slashes_kept.take();
        self.tokens.push(Token { tok, span, end: self.here(), spaced: self.spaced, markdown, slashes_kept });
        self.spaced = false;
    }

    fn icon_suffix(&self) -> bool {
        matches!(self.tokens.as_slice(), [.., group, colon]
            if !self.spaced && !colon.spaced && colon.tok == Tok::Colon
                && matches!(&group.tok, Tok::Ident(s) if crate::ICON_COLLECTIONS.contains(&s.as_str())))
    }

    /// Reads what is here: whitespace, a comment or one token.
    fn token(&mut self) {
        let c = self.chars[self.i];
        let next = self.at(1).unwrap_or('\0');
        if c.is_whitespace() {
            self.advance();
            self.spaced = true;
            return;
        }
        if c == '/' && next == '/' {
            let start = self.here();
            self.take_while(|l| l.chars[l.i] != '\n');
            self.comments.push(Comment { span: start, end: self.here() });
            self.spaced = true;
            return;
        }
        if c == '/' && next == '*' {
            self.block_comment();
            return;
        }
        let span = self.here();
        if c == '\'' || c == '"' {
            let tok = self.string(c, span);
            self.push(tok, span);
        } else if self.is_raw() {
            // Keep URL templates such as /users/{id}, leaving a closing
            // brace for the surrounding block when it has no match here.
            let mut depth = 0usize;
            let mut s = self.take_while(|l| {
                match l.chars[l.i] {
                    '{' => depth += 1,
                    '}' if depth == 0 => return false,
                    '}' => depth -= 1,
                    c => return !c.is_whitespace(),
                }
                true
            });
            // `icon ./a.svg; color red`: what ends the line is not part of it.
            while s.ends_with([';', ',']) {
                s.pop();
            }
            self.push(Tok::Raw(s), span);
        } else if (c.is_ascii_digit() || c == '-') && self.icon_suffix() {
            // A library icon can start with a digit, as in md:10k-fill.
            let name = self.take_while(|l| {
                let d = l.chars[l.i];
                d.is_ascii_alphanumeric() || matches!(d, '-' | '_')
            });
            self.push(Tok::Ident(name), span);
        } else if is_ident_start(c) {
            // Hyphens can end a name. Leave an adjacent arrow for symbol().
            let s = self.take_while(|l| {
                let d = l.chars[l.i];
                is_ident_char(d) || (d == '-' && !matches!(l.at(1), Some('>' | '[')))
            });
            self.push(Tok::Ident(s), span);
        } else if c.is_ascii_digit() {
            let s = self.take_while(|l| {
                let d = l.chars[l.i];
                d.is_ascii_alphanumeric() || d == '.' || d == '%'
            });
            self.push(Tok::Num(s), span);
        } else if c == '#' {
            self.advance();
            let s = self.take_while(|l| is_ident_char(l.chars[l.i]) || l.chars[l.i] == '-');
            self.push(Tok::Hash(s), span);
        } else {
            self.symbol(c, next, span);
        }
    }

    /// `/* ... */`, over as many lines as it likes.
    fn block_comment(&mut self) {
        let start = self.here();
        self.advance();
        self.advance();
        let from = self.i;
        let mut closed = false;
        while self.more() {
            if self.starts(0, "*/") {
                self.advance();
                self.advance();
                closed = true;
                break;
            }
            self.advance();
        }
        if !closed {
            self.errors.push(Problem::error(start, "This comment is never closed."));
        }
        self.comments.push(Comment { span: start, end: self.here() });
        // How LikeC4's editor saves a view arranged by hand.
        if self.chars[from..self.i].iter().collect::<String>().contains("@likec4-generated") {
            self.errors.push(Problem::warning(
                start,
                "Manual layout is not supported yet; this view is laid out automatically.",
            ));
        }
        self.spaced = true;
    }

    /// A string, in either quote, over as many lines as it likes.
    fn string(&mut self, quote: char, span: Span) -> Tok {
        // Three of them open a string that ends at the next three, so
        // that it can hold quotes of its own: Markdown, usually.
        let three: String = [quote; 3].iter().collect();
        let triple = self.starts(0, &three);
        self.advance();
        if triple {
            self.advance();
            self.advance();
        }
        let mut s = String::new();
        // The same with a `\/` kept as it is, once there is one.
        let mut kept: Option<String> = None;
        let mut closed = false;
        while self.more() {
            let d = self.chars[self.i];
            if triple {
                if self.starts(0, &three) {
                    self.advance();
                    self.advance();
                    self.advance();
                    closed = true;
                    break;
                }
                s.push(d);
                self.advance();
                continue;
            }
            if d == '\\' && self.i + 1 < self.chars.len() {
                self.advance();
                let e = escaped(self.chars[self.i]);
                if e == '/' {
                    kept.get_or_insert_with(|| s.clone()).push('\\');
                }
                s.push(e);
                kept.iter_mut().for_each(|k| k.push(e));
                self.advance();
                continue;
            }
            self.advance();
            if d == quote {
                closed = true;
                break;
            }
            s.push(d);
            kept.iter_mut().for_each(|k| k.push(d));
        }
        if !closed {
            self.errors.push(Problem::error(span, "This string is never closed."));
        }
        self.markdown = triple;
        self.slashes_kept = kept;
        Tok::Str(s)
    }

    /// A URL or path, including a root-relative link. Comments have
    /// already been read before a leading slash reaches here.
    fn is_raw(&self) -> bool {
        let scheme = self.chars[self.i..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
        let is_url = scheme > 0 && self.starts(scheme, "://");
        if self.at(0) == Some('@') {
            let prefix = self.chars[self.i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .count();
            return self.at(prefix + 1) == Some('/');
        }
        is_url || self.starts(0, "/") || self.starts(0, "./") || self.starts(0, "../")
    }

    /// An arrow, a brace or another mark; anything else cannot be read.
    fn symbol(&mut self, c: char, next: char, span: Span) {
        let (tok, len) = match (c, next) {
            ('-', '>') => (Tok::Arrow, 2),
            ('-', '[') => (Tok::ArrowOpen, 2),
            (']', '-') if self.at(2) == Some('>') => (Tok::ArrowClose, 3),
            ('<', '-') if self.at(2) == Some('>') => (Tok::BiArrow, 3),
            ('<', '-') => (Tok::BackArrow, 2),
            ('!', '=') if self.at(2) == Some('=') => (Tok::Ne, 3),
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
                self.errors.push(Problem::error(span, format!("Unexpected character '{c}'.")));
                self.advance();
                return;
            }
        };
        for _ in 0..len {
            self.advance();
        }
        self.push(tok, span);
    }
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
    /// `->`, `<->`, `<-`, `-[`, `]->`, `=`, `!=`, `!==`, `*`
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
