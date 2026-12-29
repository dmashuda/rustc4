use super::*;
use c4_model::{Source, load};

fn render(source: &str, options: &SvgOptions) -> String {
    let ws = load(&[Source { name: "t.c4".into(), text: source.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("index").unwrap();
    svg(&c4_layout::layout(&view, &ws.model.colors), options)
}

const SOURCE: &str = "
        specification {
            element person { style { shape person } }
            element box
            element store { style { shape storage } }
            element pipe { style { shape queue; border dashed } }
            element web { style { shape browser } }
            element phone { style { shape mobile } }
        }
        model {
            user = person 'A <User> & \"friend\"'
            app = box 'App' { inner = box 'Inner' }
            db = store 'DB'
            q = pipe 'Queue'
            w = web 'Web'
            p = phone 'Phone'
            user -> app.inner 'uses' { tail odiamond; line dotted }
            app.inner -> db { navigateTo inner }
            app.inner -> q { head dot }
            w -> app 'calls'
            p -> w { head open }
        }
        views {
            view index { title 'Everything' include *, app.* }
            view inner of app.inner { include * }
        }";

#[test]
fn well_formed_and_addressable() {
    let out = render(SOURCE, &SvgOptions::default());
    assert!(out.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 "#));
    assert!(out.ends_with("</svg>"));
    assert!(out.contains("<title>Everything</title>"));
    assert!(out.contains("A &lt;User&gt; &amp; &quot;friend&quot;"));
    assert!(out.contains(r#"<g class="node group" data-id="app" data-kind="box" data-view="app">"#));
    assert!(out.contains(r#"<g class="node" data-id="app.inner" data-kind="box" data-view="inner">"#));
    assert!(out.contains(
        r#"<g class="edge" data-id="user-&gt;app.inner" data-source="user" data-target="app.inner">"#
    ));
    assert!(out.contains(r#"<g class="edge-label" data-id="w-&gt;app">"#));
    // A line that goes to a view says which.
    assert!(out.contains(
        r#"<g class="edge" data-id="app.inner-&gt;db" data-source="app.inner" data-target="db" data-view="inner">"#
    ));
    // Every tag opened is closed, in order.
    let mut open: Vec<&str> = Vec::new();
    for tag in out.split('<').skip(1) {
        let tag = &tag[..tag.find('>').expect("a closed tag")];
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(open.pop(), Some(name));
        } else if !tag.ends_with('/') {
            open.push(tag.split(' ').next().unwrap());
        }
    }
    assert!(open.is_empty(), "{open:?}");
    assert!(!out.contains("NaN") && !out.contains("inf"));
}

#[test]
fn styles_show() {
    let out = render(SOURCE, &SvgOptions { background: Some("#fff".into()) });
    assert!(out.contains(r##"<rect width="##) && out.contains(r##"fill="#fff"/>"##));
    assert!(out.contains(r#"stroke-dasharray="1.5 4""#), "a dotted line");
    assert!(out.contains(r#"stroke-dasharray="6 4""#), "a dashed border");
    assert!(out.contains("<polyline"), "an open arrowhead");
    assert_eq!(out.matches("<polygon").count(), 4, "three arrowheads and a diamond");
    assert!(out.contains(r#"<g class="open""#), "somewhere to go");
    assert!(
        out.contains(r#"stroke-linecap="round"><rect class="hit""#)
            && out.contains(r#"width="24" height="24""#),
        "and more than two thin strokes to click"
    );
}

#[test]
fn a_stack_is_its_shape_twice() {
    let out = render(
        "specification { element store { style { shape storage; multiple true } } }
            model { one = store 'One' }
            views { view index { include * } }",
        &SvgOptions::default(),
    );
    // A cylinder is two paths: the one behind is drawn first, 8 along
    // and 8 down.
    assert_eq!(out.matches(r#"class="shadow""#).count(), 1);
    let (_, node) = out.split_once("</g>").unwrap();
    let starts: Vec<&str> =
        node.match_indices(r#"<path d="M"#).map(|(i, m)| &node[i + m.len()..i + m.len() + 5]).collect();
    assert_eq!(starts, ["32 42", "32 42", "24 34", "24 34"]);
}

#[test]
fn an_icon_is_an_image_under_the_words() {
    let out = render(
        "specification { element box }
            model { one = box 'One' { icon 'data:image/svg+xml;base64,PHN2Zy8+' } }
            views { view index { include * } }",
        &SvgOptions::default(),
    );
    let image = r#"<image href="data:image/svg+xml;base64,PHN2Zy8+" x="57.54" y="44" width="36" height="36" preserveAspectRatio="xMidYMid meet"/>"#;
    let (shape, at, words) = (out.find("<rect").unwrap(), out.find(image), out.find("<text").unwrap());
    assert!(at.is_some_and(|at| shape < at && at < words), "{out}");
}

#[test]
fn a_legend_is_drawn_last_and_is_nothing_to_tap() {
    let ws = load(&[Source {
        name: "t.c4".into(),
        text: "specification {
                element store { notation 'Data & more' style { shape storage } }
                relationship async { notation 'Does not wait' line dotted }
            }
            model { a = store; b = store; a -[async]-> b }"
            .into(),
    }]);
    let view = ws.model.compute_view("index").unwrap();
    let draw = |legend| {
        svg(
            &c4_layout::layout_with(&view, &ws.model.colors, c4_layout::Options { legend }),
            &SvgOptions::default(),
        )
    };
    assert!(!draw(false).contains("legend"));
    let out = draw(true);
    let at = out.find(r#"<g class="legend">"#).unwrap();
    let legend = &out[at..];
    assert!(legend.ends_with("</g></svg>"));
    assert!(!legend.contains("data-id") && !legend.contains(r#"class="hit""#));
    // A frame, a cylinder (two paths), a dotted line with its head, and the words.
    assert!(legend.starts_with(r#"<g class="legend"><rect "#));
    assert_eq!(legend.matches("<path").count(), 3);
    assert!(legend.contains(r#"stroke-dasharray="1.5 4""#) && legend.contains("<polygon"));
    assert!(legend.contains(r#"<text class="Legend""#) && legend.contains(">Data &amp; more</text>"));
}

#[test]
fn a_box_without_a_border_has_nothing_drawn_around_it() {
    let out = render(
        "specification { element box }
            model { one = box 'One' { style { border none } } }
            views { view index { include * } }",
        &SvgOptions::default(),
    );
    assert!(out.contains(r#"stroke-width="1.25" stroke-dasharray="0 1"/>"#), "{out}");
}

#[test]
fn numbers_are_short() {
    assert_eq!(
        (n(12.0), n(1.5), n(0.126), n(-0.001)),
        ("12".into(), "1.5".into(), "0.13".into(), "0".into())
    );
}

#[test]
fn each_shape_is_drawn_inside_its_box() {
    let draw = |shape: &str, more: &str| {
        render(
            &format!(
                "specification {{ element k {{ style {{ shape {shape}{more} }} }} }}
                 model {{ a = k 'A' }}
                 views {{ view index {{ include * }} }}"
            ),
            &SvgOptions::default(),
        )
    };
    let draw = |shape: &str, more: &str| {
        let svg = draw(shape, more);
        assert_eq!(svg.matches(r#"class="shadow""#).count(), 1);
        svg.split_once("</g>").unwrap().1.to_string()
    };
    // A box and two tabs; a page with a wave; a lid and a narrower base.
    assert_eq!(draw("component", "").matches(r#"width="20" height="10""#).count(), 2);
    assert!(draw("document", "").contains(r#"<path d="M24 "#));
    assert_eq!(draw("bucket", "").matches("<path").count(), 2);
    // Ears and an antenna, in the border's color; of a stack, only on the
    // one in front.
    let agent = draw("agent", "");
    let colored = agent.find(r#"<g fill=""#).expect("ears and an antenna");
    assert_eq!(agent[colored..].matches("<rect").count(), 4);
    assert_eq!(agent[colored..].matches("<circle").count(), 1);
    let stack = draw("agent", "; multiple true");
    assert_eq!(stack.matches(r#"<g fill=""#).count(), 1);
    assert!(stack.matches("<rect").count() > agent.matches("<rect").count());
}

#[test]
fn a_frame_is_drawn_over_the_lines_down_and_under_the_steps() {
    let out = render(
        "specification { element box }
         model { a = box; b = box }
         views {
           dynamic view index {
             variant sequence
             alt { when 'a < b' { a -> b } else { b -> a } }
           }
         }",
        &SvgOptions::default(),
    );
    let frame = out.find(r#"<g class="frame">"#).expect("a frame");
    assert!(out.rfind(r#"class="lifeline""#).unwrap() < frame);
    assert!(frame < out.find(r#"<g class="edge""#).unwrap());
    let drawn = &out[frame..frame + out[frame..].find("</g>").unwrap()];
    // Its outline, its tab, one line across; what it says, escaped.
    assert_eq!(drawn.matches("<rect").count(), 1);
    assert_eq!(drawn.matches("<path").count(), 2);
    assert_eq!(drawn.matches("stroke-dasharray").count(), 1);
    assert!(
        drawn.contains(">alt</text>")
            && drawn.contains(">[a &lt; b]</text>")
            && drawn.contains(">else</text>")
    );
}

#[test]
fn what_differs_from_what_it_was_is_marked() {
    let model = |text: &str| load(&[Source { name: "t.c4".into(), text: text.into() }]).model;
    let before = model(
        "specification { element box } model { a = box 'A'; old = box 'Old'; a -> old 'asks' }
         views { view index { include * } }",
    );
    let now = model(
        "specification { element box } model { a = box 'A2'; new = box 'New'; a -> new 'tells' }
         views { view index { include * } }",
    );
    let compared = now.compare_view(&before, "index").unwrap();
    let diagram = c4_layout::layout_compared(&compared, &now.colors, c4_layout::Options::default());
    let svg = svg(&diagram, &SvgOptions::default());
    // Which way each differs is said for a page to style, and what is
    // gone is faint.
    assert!(svg.contains(r#"<g class="node" data-id="new" data-kind="box" data-delta="added">"#), "{svg}");
    assert!(svg.contains(r#"<g class="node" data-id="a" data-kind="box" data-delta="changed">"#), "{svg}");
    assert!(
        svg.contains(r#"<g class="node" data-id="old" data-kind="box" data-delta="removed" opacity="0.45">"#),
        "{svg}"
    );
    assert!(svg.contains(r#"data-source="a" data-target="new" data-delta="added">"#), "{svg}");
    assert!(
        svg.contains(r#"data-source="a" data-target="old" data-delta="removed" opacity="0.45">"#),
        "{svg}"
    );
    assert!(
        svg.contains(r#"<g class="edge-label" data-id="a-&gt;old" data-delta="removed" opacity="0.45">"#),
        "{svg}"
    );
    // The outline round each box is drawn where the diagram says, in the
    // color for how; dashed round what is gone.
    let node = diagram.nodes.iter().find(|n| n.id == "old").unwrap();
    let mark = node.mark.as_ref().unwrap();
    let around = mark.outline.as_ref().unwrap();
    let outline = format!(
        r#"<rect class="mark" x="{}" y="{}" width="{}" height="{}" rx="{}" fill="none" stroke="{}" stroke-width="{}" stroke-dasharray="#,
        around.x, around.y, around.width, around.height, around.radius, mark.color, around.thickness
    );
    assert!(svg.contains(&outline), "{outline}\n{svg}");
    assert_eq!(svg.matches(r#"<rect class="mark""#).count(), 3);
    // A view that is as it was has none of it.
    let same = now.compare_view(&now, "index").unwrap();
    let plain = c4_layout::layout_compared(&same, &now.colors, c4_layout::Options::default());
    let plain = super::svg(&plain, &SvgOptions::default());
    assert!(!plain.contains("data-delta") && !plain.contains("class=\"mark\""));
    assert_eq!(plain, render_model(&now));
}

fn render_model(model: &c4_model::Model) -> String {
    svg(&c4_layout::layout(&model.compute_view("index").unwrap(), &model.colors), &SvgOptions::default())
}

#[test]
fn captions_keep_their_contrast_on_any_page() {
    let source = "specification { element box; color brand #ffee00 }
        model { a = box; b = box; a -> b 'neutral'; b -> a 'custom' { color brand } }
        views { view index { include * } }";
    for background in [None, Some("#fff"), Some("#14171c")] {
        let svg = render(source, &SvgOptions { background: background.map(String::from) });
        let mut captions = svg.split(r#"<rect class="caption""#).skip(1);
        for (fill, ink, caption) in [("#29384f", "#fff", "neutral"), ("#ffee00", "#000", "custom")] {
            let group = captions.next().unwrap().split_once("</g>").unwrap().0;
            assert!(group.contains(&format!(r#"fill="{fill}"/>"#)), "{group}");
            assert!(group.contains(&format!(r#"fill="{ink}">{caption}</text>"#)), "{group}");
        }
        assert!(captions.next().is_none());
        assert!(svg.contains(r##"stroke="#586b83" stroke-width="1.75""##));
    }
}

#[test]
fn legend_scales_fixed_shape_details_with_the_sample() {
    let svg = render(
        "specification {
        element part { notation 'A component' style { shape component } }
        element user { notation 'A user' style { shape person } }
    }
    model { a = part; b = user }
    views { view index { include * } }",
        &SvgOptions::default(),
    );
    let (_, legend) = svg.split_once(r#"<g class="legend">"#).unwrap();
    let (_, scaled) = legend.split_once(r#"<g transform="scale(0.5)">"#).unwrap();
    let (samples, captions) = scaled.split_once("</g>").unwrap();
    // At double size the 42px lower tab and the 38px head fit inside the sample.
    assert_eq!(samples.matches(r#"height="64""#).count(), 1);
    assert_eq!(samples.matches(r#"width="20" height="10""#).count(), 2);
    assert!(samples.contains(r#"r="19""#));
    assert!(!samples.contains("<text") && captions.contains(">A component</text>"));
}

#[test]
fn group_titles_follow_the_page_on_dark_exports() {
    let source = "specification { element box }
        model { a = box 'Outer' { b = box 'Inner' } }
        views { view index { include *, a.* } }";
    let svg = render(source, &SvgOptions { background: Some("#14171c".into()) });
    assert!(svg.contains(r##"fill="#d1d9e6">Outer</text>"##), "{svg}");
    assert!(svg.contains(r##"fill="#ffffff">Inner</text>"##));
}

#[test]
fn a_stacked_frame_has_a_second_outline_and_one_heading() {
    let svg = render(
        "
        specification { element box }
        model { a = box }
        views { view index { group 'Copies' { multiple true; border dotted; include a } } }
    ",
        &SvgOptions::default(),
    );
    let frame = svg.split_once("data-id=\"@group1\"").unwrap().1.split_once("</g>").unwrap().0;
    assert_eq!(frame.matches("stroke-dasharray=\"1.5 4\"").count(), 2);
    assert_eq!(frame.matches("fill-opacity").count(), 2);
    assert_eq!(frame.matches("<text").count(), 1);
}

#[test]
fn transparent_paints_keep_text_readable_on_each_page() {
    let source = "specification { color fog #00000040 element part { style { color fog } } }
        model { a = part 'Front' b = part 'Back' a -> b 'calls' { style { color fog } } }
        views { view index { include * } }";
    for (bg, ink) in [("#fff", "#000"), ("#111", "#fff")] {
        let svg = render(source, &SvgOptions { background: Some(bg.into()) });
        assert!(svg.contains(&format!(r#"fill="{ink}">Front</text>"#)), "{svg}");
        assert!(svg.contains(&format!(r#"fill="{ink}">calls</text>"#)), "{svg}");
        assert!(svg.contains(r##"fill="#00000040""##));
    }
}

#[test]
fn a_dark_group_with_explicit_full_opacity_keeps_a_visible_heading() {
    let source = "specification { color ink #000000dd element part }
        model { a = part }
        views { view index { group 'Night' { color ink; opacity 100%; include a } } }";
    let svg = render(source, &SvgOptions { background: Some("#fff".into()) });
    assert!(svg.contains(r##"fill="#fff">Night</text>"##), "{svg}");
}
