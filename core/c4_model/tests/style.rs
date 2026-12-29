use super::*;

#[test]
fn every_word_is_read_as_what_it_names() {
    assert_eq!(Shape::NAMES.len(), 11);
    assert!(Shape::NAMES.iter().all(|name| Shape::parse(name).is_some()));
    assert_eq!(Shape::parse("cylinder"), Some(Shape::Cylinder));
    assert_eq!(Shape::parse("circle"), None);
    assert_eq!(Line::NAMES, ["solid", "dashed", "dotted", "none"]);
    assert_eq!(Line::parse("none"), Some(Line::None));
    assert_eq!(Arrow::NAMES.first(), Some(&"none"));
    assert_eq!(Arrow::parse("odiamond"), Some(Arrow::ODiamond));
    assert_eq!(IconPosition::NAMES, ["left", "right", "top", "bottom"]);
}

#[test]
fn a_size_has_a_short_name_that_is_not_offered() {
    assert_eq!(Size::NAMES, ["xsmall", "small", "medium", "large", "xlarge"]);
    assert_eq!(Size::parse("xs"), Some(Size::XSmall));
    assert_eq!(Size::parse("lg"), Size::parse("large"));
    assert_eq!(Size::parse("huge"), None);
}

#[test]
fn a_choice_is_said_in_words() {
    assert_eq!(one_of(&[]), "");
    assert_eq!(one_of(&["a"]), "a");
    assert_eq!(one_of(&["a", "b"]), "a or b");
    assert_eq!(one_of(IconPosition::NAMES), "left, right, top or bottom");
}

#[test]
fn a_patch_changes_only_what_it_says() {
    let mut style = ElementStyle { color: "green".into(), icon: Some("a.svg".into()), ..Default::default() };
    let before = style.clone();
    ElementPatch::default().apply(&mut style);
    assert_eq!(style, before);

    let patch = ElementPatch {
        shape: Some(Shape::Queue),
        opacity: Some(0.3),
        icon: Some(None),
        icon_size: Some(Size::Large),
        notation: Some("Old".into()),
        ..Default::default()
    };
    patch.apply(&mut style);
    assert_eq!((style.shape, style.opacity, &style.icon), (Shape::Queue, Some(0.3), &None));
    assert_eq!((style.icon_size, style.notation.as_deref()), (Some(Size::Large), Some("Old")));
    // What it is silent about is as it was.
    assert_eq!((style.color.as_str(), style.border, style.size), ("green", Line::Solid, Size::Medium));
}

#[test]
fn a_patch_of_a_line_changes_only_what_it_says() {
    let mut style = RelationStyle::default();
    RelationPatch { head: Some(Arrow::Crow), color: Some("red".into()), ..Default::default() }
        .apply(&mut style);
    assert_eq!(
        style,
        RelationStyle {
            color: "red".into(),
            line: Line::Dashed,
            head: Arrow::Crow,
            tail: Arrow::None,
            multiple: false
        }
    );
}
