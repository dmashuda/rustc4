use super::*;

const TEXT: &str = "specification {
  element system
  element service
}
model {
  shop = system {
    api = service
    web = service {
      -> api
    }
  }
  bank = system
  shop.api -> bank
}
views {
  view of shop {
    include api, shop.web
  }
  view two {
    include *
    style bank { color red }
  }
}
";

/// What is written at each place a name means something: (line, col, the
/// text there, what it means).
fn references(text: &str) -> Vec<(u32, u32, String, String)> {
    let ws = load(&[Source { name: "a.c4".into(), text: text.into() }]);
    let lines: Vec<&str> = text.lines().collect();
    ws.references
        .iter()
        .map(|r| {
            assert_eq!(r.file, "a.c4");
            let line: Vec<char> = lines[r.line as usize - 1].chars().collect();
            let written: String = line[r.col as usize - 1..(r.col + r.len) as usize - 1].iter().collect();
            let meaning = match &r.to {
                Target::Element(i) => ws.model.elements[*i].fqn.clone(),
                Target::Kind(k) => format!("kind {k}"),
                Target::Node(i) => format!("node {}", ws.model.deployment.elements[*i].fqn),
                Target::NodeKind(k) => format!("node kind {k}"),
            };
            (r.line, r.col, written, meaning)
        })
        .collect()
}

#[test]
fn every_name_is_noted_with_what_it_means() {
    let found = references(TEXT);
    let found: Vec<_> = found.iter().map(|(l, c, w, m)| (*l, *c, w.as_str(), m.as_str())).collect();
    assert_eq!(
        found,
        [
            (2, 11, "system", "kind system"),
            (3, 11, "service", "kind service"),
            (6, 3, "shop", "shop"),
            (6, 10, "system", "kind system"),
            (7, 5, "api", "shop.api"),
            (7, 11, "service", "kind service"),
            (8, 5, "web", "shop.web"),
            (8, 11, "service", "kind service"),
            // Written inside shop, so shop's api.
            (9, 10, "api", "shop.api"),
            (12, 3, "bank", "bank"),
            (12, 10, "system", "kind system"),
            // Each part of a dotted name, what it is on the way down.
            (13, 3, "shop", "shop"),
            (13, 8, "api", "shop.api"),
            (13, 15, "bank", "bank"),
            (16, 11, "shop", "shop"),
            // In a view of shop, names are looked for inside it first.
            (17, 13, "api", "shop.api"),
            (17, 18, "shop", "shop"),
            (17, 23, "web", "shop.web"),
            (21, 11, "bank", "bank"),
        ]
    );
}

#[test]
fn what_cannot_be_resolved_is_not_noted() {
    let text = "specification { element system }\nmodel {\n  a = box\n  b = system\n  b -> nowhere\n}\n";
    let found: Vec<_> = references(text).into_iter().map(|(_, _, w, _)| w).collect();
    // `box` is no kind, `nowhere` no element; `a` was still defined.
    assert_eq!(found, ["system", "a", "b", "system", "b"]);
}

#[test]
fn a_name_checked_for_many_views_is_noted_once() {
    let text = "specification { element system }
model { a = system }
views {
  style a { color red }
  view one { include * }
  view two { include * }
}
";
    let ws = load(&[Source { name: "a.c4".into(), text: text.into() }]);
    assert_eq!(ws.references.iter().filter(|r| r.line == 4).count(), 1);
}

#[test]
fn an_element_and_a_kind_know_where_their_names_are() {
    let ws = load(&[Source { name: "a.c4".into(), text: TEXT.into() }]);
    let api = ws.model.element("shop.api").unwrap();
    assert_eq!((api.origin.line, api.origin.col), (7, 5));
    let service = &ws.model.kinds["service"];
    assert_eq!((service.origin.file.as_str(), service.origin.line, service.origin.col), ("a.c4", 3, 11));
}
