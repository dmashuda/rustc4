use super::*;

fn rustc4(args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

#[test]
fn a_source_is_named_with_slashes_on_every_platform() {
    assert_eq!(slashed("examples\\delivery\\delivery.c4", '\\'), "examples/delivery/delivery.c4");
    assert_eq!(slashed("examples/a\\b.c4", '/'), "examples/a\\b.c4");
}

/// An icon's file is found beside the model whether it is text or not,
/// and goes into a bundle with it.
#[test]
fn an_icon_is_read_from_a_file_that_is_text_or_not() {
    let dir = scratch("icons");
    let model = "likec4lib { icons { tech:db tech:unused } }
specification { element box }
model { b = box { icon ./logo.png }; c = box { icon ./logo.svg }; d = box { icon tech:db } }";
    std::fs::write(dir.join("m.c4"), model).unwrap();
    std::fs::write(dir.join("logo.png"), [0x89, b'P', b'N', b'G']).unwrap();
    std::fs::write(dir.join("logo.svg"), "<svg/>").unwrap();
    std::fs::create_dir_all(dir.join("icons/tech")).unwrap();
    std::fs::write(dir.join("icons/tech/db.svg"), "<svg/>").unwrap();
    std::fs::write(dir.join("icons/tech/unused.svg"), "<svg/>").unwrap();
    let sources = read_sources(std::slice::from_ref(&dir)).unwrap();
    let ws = c4_model::load(&sources);
    assert!(ws.diagnostics.is_empty() && ws.wanted.is_empty(), "{:?}", ws.diagnostics);
    let icon = |name: &str| ws.model.element(name).unwrap().style.icon.clone().unwrap();
    assert_eq!(icon("b"), "data:image/png;base64,iVBORw==");
    assert_eq!(icon("c"), "data:image/svg+xml;base64,PHN2Zy8+");

    assert_eq!(icon("d"), icon("c"));
    let again = site::unbundle(&site::bundle(&sources).unwrap()).unwrap();
    let mut names: Vec<_> = again.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["icons/tech/db.svg", "logo.png", "logo.svg", "m.c4"]);
    assert!(c4_model::load(&again).diagnostics.is_empty());
}

/// A fresh directory under the test's own temporary one.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(
        std::env::var("TEST_TMPDIR").unwrap_or_else(|_| std::env::temp_dir().display().to_string()),
    )
    .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn checks_and_lists() {
    assert_eq!(
        rustc4(&["check", "examples/shop.c4"]),
        (0, "ok: 14 elements, 15 relationships, 7 views\n".into(), String::new())
    );
    // The other example: LikeC4's own "Big Bank", as LikeC4 writes it.
    assert_eq!(rustc4(&["check", "examples/bigbank.c4"]).1, "ok: 19 elements, 26 relationships, 9 views\n");
    let (code, out, _) = rustc4(&["views", "examples/shop.c4"]);
    assert_eq!(code, 0);
    assert_eq!(out.lines().next(), Some("index\tLandscape"));
    assert_eq!(out.lines().count(), 7);
}

#[test]
fn problems_fail_the_check_with_a_place() {
    let dir = scratch("broken");
    std::fs::write(dir.join("m.c4"), "specification { element box }\nmodel {\n  a = box\n  a -> b\n}\n")
        .unwrap();
    let (code, out, err) = rustc4(&["check", dir.to_str().unwrap()]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("m.c4:4:8: error: There is no element 'b'."), "{err}");
    assert!(err.ends_with("1 error\n"));
}

