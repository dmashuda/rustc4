use super::*;
use crate::model::{Target, View};
use crate::view::tests::{FLEET, deployed};

const TEXT: &str = "specification {
  element system
  element service
}
model {
  shop = system {
    api = service
    web = service {
      -> api
    }
  }
  bank = system
  shop.api -> bank
}
views {
  view of shop {
    include api, shop.web
  }
  view two {
    include *
    style bank { color red }
  }
}
";

/// What is written at each place a name means something: (line, col, the
/// text there, what it means).
fn references(text: &str) -> Vec<(u32, u32, String, String)> {
    let ws = load(&[Source { name: "a.c4".into(), text: text.into() }]);
    let lines: Vec<&str> = text.lines().collect();
    ws.references
        .iter()
        .map(|r| {
            assert_eq!(r.file, "a.c4");
            let line: Vec<char> = lines[r.line as usize - 1].chars().collect();
            let written: String = line[r.col as usize - 1..(r.col + r.len) as usize - 1].iter().collect();
            let meaning = match &r.to {
                Target::Element(i) => ws.model.elements[*i].fqn.clone(),
                Target::Kind(k) => format!("kind {k}"),
                Target::Node(i) => format!("node {}", ws.model.deployment.elements[*i].fqn),
                Target::NodeKind(k) => format!("node kind {k}"),
            };
            (r.line, r.col, written, meaning)
        })
        .collect()
}

#[test]
fn every_name_is_noted_with_what_it_means() {
    let found = references(TEXT);
    let found: Vec<_> = found.iter().map(|(l, c, w, m)| (*l, *c, w.as_str(), m.as_str())).collect();
    assert_eq!(
        found,
        [
            (2, 11, "system", "kind system"),
            (3, 11, "service", "kind service"),
            (6, 3, "shop", "shop"),
            (6, 10, "system", "kind system"),
            (7, 5, "api", "shop.api"),
            (7, 11, "service", "kind service"),
            (8, 5, "web", "shop.web"),
            (8, 11, "service", "kind service"),
            // Written inside shop, so shop's api.
            (9, 10, "api", "shop.api"),
            (12, 3, "bank", "bank"),
            (12, 10, "system", "kind system"),
            // Each part of a dotted name, what it is on the way down.
            (13, 3, "shop", "shop"),
            (13, 8, "api", "shop.api"),
            (13, 15, "bank", "bank"),
            (16, 11, "shop", "shop"),
            // In a view of shop, names are looked for inside it first.
            (17, 13, "api", "shop.api"),
            (17, 18, "shop", "shop"),
            (17, 23, "web", "shop.web"),
            (21, 11, "bank", "bank"),
        ]
    );
}

#[test]
fn what_cannot_be_resolved_is_not_noted() {
    let text = "specification { element system }\nmodel {\n  a = box\n  b = system\n  b -> nowhere\n}\n";
    let found: Vec<_> = references(text).into_iter().map(|(_, _, w, _)| w).collect();
    // `box` is no kind, `nowhere` no element; `a` was still defined.
    assert_eq!(found, ["system", "a", "b", "system", "b"]);
}

#[test]
fn a_name_checked_for_many_views_is_noted_once() {
    let text = "specification { element system }
model { a = system }
views {
  style a { color red }
  view one { include * }
  view two { include * }
}
";
    let ws = load(&[Source { name: "a.c4".into(), text: text.into() }]);
    assert_eq!(ws.references.iter().filter(|r| r.line == 4).count(), 1);
}

#[test]
fn an_element_and_a_kind_know_where_their_names_are() {
    let ws = load(&[Source { name: "a.c4".into(), text: TEXT.into() }]);
    let api = ws.model.element("shop.api").unwrap();
    assert_eq!((api.origin.line, api.origin.col), (7, 5));
    let service = &ws.model.kinds["service"];
    assert_eq!((service.origin.file.as_str(), service.origin.line, service.origin.col), ("a.c4", 3, 11));
}

#[test]
fn text_over_several_lines_loses_its_indentation() {
    let ws = load(&[Source {
        name: "t.c4".into(),
        text: "specification { element box }
                model {
                    a = box '  A  ' {
                        description '
                            First line
                              and the second

                            after a gap
                        '
                    }
                    b = box ''
                }"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty());
    let a = ws.model.element("a").unwrap();
    assert_eq!(a.title, "A");
    assert_eq!(a.description, "First line\nand the second\n\nafter a gap");
    assert_eq!(ws.model.element("b").unwrap().title, "b", "an empty title is no title");
}

#[test]
fn files_may_repeat_a_specification_but_not_contradict_it() {
    let file = |name: &str, text: &str| Source { name: name.into(), text: text.into() };
    let spec = "specification { element box { style { color green } } relationship async { line dotted } }";
    let ws = load(&[
        file("one/a.c4", &format!("{spec} model {{ a = box }}")),
        file("two/b.c4", &format!("{spec} model {{ b = box; b -[async]-> a }}")),
        file("three/c.c4", "specification { element box { style { color red } } }"),
    ]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| d.to_string()).collect();
    assert_eq!(
        messages,
        ["three/c.c4:1:25: error: The element kind 'box' is specified twice, and differently."]
    );
    assert_eq!(ws.model.relations.len(), 1);
    // Each remembers the file it was written in.
    assert_eq!(ws.model.element("b").unwrap().origin.to_string(), "two/b.c4:1");
    assert_eq!(ws.model.relations[0].origin.file, "two/b.c4");
}

#[test]
fn mistakes_are_explained() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element box { style { shape circle; color pink } } }
model {
  a = box
  a = box
  b = widget
  a -> a
}
views { view v of missing { include * } }"
            .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(messages.len(), 6, "{messages:#?}");
    assert!(messages[0].starts_with("1:Unknown shape 'circle'"));
    assert!(messages[1].starts_with("1:Unknown color 'pink'"));
    assert_eq!(messages[2], "4:There is already an element 'a'.");
    assert_eq!(messages[3], "5:Unknown element kind 'widget'. The kinds specified are: box.");
    assert_eq!(messages[4], "6:A relationship needs two different elements.");
    assert_eq!(messages[5], "8:There is no element 'missing'.");
}

/// What LikeC4 reads and this does not draw is said, never dropped
/// quietly, and none of it stops the model.
#[test]
fn what_is_not_supported_is_a_warning() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element box { style { icon tech:rust } } }
likec4lib { icons { tech:rust } }
model {
  a = box { icon aws:lambda; style { iconColor red } }
  b = box { style { sizing fixed; icon @/b.svg } }
  c = box { icon ./c.bmp }
  a -> b
}
views {
  /** @likec4-generated(v1) abc */
  view v { include *
    autoLayout LeftRight 120 110 ortho }
}"
        .into(),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert!(ws.diagnostics.iter().all(|d| d.severity == Severity::Warning), "{messages:#?}");
    assert_eq!(
        messages,
        [
            "1:No local SVG for 'tech:rust'. Supply './icons/tech/rust.svg' beside this source.",
            "4:No local SVG for 'aws:lambda'. Supply './icons/aws/lambda.svg' beside this source.",
            "5:Unknown image alias '@'. Define it in imageAliases in the project configuration.",
            "6:An icon from a file like './c.bmp' is not supported yet; use an SVG, PNG, JPEG, GIF or WebP file, or a data:image URL.",
            "10:Manual layout is not supported yet; this view is laid out automatically.",
        ]
    );
    assert_eq!((ws.model.elements.len(), ws.model.relations.len(), ws.model.views.len()), (3, 1, 2));
}

