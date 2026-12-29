// Loads the real wasm-bindgen output in Node and exercises the API, proving
// the Rust -> wasm -> JS path without a browser. What the viewer does is
// tested in //core/c4_ui; this is about what crosses the boundary and how.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import init, { C4Ui } from "./rustc4_wasm_bindgen/rustc4.js";

const wasm = await readFile(new URL("./rustc4_wasm_bindgen/rustc4_bg.wasm", import.meta.url));
await init({ module_or_path: wasm });

const text = await readFile(new URL("../../examples/shop.c4", import.meta.url), "utf8");
const sources = JSON.stringify([{ name: "shop.c4", text }]);

// The screen is JSON; the diagram is SVG.
const ui = new C4Ui(sources, true);
let screen = JSON.parse(ui.screen());
assert.equal(screen.title, "Landscape");
assert.equal(screen.view, "index");
assert.deepEqual(
  screen.views.map((v) => [v.id, v.text, v.selected]),
  [
    ["view.index", "Landscape", true],
    ["view.shop", "Inside the shop", false],
    ["view.api", "Inside the API", false],
    ["view.orders", "An order, end to end", false],
    ["view.checkout", "Placing an order", false],
    ["view.checkoutSequence", "Placing an order, as a sequence", false],
    ["view.production", "Production", false],
  ],
);
assert.equal(screen.diagram, undefined, "the diagram does not cross as JSON");
assert.equal(screen.editor.text, text);

let svg = ui.svg(undefined);
assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 \d+ \d+"/);
assert.match(svg, /<g class="node" data-id="shop" data-kind="system" data-view="shop">/);
assert.ok(!svg.includes('<rect width='), "transparent unless asked");
assert.match(ui.svg("#ffffff"), /<rect width="\d+" height="\d+" fill="#ffffff"\/>/);

// A tap returns the next screen.
screen = JSON.parse(ui.tap("open.shop"));
assert.equal(screen.view, "shop");
assert.equal(screen.back.id, "back");
assert.notEqual(ui.svg(undefined), svg);
screen = JSON.parse(ui.tap("node.shop.api"));
assert.equal(screen.selected, "node.shop.api");
assert.equal(screen.details.title, "API");

// An edit returns the screen too, problems and all.
screen = JSON.parse(ui.setSource(0, text.replace("customer -> shop.web", "customer -> shop.webb")));
assert.equal(screen.problems.length, 1);
assert.equal(screen.problems[0].text, "There is no element 'shop.webb'.");
assert.ok(ui.svg(undefined).startsWith("<svg"), "what could be understood is still drawn");

// Files can be added, and the sources come back out to be kept.
screen = JSON.parse(ui.tap("file.add"));
assert.deepEqual(screen.editor.files.map((f) => f.text), ["shop.c4", "file-2.c4"]);
assert.equal(screen.editor.file, 1);
ui.setSource(1, "// more");
assert.deepEqual(JSON.parse(ui.sources()).map((s) => s.name), ["shop.c4", "file-2.c4"]);
assert.equal(JSON.parse(ui.sources())[1].text, "// more");
assert.equal(JSON.parse(ui.tap("file.remove")).editor.files.length, 1);

// A review comes in as its file's text; what is said goes out as a list to
// send to whoever keeps it.
const reviewed = new C4Ui(sources, false);
assert.equal(JSON.parse(reviewed.screen()).review, null);
assert.equal(reviewed.takeChanges(), "[]");
screen = JSON.parse(reviewed.setReview(""));
assert.equal(screen.review.id, "review");
reviewed.tap("node.shop");
screen = JSON.parse(reviewed.say("comment", "Too big?"));
assert.equal(screen.pins[0].id, "node.shop");
assert.equal(screen.details.discussion.threads[0].messages[0].who, "You");
assert.deepEqual(JSON.parse(reviewed.takeChanges()), [
  { do: "comment", view: "index", on: "node.shop", about: "Shop", author: "reviewer", text: "Too big?" },
]);
assert.equal(reviewed.takeChanges(), "[]");
// What is written waits to be sent.
assert.equal(screen.pins[0].turn, "unsent");
assert.deepEqual([screen.send.detail, screen.send.enabled], ["1", true]);
screen = JSON.parse(reviewed.tap("send"));
assert.equal(screen.send.enabled, false);
assert.equal(reviewed.takeChanges(), '[{"do":"send"}]');
const kept = {
  threads: [
    {
      id: 1,
      view: "index",
      on: "node.shop",
      about: "Shop",
      state: "open",
      messages: [
        { author: "reviewer", text: "Too big?" },
        { author: "agent", text: "Split in two." },
      ],
    },
  ],
};
screen = JSON.parse(reviewed.setReview(JSON.stringify(kept)));
assert.equal(screen.pins[0].turn, "reviewer");
assert.equal(screen.details.discussion.threads[0].messages.length, 2);

