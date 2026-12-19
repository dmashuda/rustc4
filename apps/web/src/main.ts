// Renderer only: draws the Rust Screen and reports what the user touched.
// Which view is showing, what a click on a box does, what the panels say
// and how the diagram looks all come from //core. What is here besides
// drawing: panning and zooming, where the source comes from and is kept,
// the address bar, turning a diagram into a downloaded file, carrying a
// review between Rust and the server that keeps it, and, shown inside
// something with comments of its own, telling that where they belong.
import init, { C4Ui } from "../../../bindings/wasm/rustc4_wasm_bindgen/rustc4.js";

// The .wasm is copied next to main.js by //apps/web:site.
await init({ module_or_path: new URL("./rustc4_bg.wasm", import.meta.url) });

// ------------------------------------------------------------------ types --
// The shape of c4_ui's Screen as JSON; see core/c4_ui/src/lib.rs.

type Item = { id: string; text: string; detail: string; hint: string; selected: boolean; enabled: boolean };
type Section = { title: string; rows: Item[] };
// A folder of views: what is in it comes only while it is open.
type Folder = { item: Item; folders: Folder[]; views: Item[] };
// A text at length, as c4_ui read it (core/c4_ui/src/text.rs): blocks, one
// under another, each of spans. No Markdown reaches here.
type Span =
  | { kind: "text" | "code"; text: string }
  | { kind: "strong" | "emphasis" | "strike"; spans: Span[] }
  | { kind: "link"; url: string; spans: Span[] }
  | { kind: "tap"; item: Item }
  | { kind: "break" };
type Block =
  | { kind: "paragraph"; spans: Span[] }
  | { kind: "heading"; level: number; spans: Span[] }
  | { kind: "list"; ordered: boolean; start: number; items: Block[][] }
  | { kind: "quote"; blocks: Block[] }
  | { kind: "code"; text: string }
  | { kind: "table"; head: Span[][]; rows: Span[][][] }
  | { kind: "rule" };
// A review, as c4_ui shows it (core/c4_ui/src/review.rs).
type Author = "reviewer" | "agent";
// What is to happen next to a thread: the reviewer is to send what they
// wrote, or to answer; the agent is to; or it is settled.
type Turn = "unsent" | "reviewer" | "agent" | "resolved";
type Pin = { id: string; x: number; y: number; text: string; hint: string; turn: Turn };
type Compose = { id: string; placeholder: string; send: string };
type Said = { who: string; author: Author; delivery: "draft" | "sent" | "seen"; note: string; text: Block[] };
type Conversation = {
  id: string;
  title: string;
  status: string;
  turn: Turn;
  messages: Said[];
  reply: Compose | null;
  actions: Item[];
};
type Discussion = { title: string; threads: Conversation[]; compose: Compose; resolved: Item | null };
type Details = {
  title: string;
  subtitle: string;
  technology: string;
  description: Block[];
  tags: { name: string; fill: string; text: string }[];
  links: Link[];
  actions: Item[];
  sections: Section[];
  discussion: Discussion | null;
  close: Item;
};
type Problem = { file: string; line: number; col: number; error: boolean; text: string };
type Editor = { title: string; files: Item[]; add: Item; remove: Item | null; file: number; text: string };
type Export = { kind: "Svg" | "Png"; text: string; hint: string; fileName: string };
type Link = { url: string; text: string };
type Screen = {
  title: string;
  description: string;
  links: Link[];
  view: string;
  viewsTitle: string;
  folders: Folder[];
  views: Item[];
  back: Item | null;
  legend: Item | null;
  empty: string;
  selected: string;
  related: string[];
  pins: Pin[];
  review: Item | null;
  send: Item | null;
  changes: Item | null;
  accept: Item | null;
  notice: Item | null;
  details: Details | null;
  exports: Export[];
  problemsTitle: string;
  problems: Problem[];
  editor: Editor | null;
  status: string;
  controls: { zoomIn: string; zoomOut: string; fit: string };
};
type Source = { name: string; text: string };

// ---------------------------------------------------------------- sources --
// A published site has its model beside the page (model.json, written by
// `rustc4 build`) and only shows it. `rustc4 serve` says with the model
// where to listen for its files changing (`changes`), and the page then
// reads it again; and, if the model is being reviewed, where what is said
// about it is kept (`review`) and the design last accepted (`baseline`), to
// show what has changed since. Without a model this is the playground:
// the source is edited here and kept in the browser.

// The documentation gallery embeds the editor with a separate draft per example.
const requested = new URLSearchParams(location.search).get("example");
const example = requested && /^[a-z]+$/.test(requested) ? requested : null;
const draft = location.pathname.includes("/dev/") ? ".dev." : ".";
const STORE_KEY = "rustc4.playground.v1" + (example ? draft + example : "");

