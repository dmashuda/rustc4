//! The blocks of a text: which lines are a heading, a list, a quote,
//! code, a table or a paragraph.

use crate::Block;
use crate::inlines::inlines;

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

pub(crate) fn blocks(lines: &[String]) -> Vec<Block> {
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
