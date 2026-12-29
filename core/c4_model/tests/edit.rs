use super::*;
use crate::load;
use DiffAction::{Apply, Discard};

fn source(name: &str, text: &str) -> Source {
    Source { name: name.into(), text: text.into() }
}

fn edited(mut files: Vec<Source>, id: &str, action: DiffAction) -> Result<Vec<Source>, String> {
    let projects = Projects::new(&files);
    for change in projects.diff_edits(projects.first(), id, action)?.into_iter().rev() {
        files[change.file].text.replace_range(change.range, &change.text);
    }
    Ok(files)
}

#[test]
fn apply_matches_the_preview_across_files_and_keeps_unrelated_text() {
    let files = vec![
        source(
            "base.c4",
            "specification { element box }\r\nmodel { box a '🦀'; box b; a -> b 'first'; a -> b 'keep' } // β\r\n",
        ),
        source(
            "plan.c4",
            "// keep\ndiff q { remove { a -> b 'first' } add { a -> queue 'send' } }\ndiff other { add { c = box } }",
        ),
        source(
            "queue.c4",
            "diff q { add { queue = box 'Queue' } views { dynamic view steps { a -> queue 'send' } } }",
        ),
    ];
    let result = edited(files.clone(), "q", Apply).unwrap();
    assert_eq!(result[0].text, files[0].text.replace("a -> b 'first';", ""));
    assert_eq!(result[1].text, "// keep\nmodel { a -> queue 'send' }\ndiff other { add { c = box } }");
    let after = load(&result);
    assert!(after.model.view_def("steps").is_some());
    assert!(after.diffs.contains_key("other"));
    assert_eq!(after.model.relations.len(), 2);
    assert_eq!(after.model.compare_view(&load(&files).diffs["q"].model, "index").unwrap().count(), 0);
    let discarded = edited(files.clone(), "q", Discard).unwrap();
    assert_eq!(discarded[0].text, files[0].text);
    assert_eq!(discarded[1].text, "// keep\ndiff other { add { c = box } }");
    assert!(discarded[2].text.is_empty());
}

#[test]
fn removing_a_container_also_drops_implicit_and_external_lines() {
    let text = "specification { element box }
        model {
          box a { -> b.child 'inside'; box keep }
          box b { box child { -> a } }
          b.child -> a.keep
        }
        diff retire { remove { b } }";
    let result = edited(vec![source("x.c4", text)], "retire", Apply).unwrap();
    let ws = load(&result);
    assert!(ws.model.element("a.keep").is_some());
    assert_eq!(ws.model.elements.len(), 2);
    assert!(ws.model.relations.is_empty());
}

#[test]
fn overlapping_proposals_block_apply_but_allow_discard() {
    let base = "specification { element box } model { a = box { x = box } b = box { metadata { color ['red', 'blue'] } } a -> b 'go' }";
    for (one, two) in [
        ("remove { a }", "add { a.x -> b }"),
        ("remove { a }", "remove { a.x }"),
        ("remove { a -> b 'go' }", "remove { a -> b 'go' }"),
        ("add { c = box }", "add { c = box }"),
        ("add { b <-> a }", "add { a <-> b }"),
        ("add { extend b { metadata { color 'red' } } }", "add { extend b { metadata { color 'blue' } } }"),
        ("views { dynamic view flow { a -> b } }", "views { dynamic view flow { b -> a } }"),
        ("remove { b }", "views { dynamic view flow { a -> b } }"),
    ] {
        let files = vec![source("x.c4", &format!("{base} diff first {{ {one} }} diff second {{ {two} }}"))];
        let ws = load(&files);
        assert_eq!(ws.errors().count(), 0, "{:?}", ws.diagnostics);
        assert_eq!(ws.diffs["first"].overlaps.len(), 1, "{one} vs {two}");
        assert!(edited(files.clone(), "first", Apply).unwrap_err().contains("second"));
        let remaining = edited(files, "second", Discard).unwrap();
        assert!(load(&remaining).diffs["first"].overlaps.is_empty());
        edited(remaining, "first", Apply).unwrap();
    }
}

#[test]
fn a_stale_proposal_can_be_discarded_but_an_unclosed_block_cannot() {
    let file = |body| {
        vec![source("x.c4", &format!("specification {{ element box }} model {{ a = box }} diff p {{ {body}"))]
    };
    assert!(edited(file("remove { missing } }"), "p", Apply).is_err());
    assert!(edited(file("remove { missing } }"), "p", Discard).is_ok());
    assert!(edited(file("add { b = box }"), "p", Discard).is_err());
    assert!(edited(file("model { b = box } }"), "p", Discard).is_err());
    assert!(edited(file("remove { a } } views { view detail of a { include * } }"), "p", Apply).is_err());
}

#[test]
fn apply_replaces_metadata_and_cleans_up_extensions_of_removed_objects() {
    let text = "specification { element box }
        model {
          a = box { metadata { owner 'one'; keep 'yes' } }
          extend a { metadata { owner 'two' } }
          b = box
          extend b { child = box }
          a -> b
          extend a -> b { description 'old line' }
        }
        diff next {
          remove { b }
          add { extend a { metadata { owner ['new', 'team'] } } }
        }";
    let result = edited(vec![source("x.c4", text)], "next", Apply).unwrap();
    assert!(!result[0].text.contains("old line") && !result[0].text.contains("extend b"));
    let ws = load(&result);
    assert_eq!(
        ws.model.elements[0].metadata,
        [("keep".into(), "yes".into()), ("owner".into(), "new".into()), ("owner".into(), "team".into())]
    );
}

#[test]
fn promoted_blocks_keep_multiline_text_and_line_endings() {
    let text = "specification { element box }\r\ndiff next {\r\n  add {\r\n    a = box {\r\n      description '''\r\n        keep this\r\n      '''\r\n    }\r\n  }\r\n}\r\n";
    let result = edited(vec![source("x.c4", text)], "next", Apply).unwrap();
    assert_eq!(
        result[0].text,
        "specification { element box }\r\nmodel {\r\n  a = box {\r\n    description '''\r\n        keep this\r\n      '''\r\n  }\r\n}\r\n"
    );
}
