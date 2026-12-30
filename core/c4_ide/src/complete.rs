//! What could be written at a place in a file.
//!
//! The file is read as it is, half written: only the words before the
//! place count, so nothing here needs it to parse. Which block the place
//! is in says what a statement may start with there; the words before it
//! on its line say what comes next (a shape after `shape`, an element
//! after `->`, what is inside `shop` after `shop.`). Everything that could
//! stand there is given: an editor narrows it to what has been typed.

use std::collections::BTreeSet;

use c4_model::{
    Arrow, Direction, GlobalKind, IconPosition, Lexeme, LexemeKind, Line, Model, Rank, Routing, Shape, Size,
    Sizing, StepWord, THEME_COLORS, Tree, TreeKind, Variant, Workspace, lexemes,
};

/// What a suggestion is, for an editor's icon beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Keyword,
    Property,
    Value,
    Element,
    Kind,
    View,
    Tag,
    Global,
}

/// Something that could be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// What is written.
    pub label: String,
    pub kind: CompletionKind,
    /// What to say beside it: an element's kind and title.
    pub detail: String,
}

/// The `{ }` a place is inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Specification,
    Library,
    Icons,
    /// `element actor { }` and the like, in a specification.
    KindBody,
    Model,
    ElementBody,
    Deployment,
    NodeBody,
    /// After `a -> b`.
    RelationBody,
    Style,
    Views,
    ViewBody,
    Group,
    DynamicBody,
    DeploymentViewBody,
    Rank,
    /// `include a with { }`
    With,
    Global,
    /// `metadata { }`, and whatever is not known.
    Other,
}

// What a look may be (a shape, a line, an arrow, a size, a side, a color)
// is the model's own list of it.
const STYLE: &[&str] = &[
    "shape",
    "color",
    "border",
    "opacity",
    "size",
    "sizing",
    "textSize",
    "padding",
    "multiple",
    "icon",
    "iconSize",
    "iconColor",
    "iconPosition",
];
const DESCRIBED: &[&str] = &["title", "description", "summary", "technology", "notation"];

