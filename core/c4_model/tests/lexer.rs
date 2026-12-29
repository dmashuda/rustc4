use super::*;

fn toks(text: &str) -> Vec<Tok> {
    lex(0, text).0.into_iter().map(|t| t.tok).collect()
}

#[test]
fn names_arrows_and_strings() {
    assert_eq!(
        toks("api-gateway->db 'reads' // why\n"),
        vec![
            Tok::Ident("api-gateway".into()),
            Tok::Arrow,
            Tok::Ident("db".into()),
            Tok::Str("reads".into()),
            Tok::Eof
        ]
    );
    assert_eq!(
        toks("a -[async]-> b.c.*"),
        vec![
            Tok::Ident("a".into()),
            Tok::ArrowOpen,
            Tok::Ident("async".into()),
            Tok::ArrowClose,
            Tok::Ident("b".into()),
            Tok::Dot,
            Tok::Ident("c".into()),
            Tok::Dot,
            Tok::Star,
            Tok::Eof
        ]
    );
}

#[test]
fn urls_tags_and_numbers() {
    assert_eq!(
        toks("link https://example.com/a?b=1 #next opacity 10% color #ff00aa"),
        vec![
            Tok::Ident("link".into()),
            Tok::Raw("https://example.com/a?b=1".into()),
            Tok::Hash("next".into()),
            Tok::Ident("opacity".into()),
            Tok::Num("10%".into()),
            Tok::Ident("color".into()),
            Tok::Hash("ff00aa".into()),
            Tok::Eof
        ]
    );
}

#[test]
fn positions_and_unclosed_strings() {
    let (tokens, errors) = lex(0, "a\n  'open");
    assert_eq!((tokens[1].span.line, tokens[1].span.col), (2, 3));
    assert_eq!(errors.len(), 1);
}

#[test]
fn a_problem_says_whether_it_is_an_error() {
    use crate::Severity;
    let (_, problems) = lex(0, "/* @likec4-generated */ 'open");
    let found: Vec<_> = problems.iter().map(|p| (p.severity, p.span.col)).collect();
    assert_eq!(found, [(Severity::Warning, 1), (Severity::Error, 25)]);
}

#[test]
fn lexemes_say_where_each_piece_starts_and_ends() {
    let text =
        "// top\nshop = system 'Shop' {\n  #next\n  description '''\n  two lines'''\n  -> db /* note */\n}\n";
    let found: Vec<_> = lexemes(text).into_iter().map(|l| (l.start, l.end, l.kind)).collect();
    use LexemeKind::*;
    assert_eq!(
        found,
        [
            ((1, 1), (1, 7), Comment),
            ((2, 1), (2, 5), Word("shop".into())),
            ((2, 6), (2, 7), Operator),
            ((2, 8), (2, 14), Word("system".into())),
            ((2, 15), (2, 21), Str),
            ((2, 22), (2, 23), Punctuation),
            ((3, 3), (3, 8), Hash("next".into())),
            ((4, 3), (4, 14), Word("description".into())),
            // A string over two lines ends on the second.
            ((4, 15), (5, 15), Str),
            ((6, 3), (6, 5), Operator),
            ((6, 6), (6, 8), Word("db".into())),
            ((6, 9), (6, 19), Comment),
            ((7, 1), (7, 2), Punctuation),
        ]
    );
}

#[test]
fn a_dot_after_a_space_is_spaced() {
    let found: Vec<_> = lexemes("a .uses b").into_iter().map(|l| (l.kind, l.spaced)).collect();
    assert_eq!(found[1], (LexemeKind::Dot, true));
    assert_eq!(found[2], (LexemeKind::Word("uses".into()), false));
}

#[test]
fn a_string_keeps_its_escaped_slashes_on_the_side() {
    let kept = |text: &str| lex(0, text).0[0].slashes_kept.clone();
    // Only a string with a `\/` has them; its value is as always.
    assert_eq!(kept(r"'a / b'"), None);
    assert_eq!(kept(r"'''a \/ b'''"), None);
    assert_eq!(lex(0, r"'a \/ b'").0[0].tok, Tok::Str("a / b".into()));
    // Other escapes are read as in the value; an escaped backslash is one.
    assert_eq!(kept(r"'it\'s \/ x\ty \\/ z'").as_deref(), Some("it's \\/ x\ty \\/ z"));
    // A string never closed keeps all of what it has.
    assert_eq!(kept(r"'open \/ end").as_deref(), Some(r"open \/ end"));
}

#[test]
fn a_title_in_three_quotes_has_its_escapes_read_as_likec4_reads_them() {
    assert_eq!(unescaped(r"a \/ b"), "a / b");
    // An escaped backslash before a slash is a slash in a name, read later.
    assert_eq!(unescaped(r"a \\/ b \t"), "a \\/ b \t");
    assert_eq!(unescaped(r"none"), "none");
}

#[test]
fn escapes_are_those_likec4_reads() {
    assert_eq!(toks(r"'a\rb\0c\vd\fe\bf'")[0], Tok::Str("a\rb\0c\u{b}d\u{c}e\u{8}f".into()));
    assert_eq!(unescaped(r"A\rB"), "A\rB");
}

#[test]
fn trailing_hyphens_leave_arrows_intact() {
    let tokens = toks("api--v1-->db- api-[reads]->db");
    assert_eq!(
        tokens,
        [
            Tok::Ident("api--v1-".into()),
            Tok::Arrow,
            Tok::Ident("db-".into()),
            Tok::Ident("api".into()),
            Tok::ArrowOpen,
            Tok::Ident("reads".into()),
            Tok::ArrowClose,
            Tok::Ident("db".into()),
            Tok::Eof,
        ]
    );
}

#[test]
fn root_links_stop_at_braces_and_leave_comments_alone() {
    let (tokens, errors) = lex(0, "// /ignored\n/* /ignored */ link:/docs/api?v=1#items}");
    assert!(errors.is_empty());
    assert_eq!(tokens[2].tok, Tok::Raw("/docs/api?v=1#items".into()));
    assert_eq!(tokens[3].tok, Tok::RBrace);
}