#[test]
fn an_icon_is_an_image_that_is_not_text() {
    let model = Source {
        name: "shop/m.c4".into(),
        text: "specification { element box }
model {
  a = box { icon ./logo.png }
  b = box { icon ./photo.JPG }
}"
        .into(),
    };
    let ws = load(std::slice::from_ref(&model));
    assert_eq!(ws.wanted, ["shop/logo.png", "shop/photo.JPG"]);
    assert_eq!(ws.diagnostics.len(), 2);

    // Whoever reads files gives an image's bytes in base64.
    let png = Source::from_bytes("shop/logo.png", &[0x89, b'P', b'N', b'G']).unwrap();
    assert_eq!(png.text, "iVBORw==");
    assert_eq!(Source::from_bytes("a.c4", b"model {}").unwrap().text, "model {}");
    assert!(Source::from_bytes("a.c4", &[0xff]).is_none());
    let ws = load(&[model, png, Source::from_bytes("shop/photo.JPG", b"jpg").unwrap()]);
    assert!(ws.wanted.is_empty() && ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let icon = |name: &str| ws.model.element(name).unwrap().style.icon.clone();
    assert_eq!(icon("a").as_deref(), Some("data:image/png;base64,iVBORw=="));
    assert_eq!(icon("b").as_deref(), Some("data:image/jpeg;base64,anBn"));
}

#[test]
fn a_description_can_be_kept_in_a_file() {
    let model = Source {
        name: "arch/m.c4".into(),
        text: "specification { element box }
model {
  a = box { descriptionFile ./docs/a.md }
  b = box { descriptionFile ../shared.txt; description 'Said here' }
  c = box { descriptionFile ./c.docx }
  d = box { style { border none } }
}"
        .into(),
    };
    let ws = load(std::slice::from_ref(&model));
    assert_eq!(ws.wanted, ["arch/docs/a.md"]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect();
    assert_eq!(
        messages,
        [
            "3:There is no file 'arch/docs/a.md' for this description: check the path, or write the text as its description.",
            "5:A description from a file like './c.docx' is not supported yet; use a .md or .txt file.",
        ]
    );
    // With the file, it is one more source, and not read as a model.
    let text = Source { name: "arch/docs/a.md".into(), text: "\n  # A\n\n  Does **things**.\n".into() };
    let ws = load(&[model, text]);
    assert_eq!(ws.diagnostics.len(), 1, "{:?}", ws.diagnostics);
    assert!(ws.wanted.is_empty());
    assert_eq!(ws.model.elements.len(), 4);
    assert_eq!(ws.model.element("a").unwrap().description, "# A\n\nDoes **things**.");
    // Written out, it is what is written.
    assert_eq!(ws.model.element("b").unwrap().description, "Said here");
    assert_eq!(ws.model.element("d").unwrap().style.border, crate::Line::None);
}

#[test]
fn three_quotes_and_a_file_are_markdown_and_one_quote_is_not() {
    let model = Source {
        name: "m.c4".into(),
        text: "specification { element box }
model {
  a = box 'A' {
    summary '''
      Seen on the *box*, by [[b]]
    '''
    description '''
      # A

      - one
        - inside
      - two, see [[view:index|the view]]
    '''
  }
  b = box 'Bee' '**as written**' { descriptionFile ./b.md }
  c = box { descriptionFile ./c.txt }
  d = box { description \"\"\"_d_\"\"\" }
  a -> b 'uses' '''`fast`'''
}
views {
  view index {
    description '''Everything, *once*'''
    include *
  }
  dynamic view steps {
    a -> b { notes '''**Carefully**''' }
  }
}"
        .into(),
    };
    let file = |name: &str| Source { name: name.into(), text: "*from a file*".into() };
    let ws = load(&[model, file("b.md"), file("c.txt")]);
    assert_eq!(ws.diagnostics, []);
    let element = |name: &str| ws.model.element(name).unwrap();
    // Markdown keeps how far in each line is, less what all of them are.
    let a = element("a");
    assert_eq!(a.description, "# A\n\n- one\n  - inside\n- two, see [[view:index|the view]]");
    assert!(a.description.is_markdown() && a.summary.is_markdown());
    assert_eq!(ws.model.words(&a.description), "A\n• one\n  • inside\n• two, see the view");
    assert_eq!(element("b").description, "*from a file*");
    assert!(element("b").description.is_markdown());
    // One quote says what it says, and so does a `.txt`.
    assert_eq!(
        (element("b").summary.as_str(), element("b").summary.is_markdown()),
        ("**as written**", false)
    );
    assert_eq!(
        (element("c").description.as_str(), element("c").description.is_markdown()),
        ("*from a file*", false)
    );
    assert!(element("d").description.is_markdown());
    assert!(ws.model.relations[0].description.is_markdown());
    // A box, a view and a tooltip say it in words alone.
    let view = ws.model.compute_view("index").unwrap();
    assert_eq!(view.description, "Everything, once");
    assert_eq!(view.nodes[0].description, "Seen on the box, by Bee");
    assert_eq!(view.nodes[1].description, "**as written**");
    let steps = ws.model.compute_view("steps").unwrap();
    assert!(steps.edges[0].notes.is_markdown());
    // What a name in a text names.
    assert!(matches!(ws.model.linked("b"), Some(crate::Linked::Element(e)) if e.title == "Bee"));
    assert!(matches!(ws.model.linked("view:index"), Some(crate::Linked::View(v)) if v.id == "index"));
    assert!(ws.model.linked("view:gone").is_none() && ws.model.linked("x:b").is_none());
}

#[test]
fn a_condition_that_cannot_be_read_says_how_to_write_it() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: format!(
            "{FLEET}
views {{
  view a {{ include * where source.kind is service }}
  view b {{ include * where name is api }}
  view c {{ include * where kind service }}
  view d {{ include * where (kind is service }}
}}"
        ),
    }]);
    let messages: Vec<_> = ws.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "'source.' and 'target.' ask about a relationship's ends: use them after a relationship, like '-> a where source.kind is x'.",
            "Expected 'kind', 'tag' or 'metadata' in a 'where' condition, found 'name'.",
            "Expected 'is' or 'is not', found 'service'.",
            "Expected ')', found '}'.",
        ]
    );
}

