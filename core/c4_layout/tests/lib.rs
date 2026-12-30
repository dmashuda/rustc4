use super::*;
use crate::legend::{ENTRY_GAP_X, LEGEND_MARGIN, SAMPLE_GAP, SAMPLE_W};
use crate::measure::{STACK, TITLE_SIZE};
use c4_model::{Source, load};

const SHOP: &str = "
        specification {
            element actor { style { shape person; color green } }
            element system
            element component
            color brand #ffee00
        }
        model {
            customer = actor 'Customer' 'Someone who buys things from the shop, now and then'
            shop = system 'Shop' {
                ui = component 'Web app' 'What the customer sees' 'React' { style { shape browser; color brand } }
                api = component 'API'
                db = component 'Database' { style { shape storage } }
                ui -> api 'calls' { technology 'HTTPS' }
                api -> db 'reads and writes'
            }
            customer -> shop.ui 'browses'
            customer -> shop 'buys from' { head diamond; tail odot; color red }
        }
        views {
            view index { include * }
            view shop of shop { include * }
            view across of shop { include *; autoLayout LeftRight }
        }";

fn diagram(view: &str) -> Diagram {
    let ws = load(&[Source { name: "shop.c4".into(), text: SHOP.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    layout(&ws.model.compute_view(view).unwrap(), &ws.model.colors)
}

#[test]
fn boxes_fit_their_text() {
    let d = diagram("index");
    assert_eq!(d.nodes.len(), 2);
    let customer = &d.nodes[0];
    assert_eq!(customer.shape, Shape::Person);
    assert_eq!(customer.fill, "#286c42");
    let texts: Vec<_> = customer.labels.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts, ["Customer", "Someone who buys things from the", "shop, now and then"]);
    for label in &customer.labels {
        let half = text::width(&label.text, label.size, label.bold) / 2.0;
        assert!(label.x - half >= customer.x && label.x + half <= customer.x + customer.width);
        assert!(label.y > customer.y + 34.0 && label.y < customer.y + customer.height);
    }
    assert!(customer.labels[0].bold && customer.labels[0].role == TextRole::Title);
    assert_eq!(d.nodes[1].navigate_to.as_deref(), Some("shop"));
    assert!(d.width > customer.width && d.height > customer.height * 2.0);
}

#[test]
fn a_group_is_a_tinted_titled_border() {
    let d = diagram("shop");
    let shop = d.nodes.iter().find(|n| n.id == "shop").unwrap();
    assert!(shop.group && shop.fill_opacity < 0.2 && shop.depth == 0);
    assert_eq!(shop.labels[0].role, TextRole::GroupTitle);
    let ui = d.nodes.iter().find(|n| n.id == "shop.ui").unwrap();
    assert_eq!((ui.depth, ui.fill.as_str(), ui.shape), (1, "#ffee00", Shape::Browser));
    assert!(ui.x > shop.x && ui.y > shop.labels[0].y && ui.x + ui.width < shop.x + shop.width);
    let texts: Vec<_> = ui.labels.iter().map(|l| (l.text.as_str(), l.role)).collect();
    assert_eq!(
        texts,
        [
            ("Web app", TextRole::Title),
            ("React", TextRole::Technology),
            ("What the customer sees", TextRole::Description)
        ]
    );
}

#[test]
fn lines_have_curves_marks_and_labels() {
    let d = diagram("shop");
    let calls = d.edges.iter().find(|e| e.id == "shop.ui->shop.api").unwrap();
    assert_eq!(calls.path.len() % 3, 1);
    let texts: Vec<_> = calls.labels.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts, ["calls", "[HTTPS]"]);
    assert_eq!(calls.labels[0].anchor, Anchor::Start);
    assert_eq!(calls.color, theme::LINE_GRAY);
    // One arrowhead, its tip on the top of the box it points at.
    assert_eq!(calls.markers.len(), 1);
    let api = d.nodes.iter().find(|n| n.id == "shop.api").unwrap();
    let tip = calls.markers[0].points[0];
    assert_eq!(tip.y, api.y);
    assert!(tip.x > api.x && tip.x < api.x + api.width);
    assert_eq!(calls.path.last().unwrap().y, api.y - 8.5);

    // The summary arrow is visible on the landscape, before the shop expands.
    let landscape = diagram("index");
    let buys = landscape.edges.iter().find(|e| e.id == "customer->shop").unwrap();
    assert_eq!(buys.color, "#ac4d39");
    assert_eq!(buys.markers.len(), 2);
    assert!(buys.markers[0].radius > 0.0 && !buys.markers[0].filled, "the tail: an open dot");
    assert_eq!(buys.markers[1].points.len(), 4);

    let across = diagram("across");
    let calls = across.edges.iter().find(|e| e.id == "shop.ui->shop.api").unwrap();
    assert_eq!(calls.labels[0].anchor, Anchor::Middle);
    let (ui, api) = (&across.nodes[2], &across.nodes[3]);
    assert!(ui.x + ui.width < api.x);
}

#[test]
fn the_same_source_gives_the_same_diagram() {
    assert_eq!(diagram("shop"), diagram("shop"));
    let json = |d: &Diagram| format!("{:?}", d);
    assert_eq!(json(&diagram("across")), json(&diagram("across")));
}

#[test]
fn a_sequence_puts_each_step_under_the_last() {
    let source = SHOP.replace(
        "view index { include * }",
        "view index { include * }
            dynamic view buying {
                variant sequence
                include shop
                customer -> shop.ui 'opens the shop'
                shop.ui -> shop.api
                shop.api -> shop.db 'looks up what is for sale, which takes a while'
                customer <- shop.ui 'shows it'
            }",
    );
    let ws = load(&[Source { name: "shop.c4".into(), text: source }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let d = layout(&ws.model.compute_view("buying").unwrap(), &ws.model.colors);
    // Only participants receive lifelines.
    let (shop, actors) = d.nodes.split_first().unwrap();
    assert!(shop.group && shop.id == "shop");
    let ids: Vec<&str> = actors.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["customer", "shop.ui", "shop.api", "shop.db"]);
    assert!(actors[1..].iter().all(|n| n.parent.as_deref() == Some("shop")));
    // Side by side, standing on one line, a line down from the middle of each.
    assert_eq!(d.lifelines.len(), 4);
    for (pair, line) in actors.windows(2).zip(&d.lifelines) {
        assert!(pair[0].x + pair[0].width < pair[1].x);
        assert_eq!(pair[0].y + pair[0].height, pair[1].y + pair[1].height);
        assert_eq!(line.from.x, pair[0].x + pair[0].width / 2.0);
        assert_eq!(line.from.y, pair[0].y + pair[0].height);
        assert!(line.to.y < d.height);
    }
    // Each step level, from one line down to another, under the one before.
    let mut last = d.lifelines[0].from.y;
    for edge in &d.edges {
        let (start, end) = (edge.path[0], *edge.path.last().unwrap());
        assert_eq!(start.y, end.y);
        assert!(start.y > last && start.y < d.lifelines[0].to.y);
        last = start.y;
        let x_of = |id: &str| d.lifelines.iter().find(|l| l.node == id).unwrap().from.x;
        assert_eq!(start.x, x_of(&edge.source));
        // Its words fit between the two, above the line.
        let (lo, hi) =
            (x_of(&edge.source).min(x_of(&edge.target)), x_of(&edge.source).max(x_of(&edge.target)));
        for label in &edge.labels {
            let half = text::width(&label.text, label.size, label.bold) / 2.0;
            assert!(label.x - half > lo && label.x + half < hi && label.y < start.y, "{label:?}");
        }
    }
    assert_eq!(d.edges[3].title, "4. shows it");
    assert!(d.edges[3].path[0].x > d.edges[3].path.last().unwrap().x, "an answer goes back");
    // Any other view has no lines down.
    assert!(diagram("index").lifelines.is_empty());
}

#[test]
fn a_step_it_takes_alone_is_a_loop_beside_it() {
    for variant in ["variant sequence", "autoLayout TopBottom", "autoLayout LeftRight"] {
        let source = SHOP.replace(
            "view index { include * }",
            &format!(
                "view index {{ include * }}
                    dynamic view buying {{
                        {variant}
                        customer -> shop.ui 'opens the shop'
                        shop.ui -> shop.api
                        shop.api -> shop.api 'checks the stock'
                        shop.api -> shop.db
                        shop.db -> shop.db 'locks a row'
                    }}"
            ),
        );
        let ws = load(&[Source { name: "shop.c4".into(), text: source }]);
        assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
        let d = layout(&ws.model.compute_view("buying").unwrap(), &ws.model.colors);
        for (step, on) in [("shop.api->shop.api#3", "shop.api"), ("shop.db->shop.db#5", "shop.db")] {
            let edge = d.edges.iter().find(|e| e.id == step).expect(step);
            let start = edge.path[0];
            // Out of one side of it and back to the same side.
            let at = |p: Point| match d.lifelines.iter().find(|l| l.node == on) {
                Some(line) => p.x == line.from.x,
                None => {
                    let n = d.nodes.iter().find(|n| n.id == on).unwrap();
                    let side = if variant.ends_with("TopBottom") {
                        p.x == n.x + n.width
                    } else {
                        p.y == n.y + n.height
                    };
                    side && n.x <= p.x && p.x <= n.x + n.width && n.y <= p.y && p.y <= n.y + n.height
                }
            };
            assert!(at(start) && at(edge.markers[0].points[0]), "{variant}: {step} {edge:?}");
            // Its words beside it (below, when lines go across), clear of every
            // box and inside the drawing.
            let label = &edge.labels[0];
            let half = text::width(&label.text, label.size, label.bold) / 2.0;
            let (left, right) = match label.anchor {
                Anchor::Start => (label.x, label.x + 2.0 * half),
                _ => (label.x - half, label.x + half),
            };
            let beside = match variant.ends_with("LeftRight") {
                true => label.y - label.size > start.y,
                false => left > start.x,
            };
            assert!(beside && right < d.width && label.y < d.height, "{variant}: {label:?}");
            for n in &d.nodes {
                let overlaps = left < n.x + n.width
                    && right > n.x
                    && label.y > n.y
                    && label.y - label.size < n.y + n.height;
                assert!(!overlaps, "{variant}: {label:?} over {}", n.id);
            }
        }
    }
}

fn drawn(source: &str) -> Diagram {
    let ws = load(&[Source { name: "t.c4".into(), text: source.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors)
}

#[test]
fn a_chain_in_a_group_lines_up_whatever_presses_on_the_group() {
    // A chain of boxes of different widths down one group, each with a
    // line along its row into the group beside it, which is busier.
    let d = drawn(
        "
        specification { element block }
        model {
            top = block 'Top'
            left = block 'Left group' {
                one = block 'Short'
                two = block 'A somewhat longer name'
                three = block 'A name that is longer still'
                one -> two
                two -> three
            }
            right = block 'Right group' {
                in1 = block 'In one'
                in2 = block 'In two'
                hub = block 'Hub in the middle'
                up = block 'Up'
                side = block 'Side'
                down = block 'Down'
                in1 -> hub
                in2 -> hub
                hub -> up
                hub -> side
                hub -> down
            }
            over = block 'Over'
            far = block 'Far'
            top -> left.one
            left.two -> right.in1
            left.three -> right.in2
            right.up -> over
            over -> right.up
            right.side -> far
        }
        views {
            view index {
                include *, left.*, right.*
                rank min { top, over, far }
                rank same { left.one, right.up }
                rank same { left.two, right.in1, right.hub, right.side }
                rank same { left.three, right.in2, right.down }
            }
        }",
    );
    let middle = |id: &str| {
        let n = d.nodes.iter().find(|n| n.id == id).expect(id);
        n.x + n.width / 2.0
    };
    let first = middle("left.one");
    for id in ["left.two", "left.three"] {
        assert!((middle(id) - first).abs() < 0.5, "{id} at {} under one at {first}", middle(id));
    }
}

#[test]
fn a_line_with_words_out_of_a_group_along_its_row_goes_straight_across() {
    // Room is made for the words past the group's border, to the width of
    // the words exactly: the line goes straight across with them over it,
    // and the boxes in the group stay in line.
    let d = drawn(
        "
        specification { element block }
        model {
            t1 = block 'Top one'
            t2 = block 'Top two'
            g = block 'Group' {
                x = block 'X'
                y = block 'Y'
                x -> y
            }
            z = block 'Zed'
            t1 -> g.x
            t2 -> g.x
            t2 -> z
            g.y -> z 'a label here'
        }
        views {
            view index {
                include *, g.*
                rank same { g.y, z }
            }
        }",
    );
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).expect(id);
    let middle = |id: &str| node(id).x + node(id).width / 2.0;
    assert!((middle("g.x") - middle("g.y")).abs() < 0.5);
    let line = d.edges.iter().find(|e| e.id == "g.y->z").expect("the line");
    assert!(line.path.iter().all(|p| p.y == line.path[0].y), "{:?}", line.path);
}

#[test]
fn words_keep_off_a_title_longer_than_a_group_keeps_room_for() {
    // A title far longer than the least room a group keeps for one, drawn
    // whole: words over a line along the row under it are not on it.
    let d = drawn(
        "
        specification { element block }
        model {
            g = block 'This group has a really very long title that goes on and on and on' {
                a = block 'A' { style { size xs } }
                b = block 'B' { style { size xs } }
                c = block 'C' { style { size xs } }
                a -> b
                b -> c 'a label long enough to wrap onto a second line'
            }
        }
        views {
            view index {
                include g, g.*
                rank same { g.a, g.b, g.c }
            }
        }",
    );
    let span = |l: &Label| {
        let w = crate::text::width(&l.text, l.size, l.bold);
        let left = if l.anchor == Anchor::Middle { l.x - w / 2.0 } else { l.x };
        (left, l.y - l.size, left + w, l.y + l.size * 0.3)
    };
    let group = d.nodes.iter().find(|n| n.id == "g").expect("the group");
    let words = span(group.labels.iter().find(|l| l.role == TextRole::GroupTitle).expect("its title"));
    assert!(words.2 - words.0 > crate::measure::TEXT_MAX, "drawn whole: {words:?}");
    // The title and the room kept for it along the top of the group.
    let title = (group.x, group.y, words.2, group.y + crate::graph::GROUP_PAD_TITLE);
    let edge = d.edges.iter().find(|e| e.id == "g.b->g.c").expect("the line");
    for words in &edge.labels {
        let w = span(words);
        let apart = w.2 <= title.0 || title.2 <= w.0 || w.3 <= title.1 || title.3 <= w.1;
        assert!(apart, "{:?} {w:?} on the title {title:?}", words.text);
    }
}

#[test]
fn size_padding_and_text_size_change_the_box() {
    let d = drawn(
        "specification { element box }
            model {
                plain = box 'Orders' 'Takes an order from basket to doorstep' 'Rust'
                big = box 'Orders' 'Takes an order from basket to doorstep' 'Rust' { style { size xl } }
                tiny = box 'Orders' 'Takes an order from basket to doorstep' 'Rust' { style { size xs } }
                roomy = box 'Orders' 'Takes an order from basket to doorstep' 'Rust' { style { padding xl } }
                loud = box 'Orders' 'Takes an order from basket to doorstep' 'Rust' { style { textSize xl } }
            }
            views { view index { include * } }",
    );
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
    let (plain, big, tiny, roomy, loud) =
        (node("plain"), node("big"), node("tiny"), node("roomy"), node("loud"));
    assert!(big.width > plain.width && big.height > plain.height);
    assert!(tiny.width < plain.width && tiny.height < plain.height);
    // The smallest says only its title.
    assert_eq!(tiny.labels.len(), 1);
    assert_eq!(tiny.labels[0].role, TextRole::Title);
    // The same words, the same lines, more room around them.
    assert_eq!(roomy.labels.len(), plain.labels.len());
    assert!(roomy.width > plain.width && roomy.height > plain.height);
    assert!(plain.labels[0].size > TITLE_SIZE);
    assert_eq!(roomy.labels[0].size, plain.labels[0].size);
    assert_eq!(loud.labels[0].size, 21.75);
    assert!(loud.height > plain.height);
    // Text stays inside its box, whatever its size.
    for n in &d.nodes {
        for label in &n.labels {
            let half = text::width(&label.text, label.size, label.bold) / 2.0;
            assert!(label.x - half >= n.x && label.x + half <= n.x + n.width, "{} in {}", label.text, n.id);
            assert!(label.y > n.y && label.y < n.y + n.height);
        }
    }
}

#[test]
fn padding_changes_the_insets_without_resizing_the_words() {
    let d = drawn(
        "specification { element box }
        model {
            a = box 'Orders' 'Takes the order'
            b = box 'Orders' 'Takes the order' { style { padding large } }
            c = box 'Orders' 'Takes the order' { style { padding small } }
        }
        views { view index { include * } }",
    );
    let sizes = |node: &Node| node.labels.iter().map(|l| l.size).collect::<Vec<_>>();
    let plain = &d.nodes[0];
    assert_eq!(sizes(plain), [16.8, 14.0]);
    assert!(d.nodes.iter().all(|n| sizes(n) == sizes(plain)));
    assert!(d.nodes[1].height > plain.height);
}

#[test]
fn a_multiple_is_a_stack_with_room_behind_it() {
    let d = drawn(
        "specification { element box }
            model {
                one = box 'One'
                many = box 'Many' { style { multiple true } }
                next = box 'Next'
                one -> many
            }
            views { view index { include *; autoLayout LeftRight } }",
    );
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
    let (one, many, next) = (node("one"), node("many"), node("next"));
    assert!(one.behind.is_empty());
    // The same size in front; the one behind shows past two edges.
    assert_eq!((many.width, many.height), (one.width, one.height));
    assert_eq!(many.behind, [Point { x: many.x + STACK, y: many.y + STACK }]);
    // Nothing is laid over the one behind.
    for other in [one, next] {
        let apart = other.x >= many.x + many.width + STACK
            || other.x + other.width <= many.x
            || other.y >= many.y + many.height + STACK
            || other.y + other.height <= many.y;
        assert!(apart, "{} over the stack", other.id);
    }
}

#[test]
fn an_icon_has_its_place_beside_the_words() {
    let d = drawn(
            "specification { element box; element group }
            model {
                none = box 'Orders' 'Takes them'
                left = box 'Orders' 'Takes them' { icon 'data:image/svg+xml;base64,PHN2Zy8+' }
                right = box 'Orders' 'Takes them' { icon 'data:image/svg+xml;base64,PHN2Zy8+'; style { iconPosition right } }
                top = box 'Orders' 'Takes them' { icon 'data:image/svg+xml;base64,PHN2Zy8+'; style { iconPosition top } }
                bottom = box 'Orders' 'Takes them' { icon 'data:image/svg+xml;base64,PHN2Zy8+'; style { iconPosition bottom; iconSize xl } }
                outer = group 'Outer' { icon 'data:image/svg+xml;base64,PHN2Zy8+'; inner = box 'Inner' }
            }
            views { view index { include *, outer.* } }",
        );
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
    assert!(node("none").icon.is_none());
    for id in ["left", "right", "top", "bottom"] {
        let n = node(id);
        let icon = n.icon.as_ref().unwrap();
        assert_eq!(icon.href, "data:image/svg+xml;base64,PHN2Zy8+");
        assert_eq!(icon.width, if id == "bottom" { 64.0 } else { 36.0 });
        // Inside the box, and clear of every line of its words.
        assert!(icon.x >= n.x && icon.x + icon.width <= n.x + n.width, "{id}");
        assert!(icon.y >= n.y && icon.y + icon.height <= n.y + n.height, "{id}");
        for label in &n.labels {
            let side = matches!(id, "left" | "right");
            assert_eq!(label.anchor, if side { Anchor::Start } else { Anchor::Middle });
            assert_eq!(label.x, n.labels[0].x);
            let [l, t, r, b] = label.ink(text::width(&label.text, label.size, label.bold));
            let clear = r <= icon.x || l >= icon.x + icon.width || b <= icon.y || t >= icon.y + icon.height;
            assert!(clear, "{} under the icon of {id}", label.text);
            assert!(l >= n.x && r <= n.x + n.width, "{} out of {id}", label.text);
        }
    }
    let words = |id: &str| node(id).labels[0].clone();
    let icon = |id: &str| node(id).icon.clone().unwrap();
    assert!(icon("left").x < words("left").x && icon("right").x > words("right").x);
    assert!(icon("top").y < words("top").y && icon("bottom").y > words("bottom").y);
    // A group's is before its title.
    let (outer, mark) = (node("outer"), icon("outer"));
    assert_eq!((mark.x, mark.width), (outer.x + 18.0, 16.0));
    assert_eq!(outer.labels[0].x, mark.x + 24.0);
}

#[test]
fn auto_layout_can_say_how_far_apart() {
    let source = |layout: &str| {
        format!(
            "specification {{ element box }}
                model {{ a = box; b = box; c = box; a -> b; a -> c }}
                views {{ view index {{ include *; {layout} }} }}"
        )
    };
    let d = drawn(&source("autoLayout TopBottom 200 10"));
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
    let (a, b, c) = (node("a"), node("b"), node("c"));
    assert_eq!(b.y - (a.y + a.height), 200.0);
    assert_eq!(c.x - (b.x + b.width), 10.0);
    // Turned: rows are still what the first number is between.
    let d = drawn(&source("autoLayout LeftRight 200 10"));
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
    let (a, b, c) = (node("a"), node("b"), node("c"));
    assert_eq!(b.x - (a.x + a.width), 200.0);
    assert_eq!(c.y - (b.y + b.height), 10.0);
}

const NOTED: &str = "specification {
                element person { notation 'Someone' style { shape person; color green } }
                element service { notation 'A service we run, day and night, whatever happens' }
                element store { notation 'Data' style { shape storage } }
                element plain
                relationship async { notation 'Does not wait' line dotted; head open }
                relationship sync
            }
            model {
                user = person 'User'
                api = service 'API'
                jobs = service 'Jobs'
                odd = service 'Odd' { notation 'An odd one' }
                db = store 'DB'
                other = plain 'Other'
                user -> api
                api -[async]-> jobs
                api -[async]-> odd
                api -[sync]-> db
                jobs -> other
            }
            views {
                view index { include * }
                view quiet { include other, db with { notation '' } }
                view marked { include api, jobs with { notation 'Marked'; color red } }
            }";

fn noted(view: &str, legend: bool) -> Diagram {
    let ws = load(&[Source { name: "t.c4".into(), text: NOTED.into() }]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    let view = ws.model.compute_view(view).unwrap();
    assert_eq!(has_legend(&view), view.id != "quiet");
    layout_with(&view, &ws.model.colors, Options { legend, background: None })
}

#[test]
fn a_legend_has_one_entry_for_each_look_with_a_notation() {
    let without = noted("index", false);
    assert!(without.legend.is_none());
    let with = noted("index", true);
    // There unless it is turned off.
    let ws = load(&[Source { name: "t.c4".into(), text: NOTED.into() }]);
    assert_eq!(layout(&ws.model.compute_view("index").unwrap(), &ws.model.colors), with);
    let legend = with.legend.as_ref().unwrap();
    // The legend is first, the drawing itself as it was, under it.
    assert_eq!(legend.y, LEGEND_MARGIN);
    let down = legend.y + legend.height;
    assert_eq!(with.height, without.height + down);
    assert!(with.width >= without.width);
    for (moved, was) in with.nodes.iter().zip(&without.nodes) {
        assert_eq!((moved.x, moved.y), (was.x, was.y + down));
        assert_eq!(moved.labels[0].y, was.labels[0].y + down);
    }
    for (moved, was) in with.edges.iter().zip(&without.edges) {
        assert_eq!(moved.path[0], Point { x: was.path[0].x, y: was.path[0].y + down });
        assert_eq!(moved.markers[0].points[0].y, was.markers[0].points[0].y + down);
    }
    assert!(legend.x >= 0.0 && legend.x + legend.width <= with.width);
    assert!(with.nodes.iter().all(|n| n.y >= down));

    // Two services look the same and say the same: one entry. `plain`
    // and `sync` say nothing: none.
    let said: Vec<&str> = legend.nodes.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(said, ["Someone", "A service we run, day and night, whatever happens", "An odd one", "Data"]);
    assert_eq!(legend.nodes[0].shape, Shape::Person);
    assert_eq!(legend.nodes[3].shape, Shape::Storage);
    let lines: Vec<&str> = legend.edges.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(lines, ["Does not wait"]);
    assert_eq!((legend.edges[0].line, legend.edges[0].markers.len()), (LineStyle::Dotted, 1));

    // A sample is nothing to tap, and says nothing itself.
    assert!(legend.nodes.iter().all(|n| n.id.is_empty() && n.labels.is_empty()));
    assert_eq!(legend.labels[0].text, "Legend");
    // A long notation breaks; every line stays inside the frame.
    let texts: Vec<&str> = legend.labels.iter().map(|l| l.text.as_str()).collect();
    assert!(texts.contains(&"A service we run, day and"), "{texts:?}");
    for label in &legend.labels {
        assert_eq!(label.role, TextRole::Legend);
        let right = label.x + text::width(&label.text, label.size, label.bold);
        assert!(label.x >= legend.x && right <= legend.x + legend.width, "{}", label.text);
        assert!(label.y > legend.y && label.y < legend.y + legend.height, "{}", label.text);
    }
    // No two samples share a place.
    let places: Vec<(f64, f64)> = legend
        .nodes
        .iter()
        .map(|n| (n.x, n.y))
        .chain(legend.edges.iter().map(|e| (e.path.last().unwrap().x.floor(), e.path[0].y)))
        .collect();
    for (i, a) in places.iter().enumerate() {
        assert!(places[i + 1..].iter().all(|b| (a.0 - b.0).abs() > 50.0 || (a.1 - b.1).abs() > 20.0));
    }
}

#[test]
fn a_legend_keeps_even_rows_without_stretching_across_the_drawing() {
    // So many kinds, one box of each, side by side; how many are on
    // each row of the legend.
    let rows = |kinds: usize| -> (Diagram, Vec<usize>) {
        let mut spec = String::new();
        let mut model = String::new();
        for k in 0..kinds {
            spec += &format!("element k{k} {{ notation 'Kind {k}' }}\n");
            model += &format!("e{k} = k{k}\n");
        }
        let source =
            format!("specification {{ {spec} }} model {{ {model} }} views {{ view index {{ include * }} }}");
        let ws = load(&[Source { name: "t.c4".into(), text: source }]);
        let view = ws.model.compute_view("index").unwrap();
        let d = layout(&view, &ws.model.colors);
        let legend = d.legend.clone().unwrap();
        assert_eq!(legend.nodes.len(), kinds);
        let mut tops: Vec<f64> = legend.nodes.iter().map(|n| n.y).collect();
        tops.dedup();
        let counts = tops.iter().map(|&y| legend.nodes.iter().filter(|n| n.y == y).count()).collect();
        (d, counts)
    };
    // Nine would fit in one row under nine boxes: five and four.
    let (d, counts) = rows(9);
    assert_eq!(counts, [5, 4]);
    let legend = d.legend.unwrap();
    assert_eq!(legend.x, LEGEND_MARGIN);
    assert!(legend.x + legend.width < d.width - LEGEND_MARGIN);
    // The second row stands under the first, the columns evenly apart.
    let xs: Vec<f64> = legend.nodes.iter().map(|n| n.x).collect();
    assert_eq!(xs[5..], xs[..4]);
    let apart = xs[1] - xs[0];
    assert!(xs[..5].windows(2).all(|w| (w[1] - w[0] - apart).abs() < 0.02), "{xs:?}");
    assert!(apart > SAMPLE_W + SAMPLE_GAP + ENTRY_GAP_X);
    assert_eq!(rows(5).1, [5]);
    assert_eq!(rows(6).1, [3, 3]);
    assert_eq!(rows(11).1, [4, 4, 3]);
}

#[test]
fn a_legend_follows_what_the_view_shows() {
    // Nothing with a notation: no legend, though one was asked for.
    let quiet = noted("quiet", true);
    assert!(quiet.legend.is_none());
    assert_eq!(quiet.height, noted("quiet", false).height);
    // A look the view gives is a look of its own, with its own words.
    let marked = noted("marked", true);
    let legend = marked.legend.unwrap();
    let looks: Vec<(&str, &str)> = legend.nodes.iter().map(|n| (n.title.as_str(), n.fill.as_str())).collect();
    assert_eq!(
        looks,
        [("A service we run, day and night, whatever happens", "#245db5"), ("Marked", "#ac4d39")]
    );
    // Narrow drawing, so one under the other; and the drawing is made
    // wide enough for the legend.
    assert_eq!(legend.nodes[0].x, legend.nodes[1].x);
    assert!(legend.nodes[1].y > legend.nodes[0].y);
    assert!(marked.width >= legend.x + legend.width);
}

#[test]
fn crow_and_vee_ends_and_a_box_without_a_border() {
    let d = drawn(
        "specification { element box }
            model {
                a = box { style { border none } }
                b = box
                a -> b { head crow; tail vee }
            }
            views { view index { include * } }",
    );
    assert_eq!(d.nodes[0].border, LineStyle::Hidden);
    assert_eq!(d.nodes[1].border, LineStyle::Solid);
    let edge = &d.edges[0];
    // The tail's mark first: a filled head with a notch, at `a`.
    let (vee, crow) = (&edge.markers[0], &edge.markers[1]);
    assert!(vee.filled && vee.closed && vee.points.len() == 4);
    assert_eq!(vee.points[0].y, d.nodes[0].y + d.nodes[0].height);
    // A crow's foot is open, and spreads to where the line ends: its
    // two outer points are on the box, the middle one back up the line.
    assert!(!crow.filled && !crow.closed && crow.points.len() == 3);
    let top = d.nodes[1].y;
    assert_eq!((crow.points[0].y, crow.points[2].y), (top, top));
    assert!(crow.points[1].y < top);
    // The line runs on to the box: it is the foot's middle toe.
    assert_eq!(edge.path.last().unwrap().y, top);
}

#[test]
fn a_block_of_steps_has_a_frame_round_it_in_a_sequence() {
    let source = |variant: &str| {
        format!(
            "specification {{ element box }}
            model {{ a = box; b = box; c = box }}
            views {{
              dynamic view index {{
                {variant}
                a -> b 'first'
                alt {{
                  when 'it is there' {{
                    b -> c 'asks'
                    loop {{ c -> c 'tries' }}
                  }}
                  else {{ b -> a 'gives up' }}
                }}
                a -> c 'last'
              }}
            }}"
        )
    };
    let d = drawn(&source("variant sequence"));
    assert_eq!(d.frames.len(), 2);
    let (alt, repeat) = (&d.frames[0], &d.frames[1]);
    let words = |f: &Frame| f.labels.iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    assert_eq!(words(alt), ["alt", "[it is there]", "else"]);
    assert_eq!(words(repeat), ["loop"]);
    assert!(alt.labels[0].bold && !alt.labels[1].bold);

    // Each frame is round the lines of its steps, and their words; the
    // one inside is inside.
    let line = |i: usize| (d.edges[i].path[0], d.edges[i].path.last().copied().unwrap());
    let holds = |f: &Frame, p: Point| f.x < p.x && p.x < f.x + f.width && f.y < p.y && p.y < f.y + f.height;
    for step in 1..=3 {
        assert!(holds(alt, line(step).0) && holds(alt, line(step).1), "step {step}");
    }
    assert!(holds(repeat, line(2).0) && holds(repeat, line(2).1));
    for edge in [0, 4] {
        assert!(!holds(alt, line(edge).0), "step {edge} is outside");
    }
    assert!(alt.x < repeat.x && repeat.x + repeat.width < alt.x + alt.width);
    assert!(alt.y < repeat.y && repeat.y + repeat.height < alt.y + alt.height);
    for label in &d.edges[2].labels {
        assert!(repeat.x < label.x && label.x < repeat.x + repeat.width, "a loop's words are in its frame");
    }
    // One line across, over the `else`: under the steps before it, over
    // the step after, from side to side.
    assert_eq!(alt.dividers.len(), 1);
    let across = &alt.dividers[0];
    assert_eq!((across.from.x, across.to.x), (alt.x, alt.x + alt.width));
    assert!(line(2).0.y < across.from.y && across.from.y < line(3).0.y);
    assert_eq!(alt.labels[2].x, alt.labels[0].x);
    assert!(across.from.y < alt.labels[2].y && alt.labels[2].y < line(3).0.y);
    // In the drawing, and steps below a frame are below it.
    assert!(alt.x > 0.0 && alt.x + alt.width < d.width);
    assert!(line(4).0.y > alt.y + alt.height);
    assert!(repeat.dividers.is_empty());

    // Drawn as a diagram, the steps are all there is.
    let d = drawn(&source(""));
    assert_eq!((d.frames.len(), d.edges.len()), (0, 5));
}

#[test]
fn frames_move_down_with_everything_under_a_legend() {
    let source = "specification { element box { notation 'A box' } }
        model { a = box; b = box }
        views { dynamic view index { variant sequence; opt 'maybe' { a -> b } } }";
    let ws = load(&[Source { name: "t.c4".into(), text: source.into() }]);
    let view = ws.model.compute_view("index").unwrap();
    let with = layout(&view, &ws.model.colors);
    let without = layout_with(&view, &ws.model.colors, Options { legend: false, background: None });
    let down = with.edges[0].path[0].y - without.edges[0].path[0].y;
    assert!(down > 0.0);
    assert!((with.frames[0].y - without.frames[0].y - down).abs() < 0.01);
    assert!((with.frames[0].labels[0].y - without.frames[0].labels[0].y - down).abs() < 0.01);
    assert_eq!(with.frames[0].labels[1].text, "[maybe]");
}

#[test]
fn a_view_beside_what_it_was_marks_what_differs() {
    let model = |text: &str| c4_model::load(&[Source { name: "t.c4".into(), text: text.into() }]).model;
    let before = model(
        "specification { element box } model { a = box 'A'; old = box 'Old'; a -> old 'asks' }
         views { view index { include * } }",
    );
    let now = model(
        "specification { element box } model { a = box 'A2'; new = box 'New'; a -> new 'tells' { style { color red } } }
         views { view index { include * } }",
    );
    let compared = now.compare_view(&before, "index").unwrap();
    let diagram = layout_compared(&compared, &now.colors, Options::default());
    let marks: Vec<_> = diagram
        .nodes
        .iter()
        .map(|n| {
            let mark = n.mark.as_ref();
            let line = mark.and_then(|m| m.outline.as_ref()).map(|o| o.line);
            (n.id.as_str(), mark.map(|m| (m.delta, m.color.as_str(), line.unwrap(), m.opacity)))
        })
        .collect();
    assert_eq!(
        marks,
        [
            ("a", Some((Delta::Changed, theme::delta(Delta::Changed), LineStyle::Solid, 1.0))),
            ("new", Some((Delta::Added, theme::delta(Delta::Added), LineStyle::Solid, 1.0))),
            ("old", Some((Delta::Removed, theme::delta(Delta::Removed), LineStyle::Dashed, 0.45))),
        ]
    );
    // The outline is a little outside its box, all round; a line has none.
    for node in &diagram.nodes {
        let around = node.mark.as_ref().unwrap().outline.as_ref().unwrap();
        assert_eq!((around.x, around.y), (node.x - 5.0, node.y - 5.0), "{}", node.id);
        assert_eq!((around.width, around.height), (node.width + 10.0, node.height + 10.0), "{}", node.id);
    }
    assert!(diagram.edges.iter().filter_map(|e| e.mark.as_ref()).all(|m| m.outline.is_none()));
    // What is gone has its place: no box is on another.
    for (i, a) in diagram.nodes.iter().enumerate() {
        for b in &diagram.nodes[i + 1..] {
            let apart = a.x + a.width <= b.x
                || b.x + b.width <= a.x
                || a.y + a.height <= b.y
                || b.y + b.height <= a.y;
            assert!(apart, "{} is on {}", a.id, b.id);
        }
    }
    // A line is drawn in the color for how it differs, its caption background too,
    // whatever color it was; one that is gone dashed.
    let line = |id: &str| diagram.edges.iter().find(|e| e.id == id).unwrap();
    let (added, gone) = (line("a->new"), line("a->old"));
    assert_eq!(added.color, theme::delta(Delta::Added));
    assert_eq!(added.caption_fill.as_deref(), Some(theme::delta(Delta::Added)));
    assert!(added.labels.iter().all(|l| l.color == theme::caption_ink(&added.color)));
    assert_eq!((gone.color.as_str(), gone.line), (theme::delta(Delta::Removed), LineStyle::Dashed));
    assert_eq!(gone.mark.as_ref().unwrap().delta, Delta::Removed);

    // As JSON, a mark is there only where something differs.
    let json = serde_json::to_value(&diagram).unwrap();
    assert_eq!(json["nodes"][1]["mark"]["delta"], "Added");
    let plain = serde_json::to_value(layout(&now.compute_view("index").unwrap(), &now.colors)).unwrap();
    assert!(plain["nodes"][0].get("mark").is_none() && plain["edges"][0].get("mark").is_none());
}

#[test]
fn icons_and_words_share_the_usable_area_of_each_shape() {
    use c4_model::{IconPosition, ViewNode};
    let mut node = ViewNode { title: "Order history".into(), ..Default::default() };
    node.style.icon = Some("data:image/svg+xml;base64,PHN2Zy8+".into());
    node.style.multiple = true;
    for name in Shape::NAMES {
        node.style.shape = Shape::parse(name).unwrap();
        let [left, right, top, bottom] = shape::insets(node.style.shape);
        for position in IconPosition::NAMES {
            node.style.icon_position = IconPosition::parse(position).unwrap();
            let measure::Measured::Box(s) = measure::measure(&node, None) else { panic!("expected a box") };
            let icon = s.icon.unwrap();
            let x = s.centre - s.words.w / 2.0;
            let y = s.top;
            let x0 = x.min(icon.x);
            let x1 = (x + s.words.w).max(icon.x + icon.w);
            let y0 = y.min(icon.y);
            let y1 = (y + s.words.h).max(icon.y + icon.h);
            assert!(x0 >= left && x1 <= s.w - right && y0 >= top && y1 <= s.h - bottom, "{name} {position}");
            assert!((x0 - left - (s.w - right - x1)).abs() < 0.01, "{name} {position}");
            assert!((y0 - top - (s.h - bottom - y1)).abs() < 0.01, "{name} {position}");
        }
    }
}

#[test]
fn a_fitted_frame_heading_and_wrapped_legend_keep_their_measured_room() {
    let d = drawn(&format!(
        "specification {{ element box {{ notation '{}' }} }}
        model {{ a = box; b = box }}
        views {{ dynamic view index {{ variant sequence
            opt '{}' {{ a -> a 'ask' }}
            a -> b
        }} }}",
        "A long notation ".repeat(12),
        "condition ".repeat(12)
    ));
    let frame = &d.frames[0];
    let (tab, heading) = (&frame.labels[0], &frame.labels[1]);
    assert!(heading.text.ends_with('…'));
    assert_eq!(heading.x, tab.x + frame.tab_width);
    assert_eq!(heading.y, tab.y);
    assert!(heading.x + text::width(&heading.text, heading.size, false) <= frame.x + frame.width);
    let legend = d.legend.unwrap();
    let lines = &legend.labels[1..];
    assert_eq!(lines.len(), 3);
    assert!(lines[2].text.ends_with('…'));
    assert!(lines.windows(2).all(|pair| (pair[1].y - pair[0].y - 16.5).abs() < 0.01));
}

#[test]
fn two_lines_of_legend_text_fit_beside_the_sample() {
    let ws = load(&[Source {
        name: "delivery.c4".into(),
        text: include_str!("../../../examples/delivery/delivery.c4").into(),
    }]);
    let view = ws.model.compute_view("operations").unwrap();
    let d = layout(&view, &ws.model.colors);
    let legend = d.legend.unwrap();
    assert_eq!(legend.nodes.len() + legend.edges.len(), 5);
    assert!(legend.height < 80.0);
    assert!(legend.labels.len() > 6);
    assert!(
        legend.labels.iter().all(|l| !l.text.ends_with('…')
            && l.x + text::width(&l.text, l.size, l.bold) <= legend.x + legend.width)
    );
}

#[test]
fn a_short_legend_shares_one_line_with_its_heading() {
    let d = drawn(
        "specification { element box { notation 'Service' } }
        model { a = box; b = box; c = box }
        views { view index { include * } }",
    );
    let legend = d.legend.unwrap();
    let title = &legend.labels[0];
    let sample = &legend.nodes[0];
    assert!(title.x + text::width(&title.text, title.size, true) < sample.x);
    assert!(title.y > sample.y && title.y < sample.y + sample.height);
    assert!(legend.width < d.width - 2.0 * LEGEND_MARGIN);
    assert_eq!(legend.height, sample.height + 2.0 * crate::legend::LEGEND_PAD);
}

#[test]
fn nested_sequence_headers_keep_interleaved_participants_together() {
    let d = drawn(
        "specification { element box }
    model {
        user=box
        cloud=box { api=box { a=box; b=box } data=box { db=box } }
    }
    views { dynamic view index {
        variant sequence
        user -> cloud.api.a
        cloud.api.a -> cloud.data.db
        cloud.data.db -> cloud.api.b
        cloud.api.b -> cloud.api.b
        include cloud, cloud.api, cloud.data
    }}",
    );
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap();
    assert_eq!(
        d.lifelines.iter().map(|l| l.node.as_str()).collect::<Vec<_>>(),
        ["user", "cloud.api.a", "cloud.api.b", "cloud.data.db"]
    );
    assert_eq!(d.nodes.len(), 7);
    for n in &d.nodes {
        if let Some(parent) = &n.parent {
            let p = node(parent);
            assert!(p.group && p.x < n.x && n.x + n.width < p.x + p.width);
            assert!(p.y < n.y && n.y + n.height < p.y + p.height);
        }
    }
    let api = node("cloud.api");
    assert!(api.x + api.width < node("cloud.data").x);
    assert!(node("cloud").y + node("cloud").height < d.edges[0].path[0].y);
    for e in &d.edges {
        let x = |id: &str| d.lifelines.iter().find(|l| l.node == id).unwrap().from.x;
        assert_eq!(e.path[0].x, x(&e.source));
        assert_eq!(e.markers[0].points[0].x, x(&e.target));
    }
}

#[test]
fn legends_merge_equivalent_paints_but_keep_distinct_keys() {
    let d = drawn(
        "specification { element box { notation 'Service' } }
    model {
        a = box
        b = box { style { color blue } }
        c = box { style { color red } }
        d = box { notation 'External' }
    }
    views { view index { include * } }",
    );
    let legend = d.legend.unwrap();
    let titles: Vec<_> = legend.nodes.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(titles, ["Service", "Service", "External"]);
    assert_eq!(legend.labels.iter().filter(|l| l.text == "Service").count(), 1);
    assert!(legend.nodes[1].x + SAMPLE_W < legend.labels[1].x);
    assert_ne!(legend.nodes[0].fill, legend.nodes[1].fill);
}

#[test]
fn descriptions_only_grow_the_card_when_the_end_fits() {
    let card = |words: usize| {
        let d = drawn(&format!(
            "specification {{ element box }} model {{ a = box 'A' '{}' }}
             views {{ view index {{ include * }} }}",
            "word ".repeat(words)
        ));
        d.nodes.into_iter().next().unwrap()
    };
    let five = card(34);
    assert_eq!(five.labels.len(), 6);
    assert!(!five.labels.last().unwrap().text.ends_with('…'));
    let long = card(100);
    assert_eq!(long.labels.len(), 5);
    assert!(long.labels.last().unwrap().text.ends_with('…'));
    assert!(long.height < five.height);
}

#[test]
fn rank_selectors_align_connected_boxes_and_parallel_calls_have_distinct_paths() {
    let d = drawn(
        "
        specification { element service; element db }
        model {
            a = service
            b = service
            c = db
            a -> b 'calls'
            b -> c 'writes'
            b -> c 'reads'
        }
        views { view index {
            include *
            include b -> c with { multiple true }
            rank same { element.kind = service }
        } }",
    );
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).expect(id);
    assert_eq!(node("a").y, node("b").y);
    assert!(node("c").y > node("b").y);
    let calls: Vec<_> = d.edges.iter().filter(|e| e.source == "b").collect();
    assert_eq!(calls.len(), 2);
    assert_ne!(calls[0].id, calls[1].id);
    assert_ne!(calls[0].path, calls[1].path);
}

#[test]
fn third_distance_only_spaces_outer_containers_on_the_same_rank() {
    for direction in ["TopBottom", "BottomTop", "LeftRight", "RightLeft"] {
        let draw = |gap: &str| {
            drawn(&format!(
                "specification {{ element box }}
            model {{
                shop = box {{ api = box {{ one = box two = box }} db = box }}
                mail = box user = box
            }}
            views {{ view index {{
                include shop, shop.**, mail, user
                autoLayout {direction} 0 44 {gap}
            }} }}"
            ))
        };
        let distance = |diagram: &Diagram, a: &str, b: &str| {
            let node = |id: &str| diagram.nodes.iter().find(|n| n.id == id).unwrap();
            let (a, b) = (node(a), node(b));
            if matches!(direction, "TopBottom" | "BottomTop") {
                b.x - a.x - a.width
            } else {
                b.y - a.y - a.height
            }
        };
        let (default, zero, spaced) = (draw(""), draw("0"), draw("110"));
        assert_eq!(distance(&spaced, "shop", "mail"), 110.0);
        assert_eq!(distance(&default, "shop", "mail"), distance(&zero, "shop", "mail"));
        assert_eq!(distance(&spaced, "shop.api", "shop.db"), distance(&default, "shop.api", "shop.db"));
        assert_eq!(distance(&spaced, "shop.api.one", "shop.api.two"), 44.0);
        assert_eq!(distance(&spaced, "mail", "user"), 44.0);
    }
}

#[test]
fn third_distance_applies_to_sibling_view_groups() {
    let diagram = drawn(
        "specification { element box }
        model { one = box two = box }
        views { view index {
            group 'A' { include one }
            group 'B' { include two }
            autoLayout TopBottom 0 0 95
        } }",
    );
    let groups: Vec<_> = diagram.nodes.iter().filter(|n| n.group).collect();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[1].x - groups[0].x - groups[0].width, 95.0);
}

#[test]
fn fixed_boxes_fit_the_contents_to_the_outline() {
    for position in ["top", "bottom", "left", "right"] {
        let d = drawn(&format!(
            "
            specification {{ element box {{ style {{ sizing fixed; shape browser }} }} }}
            model {{
                a = box 'A'
                b = box 'A very long title that needs wrapping even when the font is small'
                    'A description spanning several lines of text' 'Rust' {{
                    icon 'data:image/svg+xml;base64,PHN2Zy8+'
                    style {{ iconPosition {position}; iconSize xl; textSize xl; padding xl; multiple true }}
                }}
                c = box 'A very long title that needs wrapping' {{ style {{ sizing auto }} }}
                d = box 'A' {{ style {{ size lg }} }}
            }}
            views {{ view index {{ include * }} }}"
        ));
        let node = |id| d.nodes.iter().find(|n| n.id == id).unwrap();
        let (a, b) = (node("a"), node("b"));
        assert_eq!((a.width, a.height), (b.width, b.height));
        assert!(node("c").width > a.width && node("d").width > a.width);
        assert_eq!(b.behind.len(), 1);
        assert!(b.title.ends_with("small"));
        // An oversized vertical icon leaves room for just the title.
        let vertical = matches!(position, "top" | "bottom");
        assert!(b.labels.iter().any(|l| l.role == TextRole::Title && l.text.ends_with('…')));
        assert_eq!(b.labels.iter().any(|l| l.role == TextRole::Technology), !vertical);
        assert!(!b.labels.iter().any(|l| l.role == TextRole::Description));
        let icon = b.icon.as_ref().unwrap();
        let top = b.y + shape::BROWSER_BAR;
        assert!(icon.y >= top && icon.y + icon.height <= b.y + b.height);
        assert!(icon.x >= b.x && icon.x + icon.width <= b.x + b.width);
        for l in &b.labels {
            assert!(l.size >= if l.role == TextRole::Title { 12.0 } else { 10.0 });
            let width = text::width(&l.text, l.size, l.bold);
            let left = if l.anchor == Anchor::Middle { l.x - width / 2.0 } else { l.x };
            assert!(left >= b.x && left + width <= b.x + b.width);
            assert!(l.y - l.size >= top && l.y < b.y + b.height);
            assert!(
                left >= icon.x + icon.width
                    || left + width <= icon.x
                    || l.y - l.size >= icon.y + icon.height
                    || l.y + l.size * 0.25 <= icon.y,
                "{position}: {l:?}"
            );
        }
    }
}

#[test]
fn fixed_text_stays_readable_and_uses_available_space() {
    let d = drawn("
        specification { element service { style { sizing fixed } } }
        model {
            worker = service 'Order fulfillment and verification worker for the whole warehouse'
                'Handles paid orders, refunds, partial shipments and the rest of the backlog that accumulates overnight'
                'Rust, Tokio, Postgres'
            api = service 'API' { style { size xl } }
            free = service 'Free' { style { size xl; sizing auto } }
        }
        views { view index { include * } }");
    let node = |id| d.nodes.iter().find(|n| n.id == id).unwrap();
    let worker = node("worker");
    assert_eq!((worker.width, worker.height), (150.0, 76.0));
    assert!(worker.title.ends_with("warehouse"));
    let labels = &worker.labels;
    assert_eq!(labels.len(), 4);
    assert_eq!(labels[2].role, TextRole::Technology);
    assert_eq!(labels[3].role, TextRole::Description);
    assert!(labels[1].text.ends_with('…') && labels[3].text.ends_with('…'));
    for l in labels {
        assert!(l.size >= if l.role == TextRole::Title { 12.0 } else { 10.0 });
        assert!(text::width(&l.text, l.size, l.bold) <= worker.width - 2.0 * measure::PAD_X);
    }

    let (fixed, auto) = (node("api"), node("free"));
    assert_eq!((fixed.width, fixed.height), (auto.width, auto.height));
    assert_eq!(fixed.labels[0].size, auto.labels[0].size);
    assert_eq!(fixed.labels[0].size, 16.8);
}

#[test]
fn nested_stacks_keep_their_padding_on_every_side_after_turning() {
    for direction in ["TopBottom", "BottomTop", "LeftRight", "RightLeft"] {
        let d = drawn(&format!(
            "
            specification {{ element box; deploymentNode vm }}
            model {{ a = box; b = box; a -> b }}
            deployment {{ vm host {{ instanceOf a; instanceOf b }} }}
            views {{ deployment view index {{
                group 'Outer' {{
                    size lg; padding lg; multiple true; textSize xl
                    group 'A long title that must still fit inside the smaller frame' {{
                        padding xs; multiple true; textSize sm; include host.a
                    }}
                }}
                include host.b
                autoLayout {direction}
            }} }}"
        ));
        let node = |id| d.nodes.iter().find(|n| n.id == id).unwrap();
        let (outer, inner, child) = (node("@group1"), node("@group2"), node("host.a"));
        assert!(outer.labels[0].size > inner.labels[0].size);
        assert_eq!(d.edges.len(), 1);
        for (frame, member, pad) in [(outer, inner, 47.0), (inner, child, 12.0)] {
            let back = frame.behind[0];
            assert_eq!((back.x, back.y), (frame.x + STACK, frame.y + STACK));
            let last = member.behind.last().copied().unwrap_or(Point { x: member.x, y: member.y });
            assert!(member.x >= frame.x + pad, "{direction} {}", frame.id);
            assert!(last.x + member.width <= frame.x + frame.width - pad + 0.01, "{direction} {}", frame.id);
            assert!(
                last.y + member.height <= frame.y + frame.height - pad + 0.01,
                "{direction} {}",
                frame.id
            );
            let title = &frame.labels[0];
            assert!(title.y + title.size * 0.3 < member.y);
            assert!(title.x + text::width(&title.text, title.size, true) <= frame.x + frame.width);
        }
    }
}

#[test]
fn transparent_paints_reach_groups_boxes_captions_and_legend_samples() {
    let d = drawn(
        "specification {
        color mist rgba(0,0,0,50%)
        color solid #000000
        element service { notation 'Service' }
    }
    model {
        a = service { style { color mist } }
        b = service { style { color solid } }
        a -> b 'uses' { style { color mist } }
    }
    views { view index {
        group 'Half' { color mist; opacity 50%; include a }
        group 'Full' { color mist; opacity 100%; include b }
    } }",
    );
    let node = |id| d.nodes.iter().find(|n| n.id == id).unwrap();
    let alpha = 0.502;
    assert_eq!(node("a").fill_opacity, alpha);
    assert_eq!(node("b").fill_opacity, 1.0);
    assert_eq!(node("a").labels[0].color, "#000000");
    assert_eq!(node("b").labels[0].color, "#ffffff");
    assert_eq!(node("@group1").fill_opacity, 0.5 * alpha);
    assert_eq!(node("@group2").fill_opacity, alpha);
    assert_eq!(node("@group1").stroke, "#00000080");
    assert_eq!(d.edges[0].color, "#000000");
    assert_eq!(d.edges[0].caption_fill.as_deref(), Some("#00000080"));
    assert_eq!(d.edges[0].labels[0].color, "#000");
    let samples = d.legend.unwrap().nodes;
    assert_eq!(samples.len(), 2);
    assert_ne!(samples[0].fill_opacity, samples[1].fill_opacity);
}

#[test]
fn exporting_a_viewer_diagram_matches_layout_for_the_same_background() {
    let ws = load(&[Source {
        name: "test.c4".into(),
        text: "
        specification { color mist #12345640 element service { notation 'A service' style { color mist } } }
        model { a = service 'API' b = service 'Store' a -> b 'calls' { color mist } }
        views { view index { group 'System' { color mist; include a, b } } }"
            .into(),
    }]);
    let view = ws.model.compute_view("index").unwrap();
    let viewer = layout(&view, &ws.model.colors);
    assert!(viewer.nodes.iter().flat_map(|n| &n.labels).all(|l| l.neutral));
    for bg in ["#111", "#fff"] {
        let options = Options { background: Some(bg), ..Default::default() };
        let fixed = layout_with(&view, &ws.model.colors, options);
        assert_eq!(viewer.on_background(bg.into()), fixed);
        assert!(fixed.legend.unwrap().labels.iter().all(|l| !l.neutral));
    }
}

#[test]
fn orthogonal_loops_keep_their_four_corners_on_steps_and_lifelines() {
    for variant in ["", "variant sequence"] {
        let source = |routing| {
            format!(
                "specification {{ element box }}
            model {{ a = box }}
            views {{ dynamic view index {{ {routing} {variant} a -> a 'Retry' }} }}"
            )
        };
        assert_eq!(drawn(&source("")), drawn(&source("routing spline")));
        let diagram = drawn(&source("routing: ortho"));
        let edge = &diagram.edges[0];
        assert_eq!(edge.markers.len(), 1);
        assert_eq!(edge.path.len(), 10);
        let [a, b, c, d] = [0, 3, 6, 9].map(|i| edge.path[i]);
        assert!(a.y == b.y && b.x == c.x && c.y == d.y || a.x == b.x && b.y == c.y && c.x == d.x);
    }
}

fn arranged(routing: &str, edges: &str) -> Diagram {
    let ws = load(&[
        Source {
            name: "model.c4".into(),
            text: format!(
                "specification {{ element box }}
        model {{ a = box 'Live' b = box 'Other' a -> b 'Calls' }}
        views {{ view test {{ include * {routing} }} }}"
            ),
        },
        Source {
            name: ".likec4/test.likec4.snap".into(),
            text: format!(
                "{{id:'test',
        bounds:{{x:-20,y:-10,width:600,height:240}},
        nodes:[{{id:'b',x:340,y:40,width:200,height:100}},
               {{id:'a',x:0,y:40,width:160,height:100,title:'Old'}}],edges:{edges}}}"
            ),
        },
    ]);
    assert!(ws.diagnostics.is_empty(), "{:?}", ws.diagnostics);
    layout(&ws.model.compute_view("test").unwrap(), &ws.model.colors)
}

