//! Project-relative source selection, shared by disk scans and in-memory models.
use super::{Diagnostic, Severity, files};
use serde_json::Value;
use std::collections::BTreeSet;
use std::str::Chars;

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
                let parsed = expand(pattern)?.iter().map(|s| Pattern::read(s)).collect::<Result<Vec<_>, _>>();
                match parsed {
                    Ok(patterns) => exclude.extend(patterns),
                    Err(PatternError::Invalid(message)) => return Err(message.into()),
                    Err(PatternError::Unsupported(reason)) => diagnostics.push(Diagnostic {
                        file: file.into(),
                        line: 1,
                        col: 1,
                        severity: Severity::Warning,
                        message: format!(
                            "Skipping exclude pattern '{pattern}'. {reason} Use a simpler pattern."
                        ),
                    }),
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

enum PatternError {
    Invalid(&'static str),
    Unsupported(&'static str),
}

impl From<&'static str> for PatternError {
    fn from(message: &'static str) -> Self {
        Self::Invalid(message)
    }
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
    glob: Glob,
}

impl Pattern {
    fn read(pattern: &str) -> Result<Self, PatternError> {
        if pattern.starts_with('!') && !pattern.starts_with("!(") {
            return Err(PatternError::Unsupported("Leading negation is not supported yet."));
        }
        if pattern.starts_with('/') || pattern.contains(['\\', '\0']) {
            return Err("Use relative exclude patterns with forward slashes.".into());
        }
        let anchored = pattern.starts_with("./");
        let pattern = pattern.strip_prefix("./").unwrap_or(pattern).trim_end_matches('/');
        if pattern.split('/').any(|part| part.is_empty() || part == "..") {
            return Err("Use non-empty paths inside the project in exclude.".into());
        }
        let mut glob = Glob::new();
        glob.sequence(&mut pattern.chars(), 0)?;
        Ok(Self { anchored, glob })
    }

    fn matches(&self, path: &str) -> bool {
        let path: Vec<_> = path.chars().collect();
        let starts = self.glob.starts(&path, End::Boundary);
        starts[0] || (!self.anchored && path.iter().enumerate().any(|(i, &c)| c == '/' && starts[i + 1]))
    }
}

/// Matching a directory excludes all its descendants. Within a negative
/// group we instead need to know whether the remaining path matches.
enum End {
    Boundary,
    Path,
}

/// A program for a path pattern. Run it backwards so a negative
/// group can check the text to its right at every possible starting point.
/// Each step goes to its predecessor unless it explicitly jumps elsewhere.
struct Glob {
    steps: Vec<Step>,
    guards: Vec<Glob>,
}

enum Step {
    Start,
    Star,
    Boundary,
    AnyPath,
    One,
    Literal(char),
    Class { negated: bool, ranges: Vec<(char, char)> },
    Branch(Vec<usize>),
    Unless(usize),
}

impl Glob {
    fn new() -> Self {
        Self { steps: vec![Step::Start], guards: Vec::new() }
    }

    fn sequence(&mut self, chars: &mut Chars<'_>, depth: usize) -> Result<(), PatternError> {
        let mut at_boundary = true;
        while let Some(c) = chars.clone().next() {
            if depth > 0 && matches!(c, '|' | ')') {
                break;
            }
            // A whole **/ consumes zero or more complete directories.
            if at_boundary && let Some(rest) = chars.as_str().strip_prefix("**/") {
                *chars = rest.chars();
                self.steps.extend([Step::AnyPath, Step::Boundary]);
                continue;
            }
            if at_boundary && chars.as_str() == "**" {
                chars.next();
                chars.next();
                self.steps.push(Step::AnyPath);
                break;
            }
            at_boundary = c == '/';
            chars.next();
            if matches!(c, '@' | '+' | '*' | '?' | '!') && chars.as_str().starts_with('(') {
                if depth >= 16 {
                    return Err(PatternError::Unsupported("Nesting beyond 16 groups is not supported yet."));
                }
                chars.next();
                if c == '!' {
                    self.negative(chars, depth + 1)?;
                } else {
                    self.group(c, chars, depth + 1)?;
                }
                continue;
            }
            self.steps.push(match c {
                '*' => Step::Star,
                '?' => Step::One,
                '[' => character_class(chars)?,
                c => Step::Literal(c),
            });
        }
        Ok(())
    }

    fn group(&mut self, op: char, chars: &mut Chars<'_>, depth: usize) -> Result<(), PatternError> {
        let before = self.steps.len() - 1;
        let mut starts = vec![before];
        let mut ends = Vec::new();
        let head = self.steps.len();
        self.steps.push(Step::Branch(Vec::new()));
        let mut repeated = BTreeSet::new();
        loop {
            let alternative = chars.as_str();
            self.steps.push(Step::Branch(vec![head]));
            self.sequence(chars, depth)?;
            if matches!(op, '*' | '+') && (chars.as_str().starts_with('|') || !ends.is_empty()) {
                // Picomatch disables repeated choices with a catch-all or
                // overlapping runs of one character, such as *(a|aa).
                let arm = alternative[..alternative.len() - chars.as_str().len()].trim();
                let overlap = arm
                    .chars()
                    .next()
                    .is_some_and(|first| arm.chars().all(|c| c == first) && !repeated.insert(first));
                if overlap || arm.chars().all(|c| matches!(c, '*' | '?')) {
                    return Err(PatternError::Unsupported(
                        "Ambiguous repeated choices are not supported yet.",
                    ));
                }
            }
            ends.push(self.steps.len() - 1);
            match chars.next() {
                Some('|') => {}
                Some(')') => break,
                _ => {
                    return Err(PatternError::Unsupported(
                        "Unclosed groups are not supported yet. Add a closing parenthesis.",
                    ));
                }
            }
        }
        // Repetition loops through the same branches, even when one can
        // match the empty string. Optional groups can also bypass them.
        if matches!(op, '+' | '*') {
            starts.push(self.steps.len());
        }
        if matches!(op, '?' | '*') {
            ends.push(before);
        }
        self.steps[head] = Step::Branch(starts);
        self.steps.push(Step::Branch(ends));
        Ok(())
    }

    fn negative(&mut self, chars: &mut Chars<'_>, depth: usize) -> Result<(), PatternError> {
        let body = chars.as_str();
        let mut guard = Self::new();
        guard.group('@', chars, depth)?;
        let rest = chars.as_str();
        let inner = &body[..body.len() - rest.len() - 1];
        // LikeC4 tests a prefix in !(zz)*.c4 and the entire remaining
        // name in !(keep.c4). A wildcard in !(*.test).c4 also tests the
        // extension, so x.test.old.c4 still matches the exclusion.
        if !rest.chars().all(|c| c == ')') {
            if depth == 1
                && inner.contains('*')
                && rest.starts_with('.')
                && !rest[1..].contains(['.', '!', '/'])
            {
                guard.sequence(&mut rest.chars(), depth)?;
            }
            guard.steps.push(Step::AnyPath);
        }
        self.steps.push(Step::Unless(self.guards.len()));
        self.guards.push(guard);
        self.steps.push(if inner.contains('/') { Step::AnyPath } else { Step::Star });
        Ok(())
    }

    // A step is visited at most once per character. Sharing the work
    // across alternatives avoids backtracking on ambiguous repeats.
    fn starts(&self, name: &[char], end: End) -> Vec<bool> {
        let guards: Vec<_> = self.guards.iter().map(|guard| guard.starts(name, End::Path)).collect();
        let mut starts = vec![false; name.len() + 1];
        let mut pending = Vec::new();
        let mut next = Vec::new();
        let mut seen = vec![usize::MAX; self.steps.len()];
        for pos in (0..=name.len()).rev() {
            if pos == name.len() || (matches!(end, End::Boundary) && name[pos] == '/') {
                pending.push(self.steps.len() - 1);
            }
            let c = pos.checked_sub(1).map(|i| name[i]);
            while let Some(i) = pending.pop() {
                if seen[i] == pos {
                    continue;
                }
                seen[i] = pos;
                match &self.steps[i] {
                    Step::Start => starts[pos] = true,
                    Step::Branch(edges) => pending.extend(edges),
                    Step::Unless(id) if !guards[*id][pos] => pending.push(i - 1),
                    Step::Boundary if pos == 0 || c == Some('/') => pending.push(i - 1),
                    Step::AnyPath | Step::Star => {
                        pending.push(i - 1);
                        if c != Some('/') || matches!(self.steps[i], Step::AnyPath) {
                            next.push(i);
                        }
                    }
                    Step::One if c != Some('/') => next.push(i - 1),
                    Step::Literal(ch) if Some(*ch) == c => next.push(i - 1),
                    Step::Class { negated, ranges }
                        if c.is_some_and(|x| {
                            x != '/' && (*negated != ranges.iter().any(|&(a, b)| a <= x && x <= b))
                        }) =>
                    {
                        next.push(i - 1)
                    }
                    _ => {}
                }
            }
            if next.is_empty() && matches!(end, End::Path) {
                break;
            }
            std::mem::swap(&mut next, &mut pending);
        }
        starts
    }
}

fn character_class(chars: &mut Chars<'_>) -> Result<Step, PatternError> {
    // LikeC4 treats ! as a literal inside a character class.
    let negated = chars.as_str().starts_with('^');
    if negated {
        chars.next();
    }
    let mut ranges = Vec::new();
    loop {
        let lo = chars.next().ok_or("Close the character class in the exclude pattern.")?;
        if lo == ']' {
            break;
        }
        let hi = if chars.as_str().starts_with('-') && !chars.as_str().starts_with("-]") {
            chars.next();
            chars.next().ok_or("Missing character range end in exclude.")?
        } else {
            lo
        };
        ranges.push((lo, hi));
    }
    Ok(Step::Class { negated, ranges })
}
