use super::*;
use crate::tests::scratch;

fn read(paths: &[PathBuf]) -> Result<Inputs, String> {
    super::read(paths, &mut std::io::sink())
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
    for file in ["readme.md", "icon.svg", "extra.c4", "rustc4-review.json", "rustc4-baseline.json"] {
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