function stored(): Source[] | null {
  try {
    const saved = JSON.parse(localStorage.getItem(STORE_KEY) ?? "null");
    if (Array.isArray(saved) && saved.every((s) => typeof s?.name === "string" && typeof s?.text === "string")) {
      return saved;
    }
  } catch {
    // Unreadable or unavailable storage: start from the example.
  }
  return null;
}

function store(sources: Source[]) {
  try {
    localStorage.setItem(STORE_KEY, JSON.stringify(sources));
  } catch {
    // A private window: the edit still shows, it just is not kept.
  }
}

type Published = { sources: Source[]; baseline: Source[] | null; changes: string | null; review: string | null };

/// The model beside the page, if there is one.
async function published(): Promise<Published | null> {
  try {
    const response = await fetch("model.json", { cache: "no-store" });
    if (response.ok) {
      const model = await response.json();
      if (Array.isArray(model?.sources)) {
        const said = (name: string) => response.headers.get(name);
        const baseline = Array.isArray(model.baseline) ? model.baseline : null;
        return { sources: model.sources, baseline, changes: said("x-rustc4-changes"), review: said("x-rustc4-review") };
      }
    }
  } catch {
    // No model here.
  }
  return null;
}

async function loadSources(): Promise<Published & { editable: boolean }> {
  const model = await published();
  if (model) return { ...model, editable: false };
  const saved = stored();
  if (saved) return { sources: saved, baseline: null, editable: true, changes: null, review: null };
  if (example) {
    try {
      const response = await fetch(`../models/${example}.json`);
      if (!response.ok) throw new Error(response.statusText);
      const { sources } = await response.json();
      return { sources, baseline: null, editable: true, changes: null, review: null };
    } catch (error) {
      document.body.textContent = "Could not load the example. Reload the page to try again.";
      throw error;
    }
  }
  let text = "";
  try {
    const response = await fetch("example.c4");
    if (response.ok) text = await response.text();
  } catch {
    // Start empty; the screen says what to type.
  }
  return { sources: [{ name: "model.c4", text }], baseline: null, editable: true, changes: null, review: null };
}

const { sources, baseline, editable, changes, review } = await loadSources();
const ui = new C4Ui(JSON.stringify(sources), editable);

/// The review as it is kept, for Rust to show; nothing if it cannot be had.
async function kept(): Promise<string | null> {
  if (!review) return null;
  try {
    const response = await fetch(review, { cache: "no-store" });
    if (response.ok) return await response.text();
  } catch {
    // The server went away: what was last shown stays.
  }
  return null;
}

// What was done to the review here and has not reached where it is kept:
// sent in the order it was done, one lot at a time, and held until it has
// been taken or refused. Something typed is not lost to a server that is
// away for a moment, and what was done second does not arrive first.
const unsent: string[] = [];
let sending = false;
let retry = 0;

/// Whether the review showing has in it what is not yet kept: then the
/// review as it is kept must not be shown over it.
const ahead = () => sending || unsent.length > 0;

// Readings of what is kept take time and finish in any order. Each has a
// number, and so has each showing of the review, so that one that began
// before something newer was shown is not shown over it.
let reading = 0;
let showing = 0;

/// Shows the review as whoever keeps it has just said it is.
function showReview(text: string): Screen {
  showing += 1;
  return JSON.parse(ui.setReview(text));
}

/// Shows the model and the design last accepted as they have just been
/// read from where they are kept, if they could be.
function showModel(model: Published | null) {
  if (!model) return;
  ui.setSources(JSON.stringify(model.sources), false);
  if (model.baseline) ui.setBaseline(JSON.stringify(model.baseline));
}

// A reading of the review was not shown, for what was in its way. That
// may have been older than the reading: the answer to something sent
// before another wrote to the review. So it is read again once nothing is
// in the way.
let missed = false;

function catchUp() {
  if (!missed || ahead()) return;
  missed = false;
  void refresh();
}

/// Shows everything as it is where it is kept: the model, the design last
/// accepted and the review.
async function refresh() {
  const [mine, before] = [++reading, showing];
  const [model, now] = await Promise.all([published(), kept()]);
  // A later reading has begun: it shows what there is.
  if (mine !== reading) return;
  showModel(model);
  // Not over a review shown since this began to read, nor over what was
  // done here and is still on its way there.
  if (now !== null && before === showing && !ahead()) showReview(now);
  else if (now !== null) missed = true;
  if (model || now !== null) draw(JSON.parse(ui.screen()));
  catchUp();
}