/// What could be written at `at` in `text`, which is `file` as the editor
/// has it. Nothing inside a comment or a string.
pub fn completions(ws: &Workspace, _file: &str, text: &str, at: (u32, u32)) -> Vec<Completion> {
    let all = lexemes(text);
    // Inside a comment or a string, or a path: nothing.
    let inside = |l: &Lexeme| {
        matches!(l.kind, LexemeKind::Comment | LexemeKind::Str | LexemeKind::Path)
            && l.start < at
            && at <= l.end
    };
    if all.iter().any(inside) {
        return Vec::new();
    }
    let (before, after_hash) = typed(&all, at);
    let model = &ws.model;
    let stack = blocks(text, &before);
    let block = stack.last().copied();
    let deployed = stack.iter().any(|b| matches!(b, Block::Deployment | Block::DeploymentViewBody));
    let of = if deployed { TreeKind::Deployment } else { TreeKind::Logical };
    let tree = model.tree(of);
    // What is before the place in its own statement.
    let from = before
        .iter()
        .rposition(|l| l.start.0 != at.0 || is_punctuation(text, l, &['{', '}', ';']))
        .map_or(0, |i| i + 1);
    let statement = &before[from..];
    let back = |n: usize| statement.len().checked_sub(n).and_then(|i| word(statement[i]));
    let (prev, prev2) = (back(1), back(2));
    let last = statement.last();
    let mut out = Out { model, found: Vec::new() };

    if after_hash {
        out.tags();
        return out.found;
    }

    // `shop.`: what is inside it.
    if let Some(dot) = last.filter(|l| l.kind == LexemeKind::Dot && !l.spaced) {
        out.after_dot(statement, dot, of);
        return out.found;
    }
    // `a .async b`, `a -[async]-> b`: a relationship kind.
    let operator =
        |l: &Lexeme, what: &str| l.kind == LexemeKind::Operator && written(text, l).starts_with(what);
    if last.is_some_and(|l| l.kind == LexemeKind::Dot || operator(l, "-[")) {
        out.relation_kinds();
        return out.found;
    }

    let in_view = matches!(
        block,
        Some(Block::Group | Block::ViewBody | Block::DynamicBody | Block::DeploymentViewBody)
    );
    let first = statement.first().and_then(|l| word(l));
    if out.icon_values(text, statement) {
        return out.found;
    }
    if let Some(values) = prev.and_then(values).or_else(|| routing_values(text, statement)) {
        out.words(values, CompletionKind::Value);
        return out.found;
    }
    match prev {
        Some("color" | "iconColor") if block != Some(Block::Specification) => out.colors(),
        // A relationship always has a line.
        Some("line") => {
            let drawn: Vec<&str> = Line::NAMES.iter().copied().filter(|l| *l != "none").collect();
            out.words(&drawn, CompletionKind::Value);
        }
        Some("navigateTo" | "extends") => out.views(),
        Some("of") => out.elements(&model.logical),
        Some("instanceOf") => out.elements(&model.logical),
        Some("extend") => out.elements(tree),
        Some("global") if block == Some(Block::Group) => {
            if !deployed {
                out.words(&["predicate"], CompletionKind::Keyword);
            }
        }
        Some("global") if in_view => out.words(&["style", "predicate"], CompletionKind::Keyword),
        Some("style") if prev2 == Some("global") => out.globals(GlobalKind::Style),
        Some("predicate") if prev2 == Some("global") => out.globals(GlobalKind::Predicate),
        Some("dynamic" | "deployment") if block == Some(Block::Views) => {
            out.words(&["view"], CompletionKind::Keyword)
        }
        _ if block == Some(Block::Rank) => out.rank(text, statement, of),
        // `where kind is ...`
        Some("kind") => out.words(&["is"], CompletionKind::Keyword),
        Some("is") | Some("not") if statement.iter().rev().take(3).any(|l| word(l) == Some("kind")) => {
            if prev == Some("is") {
                out.words(&["not"], CompletionKind::Keyword);
            }
            out.kinds(of);
            out.relation_kinds();
        }
        Some("tag") if block != Some(Block::Specification) => out.words(&["is"], CompletionKind::Keyword),
        Some("where" | "and" | "or" | "not") if in_view || block == Some(Block::Global) => {
            out.words(&["kind", "tag", "metadata", "source", "target", "not"], CompletionKind::Keyword)
        }
        Some("include" | "exclude" | "style") if in_view || block == Some(Block::Global) => {
            out.elements(tree);
            out.words(&["element"], CompletionKind::Keyword);
        }
        _ if last.is_some_and(|l| is_punctuation(text, l, &[','])) && in_view => out.elements(tree),
        // `a -> `, in the model or as a step or in what a view includes.
        _ if last.is_some_and(|l| is_arrow(text, l)) => out.elements(tree),
        // `name = `: what kind it is.
        _ if statement.len() == 2 && last.is_some_and(|l| operator(l, "=")) => out.named(block),
        // A statement begins.
        _ if statement.is_empty() => out.begins(block, of),
        // `view index `, `shop.api `: what a view is of, what an element
        // does.
        Some(_) if first == Some("view") && statement.len() == 2 => {
            out.words(&["of", "extends"], CompletionKind::Keyword)
        }
        _ => {}
    }
    out.found
}

/// The words before `at`, and whether a tag is being typed there. The word
/// being typed is not one of the words before it.
fn typed(all: &[Lexeme], at: (u32, u32)) -> (Vec<&Lexeme>, bool) {
    let mut before: Vec<&Lexeme> =
        all.iter().filter(|l| l.kind != LexemeKind::Comment && l.end <= at).collect();
    let mut after_hash = false;
    if let Some(last) = before.last()
        && last.end == at
    {
        match &last.kind {
            LexemeKind::Word(_) | LexemeKind::Number => {
                before.pop();
            }
            LexemeKind::Hash(_) => {
                after_hash = true;
                before.pop();
            }
            _ => {}
        }
    }
    (before, after_hash)
}

/// The names before the dot a statement ends with, `shop` and `api` of
/// `shop.api.`, written with nothing between them.
fn dotted<'a>(statement: &[&'a Lexeme], dot: &Lexeme) -> Vec<&'a str> {
    let mut path: Vec<&str> = Vec::new();
    let mut k = statement.len() - 1;
    let mut end = dot.start;
    while k > 0
        && let Some(w) = word(statement[k - 1])
        && statement[k - 1].end == end
    {
        path.insert(0, w);
        end = statement[k - 1].start;
        if k >= 2 && statement[k - 2].kind == LexemeKind::Dot && statement[k - 2].end == end {
            end = statement[k - 2].start;
            k -= 2;
        } else {
            break;
        }
    }
    path
}

