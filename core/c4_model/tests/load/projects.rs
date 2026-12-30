use super::*;
use crate::load;

fn source(name: &str, text: &str) -> Source {
    Source { name: name.into(), text: text.into() }
}

fn shop(shop: &str) -> Vec<Source> {
    vec![
        source("shop/likec4.config.json", r#"{"name":"shop","imageAliases":{"@icons":"art"}}"#),
        source("shop/sub/main.c4", shop),
        source("shop/lib/.likec4rc", r#"{"name":"lib","imageAliases":{"@icons":"media"}}"#),
        source("shop/lib/src/main.c4", "specification { element service { style { color green } } element system }
            model { pay = system 'Pay' { api = service 'API' { icon @icons/card.svg } db = service 'DB' api -> db }
              other = system pay -> other }
            views { view index { include * } }"),
        source("shop/lib/media/card.svg", "<svg/>"),
    ]
}

#[test]
fn a_nested_project_exports_only_the_selected_subtree() {
    let sources = shop(
        "import { pay } from 'lib'
        specification { element service }
        model { web = service { link @docs/help.md 'Help' } web -> pay.api }
        views { view index { include * } view all { include pay.**, web } }",
    );
    let ws = load(&sources);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.elements.len(), 4);
    assert_eq!(ws.model.relations.len(), 1);
    assert_eq!(ws.model.views.len(), 2);
    assert!(ws.model.find("other").is_none());
    let api = ws.model.element("@lib.pay.api").unwrap();
    assert_eq!(api.origin.file, "shop/lib/src/main.c4");
    assert_eq!(api.style.color, "green");
    assert_eq!(api.style.icon.as_deref(), Some("data:image/svg+xml;base64,PHN2Zy8+"));
    assert_eq!(ws.model.element("web").unwrap().links, [("@docs/help.md".into(), "Help".into())]);
    assert_eq!(ws.model.find("pay.api"), ws.model.find("@lib.pay.api"));
    for (view, target) in [("index", "@lib.pay"), ("all", "@lib.pay.api")] {
        let diagram = ws.model.compute_view(view).unwrap();
        assert_eq!(diagram.edges.len(), 1);
        assert_eq!(diagram.edges[0].source, "web");
        assert_eq!(diagram.edges[0].target, target);
    }
}

#[test]
fn importing_twice_does_not_duplicate_or_show_an_unconnected_root() {
    let mut sources = shop(
        "import pay from 'lib'
        specification { element box } model { web = box }
        views { view index { include * } }",
    );
    sources.push(source("shop/other.c4", "import { pay } from 'lib'"));
    let ws = load(&sources);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.elements.len(), 4);
    assert_eq!(ws.model.compute_view("index").unwrap().nodes.len(), 1);
}

#[test]
fn imports_must_name_distinct_roots_in_another_project() {
    let ws = load(&shop(
        "import pay, db, missing from 'lib'
        import pay from 'shop'
        specification { element box } model { pay = box missing = box }",
    ));
    let messages: Vec<_> = ws.errors().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Cannot import '@lib.pay'. The name 'pay' is already in use.",
            "Project 'lib' has no top-level element 'db'.",
            "Project 'lib' has no top-level element 'missing'.",
            "Project 'shop' cannot import itself.",
        ]
    );
}

#[test]
fn icon_aliases_are_relative_to_the_config_and_links_stay_literal() {
    let sources = shop(
        "specification { element box }
        model { a = box { icon @icons/a.png } b = box { icon @/b.svg }
        c = box { icon @unknown/no.svg link @icons/a.png } }",
    );
    let ws = load(&sources);
    assert_eq!(ws.wanted, ["shop/art/a.png", "shop/images/b.svg"]);
    assert_eq!(ws.errors().count(), 2);
    assert_eq!(ws.model.element("c").unwrap().links[0].0, "@icons/a.png");
    assert!(ws.diagnostics.iter().any(|d| d.message.contains("Unknown image alias '@unknown'")));
}

#[test]
fn invalid_project_definitions_are_reported_at_the_config() {
    for json in [
        "{",
        r#"{"name":"a.b"}"#,
        r#"{"name":"lib","imageAliases":{"@bad":"/etc"}}"#,
        r#"{"name":"lib","imageAliases":{"bad":"images"}}"#,
        r#"{"name":"shop"}"#,
    ] {
        let mut sources = shop("specification { element box } model { a = box }");
        sources[2].text = json.into();
        let ws = load(&sources);
        assert_eq!(ws.errors().next().unwrap().file, "shop/lib/.likec4rc");
        assert_eq!(ws.model.elements.len(), 1);
    }
}

