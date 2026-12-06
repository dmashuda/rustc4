//! Markdown, read: what a description written in it says, as blocks of
//! text for whoever shows it, and as words alone for a box.
//!
//! The usual of it: paragraphs, `#` headings, lists inside lists, quotes,
//! fenced code, tables, rules; **strong**, *emphasis*, ~~struck~~, `code`,
//! [links](https://example.com) and `<https://example.com>`; and LikeC4's
//! `[[cloud.api]]` and `[[view:index|the big picture]]`, which name
//! something in the model. HTML is text like any other. Nothing here fails:
//! what is not Markdown is what it says.

/// Words someone wrote at length, a description or a note, and whether
/// they are Markdown: a string in three quotes is (`'''**so**'''`), as
/// is a `descriptionFile` that is not `.txt`; a string in one says what
/// it says. As a `str` it is the words as written.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Text {
    said: String,
    markdown: bool,
}

impl Text {
    /// Words that say what they say.
    pub fn plain(said: impl Into<String>) -> Text {
        Text { said: said.into(), markdown: false }
    }

    /// Words in Markdown.
    pub fn markdown(said: impl Into<String>) -> Text {
        Text { said: said.into(), markdown: true }
    }

    pub fn is_markdown(&self) -> bool {
        self.markdown
    }

    /// The words as written.
    pub fn as_str(&self) -> &str {
        &self.said
    }

    /// The same kind of text, saying what `words` makes of it.
    pub(crate) fn map(&self, words: impl Fn(&str) -> String) -> Text {
        Text { said: words(&self.said), markdown: self.markdown }
    }

    /// What it says, a block at a time.
    pub fn blocks(&self) -> Vec<Block> {
        if self.markdown { parse(&self.said) } else { verbatim(&self.said) }
    }

    /// What it says in words alone, as a box has room for. `named` says
    /// what a `[[name]]` with no label reads as, if it names anything.
    pub fn words(&self, named: &dyn Fn(&str) -> Option<String>) -> String {
        if self.markdown { plain(&self.blocks(), named) } else { self.said.clone() }
    }
}

impl std::ops::Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        &self.said
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.said)
    }
}

impl PartialEq<str> for Text {
    fn eq(&self, other: &str) -> bool {
        self.said == other
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        self.said == *other
    }
}

/// A piece of a text that stands on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    /// `level` from 1, the largest, to 6.
    Heading {
        level: u8,
        text: Vec<Inline>,
    },
    /// Numbered from `start` if it has one, else with bullets.
    List {
        start: Option<u32>,
        items: Vec<Vec<Block>>,
    },
    Quote(Vec<Block>),
    /// Text to show as written, every space of it.
    Code(String),
    Table {
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

/// A piece of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Strong(Vec<Inline>),
    Emphasis(Vec<Inline>),
    Strike(Vec<Inline>),
    Code(String),
    Link {
        url: String,
        text: Vec<Inline>,
    },
    /// `[[to]]` or `[[to|label]]`: something in the model, by name. The
    /// label is empty where none is written.
    Ref {
        to: String,
        label: String,
    },
    /// The line ends here.
    Break,
}

/// A text in Markdown as its blocks.
pub fn parse(text: &str) -> Vec<Block> {
    let lines: Vec<String> = text.lines().map(|l| l.replace('\t', "    ")).collect();
    blocks(&lines)
}

/// A text that is not Markdown, as the one paragraph it is: its line
/// breaks kept.
pub fn verbatim(text: &str) -> Vec<Block> {
    let mut line = Vec::new();
    for (i, words) in text.lines().enumerate() {
        if i > 0 {
            line.push(Inline::Break);
        }
        if !words.is_empty() {
            line.push(Inline::Text(words.to_string()));
        }
    }
    if line.is_empty() { Vec::new() } else { vec![Block::Paragraph(line)] }
}

/// Blocks as words alone, a line for each paragraph, item and row.
/// `named` says what a `[[name]]` with no label reads as, if it names
/// anything.
pub fn plain(blocks: &[Block], named: &dyn Fn(&str) -> Option<String>) -> String {
    let mut lines = Vec::new();
    plain_blocks(blocks, named, &mut lines);
    lines.join("\n")
}

