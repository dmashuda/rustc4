# rustc4

[Website](https://rustc4.com/) · [Playground](https://rustc4.com/playground/) · [Documentation](https://rustc4.com/docs/start/) · [Development site](https://rustc4.com/dev/)

[![CI](https://github.com/dmashuda/rustc4/actions/workflows/ci.yml/badge.svg)](https://github.com/dmashuda/rustc4/actions/workflows/ci.yml)

Architecture diagrams as code, in the [C4](https://c4model.com) style. You
describe a system once, as a model written in the
[LikeC4](https://likec4.dev) language, and every diagram is a view of that
model. Change the model and the diagrams that show the change are redrawn.

One binary checks your model, exports SVG, PNG and JSON, and builds an
interactive site. Rendering works offline. The `serve` command starts a
local web server for live previews.

To try it without installing anything, open the
[playground](https://rustc4.com/playground/) and edit the example shop.
The diagram is redrawn as you type.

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

Make sure `$HOME/.local/bin` is on your `PATH`, then run `rustc4 --help`
to see the commands.

See the [install guide](docs/install.md) for the other platforms, the
[container image](docs/install.md#container-image), signed build
attestations, the software bill of materials (SBOM) and instructions for
building from source.

## Try it

Clone this repository for the example models, then preview the shop.

```bash
git clone https://github.com/dmashuda/rustc4 && cd rustc4
rustc4 serve examples/shop.c4
```

Open http://127.0.0.1:8080 to see the shop and everything around it. Click
a box or a line to see what it is and what it connects to. Double-click a
box that has a magnifying glass to open the view of what is inside it. On
**Shop**, that is the view in the picture above. When you save a change to
`examples/shop.c4`, the page redraws. Press Ctrl-C in the terminal to stop
the preview.

To write the diagrams to files instead, run
`rustc4 export svg examples/shop.c4 -o out`. It writes one SVG per view,
and `out/shop.svg` is the view in the picture above. The
[command line guide](docs/cli.md) has the other formats and commands, such
as `check` for CI and `build`, which writes the viewer as a static site. A
built site includes the model source, so anyone who can open the site can
read your model.

The other [examples](examples) are separate models, so run one model at a
time. rustc4 combines the `.c4` and `.likec4` files it finds in a directory
into one model, and `rustc4 check examples` fails with errors such as
`There is already a view 'index'`.

- [`rustc4.c4`](examples/rustc4.c4) shows how rustc4 draws itself. Run
  `rustc4 serve examples/rustc4.c4` and double-click either arrow from
  **Model author** to follow an SVG export or a playground edit.
- [`letsencrypt/`](examples/letsencrypt) is a real system: how Let's Encrypt
  checks a domain and signs its certificate, drawn from its public source.
- [`bigbank.c4`](examples/bigbank.c4) is LikeC4's own example.
- [`delivery/`](examples/delivery) has icons, sizes, `where` and legends.
- [`library/`](examples/library) has relationship styles and Markdown
  descriptions.

To write a model of your own, follow
[Your first diagram](https://rustc4.com/docs/start/).

## Review a design with an AI assistant

Ask for changes directly on a diagram. Your assistant updates the model,
and you review the differences before accepting them. In this Shop
example, the reviewer asks for a second Kafka consumer, and the new
Analytics service appears in green. [Set up a review](docs/review.md).

![A reviewer asks for Analytics, checks the highlighted changes and accepts the design](docs/review-loop.gif)

## Documentation

| Guide | What it covers |
| --- | --- |
| [Command line](docs/cli.md) | Every command and option, the viewer, legends, icons |
| [Language](docs/language.md) | The supported parts of LikeC4, with examples, and what is missing |
| [Many repositories](docs/multi-repo.md) | Keeping each system's model in its own repository and reading them as one |
| [Editors](docs/editors.md) | Problems as you type, completion and rename, with setup for Neovim, Helix, Emacs, VS Code, JetBrains IDEs, Sublime Text and Claude Code |
| [MCP](docs/mcp.md) | Letting an AI assistant query the model, and asking the same questions from the shell |
| [Design review](docs/review.md) | Commenting on diagrams while an assistant edits the model |
| [Installing](docs/install.md) | Release binaries, the container image, building from source |

## How it differs from LikeC4

rustc4 is a separate implementation of the same language, not a fork.

- **One binary.** The CLI, the web viewer, the MCP server and the language
  server ship together, with no runtime to install.
- **Its own layout.** rustc4 does not use Graphviz, so expect spacing and
  line routes that differ from LikeC4's. The same source produces the same
  diagram in the CLI and in the browser, on every platform.
- **One model from many repositories.** Every command accepts several paths
  and reads them as a single model. See
  [many repositories](docs/multi-repo.md).
- **Design review with an AI assistant.** You comment on the diagrams, the
  assistant edits the model, and the viewer marks what was added, changed
  or removed since the design you last accepted. See
  [design review](docs/review.md).
- **Not all of the language yet.** Run `rustc4 check` to catch
  [unsupported features](docs/language.md#not-supported-yet). Some
  differences produce no warning, so compare your diagrams before
  migrating. See
  [LikeC4 compatibility](https://rustc4.com/docs/compatibility/).

## Contributing

Issues and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md)
explains how to build and test a change, how the code is organised and how
releases are made.

## License

[MIT](LICENSE)