#[test]
fn a_local_name_cannot_satisfy_a_missing_project_import() {
    let ws = load(&[Source {
        name: "mine.c4".into(),
        text: "import { api, ghost } from 'fleet'
specification { element service } model { api = service }"
            .into(),
    }]);
    assert_eq!(said(&ws), ["1:There is no project 'fleet'. Include its directory in the inputs."]);
    assert_eq!(ws.diagnostics[0].col, 28);
}

// ------------------------------------------------------- deployment --

#[test]
fn a_deployment_is_a_tree_of_its_own() {
    let ws = deployed();
    let model = &ws.model;
    // The elements are as they were: nothing deployed is among them.
    assert_eq!((model.elements.len(), model.relations.len()), (6, 4));
    let names: Vec<&str> = model.deployment.elements.iter().map(|e| e.fqn.as_str()).collect();
    assert_eq!(
        names,
        [
            "prod",
            "prod.eu",
            "prod.eu.zone1",
            "prod.eu.zone1.ui",
            "prod.eu.zone1.api",
            "prod.eu.zone2",
            "prod.eu.zone2.ui",
            "prod.eu.zone2.api",
            "prod.eu.db",
            "prod.backup",
            "prod.backup.db",
        ]
    );
    let node = |fqn: &str| model.deployment.element(fqn).expect(fqn);
    let prod = node("prod");
    assert_eq!(
        (prod.kind.as_str(), prod.title.as_str(), prod.instance_of),
        ("environment", "Production", None)
    );
    assert_eq!(node("prod.backup").technology, "VMware");
    assert_eq!(node("prod.eu").style.color, "green");
    // An instance is what its element is...
    let ui = node("prod.eu.zone1.ui");
    assert_eq!(ui.instance_of, model.index_of("cloud.ui"));
    assert_eq!((ui.kind.as_str(), ui.title.as_str(), ui.technology.as_str()), ("component", "UI", "React"));
    assert_eq!(ui.summary_or_description(), "What is seen");
    assert_eq!(ui.tags, ["next"]);
    // ...except where it says otherwise: tags are both, metadata its own.
    assert_eq!(node("prod.eu.zone2.ui").tags, ["next", "live"]);
    let api = node("prod.eu.zone2.api");
    assert_eq!((api.title.as_str(), api.technology.as_str()), ("API, again", "Rust"));
    assert_eq!(api.style.color, "red");
    assert_eq!(api.metadata, [("owner".to_string(), "edge".to_string())]);
    assert_eq!(node("prod.eu.zone1.api").metadata, [("owner".to_string(), "core".to_string())]);
}

#[test]
fn instances_are_related_as_their_elements_are() {
    let ws = deployed();
    let tree = &ws.model.deployment;
    let said: Vec<String> = tree
        .relations
        .iter()
        .map(|r| format!("{} -> {} {}", tree.elements[r.source].fqn, tree.elements[r.target].fqn, r.title))
        .collect();
    assert_eq!(
        said,
        [
            // Written in the deployment, of its kind.
            "prod.eu.db -> prod.backup.db replicates",
            // Each UI calls the API beside it, not the one in the other zone.
            "prod.eu.zone1.ui -> prod.eu.zone1.api calls",
            "prod.eu.zone2.ui -> prod.eu.zone2.api calls",
            // Both read the database in their region, not the standby;
            // nothing reaches that but what the deployment says.
            "prod.eu.zone1.api -> prod.eu.db reads",
            "prod.eu.zone2.api -> prod.eu.db reads",
            // What is inside an element comes with its instance.
            "prod.eu.zone1.api -> prod.eu.db appends to",
            "prod.eu.zone2.api -> prod.eu.db appends to",
        ]
    );
    assert_eq!(tree.relations[0].style.line, crate::Line::Dotted);
    // Nobody deployed the customer: nothing comes from it.
}

/// Every message of a workspace, after its line.
fn said(ws: &Workspace) -> Vec<String> {
    ws.diagnostics.iter().map(|d| format!("{}:{}", d.line, d.message)).collect()
}

