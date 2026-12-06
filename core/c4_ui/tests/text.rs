use super::*;
use c4_model::{Source, load};

const SOURCE: &str = "
specification {
  element system
  deploymentNode zone
}
model {
  shop = system 'Shop'
  bank = system 'Bank'
}
deployment {
  zone eu { instanceOf shop }
}
views {
  view index { title 'Everything'; description '''All of *it*.''' include * }
  deployment view prod { include * }
}
";

fn read(text: &Text, tree: TreeKind) -> Vec<Block> {
    let workspace = load(&[Source { name: "a.c4".into(), text: SOURCE.into() }]);
    assert_eq!(workspace.diagnostics, []);
    Reader { model: &workspace.model, tree }.blocks(text)
}

fn text(words: &str) -> Span {
    Span::Text { text: words.to_string() }
}

#[test]
fn markdown_is_blocks_of_spans() {
    let blocks =
        read(&Text::markdown("# Shop\n\nSells **things**.\n\n1. one\n\n```\ncode\n```"), TreeKind::Logical);
    assert_eq!(
        blocks,
        [
            Block::Heading { level: 1, spans: vec![text("Shop")] },
            Block::Paragraph {
                spans: vec![text("Sells "), Span::Strong { spans: vec![text("things")] }, text(".")]
            },
            Block::List {
                ordered: true,
                start: 1,
                items: vec![vec![Block::Paragraph { spans: vec![text("one")] }]]
            },
            Block::Code { text: "code".into() },
        ]
    );
}

#[test]
fn what_is_not_markdown_says_what_it_says() {
    assert_eq!(
        read(&Text::plain("**as**\nwritten [[bank]]"), TreeKind::Logical),
        [Block::Paragraph { spans: vec![text("**as**"), Span::Break, text("written [[bank]]")] }]
    );
    assert_eq!(read(&Text::default(), TreeKind::Logical), []);
}

#[test]
fn a_name_in_double_brackets_is_something_to_tap() {
    let blocks =
        read(&Text::markdown("[[bank]] [[bank|pays]] [[view:index]] [[gone]] [[gone|x]]"), TreeKind::Logical);
    let [Block::Paragraph { spans }] = blocks.as_slice() else { panic!("{blocks:?}") };
    let taps: Vec<(&str, &str, &str)> = spans
        .iter()
        .filter_map(|span| match span {
            Span::Tap { item } => Some((item.id.as_str(), item.text.as_str(), item.hint.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        taps,
        [
            ("node.bank", "Bank", "system · bank"),
            ("node.bank", "pays", "system · bank"),
            ("view.index", "Everything", "All of it."),
        ]
    );
    // What names nothing is as it is written.
    assert_eq!(spans[6..], [text("[[gone]]"), text(" "), text("[[gone|x]]")]);
}

#[test]
fn an_element_is_not_tapped_where_none_are_shown() {
    assert_eq!(
        read(&Text::markdown("[[bank]] [[view:index]]"), TreeKind::Deployment)
            .iter()
            .map(|block| serde_json::to_value(block).expect("a block is JSON"))
            .collect::<Vec<_>>(),
        [serde_json::json!({
            "kind": "paragraph",
            "spans": [
                { "kind": "text", "text": "Bank" },
                { "kind": "text", "text": " " },
                { "kind": "tap", "item": {
                    "id": "view.index", "text": "Everything", "detail": "", "hint": "All of it.",
                    "selected": false, "enabled": true,
                } },
            ],
        })]
    );
}
