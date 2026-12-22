// Exercise the assembled Pages artifact, including paths emitted by Hugo's minifier.
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, sep } from "node:path";

const root = process.argv[2];
const dev = process.argv[3] === "dev";
const base = new URL(dev ? "/dev/" : "/", "https://rustc4.com");
const other = dev ? "/" : "/dev/";
const home = readFileSync(join(root, "index.html"), "utf8");
assert.ok(home.includes('href=' + other + '>') || home.includes('href="' + other + '"'));
assert.equal(home.includes("noindex"), dev);
const read = path => readFileSync(join(root, path), "utf8");
assert.match(home, /<video\b[^>]*\bsrc="?[^"\s>]*review-loop\.mp4/);
assert.match(read("docs/review/index.html"), /<img\b[^>]*\bsrc="?[^"\s>]*review-loop\.gif/);
const json = path => JSON.parse(read(path));
function check(link, from = base) {
  const url = new URL(link, from);
  if (url.origin !== base.origin) return;
  if (link === other) return; // The version switch points outside this artifact.
  assert.ok(url.pathname.startsWith(base.pathname), link);
  let path = url.pathname.slice(base.pathname.length);
  if (!path || path.endsWith("/")) path += "index.html";
  assert.ok(statSync(join(root, path)).isFile(), link);
  if (url.hash) {
    const ids = Array.from(read(path).matchAll(/\sid=["']?([^"'\s>]+)/g), m => m[1]);
    assert.ok(ids.includes(decodeURIComponent(url.hash.slice(1))), url.href);
  }
}
for (const file of readdirSync(root, { recursive: true })) {
  if (!file.endsWith(".html")) continue;
  const from = new URL(file, base);
  const html = read(file);
  if (!file.startsWith("viewer" + sep)) {
    const canonical = html.match(/<link rel="?canonical"? href="?([^"\s>]+)/);
    assert.equal(canonical?.[1], new URL("./", from).href, file);
  }
  for (const match of html.matchAll(/\s(?:href|src|data-svg|data-viewer|data-index|data-bundle)=["']?([^"'\s>]+)/g)) {
    check(match[1], from);
  }
}
const playground = read("playground/index.html");
assert.match(playground, dev ? /data-channel="?dev/ : /data-channel="?stable/);
const examples = ["shop", "rustc4", "letsencrypt", "library", "delivery", "bigbank"];
assert.equal(playground.match(/data-bundle=/g).length, examples.length);
const pages = json("index.json");
assert.ok(pages.length >= 10);
for (const page of pages) {
  check(page.url);
  assert.ok(page.text.length > 100 && page.title);
}
assert.equal(read("index.html").match(/data-svg=/g).length, 7);
for (const id of examples) {
  assert.ok(playground.includes("models/" + id + ".json"), id);
  const { sources } = json("models/" + id + ".json");
  assert.ok(sources.some(s => s.name.endsWith(".c4") && s.text.includes("model")));
  check("models/" + id + "/index.svg");
}
check("viewer/rustc4_bg.wasm");