/// A colon after routing, or a direction followed by up to three distances.
fn routing_values(text: &str, statement: &[&Lexeme]) -> Option<&'static [&'static str]> {
    match statement {
        [key, colon] if word(key) == Some("routing") && written(text, colon) == ":" => Some(Routing::NAMES),
        [key, direction, gaps @ ..]
            if word(key) == Some("autoLayout")
                && word(direction).and_then(Direction::parse).is_some()
                && gaps.len() <= 3
                && gaps.iter().all(|g| g.kind == LexemeKind::Number) =>
        {
            Some(Routing::NAMES)
        }
        _ => None,
    }
}

/// What can follow a word that takes one of a few values.
fn values(word: &str) -> Option<&'static [&'static str]> {
    Some(match word {
        "shape" => Shape::NAMES,
        "border" => Line::NAMES,
        "head" | "tail" => Arrow::NAMES,
        "size" | "textSize" | "padding" | "iconSize" => Size::NAMES,
        "iconPosition" => IconPosition::NAMES,
        "sizing" => Sizing::NAMES,
        "multiple" => &["true", "false"],
        "autoLayout" => Direction::NAMES,
        "routing" => Routing::NAMES,
        "variant" => Variant::NAMES,
        "rank" => Rank::NAMES,
        _ => return None,
    })
}

fn word(l: &Lexeme) -> Option<&str> {
    match &l.kind {
        LexemeKind::Word(w) => Some(w.as_str()),
        _ => None,
    }
}

/// A piece as it is written, if it is on one line.
fn written<'a>(text: &'a str, l: &Lexeme) -> &'a str {
    if l.start.0 != l.end.0 {
        return "";
    }
    let line = text.lines().nth(l.start.0 as usize - 1).unwrap_or_default();
    let mut starts = line.char_indices().map(|(i, _)| i).chain([line.len()]);
    let from = starts.clone().nth(l.start.1 as usize - 1).unwrap_or(line.len());
    let to = starts.nth(l.end.1 as usize - 1).unwrap_or(line.len());
    &line[from..to]
}

fn is_punctuation(text: &str, l: &Lexeme, which: &[char]) -> bool {
    l.kind == LexemeKind::Punctuation && written(text, l).chars().next().is_some_and(|c| which.contains(&c))
}

fn is_arrow(text: &str, l: &Lexeme) -> bool {
    l.kind == LexemeKind::Operator && ["->", "<-", "<->", "]->"].contains(&written(text, l))
}

/// The blocks open at the end of `before`, outermost first. What a block
/// is, the words on the line of its `{` say, and the block it is in.
fn blocks(text: &str, before: &[&Lexeme]) -> Vec<Block> {
    let mut stack: Vec<Block> = Vec::new();
    // The statement so far: since the last brace or `;`, on one line.
    let mut statement: Vec<&Lexeme> = Vec::new();
    for l in before {
        if is_punctuation(text, l, &['}']) {
            stack.pop();
            statement.clear();
        } else if is_punctuation(text, l, &[';']) {
            statement.clear();
        } else if is_punctuation(text, l, &['{']) {
            let words: Vec<&str> = statement
                .iter()
                .filter_map(|l| match &l.kind {
                    LexemeKind::Word(w) => Some(w.as_str()),
                    _ => None,
                })
                .collect();
            let arrow = statement.iter().any(|l| is_arrow(text, l));
            stack.push(block(stack.last().copied(), &words, arrow));
            statement.clear();
        } else {
            if statement.last().is_some_and(|p| p.end.0 != l.start.0) {
                statement.clear();
            }
            statement.push(l);
        }
    }
    stack
}

