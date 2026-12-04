use super::*;
use c4_model::{Source, load};

/// Each token as (the text it covers, its kind, declared).
fn colored(text: &str) -> Vec<(String, TokenKind, bool)> {
    let ws = load(&[Source { name: "a.c4".into(), text: text.into() }]);
    let lines: Vec<Vec<char>> = text.lines().map(|l| l.chars().collect()).collect();
    tokens(&ws, "a.c4", text)
        .into_iter()
        .map(|t| {
            let line = &lines[t.line as usize - 1];
            let from = t.col as usize - 1;
            (line[from..from + t.len as usize].iter().collect(), t.kind, t.declaration)
        })
        .collect()
}

fn of(found: &[(String, TokenKind, bool)], text: &str) -> Vec<(TokenKind, bool)> {
    found.iter().filter(|(t, _, _)| t == text).map(|(_, k, d)| (*k, *d)).collect()
}

const TEXT: &str = "// The shop.
specification {
  element system {
    style { shape person; color #aabbcc }
  }
  relationship async
  tag next
  color brand #fff
}
model {
  shop = system 'Shop' {
    api = system '''
      Two
      lines'''
    #next
  }
  shop.api -[async]-> shop
  shop.api .async shop
  shop -> nowhere
}
views {
  view index of shop {
    include * where kind is system
    exclude element.tag = #next
    autoLayout LeftRight
  }
  view more extends index { }
}
";

#[test]
fn names_are_colored_by_what_they_mean() {
    use TokenKind::*;
    let found = colored(TEXT);
    // An element: declared where it is defined, used everywhere else.
    assert_eq!(
        of(&found, "shop"),
        [
            (Element, true),
            (Element, false),
            (Element, false),
            (Element, false),
            (Element, false),
            (Element, false),
            (Element, false)
        ]
    );
    assert_eq!(of(&found, "api"), [(Element, true), (Element, false), (Element, false)]);
    // A kind: declared in the specification.
    assert_eq!(of(&found, "system"), [(Kind, true), (Kind, false), (Kind, false), (Kind, false)]);
    // A relationship kind, declared and used both ways.
    assert_eq!(of(&found, "async"), [(Kind, true), (Kind, false), (Kind, false)]);
    // Views by where they stand.
    assert_eq!(of(&found, "index"), [(View, true), (View, false)]);
    assert_eq!(of(&found, "more"), [(View, true)]);
    // A name that means nothing is left alone: its problem says so.
    assert!(of(&found, "nowhere").is_empty());
}

#[test]
fn words_are_colored_by_what_they_are() {
    use TokenKind::*;
    let found = colored(TEXT);
    for word in [
        "specification",
        "element",
        "style",
        "relationship",
        "model",
        "views",
        "view",
        "of",
        "include",
        "where",
        "is",
        "exclude",
        "autoLayout",
        "extends",
    ] {
        assert!(of(&found, word).iter().all(|(k, _)| *k == Keyword), "{word}: {:?}", of(&found, word));
    }
    assert_eq!(of(&found, "shape"), [(Property, false)]);
    assert_eq!(of(&found, "kind"), [(Property, false)]);
    assert_eq!(of(&found, "person"), [(Value, false)]);
    // A value, even where an element kind has the same name.
    let found = colored("specification { element person { style { shape person } } }");
    assert_eq!(of(&found, "person"), [(Kind, true), (Value, false)]);
    let found = colored(TEXT);
    assert_eq!(of(&found, "LeftRight"), [(Value, false)]);
    // `#next` is a tag; `#aabbcc` and `#fff` are colors.
    assert_eq!(of(&found, "#next"), [(Tag, false), (Tag, false)]);
    assert_eq!(of(&found, "next"), [(Tag, true)]);
    assert_eq!(of(&found, "#aabbcc"), [(Number, false)]);
    assert_eq!(of(&found, "#fff"), [(Number, false)]);
    assert_eq!(of(&found, "'Shop'"), [(String, false)]);
    assert_eq!(of(&found, "// The shop."), [(Comment, false)]);
    assert_eq!(of(&found, "-[").len() + of(&found, "]->").len(), 2);
    assert_eq!(of(&found, "*"), [(Operator, false)]);
    // Punctuation is left alone.
    assert!(of(&found, "{").is_empty() && of(&found, ".").is_empty());
}

#[test]
fn a_string_over_several_lines_is_a_token_on_each() {
    let found = colored(TEXT);
    let strings: Vec<&str> =
        found.iter().filter(|(_, k, _)| *k == TokenKind::String).map(|(t, _, _)| t.as_str()).collect();
    assert_eq!(strings, ["'Shop'", "'''", "      Two", "      lines'''"]);
}

#[test]
fn every_word_in_the_examples_is_colored() {
    // A word the language has that is left uncolored is missing from a
    // list: add it to KEYWORDS, PROPERTIES or VALUES.
    for (name, text) in [
        ("shop.c4", include_str!("../../../examples/shop.c4")),
        ("bigbank.c4", include_str!("../../../examples/bigbank.c4")),
        ("delivery.c4", include_str!("../../../examples/delivery/delivery.c4")),
        ("library.c4", include_str!("../../../examples/library/library.c4")),
    ] {
        let ws = load(&[Source { name: name.into(), text: text.into() }]);
        let colored: std::collections::BTreeSet<(u32, u32)> =
            tokens(&ws, name, text).iter().map(|t| (t.line, t.col)).collect();
        let missed: Vec<String> = c4_model::lexemes(text)
            .into_iter()
            .filter(|l| matches!(l.kind, c4_model::LexemeKind::Word(_)) && !colored.contains(&l.start))
            .map(|l| format!("{}:{}:{} {:?}", name, l.start.0, l.start.1, l.kind))
            .collect();
        assert!(missed.is_empty(), "{missed:#?}");
    }
}
