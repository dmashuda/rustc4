# rustc4

Architecture diagrams as code, in the [C4](https://c4model.com) style: describe
a system once, as a model, and get every diagram of it from that. It reads the
[LikeC4](https://likec4.dev) language and does what LikeC4 does (an
interactive viewer, images, a static site), with everything that matters
written once, in Rust, and compiled to each place it runs.

[![CI](https://github.com/dmashuda/rustc4/actions/workflows/ci.yml/badge.svg)](https://github.com/dmashuda/rustc4/actions/workflows/ci.yml)

> **Status: early.** The language, the command line and the `Diagram` format
> may still change between releases.
> rustc4 is an independent project, not affiliated with LikeC4; it reads the
> same language, less [what is not there yet](#the-language).

![The example shop, from the inside](docs/shop.svg)

```
specification {
  element actor { style { shape person; color green } }
  element system
  element service
}

model {
  customer = actor 'Customer'
  shop = system 'Shop' {
    web = service 'Storefront' 'What a customer sees' 'React' { style { shape browser } }
    api = service 'API' 'One front door' 'Rust'
    web -> api 'calls' { technology 'HTTPS' }
  }
  customer -> shop.web 'shops with'
}

views {
  view index { include * }          // customer -> shop
  view shop of shop { include * }   // inside the shop, and who uses it
}
```

## Installing it

`rustc4` is one command with nothing to install beside it. Take it from a
[release](https://github.com/dmashuda/rustc4/releases) (Linux x86_64 and
aarch64, macOS arm64, Windows x86_64) and put it on your `PATH`:

```bash
tar -xzf rustc4-v0.3.0-linux-x86_64.tar.gz
cp rustc4-v0.3.0-linux-x86_64/rustc4 ~/.local/bin/
```

On Windows it is a `.zip` holding `rustc4.exe`:

```powershell
Expand-Archive rustc4-v0.3.0-windows-x86_64.zip
```

Each archive carries a signed attestation of where it was built. To check
that a download is the one this repository's release workflow made, from
the commit it says:

```bash
gh attestation verify rustc4-v0.3.0-linux-x86_64.tar.gz --repo dmashuda/rustc4
```

### Or in a container

Each release is also an image, for Linux x86_64 and aarch64, holding the
command and a font for it to draw PNGs with, and nothing else: no shell.
The command is the entry point, and `/work` is where it starts, so mount
the model there:

```bash
docker run --rm -v "$PWD:/work" ghcr.io/dmashuda/rustc4 check .
docker run --rm -v "$PWD:/work" --user "$(id -u):$(id -g)" ghcr.io/dmashuda/rustc4 export png . -o out
docker run --rm -v "$PWD:/work" -p 8080:8080 ghcr.io/dmashuda/rustc4 serve .
docker run --rm -i -v "$PWD:/work" ghcr.io/dmashuda/rustc4 mcp .
```

`--user` makes what is written yours rather than root's. `latest` is the
newest release; a version (`ghcr.io/dmashuda/rustc4:v0.3.0`) stays what it
is. The image is attested as the archives are:

```bash
gh attestation verify oci://ghcr.io/dmashuda/rustc4:v0.3.0 --repo dmashuda/rustc4
```

### Or building it

Everything is built by Bazel. Install
[Bazelisk](https://github.com/bazelbuild/bazelisk) as `bazel`; the Rust,
C++ and Node toolchains are downloaded by the build, so on Linux nothing
else needs installing, and on macOS only Xcode. The first build fetches and
compiles those toolchains and takes a while.

```bash
git clone https://github.com/dmashuda/rustc4 && cd rustc4
bazel build --config=release //cli
cp bazel-bin/cli/cli ~/.local/bin/rustc4
```

The playground (the viewer with an editor beside it) is not in a release,
and is started from the same checkout:

```bash
bazel run //apps/web:serve   # on http://localhost:8080
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the rest: the Windows build, the
tests, how the code is laid out.

## Using it

```bash
rustc4 check examples/shop.c4    # report problems in a model
rustc4 views examples/shop.c4    # list its views
rustc4 export svg examples/shop.c4 -o out      # every view as an image
rustc4 export png examples/shop.c4 -o out --view shop --scale 2
rustc4 build examples/shop.c4 -o dist  # a static site: viewer + model + SVGs
rustc4 serve examples/shop.c4    # the same site on http://127.0.0.1:8080, following the file
rustc4 --help
```

[`examples/`](examples) in this repository holds separate models to try:
`shop.c4`, `bigbank.c4`, `delivery/`, which shows icons, sizes, stacks,
`where`, `global` and a legend, and `library/`, which shows the ways of
writing a relationship and what a view can say of one. Give one, as above.
(Given all of `examples`, they are read as one model, which is what a
directory means, and what more than one defines is reported.)

The one binary has the web viewer inside it: `rustc4 build` needs nothing
else to write a site, and any file server can host the result.

`rustc4 serve <path>...` is that site without writing it: the viewer on
`http://127.0.0.1:8080` (`--port` for another), showing the files as they
are. It answers this machine only; `--host 0.0.0.0` (or `RUSTC4_HOST`, which
the image sets) lets in whoever can reach the port. Save one from whatever editor you use and the page redraws, on the view
it was on; the terminal says what is wrong with what was saved.

A diagram has a legend over it: a sample of each shape and line whose
kind has a `notation` in the specification
(`element service { notation 'A service we run' }`), with what it says. A
view showing nothing with a notation has none. `--no-legend` leaves it out
of what `export` and `build` write; in the viewer the **Legend** button
hides it, and an export from there has it if it is showing.

`export` also writes `json`: the finished `Diagram`, every position and
color in it, for drawing with something of your own.

In the viewer: click a box or a line to see what it is and what it connects
to, double-click a box with a magnifying glass (or click the glass) to go to
the closer view of it, double-click a line whose relationship names a view
(`navigateTo`) to go there, drag to move, pinch or ctrl-scroll to zoom. The address
bar follows the view, so a link opens on it. The playground has the source
beside the diagram and redraws as you type.

An icon's image file (SVG, PNG, JPEG, GIF or WebP), and the file of a
`descriptionFile`, are read along with the sources that name them, and go
into a bundle and a site with them. An icon from a URL is fetched by whatever
shows the diagram (a browser), so a PNG, which nothing
fetches for, is drawn without it, and says so.

## One model from many repositories

Keep each system's `.c4` files in its own repository, and read them all as
one model. Every command takes several paths, so with the repositories
checked out side by side:

```bash
rustc4 check  repos/*/architecture              # one model, checked as a whole
rustc4 bundle repos/*/architecture -o org.json  # ...gathered into one file
rustc4 build  org.json -o site                  # ...and a site of all of it
```

A bundle is the sources in one file; every command reads one wherever it
reads a directory. What makes the pieces fit:

- **Names are global.** `payments.api -> ledger.api` in one repository means
  the `ledger.api` another defines. Two repositories defining the same
  element is an error naming both files; adding to another's element is
  `extend ledger { ... }`.
- **Specifications may repeat.** Each repository can carry the element kinds
  it is checked against; the same kind specified the same way twice is fine,
  two that disagree is an error.
- **Everything remembers where it was written**, file and line, so from any
  box there is a way back to the repository that owns it.
- **View ids are global too**, so only one place should define `index`.

Every element with something inside it can be gone into, whether or not
anyone wrote a view of it: the landscape shows the top level, a click on a
system shows its services, a click on a service its components. Selecting a
box fades everything it is not connected to, which is what makes a crowded
view readable.

A hundred services side by side at the top level lay out in milliseconds,
but no drawing of a hundred boxes and their lines is easy to read. Group them
(`payments = domain { ledger = service ... }`): the landscape then shows a
dozen domains, each a click away from its services.

## For language models: MCP

`rustc4 mcp <path>...` serves the model over the
[Model Context Protocol](https://modelcontextprotocol.io) on stdio, so an
assistant can ask what exists and what depends on what instead of guessing.
It re-reads the files when they change.

```bash
claude mcp add architecture -- /path/to/rustc4 mcp /path/to/org.json
```

| Tool | Answers |
| --- | --- |
| `overview` | What is in the model: counts, kinds, the top level |
| `search` | "What handles refunds?" Elements by name, description, technology, tag; relationships by what they say |
| `element` | One element in full: what it is, the file it is written in, what it contains, uses and is used by |
| `neighbors` | Dependencies out to several steps, either way: "what breaks if this changes?" |
| `path` | "How does the mobile app reach the ledger?" |
| `views`, `view` | A diagram as text: its boxes, nested, and its lines |

Answers are short text that names every element in full, so one answer leads
to the next question. The same questions work at the command line:
`rustc4 query org.json -- used-by ledger.api 3`.

## Reviewing a design with an assistant

A design can be worked out between two: an assistant writes the model, and
you look at the diagrams and say on them what should change. `rustc4 serve
--review` takes your comments; `rustc4 mcp` on the same paths gives the
assistant what was said and a way to answer.

```bash
rustc4 serve designs/checkout --review    # you: the diagrams, in a browser
claude mcp add design -- /path/to/rustc4 mcp /path/to/designs/checkout    # the assistant
```

Click a box or a line and type what should change there, or **Comments**
for the view as a whole (something is missing, it shows too much). Each
comment starts a thread, and a pin on the diagram marks where. What you
write is yours until you press **Send**: go round the whole design, then
send it all at once. The assistant, which has been waiting for that, reads
the threads, changes the files, which the page redraws as they are saved,
and answers in each thread; it can start one of its own, to ask you
something. A pin is dashed while what is in it is not sent, and orange when
it is your turn. **Resolve** a thread once it is settled: it leaves the
diagram and is kept.

| Tool | Does |
| --- | --- |
| `await_review` | Waits until you press Send or Accept, then gives what you sent: each thread with something new in it |
| `comments` | Everything said, thread by thread: on which box, line or view, and whose turn it is |
| `changes` | What differs from the design you last accepted: each thing added, changed or gone, once, with the views that show it |
| `reply` | Answers in a thread: what was changed for it, or why not |
| `comment` | Starts a thread on a view, or on a box or a line of one, for you to answer |

An assistant that has proposed a design calls `await_review` and stays
there until you send: nothing has to be typed to it in between. A client
that asks to be told how a call is going is, every few seconds, so that it
keeps the call open; where it does not ask, the call returns after 25
minutes with nothing, to be made again.

When the assistant changes a design you have looked at, the diagram shows
what changed: a box or a line that was added is green, one that changed is
amber, and one that was removed is still drawn where it was, faint, in a
dashed red outline. Every view that is not as it was says so beside its
name. **Changes** lists what differs in the one showing, each something to
click, and can take the marks off, to see the design as it is. **Accept** says the design
is right as it stands: the marks go, the assistant is told, and what it
changes after that is shown against the design you accepted. Until you
accept one, that is the design `serve --review` first showed.

What is said is kept in one file beside the model: `rustc4-review.json` in
a directory, `shop.review.json` for `shop.c4`. Commit it as a record of why
the design is as it is, or leave it out. An empty file ending `.lock`
appears beside it, which `serve` and `mcp` take turns by: leave it where it
is, and out of what you commit. A thread is on a box or a line of
one view, by its name there. Rename or remove that and the thread is kept:
**Comments** lists it as having nowhere to be, until it is resolved.
`rustc4 query designs/checkout -- comments` says the same as the tool.
The design last accepted is kept beside it as a bundle, `rustc4-baseline.json`
(`shop.baseline.json`), which anything here reads as a model: `rustc4 serve
designs/checkout/rustc4-baseline.json` shows it.

With `--review`, `serve` writes those two files from what is posted to it. A
browser can post only from the page `serve` itself shows: another site's
page is refused. That keeps a web page from speaking for you, and is not a
lock. Anything else that can reach the port, a script or `curl`, can post
as the reviewer, and the assistant acts on what it reads there. `serve`
answers this machine only unless told otherwise (`--host`, or the image,
which listens to everyone), so open it wider only where you trust whoever
can reach it.

### In the Claude app

Where the assistant runs somewhere your browser cannot reach, such as a
cloud session, there is no `serve` to open. The same viewer can be shown
as a page inside the Claude app instead, which has comments of its own:

```bash
rustc4 build designs/checkout --review -o site
```

writes the viewer with the model and the design last accepted, and the
assistant publishes `index.html`, `style.css`, `main.js`, `rustc4_bg.wasm`
and `model.json` from it as an artifact that may place its own comment
pins (the `comments` capability, with `customAnchors`). In the app's
comment mode, click a box, a line or the empty canvas and write; a comment
sent to Claude wakes the session that published the page. The app draws
the pins and the threads. The viewer tells it what each click is on, by
view and name (`shop/node.shop.api`), so a pin stays on its box when the
diagram is drawn again, and says where each pin goes as you pan and zoom.

The assistant then changes the model, builds again, publishes the new
`model.json`, and answers in the thread. What changed is marked as under
`serve`. There is no Accept button there, since the page has nowhere to
keep it: say so, and the assistant runs `rustc4 accept designs/checkout`
before it builds again. Send, drafts and `await_review` are `serve`'s; the
app's own sending takes their place.

## In an editor

`rustc4 lsp` is a language server on stdio: it colors the source by what
each name means, reports the problems in every file of the model as you
type, gives each file's outline, says what
an element or a kind is when you point at its name, goes to where it is
defined, in whichever file that is, finds everywhere it is written,
renames an element in every file at once, and suggests what could be
written where the cursor is. It reads the `.c4` files under the
editor's folder (or the paths given) as one model, with the editor's unsaved
text in place of what is on disk.

[docs/editors.md](docs/editors.md) says how to set it up in Neovim, Helix,
Emacs, IntelliJ, Sublime Text and Claude Code, from each one's own settings,
and in VS Code, which needs an extension to start a language server: the one
in [`editors/vscode`](editors/vscode) does only that.

## The language

The LikeC4 dialect, most of it:

| | |
| --- | --- |
| `specification` | `element` kinds with `style` and tags, `relationship` kinds with tags and a `title`, `description` and `technology` for every relationship of the kind, `tag`, `color name #hex` or `rgb(r, g, b)`; `notation 'what this kind means'` on a kind, for the legend (a view can say otherwise: `style a { notation '…' }`, `include a with { notation '…' }`) |
| `model` | elements (`name = kind 'Title'` or `kind name 'Title'`), nested to any depth; `title`, `description`, `summary` (what the box says, if it should differ from the description), `technology`, `#tags`, `link`, `metadata`, `style`; relationships `a -> b 'title' 'description' 'technology'`, both ways `a <-> b`, `-> b` from inside an element, `a -[kind]-> b` (or `a .kind b`), with `line`, `color`, `head`, `tail` (`normal`, `open`, `vee`, `crow`, `diamond`, `dot` and the hollow `o…` ones) and `link`s; `navigateTo view` on a relationship for a view that shows more of it, to open from its line wherever it is drawn (a view can say so of its own lines, `include a -> b with { navigateTo view }`, and a step of a dynamic view for itself); `descriptionFile ./docs/a.md` for a description kept in a `.md` or `.txt` file beside the source; `extend a.b { }` for more children, tags, metadata and links, `extend a -> b 'title' { }` for a relationship's; strings in `'''three quotes'''` (or `"""`) for text with quotes of its own, which in a `description`, a `summary`, a step's `notes` or a `.md` `descriptionFile` is [Markdown](#markdown); `metadata` values as lists (`regions ['us', 'eu']`) |
| `views` | `view id of element`, `view b extends a`, `title`, `description`, `include` / `exclude` of `*`, `a.b`, `a.*`, `a.**`, `a._`, `element.kind = k`, `element.tag = #t`, `-> a`, `a ->`, `-> a ->`, `a -> b`, and those of one kind `a -[kind]-> b`; `where` after any of them (`include * where kind is service and tag is not #old`, and after a relationship `-> a where source.tag is #x`: `kind`, `tag`, `metadata.key`, `is` / `is not`, `and`, `or`, `not`, brackets); `include a with { color red }`, and for the lines `include a -> b with { color red; line solid; title '…' }`; `style targets { }`; `autoLayout TopBottom / LeftRight / BottomTop / RightLeft`, then if you like how far apart rows and boxes are (`autoLayout LeftRight 120 110`); `rank same { a, b }` to put boxes on one row, `rank min` / `max` on the first or last, `rank source` / `sink` with that row to themselves; `global style name` and `global predicate name`; `group 'Title' { include a, b }` draws a frame around what it brings into the view, with `color`, `border` and `opacity` of its own, groups inside groups, and `global predicate name` (an element stays in the first group that includes it, and one drawn inside another element stays there; in a deployment view the frame goes inside the node its members share); `dynamic view id { a -> b 'title'; a <- b; a -> b -> c; parallel { } }` with `notes`, drawn as numbered steps; `variant sequence` draws them as a sequence diagram; blocks of steps `parallel` / `par`, `opt`, `loop`, `break`, `alt { when 'x' { } else { } }` and `try { } catch 'x' { } finally { }`, each with a title if you like and any of them inside another, drawn in a sequence as a frame round their steps (as a diagram, their steps are shown in order, as LikeC4 does) |
| `deployment` | where things run: `deploymentNode` kinds in the specification (with `style`, `notation`, `technology`, tags, as an element kind); in `deployment { }`, nodes (`environment prod 'Production'` or `prod = environment`) nested to any depth with the properties of an element, and `extend`; `instanceOf shop.api` in a node deploys an element there, under the element's name or its own (`api2 = instanceOf shop.api`), as the element is except where it says otherwise (`title`, `description`, `technology`, `style`, `icon`; its `#tags` and `link`s are added, its `metadata` replaces); relationships written between nodes and instances (`eu.db -[streaming]-> us.db 'replicates'`). What the model says goes on between two elements goes on between their instances, each joined to the nearest of the other's: the one in the same node rather than one in another zone. `deployment view id { }` in `views` shows it with the same `include`, `exclude`, `where`, `style`, `autoLayout` and `rank`, naming nodes and instances (`include prod.**`); a part of a name may skip levels (`eu.db`); a node named only for what is in it (`prod.*`) is drawn around them where that sets them apart, and `includeAncestors true` draws every node around what shows |
| Styles | shapes `rectangle person browser mobile cylinder storage queue component document bucket agent`; the theme colors or your own; `border` (`none` for no border), `opacity`; `size`, `padding` and `textSize` from `xsmall` to `xlarge`; `multiple true` for a stack; `icon` from a URL, an image file beside the source (`icon ./icons/db.svg`, `./logo.png`), with `iconSize` and `iconPosition left / right / top / bottom` |
| `global` | `style name targets { }`, `styleGroup name { }`, `predicateGroup name { }`: rules with a name, for any view to ask for |
| `import` | `import { a } from 'project'` is checked and otherwise unneeded: names are already global |

Sources may be split over any number of `.c4` (or `.likec4`) files; they are
read as one model. A mistake is reported with its file, line and column, and
everything that could be understood is still drawn.

Not there yet, each reported as a warning ("not supported yet") and never
silently ignored, with the rest of the model still drawn:

- `diff` blocks
- in a deployment: naming something inside an instance (`vm.db.log` means
  the instance `vm.db`), an element in a deployment view's `rank`, and
  `global` rules in a deployment view
- `multiple` on a view's `group`, `ortho` routing, manual layout
- see-through colors, `sizing fixed`
- the icons LikeC4 bundles (`tech:rust`, `aws:lambda`) and `iconColor`,
  icons from `@/` aliases
- `multiple` on a relationship, links on a kind or a view, `order`

### Markdown

A `description`, a `summary` or a step's `notes` in three quotes is
Markdown, as LikeC4 has it, and so is a `descriptionFile` that is not a
`.txt`. A string in one quote says what it says, asterisks and all.

```
search = service 'Search' {
  description '''
    Finds a book by a phrase like "the one with the whale".

    - by **title**, *author* or subject
    - in the [[shelves]] and the [[union|regional catalogue]]

    Who shares what is in [[view:sharing]].
  '''
}
```

The panel beside the diagram shows it as it is meant: headings, lists,
quotes, code, tables, **strong**, *emphasis*, ~~struck~~, `code` and links
(to `http`, `https`, `mailto` or a path; any other says its words and goes
nowhere). `[[shelves]]` is the element of that full name, said by its title
or by the label after a `|`, and a click on it shows that element;
`[[view:sharing]]` is a view, and a click opens it. A box, a tooltip and
the line under a view's title say the same in words alone, and so does
every image exported.

Not there yet: a warning for a `[[name]]` that names nothing (it is shown
as written), and completing or following one in an editor. HTML in
Markdown is shown as text. `rustc4 query` and the MCP server give a
description as it is written.

## What is next

- **A bundled font for PNG export**, so the CLI's PNGs do not depend on what
  the machine has installed (they use Helvetica, Arial or the nearest
  sans-serif found).
- More of the language server: renaming a kind.

## Contributing

Issues and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md)
says how to build and test a change, how the code is put together, and how
a release is made.

## License

[MIT](LICENSE).