/// Sends what was done to the review here to where it is kept, and shows
/// the review as it is there afterwards.
async function sendChanges() {
  const done = ui.takeChanges();
  if (!review) return;
  if (done !== "[]") unsent.push(done);
  if (sending) return;
  sending = true;
  clearTimeout(retry);
  try {
    while (unsent.length > 0) {
      const response = await fetch(review, { method: "POST", headers: { "content-type": "application/json" }, body: unsent[0] });
      const answer = await response.text();
      // It, or something in front of it, cannot just now: as good as
      // nobody there, and tried again.
      if (response.status >= 500) throw new Error(answer);
      if (response.ok) {
        unsent.shift();
        // What the server made of it, once nothing done since is waiting.
        if (unsent.length === 0) draw(showReview(answer));
        continue;
      }
      // Refused: it will not be taken however often it is sent (the
      // design changed under an Accept, say), and what was done after it
      // was done to a review that is not so, while everything as it is
      // kept was being read too. All of it goes, everything is shown as
      // it is kept, and the screen says what was lost and why.
      const lost = unsent.splice(0);
      const [model, now] = await Promise.all([published(), kept()]);
      lost.push(...unsent.splice(0));
      showModel(model);
      if (now !== null) showReview(now);
      draw(JSON.parse(ui.notKept(JSON.stringify(lost.flatMap((lot) => JSON.parse(lot))), answer)));
    }
  } catch {
    // Nobody there to take it: held, and tried again.
    retry = window.setTimeout(sendChanges, 3000);
  } finally {
    sending = false;
    catchUp();
  }
}

const said = await kept();
if (said !== null) ui.setReview(said);
if (baseline) ui.setBaseline(JSON.stringify(baseline));

// -------------------------------------------------------------------- dom --

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const app = $("app");
const canvas = $("canvas");
const world = $("world");
const drawing = $("drawing");
const pins = $("pins");
const source = $<HTMLTextAreaElement>("source");

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<HTMLElementTagNameMap[K]> & { data?: Record<string, string> } = {},
  ...children: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  const { data, ...rest } = props;
  Object.assign(node, rest);
  for (const [key, value] of Object.entries(data ?? {})) node.dataset[key] = value;
  node.append(...children);
  return node;
}

/// A button for an Item: tapping it is all it does.
function button(item: Item, className = ""): HTMLButtonElement {
  const node = el("button", { type: "button", className, textContent: item.text, title: item.hint, disabled: !item.enabled });
  node.dataset.id = item.id;
  node.dataset.selected = String(item.selected);
  node.addEventListener("click", () => tap(item.id));
  return node;
}

// ------------------------------------------------------------ pan and zoom --
// The drawing sits in `world`, moved and scaled over the canvas. None of
// this reaches Rust: it changes how the diagram is looked at, not what it is.

const view = { x: 0, y: 0, k: 1 };
let diagramSize = { w: 0, h: 0 };

