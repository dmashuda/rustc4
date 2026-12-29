use super::*;

#[test]
fn tint_only_svg_paints_and_preserve_fixed_colors() {
    let svg = r##"<svg id="currentColor"><path fill="currentColor" stroke='#fed' style="stroke: currentcolor;"/><use href="#currentColor"/></svg>"##;
    let tinted = tinted_svg(&data_url(svg), "#cc880080").unwrap();
    let expected = r##"<svg id="currentColor"><path fill="#cc880080" stroke='#fed' style="stroke: #cc880080;"/><use href="#currentColor"/></svg>"##;
    assert_eq!(svg_text(&tinted).as_deref(), Some(expected));
    let url = "data:image/svg+xml;charset=UTF-8,%3Csvg%20stroke=%22currentColor%22/%3E";
    let tinted = tinted_svg(url, "#123456").unwrap();
    assert_eq!(svg_text(&tinted).unwrap(), r##"<svg stroke="#123456"/>"##);
    assert!(tinted_svg(&data_url(expected), "#abcdef").is_none());
    assert!(tinted_svg("data:image/png;base64,AA==", "#abcdef").is_none());
    assert!(tinted_svg("data:image/svg+xml;base64,!!", "#abcdef").is_none());
    assert!(tinted_svg(url, "not a color").is_none());
}