#[test]
fn imported_icon_and_fill_keep_the_providers_color() {
    let mut sources = shop(
        "import { pay } from 'lib'
        specification { color brand #abcdef }
        views { view index { include pay.** } }",
    );
    sources[3].text = sources[3].text.replace(
        "element service { style { color green } }",
        "color brand #12345680 element service { style { color brand; iconColor brand } }",
    );
    let ws = load(&sources);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let api = ws.model.element("@lib.pay.api").unwrap();
    assert_eq!(api.style.color, "#12345680");
    assert_eq!(api.style.icon_color.as_deref(), Some("#12345680"));
}

#[test]
fn project_globs_match_whole_components_and_their_descendants() {
    let files = [source(
        "shop/.likec4rc",
        r#"{"name":"shop","exclude":[
        "archive/**", "./drafts/**", "tmp-?.{likec4,c4}", "test[0-9].c4", "bang[!0-9].c4", "letter[^0-9].c4", "src/**/old*.c4", "**/private"
    ]}"#,
    )];
    let projects = Projects::new(&files);
    for path in [
        "archive/a.c4",
        "lib/archive/a.c4",
        "drafts/file.likec4",
        "tmp-é.c4",
        "sub/tmp-x.likec4",
        "test1.c4",
        "bang!.c4",
        "letterX.c4",
        "lib/src/a/b/old-2.c4",
        "src/old.c4",
        "private/a.c4",
        "lib/private/b.c4",
    ] {
        assert!(!projects.accepts(&format!("shop/{path}")), "{path}");
    }
    for path in [
        "archives/file.c4",
        "src/notold.c4",
        "notprivate/a.c4",
        "lib/drafts/file.c4",
        "tmp-ya.c4",
        "testb.c4",
        "bangX.c4",
        "letter2.c4",
        "src/other.c4",
        "other/old.c4",
    ] {
        assert!(projects.accepts(&format!("shop/{path}")), "{path}");
    }
    assert!(projects.accepts("other/archive/a.c4"));
}

