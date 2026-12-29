use crate::{Source, load};

fn source(name: &str, text: &str) -> Source {
    Source { name: name.into(), text: text.into() }
}

const MODEL: &str = "specification { element box deploymentNode vm }
    model { a = box { b = box } c = box a -> c }";

#[test]
fn index_is_a_separate_landscape_unless_a_diagram_already_has_that_id() {
    let ws = load(&[source(
        "app.c4",
        &format!(
            "{MODEL}
        views {{ view index
            view detail of a {{ include * }}
            dynamic view flow {{ a -> c }}
        }}"
        ),
    )]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.view_ids(), ["index", "detail", "flow"]);
    let index = ws.model.compute_view("index").unwrap();
    assert_eq!(index.title, "Landscape view");
    assert_eq!(index.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    assert_eq!(index.edges.len(), 1);
    assert_eq!(index.nodes[0].navigate_to.as_deref(), Some("detail"));

    let ws = load(&[source(
        "app.c4",
        &format!(
            "{MODEL}
        views {{ view first {{ include * }} view index {{ title 'Custom' include c }} }}"
        ),
    )]);
    assert_eq!(ws.model.view_ids(), ["first", "index"]);
    let index = ws.model.compute_view("index").unwrap();
    assert_eq!(index.title, "Custom");
    assert_eq!(index.nodes.len(), 1);
    assert_eq!(index.nodes[0].id, "c");
}

#[test]
fn an_index_is_generated_even_when_only_a_deployment_is_written() {
    let ws = load(&[source(
        "ops.c4",
        "specification { deploymentNode vm }
        deployment { n = vm } views { deployment view prod { include * } }",
    )]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.view_ids(), ["index", "prod"]);
    assert!(ws.model.compute_view("index").unwrap().nodes.is_empty());
    assert_eq!(ws.model.compute_view("prod").unwrap().nodes[0].id, "n");
    assert!(load(&[]).model.view_ids().is_empty());
}

#[test]
fn anonymous_ids_match_likec4_positions_and_resolved_scopes() {
    // LikeC4 1.62 fromSource, including a repeated scope and a second block.
    let text = format!(
        "{MODEL} views {{
        view {{ include * }} view {{ include a }}
        view of a {{ include * }} view of a {{ include b }}
    }} views {{ view of a {{ include b }} }}"
    );
    let ids = ["index", "view_1lcj8fz", "view_1lcgyvy", "view_19q15q4", "view_19nyed9", "view_ljxz3"];
    for text in [&text, &text.replace("include a", "title 'Edited' include c")] {
        let ws = load(&[source("source.c4", text), source("logo.svg", "<svg/>")]);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        assert_eq!(ws.model.view_ids(), ids);
    }
    let ws = load(&[source(
        "source.c4",
        &format!(
            "{MODEL} views {{
        view of b {{ include * }} view of a.b {{ include * }}
    }}"
        ),
    )]);
    assert_eq!(ws.model.view_ids(), ["index", "view_umv3qq", "view_12uhnar"]);
}

#[test]
fn anonymous_views_in_different_documents_have_portable_ids() {
    // LikeC4 1.62 fromSources with a.c4 and b.c4.
    for prefix in ["", "/home/user/project/"] {
        let a = source(&format!("{prefix}a.c4"), &format!("{MODEL} views {{ view {{ include a }} }}"));
        let b = source(&format!("{prefix}sub/b.c4"), "views { view { include c } }");
        let other = source("other/.likec4rc", r#"{"name":"other"}"#);
        let ws = load(&[a, b, other, source("other/unrelated.c4", "model {}")]);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        assert_eq!(ws.model.view_ids(), ["index", "view_p3meir", "view_l7zrog"]);
    }
}

#[test]
fn implicit_views_are_opt_in_and_leave_explicit_views_alone() {
    let config = source(".likec4rc", r#"{"name":"shop","implicitViews":true}"#);
    let app = source("app.c4", &format!("{MODEL} views {{ view detail of a {{ include * }} }}"));
    let ws = load(&[config.clone(), app.clone()]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.view_ids(), ["index", "detail", "__c", "__a_b"]);
    assert_eq!(ws.model.view_def("__a_b").unwrap().path(), "Auto / b");
    assert_eq!(ws.model.view_def("__a_b").unwrap().of, ws.model.find("a.b"));
    assert_eq!(load(&[app]).model.view_ids(), ["index", "detail"]);

    let ws = load(&[config, source("app.c4", &format!("{MODEL} views {{ view __c {{ include a }} }}"))]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.view_ids(), ["index", "__c", "__a", "__a_b"]);
    assert!(ws.model.view_def("__c").unwrap().of.is_none());
}

#[test]
fn implicit_views_only_cover_the_selected_projects_own_elements() {
    let ws = load(&[
        source("shop/.likec4rc", r#"{"name":"shop","implicitViews":true}"#),
        source(
            "shop/app.c4",
            "import a from 'lib'
            specification { element box } model { web = box web -> a }
            views { view placeholder view { include web } }",
        ),
        source("lib/.likec4rc", r#"{"name":"lib"}"#),
        source("lib/model.c4", MODEL),
    ]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    // The bodyless declaration occupies the first position in this file.
    assert_eq!(ws.model.view_ids(), ["index", "view_bgg17m", "__web"]);
    assert_eq!(ws.model.compute_view("index").unwrap().edges.len(), 1);
}

#[test]
fn same_named_files_with_anonymous_views_have_distinct_portable_ids() {
    let ids = |root: &str, reverse: bool| {
        let mut files = [
            source(&format!("{root}arch/model.c4"), &format!("{MODEL} views {{ view {{ include a }} }}")),
            source(&format!("{root}archive/model.c4"), "views { view { include c } }"),
        ];
        if reverse {
            files.reverse();
        }
        let ws = load(&files);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        assert_eq!(ws.model.view_ids().len(), 3);
        let mut ids = ws.model.views.iter().skip(1).map(|v| v.id.clone()).collect::<Vec<_>>();
        if reverse {
            ids.reverse();
        }
        ids
    };
    let expected = ids("", false);
    assert_ne!(expected[0], expected[1]);
    assert_eq!(ids("/home/user/project/", true), expected);
}
