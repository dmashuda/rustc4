use crate::{Severity, Source, load};

fn source(name: &str, text: &str) -> Source {
    Source { name: name.to_string(), text: text.to_string() }
}

const MODEL: &str = "specification { element service } model { api = service 'Live' }
views { view main { include * } view child extends main {} }";
const SNAP: &str = r#"{
  // The JSON5 format written by LikeC4
  id:'main', _type:'element', ignored: 'it\'s "old" /* inside */ \x01',
  nodes: [{id:'api', x:-15.5, y:2, width:200, height:120, icon:'https://example.org/old.svg',},],
  edges: [], /* comment */
}"#;

#[test]
fn read_only_the_named_views_geometry() {
    let ws = load(&[source(".likec4/main.likec4.snap", SNAP), source("m.c4", MODEL)]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert!(ws.wanted.is_empty());
    let v = ws.model.compute_view("main").unwrap();
    assert_eq!(v.nodes[0].title, "Live");
    assert!(v.nodes[0].style.icon.is_none());
    assert_eq!(v.manual.unwrap().nodes["api"].x, -15.5);
    assert!(ws.model.compute_view("child").unwrap().manual.is_none());
}

#[test]
fn only_the_selected_projects_directory_counts() {
    let ws = load(&[
        source("one/.likec4rc", r#"{"name":"one","manualLayouts":{"outDir":"./saved/views"}}"#),
        source("one/src/m.c4", MODEL),
        source("one/.likec4/main.likec4.snap", "invalid"),
        source("one/saved/views/main.likec4.snap", SNAP),
        source("two/.likec4rc", r#"{"name":"two"}"#),
        source("two/m.c4", MODEL),
        source("two/.likec4/main.likec4.snap", "invalid"),
    ]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(
        ws.layout_files,
        [
            "one/saved/views/index.likec4.snap",
            "one/saved/views/main.likec4.snap",
            "one/saved/views/child.likec4.snap"
        ]
    );
    assert!(ws.model.compute_view("main").unwrap().manual.is_some());
}

#[test]
fn directories_must_stay_inside_the_project() {
    for dir in ["../shared", "/tmp", "C:/foo", r"\\server", "https://example.org", ""] {
        let config = serde_json::json!({"name":"one","manualLayouts":{"outDir":dir}});
        let ws = load(&[source(".likec4rc", &config.to_string()), source("m.c4", MODEL)]);
        assert!(ws.errors().any(|d| d.message.contains("manualLayouts.outDir")), "{dir}");
    }
}

#[test]
fn invalid_or_outdated_snapshots_warn_and_leave_the_view_automatic() {
    for text in [
        "/*".to_string(),
        "{id:'".to_string(),
        SNAP.replace("main", "other"),
        SNAP.replace("element", "dynamic"),
        SNAP.replace("api", "old"),
        SNAP.replace("200", "-1"),
        SNAP.replace("-15.5", "1e15"),
        SNAP.replace("edges: []", "edges: [{source:'api',target:'api',points:[[1]]}]"),
        SNAP.replace("nodes: [", "nodes: [{id:'api',x:0,y:0,width:50,height:60},"),
    ] {
        let path = ".likec4/main.likec4.snap";
        let ws = load(&[source("m.c4", MODEL), source(path, &text)]);
        assert_eq!(ws.diagnostics.len(), 1, "{:?}", ws.diagnostics);
        assert_eq!(ws.diagnostics[0].file, path);
        assert_eq!(ws.diagnostics[0].severity, Severity::Warning);
        assert!(ws.model.compute_view("main").unwrap().manual.is_none());
    }
}

#[test]
fn dynamic_graphs_use_snapshots_but_sequences_use_lifelines() {
    for variant in ["", "variant sequence"] {
        let model = format!(
            "specification {{ element service }} model {{ api = service }}
            views {{ dynamic view main {{ {variant} api -> api 'Retry' }} }}"
        );
        let ws = load(&[
            source("model.c4", &model),
            source(".likec4/main.likec4.snap", &SNAP.replace("element", "dynamic")),
        ]);
        assert_eq!(ws.model.compute_view("main").unwrap().manual.is_some(), variant.is_empty());
        assert_eq!(ws.diagnostics.len(), usize::from(!variant.is_empty()));
        assert_eq!(ws.errors().count(), 0);
    }
}

#[test]
fn group_ids_and_backward_curves_match_the_live_view() {
    let model = "specification { element service } model { a = service b = service a -> b }
        views { view main { group 'Services' {include a,b} } }";
    let ws = load(&[
        source("m.c4", model),
        source(
            ".likec4/main.likec4.snap",
            "{id:'main',
        nodes:[{id:'@gr1',x:0,y:0,width:800,height:300},
               {id:'a',x:40,y:100,width:200,height:100},
               {id:'b',x:480,y:100,width:200,height:100}],
        edges:[{source:'a',target:'b',dir:'back',points:[[480,150],[240,150]]}]}",
        ),
    ]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let manual = ws.model.compute_view("main").unwrap().manual.unwrap();
    assert!(manual.nodes.contains_key("@group1"));
    assert_eq!(manual.edges[0].points, [(240.0, 150.0), (480.0, 150.0)]);
}

#[test]
fn likec4_can_save_a_frame_that_an_earlier_include_left_empty() {
    let model = "specification { element service } model { api = service db = service api -> db }
        views { view main { include * group 'Back' { include db } } }";
    let snapshot = "{id:'main',nodes:[
        {id:'@gr1',kind:'@group',children:[],x:0,y:0,width:320,height:180},
        {id:'api',x:0,y:300,width:320,height:180},
        {id:'db',x:600,y:300,width:320,height:180}],
        edges:[{source:'api',target:'db',controlPoints:[{x:460,y:500}]}]}";
    let check = |text: &str| load(&[source("m.c4", model), source(".likec4/main.likec4.snap", text)]);
    let ws = check(snapshot);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("main").unwrap();
    assert_eq!(view.nodes.len(), 2);
    let layout = view.manual.as_ref().unwrap();
    assert!(layout.matches(&view));
    assert_eq!(layout.nodes["db"].x, 600.0);
    assert_eq!(layout.edges[0].controls, [(460.0, 500.0)]);

    // A removed group, a previously populated frame or a lost element is still stale.
    for stale in [
        snapshot.replace("@gr1", "@gr2"),
        snapshot.replace("children:[]", "children:['db']"),
        snapshot.replace("id:'api'", "id:'old'"),
    ] {
        let ws = check(&stale);
        assert_eq!(ws.diagnostics.len(), 1);
        assert_eq!(ws.diagnostics[0].severity, Severity::Warning);
        assert!(ws.model.compute_view("main").unwrap().manual.is_none());
    }
}
