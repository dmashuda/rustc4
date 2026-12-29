use super::*;
use c4_model::{Source, load};

const TEXT: &str = "specification {
  element system
  element service
}
model {
  shop = system 'Shop' {
    api = service 'API'
    web = service {
      technology 'TypeScript'
    }
  }
  bank = system
  shop.api -> nowhere
}
views {
  view index {
    include *
  }
}
";

fn workspace(text: &str) -> Workspace {
    load(&[Source { name: "a.c4".into(), text: text.into() }])
}

fn r(start: (u32, u32), end: (u32, u32)) -> Range {
    Range { start, end }
}

#[test]
fn the_outline_nests_as_written() {
    let ws = workspace(TEXT);
    let symbols = outline(&ws.model, "a.c4", TEXT);
    let names: Vec<_> = symbols.iter().map(|s| (s.name.as_str(), s.kind)).collect();
    assert_eq!(
        names,
        [("shop", SymbolKind::Element), ("bank", SymbolKind::Element), ("index", SymbolKind::View)]
    );
    let shop = &symbols[0];
    assert_eq!(shop.detail, "system · Shop");
    // From its line to its closing brace; its name where it is written.
    assert_eq!(shop.range, r((6, 1), (11, 4)));
    assert_eq!(shop.selection, r((6, 3), (6, 7)));
    let children: Vec<_> = shop.children.iter().map(|s| (s.name.as_str(), s.range)).collect();
    assert_eq!(children, [("api", r((7, 1), (7, 24))), ("web", r((8, 1), (10, 6)))]);
    assert_eq!(symbols[1].detail, "system");
    assert_eq!(symbols[1].range, r((12, 1), (12, 16)));
    assert_eq!(symbols[2].range, r((16, 1), (18, 4)));
    assert_eq!(symbols[2].selection, r((16, 8), (16, 13)));
    // Another file's outline has none of it.
    assert!(outline(&ws.model, "b.c4", TEXT).is_empty());
}

#[test]
fn an_element_extended_elsewhere_is_at_the_top_of_that_file() {
    let a = "specification { element system }\nmodel {\n  shop = system\n}\n";
    let b = "model {\n  extend shop {\n    api = system\n  }\n}\n";
    let ws = load(&[
        Source { name: "a.c4".into(), text: a.into() },
        Source { name: "b.c4".into(), text: b.into() },
    ]);
    let symbols = outline(&ws.model, "b.c4", b);
    assert_eq!(symbols.len(), 1);
    assert_eq!(symbols[0].name, "api");
    assert_eq!(symbols[0].selection, r((3, 5), (3, 8)));
}

#[test]
fn generated_views_are_not_in_the_outline() {
    let text = "specification { element system }\nmodel {\n  shop = system {\n    api = system\n  }\n}\n";
    let ws = workspace(text);
    assert!(!ws.model.generated_views.is_empty());
    let kinds: Vec<_> = outline(&ws.model, "a.c4", text).iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [SymbolKind::Element]);
}

#[test]
fn a_problem_underlines_its_word() {
    let ws = workspace(TEXT);
    let found = problems(&ws, "a.c4", TEXT);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Error);
    assert!(found[0].message.contains("nowhere"), "{}", found[0].message);
    let line = TEXT.lines().nth(found[0].range.start.0 as usize - 1).unwrap();
    let (from, to) = (found[0].range.start.1 as usize - 1, found[0].range.end.1 as usize - 1);
    assert_eq!(&line[from..to], "nowhere");
    assert!(problems(&ws, "b.c4", TEXT).is_empty());
}

#[test]
fn a_problem_at_the_end_of_the_file_is_empty() {
    let text = "model {\n  a = b";
    let ws = workspace(text);
    let found = problems(&ws, "a.c4", text);
    assert!(!found.is_empty());
    for p in found {
        assert!(p.range.end.1 >= p.range.start.1);
    }
}

