use super::*;
use crate::Screen;
use c4_model::Source;

const TEXT: &str = "specification { element box }
    model { a = box 'A'; b = box 'B' }
    views 'Payments' {
        view cards { title 'Cards / Debit'; include a }
        view refunds { include b }
    }
    views {
        view index { title 'Landscape'; include * }
        view ten { title 'Area 10 / Ten'; include a }
        view two { title 'Area 2 / Two'; include a }
        view slash { title 'Read \\/ Write'; include b }
    }";

fn ui(text: &str) -> C4Ui {
    C4Ui::new(vec![Source { name: "m.c4".into(), text: text.into() }], false)
}

/// The list as it shows, one row each, indented by how deep: a folder's
/// name after `+` while closed and `-` while open.
fn list(screen: &Screen) -> Vec<String> {
    fn folder(f: &Folder, depth: usize, rows: &mut Vec<String>) {
        let mark = if f.item.selected { '-' } else { '+' };
        rows.push(format!("{}{mark} {}", "  ".repeat(depth), f.item.text));
        for inner in &f.folders {
            folder(inner, depth + 1, rows);
        }
        rows.extend(f.views.iter().map(|v| format!("{}{}", "  ".repeat(depth + 1), v.text)));
    }
    let mut rows = Vec::new();
    for f in &screen.folders {
        folder(f, 0, &mut rows);
    }
    rows.extend(screen.views.iter().map(|v| v.text.clone()));
    rows
}

#[test]
fn folders_come_first_in_natural_order_and_start_closed() {
    let screen = ui(TEXT).screen();
    assert_eq!(list(&screen), ["+ Area 2", "+ Area 10", "+ Payments", "Landscape", "Read / Write"]);
    let payments = &screen.folders[2].item;
    assert_eq!((payments.id.as_str(), payments.hint.as_str()), ("folder.Payments", "2 views"));
}

#[test]
fn a_folder_opens_and_closes_on_a_tap() {
    let mut ui = ui(TEXT);
    let screen = ui.tap("folder.Payments");
    assert_eq!(
        list(&screen),
        ["+ Area 2", "+ Area 10", "- Payments", "  + Cards", "  refunds", "Landscape", "Read / Write"]
    );
    let screen = ui.tap("folder.Payments/Cards");
    assert_eq!(list(&screen)[3..6], ["  - Cards", "    Debit", "  refunds"]);
    assert_eq!(screen.folders[2].folders[0].views[0].id, "view.cards");
    // Closed, it keeps what is open inside it for when it opens again.
    assert_eq!(list(&ui.tap("folder.Payments"))[2], "+ Payments");
    assert_eq!(list(&ui.tap("folder.Payments"))[3], "  - Cards");
    // A folder no view is in is not opened.
    ui.tap("folder.Nowhere");
    assert!(!ui.open.contains("Nowhere"));
}

#[test]
fn the_folders_of_the_view_showing_open() {
    let mut ui = ui(TEXT);
    let screen = ui.tap("view.cards");
    assert_eq!(list(&screen)[2..5], ["- Payments", "  - Cards", "    Debit"]);
    assert!(screen.folders[2].folders[0].views[0].selected);
    assert_eq!(screen.title, "Debit");
    // Closed by hand, it stays closed while the view shows and is edited.
    ui.tap("folder.Payments");
    let screen = ui.set_source(0, &format!("{TEXT}\n"));
    assert_eq!(list(&screen)[2], "+ Payments");
    // Coming back to it opens it again.
    ui.tap("view.index");
    assert_eq!(list(&ui.tap("back"))[2], "- Payments");
}

#[test]
fn a_view_opened_first_is_shown_in_the_list() {
    let only_in_a_folder = "specification { element box }
        model { a = box }
        views 'Team' { view first { include * } }";
    let mut app = ui(only_in_a_folder);
    assert_eq!(list(&app.screen()), ["+ Team", "Landscape view"]);
    assert_eq!(list(&app.tap("view.first")), ["- Team", "  first", "Landscape view"]);
    let explicit = only_in_a_folder.replace("view first", "view index");
    assert_eq!(list(&ui(&explicit).screen()), ["- Team", "  Landscape"]);
}

#[test]
fn a_closed_folder_says_a_view_in_it_differs() {
    let before = "specification { element box }
        model { a = box; b = box }
        views 'Team' { view one { include a }; view two { include b } }";
    let mut ui = ui(before);
    ui.tap("view.one");
    ui.set_baseline(vec![Source { name: "m.c4".into(), text: before.into() }]);
    let screen = ui.set_source(0, &before.replace("include b }", "include a, b }"));
    assert_eq!(
        screen.folders[0].views.iter().map(|v| v.detail.as_str()).collect::<Vec<_>>(),
        ["", "changed"]
    );
    let screen = ui.tap("folder.Team");
    assert_eq!((screen.folders[0].item.selected, screen.folders[0].item.detail.as_str()), (false, "changed"));
}

#[test]
fn names_are_in_natural_order() {
    let mut names = ["b", "Area 10", "area 9", "A", "x007", "x7a", "x08"];
    names.sort_by(|a, b| compare_folder_names(a, b));
    assert_eq!(names, ["A", "area 9", "Area 10", "b", "x007", "x7a", "x08"]);
}

