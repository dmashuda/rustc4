use super::*;
use c4_model::Source;

fn model(text: &str) -> Model {
    c4_model::load(&[Source { name: "m.c4".into(), text: text.into() }]).model
}

#[test]
fn what_differs_is_said_view_by_view() {
    let before = model(
        "specification { element box }
         model { a = box 'App'; api = box 'API'; old = box 'Catalogue'; a -> api 'asks'; api -> old 'reads' }
         views {
            view index { title 'Landscape'; include * }
            view same { include a }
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
            dynamic view flow { title 'A flow'; a -> api 'asks' }
            view fresh { title 'Fresh'; include a }
         }",
    );
    assert_eq!(
        changes(&before, &now),
        "4 views differ from what they were.

index (Landscape), 6 differences:
- changed: api (Gateway): title
- removed: old (Catalogue)
- added: orders (Orders)
- changed: the line a->api: technology
- removed: the line api->old
- added: the line api->orders

flow (A flow), 4 differences:
- changed: api (Gateway): title
- removed: old (Catalogue)
- changed: the step a->api#1: technology
- removed: the step “API → Catalogue: reads”

fresh (Fresh) is a new view.

dropped (Dropped) is gone: the view was removed."
    );
    assert_eq!(changes(&now, &now), "No view differs from what it was.");
    // One alone.
    let one =
        model("specification { element box } model { a = box 'App' } views { view same { include a } }");
    let other =
        model("specification { element box } model { a = box 'Apps' } views { view same { include a } }");
    assert!(changes(&one, &other).starts_with(
        "1 view differs from what it was.\n\nsame (same), 1 difference:\n- changed: a (Apps): title"
    ));
}
