//! The views: each one written, what it extends, its rules and its steps,
//! and the views nobody wrote.

use crate::ast::{self, GlobalKind, Ref, StepWord, ViewDef, ViewRule};
use crate::lexer::Span;
use crate::model::{Step, View};
use crate::style::RelationStyle;
use crate::view::{Branch, FragmentKind, Predicate, Rule, ViewFragment, ViewSection};

use super::{Builder, Scope, TreeKind, links, tidy};
use crate::text::tidy_text;

/// Which step comes next: `3`, or `3.1`, `3.2` for those at once.
#[derive(Default)]
struct Numbers {
    count: u32,
    /// In a `parallel`: how many of its steps there have been.
    part: Option<u32>,
}

impl Numbers {
    /// What the next step is called, if it turns out to be one.
    fn next(&self) -> String {
        match self.part {
            Some(0) => format!("{}.1", self.count + 1),
            Some(part) => format!("{}.{}", self.count, part + 1),
            None => (self.count + 1).to_string(),
        }
    }

    /// It was one.
    fn taken(&mut self) {
        match &mut self.part {
            Some(part) => {
                if *part == 0 {
                    self.count += 1;
                }
                *part += 1;
            }
            None => self.count += 1,
        }
    }
}

/// Takes every `global` rule out, from groups too, noting where each was.
fn without_globals(rules: &mut Vec<ViewRule>, found: &mut Vec<Span>) {
    rules.retain_mut(|rule| match rule {
        ViewRule::Global { span, .. } => {
            found.push(*span);
            false
        }
        ViewRule::Group { rules, .. } => {
            without_globals(rules, found);
            true
        }
        _ => true,
    });
}

/// What the views that extend another leave unsaid, by their places among
/// the views, in order: as in LikeC4, they say what that one says.
#[derive(Default)]
struct Unsaid {
    /// No title, and no folder of their own: called what it is, in its
    /// folder.
    title: Vec<usize>,
    /// No description, nor a file of one.
    description: Vec<usize>,
}

impl Unsaid {
    /// Notes what the view at `at`, as written in a `views` block of
    /// `folder`, leaves unsaid, if it extends another.
    fn note(&mut self, at: usize, def: &ViewDef, folder: &str) {
        if def.extends.is_none() {
            return;
        }
        if def.title.is_none() && folders(folder).is_empty() {
            self.title.push(at);
        }
        if def.description.is_none() && def.description_file.is_none() {
            self.description.push(at);
        }
    }
}

/// The parts of a path of folders, as LikeC4 reads a view's title and the
/// folder of a `views "…"` block: split at each `/`, each part trimmed and
/// on one line, and empty ones left out. A `\/` is a slash in a part's
/// name.
fn folders(path: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        let part = parts.last_mut().expect("one part at least");
        match c {
            '\\' => part.push(chars.next_if_eq(&'/').unwrap_or('\\')),
            '/' => parts.push(String::new()),
            c => part.push(c),
        }
    }
    parts
        .iter()
        .map(|p| p.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect()
}