function applyView() {
  world.style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.k})`;
  // For what is over the drawing and stays the size it is: a pin.
  world.style.setProperty("--zoom", String(view.k));
  placeThreads();
}

function fit() {
  const { clientWidth: cw, clientHeight: ch } = canvas;
  if (!diagramSize.w || !cw || !ch) return;
  // Whole diagram in view, never blown up past its natural size.
  view.k = Math.min(1, (cw - 32) / diagramSize.w, (ch - 32) / diagramSize.h);
  view.x = (cw - diagramSize.w * view.k) / 2;
  view.y = (ch - diagramSize.h * view.k) / 2;
  applyView();
}

function zoomAt(factor: number, cx: number, cy: number) {
  const k = Math.min(4, Math.max(0.1, view.k * factor));
  view.x = cx - ((cx - view.x) * k) / view.k;
  view.y = cy - ((cy - view.y) * k) / view.k;
  view.k = k;
  applyView();
}

canvas.addEventListener(
  "wheel",
  (event) => {
    event.preventDefault();
    const box = canvas.getBoundingClientRect();
    if (event.ctrlKey || event.metaKey) {
      // A pinch arrives as a wheel with ctrl held.
      zoomAt(Math.exp(-event.deltaY * 0.01), event.clientX - box.left, event.clientY - box.top);
    } else {
      view.x -= event.deltaX;
      view.y -= event.deltaY;
      applyView();
    }
  },
  { passive: false },
);

// Dragging moves the drawing; a press that goes nowhere is a click on
// whatever is under it.
let drag: { id: number; x: number; y: number; moved: boolean } | null = null;

canvas.addEventListener("pointerdown", (event) => {
  if (event.button !== 0) return;
  drag = { id: event.pointerId, x: event.clientX, y: event.clientY, moved: false };
});

canvas.addEventListener("pointermove", (event) => {
  if (!drag || drag.id !== event.pointerId) return;
  const [dx, dy] = [event.clientX - drag.x, event.clientY - drag.y];
  if (!drag.moved && Math.hypot(dx, dy) < 4) return;
  if (!drag.moved) {
    drag.moved = true;
    canvas.setPointerCapture(event.pointerId);
    canvas.dataset.dragging = "true";
  }
  view.x += dx;
  view.y += dy;
  drag.x = event.clientX;
  drag.y = event.clientY;
  applyView();
});

/// The id to tap for what was clicked in the drawing.
function targetId(target: EventTarget | null, opening: boolean): string {
  // A pin is what it is on.
  const pin = target instanceof Element ? target.closest<HTMLElement>("[data-pin]") : null;
  if (pin) return pin.dataset.pin ?? "canvas";
  const hit = target instanceof Element ? target.closest<SVGGElement>("g[data-id]") : null;
  if (!hit || !world.contains(hit)) return "canvas";
  const id = hit.dataset.id ?? "";
  if (hit.classList.contains("node")) {
    const wantsOpen = opening || (target as Element).closest(".open") !== null;
    return wantsOpen && hit.dataset.view ? `open.${id}` : `node.${id}`;
  }
  return opening && hit.dataset.view ? `open.${id}` : `edge.${id}`;
}

function endDrag(event: PointerEvent) {
  if (!drag || drag.id !== event.pointerId) return;
  const moved = drag.moved;
  drag = null;
  delete canvas.dataset.dragging;
  // What lies over the drawing and is tapped as itself (a notice) is not
  // a click on the drawing: its own button says what was tapped.
  const over = event.target instanceof Element && event.target.closest(".notice") !== null;
  if (moved || over || event.type !== "pointerup") return;
  const id = targetId(event.target, false);
  // While the host is taking comments, a click is one on what was clicked.
  if (commenting) comment(id, event);
  else tap(id);
}
canvas.addEventListener("pointerup", endDrag);
canvas.addEventListener("pointercancel", endDrag);

canvas.addEventListener("dblclick", (event) => {
  const id = targetId(event.target, true);
  if (id.startsWith("open.")) tap(id);
});

new ResizeObserver(() => {
  // Keep a diagram that was fitted fitted; leave one the user moved alone.
  if (!userMoved) fit();
}).observe(canvas);
let userMoved = false;
for (const type of ["wheel", "pointermove"] as const) {
  canvas.addEventListener(type, () => (userMoved = userMoved || type === "wheel" || !!drag?.moved), { passive: true });
}

// ---------------------------------------------------------- host comments --
// Shown inside something with comments of its own (a Claude artifact has
// them), the page draws none: the host draws the pins, the threads and
// somewhere to type. It is told what a click means to comment on, and
// where on the page each comment's subject is now. What a place is called
// and where it is on the diagram, Rust says; where the diagram is on the
// page, after panning and zooming, is known here.

type Spot = { anchor: string; label: string; detail: string };
type DocPoint = { x: number; y: number };
type HostThread = { id: string; anchor: string };
type HostAnchors = {
  compose(anchor: string, at: DocPoint, about: { label: string; detail: string }): Promise<unknown>;
  placed(where: Record<string, DocPoint | null>): void;
};
type HostComments = {
  customAnchors?(callbacks: {
    mode(on: boolean): void;
    threads(list: HostThread[]): void;
    reveal(id: string): void;
  }): Promise<HostAnchors>;
};
declare global {
  interface Window {
    claude?: { use(name: string): Promise<unknown> };
  }
}

let host: HostAnchors | null = null;
let commenting = false;
let hostThreads: HostThread[] = [];
let placing = 0;

/// Tells the host where each comment's pin belongs: after anything that
/// moves the drawing. One whose subject is not on the diagram showing, or
/// has been moved out of sight, is left for the host's own list.
function placeThreads() {
  if (!host || placing) return;
  placing = requestAnimationFrame(() => {
    placing = 0;
    const box = canvas.getBoundingClientRect();
    const where: Record<string, DocPoint | null> = {};
    for (const thread of hostThreads) {
      const at: { x: number; y: number } | null = JSON.parse(ui.place(thread.anchor));
      if (!at) continue;
      const [x, y] = [view.x + at.x * view.k, view.y + at.y * view.k];
      if (x < 0 || y < 0 || x > box.width || y > box.height) continue;
      where[thread.id] = { x: box.left + window.scrollX + x, y: box.top + window.scrollY + y };
    }
    host?.placed(where);
  });
}

/// Asks the host for a comment on what was clicked, where it was clicked.
function comment(id: string, event: PointerEvent) {
  const spot: Spot | null = JSON.parse(ui.spot(id));
  if (!host || !spot) return;
  const about = { label: spot.label, detail: spot.detail };
  // The host may say no (something is half typed elsewhere): then nothing.
  host.compose(spot.anchor, { x: event.pageX, y: event.pageY }, about).catch(() => {});
}

/// Hands the placing of comments to this page, if there is a host and it
/// lets a page do so.
async function hostComments() {
  const comments = (await window.claude?.use("comments")) as HostComments | null | undefined;
  if (!comments?.customAnchors) return;
  host = await comments.customAnchors({
    mode: (on) => {
      commenting = on;
      canvas.dataset.commenting = String(on);
      if (!on) hostThreads = [];
      placeThreads();
    },
    threads: (list) => {
      hostThreads = list;
      placeThreads();
    },
    // Opened from the host's list: show what it is on.
    reveal: (id) => {
      const thread = hostThreads.find((one) => one.id === id);
      if (thread) draw(JSON.parse(ui.reveal(thread.anchor)));
    },
  });
}

// ----------------------------------------------------------------- export --

function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const link = el("a", { href: url, download: name });
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function exportDiagram(kind: Export["kind"], name: string) {
  const svg = ui.svg(undefined);
  if (!svg) return;
  const svgBlob = new Blob([svg], { type: "image/svg+xml" });
  if (kind === "Svg") return download(svgBlob, name);
  // The browser rasterizes the same SVG, at twice the size for sharp text.
  const url = URL.createObjectURL(svgBlob);
  try {
    const image = new Image();
    await new Promise((resolve, reject) => {
      image.onload = resolve;
      image.onerror = reject;
      image.src = url;
    });
    const scale = 2;
    const bitmap = el("canvas", { width: diagramSize.w * scale, height: diagramSize.h * scale });
    bitmap.getContext("2d")?.drawImage(image, 0, 0, bitmap.width, bitmap.height);
    bitmap.toBlob((png) => png && download(png, name), "image/png");
  } finally {
    URL.revokeObjectURL(url);
  }
}

// ------------------------------------------------------------------- draw --

let shownSvg = "";
let shownView: string | null = null;
let shownFile = -1;
let shownFiles = "";

function drawSpan(span: Span): Node {
  switch (span.kind) {
    case "text":
      return document.createTextNode(span.text);
    case "code":
      return el("code", { textContent: span.text });
    case "strong":
      return el("strong", {}, ...span.spans.map(drawSpan));
    case "emphasis":
      return el("em", {}, ...span.spans.map(drawSpan));
    case "strike":
      return el("s", {}, ...span.spans.map(drawSpan));
    case "link":
      return el("a", { href: span.url, target: "_blank", rel: "noreferrer noopener" }, ...span.spans.map(drawSpan));
    case "tap":
      return button(span.item, "named");
    case "break":
      return el("br");
  }
}

function drawBlock(block: Block): Node {
  switch (block.kind) {
    case "paragraph":
      return el("p", {}, ...block.spans.map(drawSpan));
    case "heading":
      // The panel's own title is its h2: a text's headings come under it.
      return el("h4", { data: { level: String(block.level) } }, ...block.spans.map(drawSpan));
    case "list": {
      const items = block.items.map((item) => el("li", {}, ...item.map(drawBlock)));
      return block.ordered ? el("ol", { start: block.start }, ...items) : el("ul", {}, ...items);
    }
    case "quote":
      return el("blockquote", {}, ...block.blocks.map(drawBlock));
    case "code":
      return el("pre", {}, el("code", { textContent: block.text }));
    case "table": {
      const row = (cells: Span[][], tag: "th" | "td") => el("tr", {}, ...cells.map((cell) => el(tag, {}, ...cell.map(drawSpan))));
      return el("table", {}, el("thead", {}, row(block.head, "th")), el("tbody", {}, ...block.rows.map((cells) => row(cells, "td"))));
    }
    case "rule":
      return el("hr");
  }
}

// What has been typed and not sent, by where: the panel is drawn again
// whenever anything changes, and what is being typed is not lost to that.
const drafts = new Map<string, string>();

/// Somewhere to type, and the button that sends it. `where` tells this
/// one from the same on another thing.
function compose(item: Compose, where: string): HTMLElement {
  const key = `${where}/${item.id}`;
  const box = el("textarea", { placeholder: item.placeholder, rows: 2, value: drafts.get(key) ?? "" });
  box.dataset.compose = key;
  const send = el("button", { type: "button", className: "send", textContent: item.send, disabled: !box.value.trim() });
  box.addEventListener("input", () => {
    drafts.set(key, box.value);
    send.disabled = !box.value.trim();
  });
  const submit = () => {
    if (!box.value.trim()) return;
    drafts.delete(key);
    say(item.id, box.value);
  };
  send.addEventListener("click", submit);
  box.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey)) return;
    event.preventDefault();
    submit();
  });
  return el("div", { className: "compose" }, box, send);
}

function drawDiscussion(discussion: Discussion, where: string): Node[] {
  const heading = el("div", { className: "said-title" }, el("h3", { textContent: discussion.title }));
  if (discussion.resolved) heading.append(button(discussion.resolved, "quiet"));
  const threads = discussion.threads.map((thread) => {
    const top = el(
      "div",
      { className: "thread-top" },
      el("span", { className: "number", textContent: thread.title }),
      el("span", { className: "turn", textContent: thread.status }),
    );
    const messages = thread.messages.map((message) =>
      el(
        "div",
        { className: "message", data: { author: message.author, delivery: message.delivery } },
        el("small", { textContent: message.who }),
        ...(message.note ? [el("small", { className: "note", textContent: message.note })] : []),
        el("div", { className: "description" }, ...message.text.map(drawBlock)),
      ),
    );
    const foot = el("div", { className: "thread-foot" }, ...thread.actions.map((action) => button(action, "quiet")));
    const node = el("div", { className: "thread", data: { turn: thread.turn } }, top, ...messages);
    if (thread.reply) node.append(compose(thread.reply, where));
    node.append(foot);
    return node;
  });
  return [heading, ...threads, compose(discussion.compose, where)];
}

function drawDetails(details: Details | null, where: string) {
  const panel = $("details");
  panel.hidden = !details;
  if (!details) return panel.replaceChildren();
  // Where the cursor is, if it is in something being typed.
  const active = document.activeElement;
  const typing = active instanceof HTMLTextAreaElement && panel.contains(active) ? active : null;
  const cursor = typing && { key: typing.dataset.compose, from: typing.selectionStart, to: typing.selectionEnd };
  const close = button(details.close, "close");
  const parts: Node[] = [
    el("div", { className: "top" }, el("h2", { textContent: details.title }), close),
    el("p", { className: "subtitle", textContent: details.subtitle }),
  ];
  if (details.technology) parts.push(el("p", { className: "technology", textContent: details.technology }));
  if (details.description.length) parts.push(el("div", { className: "description" }, ...details.description.map(drawBlock)));
  if (details.tags.length) {
    const chip = (tag: Details["tags"][number]) => {
      const node = el("span", { textContent: `#${tag.name}` });
      if (tag.fill) Object.assign(node.style, { background: tag.fill, color: tag.text });
      return node;
    };
    parts.push(el("div", { className: "tags" }, ...details.tags.map(chip)));
  }
  if (details.links.length) parts.push(el("div", { className: "links" }, ...details.links.map(drawLink)));
  for (const action of details.actions) parts.push(button(action, "action"));
  // What is being said about it comes before what is merely known of it.
  if (details.discussion) parts.push(...drawDiscussion(details.discussion, where));
  for (const section of details.sections) {
    parts.push(el("h3", { textContent: section.title }));
    for (const row of section.rows) {
      const body = [row.text, ...(row.detail ? [el("small", { textContent: row.detail })] : [])];
      // A row with no id is something to read, not to tap.
      const node = row.id ? button({ ...row, text: "" }, "row") : el("div", { className: "row", title: row.hint });
      node.append(...body);
      parts.push(node);
    }
  }
  panel.replaceChildren(...parts);
  if (cursor) {
    const again = [...panel.querySelectorAll<HTMLTextAreaElement>("textarea")].find((box) => box.dataset.compose === cursor.key);
    again?.focus();
    again?.setSelectionRange(cursor.from, cursor.to);
  }
}

