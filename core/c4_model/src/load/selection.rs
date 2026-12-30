//! Project-relative source selection, shared by disk scans and in-memory models.
use super::{Diagnostic, Severity, files};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) struct Selection {
    pub dirs: BTreeSet<String>,
    pub depth: usize,
    pub threshold: usize,
    exclude: Vec<Pattern>,
}

impl Selection {
    pub fn read(file: &str, json: &Value, diagnostics: &mut Vec<Diagnostic>) -> Result<Self, String> {
        let mut dirs = BTreeSet::new();
        let mut exclude = Vec::new();
        if let Some(include) = json.get("include") {
            for path in include["paths"]
                .as_array()
                .ok_or("Use an array of relative directories for include.paths.")?
            {
                let path = path.as_str().unwrap_or_default();
                if path.trim().is_empty() || path.starts_with('/') || path.contains([':', '\\', '\0']) {
                    return Err("Use local relative directories in include.paths.".into());
                }
                dirs.insert(files::beside(file, path));
            }
        }
        if let Some(patterns) = json.get("exclude") {
            for pattern in patterns.as_array().ok_or("Use an array of file patterns for exclude.")? {
                let pattern = pattern.as_str().ok_or("Use strings in exclude.")?;
                let alternatives = expand(pattern)?;
                if alternatives.iter().any(|s| unsupported(s)) {
                    diagnostics.push(Diagnostic {
                        file: file.into(),
                        line: 1,
                        col: 1,
                        severity: Severity::Warning,
                        message: format!(
                            "Skipping exclude pattern '{pattern}'. Negation and extended globs are not supported yet. Use simple file patterns."
                        ),
                    });
                    continue;
                }
                for expanded in alternatives {
                    exclude.push(Pattern::read(&expanded)?);
                }
            }
        }
        let limit = |key: &str, default: usize, max: usize| {
            let Some(n) = json["include"].get(key) else { return Ok(default) };
            n.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| (1..=max).contains(n))
                .ok_or_else(|| format!("Use an integer from 1 to {max} for include.{key}."))
        };
        Ok(Self {
            dirs,
            depth: limit("maxDepth", 3, 20)?,
            threshold: limit("fileThreshold", 30, 10_000)?,
            exclude,
        })
    }

    pub fn configured(&self) -> bool {
        !self.dirs.is_empty() || !self.exclude.is_empty()
    }

    pub fn accepts(&self, root: &str, file: &str) -> bool {
        let local = relative(root, file);
        let mut selected = local.is_some();
        if local.is_some_and(|path| self.excluded(path)) {
            return false;
        }
        for dir in &self.dirs {
            if let Some(path) = relative(dir, file) {
                if self.excluded(path) {
                    return false;
                }
                selected |= path.matches('/').count() <= self.depth;
            }
        }
        selected
    }

    fn excluded(&self, path: &str) -> bool {
        self.exclude.iter().any(|pattern| pattern.matches(path))
    }
}

/// A directory match must end at a component boundary.
pub(super) fn relative<'a>(dir: &str, file: &'a str) -> Option<&'a str> {
    if dir.is_empty() {
        return (!file.starts_with("../")).then_some(file);
    }
    file.strip_prefix(dir)?.strip_prefix('/')
}

// Extglob operators can occur within a path. A ! inside a character
// class is literal, as it is in LikeC4.
fn unsupported(pattern: &str) -> bool {
    if pattern.starts_with('!') {
        return true;
    }
    let mut class = false;
    let mut chars = pattern.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '[' => class = true,
            ']' => class = false,
            '!' | '@' | '?' | '+' | '*' if !class && chars.peek() == Some(&'(') => return true,
            _ => {}
        }
    }
    false
}