/// What the block is that opens after `words`, inside `parent`.
fn block(parent: Option<Block>, words: &[&str], arrow: bool) -> Block {
    let first = words.first().copied().unwrap_or_default();
    match (parent, first) {
        (None, "specification") => Block::Specification,
        (None, "likec4lib") => Block::Library,
        (Some(Block::Library), "icons") => Block::Icons,
        (None, "model") => Block::Model,
        (None, "deployment") => Block::Deployment,
        (None, "views") => Block::Views,
        (None, "global") => Block::Global,
        (None, _) => Block::Other,
        (_, "metadata") => Block::Other,
        (Some(Block::Global), "styleGroup") => Block::Global,
        (Some(Block::Global), "predicateGroup") => Block::ViewBody,
        (Some(Block::Global), "dynamicPredicateGroup") => Block::DynamicBody,
        (_, "style") => Block::Style,
        (Some(Block::Specification), "relationship") => Block::RelationBody,
        (Some(Block::Specification), "element" | "deploymentNode") => Block::KindBody,
        (Some(Block::Views), _) if words.contains(&"dynamic") => Block::DynamicBody,
        (Some(Block::Views), "deployment") => Block::DeploymentViewBody,
        (Some(Block::Views), "view") => Block::ViewBody,
        (Some(Block::ViewBody | Block::DeploymentViewBody), "rank") => Block::Rank,
        (Some(Block::Group | Block::ViewBody | Block::DeploymentViewBody), "group") => Block::Group,
        (Some(Block::Group | Block::ViewBody | Block::DeploymentViewBody | Block::DynamicBody), _)
            if words.last() == Some(&"with") =>
        {
            Block::With
        }
        (Some(Block::DynamicBody), word) if StepWord::parse(word).is_some() => Block::DynamicBody,
        (
            Some(
                Block::DynamicBody | Block::Model | Block::ElementBody | Block::Deployment | Block::NodeBody,
            ),
            _,
        ) if arrow => Block::RelationBody,
        (Some(Block::Model | Block::ElementBody), _) => Block::ElementBody,
        (Some(Block::Deployment | Block::NodeBody), _) => Block::NodeBody,
        _ => Block::Other,
    }
}

/// The suggestions, gathered.
struct Out<'a> {
    model: &'a Model,
    found: Vec<Completion>,
}

