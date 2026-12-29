use super::*;
use c4_model::Source;

fn model(text: &str) -> Model {
    c4_model::load(&[Source { name: "m.c4".into(), text: text.into() }]).model
}

#[test]
fn each_thing_that_differs_is_said_once_with_the_views_that_show_it() {
    let before = model(
        "specification { element box }
         model { a = box 'App'; api = box 'API'; old = box 'Catalogue'; a -> api 'asks'; api -> old 'reads' }
         views {
            view index { title 'Landscape'; include * }
            view same { include a }
            view near { title 'Near the API'; include api, old }
            dynamic view flow { title 'A flow'; a -> api 'asks'; api -> old 'reads' }
            view dropped { title 'Dropped'; include a }
         }",
    );
    let now = model(
        "specification { element box }
         model { a = box 'App'; api = box 'Gateway'; orders = box 'Orders'; a -> api 'asks' { technology 'HTTPS' }; api -> orders 'reads' }
         views {
            view index { title 'Landscape'; include * }
            view same { include a }
            view near { title 'Near the API'; include api }
            dynamic view flow { title 'A flow'; a -> api 'asks' }
            view fresh { title 'Fresh'; include a }
         }",
    );
    assert_eq!(
        changes(&before, &now),
        "8 things differ from what they were, in 3 views:
- changed: api (Gateway): title. In views index, near, flow.
- removed: old (Catalogue). In views index, near, flow.
- added: orders (Orders). In view index.
- changed: the line a->api: technology. In view index.
- removed: the line api->old. In views index, near.
- added: the line api->orders. In view index.
- changed: the step a->api#1: technology. In view flow.
- removed: the step “API → Catalogue: reads”. In view flow.

fresh (Fresh) is a new view.
dropped (Dropped) is gone: the view was removed."
    );
    assert_eq!(changes(&now, &now), "No view differs from what it was.");
}

#[test]
fn one_thing_and_whole_views_alone_are_said_plainly() {
    let one =
        model("specification { element box } model { a = box 'App' } views { view index { include a } }");
    let other =
        model("specification { element box } model { a = box 'Apps' } views { view index { include a } }");
    assert_eq!(
        changes(&one, &other),
        "1 thing differs from what it was, in 1 view:\n- changed: a (Apps): title. In view index."
    );
    // Nothing differs in any view both have: only that one is new.
    let more = model(
        "specification { element box } model { a = box 'App' }
         views { view index { include a }; view again { title 'Again'; include a } }",
    );
    assert_eq!(changes(&one, &more), "again (Again) is a new view.");
    assert_eq!(changes(&more, &one), "again (Again) is gone: the view was removed.");
}

#[test]
fn a_thing_in_many_views_names_a_few_and_counts_the_rest() {
    let views = |title: &str| {
        let views: String = (1..=9).map(|n| format!("view v{n} {{ include a }}\n")).collect();
        model(&format!("specification {{ element box }} model {{ a = box '{title}' }} views {{ {views} }}"))
    };
    assert_eq!(
        changes(&views("App"), &views("Apps")),
        "1 thing differs from what it was, in 10 views:
- changed: a (Apps): title. In views index, v1, v2, v3, v4, v5 and 4 more."
    );
    // The same thing differing another way in one view is another thing to say.
    let looks = model(
        "specification { element box } model { a = box 'Apps' }
         views { view v1 { include a }; view v2 { include a; style a { color red } } }",
    );
    let plain = model(
        "specification { element box } model { a = box 'App' }
         views { view v1 { include a }; view v2 { include a } }",
    );
    assert_eq!(
        changes(&plain, &looks),
        "2 things differ from what they were, in 3 views:
- changed: a (Apps): title. In views index, v1.
- changed: a (Apps): title, look. In view v2."
    );
}
