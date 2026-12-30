use super::*;
use c4_model::{Source, load};

/// What is suggested where `|` stands in `text`: the model is the text
/// without what is being typed there.
fn at(text: &str) -> Vec<Completion> {
    let offset = text.find('|').expect("a | for the cursor");
    let before = &text[..offset];
    let line = before.matches('\n').count() as u32 + 1;
    let col = before.rsplit('\n').next().unwrap().chars().count() as u32 + 1;
    let text = text.replacen('|', "", 1);
    let ws = load(&[Source { name: "a.c4".into(), text: text.clone() }]);
    completions(&ws, "a.c4", &text, (line, col))
}

fn labels(text: &str) -> Vec<String> {
    at(text).into_iter().map(|c| c.label).collect()
}

const MODEL: &str = "specification {
  element system { notation 'A system' }
  element service
  deploymentNode zone
  relationship async
  color brand #ff0000
  tag old
}
model {
  shop = system 'Shop' {
    #old
    api = service 'API'
    web = service
  }
  bank = system
  shop.api -> bank
}
deployment {
  zone eu {
    instanceOf shop.api
  }
}
views {
  view index { include * }
  view inside of shop { title 'Inside' include * }
}
";

/// MODEL with `more` written just before the line that starts with `line`.
fn with(line: &str, more: &str) -> String {
    let found = MODEL.find(&format!("\n{line}")).expect("the line") + 1;
    format!("{}{more}\n{}", &MODEL[..found], &MODEL[found..])
}

#[test]
fn a_statement_starts_with_what_its_block_takes() {
    assert_eq!(labels("|"), ["specification", "model", "deployment", "views", "global", "likec4lib"]);
    assert_eq!(
        labels("specification {\n  |\n}"),
        ["element", "deploymentNode", "relationship", "tag", "color"]
    );
    // Being typed: the same, for the editor to narrow.
    assert_eq!(labels("specification {\n  ele|\n}").len(), 5);
    let model = labels(&with("  bank", "  |"));
    assert_eq!(model, ["extend", "service", "system", "shop", "shop.api", "shop.web", "bank"]);
    let element = labels(&with("    web", "    |"));
    assert!(element.starts_with(&["title".into(), "description".into()]), "{element:?}");
    assert!(element.contains(&"style".into()) && element.contains(&"service".into()));
    assert_eq!(labels(&with("  view index", "  |")), ["view", "dynamic", "deployment"]);
    let view = labels(&with("  view index", "  view v {\n    |\n  }"));
    assert!(view.contains(&"include".into()) && view.contains(&"autoLayout".into()), "{view:?}");
    assert!(!view.contains(&"shop".into()));
    assert!(view.contains(&"order".into()));
    let group = labels(&with("  view index", "  view v { group 'Orders' { group { | } } }"));
    for key in ["size", "padding", "multiple", "textSize", "include", "group"] {
        assert!(group.contains(&key.into()), "{group:?}");
    }
    assert!(!group.contains(&"sizing".into()));
    let included = labels(&with("  view index", "  view v { group { include shop with { | } } }"));
    assert!(included.contains(&"sizing".into()), "{included:?}");
    let inside = labels(&with("  view index", "  deployment view d { group { include | } }"));
    assert!(inside.contains(&"eu.api".into()), "{inside:?}");
    // A dynamic view's statement may be a step.
    let dynamic = labels(&with("  view index", "  dynamic view v {\n    |\n  }"));
    assert!(dynamic.contains(&"variant".into()) && dynamic.contains(&"shop.api".into()), "{dynamic:?}");
    assert!(dynamic.contains(&"order".into()));
    // The deployment's own names.
    assert_eq!(labels(&with("  zone eu", "  |")), ["extend", "zone", "eu", "eu.api"]);
    let node = labels(&with("    instanceOf", "    |"));
    assert!(node.contains(&"instanceOf".into()) && node.contains(&"zone".into()), "{node:?}");
    assert!(!node.contains(&"shop".into()));
}