fn plain_blocks(blocks: &[Block], named: &dyn Fn(&str) -> Option<String>, lines: &mut Vec<String>) {
    let words = |inlines: &[Inline]| {
        let mut out = String::new();
        plain_inlines(inlines, named, &mut out);
        out
    };
    for block in blocks {
        match block {
            Block::Paragraph(text) | Block::Heading { text, .. } => lines.push(words(text)),
            Block::List { start, items } => {
                for (i, item) in items.iter().enumerate() {
                    let mark = match start {
                        Some(n) => format!("{}. ", *n as usize + i),
                        None => "• ".to_string(),
                    };
                    let mut inside = Vec::new();
                    plain_blocks(item, named, &mut inside);
                    let inside = inside.join("\n");
                    for (k, line) in inside.lines().enumerate() {
                        lines.push(format!("{}{line}", if k == 0 { mark.as_str() } else { "  " }));
                    }
                }
            }
            Block::Quote(inside) => plain_blocks(inside, named, lines),
            Block::Code(text) => lines.push(text.clone()),
            Block::Table { head, rows } => {
                for row in std::iter::once(head).chain(rows) {
                    lines.push(row.iter().map(|cell| words(cell)).collect::<Vec<_>>().join(" | "));
                }
            }
            Block::Rule => {}
        }
    }
}

fn plain_inlines(inlines: &[Inline], named: &dyn Fn(&str) -> Option<String>, out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(text) | Inline::Code(text) => out.push_str(text),
            Inline::Strong(inside)
            | Inline::Emphasis(inside)
            | Inline::Strike(inside)
            | Inline::Link { text: inside, .. } => plain_inlines(inside, named, out),
            Inline::Ref { to, label } if label.is_empty() => {
                out.push_str(&named(to).unwrap_or_else(|| to.clone()));
            }
            Inline::Ref { label, .. } => out.push_str(label),
            Inline::Break => out.push('\n'),
        }
    }
}

// ----------------------------------------------------------------- blocks --

/// How many spaces a line starts with.
fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// A line with up to `n` spaces taken from its start.
fn outdent(line: &str, n: usize) -> &str {
    &line[indent(line).min(n)..]
}

/// The level and the words of `## A heading`.
fn heading(line: &str) -> Option<(u8, &str)> {
    let rest = line.trim_start();
    let level = rest.len() - rest.trim_start_matches('#').len();
    let words = &rest[level..];
    if !(1..=6).contains(&level) || !(words.is_empty() || words.starts_with(' ')) {
        return None;
    }
    // Closing `#`s say nothing.
    let words = words.trim();
    let closed = words.trim_end_matches('#');
    let words = if closed.is_empty() || closed.ends_with(' ') { closed.trim_end() } else { words };
    Some((level as u8, words))
}

/// `---`, `***` or `___`, with spaces if it likes.
fn rule(line: &str) -> bool {
    let marks: Vec<char> = line.chars().filter(|c| *c != ' ').collect();
    marks.len() >= 3 && matches!(marks[0], '-' | '*' | '_') && marks.iter().all(|c| *c == marks[0])
}

/// The fence a line opens code with: its character and how many.
fn fence(line: &str) -> Option<(char, usize)> {
    let rest = line.trim_start();
    let mark = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = rest.len() - rest.trim_start_matches(mark).len();
    // Backticks later in the line: code in a paragraph, not a fence.
    (n >= 3 && !(mark == '`' && rest[n..].contains('`'))).then_some((mark, n))
}

/// The start of a list item: the number it has, if it has one, and where
/// its words begin.
fn item(line: &str) -> Option<(Option<u32>, usize)> {
    let at = indent(line);
    let rest = &line[at..];
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, mark) = match rest.chars().next()? {
        '-' | '*' | '+' => (None, 1),
        _ if (1..=9).contains(&digits) && rest[digits..].starts_with(['.', ')']) => {
            (Some(rest[..digits].parse().ok()?), digits + 1)
        }
        _ => return None,
    };
    let after = &rest[mark..];
    if !(after.is_empty() || after.starts_with(' ')) {
        return None;
    }
    // One space after the mark is the mark's; more are the words' own,
    // unless nothing follows them.
    let spaces = if after.trim().is_empty() { 1 } else { indent(after).min(4) };
    Some((number, at + mark + spaces.max(1)))
}

/// The cells of a table's row.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut out = vec![String::new()];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // A bar that is the words' own.
            '\\' if chars.peek() == Some(&'|') => {
                out.last_mut().expect("a cell").push('|');
                chars.next();
            }
            '|' => out.push(String::new()),
            _ => out.last_mut().expect("a cell").push(c),
        }
    }
    if out.len() > 1 && out.last().is_some_and(|c| c.trim().is_empty()) {
        out.pop();
    }
    out.iter().map(|c| c.trim().to_string()).collect()
}

/// Whether a line is what stands under a table's head: `| --- | :-: |`.
fn ruled(line: &str) -> bool {
    cells(line).iter().all(|cell| {
        let dashes = cell.trim_matches(':');
        !dashes.is_empty() && dashes.chars().all(|c| c == '-') && cell.len() <= dashes.len() + 2
    })
}

