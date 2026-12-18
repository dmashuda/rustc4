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
    let flow = Candidate::new(ranked.flow(Ports::Spread));
    choices.sort_by(|a, b| a.score.total_cmp(&b.score));
    // Straight chords miss detours through dense pipelines. Always compare
    // a crossed packing against the routed flow, even if it ranked last.
    let better_estimate = choices.first().is_some_and(|p| p.score < flow.score);
    choices.insert(usize::from(better_estimate), flow);
    let mut alternatives = choices.into_iter();
    let mut best = alternatives.next().expect("flow is always available").draft;
    let mut result = Drawing::new(&best);
    let mut crossed_fit = result.crossed_fit();
    for (i, next) in alternatives.enumerate() {
        // Chord order is not fit order. Skip individual alternatives
        // that cannot improve scale, but keep looking at later drafts.
        if (result.clear() || (i > 0 && !result.quality.obscured && result.quality.crossings() < 2))
            && next.fit >= planning::fit_limit(result.fit())
        {
            continue;
        }
        let other = Drawing::new(&next.draft);
        if let Some(size) = other.crossed_fit() {
            crossed_fit = Some(crossed_fit.map_or(size, |old| old.min(size)));
        }
        if result.prefers(&other) {
            best = next.draft;
            result = other;
        }
    }
    if !result.clear()
        && let Some(direct) = best.direct()
    {
        let other = Drawing::new(&direct);
        if result.prefers(&other) {
            best = direct;
            result = other;
        }
    }
    if !result.clear() && best.align() {
        result = result.better(Drawing::new(&best));
    }
    problem.widescreen(result.diagram, result.quality, crossed_fit)
}

struct Candidate<'a> {
    draft: Draft<'a>,
    score: f64,
    fit: f64,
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
        let (w, h) = draft.size();
        let fit = planning::fit(w, h);
        let score = fit + (length + 144.0 * conflicts as f64) / chords.len() as f64;
        Self { draft, score, fit }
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

    fn fit(&self) -> f64 {
        planning::fit(self.diagram.width, self.diagram.height)
    }

    fn crossed_fit(&self) -> Option<f64> {
        (self.quality.crossings() > 0 && !self.quality.obscured).then(|| self.fit())
    }

    fn clear(&self) -> bool {
        self.quality.crossings() == 0 && !self.quality.obscured
    }

    fn prefers(&self, other: &Self) -> bool {
        let (a, b) = (&self.quality, &other.quality);
        !b.obscured
            && (a.obscured
                || (b.crossings(), b.shared(), b.crowded, other.fit())
                    < (a.crossings(), a.shared(), a.crowded, self.fit()))
    }

    fn better(self, other: Self) -> Self {
        if self.prefers(&other) { other } else { self }
    }
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