#[test]
fn a_property_is_followed_by_its_values() {
    let style = |more: &str| {
        labels(&format!("specification {{\n  element box {{\n    style {{\n      {more}|\n    }}\n  }}\n}}"))
    };
    assert_eq!(style(""), STYLE);
    assert_eq!(style("shape "), Shape::NAMES);
    assert_eq!(style("shape per"), Shape::NAMES);
    assert!(style("shape ").contains(&"cylinder".to_string()));
    assert_eq!(style("border "), ["solid", "dashed", "dotted", "none"]);
    assert_eq!(style("size "), ["xsmall", "small", "medium", "large", "xlarge"]);
    assert_eq!(style("sizing "), ["auto", "fixed"]);
    assert_eq!(style("multiple "), ["true", "false"]);
    assert_eq!(style("shape person; iconPosition "), ["left", "right", "top", "bottom"]);
    // The theme's colors, then the specification's.
    let colors = labels(&with("    api", "    style { color | }"));
    assert_eq!(labels(&with("    api", "    style { iconColor | }")), colors);
    assert_eq!(colors.len(), 12);
    assert_eq!(colors.last().unwrap(), "brand");
    assert_eq!(labels(&with("  view index", "  view v { autoLayout | }")), Direction::NAMES);
    for prefix in ["routing", "routing:", "autoLayout LeftRight", "autoLayout TopBottom 90 40 60"] {
        assert_eq!(labels(&with("  view index", &format!("  view v {{ {prefix} | }}"))), Routing::NAMES);
    }
    assert_eq!(labels(&with("  shop.api", "  shop.api -> bank { head | }")), Arrow::NAMES);
    assert_eq!(labels(&with("  shop.api", "  shop.api -> bank { line | }")), ["solid", "dashed", "dotted"]);
    let relation = labels(&with("  shop.api", "  shop.api -> bank {\n    |\n  }"));
    assert!(relation.contains(&"technology".into()) && relation.contains(&"line".into()), "{relation:?}");
    assert!(relation.contains(&"multiple".into()));
    assert!(!relation.contains(&"shop".into()));
}

#[test]
fn a_name_is_suggested_where_one_is_written() {
    let every = ["shop", "shop.api", "shop.web", "bank"];
    assert_eq!(labels(&with("  shop.api", "  bank -> |")), every);
    assert_eq!(labels(&with("  shop.api", "  bank -[async]-> sh|")), every);
    assert_eq!(labels(&with("  view index", "  view v of |")), every);
    assert_eq!(labels(&with("    instanceOf", "    instanceOf |")), every);
    let include = at(&with("  view index", "  view v { include | }"));
    assert_eq!(
        include[0],
        Completion { label: "shop".into(), kind: CompletionKind::Element, detail: "system · Shop".into() }
    );
    assert_eq!(include[2].detail, "service");
    assert_eq!(labels(&with("  view index", "  view v { include shop, | }"))[..4], every);
    // In a deployment view, the deployment's.
    assert_eq!(labels(&with("  view index", "  deployment view d { include | }"))[..2], ["eu", "eu.api"]);

    // After a dot: what is inside.
    assert_eq!(labels(&with("  shop.api", "  shop.|")), ["api", "web"]);
    assert_eq!(labels(&with("  shop.api", "  bank -> shop.a|")), ["api", "web"]);
    assert_eq!(labels(&with("  shop.api", "  bank.|")), [] as [&str; 0]);
    assert_eq!(labels(&with("  view index", "  deployment view d { include eu.| }")), ["api"]);
    assert_eq!(labels(&with("    instanceOf", "    instanceOf shop.|")), ["api", "web"]);
    assert_eq!(labels(&with("  view index", "  view v { style element.| }")), ["kind", "tag"]);

    // A kind after `=`; a relationship kind in an arrow; a view; a tag.
    let kind = at(&with("  bank", "  post = |"));
    assert_eq!(kind.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["service", "system"]);
    assert_eq!((kind[0].detail.as_str(), kind[1].detail.as_str()), ("element kind", "A system"));
    assert_eq!(labels(&with("  zone eu", "  us = |")), ["zone", "instanceOf"]);
    assert_eq!(labels(&with("  shop.api", "  bank -[|")), ["async"]);
    assert_eq!(labels(&with("  shop.api", "  bank .as|")), ["async"]);
    let views = at(&with("  shop.api", "  shop.api -> bank { navigateTo | }"));
    assert_eq!(
        views[1],
        Completion { label: "inside".into(), kind: CompletionKind::View, detail: "Inside".into() }
    );
    assert_eq!(labels(&with("  bank", "  post = system {\n    #|\n  }")), ["old"]);
    assert_eq!(labels(&with("  view index", "  view v { include * where tag is #o| }")), ["old"]);
    let wher = labels(&with("  view index", "  view v { include * where kind is | }"));
    assert_eq!(wher, ["not", "service", "system", "async"]);
    assert_eq!(labels(&with("  view index", "  view v |")), ["of", "extends"]);
}

