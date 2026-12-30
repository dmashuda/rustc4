use super::*;
use crate::tests::scratch;

fn read(paths: &[PathBuf]) -> Result<Inputs, String> {
    super::read(paths, None, &mut std::io::sink())
}

fn assert_blocked_include(path: &Path) {
    let input = read(&[path.to_owned()]).unwrap();
    assert_eq!(input.sources.len(), 2);
    assert_eq!(input.selection_errors.len(), 1);
    assert!(input.workspace().errors().any(|d| d.message.contains("include.paths")));
}

const MODEL: &str = "specification { element box }
model { one = box { descriptionFile ../shared/readme.md; icon ../shared/icon.svg } }";

#[test]
fn a_second_root_must_be_explicit() {
    let root = scratch("roots");
    let project = root.join("project");
    let shared = root.join("shared");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&shared).unwrap();
    fs::write(shared.join("readme.md"), "Shared text").unwrap();
    fs::write(shared.join("icon.svg"), "<svg/>").unwrap();
    let file = project.join("m.c4");
    fs::write(&file, MODEL).unwrap();
    for model in [file, project] {
        let sources = read(std::slice::from_ref(&model)).unwrap().sources;
        assert_eq!(sources.len(), 1);
        assert_eq!(c4_model::load(&sources).errors().count(), 2);
        let sources = read(&[model, shared.clone()]).unwrap().sources;
        assert_eq!(sources.len(), 3);
        assert!(c4_model::load(&sources).wanted.is_empty());
    }
}

#[test]
fn bundles_cannot_add_assets_or_watches_even_beside_a_disk_model() {
    let root = scratch("sealed");
    let bundle = root.join("model.json");
    let json = serde_json::json!({"sources":[{
        "name":root.join("foreign.c4"),
        "text":"specification { element box } model { one = box { descriptionFile ./local.txt } }"
    }]});
    fs::write(&bundle, json.to_string()).unwrap();
    fs::write(root.join("m.c4"), "model {}").unwrap();
    fs::write(root.join("local.txt"), "Local only").unwrap();
    let input = read(&[bundle, root]).unwrap();
    assert!(input.watched.is_empty());
    assert_eq!(input.sources.len(), 2);
}

#[test]
fn reject_network_paths_before_opening_them() {
    for path in ["//server/share", r"\\server\share"] {
        assert!(!local(Path::new(path)));
        assert!(crate::options(&[".".into(), "-o".into(), path.into()]).is_err());
        assert!(read(&[path.into()]).is_err());
    }
}

#[cfg(unix)]
#[test]
fn implicit_files_and_directories_do_not_follow_links() {
    use std::os::unix::fs::symlink;
    let root = scratch("links");
    let dir = root.join("project");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("m.c4"), MODEL.replace("../shared/", "./")).unwrap();
    fs::write(root.join("foreign.c4"), "model {}").unwrap();
    fs::write(root.join("data"), "private").unwrap();
    for file in
        [".likec4rc", "readme.md", "icon.svg", "extra.c4", "rustc4-review.json", "rustc4-baseline.json"]
    {
        symlink(root.join("data"), dir.join(file)).unwrap();
    }
    symlink(&root, dir.join("tree")).unwrap();
    let assets = Assets::new(std::slice::from_ref(&dir));
    assert!(assets.file(dir.join("tree/data").to_str().unwrap()).is_none());
    let review = dir.join("rustc4-review.json");
    assert!(crate::review::text(&review).is_err());
    assert!(crate::review::accepted(&review).is_err());
    assert_eq!(read(&[dir]).unwrap().sources.len(), 1);
}

#[test]
fn alias_directories_need_an_authorized_root_even_for_single_file_inputs() {
    let root = scratch("alias-roots");
    let project = root.join("shop");
    let assets = root.join("shared");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&assets).unwrap();
    fs::write(project.join(".likec4rc"), r#"{"name":"shop","imageAliases":{"@art":"../shared"}}"#).unwrap();
    fs::write(assets.join("logo.svg"), "<svg/>").unwrap();
    let file = project.join("main.c4");
    fs::write(&file, "specification { element box } model { a = box { icon @art/logo.svg } }").unwrap();
    let input = read(std::slice::from_ref(&file)).unwrap();
    assert_eq!(input.sources.len(), 2);
    assert_eq!(c4_model::load(&input.sources).errors().count(), 1);
    let input = read(&[file, assets]).unwrap();
    assert_eq!(input.sources.len(), 3);
    assert!(c4_model::load(&input.sources).diagnostics.is_empty());
}