#[test]
fn words_count_characters_not_bytes() {
    let lines = ["  é = ünïcode x"];
    assert_eq!(name_on(&lines, 1, "ünïcode"), r((1, 7), (1, 14)));
    assert_eq!(word_at(&lines, 1, 7), r((1, 7), (1, 14)));
    assert_eq!(word_at(&lines, 1, 5), r((1, 5), (1, 6)));
    assert_eq!(word_at(&lines, 1, 40), r((1, 40), (1, 40)));
    assert_eq!(word_at(&lines, 9, 1), r((9, 1), (9, 1)));
}

#[test]
fn the_shop_example_has_an_outline() {
    let text = include_str!("../../../examples/shop.c4");
    let ws = workspace(text);
    let symbols = outline(&ws.model, "a.c4", text);
    assert!(symbols.iter().any(|s| s.name == "shop" && !s.children.is_empty()));
    assert_eq!(symbols.iter().filter(|s| s.kind == SymbolKind::View).count(), ws.model.views.len());
    // Every child sits inside its parent.
    fn inside(s: &Symbol) {
        assert!(s.range.start <= s.selection.start && s.selection.end <= s.range.end, "{s:?}");
        for c in &s.children {
            assert!(s.range.start <= c.range.start && c.range.end <= s.range.end, "{c:?} in {s:?}");
            inside(c);
        }
    }
    symbols.iter().for_each(inside);
}

const NAVIGATE: &str = "specification {
  element system {
    notation 'A system of ours'
  }
}
model {
  shop = system 'The *shop*' '''Sells **things**.''' {
    technology 'Rust'
    #ours
    api = system
  }
  bank = system
  shop.api -> bank
}
";

#[test]
fn a_name_leads_to_its_definition() {
    let ws = workspace(NAVIGATE);
    let at = |line, col| definition(&ws, "a.c4", (line, col)).map(|l| (l.file, l.range));
    // `api` in `shop.api`, from its first character to just after it.
    for col in 8..=11 {
        assert_eq!(at(13, col), Some(("a.c4".into(), r((10, 5), (10, 8)))), "col {col}");
    }
    assert_eq!(at(13, 3), Some(("a.c4".into(), r((7, 3), (7, 7)))));
    assert_eq!(at(13, 15), Some(("a.c4".into(), r((12, 3), (12, 7)))));
    // A kind, to the specification.
    assert_eq!(at(12, 10), Some(("a.c4".into(), r((2, 11), (2, 17)))));
    // A definition is its own.
    assert_eq!(at(10, 6), Some(("a.c4".into(), r((10, 5), (10, 8)))));
    // Nothing: an arrow, a keyword, another file.
    assert_eq!(at(13, 12), None);
    assert_eq!(at(8, 5), None);
    assert!(definition(&ws, "b.c4", (13, 8)).is_none());
}

#[test]
fn a_definition_may_be_in_another_file() {
    let a = "specification { element system }\nmodel {\n  shop = system\n}\n";
    let b = "model {\n  bank = system\n  bank -> shop\n}\n";
    let ws = load(&[
        Source { name: "a.c4".into(), text: a.into() },
        Source { name: "b.c4".into(), text: b.into() },
    ]);
    let found = definition(&ws, "b.c4", (3, 11)).unwrap();
    assert_eq!((found.file.as_str(), found.range), ("a.c4", r((3, 3), (3, 7))));
    let kind = definition(&ws, "b.c4", (2, 10)).unwrap();
    assert_eq!((kind.file.as_str(), kind.range), ("a.c4", r((1, 25), (1, 31))));
}

#[test]
fn a_hover_says_what_an_element_is() {
    let ws = workspace(NAVIGATE);
    let shop = hover(&ws, "a.c4", (13, 4)).unwrap();
    assert_eq!(shop.range, r((13, 3), (13, 7)));
    assert_eq!(
        shop.markdown,
        "**The \\*shop\\*** · system\n\n`shop` · Rust\n\nSells **things**.\n\n1 element inside\n\n`#ours`"
    );
    let api = hover(&ws, "a.c4", (13, 9)).unwrap().markdown;
    assert!(api.starts_with("**api** · system\n\n`shop.api`"), "{api}");
    assert!(api.ends_with("Uses 1 element"), "{api}");
    let bank = hover(&ws, "a.c4", (12, 3)).unwrap().markdown;
    assert!(bank.ends_with("Used by 1 element"), "{bank}");
    let kind = hover(&ws, "a.c4", (12, 10)).unwrap().markdown;
    assert_eq!(kind, "**system** · element kind\n\nA system of ours\n\n3 elements of this kind");
    assert!(hover(&ws, "a.c4", (8, 5)).is_none());
}

