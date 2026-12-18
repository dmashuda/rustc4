//! Plan on box geometry first. Spend the routing budget on a finalist,
//! then repair conflicts without repeating the placement search.
use c4_layout::{
    Diagram, Options, Point,
    planning::{self, Draft, Packing, Ports, Problem},
};
use c4_model::ComputedView;
use std::collections::BTreeMap;

pub fn layout_with(view: &ComputedView, colors: &BTreeMap<String, String>, options: Options) -> Diagram {
    c4_layout::layout_using(view, colors, options, plan)
}

fn plan(problem: Problem<'_>) -> Diagram {
    // Pairwise conflict tests are deliberately limited to small graphs.
    let ranked = problem.rank();
    let links = problem.edge_count();
    if links > 64 {
        return ranked.flow(Ports::Direct).draw();
    }
    if links < 2 {
        return ranked.flow(Ports::Spread).draw();
    }
    let groups = problem.groups();
    let mut choices = Vec::new();
    if groups > 0 {
        for packing in [Packing::Columns, Packing::Compact, Packing::Balance, Packing::Local] {
            if let Some(draft) = ranked.pack(packing) {
                choices.push(Candidate::new(draft));
            }
        }
    }
    let base = Candidate::new(ranked.flow(Ports::Spread));
    let flow_score = base.score;
    let base_fit = fit(base.draft.size());
    choices.push(base);
    if groups > 1
        && let Some(wide) = problem.horizontal()
        && fit(wide.size()) * 1.10 < base_fit
    {
        choices.push(Candidate::new(wide));
    }
    choices.sort_by(|a, b| a.score.total_cmp(&b.score));
    let mut drafts = choices.into_iter();
    let mut first = drafts.next().expect("the flow draft is always available");
    let mut result = Drawing::new(&first.draft);
    // Stop when the predicted improvement over plain flow is decisive.
    if result.clear() || (first.score * 1.25 < flow_score && !result.quality.obscured) {
        return result.diagram;
    }
    // Compare different geometry before changing the port order.
    for (i, next) in drafts.enumerate() {
        if result.clear() {
            return result.diagram;
        }
        if i > 0 && !result.quality.obscured && result.quality.crossings < 2 {
            break;
        }
        let other = Drawing::new(&next.draft);
        if result.prefers(&other) {
            first = next;
            result = other;
        }
    }
    if !result.clear() && first.draft.direct() {
        result = result.better(Drawing::new(&first.draft));
    }
    if !result.clear() && first.draft.align() {
        result = result.better(Drawing::new(&first.draft));
    }
    result.diagram
}

struct Candidate<'a> {
    draft: Draft<'a>,
    score: f64,
}

fn fit((w, h): (f64, f64)) -> f64 {
    h.max(w * 9.0 / 16.0)
}

impl<'a> Candidate<'a> {
    fn new(draft: Draft<'a>) -> Self {
        let mut chords = Vec::new();
        let mut length = 0.0;
        let mut conflicts = 0;
        for (a, b) in draft.chords() {
            length += (a.x - b.x).hypot(a.y - b.y);
            for &(p, q) in &chords {
                if crosses(a, b, p, q) {
                    conflicts += 1;
                }
            }
            chords.push((a, b));
        }
        // Estimate mean travel, charging two standard rank gaps per
        // conflict. The screen term has the same units as the edge term.
        let score = fit(draft.size()) + (length + 144.0 * conflicts as f64) / chords.len() as f64;
        Self { draft, score }
    }
}

fn crosses(a: Point, b: Point, p: Point, q: Point) -> bool {
    let side = |a: Point, b: Point, p: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    side(a, b, p) * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0
}

struct Drawing {
    diagram: Diagram,
    quality: planning::Quality,
}

impl Drawing {
    fn new(draft: &Draft<'_>) -> Self {
        let diagram = draft.draw();
        let quality = planning::measure(&diagram);
        Self { diagram, quality }
    }

    fn clear(&self) -> bool {
        self.quality.crossings == 0 && !self.quality.obscured
    }

    fn prefers(&self, other: &Self) -> bool {
        let (a, b) = (&self.quality, &other.quality);
        !b.obscured && (a.obscured || (b.crossings, b.shared, b.crowded) < (a.crossings, a.shared, a.crowded))
    }

    fn better(self, other: Self) -> Self {
        if self.prefers(&other) { other } else { self }
    }
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
