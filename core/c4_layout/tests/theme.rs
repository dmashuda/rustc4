use super::*;

#[test]
fn named_custom_and_unknown() {
    let mut custom = BTreeMap::new();
    custom.insert("brand".to_string(), "#ffee00".to_string());
    assert_eq!(element("green", &custom).fill, "#286c42");
    let brand = element("brand", &custom);
    assert_eq!(brand.fill, "#ffee00");
    assert_eq!(brand.stroke, "#bfb300");
    // Dark text on a light color.
    assert!(brand.text.as_str() < "#444444", "{}", brand.text);
    assert_eq!(element("nope", &custom), element("primary", &custom));
    assert_eq!(line("gray", &custom), LINE_GRAY);
    assert_eq!(line("red", &custom), "#ac4d39");
}

#[test]
fn neutral_captions_are_darker_than_their_lines() {
    let none = BTreeMap::new();
    for gray in ["gray", "muted", "slate"] {
        assert_eq!(line(gray, &none), LINE_GRAY);
        assert_eq!(caption_fill(gray, &none), LABEL_GRAY);
    }
    assert_eq!(caption_fill("red", &none), line("red", &none));
}

#[test]
fn small_print_stays_legible_on_builtin_and_custom_fills() {
    let light = |color: &str| luminance(c4_model::parse_hex(color).unwrap()) + 0.05;
    for name in [
        "primary",
        "secondary",
        "muted",
        "indigo",
        "red",
        "green",
        "amber",
        "gray",
        "#777",
        "#747474",
        "#ff0",
        "#fff",
        "#000",
    ] {
        let swatch = element(name, &BTreeMap::new());
        let fill = light(&swatch.fill);
        for ink in [&swatch.text, &swatch.text_soft] {
            let text = light(ink);
            assert!(text.max(fill) / text.min(fill) >= 4.5, "{ink} on {name}");
        }
    }
    assert_eq!(heading("#bfb300"), LABEL_GRAY);
    assert_eq!(heading("#113355"), "#113355");
}