#[test]
fn a_kind_gives_every_one_of_its_kind_its_technology_links_and_metadata() {
    let ws = load(&[
        Source {
            name: "m.c4".into(),
            text: "specification {
  element system {
    title 'A system'
    descriptionFile ./kind.md
    technology 'Rust'
    link https://example.com/systems 'All systems'
    metadata { owner 'platform'; tier 'b' }
  }
  relationship calls {
    descriptionFile ./calls.txt
    link https://example.com/calls
  }
}
model {
  a = system 'A' { description 'Its own' }
  b = system {
    link https://example.com/b
    metadata { tier 'a' }
  }
  a -[calls]-> b
  a -> b 'also' { descriptionFile ./also.md }
}"
            .into(),
        },
        Source { name: "kind.md".into(), text: "A *system*.".into() },
        Source { name: "calls.txt".into(), text: "Calls *it*.".into() },
        Source { name: "also.md".into(), text: "Also **this**.".into() },
    ]);
    assert!(ws.diagnostics.is_empty(), "{:#?}", said(&ws));
    let (a, b) = (ws.model.element("a").unwrap(), ws.model.element("b").unwrap());
    assert_eq!((a.title.as_str(), a.description.as_str()), ("A", "Its own"));
    assert_eq!(
        (b.title.as_str(), b.description.as_str(), b.technology.as_str()),
        ("A system", "A *system*.", "Rust")
    );
    assert!(b.description.is_markdown());
    // Links are both, the kind's first; a key of metadata its own replaces the kind's.
    let urls: Vec<&str> = b.links.iter().map(|(url, _)| url.as_str()).collect();
    assert_eq!(urls, ["https://example.com/systems", "https://example.com/b"]);
    let pairs = |m: &[(String, String)]| m.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>();
    assert_eq!(pairs(&b.metadata), ["owner=platform", "tier=a"]);
    assert_eq!(pairs(&a.metadata), ["owner=platform", "tier=b"]);
    let rels = &ws.model.relations;
    assert_eq!(rels[0].description.as_str(), "Calls *it*.");
    assert!(!rels[0].description.is_markdown());
    assert_eq!(rels[0].links, [("https://example.com/calls".to_string(), String::new())]);
    assert_eq!(rels[1].description.as_str(), "Also **this**.");
}

#[test]
fn an_extend_sets_only_what_is_missing_and_never_the_title() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element box; tag audited }
model {
  a = box 'A' { description 'Said here' }
  b = box
  a -> b 'calls'
  extend a {
    description 'Said again'
    technology 'Rust'
    title 'Another'
  }
  extend b { summary 'Small' }
  extend a -> b 'calls' { technology 'HTTP' }
  extend a -> b { title 'calls'; #audited }
  extend a -> b 'calls' 'More' 'gRPC'
}"
        .into(),
    }]);
    assert_eq!(
        said(&ws),
        [
            "7:The element already has a description: an extend can set it only when it is missing. Change it where it is written.",
            "9:An extend cannot set the title: write it where the element is.",
            "13:An extend cannot set the title: the title after its target says which relationship is meant. Nothing in this extend is applied.",
            // Strings after the title are not what LikeC4 reads.
            "14:An extend names a relationship by its title alone: give its description in '{ }', as in extend a -> b 'title' { description '...' }.",
            "14:An extend names a relationship by its title alone: give its technology in '{ }', as in extend a -> b 'title' { technology '...' }.",
        ]
    );
    let a = ws.model.element("a").unwrap();
    assert_eq!((a.title.as_str(), a.description.as_str(), a.technology.as_str()), ("A", "Said here", "Rust"));
    assert_eq!(ws.model.element("b").unwrap().summary.as_str(), "Small");
    let rel = &ws.model.relations[0];
    assert_eq!(
        (rel.title.as_str(), rel.technology.as_str(), rel.description.as_str()),
        ("calls", "HTTP", "")
    );
    // The extend with a title in it changed nothing.
    assert!(rel.tags.is_empty());
}

#[test]
fn what_likec4_reads_is_read() {
    let ws = load(&[
        Source {
            name: "m.c4".into(),
            text: "specification {
  element box
  relationship async
  deploymentNode vm
}
model {
  a = box 'A' 'What it does' 'Rust' 'tag1,tag2'
  b = box
  a .async b
}
deployment {
  vm one { instanceOf a }
}
views {
  view v {
    descriptionFile ./v.md
    include a with { notes 'Read, and not drawn' }
    include b
    autoLayout LeftRight 120 80 40 spline
  }
  dynamic view d {
    a .async b 'asks' .async a
  }
  deployment view p {
    group { textSize lg; include one.* }
  }
}"
            .into(),
        },
        Source { name: "v.md".into(), text: "The *view*.".into() },
    ]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let a = ws.model.element("a").unwrap();
    assert_eq!((a.summary.as_str(), a.technology.as_str()), ("What it does", "Rust"));
    let v = ws.model.views.iter().find(|v| v.id == "v").unwrap();
    assert_eq!(v.description.as_str(), "The *view*.");
    let d = ws.model.compute_view("d").unwrap();
    let steps: Vec<&str> = d.edges.iter().map(|e| e.step.as_str()).collect();
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert_eq!(ws.model.compute_view("v").unwrap().direction, crate::ast::Direction::LeftRight);
}

#[test]
fn a_tag_can_be_given_a_color() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
  color brand #6d28d9
  tag named { color red }
  tag custom { color: brand }
  tag written { color #f00 }
  tag rgb { color rgb(0, 128, 255) }
  tag plain
  tag wrong { color nope }
  tag what { shape person }
}"
        .into(),
    }]);
    let colors: Vec<String> = ws.model.tag_colors.iter().map(|(t, c)| format!("{t}={c}")).collect();
    assert_eq!(colors, ["custom=brand", "named=red", "rgb=#0080ff", "written=#ff0000"]);
    let messages = said(&ws);
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert!(messages[0].starts_with("8:Unknown color 'nope'."), "{messages:#?}");
    assert_eq!(messages[1], "9:A tag is given only a color, as in tag what { color red }: found 'shape'.");
}