#[test]
fn nothing_is_suggested_in_words_of_ones_own() {
    assert_eq!(labels(&with("  bank", "  post = system 'The |'")), [] as [&str; 0]);
    assert_eq!(labels(&with("  bank", "  // sh|")), [] as [&str; 0]);
    assert_eq!(labels(&with("  bank", "  post = system 'Post' |")), [] as [&str; 0]);
    // A new element's name, a new view's.
    assert_eq!(labels(&with("  view index", "  view |")), [] as [&str; 0]);
    assert_eq!(labels(&with("    api", "    metadata {\n      |\n    }")), [] as [&str; 0]);
}

#[test]
fn every_word_suggested_is_one_the_coloring_knows() {
    use crate::tokens::{KEYWORDS, PROPERTIES, is_value};
    let places = [
        "|".to_string(),
        "specification {\n  |\n}".into(),
        "specification {\n  element box {\n    |\n  }\n}".into(),
        "specification {\n  element box {\n    style {\n      |\n    }\n  }\n}".into(),
        "global {\n  |\n}".into(),
        with("    web", "    |"),
        with("    instanceOf", "    |"),
        with("  view index", "  |"),
        with("  view index", "  view v {\n    |\n  }"),
        with("  view index", "  dynamic view v {\n    |\n  }"),
        with("  view index", "  view v {\n    include * with {\n      |\n    }\n  }"),
        with("  view index", "  view v { include * where | }"),
        with("  view index", "  view v { rank | }"),
        with("  view index", "  dynamic view v { variant | }"),
        with("  shop.api", "  shop.api -> bank {\n    |\n  }"),
        with("  shop.api", "  shop.api -> bank { head | }"),
        with("    api", "    style { sizing | }"),
        with("    api", "    style { iconPosition | }"),
    ];
    for place in &places {
        let found = at(place);
        assert!(!found.is_empty(), "{place}");
        for c in found {
            let word = c.label.as_str();
            // Which list a word is in depends on where it stands
            // (`style`, `color`, `source`): in one of them is enough. A
            // color of the specification's is a value too.
            let known = match c.kind {
                CompletionKind::Keyword | CompletionKind::Property | CompletionKind::Value => {
                    KEYWORDS.contains(&word)
                        || PROPERTIES.contains(&word)
                        || is_value(word)
                        || !c.detail.is_empty()
                }
                _ => true,
            };
            assert!(known, "'{}' in {place}", c.label);
        }
    }
}

#[test]
fn rank_targets_suggest_elements_and_selector_values() {
    let rank = |expr| labels(&with("  view index", &format!("  view v {{ rank same {{ {expr}| }} }}")));
    assert_eq!(rank(""), ["shop", "shop.api", "shop.web", "bank", "element"]);
    assert_eq!(rank("shop.*, "), rank(""));
    assert_eq!(rank("element.kind = "), ["service", "system"]);
    assert_eq!(rank("element.tag = #"), ["old"]);
}

#[test]
fn view_notes_and_nested_deployment_targets_are_suggested() {
    assert!(labels(&with("  view index", "  view v { include shop with { | } }")).contains(&"notes".into()));
    let source = "specification { element box deploymentNode vm }
        model { app = box { api = box { read = box } } }
        deployment { vm prod { x = instanceOf app
            x.api.|
        } }";
    assert_eq!(labels(source), ["read"]);
    assert_eq!(labels(&source.replace("x.api.|", "prod.x.|")), ["api"]);
}

#[test]
fn library_declarations_complete_icons_and_collection_suffixes() {
    assert_eq!(labels("likec4lib { | }"), ["icons"]);
    assert!(labels("likec4lib { icons { | } }").contains(&"tech:".into()));
    let suggestions = |value: &str| {
        labels(&format!(
            "likec4lib {{ icons {{ tech:rust md:10k-fill aws:bundle tech:rust }} }}
         specification {{ element box }}
         model {{ a = box {{ style {{ {value}| }} }} }}"
        ))
    };
    assert_eq!(suggestions("icon "), ["none", "md:10k-fill", "tech:rust"]);
    assert_eq!(suggestions("icon: "), ["none", "md:10k-fill", "tech:rust"]);
    assert_eq!(suggestions("icon tech:r"), ["rust"]);
    assert_eq!(suggestions("icon: md:"), ["10k-fill"]);
    assert!(suggestions("icon aws:").is_empty());
}
