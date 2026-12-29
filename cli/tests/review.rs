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
        proposal: None,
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
    // Nothing half written is left beside it: the file itself, and the
    // one the lock is on.
    let mut beside: Vec<_> =
        std::fs::read_dir(file.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
    beside.sort();
    assert_eq!(beside, ["rustc4-review.json", "rustc4-review.json.lock"]);

    // One that cannot be done: none is.
    let before = text(&file).unwrap();
    let failed = change(&file, &[comment(Author::Agent, "Three"), Change::Resolve { thread: 9 }]);
    assert_eq!(failed.unwrap_err(), Failed::Refused("There is no thread 9. There are: 1, 2, 3.".into()));
    assert_eq!(text(&file).unwrap(), before);

    // A file that is not a review is left as it is.
    std::fs::write(&file, "{ oops").unwrap();
    let failed = String::from(change(&file, &[comment(Author::Agent, "Four")]).unwrap_err());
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
    // Nothing half written is left beside it.
    assert!(
        std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .all(|e| !e.file_name().to_string_lossy().ends_with(".tmp"))
    );
    // Anything rustc4 reads a bundle with reads it.
    assert_eq!(crate::read_sources(&[dir.join("shop.baseline.json")]).unwrap().len(), 2);
}

/// As `serve` and `mcp` do, each from its own process: many writers at
/// once, and nothing any of them wrote is lost.
#[test]
fn writers_at_once_do_not_undo_each_other() {
    let file = crate::tests::scratch("review-together").join("rustc4-review.json");
    let comment = |author, text: String| Change::Comment {
        proposal: None,
        view: "index".into(),
        on: Subject::View,
        about: "Landscape".into(),
        author,
        text,
    };
    std::thread::scope(|scope| {
        for (author, who) in [(Author::Reviewer, "reviewer"), (Author::Agent, "agent")] {
            let (file, comment) = (&file, &comment);
            scope.spawn(move || {
                for n in 0..60 {
                    change(file, &[comment(author, format!("{who} {n}"))]).unwrap();
                }
            });
        }
    });
    let review = read(&file).unwrap();
    assert_eq!(review.threads.len(), 120);
    let mut ids: Vec<u32> = review.threads.iter().map(|t| t.id).collect();
    ids.dedup();
    assert_eq!(ids, (1..=120).collect::<Vec<u32>>());
}

#[test]
fn a_lock_is_waited_for_and_gone_with_whoever_held_it() {
    let file = crate::tests::scratch("review-lock").join("rustc4-review.json");
    let said = || Change::Comment {
        proposal: None,
        view: "index".into(),
        on: Subject::View,
        about: "Landscape".into(),
        author: Author::Agent,
        text: "Hello".into(),
    };
    // Held by someone who lets go: waited for.
    let held = Lock::take(&file).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        let started = Instant::now();
        assert_eq!(change(&file, &[said()]).unwrap().1, [Some(1)]);
        assert!(started.elapsed() >= Duration::from_millis(90));
    });
    // Held for too long: not refused, only not now.
    let held = Lock::take(&file).unwrap();
    let started = Instant::now();
    let busy = change(&file, &[said()]).unwrap_err();
    assert!(
        matches!(&busy, Failed::Busy(why) if why.ends_with("something else has been writing it for too long"))
    );
    assert!(started.elapsed() >= WAIT);
    drop(held);
    // A file left by a holder that is gone holds nobody up: the lock
    // went with it, whatever is left on disk and however old.
    assert!(file.with_extension("json.lock").exists());
    let started = Instant::now();
    assert_eq!(change(&file, &[said()]).unwrap().1, [Some(2)]);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_design_is_accepted_in_both_files_or_in_neither() {
    let dir = crate::tests::scratch("review-accepting");
    let file = dir.join("rustc4-review.json");
    let design =
        |title: &str| vec![Source { name: "m.c4".into(), text: format!("model {{ a = system '{title}' }}") }];
    let texts = |kept: &[Source]| kept.iter().map(|s| s.text.clone()).collect::<Vec<_>>();
    let half_written = || {
        let beside = std::fs::read_dir(&dir).unwrap().flatten();
        beside.filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count()
    };
    accept(&file, &design("Before")).unwrap();
    let accepting = Change::Accept { design: "any".into() };

    // With something that cannot be done: the design is as it was, the
    // agent is told of nothing, and nothing is left half written.
    let failed =
        change_accepting(&file, &[accepting.clone(), Change::Resolve { thread: 9 }], &design("After"));
    assert_eq!(
        failed.unwrap_err(),
        Failed::Refused("There is no thread 9: nobody has commented yet.".into())
    );
    assert_eq!(texts(&accepted(&file).unwrap().unwrap()), texts(&design("Before")));
    assert_eq!((read(&file).unwrap(), half_written()), (Review::default(), 0));

    // Alone: both.
    let (review, kept) = change_accepting(&file, &[accepting], &design("After")).unwrap();
    assert_eq!(texts(&kept), texts(&design("After")));
    assert_eq!(texts(&accepted(&file).unwrap().unwrap()), texts(&design("After")));
    assert_eq!((read(&file).unwrap(), half_written()), (review.clone(), 0));
    assert_eq!(review.news, [c4_review::News::Accepted]);
}