function drawEditor(editor: Editor | null, screen: Screen) {
  const pane = $("edit");
  pane.hidden = !editor;
  app.dataset.editing = String(!!editor);
  if (!editor) return;
  $("edit-title").textContent = editor.title;
  $("files").replaceChildren(
    ...editor.files.map((file) => button(file)),
    button(editor.add, "add"),
    ...(editor.remove ? [button(editor.remove, "remove")] : []),
  );
  // Only when another file is showing: what is being typed is not replaced.
  const showing = `${editor.file}/${editor.files.map((file) => file.text).join("/")}`;
  if (shownFiles !== showing) {
    shownFiles = showing;
    shownFile = editor.file;
    source.value = editor.text;
  }
  const problems = $("problems");
  problems.hidden = screen.problems.length === 0;
  problems.replaceChildren(
    el("h3", { textContent: screen.problemsTitle }),
    ...screen.problems.map((problem) => {
      const where = el("span", { className: "where", textContent: `${problem.line}:${problem.col}` });
      const row = el("button", { type: "button", title: problem.file, data: { error: String(problem.error) } }, where, problem.text);
      row.addEventListener("click", () => goTo(problem.line, problem.col));
      return row;
    }),
  );
}

/// Puts the cursor where a problem is.
function goTo(line: number, col: number) {
  const lines = source.value.split("\n");
  let offset = 0;
  for (let i = 0; i < Math.min(line - 1, lines.length); i++) offset += lines[i].length + 1;
  offset += Math.max(0, col - 1);
  source.focus();
  source.setSelectionRange(offset, offset);
  // Roughly centered: a textarea cannot be asked where a line is.
  const lineHeight = parseFloat(getComputedStyle(source).lineHeight) || 19;
  source.scrollTop = Math.max(0, (line - 1) * lineHeight - source.clientHeight / 2);
}

