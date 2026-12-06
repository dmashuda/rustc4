use super::*;

fn text(words: &str) -> Inline {
    Inline::Text(words.to_string())
}

fn paragraph(words: &str) -> Block {
    Block::Paragraph(vec![text(words)])
}

/// The inlines of a text that is one paragraph.
fn line(markdown: &str) -> Vec<Inline> {
    match parse(markdown).as_slice() {
        [Block::Paragraph(line)] => line.clone(),
        other => panic!("not one paragraph: {other:?}"),
    }
}

fn words(markdown: &str) -> String {
    plain(&parse(markdown), &|_| None)
}

#[test]
fn paragraphs_are_set_apart_by_an_empty_line() {
    assert_eq!(parse("One\nline.\n\nAnother."), [paragraph("One line."), paragraph("Another.")]);
    assert_eq!(parse(""), []);
    assert_eq!(parse("  \n\n"), []);
}

#[test]
fn a_line_ends_where_it_says_it_does() {
    assert_eq!(line("one  \ntwo"), [text("one"), Inline::Break, text("two")]);
    assert_eq!(line("one\\\ntwo"), [text("one"), Inline::Break, text("two")]);
    assert_eq!(line("one \ntwo"), [text("one two")]);
}

#[test]
fn headings_have_a_level() {
    assert_eq!(
        parse("# One\n### Three ###\ntext"),
        [
            Block::Heading { level: 1, text: vec![text("One")] },
            Block::Heading { level: 3, text: vec![text("Three")] },
            paragraph("text"),
        ]
    );
    // Not headings: no space, too many, and a tag.
    assert_eq!(parse("#1 priority"), [paragraph("#1 priority")]);
    assert_eq!(parse("####### seven"), [paragraph("####### seven")]);
    assert_eq!(parse("# C#"), [Block::Heading { level: 1, text: vec![text("C#")] }]);
}

#[test]
fn strong_emphasis_and_struck() {
    assert_eq!(line("a **b** c"), [text("a "), Inline::Strong(vec![text("b")]), text(" c")]);
    assert_eq!(
        line("*a* _b_"),
        [Inline::Emphasis(vec![text("a")]), text(" "), Inline::Emphasis(vec![text("b")])]
    );
    assert_eq!(line("__a__"), [Inline::Strong(vec![text("a")])]);
    assert_eq!(line("~~old~~"), [Inline::Strike(vec![text("old")])]);
    assert_eq!(line("***both***"), [Inline::Strong(vec![Inline::Emphasis(vec![text("both")])])]);
    assert_eq!(
        line("*a **b** c*"),
        [Inline::Emphasis(vec![text("a "), Inline::Strong(vec![text("b")]), text(" c")])]
    );
    assert_eq!(
        line("**a *b* c**"),
        [Inline::Strong(vec![text("a "), Inline::Emphasis(vec![text("b")]), text(" c")])]
    );
}

#[test]
fn marks_that_mark_nothing_are_themselves() {
    assert_eq!(line("2 * 3 * 4"), [text("2 * 3 * 4")]);
    assert_eq!(line("snake_case_name"), [text("snake_case_name")]);
    assert_eq!(line("**never closed"), [text("**never closed")]);
    assert_eq!(line("a \\*star\\* \\\\"), [text("a *star* \\")]);
    assert_eq!(line("~one~ ****"), [text("~one~ ****")]);
    assert_eq!(line("a <b> & [c]"), [text("a <b> & [c]")]);
}

#[test]
fn code_is_kept_as_written() {
    assert_eq!(line("run `a * b` now"), [text("run "), Inline::Code("a * b".into()), text(" now")]);
    assert_eq!(line("`` a ` b ``"), [Inline::Code("a ` b".into())]);
    assert_eq!(line("a ` b"), [text("a ` b")]);
    assert_eq!(
        parse("```rust\nfn a() {\n    b\n}\n```\nafter"),
        [Block::Code("fn a() {\n    b\n}".into()), paragraph("after")]
    );
    assert_eq!(parse("~~~\n**a**\n"), [Block::Code("**a**".into())]);
}