#[test]
fn what_a_kind_says_is_not_said_by_its_own_and_an_extend_changes_all_or_nothing() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
  element service { technology 'Rust' }
  relationship calls { technology 'HTTP' }
}
model {
  a = service 'A' '' 'Rust'
  b = service 'B'
  a -> b 'reads'
  a -> b 'writes' '' 'AMQP'
  a -[calls]-> b
  extend a { technology 'Go' }
  extend b { technology 'Go' }
  extend b { technology 'Java' }
  extend a -> b { technology 'gRPC' }
  extend a -[calls]-> b { technology 'gRPC' }
}"
        .into(),
    }]);
    let already = |line: u32, what: &str| {
        format!(
            "{line}:The {what} already has a technology: an extend can set it only when it is missing. Change it where it is written."
        )
    };
    assert_eq!(
        said(&ws),
        [
            // It says Rust itself, as its kind does.
            already(11, "element"),
            // Another extend said it first.
            already(13, "element"),
            // One of the two says it: neither is changed.
            already(14, "relationship"),
        ]
    );
    let tech = |fqn: &str| ws.model.element(fqn).unwrap().technology.clone();
    assert_eq!((tech("a"), tech("b")), ("Rust".to_string(), "Go".to_string()));
    let techs: Vec<&str> = ws.model.relations.iter().map(|r| r.technology.as_str()).collect();
    // What a kind gives is not said by the relationship: an extend may change it.
    assert_eq!(techs, ["", "AMQP", "gRPC"]);
}

#[test]
fn a_color_named_like_rgb_is_a_name() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
  color rgbGreen #00ff00
  tag ok { color rgbGreen }
}"
        .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:#?}", said(&ws));
    assert_eq!(ws.model.tag_colors["ok"], "rgbGreen");
}

#[test]
fn what_the_review_found_read_or_said() {
    let ws = load(&[
        Source {
            name: "m.c4".into(),
            text: "specification {
  element box { descriptionFile ./kind.md }
  relationship async { metadata { protocol 'kafka'; retries '3' } }
  deploymentNode vm
}
model {
  a = box
  b = box
  c = box
  a -[async]-> b { metadata { retries '5' } }
  extend a { descriptionFile ./a.md }
  extend b { description 'Said'; descriptionFile ./a.md }
}
deployment {
  vm one { instanceOf a; instanceOf b }
}
views {
  deployment view d {
    include one.*
    rank same { c }
  }
}"
            .into(),
        },
        Source { name: "a.md".into(), text: "From *a file*.".into() },
        Source { name: "kind.md".into(), text: "From the kind.".into() },
    ]);
    assert_eq!(
        said(&ws),
        [
            "12:The element already has a description: an extend can set it only when it is missing. Change it where it is written.",
            "20:'c' has no instance of its own: in a deployment view, 'rank' puts an element's instances in a row. Name the instances to put in it, or deploy it with 'instanceOf'.",
        ]
    );
    assert_eq!(ws.model.element("c").unwrap().description, "From the kind.");
    assert!(ws.wanted.is_empty(), "{:?}", ws.wanted);
    assert_eq!(ws.model.element("a").unwrap().description.as_str(), "From *a file*.");
    assert_eq!(ws.model.element("b").unwrap().description.as_str(), "Said");
    let pairs: Vec<String> = ws.model.relations[0].metadata.iter().map(|(k, v)| format!("{k}={v}")).collect();
    assert_eq!(pairs, ["protocol=kafka", "retries=5"]);
}

#[test]
fn an_extend_may_come_before_what_it_extends_in_the_files_read() {
    let ws = load(&[
        Source {
            name: "a.c4".into(),
            text: "model {
  extend x {
    description 'From a'
    metadata { owner 'team-a' }
    y = service
  }
  extend x.y { technology 'Go' }
  extend x -> z 'calls' { descriptionFile ./calls.md }
}
deployment {
  extend prod.one { description 'Again' }
}"
            .into(),
        },
        Source {
            name: "b.c4".into(),
            text: "specification {
  element service { metadata { owner 'platform'; tier 'b' } }
  deploymentNode vm
}
model {
  x = service 'X'
  z = service 'Z'
  x -> z 'calls'
}
deployment {
  vm prod { one = instanceOf x 'One' 'Its own' }
}"
            .into(),
        },
        Source { name: "calls.md".into(), text: "Calls *it*.".into() },
    ]);
    assert_eq!(
        said(&ws),
        [
            "11:The deployed instance already has a description: an extend can set it only when it is missing. Change it where it is written."
        ]
    );
    let x = ws.model.element("x").unwrap();
    assert_eq!(x.description.as_str(), "From a");
    // A key an extend gives is instead of its kind's.
    let pairs: Vec<String> = x.metadata.iter().map(|(k, v)| format!("{k}={v}")).collect();
    assert_eq!(pairs, ["tier=b", "owner=team-a"]);
    // What an extend adds inside can be extended too.
    assert_eq!(ws.model.element("x.y").unwrap().technology, "Go");
    assert_eq!(ws.model.relations[0].description.as_str(), "Calls *it*.");
}

#[test]
fn kinds_agree_on_what_they_give_and_an_instance_is_extended_as_written() {
    let ws = load(&[
        Source {
            name: "a.c4".into(),
            text: "specification {
  element service {
    description 'A service, as one repository puts it'
    metadata { tier 'gold' }
  }
  deploymentNode vm
}
model {
  api = service 'API' { summary 'From the element'; description 'The element' }
}
deployment {
  vm prod { api = instanceOf api }
  extend prod.api {
    description 'From the extend'
    metadata { tier 'silver' }
  }
}"
            .into(),
        },
        Source {
            name: "b.c4".into(),
            text: "specification {
  element service { description 'A service, as one repository puts it'; metadata { tier 'gold' } }
}"
            .into(),
        },
    ]);
    assert!(ws.diagnostics.is_empty(), "{:#?}", said(&ws));
    let api = &ws.model.deployment.elements[ws.model.deployment.index_of("prod.api").unwrap()];
    // Said instead of the element's summary too, as an instance's own is.
    assert_eq!((api.description.as_str(), api.summary.as_str()), ("From the extend", ""));
    let pairs: Vec<String> = api.metadata.iter().map(|(k, v)| format!("{k}={v}")).collect();
    assert_eq!(pairs, ["tier=silver"]);
}

