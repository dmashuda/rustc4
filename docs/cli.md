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
rustc4 lsp    [<path>...]
```

`rustc4 --help` prints the same list with a line about each.

## Paths

Every command takes one or more paths. A path is one of:

- a `.c4` or `.likec4` file;
- a directory, which is searched for those files. Hidden directories and
  `node_modules` are skipped;
- a bundle, the `.json` file that [`rustc4 bundle`](#bundle) writes.

All the files found are read as a single model. Passing several paths is
how you combine models that are kept in separate repositories. See
[multi-repo.md](multi-repo.md).

## Exit status

| Status | Meaning |
| --- | --- |
| 0 | Success |
| 1 | The model has errors. Diagnostics are on stderr. `export`, `build` and `bundle` still write everything they could |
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
| `--background <color>` | Fill behind the diagram, such as `'#ffffff'`. Default: transparent |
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

`--review` adds the last accepted design to the site so the viewer can mark
what has changed. See [review.md](review.md#in-the-claude-app).

## serve

```bash
rustc4 serve examples/shop.c4
```

Serves the same site on `http://127.0.0.1:8080` without writing it to disk,
and watches the files. When you save a change, the page redraws and stays
on the view it was showing. Problems in the saved file are printed in the
terminal.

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

Gathers all the sources, along with the icons and description files they
refer to, into one JSON file. Every command accepts a bundle wherever it
accepts a directory.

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
quoted `data:image/…` URL. Its description can come from a `.md` or `.txt` file through
`descriptionFile`. Paths are written relative to the source file that
contains them.

A named icon such as `tech:rust` looks for `./icons/tech/rust.svg` beside
the file that declares it. Both parts accept ASCII letters, digits, hyphens
and underscores. Supply SVGs you have permission to use and redistribute.
RustC4 ships no icon packs and never downloads named icons. A missing named
icon gives a warning. Use an explicit path to require the file.

Supply a directory to allow icons and descriptions under it. A single
model file allows its parent directory. A reference may cross between
explicitly supplied roots. Directory scans and asset lookups skip symlinks
beneath those roots. The CLI lists links skipped during the initial scan
in one warning. To include a linked model directory, pass its target as
another input path. Use trusted input paths on a local filesystem and
avoid changing links while rendering. Bundles use their embedded files
and cannot request more from disk.

HTTP and HTTPS icons produce a warning and are omitted from diagrams.
For example, save the image as `./icons/db.svg` and use
`icon ./icons/db.svg`. The viewer loads its scripts, WebAssembly and model
from the same origin. External links still work when clicked.

Both `bundle` and `build` include source text (including any URLs you
wrote), icons and description files. Review these before sharing a site
or bundle.
