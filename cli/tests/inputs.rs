use super::*;
use crate::tests::scratch;

fn read(paths: &[PathBuf]) -> Result<Inputs, String> {
    super::read(paths, None, &mut std::io::sink())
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
