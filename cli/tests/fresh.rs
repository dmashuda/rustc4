use super::*;
use crate::tests::scratch;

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
    let dir = scratch("fresh-placed");
    let file = dir.join("index.png");
    std::fs::write(&file, "old").unwrap();

    let (fresh, mut new) = Fresh::create(&file).unwrap();
    new.write_all(b"new").unwrap();
    drop(new);
    // Beside it, under a name that says whose it is, and the file as it was.
    let beside = names(&dir);
    assert_eq!(beside.len(), 2, "{beside:?}");
    assert_eq!(beside[0], "index.png");
    let mine = format!("index.png.{}.", std::process::id());
    assert!(beside[1].starts_with(&mine) && beside[1].ends_with(".tmp"), "{beside:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");

    fresh.place().unwrap();
    assert_eq!(names(&dir), ["index.png"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
}

#[test]
fn what_is_not_placed_is_taken_away_and_the_file_left_as_it_was() {
    let dir = scratch("fresh-dropped");
    let file = dir.join("index.png");

    let (fresh, mut new) = Fresh::create(&file).unwrap();
    new.write_all(b"half of i").unwrap();
    drop((new, fresh));
    assert_eq!(names(&dir), [""; 0]);

    std::fs::write(&file, "old").unwrap();
    drop(Fresh::write(&file, b"new").unwrap());
    assert_eq!(names(&dir), ["index.png"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
}

#[test]
fn two_pending_writes_are_independent() {
    let file = scratch("fresh-overlap").join("index.png");
    let first = Fresh::write(&file, b"first").unwrap();
    let second = Fresh::write(&file, b"second").unwrap();
    first.place().unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "first");
    second.place().unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "second");
}

#[test]
fn one_given_up_takes_nothing_of_the_other_away() {
    let dir = scratch("fresh-given-up");
    let file = dir.join("index.png");
    let kept = Fresh::write(&file, b"kept").unwrap();
    drop(Fresh::write(&file, b"given up").unwrap());
    assert_eq!(names(&dir).len(), 1, "the other's is still beside it");
    kept.place().unwrap();
    assert_eq!(names(&dir), ["index.png"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "kept");
}

#[test]
fn a_name_already_there_is_anothers_and_left_alone() {
    let dir = scratch("fresh-taken");
    let file = dir.join("index.png");
    // The names this would be written under next, as a process that had
    // this one's number might have left them. (More than one: another
    // test may take a number meanwhile.)
    let next = NEXT.load(Ordering::Relaxed);
    let theirs: Vec<PathBuf> = (next..next + 64).map(|number| beside(&file, number)).collect();
    for left in &theirs {
        std::fs::write(left, "theirs").unwrap();
    }

    // Written past them, placed, and given up: theirs are as they were.
    Fresh::write(&file, b"mine").unwrap().place().unwrap();
    drop(Fresh::write(&file, b"given up").unwrap());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    assert_eq!(names(&dir).len(), 65);
    for left in &theirs {
        assert_eq!(std::fs::read_to_string(left).unwrap(), "theirs");
    }
}

#[test]
fn what_cannot_be_written_says_which_file_it_was_for() {
    let file = scratch("fresh-nowhere").join("missing").join("index.png");
    let Err(wrong) = Fresh::create(&file) else { panic!("written where there is nowhere to write") };
    assert!(wrong.starts_with(&format!("{}: ", file.display())), "{wrong}");
}