#[test]
fn read_and_bundle_only_the_views_local_snapshot() {
    let root = scratch("manual-layout");
    let saved = root.join(".likec4");
    fs::create_dir(&saved).unwrap();
    let model = root.join("model.c4");
    fs::write(&model, "specification { element box } model { a = box } views { view main { include * } }")
        .unwrap();
    let path = saved.join("main.likec4.snap");
    let input = read(std::slice::from_ref(&model)).unwrap();
    assert_eq!(input.sources.len(), 1);
    assert_eq!(input.watched.len(), 2);
    assert!(input.watched.contains(&crate::slashed(&path.display().to_string(), std::path::MAIN_SEPARATOR)));
    fs::write(&path, "{id:'main',nodes:[{id:'a',x:90,y:80,width:180,height:90}]}").unwrap();
    fs::write(saved.join("other.likec4.snap"), "broken").unwrap();
    let bundle = root.join("bundle.json");
    let sources = read(std::slice::from_ref(&root)).unwrap().sources;
    assert_eq!(sources.len(), 2);
    fs::write(&bundle, site::bundle(&sources).unwrap()).unwrap();
    for file in [model, bundle] {
        let input = read(std::slice::from_ref(&file)).unwrap();
        if file.extension().unwrap() == "json" {
            assert!(input.watched.is_empty());
        }
        let ws = c4_model::load(&input.sources);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        assert_eq!(ws.model.compute_view("main").unwrap().manual.unwrap().nodes["a"].x, 90.0);
    }
}

#[cfg(unix)]
#[test]
fn manual_layout_directories_cannot_follow_symlinks() {
    let root = scratch("linked-layouts");
    let model = root.join("project");
    fs::create_dir(&model).unwrap();
    fs::write(model.join("m.c4"), "model {} views {view main {include *}}").unwrap();
    fs::write(root.join("main.likec4.snap"), "private").unwrap();
    std::os::unix::fs::symlink(&root, model.join(".likec4")).unwrap();
    assert_eq!(read(&[model]).unwrap().sources.len(), 1);
}

#[test]
fn sibling_sources_need_a_root_and_excludes_are_never_read_or_bundled() {
    let root = scratch("shared-sources");
    let shop = root.join("shop");
    let shared = root.join("shared");
    for dir in [&shop, &shared] {
        fs::create_dir_all(dir.join("archive")).unwrap();
        fs::write(dir.join("archive/invalid.c4"), [0xff]).unwrap();
        fs::write(dir.join("archive/private.likec4"), "secret").unwrap();
    }
    fs::write(
        shop.join(".likec4rc"),
        r#"{"name":"shop","include":{"paths":["../shared"]},"exclude":["archive/**"]}"#,
    )
    .unwrap();
    fs::write(shop.join("app.c4"), "specification { element service } model { app = service app -> api }")
        .unwrap();
    fs::write(shared.join("api.likec4"), "model { api = service { descriptionFile ./docs.txt } }").unwrap();
    fs::write(shared.join("docs.txt"), "shared API").unwrap();
    assert_blocked_include(&shop);
    for paths in [vec![root.clone()], vec![shop.clone(), shared.clone()], vec![shared, shop.clone(), shop]] {
        let sources = read(&paths).unwrap().sources;
        assert_eq!(sources.len(), 4);
        let bundle = site::bundle(&sources).unwrap();
        assert!(!String::from_utf8_lossy(&bundle).contains("secret"));
        let dest = root.join("model.json");
        fs::write(&dest, bundle).unwrap();
        let again = read(&[dest]).unwrap();
        assert!(again.watched.is_empty());
        for input in [sources, again.sources] {
            let ws = c4_model::load(&input);
            assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
            assert_eq!(ws.model.elements.len(), 2);
            assert_eq!(ws.model.relations.len(), 1);
        }
    }
}