impl Out<'_> {
    fn after_dot(&mut self, statement: &[&Lexeme], dot: &Lexeme, of: TreeKind) {
        let path = dotted(statement, dot);
        match path.as_slice() {
            [] => {}
            ["element" | "source" | "target"] => self.words(&["kind", "tag"], CompletionKind::Property),
            ["metadata"] => {}
            _ => {
                // An instance is of an element of the model, wherever it
                // is written.
                let instance_of = statement.iter().any(|l| word(l) == Some("instanceOf"));
                self.inside(if instance_of { TreeKind::Logical } else { of }, &path.join("."));
            }
        }
    }

    /// Inside a rank block, each comma starts another selector.
    fn rank(&mut self, text: &str, statement: &[&Lexeme], of: TreeKind) {
        if statement.is_empty() || statement.last().is_some_and(|l| is_punctuation(text, l, &[','])) {
            self.elements(self.model.tree(of));
            if of == TreeKind::Logical {
                self.words(&["element"], CompletionKind::Keyword);
            }
        } else if let [.., kind, op] = statement
            && of == TreeKind::Logical
            && word(kind) == Some("kind")
            && matches!(written(text, op), "=" | "!=" | "!==")
        {
            self.kinds(of);
        }
    }

    /// After `name =`: what kind it is.
    fn named(&mut self, block: Option<Block>) {
        match block {
            Some(Block::Model | Block::ElementBody) => self.kinds(TreeKind::Logical),
            Some(Block::Deployment | Block::NodeBody) => {
                self.kinds(TreeKind::Deployment);
                self.words(&["instanceOf"], CompletionKind::Keyword);
            }
            _ => {}
        }
    }

    /// What a statement in a block can begin with.
    fn begins(&mut self, block: Option<Block>, of: TreeKind) {
        let tree = self.model.tree(of);
        match block {
            None => self.words(
                &["specification", "model", "deployment", "views", "global", "likec4lib"],
                CompletionKind::Keyword,
            ),
            Some(Block::Library) => self.words(&["icons"], CompletionKind::Keyword),
            Some(Block::Icons) => {
                for group in c4_model::ICON_COLLECTIONS {
                    self.add(&format!("{group}:"), CompletionKind::Value, String::new());
                }
            }
            Some(Block::Specification) => {
                self.words(&["element", "deploymentNode", "relationship", "tag"], CompletionKind::Keyword);
                self.words(&["color"], CompletionKind::Property);
            }
            Some(Block::KindBody) => {
                self.words(DESCRIBED, CompletionKind::Property);
                self.words(&["style", "link", "metadata", "descriptionFile"], CompletionKind::Property);
            }
            Some(Block::Model) => {
                self.words(&["extend"], CompletionKind::Keyword);
                self.kinds(TreeKind::Logical);
                self.elements(tree);
            }
            Some(Block::ElementBody) => {
                self.words(DESCRIBED, CompletionKind::Property);
                self.words(
                    &["link", "icon", "metadata", "style", "descriptionFile"],
                    CompletionKind::Property,
                );
                self.words(&["this", "it"], CompletionKind::Keyword);
                self.kinds(TreeKind::Logical);
                self.elements(tree);
            }
            Some(Block::Deployment) => {
                self.words(&["extend"], CompletionKind::Keyword);
                self.kinds(TreeKind::Deployment);
                self.elements(tree);
            }
            Some(Block::NodeBody) => {
                self.words(DESCRIBED, CompletionKind::Property);
                self.words(&["link", "icon", "metadata", "style"], CompletionKind::Property);
                self.words(&["instanceOf"], CompletionKind::Keyword);
                self.kinds(TreeKind::Deployment);
                self.elements(tree);
            }
            Some(Block::RelationBody) => {
                self.words(&["title", "description", "technology", "notation"], CompletionKind::Property);
                self.words(
                    &["navigateTo", "link", "metadata", "style", "descriptionFile"],
                    CompletionKind::Property,
                );
                self.words(&["color", "line", "head", "tail", "multiple"], CompletionKind::Property);
            }
            Some(Block::Style) => self.words(STYLE, CompletionKind::Property),
            Some(Block::Views) => self.words(&["view", "dynamic", "deployment"], CompletionKind::Keyword),
            Some(Block::Group) => {
                self.words(
                    &["title", "color", "border", "opacity", "multiple", "size", "padding", "textSize"],
                    CompletionKind::Property,
                );
                self.words(&["include", "exclude", "group"], CompletionKind::Keyword);
                if of == TreeKind::Logical {
                    self.words(&["global"], CompletionKind::Keyword);
                }
            }
            Some(Block::ViewBody | Block::DeploymentViewBody) => {
                self.words(
                    &["title", "description", "descriptionFile", "link", "order", "routing"],
                    CompletionKind::Property,
                );
                self.words(
                    &["include", "exclude", "style", "autoLayout", "group", "rank", "global"],
                    CompletionKind::Keyword,
                );
            }
            Some(Block::DynamicBody) => {
                self.words(
                    &["title", "description", "descriptionFile", "link", "order", "routing"],
                    CompletionKind::Property,
                );
                self.words(&["include", "style", "autoLayout", "variant", "global"], CompletionKind::Keyword);
                self.words(StepWord::NAMES, CompletionKind::Keyword);
                self.elements(tree);
            }
            Some(Block::With) => {
                self.words(
                    &["title", "description", "notes", "technology", "notation"],
                    CompletionKind::Property,
                );
                self.words(STYLE, CompletionKind::Property);
                self.words(&["navigateTo", "line", "head", "tail"], CompletionKind::Property);
            }
            Some(Block::Global) => self.words(
                &["style", "styleGroup", "predicate", "predicateGroup", "dynamicPredicateGroup"],
                CompletionKind::Keyword,
            ),
            Some(Block::Rank | Block::Other) => {}
        }
    }

    fn add(&mut self, label: &str, kind: CompletionKind, detail: String) {
        if !self.found.iter().any(|c| c.label == label) {
            self.found.push(Completion { label: label.to_string(), kind, detail });
        }
    }

    fn words(&mut self, words: &[&str], kind: CompletionKind) {
        for word in words {
            self.add(word, kind, String::new());
        }
    }

    /// After `icon tech:` the editor replaces only the part after the colon.
    fn icon_values(&mut self, text: &str, statement: &[&Lexeme]) -> bool {
        let colon = |l: &Lexeme| is_punctuation(text, l, &[':']);
        let (key, group) = match statement {
            [.., key, group, end] if colon(end) && word(key) == Some("icon") => (key, word(group)),
            [.., key, sep, group, end] if colon(end) && colon(sep) => (key, word(group)),
            [.., key, end] if colon(end) => (key, None),
            [.., key] => (key, None),
            [] => return false,
        };
        if word(key) != Some("icon") {
            return false;
        }
        if group.is_none() {
            self.words(&["none"], CompletionKind::Value);
        }
        for icon in &self.model.library_icons {
            let Some((collection, name)) = icon.split_once(':') else { continue };
            if name.is_empty() || name == "bundle" {
                continue;
            }
            if group.is_none() || group == Some(collection) {
                self.add(
                    if group.is_some() { name } else { icon },
                    CompletionKind::Value,
                    "local icon".into(),
                );
            }
        }
        true
    }

    /// The theme's colors, and those the specification names.
    fn colors(&mut self) {
        self.words(THEME_COLORS, CompletionKind::Value);
        let model = self.model;
        for name in model.colors.keys() {
            self.add(name, CompletionKind::Value, "color".into());
        }
    }

    /// Every tag something has: its own, or its kind's.
    fn tags(&mut self) {
        let model = self.model;
        let mut tags: BTreeSet<&str> = BTreeSet::new();
        for tree in [&model.logical, &model.deployment] {
            tags.extend(tree.elements.iter().flat_map(|e| &e.tags).map(String::as_str));
            tags.extend(tree.relations.iter().flat_map(|r| &r.tags).map(String::as_str));
        }
        tags.extend(
            model.kinds.values().chain(model.node_kinds.values()).flat_map(|k| &k.tags).map(String::as_str),
        );
        // A lone `#`, being typed, is no tag.
        for tag in tags.into_iter().filter(|t| !t.is_empty()) {
            self.add(tag, CompletionKind::Tag, String::new());
        }
    }

    fn views(&mut self) {
        let model = self.model;
        for view in &model.views {
            let title = Some(view.path()).filter(|path| *path != view.id).unwrap_or_default();
            self.add(&view.id, CompletionKind::View, title);
        }
    }

    fn globals(&mut self, kind: GlobalKind) {
        let model = self.model;
        for name in model.global_names(kind) {
            self.add(name, CompletionKind::Global, String::new());
        }
    }

    /// The kinds of what a tree holds.
    fn kinds(&mut self, of: TreeKind) {
        let model = self.model;
        for (name, kind) in model.kinds_of(of) {
            let detail =
                if kind.notation.is_empty() { format!("{} kind", of.noun()) } else { kind.notation.clone() };
            self.add(name, CompletionKind::Kind, detail);
        }
    }

    fn relation_kinds(&mut self) {
        let model = self.model;
        for name in &model.relation_kinds {
            self.add(name, CompletionKind::Kind, "relationship kind".into());
        }
    }

    fn element(&mut self, tree: &Tree, i: usize, label: &str) {
        let el = &tree.elements[i];
        let detail = if el.title.is_empty() || el.title == el.name {
            el.kind.clone()
        } else {
            format!("{} · {}", el.kind, el.title)
        };
        self.add(label, CompletionKind::Element, detail);
    }

    /// Every element of a tree, by its full name: that is one it can be
    /// written by anywhere.
    fn elements(&mut self, tree: &Tree) {
        for i in 0..tree.elements.len() {
            let id = &tree.elements[i].fqn;
            // Imported IDs include the project, but references start at the imported root.
            let name =
                id.strip_prefix('@').and_then(|s| s.split_once('.')).map_or(id.as_str(), |(_, name)| name);
            self.element(tree, i, name);
        }
    }

    /// What is inside whatever `path` names: its full name, or the end
    /// of it, as a name written inside another may be.
    fn inside(&mut self, of: TreeKind, path: &str) {
        let model = self.model;
        let tree = model.tree(of);
        if of == TreeKind::Deployment
            && let Some(base) = model.deployed_element(path)
        {
            for &child in &model.elements[base].children {
                self.element(&model.logical, child, &model.elements[child].name);
            }
        }
        let ending = format!(".{path}");
        for parent in tree.elements.iter().filter(|e| e.fqn == path || e.fqn.ends_with(&ending)) {
            for &child in &parent.children {
                self.element(tree, child, &tree.elements[child].name);
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/complete.rs"]
mod tests;