#[test]
fn a_legend_is_there_unless_turned_off() {
    let dir = scratch("legend");
    let source = dir.join("m.c4");
    std::fs::write(&source, "specification { element box { notation 'A box' } } model { a = box }").unwrap();
    let (source, out_dir) = (source.to_str().unwrap(), dir.to_str().unwrap());
    let drawn = |args: &[&str], file: &str| {
        let (code, _, err) = rustc4(args);
        assert_eq!((code, err.as_str()), (0, ""));
        std::fs::read_to_string(dir.join(file)).unwrap()
    };
    let svg = drawn(&["export", "svg", source, "-o", out_dir], "index.svg");
    assert!(svg.contains(r#"<g class="legend">"#) && svg.contains(">A box</text>"));
    let json = drawn(&["export", "json", source, "-o", out_dir], "index.json");
    assert!(json.contains(r#""legend": {"#), "{json}");
    let site = drawn(&["build", source, "-o", out_dir], "views/index.svg");
    assert!(site.contains(r#"<g class="legend">"#));
    let svg = drawn(&["export", "svg", source, "-o", out_dir, "--no-legend"], "index.svg");
    assert!(!svg.contains("legend"));
    let site = drawn(&["build", source, "-o", out_dir, "--no-legend"], "views/index.svg");
    assert!(!site.contains("legend"));
}

#[test]
fn exports_every_view_in_each_format() {
    let dir = scratch("export");
    let out_dir = dir.to_str().unwrap();
    let (code, out, err) = rustc4(&["export", "svg", "examples/shop.c4", "-o", out_dir]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.lines().count(), 7);
    let svg = std::fs::read_to_string(dir.join("shop.svg")).unwrap();
    assert!(svg.starts_with("<svg ") && svg.contains("Storefront"));

    let (code, _, _) = rustc4(&["export", "json", "examples/shop.c4", "-o", out_dir, "--view", "api"]);
    assert_eq!(code, 0);
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("api.json")).unwrap()).unwrap();
    assert_eq!(json["id"], "api");
    assert!(json["nodes"].as_array().unwrap().len() > 4);
    assert!(!dir.join("shop.json").exists(), "only the view asked for");

    let (code, _, err) =
        rustc4(&["export", "png", "examples/shop.c4", "-o", out_dir, "--view", "index", "--scale", "1"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let png = std::fs::read(dir.join("index.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    // Written beside it and put in its place: what it was written as is gone.
    let left =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
    assert_eq!(left.filter(|name| name.ends_with(".tmp")).count(), 0);
}

#[test]
fn builds_a_site() {
    let dir = scratch("site");
    let (code, out, err) = rustc4(&["build", "examples/shop.c4", "-o", dir.to_str().unwrap()]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.ends_with(": 12 files, 7 views\n"), "{out}");
    for file in [
        "index.html",
        "style.css",
        "main.js",
        "rustc4_bg.wasm",
        "model.json",
        "views/index.svg",
        "views/orders.svg",
        "views/checkout.svg",
    ] {
        assert!(dir.join(file).is_file(), "{file}");
    }
    assert_eq!(&std::fs::read(dir.join("rustc4_bg.wasm")).unwrap()[..4], b"\0asm");
    let model: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("model.json")).unwrap()).unwrap();
    assert_eq!(model["sources"][0]["name"], "shop.c4");
    assert!(model["sources"][0]["text"].as_str().unwrap().contains("specification"));
}

#[test]
fn says_what_is_wrong_with_the_command() {
    assert_eq!(rustc4(&[]).0, 2);
    assert_eq!(rustc4(&["--help"]).0, 0);
    let (code, _, err) = rustc4(&["export", "gif", "examples/shop.c4"]);
    assert_eq!((code, err.as_str()), (2, "rustc4: export what? 'svg', 'png' or 'json', not 'gif'\n"));
    assert_eq!(rustc4(&["check"]).2, "rustc4: give at least one file or directory\n");
    assert!(rustc4(&["check", "nowhere"]).2.starts_with("rustc4: nowhere: "));
    let (code, _, err) = rustc4(&["export", "svg", "examples/shop.c4", "--view", "nope"]);
    assert_eq!(code, 2);
    assert_eq!(
        err,
        "rustc4: there is no view 'nope' (there are: index, shop, api, orders, checkout, checkoutSequence, production)\n"
    );
    assert_eq!(rustc4(&["frobnicate"]).2, "rustc4: unknown command 'frobnicate' (try --help)\n");
}

#[test]
fn bundles_and_answers_questions() {
    // Two "repositories": the shop, and another that adds to it.
    let dir = scratch("bundle");
    std::fs::create_dir_all(dir.join("audit")).unwrap();
    let extra = "specification { element service } model { extend shop { audit = service 'Audit log' } audit -> db 'writes' }";
    std::fs::write(dir.join("audit/audit.c4"), extra).unwrap();
    let bundle = dir.join("all.json");
    let (code, out, err) = rustc4(&[
        "bundle",
        "examples/shop.c4",
        dir.join("audit").to_str().unwrap(),
        "-o",
        bundle.to_str().unwrap(),
    ]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.ends_with("all.json: 2 files\n"), "{out}");
    // The bundle reads back as the model it was made from.
    let (_, out, _) = rustc4(&["check", bundle.to_str().unwrap()]);
    assert_eq!(out, "ok: 15 elements, 16 relationships, 7 views\n");
    assert_eq!(
        rustc4(&["bundle", "examples/shop.c4"]).2,
        "rustc4: bundle needs somewhere to write: -o <file.json>\n"
    );

    let (code, out, _) =
        rustc4(&["query", bundle.to_str().unwrap(), "--", "search", "audit", "--kind", "service"]);
    assert_eq!(code, 0);
    assert_eq!(out, "1 element:\n- shop.audit (Audit log, service)\n");
    let (_, out, _) = rustc4(&["query", bundle.to_str().unwrap(), "--", "element", "audit"]);
    assert!(out.contains("Written in: ") && out.contains("audit.c4:1"), "{out}");
    let (_, out, _) = rustc4(&["query", "examples/shop.c4", "--", "used-by", "shop.db", "2"]);
    assert!(out.contains("2 steps away"), "{out}");
    let (code, _, err) = rustc4(&["query", "examples/shop.c4", "--", "element", "nope"]);
    assert_eq!(code, 1);
    assert!(err.starts_with("There is no element 'nope'."));
    assert_eq!(
        rustc4(&["query", "examples/shop.c4", "--", "sing"]).2,
        "rustc4: unknown question 'sing' (try --help)\n"
    );
    assert!(rustc4(&["query", "examples/shop.c4"]).2.contains("put the question after '--'"));
}

#[test]
fn serve_wants_an_address_to_listen_on() {
    assert_eq!(
        rustc4(&["serve", "examples/shop.c4", "--host", "everyone"]).2,
        "rustc4: 'everyone' is not an address to listen on: use one like 127.0.0.1 or 0.0.0.0\n"
    );
    assert_eq!(host("0.0.0.0"), Ok(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
    assert!(host("::").is_ok_and(|a| a.is_unspecified()));
}

#[test]
fn builds_a_site_that_shows_what_changed_since_it_was_accepted() {
    let dir = scratch("build-review");
    let model = |name: &str| {
        format!(
            "specification {{ element box }} model {{ a = box '{name}' }} views {{ view index {{ include * }} }}"
        )
    };
    let (file, out) = (dir.join("m.c4"), dir.join("site"));
    let (file, out) = (file.to_str().unwrap(), out.to_str().unwrap());
    std::fs::write(file, model("Before")).unwrap();
    let built = || -> serde_json::Value {
        let model = std::fs::read(dir.join("site/model.json")).unwrap();
        serde_json::from_slice(&model).unwrap()
    };
    let text = |value: &serde_json::Value| value[0]["text"].as_str().unwrap().to_string();

    // Without being asked, a site is as it was: the model alone.
    assert_eq!(rustc4(&["build", file, "-o", out]).0, 0);
    assert!(built().get("baseline").is_none());
    assert!(!dir.join("m.baseline.json").exists());

    // For a review: the design as first built is what it is compared with.
    assert_eq!(rustc4(&["build", file, "-o", out, "--review"]).0, 0);
    assert!(text(&built()["baseline"]).contains("'Before'"));
    std::fs::write(file, model("After")).unwrap();
    rustc4(&["build", file, "-o", out, "--review"]);
    let site = built();
    assert!(text(&site["sources"]).contains("'After'") && text(&site["baseline"]).contains("'Before'"));

    // Accepted: the design as it stands is, from here.
    let (code, said, _) = rustc4(&["accept", file]);
    assert_eq!(code, 0);
    let kept = dir.join("m.baseline.json");
    assert_eq!(said, format!("accepted: 1 element, 0 relationships, 1 view, kept in {}\n", kept.display()));
    rustc4(&["build", file, "-o", out, "--review"]);
    assert!(text(&built()["baseline"]).contains("'After'"));
    assert_eq!(rustc4(&["query", file, "--", "changes"]).1, "No view differs from what it was.\n");
}

#[test]
fn remote_icons_are_omitted_from_diagrams() {
    let dir = scratch("offline");
    let file = dir.join("m.c4");
    std::fs::write(&file, "specification { element box }
        model { a = box { icon https://icons.invalid/a.svg }; b = box { icon 'HTTP://icons.invalid/b.svg' } }").unwrap();
    for format in ["svg", "json"] {
        let (code, _, err) = rustc4(&["export", format, file.to_str().unwrap(), "-o", dir.to_str().unwrap()]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(err.matches("Remote icons are not supported").count(), 2);
        let output = std::fs::read_to_string(dir.join(format!("index.{format}"))).unwrap();
        assert!(!output.contains("icons.invalid"));
    }
}

#[cfg(unix)]
#[test]
fn skipped_links_are_reported_once_even_when_no_models_remain() {
    use std::os::unix::fs::symlink;
    let root = scratch("skipped-links");
    let app = root.join("app");
    let other = root.join("other");
    std::fs::create_dir(&app).unwrap();
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("more.c4"), "model { b = box }").unwrap();
    symlink(&other, app.join("linked")).unwrap();
    symlink(root.join("missing"), app.join("broken.c4")).unwrap();

    let path = app.to_str().unwrap();
    let (code, _, err) = rustc4(&["check", path]);
    assert_ne!(code, 0);
    assert!(err.contains("skipped links") && err.contains("no .c4 files found"), "{err}");

    std::fs::write(app.join("main.c4"), "specification { element box } model { a = box }").unwrap();
    let (code, out, err) = rustc4(&["check", path]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("1 element"), "{out}");
    assert_eq!(err.matches("warning:").count(), 1, "{err}");
    assert!(err.contains("linked") && err.contains("broken.c4") && err.contains("separate input"), "{err}");
    let (code, out, err) = rustc4(&["check", path, other.to_str().unwrap()]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("2 elements"), "{out}");
}

#[test]
fn a_selected_project_survives_bundling_with_its_imports_and_icons() {
    let dir = scratch("project-bundle");
    let path = dir.to_str().unwrap();
    let bundle = dir.join("model.json");
    let bundle = bundle.to_str().unwrap();
    std::fs::create_dir_all(dir.join("shop/sub")).unwrap();
    std::fs::create_dir_all(dir.join("lib/art")).unwrap();
    std::fs::write(dir.join("lib/.likec4rc"), r#"{"name":"lib","imageAliases":{"@db-icons":"./art"}}"#)
        .unwrap();
    std::fs::write(dir.join("lib/art/db.svg"), "<svg/>").unwrap();
    std::fs::write(
        dir.join("lib/main.c4"),
        "specification { element box }
        model { db = box { icon @db-icons/db.svg } other = box } views { view library { include * } }",
    )
    .unwrap();
    std::fs::write(dir.join("shop/.likec4.config.json"), r#"{"name":"shop"}"#).unwrap();
    std::fs::write(
        dir.join("shop/sub/main.c4"),
        "import db from 'lib'
        specification { element box } model { web = box web -> db } views { view store { include * } }",
    )
    .unwrap();
    assert_eq!(
        rustc4(&["check", path, "--project", "shop"]),
        (0, "ok: 2 elements, 1 relationship, 2 views\n".into(), String::new())
    );
    assert_eq!(rustc4(&["check", path, "--project", "missing"]).0, 2);
    assert_eq!(
        rustc4(&["check", path]).1,
        "lib: 2 elements, 0 relationships, 2 views\nshop: 2 elements, 1 relationship, 2 views\n"
    );
    assert_eq!(rustc4(&["bundle", path, "--project", "shop", "-o", bundle]).0, 0);
    assert!(rustc4(&["views", bundle]).1.starts_with("index\tLandscape view\nstore\t"));
    assert!(rustc4(&["views", bundle, "--project", "lib"]).1.starts_with("index\tLandscape view\nlibrary\t"));
    let sources = read_sources(&[bundle.into()]).unwrap();
    let ws = c4_model::load(&sources);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(
        ws.model.element("@lib.db").unwrap().style.icon.as_deref(),
        Some("data:image/svg+xml;base64,PHN2Zy8+")
    );
}

#[test]
fn multiple_projects_require_a_choice_before_publishing_or_querying() {
    let dir = scratch("choose-project");
    for name in ["shop", "payments"] {
        let root = dir.join(name);
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join(".likec4rc"), format!(r#"{{"name":"{name}"}}"#)).unwrap();
        std::fs::write(root.join("main.c4"),format!(
            "specification {{ element box }} model {{ app = box }} views {{ view {name} {{ include * }} }}"
        )).unwrap();
    }
    let shop = dir.join("shop");
    let shop = shop.to_str().unwrap();
    let pay = dir.join("payments");
    let pay = pay.to_str().unwrap();
    let out = dir.join("out");
    let dest = out.to_str().unwrap();
    let bundle = out.join("model.json");
    assert_eq!(rustc4(&["check", shop, pay]).0, 0);
    for args in [
        vec!["views", shop, pay],
        vec!["export", "json", shop, pay, "-o", dest],
        vec!["build", shop, pay, "-o", dest, "--review"],
        vec!["bundle", shop, pay, "-o", bundle.to_str().unwrap()],
        vec!["accept", shop, pay],
        vec!["query", shop, pay, "--", "overview"],
        vec!["serve", shop, pay, "--port", "0"],
        vec!["mcp", shop, pay],
    ] {
        let (code, stdout, stderr) = rustc4(&args);
        assert_eq!(code, 2, "{args:?}");
        assert!(stdout.is_empty());
        assert_eq!(stderr, "rustc4: 2 projects (shop, payments): choose one with --project <name>\n");
        assert!(!out.exists());
        assert!(!dir.join("shop/rustc4-baseline.json").exists());
    }
    assert_eq!(rustc4(&["export", "json", shop, pay, "--project", "payments", "-o", dest]).0, 0);
    assert!(out.join("index.json").exists());
    assert!(out.join("payments.json").exists());
    assert!(!out.join("shop.json").exists());
    assert_eq!(rustc4(&["build", shop, pay, "--project", "payments", "-o", dest]).0, 0);
    assert!(out.join("views/payments.svg").exists());
    assert!(rustc4(&["views", bundle.to_str().unwrap()]).1.starts_with("index\tLandscape view\npayments\t"));
}

#[test]
fn a_mixed_workspace_can_select_its_unconfigured_files() {
    let root = scratch("default-project");
    let path = root.to_str().unwrap();
    let provider = root.join("a");
    std::fs::create_dir(&provider).unwrap();
    std::fs::write(provider.join(".likec4rc"), r#"{"name":"lib"}"#).unwrap();
    let model = "specification { element box } model { a = box } views { view local { include * } }";
    std::fs::write(root.join("main.c4"), model).unwrap();
    // An empty project directory cannot hide the only model.
    assert!(rustc4(&["views", path]).1.starts_with("index\tLandscape view\nlocal\t"));
    std::fs::write(provider.join("lib.c4"), model.replace("local", "library")).unwrap();
    let (code, _, err) = rustc4(&["views", path]);
    assert_eq!(code, 2);
    assert!(err.contains("default, lib"));
    assert!(rustc4(&["views", path, "--project", "default"]).1.starts_with("index\tLandscape view\nlocal\t"));
}

#[test]
fn unrelated_files_keep_anonymous_view_links_and_baselines_intact() {
    let dir = scratch("anonymous-views");
    let path = dir.to_str().unwrap();
    std::fs::create_dir_all(dir.join("arch/more")).unwrap();
    std::fs::write(
        dir.join("arch/model.c4"),
        "specification { element box } model { a = box 'A' }
        views { view of a { include * } view { include * } view filt { include a } }",
    )
    .unwrap();
    let views = rustc4(&["views", path]);
    assert_eq!(views.0, 0);
    assert_eq!(views.1.lines().count(), 4);
    assert_eq!(rustc4(&["accept", path]).0, 0);
    for extra in ["arch/more/extra.c4", "extra.c4", "model.c4"] {
        std::fs::write(dir.join(extra), "model {}").unwrap();
        assert_eq!(rustc4(&["views", path]), views);
        assert_eq!(
            rustc4(&["query", path, "--", "changes"]),
            (0, "No view differs from what it was.\n".into(), String::new())
        );
    }
    let bundle = dir.join("bundle.json");
    let bundle = bundle.to_str().unwrap();
    assert_eq!(rustc4(&["bundle", path, "-o", bundle]).0, 0);
    assert_eq!(rustc4(&["views", bundle]), views);
}

#[test]
fn json_keeps_view_notes_and_internal_deployment_paths_off_the_visible_ids() {
    let dir = scratch("view-notes");
    let file = dir.join("notes.c4");
    std::fs::write(
        &file,
        "specification { element box deploymentNode vm }
        model { a = box { sub = box } b = box }
        deployment { vm prod { x = instanceOf a y = instanceOf b x.sub -> y 'calls' } }
        views { deployment view live {
            include prod.x with { notes '''**Box**''' }
            include prod.x -> prod.y with { description 'Details' notes 'Line' }
        } }",
    )
    .unwrap();
    assert_eq!(rustc4(&["export", "json", file.to_str().unwrap(), "-o", dir.to_str().unwrap()]).0, 0);
    let diagram: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("live.json")).unwrap()).unwrap();
    assert_eq!(diagram["nodes"][0]["notes"], "**Box**");
    assert!(diagram["nodes"][1].get("notes").is_none());
    let edge = &diagram["edges"][0];
    assert_eq!(edge["source"], "prod.x");
    assert_eq!(edge["target"], "prod.y");
    assert_eq!(edge["deployedEnds"][0]["source"], "prod.x.sub");
    assert_eq!(edge["deployedEnds"][0]["target"], "prod.y");
    assert_eq!(edge["description"], "Details");
    assert_eq!(edge["notes"], "Line");
}

#[test]
fn exporting_a_named_diff_marks_only_the_requested_proposal() {
    let dir = scratch("diff");
    let source = dir.join("proposal.c4");
    std::fs::write(
        &source,
        "specification { element box }
        model { a = box; b = box; a -> b 'Old' }
        diff plan {
            remove { a -> b 'Old' }
            add { c = box; a -> c }
            views { dynamic view example { a -> c 'New' } }
        }",
    )
    .unwrap();
    let source = source.to_str().unwrap();
    let out = dir.to_str().unwrap();
    let export = |extra: &[&str]| {
        let mut args = vec!["export", "json", source, "-o", out];
        args.extend_from_slice(extra);
        rustc4(&args)
    };
    let diagram = || {
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(dir.join("index.json")).unwrap()).unwrap()
    };
    let (code, _, err) = export(&[]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(diagram()["nodes"].as_array().unwrap().len(), 2);
    assert!(!dir.join("example.json").exists());
    let (code, _, err) = export(&["--diff", "plan"]);
    assert_eq!(code, 0, "{err}");
    assert!(dir.join("example.json").exists());
    let diff = diagram();
    assert_eq!(diff["nodes"][2]["mark"]["delta"], "Added");
    assert_eq!(diff["edges"][0]["mark"]["delta"], "Added");
    assert_eq!(diff["edges"][1]["mark"]["delta"], "Removed");
    let (code, _, err) = export(&["--diff", "missing"]);
    assert_ne!(code, 0);
    assert!(err.contains("missing") && err.contains("plan"), "{err}");
    assert_eq!(diagram(), diff);
}

#[test]
fn diff_edits_the_selected_project_only_and_refuses_conflicts_before_writing() {
    let dir = scratch("apply-diff");
    for name in ["one", "two"] {
        let folder = dir.join(name);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join(".likec4rc"), format!(r#"{{"name":"{name}"}}"#)).unwrap();
        std::fs::write(
            folder.join("a.c4"),
            "specification { element box } model { a = box; b = box; a -> b }",
        )
        .unwrap();
        std::fs::write(
            folder.join("b.c4"),
            "diff q { remove { a -> b } add { c = box; a -> c } }\ndiff alt { remove { a -> b } }",
        )
        .unwrap();
    }
    let base = dir.join("one/a.c4");
    let plan = dir.join("one/b.c4");
    let read = |path: &Path| std::fs::read_to_string(path).unwrap();
    let original = (read(&base), read(&plan));
    let run = |verb: &str, name: &str, dry: bool| {
        let mut args = vec!["diff", verb, name, dir.to_str().unwrap(), "--project", "one"];
        if dry {
            args.push("--dry-run");
        }
        rustc4(&args)
    };
    let (code, _, error) = run("apply", "q", false);
    assert_ne!(code, 0);
    assert!(error.contains("overlaps"), "{error}");
    assert_eq!((read(&base), read(&plan)), original);
    assert_eq!(run("discard", "alt", false).0, 0);
    let (code, out, err) = run("apply", "q", true);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("- a -> b") && out.contains("+ model { c = box; a -> c }"), "{out}");
    assert_eq!(read(&base), original.0);
    assert!(read(&plan).contains("diff q"));
    assert_eq!(run("apply", "q", false).0, 0);
    assert!(!read(&base).contains("a -> b"));
    assert!(read(&plan).contains("model { c = box; a -> c }"));
    assert_eq!((read(&dir.join("two/a.c4")), read(&dir.join("two/b.c4"))), original);
    assert_ne!(run("apply", "q", false).0, 0);
}

#[test]
fn json_and_svg_share_the_background_label_colors_and_opacity() {
    let dir = scratch("export-background");
    let model = dir.join("orders.c4");
    std::fs::write(
        &model,
        "specification {
        color glass rgba(18, 111, 201, 24%)
        element service { style { color glass } }
    }
    model { api = service 'Orders'; db = service 'Storage'; api -> db 'Writes' { color glass } }
    views { view index { group 'Services' { color glass; opacity 50%; include api, db } } }",
    )
    .unwrap();
    for background in [None, Some("#fff"), Some("#111")] {
        let export = |format: &str| {
            let mut args = vec!["export", format, model.to_str().unwrap(), "-o", dir.to_str().unwrap()];
            if let Some(color) = background {
                args.extend(["--background", color]);
            }
            let (code, _, err) = rustc4(&args);
            assert_eq!((code, err.as_str()), (0, ""));
            std::fs::read_to_string(dir.join(format!("index.{format}"))).unwrap()
        };
        let diagram: serde_json::Value = serde_json::from_str(&export("json")).unwrap();
        let svg = export("svg");
        assert_eq!(diagram["background"].as_str(), background);
        let nodes = diagram["nodes"].as_array().unwrap();
        let api = nodes.iter().find(|node| node["id"] == "api").unwrap();
        let group = nodes.iter().find(|node| node["group"] == true).unwrap();
        assert_eq!(api["fillOpacity"], 0.239);
        assert_eq!(group["fillOpacity"], 0.12);
        assert!(svg.contains(r#"opacity="0.239""#) && svg.contains(r#"fill-opacity="0.12""#));
        for item in [api, group, &diagram["edges"][0]] {
            let label = &item["labels"][0];
            let color = label["color"].as_str().unwrap();
            let text = label["text"].as_str().unwrap();
            let neutral = label["neutral"].as_bool().unwrap_or(false);
            assert_eq!(neutral, background.is_none());
            let attr = if neutral { r#" data-neutral="true""# } else { "" };
            assert!(svg.contains(&format!(r#"fill="{color}"{attr}>{text}</text>"#)), "{label}");
        }
    }
}

#[test]
fn an_unreachable_include_reports_an_error_but_keeps_the_local_model() {
    let root = scratch("partial-includes");
    let shop = root.join("shop");
    std::fs::create_dir_all(shop.join("local")).unwrap();
    std::fs::create_dir(root.join("shared")).unwrap();
    std::fs::write(
        shop.join(".likec4rc"),
        r#"{"name":"shop","include":{"paths":["../shared","local","missing"]}}"#,
    )
    .unwrap();
    std::fs::write(shop.join("m.c4"), "specification { element service } model { app = service }").unwrap();
    std::fs::write(shop.join("local/a.c4"), "model { local = service }").unwrap();
    std::fs::write(root.join("shared/b.c4"), "model { outside = service }").unwrap();
    let path = shop.to_str().unwrap();
    let dest = root.join("out");
    for args in
        [vec!["check", path], vec!["views", path], vec!["export", "json", path, "-o", dest.to_str().unwrap()]]
    {
        let (code, out, err) = rustc4(&args);
        assert_eq!(code, 1, "{args:?} {err}");
        assert_eq!(err.matches(".likec4rc:1:1: error: Cannot read include.paths").count(), 2, "{err}");
        if args[0] == "views" {
            assert!(out.contains("index"));
        }
    }
    let diagram = std::fs::read_to_string(dest.join("index.json")).unwrap();
    assert!(diagram.contains("app") && diagram.contains("local"));
    assert!(!diagram.contains("outside"));
}

#[test]
fn unsupported_exclusions_preserve_the_project_and_other_selection_rules() {
    let root = scratch("unsupported-exclude");
    let shop = root.join("shop");
    let shared = root.join("shared");
    std::fs::create_dir_all(shop.join("archive")).unwrap();
    std::fs::create_dir(&shared).unwrap();
    std::fs::write(
        shop.join(".likec4rc"),
        r#"{"name":"shop","include":{"paths":["../shared"]},"exclude":["!keep.c4","archive/**"]}"#,
    )
    .unwrap();
    std::fs::write(shop.join("m.c4"), "specification { element service } model { app = service app -> api }")
        .unwrap();
    std::fs::write(shop.join("archive/old.c4"), [0xff]).unwrap();
    std::fs::write(shared.join("api.c4"), "model { api = service }").unwrap();
    let (code, out, err) = rustc4(&["check", root.to_str().unwrap(), "--project", "shop"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("2 elements"), "{out}");
    assert_eq!(err.matches("warning:").count(), 1);
    assert!(err.contains("!keep.c4") && err.contains("not supported yet"), "{err}");
}

#[test]
fn checking_all_projects_reports_each_missing_include_even_without_local_files() {
    let root = scratch("check-includes");
    for name in ["healthy", "partial", "empty"] {
        let dir = root.join(name);
        std::fs::create_dir(&dir).unwrap();
        let mut config = serde_json::json!({"name":name});
        if name != "healthy" {
            config["include"] = serde_json::json!({"paths":["missing"]});
        }
        std::fs::write(dir.join(".likec4rc"), config.to_string()).unwrap();
        if name != "empty" {
            std::fs::write(dir.join("m.c4"), "model {}").unwrap();
        }
    }
    let (code, out, err) = rustc4(&["check", root.to_str().unwrap()]);
    assert_eq!(code, 1, "{err}");
    assert!(out.contains("healthy:") && !out.contains("partial:"), "{out}");
    for name in ["partial", "empty"] {
        assert_eq!(
            err.matches(&format!("{name}/.likec4rc:1:1: error: Cannot read include.paths")).count(),
            1,
            "{err}"
        );
    }
}

#[test]
fn extended_exclusions_apply_before_reading_and_publishing_shared_files() {
    let root = scratch("extended-exclude");
    let shop = root.join("shop");
    let shared = root.join("shared");
    for dir in [&shop, &shared] {
        std::fs::create_dir(dir).unwrap();
        std::fs::write(dir.join("draft.c4"), [0xff]).unwrap();
        std::fs::write(dir.join("test.c4"), "model { secret = service }").unwrap();
    }
    std::fs::write(shop.join("zzmodel.c4"), "specification {element service} model { live = service }")
        .unwrap();
    std::fs::write(shared.join("zzkeep.c4"), "model { kept = service }").unwrap();
    for pattern in
        ["@(draft|test).c4", "!(zz)*.c4", "+(draft|test).c4", "?(draft|test).c4", "*(draft|test).c4"]
    {
        let config = serde_json::json!({"name":"shop","include":{"paths":["../shared"]},"exclude":[pattern]});
        std::fs::write(shop.join(".likec4rc"), config.to_string()).unwrap();
        let bundle = root.join("out.json");
        let (code, _, err) = rustc4(&[
            "bundle",
            shop.to_str().unwrap(),
            shared.to_str().unwrap(),
            "-o",
            bundle.to_str().unwrap(),
        ]);
        assert_eq!((code, err), (0, String::new()), "{pattern}");
        let text = std::fs::read_to_string(&bundle).unwrap();
        assert!(!text.contains("secret"));
        assert!(text.contains("zzkeep.c4") && text.contains("zzmodel.c4"));
    }
}