// Bound brace expansion even for configurations with many alternatives.
fn expand(pattern: &str) -> Result<Vec<String>, String> {
    let mut pending = vec![pattern.to_string()];
    let mut done = Vec::new();
    let mut expansions = 0;
    while let Some(next) = pending.pop() {
        let Some((before, rest)) = next.split_once('{') else {
            done.push(next);
            continue;
        };
        expansions += 1;
        let (options, after) = rest.split_once('}').ok_or("Close the brace in the exclude pattern.")?;
        for option in options.split(',') {
            if expansions > 128 || option.contains('{') || pending.len() + done.len() >= 128 {
                return Err(
                    "Use at most 128 alternatives without nested braces in an exclude pattern.".into()
                );
            }
            pending.push(format!("{before}{option}{after}"));
        }
    }
    Ok(done)
}

struct Pattern {
    anchored: bool,
    parts: Vec<Part>,
}

enum Part {
    Recursive,
    Component(Vec<Token>),
}

enum Token {
    Star,
    One,
    Literal(char),
    Class { negated: bool, ranges: Vec<(char, char)> },
}

impl Pattern {
    fn read(pattern: &str) -> Result<Self, String> {
        if pattern.starts_with('/') || pattern.contains(['\\', '\0']) {
            return Err("Use relative exclude patterns with forward slashes.".into());
        }
        let anchored = pattern.starts_with("./");
        let pattern = pattern.strip_prefix("./").unwrap_or(pattern).trim_end_matches('/');
        let mut parts = Vec::new();
        for part in pattern.split('/') {
            if part.is_empty() || part == ".." {
                return Err("Use non-empty paths inside the project in exclude.".into());
            }
            parts.push(if part == "**" { Part::Recursive } else { Part::Component(tokens(part)?) });
        }
        Ok(Self { anchored, parts })
    }

    // Track matching prefixes, avoiding recursive backtracking on **.
    // A match on a directory excludes its descendants as well.
    fn matches(&self, path: &str) -> bool {
        let mut active = vec![false; self.parts.len() + 1];
        active[0] = true;
        for name in path.split('/') {
            let mut next = vec![false; active.len()];
            next[0] = !self.anchored;
            for (i, part) in self.parts.iter().enumerate() {
                if !active[i] {
                    continue;
                }
                match part {
                    Part::Recursive => {
                        active[i + 1] = true;
                        next[i] = true;
                        next[i + 1] = true;
                    }
                    Part::Component(tokens) => next[i + 1] = component(tokens, name),
                }
            }
            if next[self.parts.len()] {
                return true;
            }
            active = next;
        }
        false
    }
}

fn tokens(part: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = part.chars().peekable();
    while let Some(c) = chars.next() {
        tokens.push(match c {
            '*' => Token::Star,
            '?' => Token::One,
            '[' => {
                // LikeC4 treats ! as a literal inside a character class.
                let negated = chars.next_if_eq(&'^').is_some();
                let mut ranges = Vec::new();
                loop {
                    let lo = chars.next().ok_or("Close the character class in the exclude pattern.")?;
                    if lo == ']' {
                        break;
                    }
                    let hi = if chars.peek() == Some(&'-') && chars.clone().nth(1) != Some(']') {
                        chars.next();
                        chars.next().ok_or("Missing character range end in exclude.")?
                    } else {
                        lo
                    };
                    ranges.push((lo, hi));
                }
                Token::Class { negated, ranges }
            }
            c => Token::Literal(c),
        });
    }
    Ok(tokens)
}

/// A star can extend only within a single path component.
fn component(tokens: &[Token], name: &str) -> bool {
    let mut chars = name.chars();
    let mut i = 0;
    let mut star = None;
    while !chars.as_str().is_empty() {
        if matches!(tokens.get(i), Some(Token::Star)) {
            i += 1;
            star = Some((i, chars.clone()));
            continue;
        }
        let Some(c) = chars.next() else { break };
        let matched = match tokens.get(i) {
            Some(Token::One) => true,
            Some(Token::Literal(x)) => *x == c,
            Some(Token::Class { negated, ranges }) => {
                *negated != ranges.iter().any(|&(a, b)| a <= c && c <= b)
            }
            _ => false,
        };
        if matched {
            i += 1;
        } else if let Some((at, rest)) = &mut star {
            rest.next();
            chars = rest.clone();
            i = *at;
        } else {
            return false;
        }
    }
    tokens[i..].iter().all(|t| matches!(t, Token::Star))
}
