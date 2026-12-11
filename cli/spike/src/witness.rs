//! What the traces say of the model: which of its relationships they saw,
//! which they would have seen and did not, and what they saw that it does
//! not have.
//!
//! An element says which service it is in the traces with
//! `metadata { otel '<service.name>' }`. The traces know such an element,
//! what is inside it and what is around it, and nothing else: of a person,
//! or of something that reports no spans, they cannot say that a call did
//! not happen.

use std::collections::{BTreeMap, BTreeSet};

use c4_model::{Model, Relation};

/// The metadata key an element gives its name in the traces with.
pub const KEY: &str = "otel";

/// How many relationships may lie between two services for a call from one
/// to the other to be the model's: `orders -> events -> fulfilment` is two.
const MAX_HOPS: usize = 3;

/// The calls from one service to another, as a tracing backend counts them.
#[derive(Debug, Clone)]
pub struct Call {
    pub from: String,
    pub to: String,
    pub count: u64,
}

/// What the traces say of a relationship the model has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// They saw calls it accounts for: this many.
    Seen(u64),
    /// They know both its ends, and saw no call between them.
    Unseen,
    /// They could not have seen it: an end is nothing they know of, or
    /// both ends are inside one service.
    Untraced,
}

impl Verdict {
    /// The tag a relationship is given for it.
    pub fn tag(self) -> &'static str {
        match self {
            Verdict::Seen(_) => "seen",
            Verdict::Unseen => "unseen",
            Verdict::Untraced => "untraced",
        }
    }
}

/// One end of a call.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    /// The element that says it is that service.
    Element(usize),
    /// A service no element says it is, by its name in the traces.
    Unclaimed(String),
}

/// Calls the model has no relationship for.
#[derive(Debug, Clone)]
pub struct Unmodelled {
    pub from: End,
    pub to: End,
    pub count: u64,
}

#[derive(Debug)]
pub struct Findings {
    /// Of each relationship, by its place in the model.
    pub verdicts: Vec<Verdict>,
    pub unmodelled: Vec<Unmodelled>,
    /// The services no element says it is, each once.
    pub unclaimed: BTreeSet<String>,
}

impl Findings {
    /// How many relationships the traces saw, did not see, and cannot tell.
    pub fn tally(&self) -> [usize; 3] {
        let count = |tag: &str| self.verdicts.iter().filter(|v| v.tag() == tag).count();
        [Verdict::Seen(0), Verdict::Unseen, Verdict::Untraced].map(|v| count(v.tag()))
    }
}

struct Witness<'a> {
    model: &'a Model,
    /// The element each service is, by the service's name.
    claims: BTreeMap<&'a str, usize>,
    /// Those elements.
    known: BTreeSet<usize>,
}

impl<'a> Witness<'a> {
    fn new(model: &'a Model) -> Witness<'a> {
        let mut claims = BTreeMap::new();
        for (i, el) in model.elements.iter().enumerate() {
            for (_, service) in el.metadata.iter().filter(|(key, _)| key == KEY) {
                claims.insert(service.as_str(), i);
            }
        }
        let known = claims.values().copied().collect();
        Witness { model, claims, known }
    }

    /// Whether two elements are one thing at some level: the same one, or
    /// one inside the other.
    fn same(&self, a: usize, b: usize) -> bool {
        self.model.is_ancestor_or_self(a, b) || self.model.is_ancestor_or_self(b, a)
    }

    /// Whether the traces know nothing of an element: no service is it, is
    /// around it or is inside it.
    fn blind(&self, x: usize) -> bool {
        !self.known.iter().any(|&k| self.same(k, x))
    }

    /// Whether both ends of a relationship are inside one service, where
    /// no span is made of what goes between them.
    fn inside_one(&self, rel: &Relation) -> bool {
        let model = self.model;
        self.known
            .iter()
            .any(|&k| model.is_ancestor_or_self(k, rel.source) && model.is_ancestor_or_self(k, rel.target))
    }

    fn end(&self, service: &str) -> End {
        match self.claims.get(service) {
            Some(&i) => End::Element(i),
            None => End::Unclaimed(service.to_string()),
        }
    }

    /// The relationships that account for calls from one service's element
    /// to another's: one between them at any level, or several in a row
    /// through things the traces cannot see (a queue, say, when the
    /// backend draws the producer calling the consumer).
    fn explain(&self, a: usize, b: usize) -> BTreeSet<usize> {
        let mut on = BTreeSet::new();
        self.walk(&|x| self.same(x, a), b, &mut Vec::new(), &mut on);
        on
    }

    fn walk(&self, from: &dyn Fn(usize) -> bool, to: usize, path: &mut Vec<usize>, on: &mut BTreeSet<usize>) {
        for (i, rel) in self.model.relations.iter().enumerate() {
            if path.contains(&i) {
                continue;
            }
            // One that goes both ways is as much one from its target.
            let ways = [(rel.source, rel.target), (rel.target, rel.source)];
            for (source, target) in ways.into_iter().take(if rel.both { 2 } else { 1 }) {
                if !from(source) {
                    continue;
                }
                path.push(i);
                if self.same(target, to) {
                    on.extend(path.iter().copied());
                } else if self.blind(target) && path.len() < MAX_HOPS {
                    self.walk(&|x| self.model.is_ancestor_or_self(target, x), to, path, on);
                }
                path.pop();
            }
        }
    }
}

/// What the traces say of the model.
pub fn findings(model: &Model, calls: &[Call]) -> Findings {
    let witness = Witness::new(model);
    let mut seen: Vec<Option<u64>> = vec![None; model.relations.len()];
    let mut unmodelled = Vec::new();
    for call in calls {
        let (from, to) = (witness.end(&call.from), witness.end(&call.to));
        if let (End::Element(a), End::Element(b)) = (&from, &to) {
            // Two names for one thing, as the model has it.
            if witness.same(*a, *b) {
                continue;
            }
            let on = witness.explain(*a, *b);
            for &i in &on {
                seen[i] = Some(seen[i].unwrap_or(0) + call.count);
            }
            if !on.is_empty() {
                continue;
            }
        }
        unmodelled.push(Unmodelled { from, to, count: call.count });
    }
    let verdicts = model
        .relations
        .iter()
        .zip(&seen)
        .map(|(rel, seen)| match seen {
            Some(calls) => Verdict::Seen(*calls),
            None if witness.blind(rel.source) || witness.blind(rel.target) || witness.inside_one(rel) => {
                Verdict::Untraced
            }
            None => Verdict::Unseen,
        })
        .collect();
    let unclaimed = unmodelled
        .iter()
        .flat_map(|u| [&u.from, &u.to])
        .filter_map(|end| match end {
            End::Unclaimed(service) => Some(service.clone()),
            End::Element(_) => None,
        })
        .collect();
    Findings { verdicts, unmodelled, unclaimed }
}