#[test]
fn shared_sources_have_one_owner_and_keep_their_source_locations() {
    let files = [
        source(
            "shop/.likec4rc",
            r#"{"name":"shop","include":{"paths":["../shared","../shared/."],"maxDepth":1,"fileThreshold":1},"exclude":["./archive/**"]}"#,
        ),
        source("shop/model.c4", "specification {element service} model { a = service a -> b }"),
        source("shared/api.c4", "model { b = service }"),
        source("shared/sub/work.c4", "model { c = service }"),
        source("shared/sub/sub/old.c4", "invalid"),
        source("shared/archive/ignore.c4", "invalid"),
        source("shared/lib/.likec4rc", r#"{"name":"lib"}"#),
        source("shared/lib/model.c4", "specification { element app } model { billing = app }"),
    ];
    let projects = Projects::new(&files);
    assert_eq!(projects.ids().len(), 2);
    assert_eq!(projects.owner("shared/api.c4"), Some(0));
    assert_eq!(projects.owner("shared-extra/file.c4"), None);
    assert_eq!(projects.owner("shared/lib/model.c4"), Some(6));
    let ws = projects.load(Some(0));
    assert_eq!(ws.diagnostics.len(), 1, "{:?}", ws.diagnostics);
    assert_eq!(ws.diagnostics[0].severity, Severity::Warning);
    assert!(ws.diagnostics[0].message.contains("include.fileThreshold"));
    assert_eq!(ws.model.elements.len(), 3);
    assert_eq!(ws.model.element("b").unwrap().origin.file, "shared/api.c4");
    assert_eq!(ws.model.relations.len(), 1);
    assert_eq!(projects.load(Some(6)).model.elements.len(), 1);
}

#[test]
fn unsafe_paths_and_invalid_selection_options_are_config_errors() {
    for fields in [
        r#""include":{"paths":["https://example.org/x"]}"#,
        r#""include":{"paths":["//host/share"]}"#,
        r#""include":{"paths":["/tmp"]}"#,
        r#""include":{"paths":["C:/dir"]}"#,
        r#""include":{"paths":["..\\bad"]}"#,
        r#""include":{"paths":[""]}"#,
        r#""include":{"paths":"local"}"#,
        r#""include":{"paths":[],"maxDepth":0}"#,
        r#""include":{"paths":[],"fileThreshold":10001}"#,
        r#""exclude":true"#,
        r#""exclude":["bad["]"#,
        r#""exclude":[5]"#,
    ] {
        let files =
            [source(".likec4rc", &format!(r#"{{"name":"shop",{fields}}}"#)), source("m.c4", "model {}")];
        let projects = Projects::new(&files);
        assert_eq!(projects.include_dirs().count(), 0);
        let ws = projects.load(projects.first());
        assert!(ws.errors().any(|d| d.file == ".likec4rc"), "{fields}");
    }
}

#[test]
fn unsupported_exclude_patterns_warn_individually_and_keep_other_patterns() {
    let files = [
        source(
            "shop/.likec4rc",
            r#"{"name":"shop","exclude":["!keep.c4","old/**","src/@(a|b.c4","*(a|aa).c4","*.bak.c4"]}"#,
        ),
        source("shop/m.c4", "model {}"),
        source("shop/old/invalid.c4", "ignored"),
        source("shop/test.bak.c4", "ignored"),
    ];
    let projects = Projects::new(&files);
    assert_eq!(projects.name(projects.first()), "shop");
    let ws = projects.load(projects.first());
    assert_eq!(ws.diagnostics.len(), 3, "{:?}", ws.diagnostics);
    for (d, pattern) in ws.diagnostics.iter().zip(["!keep.c4", "src/@(a|b.c4", "*(a|aa).c4"]) {
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.file, "shop/.likec4rc");
        assert!(d.message.contains(pattern) && d.message.contains("not supported yet"), "{d}");
    }
}

#[test]
fn extended_exclusions_match_repetitions_choices_and_nested_groups() {
    for (pattern, skipped, kept) in [
        ("**/@(draft|test).c4", "lib/test.c4", "lib/contest.c4"),
        ("@(a|b).c4", "lib/b.c4", "ba.c4"),
        ("pre?(a|b).c4", "pre.c4", "preab.c4"),
        ("pre?(a|b).c4", "prea.c4", "prec.c4"),
        ("pre+(a|b).c4", "preaba.c4", "pre.c4"),
        ("pre*(a|b).c4", "pre.c4", "prez.c4"),
        ("pre*(a|b).c4", "prebbba.c4", "prebza.c4"),
        ("@(src/lib|tmp)/draft.c4", "src/lib/draft.c4", "lib/draft.c4"),
        ("!(*.draft).@(c4|md)", "test.draft.old.c4", "test.draft.c4"),
        ("!(zz)*.c4", "a.c4", "zzkeep.c4"),
        ("!(*.test).c4", "a.test.old.c4", "a.test.c4"),
        ("lib/!(ok|keep).c4", "lib/extra.c4", "lib/keep.c4"),
        ("./@(tmp|old)/**", "tmp/a.c4", "nested/tmp/a.c4"),
        ("**/@(one|two)/+(a|b).{c4,likec4}", "src/one/aba.likec4", "src/two/c.c4"),
        ("@(test-?|v[0-9]|@(x|y)z).c4", "yz.c4", "vA.c4"),
        ("@(test-?|v[0-9]|@(x|y)z).c4", "test-é.c4", "test-22.c4"),
        ("@(test-?|v[0-9]|@(x|y)z).c4", "v2.c4", "vz.c4"),
        ("@(a[|]b|[!]).c4", "a|b.c4", "b.c4"),
        ("@(tmp|old)", "src/old/b.c4", "src/older/b.c4"),
        ("+(a|ab|ba)b.c4", "aaaaab.c4", "abaabaabaabaabaabaabaabaabaabaabaabaabaabaaba.c4"),
        ("@(ab|cd)!(x|y)*.c4", "abz.c4", "cdx.c4"),
        ("tmp/!(keep.c4)", "tmp/skip.c4", "tmp/keep.c4"),
        ("*(?(a)|b)c.c4", "abc.c4", "aacb.c4"),
    ] {
        let config = serde_json::json!({"name":"shop","exclude":[pattern]});
        let files = [source("shop/.likec4rc", &config.to_string())];
        let projects = Projects::new(&files);
        assert!(projects.diagnostics.is_empty(), "{pattern}: {:?}", projects.diagnostics);
        assert!(!projects.accepts(&format!("shop/{skipped}")), "{pattern} should exclude {skipped}");
        assert!(projects.accepts(&format!("shop/{kept}")), "{pattern} should keep {kept}");
    }
}

#[test]
fn deeply_nested_groups_are_skipped_without_discarding_valid_patterns() {
    let nested = format!("{}draft{}.c4", "@(".repeat(1000), ")".repeat(1000));
    let config = serde_json::json!({"name":"shop","exclude":[nested, "old/**"]});
    let files = [source("shop/.likec4rc", &config.to_string()), source("shop/m.c4", "model {}")];
    let projects = Projects::new(&files);
    assert_eq!(projects.diagnostics.len(), 1);
    assert_eq!(projects.diagnostics[0].severity, Severity::Warning);
    assert!(!projects.accepts("shop/old/file.c4"));
    assert!(projects.accepts("shop/draft.c4"));
}
