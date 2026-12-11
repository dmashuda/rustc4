use super::*;
use c4_review::{Author, Subject};

#[test]
fn a_review_is_kept_beside_the_model() {
    let dir = crate::tests::scratch("review-file");
    assert_eq!(file_for(std::slice::from_ref(&dir)), dir.join("rustc4-review.json"));
    assert_eq!(file_for(&[dir.join("shop.c4"), dir.clone()]), dir.join("shop.review.json"));
    assert_eq!(file_for(&[PathBuf::from("shop.c4")]), PathBuf::from("shop.review.json"));
}

#[test]
fn changes_are_made_to_the_file_as_it_is_now() {
    let file = crate::tests::scratch("review-change").join("rustc4-review.json");
    // No file yet: nothing said.
    assert_eq!((text(&file).unwrap(), read(&file).unwrap()), (String::new(), Review::default()));
    let comment = |author, text: &str| Change::Comment {
        view: "index".into(),
        on: Subject::View,
        about: "Landscape".into(),
        author,
        text: text.into(),
    };
    let (_, threads) = change(&file, &[comment(Author::Reviewer, "One")]).unwrap();
    assert_eq!(threads, [Some(1)]);
    // Someone else adds to it in between.
    let (review, threads) =
        change(&file, &[comment(Author::Agent, "Two"), Change::Resolve { thread: 1 }]).unwrap();
    assert_eq!(threads, [Some(2), Some(1)]);
    assert_eq!(read(&file).unwrap(), review);
    assert_eq!(text(&file).unwrap(), review.write());
    assert!(!file.with_extension("json.tmp").exists());

    // One that cannot be done: none is.
    let before = text(&file).unwrap();
    let failed = change(&file, &[comment(Author::Agent, "Three"), Change::Resolve { thread: 9 }]);
    assert_eq!(failed.unwrap_err(), "There is no thread 9. There are: 1, 2, 3.");
    assert_eq!(text(&file).unwrap(), before);

    // A file that is not a review is left as it is.
    std::fs::write(&file, "{ oops").unwrap();
    let failed = change(&file, &[comment(Author::Agent, "Four")]).unwrap_err();
    assert!(failed.starts_with(&format!("{}: not a review: ", file.display())), "{failed}");
    assert_eq!(text(&file).unwrap(), "{ oops");
}

#[test]
fn the_design_last_accepted_is_kept_beside_the_review() {
    let dir = crate::tests::scratch("review-accept");
    assert_eq!(baseline_for(&dir.join("rustc4-review.json")), dir.join("rustc4-baseline.json"));
    assert_eq!(baseline_for(&dir.join("shop.review.json")), dir.join("shop.baseline.json"));

    let file = dir.join("shop.review.json");
    assert_eq!(accepted(&file).unwrap().map(|s| s.len()), None);
    let sources = vec![
        Source { name: format!("{}/shop.c4", dir.display()), text: "model {}".into() },
        Source { name: format!("{}/more/views.c4", dir.display()), text: "views {}".into() },
    ];
    // Kept as a bundle is: each by where it is among them.
    let kept = accept(&file, &sources).unwrap();
    let names: Vec<_> = kept.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["shop.c4", "more/views.c4"]);
    let again = accepted(&file).unwrap().unwrap();
    assert_eq!(again.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["model {}", "views {}"]);
    // Anything rustc4 reads a bundle with reads it.
    assert_eq!(crate::read_sources(&[dir.join("shop.baseline.json")]).unwrap().len(), 2);
}