#[test]
fn the_fifth_review_rank_duplicates_and_unread_files() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element box; deploymentNode vm }
model {
  api = box
  a = box { x = box }
  a = box { extend x { description 'From a dropped duplicate' } }
}
deployment {
  vm one { instanceOf api }
  vm two { api2 = instanceOf api; i = instanceOf api { descriptionFile ./missing.md } }
  extend two.i { description 'Said by the extend' }
}
views {
  deployment view d {
    include one.*, two.*
    rank same { api }
  }
}"
        .into(),
    }]);
    let messages = said(&ws);
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert!(messages[0].starts_with("5:There is already an element 'a'."), "{messages:#?}");
    assert!(messages[1].starts_with("9:There is no file 'missing.md'"), "{messages:#?}");
    // What is in a duplicate that was dropped is not read.
    assert_eq!(ws.model.element("a.x").unwrap().description.as_str(), "");
    // A file that was not read says nothing: the extend's description is the one.
    let tree = &ws.model.deployment;
    assert_eq!(tree.elements[tree.index_of("two.i").unwrap()].description.as_str(), "Said by the extend");
    // `api` is the element, every instance of it: the unnamed one is
    // called that too, and is not all it means.
    let view = ws.model.compute_view("d").unwrap();
    assert_eq!(view.ranks[0].nodes, ["one.api", "two.api2", "two.i"]);
}

#[test]
fn an_instance_adds_to_its_metadata_and_a_dropped_duplicate_relates_nothing() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { element system { metadata { owner 'platform' } }; deploymentNode vm }
model {
  a = system
  b = system
  a = system { -> b 'from the duplicate' }
}
deployment {
  vm n { instanceOf a { metadata { region 'eu' } } }
}"
        .into(),
    }]);
    let messages = said(&ws);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(messages[0].starts_with("5:There is already an element 'a'."), "{messages:#?}");
    // What is inside the duplicate is dropped with it.
    assert!(ws.model.relations.is_empty());
    let tree = &ws.model.deployment;
    let instance = &tree.elements[tree.index_of("n.a").unwrap()];
    let pairs: Vec<String> = instance.metadata.iter().map(|(k, v)| format!("{k}={v}")).collect();
    assert_eq!(pairs, ["owner=platform", "region=eu"]);
}

