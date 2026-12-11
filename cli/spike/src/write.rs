//! The findings as a `.c4` file to read beside the model, and as the
//! warnings `rustc4 check` might give.
//!
//! The file says nothing the language does not already have: a tag on each
//! relationship for what the traces say of it, a relationship of the kind
//! `observed` for each call the model lacks, an element of the kind
//! `unclaimed` for each service no element says it is, and beside each
//! written view one that extends it and draws the lines by their tags.

use std::collections::BTreeMap;
use std::fmt::Write;

use c4_model::{Model, Relation, ViewKind};

use crate::witness::{End, Findings, KEY, Verdict};

const SPECIFICATION: &str = "specification {
  // A call the traces saw that the model has no relationship for.
  relationship observed {
    notation 'In the traces, not in the model'
    color red
    line solid
  }
  // A service in the traces that no element says it is.
  element unclaimed {
    notation 'In the traces; no element says it is this'
    style {
      color red
      border dashed
    }
  }
  // What the traces say of a relationship the model has.
  tag seen
  tag unseen
  tag untraced
}
";

/// How a view against the traces draws its lines. In this order: a line
/// that stands for several relationships is drawn as the last of these
/// that any of them is, so that a call the model lacks is not lost in a
/// line that also stands for one it has.
const LINES: &str = "    include * -> * where tag is #untraced with {
      notation 'In the model; the traces cannot tell'
    }
    include * -> * where tag is #seen with {
      color green
      line solid
      notation 'In the model, and in the traces'
    }
    include * -> * where tag is #unseen with {
      color amber
      line dotted
      notation 'In the model; the traces saw no call'
    }
    include * -> * where kind is observed with {
      color red
      line solid
      notation 'In the traces, not in the model'
    }
";

/// A string as the language writes one.
fn quoted(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// `48211` as `48,211`.
pub fn counted(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn calls(n: u64) -> String {
    format!("{} {}", counted(n), if n == 1 { "call" } else { "calls" })
}

/// `a -> b`, or `a -[kind]-> b`: a relationship as `extend` names it.
pub fn arrow(model: &Model, rel: &Relation) -> String {
    let (source, target) = (&model.elements[rel.source].fqn, &model.elements[rel.target].fqn);
    match (&rel.kind, rel.both) {
        (Some(kind), _) => format!("{source} -[{kind}]-> {target}"),
        (None, true) => format!("{source} <-> {target}"),
        (None, false) => format!("{source} -> {target}"),
    }
}

/// The name each unclaimed service has as an element: its own, made a
/// name, and not one the model has at the top already.
pub fn unclaimed_names(model: &Model, findings: &Findings) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for service in &findings.unclaimed {
        let mut name: String =
            service.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            name.insert(0, '_');
        }
        while model.child(None, &name).is_some() || names.values().any(|n| *n == name) {
            name.push('_');
        }
        names.insert(service.clone(), name);
    }
    names
}

fn extends(model: &Model, findings: &Findings, out: &mut String) {
    for (rel, verdict) in model.relations.iter().zip(&findings.verdicts) {
        let mut head = format!("  extend {}", arrow(model, rel));
        if !rel.title.is_empty() {
            let _ = write!(head, " {}", quoted(&rel.title));
        }
        let _ = writeln!(out, "{head} {{\n    #{}", verdict.tag());
        if let Verdict::Seen(n) = verdict {
            let _ = writeln!(out, "    metadata {{\n      calls '{n}'\n    }}");
        }
        out.push_str("  }\n");
    }
}

fn observed(model: &Model, findings: &Findings, out: &mut String) {
    let names = unclaimed_names(model, findings);
    for (service, name) in &names {
        let says =
            format!("No element says it is this service: give one `metadata {{ {KEY} '{service}' }}`.");
        let _ = writeln!(out, "\n  {name} = unclaimed {} {}", quoted(service), quoted(&says));
    }
    out.push('\n');
    let name = |end: &End| match end {
        End::Element(i) => model.elements[*i].fqn.clone(),
        End::Unclaimed(service) => names[service].clone(),
    };
    for call in &findings.unmodelled {
        let title = quoted(&calls(call.count));
        let _ = writeln!(out, "  {} -[observed]-> {} {title}", name(&call.from), name(&call.to));
    }
}

fn views(model: &Model, out: &mut String) {
    out.push_str("\nviews {\n");
    for view in model.views.iter().filter(|v| v.kind == ViewKind::Element) {
        let title = if view.title.is_empty() { &view.id } else { &view.title };
        let _ = writeln!(out, "  view {}_observed extends {} {{", view.id, view.id);
        let _ = writeln!(out, "    title {}", quoted(&format!("{title}, against the traces")));
        out.push_str(LINES);
        out.push_str("  }\n");
    }
    out.push_str("}\n");
}

/// The file to read beside the model.
pub fn overlay(model: &Model, findings: &Findings, traces: &str) -> String {
    let mut out = format!(
        "// What {traces} says of the model: written by //cli/spike:ground, not by hand.\n\n{SPECIFICATION}\nmodel {{\n"
    );
    extends(model, findings, &mut out);
    observed(model, findings, &mut out);
    out.push_str("}\n");
    views(model, &mut out);
    out
}

/// The services an element says it is, to name it as the traces do.
fn services(model: &Model, i: usize) -> String {
    let own = model.elements[i].metadata.iter().filter(|(key, _)| key == KEY);
    let names: Vec<_> = own.map(|(_, service)| format!("'{service}'")).collect();
    match names.is_empty() {
        true => model.elements[i].fqn.clone(),
        false => format!("{} ({})", model.elements[i].fqn, names.join(", ")),
    }
}

/// What `rustc4 check` might say: each finding where it is written, with
/// what to do about it.
pub fn report(model: &Model, findings: &Findings, traces: &str) -> String {
    let mut out = String::new();
    for (rel, verdict) in model.relations.iter().zip(&findings.verdicts) {
        if *verdict == Verdict::Unseen {
            let _ = writeln!(
                out,
                "{}:{}: warning: '{}' is in the model, and {traces} has no call between them though it knows both ends. Take it out if it no longer happens.",
                rel.origin.file,
                rel.origin.line,
                arrow(model, rel),
            );
        }
    }
    for call in &findings.unmodelled {
        let name = |end: &End| match end {
            End::Element(i) => services(model, *i),
            End::Unclaimed(service) => format!("'{service}'"),
        };
        let _ = writeln!(
            out,
            "{traces}: warning: {} from {} to {}, and the model has no relationship for them. Add one, or find out why they are made.",
            calls(call.count),
            name(&call.from),
            name(&call.to),
        );
    }
    for service in &findings.unclaimed {
        let _ = writeln!(
            out,
            "{traces}: warning: no element says it is '{service}'. Give one `metadata {{ {KEY} '{service}' }}`, or add it to the model.",
        );
    }
    let [seen, unseen, untraced] = findings.tally();
    let _ = writeln!(
        out,
        "{} seen, {unseen} unseen, {untraced} the traces cannot tell; {} the model does not have; {} no element claims",
        c4_model::plural(seen, "relationship", "relationships"),
        c4_model::plural(findings.unmodelled.len(), "call", "calls"),
        c4_model::plural(findings.unclaimed.len(), "service", "services"),
    );
    out
}