// The design last accepted comes in as sources do; what differs from it is
// in the screen and drawn in the SVG.
screen = JSON.parse(reviewed.setBaseline(JSON.stringify([{ name: "shop.c4", text: text.replace("'Shop'", "'Store'") }])));
assert.equal(screen.views[0].detail, "changed");
assert.deepEqual([screen.changes.detail, screen.changes.selected, screen.accept.enabled], ["1", false, true]);
assert.match(reviewed.svg(undefined), /data-id="shop" data-kind="system" data-view="shop" data-delta="changed"/);
screen = JSON.parse(reviewed.tap("accept"));
assert.equal(screen.changes, null);
// It says which design was accepted: the one that was showing.
const [accepted] = JSON.parse(reviewed.takeChanges());
assert.equal(accepted.do, "accept");
assert.match(accepted.design, /^[0-9a-f]{16}$/);
assert.ok(!reviewed.svg(undefined).includes("data-delta"));

// For a host with comments of its own: what a place is called, where it is,
// and showing it.
const hosted = new C4Ui(sources, false);
assert.deepEqual(JSON.parse(hosted.spot("node.shop")), {
  anchor: "index/node.shop",
  label: "Shop · Landscape",
  detail: "The system shop, as view index shows it. Written at shop.c4:47.",
});
assert.equal(JSON.parse(hosted.spot("canvas")).anchor, "index/view");
const pin = JSON.parse(hosted.place("index/node.shop"));
assert.ok(pin.x > 0 && pin.y > 0);
assert.equal(hosted.place("shop/node.shop.api"), "null");
screen = JSON.parse(hosted.reveal("shop/node.shop.api"));
assert.deepEqual([screen.view, screen.selected], ["shop", "node.shop.api"]);
assert.notEqual(hosted.place("shop/node.shop.api"), "null");

// What whoever keeps the review would not have is said on the screen.
screen = JSON.parse(reviewed.notKept('[{"do":"reply","thread":9,"author":"reviewer","text":"Lost?"}]', "There is no thread 9.\n"));
assert.equal(screen.notice.text, "What you wrote was not kept: “Lost?”. There is no thread 9.");
assert.equal(JSON.parse(reviewed.tap(screen.notice.id)).notice, null);
assert.equal(JSON.parse(reviewed.notKept("not json", "Why")).notice, null);

// Sources that are not JSON are no sources.
const empty = new C4Ui("not json", false);
screen = JSON.parse(empty.screen());
assert.equal(screen.views.length, 0);
assert.equal(empty.svg(undefined), "");
assert.equal(screen.editor, null);
assert.match(screen.empty, /^No model is open/);

// A viewer opened from a bundle has only in-memory sources. Editing the
// provider's config must change the imported icon without a CLI reload.
const config = (dir) => JSON.stringify({ name: "lib", imageAliases: { "@art": dir } });
const projects = new C4Ui(JSON.stringify([
  { name: "shop/.likec4rc", text: '{"name":"shop"}' },
  { name: "shop/main.c4", text: "import db from 'lib' views { view index { include db } }" },
  { name: "lib/.likec4rc", text: config("icons") },
  { name: "lib/main.c4", text: "specification { element box } model { db = box { icon @art/db.svg } }" },
  { name: "lib/icons/db.svg", text: "<svg/>" },
]), true);
assert.equal(JSON.parse(projects.screen()).problems.length, 0);
assert.match(projects.svg(undefined), /data-id="@lib\.db"/);
assert.match(projects.svg(undefined), /data:image\/svg\+xml;base64,PHN2Zy8\+/);
const missing = JSON.parse(projects.setSource(2, config("moved")));
assert.ok(missing.problems.some((p) => p.text.includes("lib/moved/db.svg")));
assert.equal(JSON.parse(projects.setSource(2, config("icons"))).problems.length, 0);
projects.free();

// The viewer can compare a proposal using only the bundled source.
const receipts = await readFile(new URL("../../examples/receipts.c4", import.meta.url), "utf8");
const preview = new C4Ui(JSON.stringify([{ name: "receipts.c4", text: receipts }]), false);
const checkout = JSON.parse(preview.tap("view.checkout"));
const current = preview.svg(undefined);
assert.deepEqual(checkout.proposals.rows.map((item) => item.text), ["Current design", "Queue receipts"]);
screen = JSON.parse(preview.tap(checkout.proposals.rows[1].id));
assert.equal(screen.changes.detail, "4");
assert.match(preview.svg(undefined), /data-id="queue"/);
assert.match(preview.svg(undefined), /Sends receipt/);
preview.tap("marks");
assert.doesNotMatch(preview.svg(undefined), /Sends receipt/);
preview.tap(checkout.proposals.rows[0].id);
assert.equal(preview.svg(undefined), current);
preview.setReview("");
preview.tap("diff.asyncReceipts");
preview.tap("node.queue");
preview.say("comment", "Who retries delivery?");
preview.tap("send");
const [note, send] = JSON.parse(preview.takeChanges());
assert.deepEqual([note.proposal, note.view, note.on], ["asyncReceipts", "checkout", "node.queue"]);
assert.deepEqual(send, { do: "sendProposal", proposal: "asyncReceipts" });
assert.equal(JSON.parse(preview.tap("base")).pins.length, 0);
assert.equal(JSON.parse(preview.tap("diff.asyncReceipts")).pins[0].id, "node.queue");
preview.free();

console.log("ok");