#[test]
fn a_view_is_listed_in_the_folders_its_block_and_title_name() {
    let text = r"specification { element box }
model { a = box 'A' }
views ' Payments /  Cards ' {
  view one { title 'Checkout'; include * }
  view two { title 'Refunds / Partial
    and whole'; include * }
  view of a { include * }
}
views {
  view three { title 'Read \/ Write / Both'; include * }
  view four { title ' / '; include * }
  view five { title '''Markdown \/ stays'''; include * }
}";
    let ws = load(&[Source { name: "a.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let views: Vec<_> =
        ws.model.views.iter().map(|v| (v.id.as_str(), v.folder.clone(), v.title.as_str())).collect();
    let folder = |parts: &[&str]| parts.iter().map(|p| p.to_string()).collect::<Vec<_>>();
    assert_eq!(
        views,
        [
            ("index", folder(&[]), "Landscape view"),
            ("one", folder(&["Payments", "Cards"]), "Checkout"),
            ("two", folder(&["Payments", "Cards", "Refunds"]), "Partial and whole"),
            // The anonymous view keeps its scope title and block folder.
            ("view_1b0mjuo", folder(&["Payments", "Cards"]), "A"),
            ("three", folder(&["Read / Write"]), "Both"),
            // A title of nothing but slashes names nothing.
            ("four", folder(&[]), "four"),
            // In three quotes, as in LikeC4, `\/` is read as `/`: a slash
            // between folders.
            ("five", folder(&["Markdown"]), "stays"),
        ]
    );
    let paths: Vec<_> = ws.model.views.iter().map(View::path).collect();
    assert_eq!(paths[2], "Payments / Cards / Refunds / Partial and whole");
    assert_eq!(paths[4], r"Read \/ Write / Both");
}

#[test]
fn a_slash_in_a_name_survives_other_escapes_lines_and_kinds_of_view() {
    // Escapes beside a `\/`, a title over two lines, spaces inside a name,
    // and the titles of a dynamic and a deployment view.
    let text = r"specification { element box; deploymentNode node }
model { a = box; b = box }
deployment { n = node { instanceOf a } }
views {
  dynamic view flow { title 'Say \'hi\' \/ bye\t/ Area  2'; a -> b }
  deployment view prod { title 'Ops
    \/ live / Prod'; include * }
  view plain { title 'No / slash \n here'; include * }
}";
    let ws = load(&[Source { name: "a.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let views: Vec<_> = ws.model.views.iter().map(|v| (v.folder.clone(), v.title.as_str())).collect();
    assert_eq!(
        views,
        [
            (vec![], "Landscape view"),
            (vec!["Say 'hi' / bye".to_string()], "Area  2"),
            (vec!["Ops / live".to_string()], "Prod"),
            (vec!["No".to_string()], "slash here"),
        ]
    );
}

#[test]
fn a_view_that_extends_another_and_is_not_titled_is_called_what_it_is() {
    let text = r"specification { element box }
model { a = box 'A' }
views {
  view base { title 'Payments / Base'; include * }
  view child extends base { }
  view grandchild extends child { }
  view titled extends base { title 'Own' }
  view of_a of a { include * }
  view of_child extends of_a { }
}
views 'Elsewhere' {
  view foldered extends base { }
}";
    let ws = load(&[Source { name: "a.c4".into(), text: text.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let paths: Vec<_> = ws.model.views.iter().map(|v| (v.id.as_str(), v.path())).collect();
    let paths: Vec<_> = paths.iter().map(|(id, path)| (*id, path.as_str())).collect();
    assert_eq!(
        paths,
        [
            ("index", "Landscape view"),
            ("base", "Payments / Base"),
            ("child", "Payments / Base"),
            ("grandchild", "Payments / Base"),
            ("titled", "Own"),
            ("of_a", "A"),
            ("of_child", "A"),
            // In a folder of its own, it is named there, as LikeC4 has it.
            ("foldered", "Elsewhere / foldered"),
        ]
    );
}

#[test]
fn named_icons_request_only_local_assets_and_reuse_the_svg_loader() {
    let model = Source {
        name: "shop/m.c4".into(),
        text: "specification { element box }
model {
    a = box { icon bootstrap:db-2 }
    b = box { icon bootstrap:db-2 }
    c = box { icon ./icons/bootstrap/db-2.svg }
}"
        .into(),
    };
    let ws = load(std::slice::from_ref(&model));
    assert_eq!(ws.wanted, ["shop/icons/bootstrap/db-2.svg"]);
    assert_eq!(ws.errors().count(), 1); // Only the explicit path is required.
    let image = Source::from_bytes(&ws.wanted[0], b"<svg/>").unwrap();
    let ws = load(&[model, image]);
    assert!(ws.wanted.is_empty() && ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    for name in ["a", "b", "c"] {
        assert_eq!(
            ws.model.element(name).unwrap().style.icon.as_deref(),
            Some("data:image/svg+xml;base64,PHN2Zy8+")
        );
    }
}

#[test]
fn malformed_icon_names_never_request_files() {
    for value in ["tech:../db", "..:db", "a:b:c", ":db", "a:", "a:b/c", r"a:b\\c"] {
        let ws = load(&[Source {
            name: "m.c4".into(),
            text: format!("specification {{ element box }} model {{ a = box {{ icon '{value}' }} }}"),
        }]);
        assert!(ws.wanted.is_empty() && !ws.diagnostics.is_empty(), "{value}");
    }
}

#[test]
fn elements_and_deployment_nodes_inherit_each_word_separately() {
    let ws = load(&[Source {
        name: "defaults.c4".into(),
        text: "specification {
            element app { title 'Service' summary '''**Brief**''' description 'Full text' }
            deploymentNode vm { title 'Server' summary 'Host' description 'Virtual machine' }
        }
        model { a = app; b = app 'Custom' { description 'Own' }; c = app { summary 'Short' } }
        deployment { vm prod; vm dev 'Local' { description 'Laptop' } }
        views { view index { include * } }"
            .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let a = ws.model.element("a").unwrap();
    assert_eq!((a.title.as_str(), a.description.as_str()), ("Service", "Full text"));
    assert!(a.summary.is_markdown());
    let b = ws.model.element("b").unwrap();
    assert_eq!((b.title.as_str(), b.description.as_str()), ("Custom", "Own"));
    let view = ws.model.compute_view("index").unwrap();
    assert_eq!(
        view.nodes.iter().map(|n| n.description.as_str()).collect::<Vec<_>>(),
        ["Brief", "Brief", "Short"]
    );
    let prod = ws.model.deployment.element("prod").unwrap();
    assert_eq!(
        (prod.title.as_str(), prod.summary.as_str(), prod.description.as_str()),
        ("Server", "Host", "Virtual machine")
    );
    let dev = ws.model.deployment.element("dev").unwrap();
    assert_eq!((dev.title.as_str(), dev.description.as_str()), ("Local", "Laptop"));
}

#[test]
fn different_default_descriptions_conflict_across_specifications() {
    let ws = load(&["one", "two"].map(|name| Source {
        name: format!("{name}.c4"),
        text: format!("specification {{ element box {{ description '{name}' }} }}"),
    }));
    assert_eq!(said(&ws), ["1:The element kind 'box' is specified twice, and differently."]);
}

#[test]
fn positional_text_sets_the_summary_and_leaves_the_description_independent() {
    let ws = load(&[Source {
        name: "summary.c4".into(),
        text: "specification {
            element service { summary 'Kind summary' description 'Kind description' }
            deploymentNode vm { summary 'Host summary' description 'Host description' }
        }
        model {
            pos = service 'Pos' 'Positional text'
            body = service 'Body' { description 'Body description' }
            service both 'Both' '''**Short**''' { summary 'Other' description 'Long' }
            empty = service 'Empty' '' 'Rust'
            ext = service 'Ext' 'Brief'
            extend ext { description 'Extended' }
        }
        deployment { vm prod 'Production' 'Live' }
        views { view index { include * } }"
            .into(),
    }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view("index").unwrap();
    let boxes: Vec<_> = view.nodes.iter().map(|n| n.description.as_str()).collect();
    assert_eq!(boxes, ["Positional text", "Kind summary", "Short", "Kind summary", "Brief"]);
    let element = |id| ws.model.element(id).unwrap();
    assert_eq!(element("pos").description, "Kind description");
    assert_eq!(element("body").description, "Body description");
    assert_eq!(element("both").description, "Long");
    assert_eq!(element("empty").technology, "Rust");
    assert_eq!(element("ext").description, "Extended");
    let prod = ws.model.deployment.element("prod").unwrap();
    assert_eq!(prod.summary, "Live");
    assert_eq!(prod.description, "Host description");
}

#[test]
fn imports_without_braces_check_each_name_and_keep_following_blocks() {
    let ws = load(&[
        Source {
            name: "imports.c4".into(),
            text: "import api, ghost from 'fleet';
            import db from 'data'
            specification { element service }
            model { local = service }"
                .into(),
        },
        Source { name: "fleet/.likec4rc".into(), text: r#"{"name":"fleet"}"#.into() },
        Source {
            name: "fleet/main.c4".into(),
            text: "specification { element box } model { api = box }".into(),
        },
        Source { name: "data/.likec4rc".into(), text: r#"{"name":"data"}"#.into() },
        Source {
            name: "data/main.c4".into(),
            text: "specification { element box } model { db = box }".into(),
        },
    ]);
    assert_eq!(said(&ws), ["1:Project 'fleet' has no top-level element 'ghost'."]);
    assert_eq!(ws.model.elements.len(), 3);
}

#[test]
fn colon_properties_work_on_kinds_elements_relationships_and_views() {
    let ws = load(&[
        Source {
            name: "links.c4".into(),
            text: "specification { element box { link: /kind 'Kind' } }
            model {
                api = box {
                    descriptionFile: ./info.md
                    link: /docs/runbook 'Details'
                    icon: tech:rust
                    link = box
                    icon = box
                }
                db = box
                api -> db { link: https://example.com/db }
            }
            views { view index { routing: spline link: /overview include * } }"
                .into(),
        },
        Source { name: "info.md".into(), text: "An **API**".into() },
        Source { name: "icons/tech/rust.svg".into(), text: "<svg/>".into() },
    ]);
    assert!(ws.diagnostics.is_empty(), "{:?}", said(&ws));
    let api = ws.model.element("api").unwrap();
    assert_eq!(api.description, "An **API**");
    assert!(api.style.icon.is_some());
    assert_eq!(api.links, [("/kind".into(), "Kind".into()), ("/docs/runbook".into(), "Details".into())]);
    assert!(ws.model.element("api.link").is_some() && ws.model.element("api.icon").is_some());
    assert_eq!(ws.model.relations[0].links[0].0, "https://example.com/db");
    assert_eq!(ws.model.views[0].links[0].0, "/overview");
}

#[test]
fn url_templates_keep_their_braces_and_leave_the_block_closer() {
    let ws = load(&[
        Source {
            name: "links.c4".into(),
            text: "specification { element box }
            model {
                svc = box 'Svc' {
                    link https://api.example.com/users/{id} 'Users API'
                    icon ./a.svg}
                other = box 'Other' { link: /users/{id}/orders/{orderId}}
                svc -> other
            }
            views { view index { include * } }"
                .into(),
        },
        Source { name: "a.svg".into(), text: "<svg/>".into() },
    ]);
    assert!(ws.diagnostics.is_empty(), "{:?}", said(&ws));
    let svc = ws.model.element("svc").unwrap();
    assert_eq!(svc.links, [("https://api.example.com/users/{id}".into(), "Users API".into())]);
    assert!(svc.style.icon.is_some());
    assert_eq!(ws.model.element("other").unwrap().links[0].0, "/users/{id}/orders/{orderId}");
    assert_eq!(ws.model.compute_view("index").unwrap().edges.len(), 1);
}

#[test]
fn alpha_is_normalized_for_named_colors_and_tags() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification {
          color brand rgba(18,52,86,0.5)
          color same #12345680
          color solid #FEDCBAFF
          color clear rgba(0,0,0,0)
          tag mixed { color rgba(18,52,86,50%) }
          tag mixed { color #12345680 }
          color bad rgba(0,0,0,1.2)
          tag over { color rgba(0,0,0,101%) }
        }"
        .into(),
    }]);
    assert_eq!(ws.model.colors["brand"], "#12345680");
    assert_eq!(ws.model.colors["brand"], ws.model.colors["same"]);
    assert_eq!(ws.model.colors["solid"], "#fedcba");
    assert_eq!(ws.model.colors["clear"], "#00000000");
    assert_eq!(ws.model.tag_colors["mixed"], "#12345680");
    assert_eq!(ws.diagnostics.len(), 2);
    assert!(ws.diagnostics.iter().all(|d| d.message.contains("alpha from 0 to 1")));
    assert!(!ws.model.colors.contains_key("bad"));
    assert!(!ws.model.tag_colors.contains_key("over"));
}

#[test]
fn icon_color_follows_kind_element_and_view_overrides() {
    let ws = load(&[Source {
        name: "m.c4".into(),
        text: "specification { color ink #12345680 element service { style { iconColor ink } } }
        model { a = service b = service { style { iconColor green } } }
        views {
          view index { include * }
          view override { include a with { iconColor red }; include b; style b { iconColor missing } }
        }"
        .into(),
    }]);
    assert_eq!(ws.diagnostics.len(), 1, "{:?}", ws.diagnostics);
    assert!(ws.diagnostics[0].message.contains("Unknown color 'missing'"));
    let colors = |id| {
        ws.model
            .compute_view(id)
            .unwrap()
            .nodes
            .into_iter()
            .map(|n| n.style.icon_color.unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(colors("index"), ["ink", "green"]);
    assert_eq!(colors("override"), ["red", "green"]);
}

#[test]
fn library_icons_are_project_scoped_and_only_loaded_on_use() {
    let mut sources = vec![
        Source { name: "shop/.likec4rc".into(), text: r#"{"name":"shop"}"#.into() },
        Source {
            name: "shop/app/main.c4".into(),
            text: "specification { element box }
            model { a = box { icon: md:10k-fill } b = box { icon ./icons/md/10k-fill.svg } }"
                .into(),
        },
        Source {
            name: "shop/library.c4".into(),
            text: "likec4lib { icons {
            tech:rust md:10k-fill // a digit can start the name
            aws:bundle azure:db_1
        } }"
            .into(),
        },
        Source {
            name: "shop/app/extra.c4".into(),
            text: "likec4lib { icons { tech:rust gcp:cloud bootstrap:123 } }".into(),
        },
        Source { name: "other/.likec4rc".into(), text: r#"{"name":"other"}"#.into() },
        Source { name: "other/library.c4".into(), text: "likec4lib { icons { tech:other } }".into() },
    ];
    let ws = load(&sources);
    assert_eq!(ws.wanted, ["shop/app/icons/md/10k-fill.svg"]);
    assert!(ws.diagnostics.iter().any(|d| d.message.contains("No local SVG for 'md:10k-fill'")));
    sources.push(Source { name: ws.wanted[0].clone(), text: "<svg/>".into() });
    let ws = load(&sources);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    assert!(ws.wanted.is_empty());
    assert_eq!(
        ws.model.library_icons.iter().map(String::as_str).collect::<Vec<_>>(),
        ["aws:bundle", "azure:db_1", "bootstrap:123", "gcp:cloud", "md:10k-fill", "tech:rust"]
    );
    let icon = |id| ws.model.element(id).unwrap().style.icon.as_deref();
    assert!(icon("a").is_some());
    assert_eq!(icon("a"), icon("b"));
}

#[test]
fn invalid_library_declarations_report_errors_without_requesting_assets() {
    for body in [
        "",
        "icons {}",
        "icons { other:db }",
        "icons { tech :rust }",
        "icons { tech:../db }",
        "icons { tech:rust:extra }",
        "icons { tech:rust, aws:db }",
        "icons { https://example.org/x.svg }",
        "icons { './db.svg' }",
        "icons { tech:rust } icons { aws:db }",
    ] {
        let ws = load(&[Source {
            name: "library.c4".into(),
            text: format!("likec4lib {{ {body} }}\nspecification {{ element box }}\nmodel {{ a = box }}"),
        }]);
        assert!(ws.diagnostics.iter().any(|d| d.line == 1 && d.severity == Severity::Error), "{body}");
        assert!(ws.wanted.is_empty(), "{body}");
        assert!(ws.model.element("a").is_some(), "{body}: {:?}", ws.diagnostics);
    }
}