/// Whether a table starts at line `i`: a row, and under it as many
/// cells of dashes.
fn tabled(lines: &[String], i: usize) -> bool {
    lines[i].contains('|')
        && lines.get(i + 1).is_some_and(|under| ruled(under) && cells(under).len() == cells(&lines[i]).len())
}

/// Whether a paragraph ends before this line, without an empty one
/// between.
fn interrupts(line: &str) -> bool {
    heading(line).is_some()
        || fence(line).is_some()
        || rule(line)
        || line.trim_start().starts_with('>')
        // A list may break in if it starts as one does: a bullet, or 1.
        || item(line).is_some_and(|(number, at)| number.is_none_or(|n| n == 1) && line.len() > at)
}

fn blocks(lines: &[String]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].as_str();
        if line.trim().is_empty() {
            i += 1;
        } else if let Some((mark, n)) = fence(line) {
            i = code(lines, i, mark, n, &mut out);
        } else if let Some((level, words)) = heading(line) {
            out.push(Block::Heading { level, text: inlines(words) });
            i += 1;
        } else if rule(line) {
            out.push(Block::Rule);
            i += 1;
        } else if line.trim_start().starts_with('>') {
            i = quote(lines, i, &mut out);
        } else if item(line).is_some() {
            i = list(lines, i, &mut out);
        } else if tabled(lines, i) {
            i = table(lines, i, &mut out);
        } else {
            let end = (i + 1..lines.len())
                .find(|&k| lines[k].trim().is_empty() || interrupts(&lines[k]))
                .unwrap_or(lines.len());
            let text: Vec<&str> = lines[i..end].iter().map(|l| l.trim_start()).collect();
            out.push(Block::Paragraph(inlines(text.join("\n").trim_end())));
            i = end;
        }
    }
    out
}

/// Code from the fence at `from` to the one that closes it, or to the
/// end. Each block reader says where the next block starts.
fn code(lines: &[String], from: usize, mark: char, n: usize, out: &mut Vec<Block>) -> usize {
    let closes = |line: &str| {
        let line = line.trim();
        line.len() >= n && line.chars().all(|c| c == mark)
    };
    let end = (from + 1..lines.len()).find(|&k| closes(&lines[k])).unwrap_or(lines.len());
    let by = indent(&lines[from]);
    let text: Vec<&str> = lines[from + 1..end].iter().map(|l| outdent(l, by)).collect();
    out.push(Block::Code(text.join("\n")));
    (end + 1).min(lines.len())
}

fn quote(lines: &[String], from: usize, out: &mut Vec<Block>) -> usize {
    let end = (from..lines.len()).find(|&k| !lines[k].trim_start().starts_with('>')).unwrap_or(lines.len());
    let inside: Vec<String> = lines[from..end]
        .iter()
        .map(|l| {
            let l = &l.trim_start()[1..];
            l.strip_prefix(' ').unwrap_or(l).to_string()
        })
        .collect();
    out.push(Block::Quote(blocks(&inside)));
    end
}

fn list(lines: &[String], from: usize, out: &mut Vec<Block>) -> usize {
    let (first, _) = item(&lines[from]).expect("a list starts with an item");
    let at = indent(&lines[from]);
    let mut items = Vec::new();
    let mut i = from;
    // Each item of this list: one that starts where the first does, and
    // is numbered if the first is.
    while let Some((number, words)) = lines.get(i).and_then(|l| item(l))
        && indent(&lines[i]) == at
        && number.is_some() == first.is_some()
        && !rule(&lines[i])
    {
        let mut inside = vec![lines[i].get(words..).unwrap_or_default().to_string()];
        i += 1;
        while let Some(line) = lines.get(i) {
            let empty = line.trim().is_empty();
            // An empty line is the item's if what follows it is.
            let next = if empty { lines[i..].iter().find(|l| !l.trim().is_empty()) } else { Some(line) };
            let within = next.is_some_and(|l| indent(l) >= words);
            // A line that only carries a paragraph on is the item's too.
            let carried = !empty
                && !within
                && !inside.last().is_some_and(|l| l.trim().is_empty())
                && item(line).is_none()
                && !interrupts(line);
            if !(within || carried) {
                break;
            }
            inside.push(outdent(line, words).to_string());
            i += 1;
        }
        items.push(blocks(&inside));
        // Empty lines between two items of one list.
        let next = (i..lines.len()).find(|&k| !lines[k].trim().is_empty()).unwrap_or(lines.len());
        if lines.get(next).is_some_and(|l| item(l).is_some() && indent(l) == at) {
            i = next;
        }
    }
    out.push(Block::List { start: first, items });
    i
}