function drawDiagram(screen: Screen) {
  const svg = ui.svg(undefined);
  if (svg !== shownSvg) {
    shownSvg = svg;
    // The SVG is made by Rust, which escapes every piece of model text in it.
    drawing.innerHTML = svg;
    const drawn = world.querySelector("svg");
    diagramSize = { w: drawn?.width.baseVal.value ?? 0, h: drawn?.height.baseVal.value ?? 0 };
  }
  if (shownView !== screen.view) {
    shownView = screen.view;
    userMoved = false;
    fit();
  }
  // What is selected, and with it everything not connected to it faded.
  const related = new Set(screen.related);
  for (const group of world.querySelectorAll<SVGGElement>("g[data-id]")) {
    const id = `${group.classList.contains("node") ? "node" : "edge"}.${group.dataset.id}`;
    if (id === screen.selected) group.dataset.selected = "true";
    else delete group.dataset.selected;
    if (related.size > 0 && !related.has(id)) group.dataset.faded = "true";
    else delete group.dataset.faded;
  }
  // Where something is said, over the drawing at the points Rust gives.
  pins.replaceChildren(
    ...screen.pins.map((pin) => {
      const node = el("button", { type: "button", className: "pin", textContent: pin.text, title: pin.hint });
      node.dataset.pin = pin.id;
      node.dataset.turn = pin.turn;
      node.dataset.selected = String(pin.id === screen.selected);
      node.style.left = `${pin.x}px`;
      node.style.top = `${pin.y}px`;
      // With a pointer, the canvas taps what was pressed; this is for a key.
      node.addEventListener("click", (event) => event.detail === 0 && tap(pin.id));
      return node;
    }),
  );
  const empty = $("empty");
  empty.hidden = screen.empty === "";
  empty.textContent = screen.empty;
}

