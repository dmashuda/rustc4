# The command line

```
rustc4 check  <path>...
rustc4 views  <path>...
rustc4 export <svg|png|json> <path>... [-o <dir>] [--view <id>]... [--diff <name>] [--background <color>] [--scale <n>] [--no-legend]
rustc4 diff   <apply|discard> <name> <path>... [--project <name>] [--dry-run]
rustc4 build  <path>... [-o <dir>] [--no-legend] [--review]
rustc4 serve  <path>... [--port <n>] [--host <address>] [--no-legend] [--review]
rustc4 bundle <path>... -o <file.json>
rustc4 query  <path>... -- <question>
rustc4 mcp    <path>...
rustc4 lsp    [--stdio] [<path>...]
rustc4 accept <path>...
```

A `<path>` is a `.c4` or `.likec4` file, a directory or a [bundle](#bundle).
Use local sources for `diff` and `lsp`. Files without a project
configuration can [share a model across repositories](multi-repo.md).

For [multiple projects](#paths), use `--project <name>` to select one.
For example, `rustc4 views shop payments --project shop` lists the shop's
views. By default `check` validates all projects. The language server
selects a project for each document.

Run `rustc4 --help` for a summary of the commands and options.

Every command works offline. Only
[`serve`](#serve) accepts connections. `lsp` and `mcp` talk only to the
editor or AI client that starts them, and that program can still send
what it reads to its own services.

## check

Run `check` to find errors and warnings before you publish.

```bash
rustc4 check examples/shop.c4
```

For the shop example, the last line gives the model counts.

```
ok: 14 elements, 15 relationships, 7 views
```

A problem is printed as `<file>:<line>:<column>: error: <what is wrong>`,
or with `warning:` in place of `error:`. A model error makes the
[exit status](#exit-status) 1, so `check` can fail a CI job.
Warnings leave the exit status unchanged. When you check several
projects at once, each successful result starts with the project name.

## views

`views` lists each view's id and title, separated by a tab.

```bash
rustc4 views examples/shop.c4
```

```
index   Landscape
shop    Inside the shop
api     Inside the API
orders  An order, end to end
checkout        Placing an order
checkoutSequence        Placing an order, as a sequence
production      Production
```

The ids are what `--view` takes. A view in a folder has the folder's path
before its title: `Payments / Checkout`.

## export

`export` writes each view to a file named `<view id>.<format>` and prints
each path. The format is `svg`, `png` or `json`.

JSON includes line descriptions and notes on boxes, lines and steps when
present. For deployment relationships that name internal components,
`deployedEnds` lists their full source and target paths. The edge's own
`source` and `target` still identify the visible boxes. To share only what
appears in the drawing, export SVG or PNG.

```bash
rustc4 export svg examples/shop.c4 -o out
rustc4 export png examples/shop.c4 -o out --view shop --scale 2 --background '#fff'
rustc4 export json examples/shop.c4 -o out
```

The first command writes seven files, `out/index.svg` to
`out/production.svg`, one for each view. The second writes only
`out/shop.png`.

| Option | Meaning |
| --- | --- |
| `-o`, `--out <dir>` | Where to write. Default: the current directory |
| `--diff <name>` | Mark a [named proposal](language.md#named-diffs) against the current design |
| `--view <id>` | Export only this view. Repeat it for several. [`views`](#views) lists the ids |
| `--background <color>` | Set the background and choose contrasting label colors in SVG, PNG and JSON. The default is transparent. |
| `--scale <n>` | PNG only. Pixels per diagram unit, up to 8. Default: 2 |
| `--no-legend` | Leave out the [legend](#legends) |

### Export a proposal

```bash
rustc4 export svg examples/receipts.c4 --diff asyncReceipts --view checkout -o proposed
```

The export uses the proposal's view list, including any dynamic views it
adds. SVG and PNG show the same marks as the viewer. In JSON, each affected
box or line has a `mark.delta` of `Added`, `Changed` or `Removed`. Output
filenames still use the view ID, so choose a separate directory to keep
both versions. With no `--diff`, exports show the current model.

### Generated views

`views` and `export` include the default `index` landscape when no diagram
has that id. They also include anonymous views under their generated ids
and any views enabled by [`implicitViews`](language.md#generated-views).
Use `--view` to limit the export to specific diagrams.

An element that has children but no listed view of its own gets an
unlisted view. It is what [the viewer](#the-viewer) opens when you double-click the
element's box. `views` does not list it, and `export` writes it only when
you ask for it with `--view`. Its id is the element's full name with `_`
in place of each `.`: for an element `shop.api`, `--view shop_api`.

### Manual layouts

For a view named `orders`, put `orders.likec4.snap` in the project's
`.likec4` directory beside its configuration. Without a configuration,
rustc4 looks beside the file declaring the view, or beside the first
model file for a generated view. To choose another directory relative to
the project configuration, set the following in `.likec4rc`.

```json
{ "name": "shop", "manualLayouts": { "outDir": "diagrams/saved" } }
```

The directory must be local and inside the project. rustc4 only reads
matching files. It never fetches assets named in a snapshot. Use
`rustc4 check .` to find stale layouts. See the [snapshot example](language.md#manual-layouts)
for the geometry fields. The viewer displays saved positions. To change
them, edit the file or save it again from LikeC4.

Bundles and sites include the full source of matching snapshots. Check
them for old descriptions or other sensitive content before sharing.
Export SVG or PNG to share only the drawing.

### PNG fonts

A PNG is drawn with Helvetica, Arial, Liberation Sans, DejaVu Sans or Noto
Sans, whichever is found first on the machine. The container image
includes Liberation Sans.

### JSON output

`export json` writes the finished diagram: every box, line and label with
its position, size and colors. Use it to draw the diagram with a renderer
of your own. With `--background`, the diagram includes that `background`
and the label colors for it. On a transparent page, labels with
`neutral: true` use the viewer's text color in dark mode. The format may
change between releases.

## diff

Apply or discard a [named proposal](language.md#named-diffs) in local
source files. Give the same inputs you used to preview it. Use `--project`
to select a project in a workspace. JSON bundles are read-only.

Try it on a copy of the receipts example.

```bash
cp examples/receipts.c4 checkout.c4
rustc4 diff apply asyncReceipts checkout.c4 --dry-run
rustc4 diff apply asyncReceipts checkout.c4
rustc4 check checkout.c4
```

The dry run prints each affected file and line, with removed text marked
`-` and replacement text marked `+`. The second command applies the proposal
across all its files. To drop the proposal and keep the original design,
use `rustc4 diff discard asyncReceipts checkout.c4` in place of the apply
command. Both actions support `--dry-run`.

Overlapping proposals block application. Both actions check that the
result loads without errors before writing. For example, if a view still
names an element being removed, update that view first. The CLI stages all
files before replacing any of them and attempts to restore earlier files
if a later replacement fails. Each file is replaced atomically. Keep your
work in version control for recovery across files.

Neither action changes the [review or its baseline](review.md#review-a-proposal).

## build

`build` writes a static site: the viewer, the model and every view as an
SVG.

**Anyone who can open the site can read `model.json`.** It includes
source and configuration from all supplied projects, referenced assets
and matching snapshots, even when you use `--project`. Check the file
and any [exclusion warnings](language.md#project-files) before publishing.
To share only a diagram, [export SVG or PNG](#export) and inspect it
before you send it.

```bash
rustc4 build examples/shop.c4 -o dist
```

This writes `index.html`, `style.css`, `main.js`, `rustc4_bg.wasm` and
`model.json` into `dist`, and one SVG per view into `dist/views`. That
directory is the whole site: upload all of it to any static file server.
Opened straight from disk, `index.html` stays blank, so look at it
through a web server.

| Option | Meaning |
| --- | --- |
| `-o`, `--out <dir>` | Where to write. Default: `./dist` |
| `--no-legend` | Leave the [legend](#legends) out of the SVGs in `views`. The viewer keeps its **Legend** button |
| `--review` | Add the last accepted design to `model.json` as a baseline, so the viewer marks what has changed since. The first run also saves that baseline beside the model. See [design review in the Claude app](review.md#in-the-claude-app) |

## serve

`serve` shows the model in a browser and redraws it whenever you save a
file.

Anyone who can reach the port can read the model's source, and with
`--review` they can also
[post comments as the reviewer](review.md#who-can-post-comments). By
default only this machine can reach it. Change `--host` only on a network
where you trust everyone who can.

```bash
rustc4 serve examples/shop.c4
```

Open `http://127.0.0.1:8080`. It shows the site that [`build`](#build)
writes, without writing it to disk. When you save a change, the page
redraws and stays on the view it was showing. Problems in the saved file
are printed in the terminal. Press Ctrl-C to stop.

| Option | Meaning |
| --- | --- |
| `--port <n>` | Port to listen on. Default: 8080. `0` picks a free port, and `serve` prints the address |
| `--host <address>` | IP address to listen on. Default: `127.0.0.1`, reachable from this machine only. `0.0.0.0` accepts connections from anywhere that can reach the port. The `RUSTC4_HOST` environment variable sets the default |
| `--no-legend` | Leave the [legend](#legends) out of the SVGs at `views/<id>.svg`. The viewer keeps its **Legend** button |
| `--review` | Take comments on the diagrams and keep them in a file beside the model. See [design review](review.md) |

## bundle

`bundle` gathers model sources, project configurations, icons,
descriptions and matching layout snapshots into one JSON file.
Anyone you give it to can read those files from all supplied projects.
Check [exclusion warnings](language.md#project-files) before sharing.

```bash
rustc4 bundle examples/delivery -o out/delivery.json
rustc4 check out/delivery.json
```

The first command prints `out/delivery.json: 6 files`: the model and its
five icons. The second reads the bundle in place of the directory. A
bundle's name must end in `.json`. [`diff`](#diff) and [`lsp`](#lsp)
require local sources. You can still preview a proposal from a bundle
with [`export --diff`](#export-a-proposal).

A bundle is complete in itself: rustc4 looks for nothing else on disk for
it. If an icon or description file is reported missing, make the bundle
again from the sources and give every directory they use.

To gather the models of several repositories into one file, see
[one model from many repositories](multi-repo.md).

## query

`query` answers a question about the model in plain text. Put the question
after `--`.

```bash
rustc4 query examples/shop.c4 -- used-by shop.db
```

```
shop.db (Database, database)

shop.db is used by:
Directly (1):
- shop.api (API, service): reads
```

The [query guide](mcp.md) lists every question.

## mcp

`mcp` answers the same questions for an AI assistant, and gives it the
tools for a [design review](review.md). You do not run it yourself:
register `rustc4 mcp <path>...` with the assistant's MCP client, which
starts it. The [query guide](mcp.md) shows how to connect an assistant.

## lsp

`lsp` is a language server. Your editor starts it to show problems as you
type, outlines and completion in `.c4` and `.likec4` files.
[Set it up in your editor](editors.md).

Without paths, `lsp` reads the folders the editor has open. Give it source
files or directories, not bundles. `--stdio` is accepted for editors that
add it and changes nothing.

## accept

`accept` records the design as it stands as the baseline that a
[review](review.md) shows changes against. Give it the same paths, in the
same order, as you give `serve` and `mcp`.

```bash
rustc4 accept designs/checkout
```

This writes `designs/checkout/rustc4-baseline.json`. For a single file
such as `shop.c4`, it writes `shop.baseline.json` beside the file.

Under `serve --review`, the **Accept** button records the baseline for
you. Use the command where there is no button, as
[in the Claude app](review.md#in-the-claude-app).

## Paths

Files outside [configured projects](language.md#projects-and-imports)
share one default model. Pass all the project directories needed for imports.
For example, these commands check both projects and draw the shop.

```bash
rustc4 check shop payments
rustc4 export svg shop payments --project shop -o out
```

`check` validates all supplied projects by default. Use `--project <name>`
to check one. The language server selects the project of each document.

For commands that work with one model, **choose a project with
`--project <name>`** when the inputs contain several. Without a choice,
the command lists the available names and exits with status 2 before
writing files. Use `--project default` for files outside configured
projects. For `query`, put the option before `--`.

Project configurations can [select source files](language.md#project-files).
For a shop that includes `../shared`, run `rustc4 check shop shared` or
supply a common parent. A single source file also permits a configured
search under its parent. An include cannot grant access outside these
roots. Overlapping inputs load each source once.

If an include directory is missing, inaccessible or linked, rustc4 skips
it and reports an error on the project configuration. When model files
remain, `check`, `views` and `export` process them and exit with status 1.
`serve` continues to show the available views.

Excluded model files are skipped before reading their contents and stay
out of newly generated bundles and sites. Exclusions do not prevent
loading explicitly referenced local assets. A configuration inside a
bundle can only select among sources already in the bundle.

A bundle remembers the selected project. When you pass the bundle alone,
you can omit `--project` or use it to override the saved choice.
`check` still checks every project unless you specify one.

**Bundles and sites include the source files and JSON configurations
from all supplied projects**, including elements outside the selected
views. Use `export` to share only the diagrams.

| Input | What rustc4 reads |
| --- | --- |
| A `.c4` or `.likec4` file | That model file, any project configuration beside it and its configured includes. Its parent directory is a model root, where icons and descriptions are looked for |
| A directory | Model files and project configurations in that directory and its subdirectories. The directory is also a model root |
| A [bundle](#bundle) | The sources, icons and descriptions inside the JSON file. Use source files or directories for `lsp` |

A search of a directory skips hidden directories, `node_modules` and
symbolic links. rustc4 lists the links it skipped in one warning. To
include a linked directory, pass its target as another path.

A path that begins with `//` or `\\` is refused as a network path. A
mounted network drive can look like a local directory and is not refused.
Keep models on a local disk.

### Icons and descriptions in another directory

A source can name an icon or description file under any model root, and
`export`, `build` and `bundle` copy what it names into what they write.
Pass only directories whose files you trust the model to read.

For example, if `app/model.c4` uses `icon ../shared/db.svg`, run the
following from the directory that holds `app` and `shared`.

```bash
rustc4 check app shared
```

Icons and descriptions are not read through symbolic links under a model
root. Do not change links there while a command runs.

## Exit status

| Status | Meaning |
| --- | --- |
| 0 | Success |
| 1 | The model has errors, or `query` had no answer. Problems are printed to standard error. `export`, `build` and `bundle` still write everything they could |
| 2 | The command itself was wrong: an unknown option, a missing path, a view that does not exist |

If a model has errors, rustc4 draws what it can resolve. Warnings do
not change the exit status. A successful `query` still exits with 0
when the model has errors.

## The viewer

`serve`, `build` and the playground all show the same viewer.

- **Click** a box or a line to open a panel with its description,
  technology, tags, links and connections. Everything not connected to the
  selection fades, which helps in a crowded view.
- **Double-click** a box that has a magnifying glass, or click the glass,
  to open the view of what is inside it. Any element with children can be
  opened this way, whether or not a view of it was written.
- **Double-click** a line whose relationship has a `navigateTo` to open
  that view.
- **Drag** to pan. **Pinch** or **Ctrl-scroll** to zoom.

The address bar tracks the current view, so a copied link opens on the same
view.

## Legends

A diagram gets a legend when it shows elements or relationships whose kind
has a `notation` in the specification:

```
specification {
  element service { notation 'A service we run' }
}
```

The legend shows a sample of each such shape and line with its notation
text. A view with nothing to explain has no legend.

`--no-legend` leaves it out of the files `export` writes, and out of the
SVGs in `views` that `build` writes and `serve` serves. The viewer does not
follow the option: its **Legend** button shows and hides the legend, and
its **SVG** and **PNG** buttons save the diagram with the legend only when
it is showing.

## Icons and description files

An element's `icon` can be an image file (SVG, PNG, JPEG, GIF or WebP) or a
quoted `data:image/…` URL. Use `descriptionFile` for Markdown (`.md`,
`.markdown`, `.mdx`) or plain text (`.txt`). Write paths relative to
the source file that contains them, within the [model roots](#paths).

[`build`](#build) and [`bundle`](#bundle) copy these files into what they
write. Look through them before you share a site or a bundle.

A named icon such as `tech:rust` looks for `./icons/tech/rust.svg` beside
the file that uses the icon. A [`likec4lib` declaration](language.md#icon-declarations)
in another file provides editor suggestions and leaves this lookup unchanged.
Both parts accept ASCII letters, digits, hyphens and underscores. Supply
SVGs you have permission to use and redistribute.
rustc4 ships no icon packs and never downloads named icons. A missing named
icon gives a warning. To make a missing file an error, write its path
instead: `icon ./icons/tech/rust.svg`.

An `http://` or `https://` icon gives a warning and is left out of the
diagram. Save the image beside the model, for example as `./icons/db.svg`,
and write `icon ./icons/db.svg`. This [keeps rendering offline](compatibility.md#local-files-and-network-access)
even when the model comes from someone else. Links in the model still
open when clicked.
