# CLAUDE.md

Guidance for Claude Code when working in this repository.

## Build & test

Everything goes through Bazel (bazelisk reads `.bazelversion`).

```bash
bazel test //...                       # all tests
bazel test //core/...                  # Rust only, fastest loop
bazel run @rules_rust//tools/rustfmt   # format Rust
bazel build --aspects=@rules_rust//rust:defs.bzl%rust_clippy_aspect \
    --output_groups=clippy_checks //core/... //bindings/... //cli/...
bazel run //apps/web:serve             # the playground on :8080
bazel run //cli -- serve examples/shop.c4   # a model on :8080, redrawn on save
bazel run //cli -- export png examples -o /tmp/out --background '#fff'
bazel build //editors/vscode:extension # the VS Code extension, unpacked
```

After every change, `bazel test //...` must pass, Rust must be rustfmt-clean,
and clippy must be quiet.

Clippy is told more than its defaults (`.bazelrc`, `clippy.toml`): no
function over 100 lines, no struct or function steered by several `bool`s,
no `HashMap` or `HashSet`. A function over the limit becomes a list of
steps; none is marked `#[expect(clippy::too_many_lines)]`, and none is to
be. `//tools/lint:conventions_test` (part of `bazel test //...`) holds
where tests are written and how long a source file may be.

A layout change cannot be judged from tests alone: export the examples as
PNG and look at them. (`examples` holds separate models, so that command
reports what more than one of them defines and exits 1; every view is
still written. `examples/delivery` is the one with icons, sizes, stacks
and every shape; `examples/library` the one with every kind of line.)

## Architecture rules

One Rust core, thin bindings, renderers that only draw.

- **All behaviour lives in Rust.** The language and what a view shows:
  `core/c4_model`. Sizes, positions, colors, line breaks, curves:
  `core/c4_layout`. What is on the viewer's screen and what a tap does:
  `core/c4_ui`.
- **A `Diagram` is finished.** Renderers draw it at the coordinates given
  and decide nothing: no wrapping text, no choosing colors, no routing. If a
  renderer needs to work something out about the drawing, that belongs in
  `c4_layout` and in the `Diagram`.
- **Renderers in `apps/` are generic.** They draw the `Screen` and call
  `tap(id)` / `set_source(file, text)`. A renderer must not contain
  user-facing text, branch on an id's meaning beyond the kinds documented at
  the top of `core/c4_ui/src/lib.rs`, or hold state about what is showing.
  What stays platform-side: styling of the chrome, pan and zoom, the address
  bar, where the playground's source is kept, turning a diagram into a file.
- **Questions about the model live in `core/c4_query`** and answer in text;
  `rustc4 query` and the MCP server (`cli/src/mcp.rs`) are two ways of
  asking the same ones. A new MCP tool is a function there, a `Question`
  variant, and an entry in `tools()`. Answers stay short (`MAX_LINES`) and
  name every element by its full name.
- **What an editor asks lives in `core/c4_ide`**: a file's problems and
  outline, what a name means (hover), where it is defined, everywhere it
  is written and what to edit to rename it, what could be written at a
  place (`complete.rs`, from the words before it alone, so the file need
  not parse; it has its own lists of what each block takes, which a test
  holds to the ones in `tokens.rs`), and what
  each piece is for coloring it (`tokens`: a resolved name by what it
  means, any other word by the lists in `tokens.rs` and where it stands; a
  word the language gains goes in a list there, which a test over the
  examples checks; a look's values, a direction, a rank and a variant
  are not listed in either, they are the model's: `Shape::NAMES`,
  `THEME_COLORS`, `Direction::NAMES`), in the model's lines and columns (from 1, in characters). What each name means
  is `Workspace::references`, noted by `load` wherever it resolves one, so
  every name written goes through `Builder::find` or `Builder::resolve`.
  `rustc4 lsp` (`cli/src/lsp.rs`) speaks the Language Server Protocol
  around it and only converts (lines from 0, columns in UTF-16). Its model
  is every `.c4` under the editor's folders with the open buffers in place
  of the saved files. Every editor is set up from its own settings, as
  `docs/editors.md` says, except VS Code, which can only start a server from
  an extension: `editors/vscode` is that and nothing more (one setting, the
  `c4` language, semantic highlighting on for it whatever the theme, and
  `extension.js` starting `rustc4 lsp`). No other editor
  plugin is to be added, nor anything to that one: a feature is the
  server's, one every LSP client can use, with no custom messages or
  initialization options.