fn table(lines: &[String], from: usize, out: &mut Vec<Block>) -> usize {
    let row = |line: &str| cells(line).iter().map(|c| inlines(c)).collect::<Vec<_>>();
    let head = row(&lines[from]);
    let end = (from + 2..lines.len())
        .find(|&k| lines[k].trim().is_empty() || !lines[k].contains('|'))
        .unwrap_or(lines.len());
    let rows = lines[from + 2..end].iter().map(|l| row(l)).collect();
    out.push(Block::Table { head, rows });
    end
}

// ---------------------------------------------------------------- inlines --

/// Where a link may go: the web, a letter, or somewhere beside this
/// (no scheme). Anything else is not a link, and says only its words.
fn safe(url: &str) -> bool {
    let scheme = url.split(['/', '?', '#']).next().and_then(|start| start.split_once(':')).map(|(s, _)| s);
    match scheme {
        Some(scheme) => ["http", "https", "mailto"].iter().any(|s| scheme.eq_ignore_ascii_case(s)),
        None => !url.is_empty(),
    }
}

fn inlines(text: &str) -> Vec<Inline> {
    let chars: Vec<char> = text.chars().collect();
    Line { s: &chars, out: Vec::new(), text: String::new() }.read()
}

/// A line being read: its characters, and what they have come to.
struct Line<'a> {
    s: &'a [char],
    out: Vec<Inline>,
    /// Words not yet in `out`.
    text: String,
}

