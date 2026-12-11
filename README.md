# rustc4

[![CI](https://github.com/dmashuda/rustc4/actions/workflows/ci.yml/badge.svg)](https://github.com/dmashuda/rustc4/actions/workflows/ci.yml)

Architecture diagrams as code, in the [C4](https://c4model.com) style. You
describe a system once, as a model written in the
[LikeC4](https://likec4.dev) language, and every diagram is a view of that
model. Change the model and the diagrams that show the change are redrawn.

rustc4 is a single binary with nothing else to install. It checks a model,
exports its views as SVG or PNG, builds a static site with an interactive
viewer, and serves that viewer locally while you edit. The same binary is
a language server for editors and an MCP server for AI assistants.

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

Download the archive for your platform from the
[releases page](https://github.com/dmashuda/rustc4/releases) and put the
`rustc4` binary on your `PATH`. On Linux x86_64:

```bash
curl -LO https://github.com/dmashuda/rustc4/releases/download/v0.6.0/rustc4-v0.6.0-linux-x86_64.tar.gz
tar -xzf rustc4-v0.6.0-linux-x86_64.tar.gz
cp rustc4-v0.6.0-linux-x86_64/rustc4 ~/.local/bin/
```

There are also builds for Linux aarch64, macOS arm64 and Windows x86_64,
and a container image:

```bash
docker run --rm -v "$PWD:/work" ghcr.io/dmashuda/rustc4 check .
```

[docs/install.md](docs/install.md) covers verifying a download, running in
a container and building from source.

`main` is well ahead of v0.6.0. The language server, the deployment model,
Markdown descriptions and design review are documented here but not in
that release. Until the next one, build from source to use them.

## Try it

Clone this repository for the example models, or point the commands at a
`.c4` file of your own.

```bash
rustc4 check examples/shop.c4                 # report problems in the model
rustc4 serve examples/shop.c4                 # viewer on http://127.0.0.1:8080, redrawn when you save
rustc4 export svg examples/shop.c4 -o out     # one SVG per view
rustc4 export png examples/shop.c4 -o out --view shop
rustc4 build examples/shop.c4 -o dist         # a static site you can host anywhere
```

In the viewer, click a box or a line to see what it is and what it connects
to. Double-click a box that has a magnifying glass to open the view of
what is inside it.

[`examples/`](examples) has four models: `shop.c4`, `bigbank.c4` (LikeC4's
own example), `delivery/` (icons, sizes, `where`, legends) and `library/`
(relationship styles, Markdown descriptions). Run a command on one of them
at a time. Given a directory, rustc4 reads every file under it as a single
model, so `rustc4 check examples` reports the names that more than one of
them defines.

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
- **A smaller language.** Some LikeC4 features are missing. Each one
  produces a "not supported yet" warning and the rest of the model is still
  drawn. The list is in
  [docs/language.md](docs/language.md#not-supported-yet).

## Roadmap

- Bundle a font for PNG export. A PNG is currently drawn with Helvetica,
  Arial or the nearest sans-serif installed on the machine, so the result
  depends on what is installed. The container image already includes a
  font.
- Language server: renaming a kind.
- The unsupported language features listed in
  [docs/language.md](docs/language.md#not-supported-yet).

## Contributing

Issues and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md)
explains how to build and test a change, how the code is organised and how
releases are made.

## License

[MIT](LICENSE)