- **The model and reading it are apart.** `c4_model/src/model.rs` is what
  a model is and what can be asked of it; `load.rs` reads the sources into
  one, a step at a time (`load` lists them), with the `Builder` they all
  work on. Each part of it has a file in `load/`: `specification.rs`,
  `tree.rs` (elements, nodes, relationships), `look.rs` (a `style { }`),
  `files.rs` (images and descriptions among the sources), `views.rs`.
- **A `style { }` is read once**, by `load`, where it is written and what
  is wrong with it can be said: into an `ElementPatch` or `RelationPatch`
  (`c4_model/src/style.rs`), which holds only what the block says and is
  from then on laid over a style. A view's rules are kept with theirs
  already read (`view::Rule`, and `ElementWith` / `RelationWith` for
  `include ... with { }`); computing a view reads no property. Each word
  a look is written as stands once, in `style.rs`: a new shape is a line
  there, the room it keeps clear (`measure.rs`), and its drawing: the
  diagram's `Shape` is the model's. A view's box and line carry the look
  they were computed with whole (`ViewNode::style`, `ViewEdge::style`).
- **What a view is, is a type, not a flag or a word**: `ViewKind`
  (`Element`, `Dynamic { sequence }`, `Deployment`) on the written view,
  the `View` and the `ComputedView`; `FragmentKind` for a block of steps
  (its `name()` is what its frame says); `GlobalKind` for what a `global`
  names. The parser reads a block's word into `StepWord` once. Any word
  that is one of a few is a `words!` enum (`Direction`, `Rank`,
  `Variant`), and whoever lists or reads them takes its `NAMES` and
  `parse`. What an element, a relationship or a kind says of itself in
  strings is a `Words`, read by one piece of the parser.
- **What a view's rules name is looked for from the element the view is
  of**, when `load` checks them and when the view is computed alike. A
  view that extends another is of what that one is of, so `load` settles
  every view and what it extends (`Builder::view`, `extends`) before it
  reads any view's rules (`view_rules`). What a `views` block or a
  `global` says for many views is checked from nowhere in particular.
- **A model may come from many repositories.** Nothing may assume one file
  or one specification: names and view ids are global, identical kind
  specifications may repeat, and every element and relationship keeps its
  `Origin`. `Model::views` are the written views; `generated_views` (one per
  element with children and no written view) are reachable but not listed.
- **The deployment model is a second `Tree`** beside the elements
  (`Model::logical`, which the model derefs to, and `Model::deployment`):
  nodes, and instances that are `Element`s with `instance_of` set, built
  by the same `Builder` code: whatever builds or looks up a name is told
  where it stands (`Scope`: which tree, `TreeKind`, and inside what),
  never by a mode the builder is in. Its relationships are
  those written in `deployment { }`, then those `Builder::derive` makes
  from the model's between instances (each instance to the nearest of the
  other's). A `deployment view` is computed by the same `view.rs` over
  that tree; whoever reads a view's nodes or its lines' `relations` asks
  `Model::tree_of(view)` which tree they are from, and never assumes a
  node id is an element's. Names resolve in the tree they are written
  for: `Target::Node` / `NodeKind` beside `Element` / `Kind`.
  Whoever needs one tree or the other, or its kinds, asks by `TreeKind`
  (`Model::tree`, `kinds_of`, `Target::tree`, `ViewKind::tree`), not by a
  `bool`. What is asked of a tree's shape is `Tree`'s to answer (`child`,
  `roots`, `ancestors`, `depth`, `joins`), not a loop over `parent`.
- **What is said of a model in more than one place is the model's to
  say**: how big it is (`Model::counts`), which views show a thing
  (`Model::views_showing`), what went wrong (`Workspace::errors`). The
  UI, `c4_query` and the CLI join or count those, and word nothing anew.
- **A view's `group` is a node of the computed view** that is not an
  element: `ViewNode::frame`, with an id of its own (`@group1`, in the
  order written), `group` set, and its members' `parent`. Layout and
  renderers draw it as any other group and know nothing more. What is
  around a node is its `parent`, never a prefix of its id.
