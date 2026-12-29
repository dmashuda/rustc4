use super::*;

const TRIM: FormatOptions =
    FormatOptions { trim_trailing_whitespace: true, trim_final_newlines: false, insert_final_newline: false };

#[test]
fn indents_blocks_and_spaces_operators_without_splitting_selectors() {
    let source = "model{\n a=system '😀'{\nb=service\n  }\na.b->a 'calls'\n}\nviews{view index{include a.*}}";
    let expected = "model {\n  a = system '😀' {\n    b = service\n  }\n  a.b -> a 'calls'\n}\nviews { view index { include a.* } }";
    assert_eq!(format_document(source, "  ", FormatOptions::default()), expected);
    assert_eq!(format_document(expected, "  ", FormatOptions::default()), expected);
}

#[test]
fn protects_text_and_comments() {
    let source = "model {\n// }\na=system 'x=y' {\ndescription '''{  \n   }-> \n  '''\n/* }\n { */\nlink https://a.example/?x=y\n}\n}\n";
    let expected = "model {\n\t// }\n\ta = system 'x=y' {\n\t\tdescription '''{  \n   }-> \n  '''\n\t\t/* }\n { */\n\t\tlink https://a.example/?x=y\n\t}\n}\n";
    assert_eq!(format_document(source, "\t", TRIM), expected);
}

#[test]
fn incomplete_input_keeps_unrecognized_characters() {
    let source = "}\nmodel{\nfoo ?= 'bar\n  unfinished  ";
    assert_eq!(format_document(source, "  ", TRIM), "}\nmodel {\n  foo ?= 'bar\n  unfinished  ");
}

#[test]
fn formatting_examples_twice_makes_no_further_changes() {
    for source in [
        include_str!("../../../examples/shop.c4"),
        include_str!("../../../examples/bigbank.c4"),
        include_str!("../../../examples/delivery/delivery.c4"),
        include_str!("../../../examples/library/library.c4"),
    ] {
        let formatted = format_document(source, "    ", TRIM);
        assert_eq!(format_document(&formatted, "    ", TRIM), formatted);
        assert_eq!(
            source.split_whitespace().collect::<String>(),
            formatted.split_whitespace().collect::<String>()
        );
    }
}

#[test]
fn continuations_hang_one_level_below_the_statement() {
    let source = "model {
  a = box
  b = box
  a -> b
    'calls'
    'HTTPS'
  c = box 'C'
    'A long description'
  d =
    box
  a ->
    d
}
views {
  view index {
    include
      a, // keep going
      b
    exclude
      c
      , d
  }
}";
    let flat = source.lines().map(str::trim_start).collect::<Vec<_>>().join("\n");
    assert_eq!(format_document(&flat, "  ", TRIM), source);
    assert_eq!(format_document(source, "  ", TRIM), source);
}

#[test]
fn bigbank_keeps_its_include_lists_and_the_style_after_a_trailing_arrow() {
    let source = include_str!("../../../examples/bigbank.c4");
    assert_eq!(format_document(source, "  ", TRIM), source);
}

#[test]
fn arrays_and_closing_delimiters_do_not_get_a_second_indent() {
    let source = "metadata {\n  items [\n    'a',\n    'b',\n  ]\n}";
    assert_eq!(format_document(source, "  ", TRIM), source);
}

#[test]
fn final_newline_options_preserve_crlf() {
    let options = FormatOptions { trim_final_newlines: true, insert_final_newline: true, ..TRIM };
    for ending in ["", "\r\n", "\r\n\r\n"] {
        let source = format!("model {{\r\n}}{ending}");
        assert_eq!(format_document(&source, "  ", options), "model {\r\n}\r\n");
    }
}

#[test]
fn inequality_is_one_operator_and_a_final_hyphen_stays_in_the_name() {
    let source = "model{api-->db}\nviews{view index{include * where kind!==service}}";
    let formatted = "model { api- -> db }\nviews { view index { include * where kind !== service } }";
    assert_eq!(format_document(source, "  ", TRIM), formatted);
    assert_eq!(format_document(formatted, "  ", TRIM), formatted);
}
