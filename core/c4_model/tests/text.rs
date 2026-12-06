use super::*;
use c4_markdown::Inline;

fn text(words: &str) -> Inline {
    Inline::Text(words.to_string())
}

#[test]
fn a_text_is_markdown_or_what_it_says() {
    let said = Text::plain("**as**\nwritten");
    assert_eq!(said.blocks(), [Block::Paragraph(vec![text("**as**"), Inline::Break, text("written")])]);
    assert_eq!(said.words(&|_| None), "**as**\nwritten");
    let marked = Text::markdown("**as**\nwritten");
    assert_eq!(marked.blocks(), [Block::Paragraph(vec![Inline::Strong(vec![text("as")]), text(" written")])]);
    assert_eq!(marked.words(&|_| None), "as written");
    assert_eq!(marked, "**as**\nwritten");
    assert!(marked.is_markdown() && !said.is_markdown());
    assert_eq!(Text::default().blocks(), []);
}
