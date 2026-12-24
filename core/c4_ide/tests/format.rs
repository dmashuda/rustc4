use super::*;

#[test]
fn indents_blocks_and_spaces_operators_without_splitting_selectors() {
    let source = "model{\n a=system '😀'{\nb=service\n  }\na.b->a 'calls'\n}\nviews{view index{include a.*}}";
    let expected = "model {\n  a = system '😀' {\n    b = service\n  }\n  a.b -> a 'calls'\n}\nviews { view index { include a.* } }";
    assert_eq!(format_document(source, "  ", false), expected);
    assert_eq!(format_document(expected, "  ", false), expected);
}

#[test]
fn protects_text_and_comments() {
    let source = "model {\n// }\na=system 'x=y' {\ndescription '''{  \n   }-> \n  '''\n/* }\n { */\nlink https://a.example/?x=y\n}\n}\n";
    let expected = "model {\n\t// }\n\ta = system 'x=y' {\n\t\tdescription '''{  \n   }-> \n  '''\n\t\t/* }\n { */\n\t\tlink https://a.example/?x=y\n\t}\n}\n";
    assert_eq!(format_document(source, "\t", true), expected);
}

#[test]
fn incomplete_input_keeps_unrecognized_characters() {
    let source = "}\nmodel{\nfoo ?= 'bar\n  unfinished  ";
    assert_eq!(format_document(source, "  ", true), "}\nmodel {\n  foo ?= 'bar\n  unfinished  ");
}

#[test]
fn formatting_examples_twice_makes_no_further_changes() {
    for source in [
        include_str!("../../../examples/shop.c4"),
        include_str!("../../../examples/bigbank.c4"),
        include_str!("../../../examples/delivery/delivery.c4"),
        include_str!("../../../examples/library/library.c4"),
    ] {
        let formatted = format_document(source, "    ", true);
        assert_eq!(format_document(&formatted, "    ", true), formatted);
        assert_eq!(
            source.split_whitespace().collect::<String>(),
            formatted.split_whitespace().collect::<String>()
        );
    }
}
