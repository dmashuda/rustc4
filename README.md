# rustc4

[Website](https://rustc4.com/) · [Playground](https://rustc4.com/playground/) · [Documentation](https://rustc4.com/docs/start/) · [Development site](https://rustc4.com/dev/)

[![CI](https://github.com/dmashuda/rustc4/actions/workflows/ci.yml/badge.svg)](https://github.com/dmashuda/rustc4/actions/workflows/ci.yml)

Architecture diagrams as code, in the [C4](https://c4model.com) style. You
describe a system once, as a model written in the
[LikeC4](https://likec4.dev) language, and every diagram is a view of that
model. Change the model and the diagrams that show the change are redrawn.

One binary checks your model, exports SVG, PNG and JSON, and builds an
interactive site. Rendering works offline. The `serve` command starts a
local web server for live previews. The same binary speaks LSP to editors
and MCP to AI assistants over standard input and output.

![The example shop, from the inside](docs/shop.svg)

> **Status: early.** The command line, the supported language and the
> exported JSON may change between releases. rustc4 is an independent
> project, not affiliated with LikeC4. It reads the same language, apart
> from the features listed under
> [not supported yet](docs/language.md#not-supported-yet).

## What a model looks like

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
  view index { include * }          // the customer and the shop
  view shop of shop { include * }   // inside the shop, and who uses it
}
```

The specification names the kinds of thing in your architecture, the model
says what exists and how it is connected, and each view picks a part of the
model to draw. The picture above is the `shop` view of a fuller version of
this model, [`examples/shop.c4`](examples/shop.c4).

## Install

The [v0.10.0 release](https://github.com/dmashuda/rustc4/releases/tag/v0.10.0)
includes Linux x86_64 and aarch64, macOS arm64 and Windows x86_64 builds.
On Linux x86_64, run these commands in an empty directory to check the
archive against the v0.10.0 checksum before installing.

```bash
version=v0.10.0
archive="rustc4-$version-linux-x86_64.tar.gz"
sha256=b6d1ce970ecbbdba8860cab774b3d57917fce2688e9767d2e0b910611135ab0d
curl -fLO "https://github.com/dmashuda/rustc4/releases/download/$version/$archive" &&
  printf '%s  %s\n' "$sha256" "$archive" | sha256sum --check - &&
  tar -xzf "$archive" &&
  install -Dm755 "rustc4-$version-linux-x86_64/rustc4" "$HOME/.local/bin/rustc4"
```

Make sure `$HOME/.local/bin` is on your `PATH`. To try Docker instead,
run this from a directory containing one model.

```bash
docker run --rm --network none --user "$(id -u):$(id -g)" \
  -v "$PWD:/work:ro" ghcr.io/dmashuda/rustc4:v0.10.0 check .
```

See the [install guide](docs/install.md) for signed build attestations,
the software bill of materials (SBOM), a pinned Docker image and
instructions for building from source.

## Try it

Clone this repository for the example models, or point the commands at a
`.c4` file of your own.

```bash
rustc4 check examples/shop.c4                 # report problems in the model
rustc4 export svg examples/shop.c4 -o out     # one SVG per view
rustc4 export json examples/shop.c4 -o out --view shop
rustc4 export png examples/shop.c4 -o out --view shop
rustc4 build examples/shop.c4 -o dist         # a static site including the model source
rustc4 serve examples/shop.c4                 # preview on http://127.0.0.1:8080 until Ctrl-C
```

In the viewer, click a box or a line to see what it is and what it connects
to. Double-click a box that has a magnifying glass to open the view of
what is inside it.

To see how rustc4 draws itself, run `rustc4 serve examples/rustc4.c4`.
In [the model](examples/rustc4.c4), double-click either arrow from the model
author to follow an SVG export or a playground edit. The crate dependencies
[come from Bazel](CONTRIBUTING.md#updating-the-rustc4-example).

The other [examples](examples) are `shop.c4`, `bigbank.c4` (LikeC4's own
example), `delivery/` (icons, sizes, `where`, legends) and `library/`
(relationship styles, Markdown descriptions). Run one model at a time.
rustc4 combines the `.c4` and `.likec4` files it finds into one model, so
`rustc4 check examples` reports duplicate names.

## Review a design with an AI assistant

Pin a comment to **Order events** asking for a second Kafka consumer.
The assistant edits the Shop model and replies in the same thread.
Check the new Analytics service and its connection in green, then accept
the design. [Set up a review](docs/review.md).

![A reviewer asks for Analytics, checks the highlighted changes and accepts the design](docs/review-loop.gif)

## Documentation

| Guide | What it covers |
| --- | --- |
| [Command line](docs/cli.md) | Every command and option, the viewer, legends, icons |
| [Language](docs/language.md) | The supported parts of LikeC4, with examples, and what is missing |
| [Many repositories](docs/multi-repo.md) | Keeping each system's model in its own repository and reading them as one |
| [Editors](docs/editors.md) | Setting up `rustc4 lsp` in Neovim, Helix, Emacs, VS Code, JetBrains IDEs, Sublime Text and Claude Code |
| [MCP](docs/mcp.md) | Letting an AI assistant query the model, and asking the same questions from the shell |
| [Design review](docs/review.md) | Commenting on diagrams while an assistant edits the model |
| [Installing](docs/install.md) | Release binaries, the container image, building from source |
| [Contributing](CONTRIBUTING.md) | Building, testing, how the code is organised, releasing |

## How it differs from LikeC4

rustc4 is a separate implementation of the same language, not a fork.

- **One binary.** The CLI, the web viewer, the MCP server and the language
  server ship together, with no runtime to install.
- **Its own layout engine.** Diagrams are laid out by a layered algorithm
  written in Rust rather than by Graphviz. Text is measured from a built-in
  table of glyph widths, so the same source produces the same diagram in
  the CLI and in the browser, on every platform.
- **One model from many repositories.** Every command accepts several paths
  and reads them as a single model.
- **Design review for agentic development.** When an AI agent writes or
  changes the model, you comment directly on the diagrams. The agent reads
  your comments over MCP, edits the model and replies in each thread. The
  viewer marks what was added, changed or removed since the design you
  last accepted, so you review the change and not the whole model again.
  See [docs/review.md](docs/review.md).
- **Language support.** See the [unsupported LikeC4 features](docs/language.md#not-supported-yet)
  for warnings and fallback behavior.

## Contributing

Issues and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md)
explains how to build and test a change, how the code is organised and how
releases are made.

## License

[MIT](LICENSE)