const DEPLOYED: &str = "specification {
  element service
  deploymentNode zone { notation 'A zone' }
}
model {
  api = service 'API'
}
deployment {
  zone eu 'Europe' {
    instanceOf api
    spare = instanceOf api
  }
  eu.spare -> eu.api
}
views {
  deployment view where {
    include eu.*
  }
}
";

#[test]
fn a_deployment_is_outlined_and_navigated_like_the_model() {
    let ws = workspace(DEPLOYED);
    assert_eq!(ws.diagnostics, []);
    let symbols = outline(&ws.model, "a.c4", DEPLOYED);
    let names: Vec<_> = symbols.iter().map(|s| (s.name.as_str(), s.detail.as_str())).collect();
    assert_eq!(names, [("api", "service · API"), ("eu", "zone · Europe"), ("where", "")]);
    let inside: Vec<_> = symbols[1].children.iter().map(|s| (s.name.as_str(), s.selection)).collect();
    assert_eq!(inside, [("api", r((10, 16), (10, 19))), ("spare", r((11, 5), (11, 10)))]);

    let at = |line, col| definition(&ws, "a.c4", (line, col)).map(|l| l.range);
    // A node's kind, to the specification; a node, to where it is written.
    assert_eq!(at(9, 3), Some(r((3, 18), (3, 22))));
    assert_eq!(at(13, 3), Some(r((9, 8), (9, 10))));
    assert_eq!(at(17, 13), Some(r((9, 8), (9, 10))));
    // A named instance is defined where it is named; what it is an
    // instance of, in the model.
    assert_eq!(at(13, 7), Some(r((11, 5), (11, 10))));
    assert_eq!(at(11, 24), Some(r((6, 3), (6, 6))));
    assert_eq!(at(10, 16), Some(r((6, 3), (6, 6))));

    let node = hover(&ws, "a.c4", (13, 3)).unwrap().markdown;
    assert_eq!(node, "**Europe** · zone\n\n`eu`\n\n2 elements inside");
    let instance = hover(&ws, "a.c4", (13, 7)).unwrap().markdown;
    assert_eq!(instance, "**API** · service\n\n`eu.spare` · instance of `api`\n\nUses 1 element");
    let kind = hover(&ws, "a.c4", (9, 3)).unwrap().markdown;
    assert_eq!(kind, "**zone** · deployment node kind\n\nA zone\n\n1 node of this kind");
}

#[test]
fn every_use_of_a_name_is_found() {
    let ws = workspace(NAVIGATE);
    let at = |line, col, declaration| -> Vec<Range> {
        references(&ws, "a.c4", (line, col), declaration).into_iter().map(|l| l.range).collect()
    };
    // `shop`, from where it is used and from where it is defined.
    let shop = [r((7, 3), (7, 7)), r((13, 3), (13, 7))];
    assert_eq!(at(13, 4, true), shop);
    assert_eq!(at(7, 3, true), shop);
    // Without its definition.
    assert_eq!(at(13, 4, false), shop[1..]);
    assert_eq!(at(7, 3, false), shop[1..]);
    // `api` is not `shop`, though they are written as one name.
    assert_eq!(at(13, 9, true), [r((10, 5), (10, 8)), r((13, 8), (13, 11))]);
    // A kind: the specification, and everything of that kind.
    assert_eq!(
        at(2, 12, true),
        [r((2, 11), (2, 17)), r((7, 10), (7, 16)), r((10, 11), (10, 17)), r((12, 10), (12, 16))]
    );
    // Nothing is named there.
    assert_eq!(at(8, 5, true), []);
}