#[test]
fn a_view_moved_into_a_folder_while_it_shows_is_shown_in_the_list() {
    let mut ui = ui(TEXT);
    ui.tap("view.slash");
    let screen = ui.set_source(0, &TEXT.replace("'Read \\/ Write'", "'Area 2 / Read \\/ Write'"));
    // In the order written: `two` comes before `slash`.
    assert_eq!(list(&screen)[..3], ["- Area 2", "  Two", "  Read / Write"]);
    assert!(screen.folders[0].views[1].selected);
}

#[test]
fn a_view_elsewhere_says_its_folders() {
    let mut ui = ui(TEXT);
    let details = ui.tap("node.a").details.unwrap();
    let also = details.sections.iter().find(|s| s.title == "Also in").unwrap();
    let rows: Vec<_> = also.rows.iter().map(|r| (r.text.as_str(), r.detail.as_str())).collect();
    assert_eq!(rows, [("Debit", "Payments / Cards"), ("Ten", "Area 10"), ("Two", "Area 2")]);
}

#[test]
fn folders_whose_names_differ_by_a_slash_or_a_backslash_are_two() {
    let paths = [vec!["a\\".to_string(), "b".to_string()], vec!["a/b".to_string()]];
    assert_ne!(folder_id(&paths[0]), folder_id(&paths[1]));
    assert_eq!(folder_id(&paths[0]), r"a\\/b");
    assert_eq!(folder_id(&paths[1]), r"a\/b");
}

#[test]
fn a_view_named_beyond_the_list_says_its_folders_as_they_show() {
    let mut ui = ui(TEXT);
    ui.tap("view.cards");
    let screen = ui.tap("view.index");
    assert_eq!(screen.back.unwrap().hint, "Back to Payments / Cards / Debit");
    // A slash in a name is shown as it is, as in the list.
    ui.tap("view.slash");
    assert_eq!(ui.tap("view.index").back.unwrap().hint, "Back to Read / Write");
    assert_eq!(ui.tap("view.cards").back.unwrap().hint, "Back to Landscape");
}

#[test]
fn a_closed_folder_of_new_views_says_they_are_new() {
    let before = "specification { element box }
        model { a = box; b = box }
        views { view index { include * } }
        views 'Team' { view old { include a } }";
    let mut ui = ui(before);
    ui.set_baseline(vec![Source { name: "m.c4".into(), text: before.into() }]);
    let added = format!("{before}\nviews 'Team' {{ view added {{ include b }} }}");
    let screen = ui.set_source(0, &added);
    assert_eq!(
        (screen.folders[0].item.text.as_str(), screen.folders[0].item.detail.as_str()),
        ("Team", "new")
    );
    // With a view that was there and differs too, the folder has changed.
    let screen = ui.set_source(0, &added.replace("include a }", "include a, b }"));
    assert_eq!(screen.folders[0].item.detail, "changed");
}

#[test]
fn a_folder_the_view_showing_is_renamed_out_of_is_forgotten() {
    let mut ui = ui(TEXT);
    ui.tap("view.cards");
    let ids = |ui: &C4Ui| ui.open.iter().cloned().collect::<Vec<_>>();
    assert_eq!(ids(&ui), ["Payments", "Payments/Cards"]);
    ui.set_source(0, &TEXT.replace("'Cards / Debit'", "'Card / Debit'"));
    // `Payments` still holds `refunds`, and stays open.
    assert_eq!(ids(&ui), ["Payments", "Payments/Card"]);
    ui.set_source(0, &TEXT.replace("'Cards / Debit'", "'Debit'"));
    assert_eq!(ids(&ui), ["Payments"]);
    // A folder that comes back later, not the one showing, starts closed.
    ui.tap("view.index");
    let screen = ui.set_source(0, TEXT);
    assert_eq!(list(&screen)[2..4], ["- Payments", "  + Cards"]);
}

#[test]
fn a_title_typed_a_letter_at_a_time_leaves_the_folders_it_passes_as_they_were() {
    let text = |title: &str| {
        format!(
            "specification {{ element box }}
            model {{ a = box }}
            views {{ view index {{ title '{title}'; include * }} }}
            views 'Pay' {{ view old {{ include * }} }}
            views 'Ops' {{ view ops {{ include * }} }}"
        )
    };
    let mut ui = ui(&text("Mine"));
    ui.tap("folder.Ops");
    let mut screen = ui.screen();
    for typed in
        ["P / Mine", "Pa / Mine", "Pay / Mine", "Paym / Mine", "Payments / Mine", "Ops / Mine", "Mine"]
    {
        screen = ui.set_source(0, &text(typed));
        if typed == "Pay / Mine" {
            // Where the view now is, it is seen.
            assert_eq!(list(&screen)[..3], ["- Ops", "  ops", "- Pay"]);
        }
    }
    // `Pay` was opened only to show the view, and closes behind it; `Ops`
    // was opened by hand, and stays open though the view passed through.
    assert_eq!(list(&screen), ["- Ops", "  ops", "+ Pay", "Mine"]);
    assert_eq!(ui.open.iter().map(String::as_str).collect::<Vec<_>>(), ["Ops"]);
}

#[test]
fn order_sorts_each_folder_without_changing_the_open_view() {
    let mut ui = ui("specification { element box } model { a = box }
        views 'Team' {
            view last { include * }
            view second { order 5 include * }
        }
        views {
            view first { title 'Team / First' order 0 include * }
            view index { title 'Home' include * }
            view intro { order 1 include * }
        }");
    let screen = ui.tap("folder.Team");
    assert_eq!(screen.view, "index");
    assert_eq!(list(&screen), ["- Team", "  First", "  second", "  last", "intro", "Home"]);
}