#[test]
fn links_go_somewhere_safe() {
    let link = |url: &str, words: &str| Inline::Link { url: url.into(), text: vec![text(words)] };
    assert_eq!(
        line("[docs](https://example.com/a_(b) 'Title')"),
        [link("https://example.com/a_(b)", "docs")]
    );
    assert_eq!(line("<https://example.com>"), [link("https://example.com", "https://example.com")]);
    assert_eq!(line("![logo](./logo.png)"), [link("./logo.png", "logo")]);
    assert_eq!(
        line("[**a**](#b)"),
        [Inline::Link { url: "#b".into(), text: vec![Inline::Strong(vec![text("a")])] }]
    );
    // Anything else says its words and goes nowhere.
    assert_eq!(line("[x](javascript:alert(1))"), [text("x")]);
    assert_eq!(line("[x](data:text/html,hi)"), [text("x")]);
    assert_eq!(line("[x] (y) <z>"), [text("[x] (y) <z>")]);
}

#[test]
fn double_brackets_name_something_in_the_model() {
    assert_eq!(
        line("See [[cloud.api]] and [[view:index|the big picture]]."),
        [
            text("See "),
            Inline::Ref { to: "cloud.api".into(), label: String::new() },
            text(" and "),
            Inline::Ref { to: "view:index".into(), label: "the big picture".into() },
            text("."),
        ]
    );
    assert_eq!(
        line("`[[cloud.api]]` \\[[a]] [[ ]] [[a b]]"),
        [Inline::Code("[[cloud.api]]".into()), text(" [[a]] [[ ]] [[a b]]")]
    );
}

#[test]
fn lists_hold_blocks_and_other_lists() {
    assert_eq!(
        parse("- one\n- two\n  more\n\n  second\n  - inner\n- three"),
        [Block::List {
            start: None,
            items: vec![
                vec![paragraph("one")],
                vec![
                    paragraph("two more"),
                    paragraph("second"),
                    Block::List { start: None, items: vec![vec![paragraph("inner")]] },
                ],
                vec![paragraph("three")],
            ],
        }]
    );
    assert_eq!(
        parse("3. c\n4) d\nstill d\n\nafter"),
        [
            Block::List { start: Some(3), items: vec![vec![paragraph("c")], vec![paragraph("d still d")]] },
            paragraph("after"),
        ]
    );
    // A list of another kind is another list.
    assert_eq!(parse("- a\n1. b").len(), 2);
    assert_eq!(parse("-not a list"), [paragraph("-not a list")]);
}

#[test]
fn a_list_breaks_into_a_paragraph_only_as_one_starts() {
    assert_eq!(
        parse("Steps:\n- a\n- b"),
        [
            paragraph("Steps:"),
            Block::List { start: None, items: vec![vec![paragraph("a")], vec![paragraph("b")]] }
        ]
    );
    assert_eq!(parse("It was\n1999. A year."), [paragraph("It was 1999. A year.")]);
}

#[test]
fn quotes_rules_and_tables() {
    assert_eq!(
        parse("> said\n> **twice**\n\n---\n* * *"),
        [
            Block::Quote(vec![Block::Paragraph(vec![text("said "), Inline::Strong(vec![text("twice")])])]),
            Block::Rule,
            Block::Rule,
        ]
    );
    assert_eq!(
        parse("| check | ok |\n| :-- | :-: |\n| one | `y` |\n| a \\| b |\nafter"),
        [
            Block::Table {
                head: vec![vec![text("check")], vec![text("ok")]],
                rows: vec![
                    vec![vec![text("one")], vec![Inline::Code("y".into())]],
                    vec![vec![text("a | b")]]
                ],
            },
            paragraph("after"),
        ]
    );
    // A bar alone is not a table.
    assert_eq!(parse("a | b\nc"), [paragraph("a | b c")]);
}

#[test]
fn words_alone_are_what_a_box_says() {
    assert_eq!(
        words("### Title\n\nSome **bold** and a [link](https://example.com)."),
        "Title\nSome bold and a link."
    );
    assert_eq!(words("- one\n- two\n  - inner\n\n2. b\n3. c"), "• one\n• two\n  • inner\n2. b\n3. c");
    assert_eq!(
        words("> quoted\n\n```\ncode\n```\n\n---\n| a | b |\n| - | - |\n| c | d |"),
        "quoted\ncode\na | b\nc | d"
    );
    assert_eq!(words("one  \ntwo"), "one\ntwo");
    let named = |name: &str| (name == "cloud.api").then(|| "Public API".to_string());
    assert_eq!(
        plain(&parse("[[cloud.api]], [[cloud.api|the API]], [[gone]]"), &named),
        "Public API, the API, gone"
    );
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
