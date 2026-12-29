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
bazel run //cli -- serve examples/shop.c4 --review   # the same, taking comments
bazel run //cli -- export png examples -o /tmp/out --background '#fff'
bazel build //editors/vscode:extension # the VS Code extension, unpacked
```

After every change, `bazel test //...` must pass, Rust must be rustfmt-clean,
and clippy must be quiet.

Clippy is told more than its defaults (`.bazelrc`, `clippy.toml`): no
function over 100 lines, no struct or function steered by several `bool`s,
no `HashMap` or `HashSet`. A function over the limit becomes a list of
steps; none is marked `#[expect(clippy::too_many_lines)]`.
`//tools/lint:conventions_test` holds where tests are written and how long
a source file may be.

A layout change cannot be judged from tests alone: export the examples as
PNG and look at them. (That command exits 1 because `examples` holds
separate models; every view is still written. `examples/delivery` has
icons, sizes, stacks and every shape; `examples/library` every kind of
line.)

## Where things live

One Rust core, thin bindings, renderers that only draw.

- `core/c4_model`: the language and what a view shows. `model.rs` is what
  a model is; `load.rs` and `load/` read the sources into one.
- `core/c4_markdown`: the only reader of Markdown; knows nothing of a model.
- `core/c4_layout`: sizes, positions, colors, line breaks, curves.
  `layout_with` in `lib.rs` lists the steps, `layout_spaced` in `graph.rs`
  those of the graph.
- `core/c4_ui`: what is on the viewer's screen and what a tap does.
- `core/c4_query`: questions about the model, answered in text, for
  `rustc4 query` and the MCP server (`cli/src/mcp.rs`) alike.
- `core/c4_ide`: what an editor asks; `rustc4 lsp` only converts.
- `core/c4_review`: what is said about a design while it is reviewed, and
  the file it is kept in. `serve --review` writes what the reviewer says
  there, the MCP server what the agent does (`cli/src/review.rs`).
- `core/c4_render`: a `Diagram` as SVG.
- `apps/web`: the viewer and playground, embedded in the CLI.

## Rules

- **All behaviour lives in Rust.** Apps reach it through the bindings,
  never directly; core crates are visible only to `//core`, `//bindings`
  and `//cli`.
- **A `Diagram` is finished.** Renderers draw it at the coordinates given
  and decide nothing: no wrapping, no colors, no routing. If a renderer
  needs to work something out, that belongs in `c4_layout`.
- **Renderers in `apps/` are generic.** They draw the `Screen` and call
  `tap(id)` / `set_source(file, text)`: no user-facing text, no state about
  what is showing, no reading Markdown, no branching on an id's meaning
  beyond the kinds at the top of `core/c4_ui/src/lib.rs`.
- **Ids are API** (`view.<id>`, `node.<fqn>`, `edge.<source>-><target>`,
  ...); tests address things by them.
- **Core crates compile to wasm**: no font, clock, file system or anything
  platform-specific. `c4_markdown` has no dependencies. `c4_model` depends
  only on `c4_markdown` and `serde_json`. Keep JSON configuration parsing
  in `c4_model` so the CLI and the wasm editor resolve the same imports
  and image aliases, including after an edit in the browser. `c4_layout`
  adds only serde. Files the model names come in as `Source`s.
  `Workspace::wanted` lists those not given.
- **Layout is deterministic.** Same source, same diagram on every target:
  no hash maps iterated, no randomness, no threads. Text is measured from
  the table in `c4_layout/src/text.rs`, never a real font. A color is
  chosen in `theme.rs` and nowhere else.
- **The language is LikeC4's.** What LikeC4 accepts and this does not
  support is a warning ("not supported yet") and skipped, never a silent
  difference in the drawing.
- **Errors never stop the drawing.** The parser recovers at the next line,
  the model leaves out what it could not resolve, the rest is drawn. Every
  diagnostic has a file, line, column and `Severity`, and says what to do.
- **A model may come from many repositories.** Nothing may assume one file
  or one specification; names and view ids are global.
- **One of a few is a type, not a flag or a word**: `ViewKind`, `TreeKind`,
  `FragmentKind`, the `words!` enums. Ask by the type, never by a `bool`
  or a prefix of an id.
- **Said once.** What a model says of itself (`Model::counts`,
  `views_showing`, `Workspace::errors`) and each word of a `style { }`
  (`style.rs`, read once by `load`) have one home; callers join or count,
  and word nothing anew.
- **The deployment model is a second `Tree`** beside the elements. Whoever
  reads a view's nodes asks `Model::tree_of(view)` and never assumes a
  node id is an element's.
- **Tests are not written in `src/`.** The unit tests of `src/<file>.rs`
  are `tests/<file>.rs`, named at the source file's end
  (`#[cfg(test)] #[path = "../tests/<file>.rs"] mod tests;`).
- **No editor plugin but `editors/vscode`**, and nothing added to it: a
  feature is the LSP server's, with no custom messages.
- A new field on `Screen` touches the Rust struct and the type in
  `apps/web/src/main.ts`; one on `Diagram`, the struct and `c4_render`.
- A new MCP tool that asks something, of the model or of its review, is a
  function in `c4_query`, a `Question` variant and an entry in `tools()`.
  One that writes to a review or waits on one is not a question: it has
  its entry in `tools()` too, and is handled in `cli/src/mcp.rs` itself.
- **A review is changed by a `Change`** (`c4_review`), whoever makes it:
  the viewer, `serve` and the MCP server apply the same one. A thread is on
  a view's box or line by its id there, never a position.
- **What differs from the design last accepted** is worked out once, by
  `c4_model::compare`: boxes and lines by their ids, a dynamic view's steps
  by what they say. `layout_compared` marks it on the `Diagram`, `c4_ui`
  lists it and `c4_query::changes` says it; none of them compares anew.
- **Inside a host with comments of its own** (a Claude artifact), the page
  draws no pins or threads: it asks Rust what a click is on (`spot`) and
  where a comment's pin goes (`place`), and tells the host. A comment is
  kept under a view and an id (`shop/node.shop.api`), as a thread is.
  `CONTRIBUTING.md`, "A review inside the Claude app", says how such a
  page is built and published.
- Something new the release binary needs at run time has to be put in a
  layer of the image (`//tools/docker`).

Toolchain gotchas are in the LOG.md of
github.com/dmashuda/rust-core-experiment, which the build descends from.