/// A button for an Item that says something more of itself in a word or a
/// number: its `detail`, beside it.
function counted(item: Item): HTMLButtonElement {
  const node = button(item);
  if (item.detail) node.append(el("span", { className: "count", textContent: item.detail }));
  return node;
}

/// A folder of views, and under it what is in it: its folders, then its views.
function drawFolder(folder: Folder): HTMLDivElement {
  const toggle = counted(folder.item);
  toggle.classList.add("folder");
  toggle.setAttribute("aria-expanded", String(folder.item.selected));
  const inside = el("div", { className: "in-folder" }, ...folder.folders.map(drawFolder), ...folder.views.map(counted));
  return el("div", { className: "folder" }, toggle, inside);
}

/// A link out of the viewer: it opens beside it.
function drawLink(link: Link): HTMLAnchorElement {
  return el("a", { href: link.url, textContent: link.text, target: "_blank", rel: "noreferrer noopener" });
}

function draw(screen: Screen) {
  document.title = screen.title;
  $("title").textContent = screen.title;
  $("description").textContent = screen.description;
  $("view-links").replaceChildren(...screen.links.map(drawLink));
  $("views-title").textContent = screen.viewsTitle;
  $("views").replaceChildren(...screen.folders.map(drawFolder), ...screen.views.map(counted));
  $("status").textContent = screen.status;
  $("back").replaceChildren(...(screen.back ? [button(screen.back)] : []));
  $("review").replaceChildren(...(screen.review ? [counted(screen.review)] : []));
  $("send").replaceChildren(...(screen.send ? [counted(screen.send)] : []));
  $("compare").replaceChildren(...[screen.changes, screen.accept].flatMap((item) => (item ? [counted(item)] : [])));
  $("notice").replaceChildren(...(screen.notice ? [button(screen.notice)] : []));
  $("legend").replaceChildren(...(screen.legend ? [button(screen.legend)] : []));
  $("exports").replaceChildren(
    ...screen.exports.map((item) => {
      const node = el("button", { type: "button", textContent: item.text, title: item.hint });
      node.addEventListener("click", () => exportDiagram(item.kind, item.fileName));
      return node;
    }),
  );
  const center = () => [canvas.clientWidth / 2, canvas.clientHeight / 2] as const;
  const zoom = (glyph: string, label: string, act: () => void) => {
    const node = el("button", { type: "button", textContent: glyph, title: label, ariaLabel: label });
    node.addEventListener("click", () => {
      userMoved = true;
      act();
    });
    return node;
  };
  $("zoom").replaceChildren(
    ...(screen.exports.length === 0
      ? []
      : [
          zoom("−", screen.controls.zoomOut, () => zoomAt(1 / 1.25, ...center())),
          zoom("+", screen.controls.zoomIn, () => zoomAt(1.25, ...center())),
          zoom("⤢", screen.controls.fit, () => {
            userMoved = false;
            fit();
          }),
        ]),
  );
  drawEditor(screen.editor, screen);
  drawDiagram(screen);
  drawDetails(screen.details, `${screen.view}/${screen.selected}`);
  placeThreads();
  // The address says which view is showing, so a link opens on it.
  const hash = screen.view ? `#${encodeURIComponent(screen.view)}` : "";
  if (location.hash !== hash) history.replaceState(null, "", hash || location.pathname + location.search);
}