impl Line<'_> {
    fn read(mut self) -> Vec<Inline> {
        let mut i = 0;
        while i < self.s.len() {
            i = self.step(i);
        }
        self.flush();
        self.out
    }

    fn flush(&mut self) {
        if !self.text.is_empty() {
            self.out.push(Inline::Text(std::mem::take(&mut self.text)));
        }
    }

    fn push(&mut self, inline: Inline) {
        self.flush();
        self.out.push(inline);
    }

    fn inside(&self, from: usize, to: usize) -> Vec<Inline> {
        Line { s: &self.s[from..to], out: Vec::new(), text: String::new() }.read()
    }

    fn string(&self, from: usize, to: usize) -> String {
        self.s[from..to].iter().collect()
    }

    /// How many of the character at `i` stand there together.
    fn run(&self, i: usize) -> usize {
        self.s[i..].iter().take_while(|c| **c == self.s[i]).count()
    }

    /// Reads what starts at `i`, and says where what follows it starts.
    fn step(&mut self, i: usize) -> usize {
        let s = self.s;
        let next = s.get(i + 1).copied();
        let taken = match s[i] {
            '\\' if next == Some('\n') => {
                self.push(Inline::Break);
                Some(i + 2)
            }
            '\\' if next.is_some_and(|c| c.is_ascii_punctuation()) => {
                self.text.push(s[i + 1]);
                Some(i + 2)
            }
            '`' => self.code(i),
            '[' if next == Some('[') => self.reference(i),
            '[' => self.link(i),
            '!' if next == Some('[') => self.link(i + 1),
            '<' => self.bare_link(i),
            '*' | '_' | '~' => self.emphasis(i),
            '\n' => Some(self.line_end(i)),
            _ => None,
        };
        taken.unwrap_or_else(|| {
            // Nothing of Markdown's: the characters themselves.
            let n = if matches!(s[i], '`' | '*' | '_' | '~') { self.run(i) } else { 1 };
            self.text.extend(&s[i..i + n]);
            i + n
        })
    }

    /// The end of a line in a paragraph: a space, or a break if the line
    /// ends in two.
    fn line_end(&mut self, i: usize) -> usize {
        let hard = self.text.ends_with("  ");
        self.text.truncate(self.text.trim_end_matches(' ').len());
        if hard {
            self.push(Inline::Break);
        } else {
            self.text.push(' ');
        }
        i + 1
    }

    /// Where the run of backticks that closes the one at `i` starts.
    fn code_end(&self, i: usize) -> Option<usize> {
        let n = self.run(i);
        let mut k = i + n;
        while k < self.s.len() {
            if self.s[k] != '`' {
                k += 1;
            } else if self.run(k) == n {
                return Some(k);
            } else {
                k += self.run(k);
            }
        }
        None
    }

    fn code(&mut self, i: usize) -> Option<usize> {
        let (n, end) = (self.run(i), self.code_end(i)?);
        let text = self.string(i + n, end).replace('\n', " ");
        // A space each side is there to keep a backtick apart.
        let spaced =
            text.len() > 2 && text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty();
        let text = if spaced { text[1..text.len() - 1].to_string() } else { text };
        self.push(Inline::Code(text));
        Some(end + n)
    }

    /// `[[name]]` or `[[name|label]]`, on one line.
    fn reference(&mut self, i: usize) -> Option<usize> {
        let end = (i + 2..self.s.len().saturating_sub(1))
            .take_while(|&k| self.s[k] != '\n')
            .find(|&k| self.s[k] == ']' && self.s[k + 1] == ']')?;
        let inside = self.string(i + 2, end);
        let (to, label) = inside.split_once('|').unwrap_or((&inside, ""));
        let to = to.trim();
        if to.is_empty() || to.contains(['[', ']', ' ']) {
            return None;
        }
        self.push(Inline::Ref { to: to.to_string(), label: label.trim().to_string() });
        Some(end + 2)
    }

    /// Where the bracket opened at `open` is closed, by `close`.
    fn closing(&self, open: usize, close: char) -> Option<usize> {
        let opener = self.s[open];
        let (mut depth, mut k) = (0usize, open + 1);
        while k < self.s.len() {
            match self.s[k] {
                '\\' => k += 1,
                '`' => k = self.code_end(k).unwrap_or(k) + self.run(k) - 1,
                c if c == close && depth == 0 => return Some(k),
                c if c == close => depth -= 1,
                c if c == opener => depth += 1,
                _ => {}
            }
            k += 1;
        }
        None
    }

    /// `[words](url)`, with its `[` at `open`. An image (`![words](url)`)
    /// is read as a link to it.
    fn link(&mut self, open: usize) -> Option<usize> {
        let close = self.closing(open, ']')?;
        if self.s.get(close + 1) != Some(&'(') {
            return None;
        }
        let end = self.closing(close + 1, ')')?;
        let target = self.string(close + 2, end);
        let target = target.trim();
        // `<a url>`, or a url and then a title, which is left out.
        let url = match target.strip_prefix('<').and_then(|t| t.split_once('>')) {
            Some((url, _)) => url,
            None => target.split_whitespace().next().unwrap_or_default(),
        };
        let mut text = self.inside(open + 1, close);
        if text.is_empty() {
            text.push(Inline::Text(url.to_string()));
        }
        if safe(url) {
            self.push(Inline::Link { url: url.to_string(), text });
        } else {
            self.flush();
            self.out.extend(text);
        }
        Some(end + 1)
    }

    /// `<https://example.com>`.
    fn bare_link(&mut self, i: usize) -> Option<usize> {
        let end = (i + 1..self.s.len()).find(|&k| matches!(self.s[k], '>' | ' ' | '\n' | '<'))?;
        let url = self.string(i + 1, end);
        let known = ["http://", "https://", "mailto:"].iter().any(|s| url.starts_with(s));
        if self.s[end] != '>' || !known {
            return None;
        }
        self.push(Inline::Link { url: url.clone(), text: vec![Inline::Text(url)] });
        Some(end + 1)
    }

    /// `*emphasis*`, `**strong**`, `***both***`, `~~struck~~`, and the
    /// same with `_`, which does nothing inside a word.
    fn emphasis(&mut self, i: usize) -> Option<usize> {
        let s = self.s;
        let (mark, run) = (s[i], self.run(i));
        let n = match (mark, run) {
            ('~', 2) => 2,
            ('~', _) | (_, 4..) => return None,
            (_, run) => run.min(2),
        };
        let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
        let opens = s.get(i + run).is_some_and(|c| !c.is_whitespace())
            && !(mark == '_' && i > 0 && word(s.get(i - 1)));
        if !opens {
            return None;
        }
        // The run that closes it: as long as this one, or longer by what
        // is inside (`***both***`), and after a word.
        let mut k = i + run;
        while k < s.len() {
            match s[k] {
                '\\' => k += 2,
                '`' => k = self.code_end(k).unwrap_or(k) + self.run(k),
                c if c == mark => {
                    let len = self.run(k);
                    let fits = len >= n && (len == n || len == 3);
                    let closes = !s[k - 1].is_whitespace() && !(mark == '_' && word(s.get(k + len)));
                    if fits && closes {
                        let inside = self.inside(i + n, k + len - n);
                        self.push(match (mark, n) {
                            ('~', _) => Inline::Strike(inside),
                            (_, 2) => Inline::Strong(inside),
                            _ => Inline::Emphasis(inside),
                        });
                        return Some(k + len);
                    }
                    k += len;
                }
                _ => k += 1,
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "../tests/markdown.rs"]
mod tests;