#[test]
fn manual_layout_preserves_boxes_curve_and_caption_with_live_content() {
    let d = arranged(
        "",
        "[{source:'a',target:'b',label:'Old',
        points:[[160,90],[205,150],[275,150],[330,90]],
        labelBBox:{x:210,y:40,width:80,height:30}}]",
    );
    assert_eq!((d.width, d.height), (600.0, 240.0));
    let a = &d.nodes[0];
    assert_eq!((a.x, a.y, a.width, a.height), (20.0, 50.0, 160.0, 100.0));
    assert_eq!(a.labels[0].text, "Live");
    let e = &d.edges[0];
    assert_eq!(e.path.len(), 4);
    assert_eq!((e.path[1].x, e.path[1].y), (225.0, 160.0));
    assert_eq!(e.labels[0].text, "Calls");
    assert_eq!(e.labels[0].x, 270.0);
    assert_eq!(e.markers[0].points[0].x, 360.0);
}

#[test]
fn manual_boxes_support_new_and_moved_edges() {
    for edges in [
        "[]",
        "[{source:'a',target:'b',points:[[50,90],[700,90]],labelBBox:{x:900,y:900,width:100,height:40}}]",
    ] {
        let d = arranged("routing ortho", edges);
        let e = &d.edges[0];
        assert!(e.path.len() >= 4);
        assert_eq!(e.path[0].x, 180.0);
        assert_eq!(e.markers[0].points[0].x, 360.0);
        assert!(e.labels[0].x < 360.0);
        assert!(e.path.windows(2).all(|p| p[0].x == p[1].x || p[0].y == p[1].y));
    }
    let d = arranged("", "[{source:'a',target:'b',controlPoints:[{x:245,y:190}]}]");
    assert!(d.edges[0].path.iter().any(|point| point.y > 155.0));
}

#[test]
fn manual_orthogonal_bends_stay_square_even_with_four_points() {
    let d =
        arranged("routing ortho", "[{source:'a',target:'b',points:[[160,60],[250,60],[250,120],[330,120]]}]");
    let e = &d.edges[0];
    assert_eq!(e.path.len(), 10);
    assert_eq!((e.path[3].x, e.path[3].y), (270.0, 70.0));
    assert_eq!((e.path[6].x, e.path[6].y), (270.0, 130.0));
    let d = arranged("routing ortho", "[{source:'a',target:'b',controlPoints:[{x:245,y:190}]}]");
    assert!(d.edges[0].path.iter().any(|point| point.y > 155.0));
    assert!(d.edges[0].path.windows(2).all(|p| p[0].x == p[1].x || p[0].y == p[1].y));
}