impl Builder<'_> {
    /// What each `global` names.
    pub(super) fn globals(&mut self, files: &[ast::File]) {
        for file in files {
            for global in &file.globals {
                let what = global.kind.noun();
                let key = (global.kind, global.name.clone());
                if self.model.globals.contains_key(&key) {
                    self.error(global.span, format!("There is already a global {what} '{}'.", global.name));
                    continue;
                }
                let rules = global.rules.iter().map(|rule| self.rule(rule, Scope::ELEMENTS)).collect();
                self.model.globals.insert(key, rules);
            }
        }
    }

    /// Every view written, with its rules read.
    pub(super) fn views(&mut self, files: &[ast::File]) {
        // Every view, then what each extends, and only then their rules: what a
        // rule names is looked for from the element its view is of, which a
        // view that extends another may have from that one.
        let mut written: Vec<Vec<(usize, &ViewDef)>> = Vec::new();
        let mut unsaid = Unsaid::default();
        for file in files {
            let mut views = Vec::new();
            for def in &file.views {
                let folder = &file.views_blocks[def.block].folder;
                if let Some(at) = self.view(def, folder) {
                    views.push((at, def));
                    unsaid.note(at, def, folder);
                }
            }
            written.push(views);
        }
        self.extends(&unsaid);
        for (file, views) in files.iter().zip(&written) {
            // What each `views` block says of all its views.
            let shared: Vec<Vec<Rule>> = file
                .views_blocks
                .iter()
                .map(|block| block.styles.iter().map(|rule| self.rule(rule, Scope::ELEMENTS)).collect())
                .collect();
            for &(at, def) in views {
                self.view_rules(at, def, &shared[def.block]);
            }
        }
    }

    /// The views nobody wrote: a landscape if there is no view at all, and
    /// one of each element that has something inside it and no view.
    pub(super) fn generated_views(&mut self) {
        if self.model.views.is_empty() && !self.model.elements.is_empty() {
            self.model.views.push(View::of_everything("index".into(), "Landscape".into(), None));
        }
        // Anything with something inside it can be looked into, whether or not
        // someone wrote a view of it: a model scraped together from a hundred
        // repositories is explored by going in, one level at a time.
        for i in 0..self.model.elements.len() {
            let el = &self.model.elements[i];
            if el.children.is_empty() || self.model.views.iter().any(|v| v.of == Some(i)) {
                continue;
            }
            let mut id = el.fqn.replace('.', "_");
            while self.model.view_def(&id).is_some() {
                id.push('_');
            }
            let view = View::of_everything(id, el.title.clone(), Some(i));
            self.model.generated_views.push(view);
        }
    }

    /// A view as it is written, but for its rules (see `view_rules`): its
    /// place among the views, unless it cannot be one of them. `folder` is
    /// that of the `views` block it is in.
    fn view(&mut self, def: &ViewDef, folder: &str) -> Option<usize> {
        let of = match &def.of {
            Some(reference) => Some(self.find(reference, Scope::ELEMENTS)?),
            None => None,
        };
        let id = match (&def.id, of) {
            (Some(id), _) => id.clone(),
            // An unnamed view is named after what it shows.
            (None, Some(i)) => self.model.elements[i].fqn.replace('.', "_"),
            (None, None) => "index".to_string(),
        };
        if self.model.views.iter().any(|v| v.id == id) {
            self.error(def.span, format!("There is already a view '{id}'."));
            return None;
        }
        // A title is a path, its last part what the view is called.
        let mut path: Vec<String> = def.title.as_deref().map(folders).unwrap_or_default();
        let title = match (path.pop(), of) {
            (Some(title), _) => title,
            (None, Some(i)) => self.model.elements[i].title.clone(),
            (None, None) if id == "index" && !def.kind.is_deployment() => "Landscape".to_string(),
            (None, None) => id.clone(),
        };
        let folder = folders(folder).into_iter().chain(path).collect();
        let mut steps = Vec::new();
        let mut fragments = Vec::new();
        self.step_items(&def.steps, &mut steps, &mut fragments, &mut Numbers::default(), None, 0);
        // A block none of whose steps could be read is not there.
        for fragment in &mut fragments {
            fragment.sections.retain(|s| s.first < s.end);
        }
        fragments.retain(|f| !f.sections.is_empty());
        let mut description = def.description.clone();
        if description.is_none()
            && let Some((path, span)) = &def.description_file
        {
            description = self.description_file(path, *span);
        }
        self.model.views.push(View {
            id,
            title,
            folder,
            description: tidy_text(description.as_ref()),
            links: links(&def.links).collect(),
            of,
            origin: Some(self.origin(def.span, def.end)),
            shared: Vec::new(),
            rules: Vec::new(),
            extends: def.extends.clone(),
            kind: def.kind,
            steps,
            fragments,
            include_ancestors: def.include_ancestors,
        });
        Some(self.model.views.len() - 1)
    }

    /// The element a name in a deployment view's `rank` means, if it means
    /// one: what names no node or instance there, or names only one of its
    /// instances by the element's own name, as an unnamed `instanceOf`
    /// is called, which stands for all of them.
    fn ranks_element(&self, target: &Ref, scope: Scope) -> Option<usize> {
        let element = self.model.logical.resolve(&target.parts, None)?;
        match self.model.deployment.resolve(&target.parts, scope.inside) {
            None => Some(element),
            Some(d)
                if target.parts.len() == 1
                    && self.model.deployment.elements[d].instance_of == Some(element) =>
            {
                Some(element)
            }
            Some(_) => None,
        }
    }

    /// Every instance of an element, by its full name, as if written where
    /// the element is named.
    fn instances_of(&self, element: usize, span: Span) -> Vec<Ref> {
        let tree = &self.model.deployment;
        tree.elements
            .iter()
            .filter(|d| d.instance_of == Some(element))
            .map(|d| {
                let parts: Vec<String> = d.fqn.split('.').map(str::to_string).collect();
                Ref { spans: vec![span; parts.len()], parts, span }
            })
            .collect()
    }

    /// The rules of the view at `at`, once every view is known and has
    /// what it extends: each name in them is looked for from the element
    /// the view is of, as it will be when the view is computed.
    fn view_rules(&mut self, at: usize, def: &ViewDef, shared: &[Rule]) {
        // What a `views` block says of all its views, and what `global`
        // blocks name, are about elements: LikeC4 has neither in a
        // deployment view.
        let mut rules = def.rules.clone();
        let mut shared = shared;
        if def.kind.is_deployment() {
            shared = &[];
            let mut found = Vec::new();
            without_globals(&mut rules, &mut found);
            for span in found {
                self.warn(span, "LikeC4 has no global styles or predicates in a deployment view: this one is ignored. Write its rules in the view.".into(),
                );
            }
        }
        let scope = Scope { tree: def.kind.tree(), inside: self.model.views[at].of };
        let rules: Vec<Rule> = rules.iter().map(|rule| self.rule(rule, scope)).collect();
        let view = &mut self.model.views[at];
        view.shared = shared.to_vec();
        view.rules = rules;
    }

    /// The steps written in `items`, in order, and the blocks they are in.
    /// `inside` is the block the items are written in (its kind, and its
    /// place in `fragments`), `depth` how many blocks that is inside.
    fn step_items(
        &mut self,
        items: &[ast::StepItem],
        steps: &mut Vec<Step>,
        fragments: &mut Vec<ViewFragment>,
        numbers: &mut Numbers,
        inside: Option<(Option<FragmentKind>, usize)>,
        depth: usize,
    ) {
        const ONLY_BRANCHES: &str = "Only 'when' and 'else' go in an 'alt': write this inside one of them, as in alt { when 'ok' { a -> b } else { a -> c } }.";
        let alt = inside.filter(|(kind, _)| *kind == Some(FragmentKind::Alt)).map(|(_, at)| at);
        // The `try` a `catch` or `finally` written next carries on.
        let mut trying: Option<usize> = None;
        for item in items {
            let from = steps.len();
            let block = match item {
                ast::StepItem::One(def) => {
                    trying = None;
                    if let Some(step) = self.step(def, numbers.next()) {
                        numbers.taken();
                        steps.push(step);
                    }
                    // Still drawn, as a part of the `alt` with no name.
                    if let Some(alt) = alt {
                        self.error(def.span, ONLY_BRANCHES.into());
                        fragments[alt].sections.push(ViewSection::plain(from, steps.len()));
                    }
                    continue;
                }
                ast::StepItem::Block(block) => block,
            };
            let word = block.word;
            let title = tidy(block.title.as_deref().unwrap_or_default());
            let section =
                || ViewSection { branch: Branch::of(word), title: title.clone(), first: from, end: from };
            // Where its steps go: a part of the block it is in or follows,
            // or a block of its own.
            let (fragment, own) = match (word, alt, trying) {
                (StepWord::When | StepWord::Else, Some(alt), _) => {
                    fragments[alt].sections.push(section());
                    (alt, false)
                }
                (StepWord::Catch | StepWord::Finally, None, Some(tried)) => {
                    fragments[tried].sections.push(section());
                    (tried, false)
                }
                _ => {
                    match word {
                        _ if alt.is_some() => self.error(block.span, ONLY_BRANCHES.into()),
                        StepWord::When | StepWord::Else => self.error(
                            block.span,
                            format!("'{}' is a branch of 'alt': write it inside 'alt {{ }}', or use 'opt' for steps that only sometimes happen.", word.name()),
                        ),
                        StepWord::Catch | StepWord::Finally => self.error(
                            block.span,
                            format!("'{}' carries on a 'try': write it right after the '}}' of a 'try {{ }}'.", word.name()),
                        ),
                        StepWord::Parallel if matches!(inside, Some((Some(FragmentKind::Parallel), _))) => self.error(
                            block.span,
                            "A 'parallel' block cannot be directly inside another: its steps already happen at once. Take the inner 'parallel' away.".into(),
                        ),
                        _ => {}
                    }
                    // A branch that is astray is drawn as steps that only
                    // sometimes happen, which is what it means.
                    let kind = FragmentKind::of(word).unwrap_or(FragmentKind::Opt);
                    // An `alt` has only its branches' parts.
                    // A branch astray starts the block it is drawn as: no word.
                    let first = ViewSection { branch: None, ..section() };
                    let sections = if kind == FragmentKind::Alt { Vec::new() } else { vec![first] };
                    fragments.push(ViewFragment { kind, depth, sections });
                    (fragments.len() - 1, true)
                }
            };
            let kind = fragments[fragment].kind;
            trying = (kind == FragmentKind::Try).then_some(fragment);
            // The steps of a `parallel` share a number: `3.1`, `3.2`.
            let together = kind == FragmentKind::Parallel && numbers.part.is_none();
            if together {
                numbers.part = Some(0);
            }
            // What is in a branch is one block deeper than its `alt`.
            let deeper = fragments[fragment].depth + 1;
            // What is written in a branch is in the branch, not in its `alt`.
            let around = own.then_some(kind);
            self.step_items(&block.items, steps, fragments, numbers, Some((around, fragment)), deeper);
            if together {
                numbers.part = None;
            }
            // The part these steps went to ends here. (An `alt`'s parts
            // are its branches', which ended as each was read.)
            if !(own && kind == FragmentKind::Alt)
                && let Some(last) = fragments[fragment].sections.last_mut()
            {
                last.end = steps.len();
            }
            // Something astray in an `alt` is a part of it all the same.
            if own && let Some(alt) = alt {
                fragments[alt].sections.push(ViewSection::plain(from, steps.len()));
            }
        }
    }

    /// A step's ends and looks. Said like the relationship the model has
    /// between the two, unless the step says otherwise.
    fn step(&mut self, def: &ast::StepDef, number: String) -> Option<Step> {
        let source = self.find(&def.source, Scope::ELEMENTS);
        let target = self.find(&def.target, Scope::ELEMENTS);
        let (source, target) = (source?, target?);
        // To itself is a step (something it does by itself); to what it is
        // part of, or contains, is not.
        if self.model.is_ancestor(source, target) || self.model.is_ancestor(target, source) {
            self.error(def.span, "A step cannot go between an element and something inside it: name two elements side by side, or one twice for a step it takes alone.".into());
            return None;
        }
        // An answer going back is not the relationship that goes forward.
        let modelled = (!def.backward)
            .then(|| {
                let exact = self.model.relations.iter().find(|r| r.source == source && r.target == target);
                // Nothing inside an element speaks for a step it takes alone.
                exact.or_else(|| {
                    self.model
                        .relations
                        .iter()
                        .filter(|_| source != target)
                        .find(|r| self.model.joins(r, source, target))
                })
            })
            .flatten();
        let (mut style, mut title, mut technology, mut notation) = match modelled {
            Some(r) => (r.style.clone(), r.title.clone(), r.technology.clone(), r.notation.clone()),
            None => (RelationStyle::default(), String::new(), String::new(), String::new()),
        };
        let modelled_goes_to = modelled.and_then(|r| r.navigate_to.clone());
        if let Some(kind) = &def.kind {
            match self.rel_kinds.get(kind) {
                Some(spec) => {
                    style = spec.style.clone();
                    if let Some(t) = &spec.words.technology {
                        technology = t.clone();
                    }
                    notation = spec.words.notation.clone().unwrap_or_default();
                }
                None => self.error(
                    def.span,
                    format!(
                        "Unknown relationship kind '{kind}'. Add it: specification {{ relationship {kind} }}."
                    ),
                ),
            }
        }
        self.relation_patch(&def.style).apply(&mut style);
        let navigate_to = self.goes_to(&def.style).or(modelled_goes_to);
        if let Some(t) = &def.title {
            title = tidy(t);
        }
        if let Some(t) = &def.technology {
            technology = tidy(t);
        }
        Some(Step {
            number,
            source,
            target,
            title,
            technology,
            notes: tidy_text(def.notes.as_ref()),
            metadata: def.metadata.clone(),
            notation,
            style,
            navigate_to,
        })
    }

    /// A view's rule as the model keeps it: what its `style { }` and
    /// `with { }` say read once, here, and every name in it looked for, so a
    /// typo is reported where it is written rather than silently showing
    /// nothing.
    fn rule(&mut self, rule: &ViewRule, scope: Scope) -> Rule {
        match rule {
            ViewRule::Include(predicates) => {
                Rule::Include(predicates.iter().map(|p| self.predicate(p, scope)).collect())
            }
            ViewRule::Exclude(predicates) => {
                Rule::Exclude(predicates.iter().map(|p| self.predicate(p, scope)).collect())
            }
            ViewRule::Style { targets, style } => {
                let style = self.element_patch(style);
                for target in targets {
                    self.named(target, scope);
                }
                Rule::Style { targets: targets.clone(), style }
            }
            ViewRule::AutoLayout { direction, rank_gap, node_gap } => {
                Rule::AutoLayout { direction: *direction, rank_gap: *rank_gap, node_gap: *node_gap }
            }
            ViewRule::Group { title, style, rules } => {
                if let Some((.., span)) =
                    style.0.iter().find(|(key, value, _)| key == "multiple" && value == "true")
                {
                    self.warn(
                        *span,
                        "'multiple' on a group is not supported yet; its frame is drawn once.".into(),
                    );
                }
                for (key, _, span) in
                    style.0.iter().filter(|(key, ..)| ["size", "padding", "textSize"].contains(&key.as_str()))
                {
                    self.warn(
                        *span,
                        format!("'{key}' on a group is not supported yet; its frame is drawn the same size as any other."),
                    );
                }
                let style = self.element_patch(style);
                let mut inside = Vec::new();
                for inner in rules {
                    if let ViewRule::Global { kind: GlobalKind::Style, span, .. } = inner {
                        self.error(
                            *span,
                            "A group holds what it includes: use 'global predicate' here, and 'global style' in the view itself.".into(),
                        );
                        continue;
                    }
                    inside.push(self.rule(inner, scope));
                }
                Rule::Group { title: title.clone(), style, rules: inside }
            }
            ViewRule::Rank { rank, targets } => {
                let mut named = Vec::new();
                for target in targets {
                    // LikeC4 takes an element here to mean its instances.
                    if scope.tree == TreeKind::Deployment
                        && let Some(element) = self.ranks_element(target, scope)
                    {
                        self.refer(TreeKind::Logical, target, element);
                        let instances = self.instances_of(element, target.span);
                        if instances.is_empty() {
                            self.warn(
                                target.span,
                                format!(
                                    "'{}' has no instance of its own: in a deployment view, 'rank' puts an element's instances in a row. Name the instances to put in it, or deploy it with 'instanceOf'.",
                                    target.text()
                                ),
                            );
                        }
                        named.extend(instances);
                        continue;
                    }
                    self.find(target, scope);
                    named.push(target.clone());
                }
                Rule::Rank { rank: *rank, targets: named }
            }
            ViewRule::Global { name, kind, span } => {
                if !self.model.globals.contains_key(&(*kind, name.clone())) {
                    let what = kind.noun();
                    let known: Vec<&str> = self.model.global_names(*kind).collect();
                    let hint = if known.is_empty() {
                        "Define it in a 'global { }' block.".to_string()
                    } else {
                        format!("The ones defined are: {}.", known.join(", "))
                    };
                    self.error(*span, format!("There is no global {what} '{name}'. {hint}"));
                }
                Rule::Global { name: name.clone(), kind: *kind }
            }
        }
    }

    fn predicate(&mut self, predicate: &ast::Predicate, scope: Scope) -> Predicate {
        use ast::RelExpr;
        match predicate {
            ast::Predicate::Element { expr, cond, with } => {
                let with = self.element_with(with);
                self.named(expr, scope);
                Predicate::Element { expr: expr.clone(), cond: cond.clone(), with }
            }
            ast::Predicate::Relation(rel, cond, with) => {
                let with = self.relation_with(with);
                match rel {
                    RelExpr::Direct(a, b) => {
                        self.named(a, scope);
                        self.named(b, scope);
                    }
                    RelExpr::Incoming(e) | RelExpr::Outgoing(e) | RelExpr::InOut(e) => self.named(e, scope),
                }
                Predicate::Relation { rel: rel.clone(), cond: cond.clone(), with }
            }
        }
    }

    /// Looks for the element an expression names, if it names one.
    fn named(&mut self, expr: &ast::ElementExpr, scope: Scope) {
        use ast::ElementExpr as E;
        match expr {
            E::Ref(r) | E::Children(r) | E::Descendants(r) | E::Expanded(r) => {
                self.find(r, scope);
            }
            E::Wildcard | E::Kind { .. } | E::Tag { .. } => {}
        }
    }

    /// `view b extends a`: b shows what a does, then applies its own rules
    /// (the rules are joined when the view is computed). Here: check the
    /// base exists, and give each view what it has of its base, the base
    /// first, so that what a view has comes down a chain of them. A view in
    /// a cycle of them has nothing of the others.
    fn extends(&mut self, unsaid: &Unsaid) {
        let mut done = vec![false; self.model.views.len()];
        for i in 0..self.model.views.len() {
            // From this view down to one done, one that extends none, or
            // one already on the way: a cycle.
            let mut chain = Vec::new();
            let mut at = Some(i);
            while let Some(v) = at.filter(|&v| !done[v] && !chain.contains(&v)) {
                chain.push(v);
                at = self.base(v);
            }
            let cycle = at.and_then(|v| chain.iter().position(|&c| c == v));
            for (k, &v) in chain.iter().enumerate().rev() {
                if cycle.is_none_or(|from| k < from) {
                    self.take_from_base(v, unsaid);
                }
                done[v] = true;
            }
        }
        for i in 0..self.model.views.len() {
            let Some((base, span)) = self.model.views[i].extends.clone() else { continue };
            if self.model.view_def(&base).is_none() {
                let id = self.model.views[i].id.clone();
                self.error(span, format!("The view '{id}' extends '{base}', which does not exist."));
            }
        }
    }
    /// The place of the view that the view at `at` extends, if it exists.
    fn base(&self, at: usize) -> Option<usize> {
        let (base, _) = self.model.views[at].extends.as_ref()?;
        self.model.views.iter().position(|v| v.id == *base)
    }

    /// What the view at `at` has of the one it extends, which has all it
    /// will have: what it is a view of, and what it leaves unsaid, as in
    /// LikeC4; the base's links before its own.
    fn take_from_base(&mut self, at: usize, unsaid: &Unsaid) {
        let Some(base) = self.base(at) else { return };
        let base = &self.model.views[base];
        let (of, folder, title) = (base.of, base.folder.clone(), base.title.clone());
        let (description, mut links) = (base.description.clone(), base.links.clone());
        let view = &mut self.model.views[at];
        if view.of.is_none() {
            view.of = of;
        }
        if unsaid.title.binary_search(&at).is_ok() {
            (view.folder, view.title) = (folder, title);
        }
        if unsaid.description.binary_search(&at).is_ok() {
            view.description = description;
        }
        links.append(&mut view.links);
        view.links = links;
    }
}
