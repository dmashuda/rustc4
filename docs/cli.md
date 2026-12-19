# The command line

```
rustc4 check  <path>...
rustc4 views  <path>...
rustc4 export <svg|png|json> <path>... [-o <dir>] [--view <id>]... [--background <color>] [--scale <n>] [--no-legend]
rustc4 build  <path>... [-o <dir>] [--no-legend] [--review]
rustc4 serve  <path>... [--port <n>] [--host <address>] [--no-legend] [--review]
rustc4 bundle <path>... -o <file.json>
rustc4 query  <path>... -- <question>
rustc4 accept <path>...
rustc4 mcp    <path>...
rustc4 lsp    [--stdio] [<path>...]
```

Run `rustc4 --help` for a summary of the commands and options.

Checking, bundling and rendering work offline. Only [`serve`](#serve)
opens a network listener. The language server and MCP use standard input
and output. An editor or AI client can still send data to its own services.

## Paths

Give one or more local paths to combine their sources into one model.
The language server can also use the editor's workspace folders when
you omit the paths.

| Input | What rustc4 reads |
| --- | --- |
| A `.c4` or `.likec4` file | That model file. Its parent directory is a root for icons and descriptions. |
| A directory | Model files in that directory and its subdirectories. The directory is also an asset root. |
| A [bundle](#bundle) | The sources and assets inside the JSON file. Use source files or directories for `lsp`. |

Directory scans skip hidden directories, `node_modules` and symbolic
links. During the initial scan the CLI lists skipped links in one
warning. To include a linked directory, pass its target as another path.
Network paths beginning with `//` or `\\` are rejected.

An icon or description can refer to a file under any supplied root. For
example, if `app/model.c4` uses `icon ../shared/db.svg`, run the following
from the parent directory.

```bash
rustc4 check app shared
```

Only supply [roots you trust](multi-repo.md). Asset lookups skip links
under those roots. Use a local filesystem and avoid changing links during
a render. A mounted network drive can look like a local directory.

## Exit status

| Status | Meaning |
| --- | --- |
| 0 | Success |
| 1 | The model has errors or a query could not be answered. Diagnostics are on stderr. `export`, `build` and `bundle` still write everything they could |
| 2 | The command itself was wrong: an unknown option, a missing path, a view that does not exist |

A problem in the model never stops the rest from being drawn. The parser
recovers at the next line, anything that could not be resolved is left out,
and each diagnostic gives a file, line and column. Warnings do not change
the exit status.

## check

```bash
rustc4 check examples/shop.c4
# ok: 14 elements, 15 relationships, 7 views
```

Reads the model and reports problems. Use it in CI.

## views

```bash
rustc4 views examples/shop.c4
```

Lists each view's id and title, separated by a tab. A view in a folder has
the folder's path before its title: `Payments / Checkout`. The ids are what
`--view` takes.

## export

```bash
rustc4 export svg examples/shop.c4 -o out
rustc4 export png examples/shop.c4 -o out --view shop --scale 2 --background '#fff'
rustc4 export json examples/shop.c4 -o out
```

Writes one file per view, named `<view id>.<format>`, and prints each path.

| Option | Meaning |
| --- | --- |
| `-o`, `--out <dir>` | Where to write. Default: the current directory |
| `--view <id>` | Export only this view. Repeat it for several. An element that has children but no written view gets a generated one, which is exported only when asked for. Its id is the element's name with `_` in place of `.` (`--view shop_api`) |
| `--background <color>` | SVG and PNG only. Fill behind the diagram, such as `'#ffffff'`. Default: transparent |
| `--scale <n>` | PNG only. Pixels per diagram unit, up to 8. Default: 2 |
| `--no-legend` | Leave out the [legend](#legends) |

**PNG fonts.** A PNG is drawn with Helvetica, Arial, Liberation Sans,
DejaVu Sans or Noto Sans, whichever is found first on the machine. The
container image includes Liberation Sans.

**JSON.** `export json` writes the finished diagram: every box, line and
label with its position, size and colors. Use it to draw the diagram with a
renderer of your own. The format may change between releases.

## build

```bash
rustc4 build examples/shop.c4 -o dist
```

Writes a static site: the viewer (`index.html`, `style.css`, `main.js`,
`rustc4_bg.wasm`), the model (`model.json`) and every view as an SVG under
`views/`. The viewer is embedded in the binary, so nothing else is needed,
and any static file server can host the result. Default output directory:
`./dist`.

Serve the directory over HTTP so the viewer can load `model.json` and
WebAssembly from the same origin. Anyone who can access `model.json` can
read the model source and its assets. To share just a diagram, use
[`export`](#export) and inspect the resulting file before sending it.

`--review` adds the last accepted design to `model.json` as a baseline.
On the first run it also saves a baseline beside the model. See
[design review](review.md#in-the-claude-app).

## serve

```bash
rustc4 serve examples/shop.c4
```

Serves the same site on `http://127.0.0.1:8080` without writing it to disk,
and watches the files. When you save a change, the page redraws and stays
on the view it was showing. Problems in the saved file are printed in the
terminal.

This command opens a listening socket. Anyone who can reach the port
can read the model, and [review mode](review.md#who-can-post-comments)
also accepts writes. Keep the default loopback binding for local use.

| Option | Meaning |
| --- | --- |
| `--port <n>` | Port to listen on. Default: 8080. `0` picks a free port |
| `--host <address>` | Address to listen on. Default: `127.0.0.1`, reachable from this machine only. `0.0.0.0` accepts connections from anywhere that can reach the port. The `RUSTC4_HOST` environment variable sets the default |
| `--no-legend` | Leave out the [legend](#legends) |
| `--review` | Accept comments on the diagrams. See [review.md](review.md) |

## bundle

```bash
rustc4 bundle repos/*/architecture -o org.json
```

Gathers the model source, icons and description files into one JSON file.
Use it as input to `check`, `views`, `export`, `build`, `serve`, `bundle`,
`query`, `mcp` or `accept`. A bundle cannot request additional assets
from disk. If an asset is missing, rebuild the bundle from the original
sources with all the required directories.

## query, mcp

`query` answers a question about the model in plain text. `mcp` serves the
same questions to an AI assistant. Both are described in [mcp.md](mcp.md).

```bash
rustc4 query examples/shop.c4 -- used-by shop.db
```

## lsp

A language server for editors. See [editors.md](editors.md).

## accept

Records the current design as the baseline that a review shows changes
against. See [review.md](review.md).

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

`--no-legend` removes it from `export`, `build` and `serve`. In the viewer,
the **Legend** button toggles it, and an image exported from the viewer
includes the legend only when it is showing.

## Icons and description files

An element's `icon` can be an image file (SVG, PNG, JPEG, GIF or WebP) or a
quoted `data:image/…` URL. Use `descriptionFile` for Markdown (`.md`,
`.markdown`, `.mdx`) or plain text (`.txt`). Write paths relative to
the source file that contains them, within the [input roots](#paths).

A named icon such as `tech:rust` looks for `./icons/tech/rust.svg` beside
the file that declares it. Both parts accept ASCII letters, digits, hyphens
and underscores. Supply SVGs you have permission to use and redistribute.
RustC4 ships no icon packs and never downloads named icons. A missing named
icon gives a warning. Use an explicit path to require the file.

HTTP and HTTPS icons produce a warning and are omitted from diagrams.
For example, save the image as `./icons/db.svg` and use
`icon ./icons/db.svg`. The viewer loads its scripts, WebAssembly and model
from the same origin. External links still work when clicked.

Both `bundle` and `build` include source text (including any URLs you
wrote), icons and description files. Review these before sharing a site
or bundle.
