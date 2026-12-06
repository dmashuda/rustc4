//! The pieces of a line: what is strong, code, a link or a name.

use crate::Inline;

/// Where a link may go: the web, a letter, or somewhere beside this
/// (no scheme). Anything else is not a link, and says only its words.
fn safe(url: &str) -> bool {
    let scheme = url.split(['/', '?', '#']).next().and_then(|start| start.split_once(':')).map(|(s, _)| s);
    match scheme {
        Some(scheme) => ["http", "https", "mailto"].iter().any(|s| scheme.eq_ignore_ascii_case(s)),
        None => !url.is_empty(),
    }
}

pub(crate) fn inlines(text: &str) -> Vec<Inline> {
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