#[test]
fn uses_are_found_in_every_file() {
    let a = "specification { element system }\nmodel {\n  shop = system\n}\n";
    let b = "model {\n  bank = system\n  bank -> shop\n}\nviews {\n  view of shop { include * }\n}\n";
    let ws = load(&[
        Source { name: "a.c4".into(), text: a.into() },
        Source { name: "b.c4".into(), text: b.into() },
    ]);
    let found: Vec<_> =
        references(&ws, "b.c4", (3, 11), true).into_iter().map(|l| (l.file, l.range.start)).collect();
    assert_eq!(found, [("a.c4".into(), (3, 3)), ("b.c4".into(), (3, 11)), ("b.c4".into(), (6, 11))]);

    // Renamed: the same places, to write the new name over.
    let edits = rename(&ws, "a.c4", (3, 3), "store").unwrap();
    assert_eq!(edits, references(&ws, "b.c4", (3, 11), true));
}

#[test]
fn a_name_is_renamed_only_to_one_that_can_stand() {
    let ws = workspace(NAVIGATE);
    assert_eq!(renamable(&ws, "a.c4", (13, 9)), Ok(r((13, 8), (13, 11))));
    let to = |name| rename(&ws, "a.c4", (13, 9), name);
    assert_eq!(to("gate-way_2").unwrap().len(), 2);
    assert_eq!(to("a--b-").unwrap().len(), 2);
    for bad in ["", "2nd", "a b", "a.b", "-a"] {
        assert!(to(bad).unwrap_err().contains("cannot be a name"), "{bad}");
    }
    // Something beside it has the name; its own is no change.
    assert_eq!(
        rename(&ws, "a.c4", (13, 4), "bank").unwrap_err(),
        "There is already a 'bank'; choose another name."
    );
    assert!(to("bank").is_ok());
    assert!(to("api").is_ok());
    // Not a name, and a kind.
    assert!(renamable(&ws, "a.c4", (8, 5)).unwrap_err().contains("no element's name"));
    assert!(rename(&ws, "a.c4", (2, 12), "thing").unwrap_err().contains("not supported yet"));
}

#[test]
fn an_instance_with_no_name_of_its_own_is_renamed_with_its_element() {
    let ws = workspace(DEPLOYED);
    let starts =
        |found: Vec<Location>| -> Vec<(u32, u32)> { found.into_iter().map(|l| l.range.start).collect() };
    // `api`: the element, both `instanceOf api`, and `eu.api`.
    let all = [(6, 3), (10, 16), (11, 24), (13, 18)];
    assert_eq!(starts(references(&ws, "a.c4", (6, 3), true)), all);
    // From `eu.api` too, which is defined where the element is.
    assert_eq!(starts(references(&ws, "a.c4", (13, 18), true)), all);
    assert_eq!(starts(references(&ws, "a.c4", (13, 18), false)), all[1..]);
    assert_eq!(starts(rename(&ws, "a.c4", (13, 18), "gateway").unwrap()), all);
    // It would be `eu.spare`, which there is.
    assert_eq!(
        rename(&ws, "a.c4", (6, 3), "spare").unwrap_err(),
        "There is already a 'eu.spare'; choose another name."
    );
    // An instance with a name is its own, and a node likewise.
    assert_eq!(starts(references(&ws, "a.c4", (13, 7), true)), [(11, 5), (13, 6)]);
    assert_eq!(starts(rename(&ws, "a.c4", (9, 8), "europe").unwrap()), [(9, 8), (13, 3), (13, 15), (17, 13)]);
}

#[test]
fn deployed_paths_link_instances_and_their_logical_parts_separately() {
    let text = "specification { element box deploymentNode vm }
model { app = box { api = box } b = box }
deployment { vm prod {
  x = instanceOf app
  y = instanceOf b
  x.api -> y
} }
views { deployment view d {
  include prod.x.api -> prod.y
} }";
    let ws = workspace(text);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let at = |line, col| definition(&ws, "a.c4", (line, col)).unwrap().range.start;
    assert_eq!(at(6, 3), (4, 3));
    assert_eq!(at(6, 5), (2, 21));
    assert_eq!(at(9, 16), (4, 3));
    assert_eq!(at(9, 18), (2, 21));
}
