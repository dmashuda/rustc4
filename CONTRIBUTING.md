# Contributing to rustc4

Issues and pull requests are welcome. This page covers building, testing
and releasing. For using rustc4, start from the [README](README.md).

For changes to the website, READMEs or user guides, use the
[writing guide and review checklist](DOCS_STYLE.md).

## Building

The build uses Bazel. Install
[Bazelisk](https://github.com/bazelbuild/bazelisk) as `bazel`. It reads
`.bazelversion` and downloads that Bazel, and the build downloads its own
Rust, C++ and Node toolchains. Linux needs nothing else. macOS also needs
Xcode, for linking, and Apple silicon: an Intel Mac cannot build this.
Development happens on macOS and CI runs on Linux.

The first build downloads and compiles the toolchains, which takes a while.
Later builds are fast.

```bash
bazel run //cli -- check examples/shop.c4   # the CLI: put any rustc4 arguments after `--`
bazel run //cli -- serve examples/shop.c4   # a model on http://127.0.0.1:8080, redrawn on save
bazel run //apps/web:serve                  # the playground, on http://localhost:8080
```

A release's `rustc4` is the CLI built with `--config=release`:

```bash
bazel build --config=release //cli   # bazel-bin/cli/cli
```

The Windows and macOS binaries are cross-compiled from Linux. The Windows
one cannot be built on Windows. The macOS build downloads Apple's SDK.

```bash
bazel build --config=release --platforms=//bazel:windows_x86_64 //cli   # bazel-bin/cli/cli.exe
bazel build --config=release --platforms=//bazel:macos_aarch64 //cli    # bazel-bin/cli/cli
```

## Before sending a pull request

Run the same Rust checks as CI. To apply formatting changes locally,
run `bazel run @rules_rust//tools/rustfmt`.

```bash
bazel test --lockfile_mode=error //...
bazel build --lockfile_mode=error \
    --aspects=@rules_rust//rust:defs.bzl%rust_clippy_aspect \
    --output_groups=clippy_checks //core/... //bindings/... //cli/...
bazel build --lockfile_mode=error \
    --aspects=@rules_rust//rust:defs.bzl%rustfmt_aspect \
    --output_groups=rustfmt_checks //core/... //bindings/... //cli/...
```

`bazel test //core/...` runs only the Rust tests and is the fastest loop
while you work.

CI and Release use `--lockfile_mode=error`. For dependency updates,
regenerate `MODULE.bazel.lock` locally with Bazel and commit the reviewed
changes.

### Security checks

On pull requests, main and a weekly schedule, CI checks that external
actions use full commit SHAs and queries [OSV](https://osv.dev/) with the
public package names, ecosystems and versions from both lockfiles.
These checks use Python 3.11 or newer with PyYAML and curl. On Linux,
`strace` checks for attempted network calls during rendering, including
failed calls. Run them from the repository root.

```bash
python3 -B tools/security/test_security.py
python3 tools/security/dependencies.py audit
bazel build --config=release //tools/release
bash tools/security/offline.sh
```

The security job runs independently of the build. An OSV outage or
incomplete lookup blocks merging while the tests, lint and cache steps
continue. The required `bazel test` check verifies that both jobs passed.
The weekly run checks security only.

RustSec marks `ttf-parser` and `rustybuzz` as unmaintained. CI treats
these two notices as warnings only for the exact versions and advisory
IDs in `tools/security/dependencies.py`.
Remove the entries when the PNG renderer moves off those dependencies.
Other findings fail the build.

### Checking diagrams

Export each example model separately so duplicate names in unrelated
models cannot hide a failure. Inspect the PNGs after a layout change.

```bash
bazel build //cli
for model in examples/shop.c4 examples/rustc4.c4 examples/bigbank.c4 examples/delivery examples/library; do
  bazel-bin/cli/cli export png "$model" -o "out/$(basename "$model")" --background '#fff'
done
```

To refresh the README illustration, regenerate just the `shop` view.

```bash
bazel-bin/cli/cli export svg examples/shop.c4 --view shop --background '#ffffff' -o docs
```

[CLAUDE.md](CLAUDE.md) lists the rules the code follows: what belongs in
Rust and what in a renderer, why layout must be deterministic, which files
a new field touches. It is written for coding assistants, and is just as
useful to people.

### Updating the rustc4 example

After changing Rust dependencies, run these commands from the repository root.

```bash
python3 tools/architecture.py
bazel run //cli -- check examples/rustc4.c4
```

The script queries Bazel for the Rust binaries and libraries in `cli/`,
`bindings/` and `core/`. It writes the crates, their Bazel labels and
direct in-repo `deps` between the generated markers in
[rustc4.c4](examples/rustc4.c4).
CI runs `python3 tools/architecture.py --check` to catch drift. The checked-in
model works without Python or Bazel.

Use `extend` outside the markers to describe new crates. Keep the views,
runtime steps and external clients there too. For example, the CLI embeds
the viewer as build data, so it has no Rust dependency on the Wasm binding.

### Measuring layout quality

The layout test runs the example views and five small graphs in all four
directions. To see the measurements for each case, run

```bash
bazel test //core/c4_layout:c4_layout_test --test_arg=diagram_quality \
  --test_arg=--nocapture --test_output=all --nocache_test_results
```

Compare the same view before and after a change. The report excludes the
legend so its width and height do not affect the measurements.

- `boxes` counts non-group nodes. `edges` counts their diagram's routes.
- `pairs` counts pairs of edges that cross at least once.
- `turns` sums absolute changes of heading in units of 90 degrees.
  Both path metrics approximate each finished cubic with eight segments.
  They can miss small bends and crossings.
- `aligned` counts boxes whose center shares an x or y coordinate with
  another box's center within one pixel.
- `fill%` is the percentage of canvas area covered by front box rectangles.
  Groups, labels and the backs of stacks contribute no area.
- `median_us` times five layouts after a warmup, excluding parsing and
  rendering. Compare on the same machine and build settings. Timing is
  informational and never fails CI.

CI checks repeatability, intact edges, overlaps among boxes, group header
contents and edge labels, and curve clearance against those regions.
It also limits crossing pairs per view and checks alignment, turning and
space use on chains and diamonds. Inspect the diagrams before changing a
limit. A tighter layout can be harder to read.

## How the code is organised

rustc4 is a Bazel monorepo. Rust owns all behaviour, and the front ends
only draw. The build and its toolchains descend from
[rust-core-experiment](https://github.com/dmashuda/rust-core-experiment),
whose `LOG.md` records what it took to get them working.

| Path | What it is |
| --- | --- |
| `core/c4_markdown` | Parses Markdown into blocks. No dependencies |
| `core/c4_model` | The language (lexer, parser), the model, and working out what a view shows. Depends only on `c4_markdown` |
| `core/c4_layout` | Turns a computed view into a `Diagram`: sizes boxes from their text, positions them, routes the lines. Uses no font and nothing platform-specific |
| `core/c4_render` | Turns a `Diagram` into SVG |
| `core/c4_ui` | The viewer as a state machine: taps go in, a `Screen` comes out |
| `core/c4_query` | Answers questions about a model in text, for `rustc4 query` and the MCP server |
| `core/c4_ide` | Answers what an editor asks. `rustc4 lsp` only converts to and from the protocol |
| `core/c4_review` | The threads of a design review and the file they are stored in |
| `bindings/wasm` | A wasm-bindgen wrapper around `c4_ui`, for the web |
| `apps/web` | The web renderer, in TypeScript, bundled with esbuild. Draws the `Screen`, pans and zooms |
| `cli` | The `rustc4` binary |
| `editors/vscode` | A minimal VS Code extension that starts `rustc4 lsp` |
| `examples` | Models to try. `bigbank.c4` is LikeC4's (see `examples/LICENSE.likec4`) |
| `tools`, `bazel` | Toolchains, the release build, the container image, lint |

### One diagram, drawn the same everywhere

A `Diagram` (`core/c4_layout/src/diagram.rs`) is finished. Every box has a
position and colors. Every line of text has been wrapped and has a
baseline. Every relationship is a list of Bézier points plus the outline of
its arrowhead. A renderer draws shapes, paths and text at the coordinates
it is given and decides nothing.

This works without a font because text is measured from a table of
Helvetica's glyph widths (`text.rs`), and renderers draw with a font of
that family. The CLI and the wasm build in a browser therefore break lines
in the same places and produce the same picture. The web app displays the
SVG that Rust renders, which is the same SVG the CLI exports.

The graph planner (`core/c4_layout/src/graph/planning.rs`) assigns ranks
and compares ways to arrange boxes and groups. It uses box geometry to
estimate fit before routing lines, then checks the finished drawings for
crossings and obscured labels. Large graphs skip the expensive pairwise
comparisons. Sequence diagrams have their own layout in `sequence.rs`.

### One screen, any renderer

`C4Ui::screen()` returns everything on the screen: the list of views, the
diagram, the panel for the current selection, and the problems in the
source. A renderer draws that, calls `tap(id)` when something is activated
and calls `set_source(file, text)` when the source is edited.

Which view is showing, what a click does and every word on the screen are
decided in Rust, so a new viewer feature is a change to Rust and nothing
else. The platform keeps only what it alone can do: panning and zooming,
the address bar, saving a file.

Still to come: flows, which are behaviour tests written once in Rust and
run through every renderer.

### A review inside the Claude app

Inside a host with comments of its own, the viewer draws no pins or
threads. `rustc4 build <path> --review -o site` writes the page for such a
host. To publish it as an artifact in the Claude app:

1. Publish five files from `site/`: `index.html`, `style.css`, `main.js`,
   `rustc4_bg.wasm` and `model.json`, which holds the model and the last
   accepted design.
2. Declare the artifact with the `comments` capability and
   `customAnchors`, so that the page may place comment pins itself.
3. After each edit to the model, run the build again and publish the new
   `model.json`.

The page tells the app what each click landed on and where each pin
belongs. A comment is kept under the view and id of what was clicked, such
as `shop/node.shop.api`, so its pin stays on that box when the diagram is
redrawn. The page has nowhere to store a baseline: when the reviewer
accepts the design, run `rustc4 accept <path>` before the next build.

## Releasing

A push of a new version tag publishes a release. For a rehearsal, run
**Release** from the Actions tab. Even if you select a tag, a manual
run only builds and tests the artifacts. PRs that change the release
workflow or `tools/docker`, `tools/release` or `tools/security` also run
a rehearsal.

### Publishing a version

Only repository admins can create `v*` tags. These tags cannot be moved
or deleted, even if the workflow fails. Check the commit and its CI
results on `main` before tagging. Use a fresh version in the form
`vMAJOR.MINOR.PATCH`. A suffix such as `-rc.1` creates a prerelease
and leaves the container's `latest` tag alone.

```bash
git fetch origin main --tags
commit=$(git rev-parse origin/main)
git log -1 --oneline "$commit"
gh run list --workflow ci.yml --commit "$commit" --event push
```

After confirming that CI passed, use the same shell to tag that exact
commit. Pushing the tag starts [Release](.github/workflows/release.yml).

```bash
read -r -p 'New version tag (including v) ' version
git tag -a "$version" -m "$version" "$commit" &&
  git push origin "refs/tags/$version"
```

1. The workflow checks that the tag points to the checked-out commit
   and that the commit is on `main`.
2. A fresh Linux runner builds all four archives and the two-architecture
   container image without restoring CI caches. It also generates the
   CycloneDX SBOM from the Rust and npm lockfiles.
3. Runners test each archive on its target platform. They test each
   Linux image with networking disabled for rendering and a loopback
   port for `serve`.
4. The publish job attests the archives and SBOM. It stages the image
   by digest on GHCR and verifies its signed provenance against the
   workflow, tag and commit before assigning the container tags.
5. The workflow creates an immutable GitHub release with the archives,
   SBOM and `SHA256SUMS`. [Verify the published artifacts](docs/install.md#verifying-a-download)
   and [their attestation](docs/install.md#check-who-built-the-archive),
   and check the [container digest](docs/install.md#container-image).

If publishing fails, check which steps completed before retrying.
Container tags can already be live if GitHub release creation fails.

After publication, update the versioned commands, source commit, archive
checksum and image digest in the README and install guide.

### Building a local image

To build the image by hand and load it into Docker as `rustc4:arm64` (use
`load_amd64` for the other architecture):

```bash
bazel run --config=release //tools/docker:load_arm64
```

## Website

Run `bazel run //apps/website:serve` and open
<http://127.0.0.1:8080/>. Rerun after changing files. The preview
uses the same paths as rustc4.com. Bazel downloads the pinned
Hugo release, builds the playground and runs the CLI on each example.

Edit the shared Markdown guides in `docs/`. Site-only guides, templates
and assets live under `apps/website/`. To link from a shared guide to a
site-only one, write its path in the repository, such as
`../apps/website/content/docs/publish.md`: the link then works on GitHub,
and the site turns it into the guide's own page. Do not link a shared
guide to `https://rustc4.com/`: the development site's link check refuses
links that leave `/dev/`. Register new guides in the ordered
list in `hugo.toml` for navigation and search. Run
`bazel test //apps/website/...` to check local links, anchors and assets.

The preview also serves <http://127.0.0.1:8080/dev/>. Both local
versions use your checkout. The two Bazel targets are `//apps/website:site`
and `//apps/website:dev_site`. Each has its own search index, viewer,
diagram exports and playground drafts.

### Publishing

In **Settings → Pages**, select **GitHub Actions** as the source and set
`rustc4.com` as the custom domain. Keep HTTPS enforced. The Pages workflow
runs on the default branch after a successful push build of CI or Release.
If you publish directly through GitHub, run **Pages** manually on main.
Both paths build from the same two sources without restoring CI’s build cache.

- <https://rustc4.com/> builds GitHub's latest stable release. Drafts and
  prereleases do not replace it. For v0.9.0, which predates the site, the
  workflow supplies the missing website integration from the first commit
  that configured Hugo for rustc4.com. Examples, Rust code and all shared
  guides except installation come from the tag.
- <https://rustc4.com/dev/> builds the most recent successful CI push to main.

Both sites use the install guide from the last green main build. Pages
fills in GitHub's latest stable tag, its source commit and the verified
image index digest before Hugo generates the pages and search indexes.
Keep the examples in `docs/install.md` current for readers on GitHub.

The workflow assembles one artifact and deploys only after both builds
and link checks pass. A failed build leaves the previous deployment intact.
The assembly script switches revisions and is for disposable CI checkouts.
