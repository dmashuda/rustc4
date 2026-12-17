use std::io::Write;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rustc4-fresh-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn what_is_written_is_in_the_file_only_once_it_is_placed() {
    let dir = scratch("placed");
    let file = dir.join("index.png");
    std::fs::write(&file, "old").unwrap();

    let fresh = Fresh::beside(&file);
    fresh.create().unwrap().write_all(b"new").unwrap();
    // Beside it, under a name that says whose it is, and the file as it was.
    assert_eq!(names(&dir), ["index.png".to_string(), format!("index.png.{}.tmp", std::process::id())]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");

    fresh.place().unwrap();
    assert_eq!(names(&dir), ["index.png"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
}

#[test]
fn what_is_not_placed_is_taken_away_and_the_file_left_as_it_was() {
    let dir = scratch("dropped");
    let file = dir.join("index.png");

    let fresh = Fresh::beside(&file);
    fresh.create().unwrap().write_all(b"half of i").unwrap();
    drop(fresh);
    assert_eq!(names(&dir), [""; 0]);

    std::fs::write(&file, "old").unwrap();
    drop(Fresh::write(&file, b"new").unwrap());
    assert_eq!(names(&dir), ["index.png"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
}

#[test]
fn what_cannot_be_written_says_which_file_it_was_for() {
    let file = scratch("nowhere").join("missing").join("index.png");
    let wrong = Fresh::beside(&file).create().unwrap_err();
    assert!(wrong.starts_with(&format!("{}: ", file.display())), "{wrong}");
}