#[test]
fn a_file_input_scans_requested_directories_only_once_to_the_configured_depth() {
    let root = scratch("single-includes");
    let file = root.join("app.c4");
    fs::write(&file, "specification {element box}").unwrap();
    fs::write(root.join("other.c4"), "unrelated").unwrap();
    fs::write(
        root.join(".likec4rc"),
        r#"{"name":"shop","include":{"paths":["models","./models"],"maxDepth":1},"exclude":["old.*"]}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("models/api/deep")).unwrap();
    fs::write(root.join("models/b.c4"), "model { b = box }").unwrap();
    fs::write(root.join("models/api/a.likec4"), "model { a = box }").unwrap();
    fs::write(root.join("models/api/deep/other.c4"), "too deep").unwrap();
    fs::write(root.join("models/old.c4"), "excluded").unwrap();
    let sources = read(&[file]).unwrap().sources;
    assert_eq!(sources.len(), 4);
    let ws = c4_model::load(&sources);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert_eq!(ws.model.elements.len(), 2);
}

#[test]
fn a_bundle_cannot_request_directory_scans() {
    let root = scratch("sealed-includes");
    fs::create_dir(root.join("private")).unwrap();
    fs::write(root.join("private/secret.c4"), "secret").unwrap();
    let bundle = root.join("model.json");
    let config = r#"{"name":"shop","include":{"paths":["private"]}}"#;
    let json = serde_json::json!({"sources":[{"name":root.join(".likec4rc"),"text":config},{"name":root.join("model.c4"),"text":"model {}"}]});
    fs::write(&bundle, json.to_string()).unwrap();
    let model = root.join("other.c4");
    fs::write(&model, "model {}").unwrap();
    let input = read(&[bundle, model]).unwrap();
    assert_eq!(input.sources.len(), 3);
    assert!(input.watched.is_empty());
}

#[cfg(unix)]
#[test]
fn an_include_path_cannot_follow_an_intermediate_symlink() {
    let root = scratch("include-links");
    let shop = root.join("shop");
    fs::create_dir_all(&shop).unwrap();
    fs::create_dir_all(root.join("shared/sub")).unwrap();
    fs::write(root.join("shared/sub/private.c4"), "secret").unwrap();
    std::os::unix::fs::symlink(root.join("shared"), shop.join("link")).unwrap();
    fs::write(shop.join(".likec4rc"), r#"{"name":"shop","include":{"paths":["link/sub"]}}"#).unwrap();
    fs::write(shop.join("app.c4"), "model {}").unwrap();
    assert_blocked_include(&shop.join("app.c4"));
}

#[test]
fn implicit_includes_do_not_open_hidden_directories_or_nested_projects() {
    let root = scratch("include-hidden");
    let model = root.join("m.c4");
    fs::write(&model, "model {}").unwrap();
    for dir in [".hidden", "node_modules"] {
        fs::create_dir(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("m.c4"), "secret").unwrap();
        fs::write(root.join(".likec4rc"), format!(r#"{{"name":"shop","include":{{"paths":["{dir}"]}}}}"#))
            .unwrap();
        assert_blocked_include(&model);
    }
    fs::create_dir_all(root.join("more/nested")).unwrap();
    fs::write(root.join("more/nested/.likec4rc"), r#"{"name":"nested"}"#).unwrap();
    fs::write(root.join("more/nested/m.c4"), "secret").unwrap();
    fs::write(root.join(".likec4rc"), r#"{"name":"shop","include":{"paths":["more"]}}"#).unwrap();
    assert_eq!(read(&[model]).unwrap().sources.len(), 2);
}

#[test]
fn republishing_an_old_bundle_drops_excluded_sources() {
    let root = scratch("bundle-exclude");
    let path = root.join("model.json");
    let bundle = serde_json::json!({"sources":[
        {"name":"shop/.likec4rc","text":r#"{"name":"shop","exclude":["archive/**"],"include":{"paths":["../shared"]}}"#},
        {"name":"shop/app.c4","text":"specification {element service}"},
        {"name":"shared/api.c4","text":"model { api = service }"},
        {"name":"shared/archive/old.c4","text":"secret"}
    ]});
    fs::write(&path, bundle.to_string()).unwrap();
    let input = read(&[path]).unwrap();
    assert!(input.watched.is_empty());
    assert_eq!(input.sources.len(), 3);
    assert!(c4_model::load(&input.sources).model.element("api").is_some());
    let rebundled = site::bundle(&input.sources).unwrap();
    assert!(!String::from_utf8_lossy(&rebundled).contains("secret"));
}