- **A dynamic view shows its steps**, not the model's relationships: each
  step is its own line, numbered in its label (`3`, `3.1` inside
  `parallel`), drawn by the same layout. A step takes its words and looks
  from the relationship the model has between its two ends unless it says
  otherwise; one written backwards (`a <- b`) takes nothing. A step an
  element takes alone (`a -> a`) is a loop out of its side, with room
  kept for its words.
- **A block of steps is a fragment of the view** (`ComputedView::fragments`):
  `opt`, `loop`, `break`, `parallel`, and `alt` and `try` with a section
  for each branch (`when`, `else`; `catch`, `finally`), by the places of
  their steps among the view's edges, each fragment before those inside
  it. Only a `parallel` changes how its steps are numbered. A sequence
  draws a `Frame` round each (`Diagram::frames`, laid out by
  `sequence.rs`: drawn over the lifelines and under the steps, not tapped
  or faded); a diagram shows the steps alone, and `c4_query` says after
  each step what it is in.
- **A box says its `summary`**, or its description if it has none; the
  details panel gives the description (the summary if there is none), and
  `describe` gives both.
- **What is said at length is a `Text`** (`c4_model/src/text.rs`): a
  description, a summary, a step's notes. It knows whether it is Markdown
  (three quotes, or a `descriptionFile` that is not `.txt`), as LikeC4
  does; one quote says what it says. Markdown is read by `core/c4_markdown`
  and nowhere else, a crate that knows nothing of a model (a text in, its
  blocks out, a name in two brackets as it is written): `Text::blocks` for whoever shows it whole, `Model::words` for what
  has room for words alone (a box, a tooltip, a view's description: the
  `ViewNode` and the `Diagram` only ever have words). `[[name]]` is
  `Model::linked`'s to say. `c4_ui` turns the blocks into its own
  (`text.rs`: `Details::description`), where a name is an `Item` to tap,
  and a renderer draws those: it reads no Markdown and is given no HTML.
  Where a link may go is checked as it is read (`c4_markdown`'s `safe`), not
  by a renderer.
- **`variant sequence`** is the same steps laid out by
  `c4_layout/src/sequence.rs` instead of `graph.rs`: the steps' ends side
  by side in the order they first appear (no groups, nobody who only
  stands by: `ComputedView::taking_part`, the model's to say), a
  `Lifeline` down from each, one level line per step.
  Lifelines are in the `Diagram`, drawn behind everything, and are not
  tapped or faded.
- **An icon is a URL in the `Diagram`**, with the rectangle to draw it
  in: `https:` for a renderer to fetch, or `data:` holding an image file
  the source named. Such a file is one more `Source` (named `.svg`, or
  `.png` / `.jpg` / `.gif` / `.webp` with its bytes in base64, which
  `Source::from_bytes` does; not read as a model), as is the text of a
  `descriptionFile` (`.md`, `.txt`);
  `Workspace::wanted` lists those not given, for whoever reads files to
  read and give: the CLI does. The core never touches the file system.
- **A legend is part of the `Diagram`** (`Diagram::legend`), over the
  drawing and inside its width and height, whenever the view shows
  something whose kind has a `notation`, unless it is turned off
  (`c4_layout::Options`, `--no-legend`, the `legend` tap). Its samples are ordinary `Node`s
  and `Edge`s with empty ids, drawn by the same code as the diagram's and
  never tapped, selected or faded.
- **Ids are API.** `view.<id>`, `node.<fqn>`, `open.<fqn>` (the view a
  line's `navigateTo` names: `open.` and the rest of the line's id),
  `edge.<source>-><target>` (a step of a dynamic view:
  `edge.<source>-><target>#<step>`), `back`, `legend`, `canvas`, `details.close`, `file.<n>`,
  `file.add`, `file.remove`.
  Tests address things by them.
- `c4_markdown` has no dependencies, and `c4_model` only that one.
  `c4_layout` adds only serde (the Diagram
  serializes itself). None of them may depend on a font, a clock, the file system
  or anything platform-specific: all compile to wasm.
- Core crates are visible only to `//core`, `//bindings` and `//cli`. Apps
  reach Rust through the bindings, never directly.
- **Text is measured from the table in `c4_layout/src/text.rs`**, never from
  a real font, so every target wraps identically. Renderers must draw with
  `Diagram::font_family`.
- **Layout is deterministic.** Same source, same diagram, on every target:
  no hash maps iterated, no randomness, no threads. Tests compare diagrams
  for equality.
- **The language is LikeC4's.** A construct that LikeC4 accepts and this
  does not support is reported as a warning ("not supported yet") and
  skipped, never a silent difference in the drawing. Whoever reports a
  problem says which it is (`Severity`; the lexer's and parser's
  `Problem::warning` / `Problem::error`): nothing reads it from the words. New syntax should
  follow LikeC4's unless there is a reason written down.
- **Errors never stop the drawing.** The parser recovers at the next line,
  the model leaves out what it could not resolve, and whatever is left is
  drawn. Every diagnostic has a file, line and column and says what to do.
- **Tests are not written in `src/`.** The unit tests of `src/<file>.rs`
  are `tests/<file>.rs` in the same crate, which the source file names at
  its end (`#[cfg(test)] #[path = "../tests/<file>.rs"] mod tests;`), so
  they still see what is private. Something only tests need goes in the
  test file too.
- A new field on `Screen` (or kind of `Block` or `Span`) touches the Rust
  struct and the type in `apps/web/src/main.ts`; one on `Diagram`, the struct and its drawing in
  `core/c4_render` (SVG). The web gets the screen as JSON, so
  `bindings/wasm` does not change.
- Only the playground draws `Screen::editor`: a published or served model
  is shown, not edited.
- The CLI embeds `//apps/web:viewer` (`cli/BUILD.bazel`); `rustc4 build`
  writes it beside `model.json`. The viewer decides between showing a
  published model and being the playground by whether `model.json` is there.
- `rustc4 serve` (`cli/src/serve.rs`) is that site from memory, std only:
  it looks at the files four times a second, and `model.json` comes with an
  `x-rustc4-changes` header naming an event stream; the viewer listens there
  and, on an event, fetches the model again and calls `setSources`. It
  listens on 127.0.0.1 unless `--host` or `RUSTC4_HOST` says otherwise.
- A release's Linux binaries have musl linked in (`//bazel:linux_x86_64_musl`,
  `//tools/release`) and ask nothing of the machine they run on. Its image
  (`//tools/docker`, built by Bazel and tagged `manual`) is that binary and
  a font for PNGs on no base at all, with `RUSTC4_HOST=0.0.0.0`. Something
  new the binary needs at run time (a file) has to be put in a layer there.

## Layout, in brief

`core/c4_layout/src/lib.rs` (`layout_with`) says the steps and each has a
file: `measure.rs` (how big each box is from its words, and the words
beside a line), then `graph.rs` or `sequence.rs` (where everything goes),
`draw.rs` (the `Node`s, `Edge`s, lifelines and frames there) and
`legend.rs`. A color is chosen in `theme.rs`, by name, and nowhere else.

`core/c4_layout/src/graph.rs`, in the order it runs: break cycles, rank
(longest path, then shorten), add a placeholder per row for each long line
(one carries the label), order rows by barycenter keeping groups together
and sibling groups in one order everywhere, then swap two neighbours of one
group wherever that crosses fewer lines, place x by iterating "move
toward neighbours, then project onto the separation constraints" (`project`
is a small VPSC), place y with room for group borders, route through the
placeholders, then straighten: between the corners a line must keep (its
ends, and beside its label) it leaves out every placeholder it can without
coming near a box, a label or a group it is not in; its label moves with
it when there is room clear of every other line. Everything is computed top-to-bottom and turned at the end.
`layout_spaced` lists those steps. The graph is made from what came in by
`graph/build.rs`; routing, straightening and the turning are
`graph/route.rs`; the steps between are in `graph.rs`.

A view's `rank` blocks come in as sets of boxes that rank as one box
(`Graph::set`); the set held at the first row has every line turned to
leave it, the one at the last to arrive. A line between two boxes of one
set gets a single placeholder in the row below and goes round under them.

Groups are not nodes: a group is a pair of border variables in the x
constraints and a span of rows. The groups round a box or a group are
`Graph::groups_from`; a rectangle to keep clear of is a `Bounds`. A line to a group as a whole ends at an
invisible anchor inside it and is clipped at the border.

## Origin

Build architecture and toolchains descend from rust-core-experiment
(github.com/dmashuda/rust-core-experiment), whose LOG.md documents the
toolchain gotchas. The product is modelled on LikeC4; `examples/bigbank.c4`
is adapted from it, under the license beside it.