/// Tells Rust what has been typed, if it has not heard yet.
let pending = 0;
function flushEdit() {
  if (!pending) return;
  clearTimeout(pending);
  pending = 0;
  const screen: Screen = JSON.parse(ui.setSource(shownFile, source.value));
  store(JSON.parse(ui.sources()));
  draw(screen);
}

function tap(id: string) {
  // Before anything else happens to the file being typed in.
  flushEdit();
  draw(JSON.parse(ui.tap(id)));
  // A tap may have added or removed a file.
  if (editable && id.startsWith("file.")) store(JSON.parse(ui.sources()));
  // Or settled a thread.
  sendChanges();
}

/// Tells Rust what was typed into something it offered to type in.
function say(id: string, text: string) {
  draw(JSON.parse(ui.say(id, text)));
  sendChanges();
}

// ----------------------------------------------------------------- wiring --

if (editable && example) {
  // Preserve the last keystrokes even if the user switches examples or
  // downloads the bundle before the editor's debounce timer fires.
  window.addEventListener("pagehide", flushEdit);
  window.addEventListener("download-model", () => {
    flushEdit();
    const link = document.createElement("a");
    link.download = example + ".json";
    const bundle = JSON.stringify({ sources: JSON.parse(ui.sources()) });
    link.href = URL.createObjectURL(new Blob([bundle], { type: "application/json" }));
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  });
  window.addEventListener("reset-model", () => {
    clearTimeout(pending);
    pending = 0;
    try {
      localStorage.removeItem(STORE_KEY);
    } catch {
      // Nothing to clear when storage is unavailable.
    }
    location.reload();
  });
}

source.addEventListener("input", () => {
  // Typing redraws once it pauses, not on every key.
  clearTimeout(pending);
  pending = window.setTimeout(flushEdit, 200);
});

// Tab indents rather than leaving the editor.
source.addEventListener("keydown", (event) => {
  if (event.key !== "Tab" || event.shiftKey || event.metaKey || event.ctrlKey || event.altKey) return;
  event.preventDefault();
  source.setRangeText("  ", source.selectionStart, source.selectionEnd, "end");
  source.dispatchEvent(new Event("input"));
});

document.addEventListener("keydown", (event) => {
  // Not while typing: what is being written would be put away with the panel.
  if (event.key === "Escape" && !(document.activeElement instanceof HTMLTextAreaElement)) tap("canvas");
});

const fromAddress = () => decodeURIComponent(location.hash.slice(1));
window.addEventListener("hashchange", () => {
  if (fromAddress() !== shownView) tap(`view.${fromAddress()}`);
});

if (fromAddress()) tap(`view.${fromAddress()}`);
else draw(JSON.parse(ui.screen()));

// Nowhere to comment is nothing to report: the page is as it is without.
hostComments().catch(() => {});

// The files changed where the model is served from: show them as they are
// now. The browser listens again by itself if the server goes and returns.
if (changes) {
  new EventSource(changes).onmessage = () => refresh();
}
