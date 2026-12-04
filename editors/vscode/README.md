# rustc4 for VS Code

C4 architecture models in the LikeC4 language (`.c4`, `.likec4`), with:

- colors, from a TextMate grammar;
- problems as you type, in this file and in every other file of the model;
- an outline (and breadcrumbs) of the elements and views a file defines;
- what an element or an element kind is, when you point at its name: its
  title, kind, technology, description, and what it uses and is used by;
- go to definition (F12, or ⌘/Ctrl-click) from any name, in any file of
  the model, to where it is defined; from a kind, to the specification;
- the diagrams beside the source, redrawn as you type: *rustc4: Open
  Diagrams to the Side* (the preview button over a `.c4` file, or
  ⌘K V / Ctrl+K V). It is the same viewer `rustc4 build` publishes: the
  views, going into an element, its details, the legend, and SVG or PNG
  export to a file you choose.

Everything but the colors comes from `rustc4 lsp`, which this extension
starts. Install `rustc4` (see the repository's README) and put it on the
`PATH`, or set `rustc4.path` to where it is.

The model is every `.c4` and `.likec4` file under the workspace's folders,
plus any open file outside them, read as one: an element defined in one file
and used in another is not a problem.

The official LikeC4 extension claims the same file extensions; with both
installed, choose which one a file opens with from the language picker in
the status bar.

## Building it

```bash
bazel build //editors/vscode:extension
# Try it in a window of its own:
code --extensionDevelopmentPath="$(bazel info bazel-bin)/editors/vscode/extension"
# Or package it, and install the .vsix:
cp -r "$(bazel info bazel-bin)/editors/vscode/extension" /tmp/rustc4-vscode
chmod -R u+w /tmp/rustc4-vscode
(cd /tmp/rustc4-vscode && npx @vscode/vsce package --no-dependencies)
code --install-extension /tmp/rustc4-vscode/rustc4-0.1.0.vsix
```

## IntelliJ and other JetBrains IDEs

The same server and the same grammar, with no plugin of ours:

1. Colors: *Settings → Editor → TextMate Bundles → +*, and choose the
   `extension` directory built above.
2. Problems and the outline: install the free
   [LSP4IJ](https://plugins.jetbrains.com/plugin/23257-lsp4ij) plugin, then
   *Settings → Languages & Frameworks → Language Servers → +*: command
   `rustc4 lsp`, and under *Mappings → File name patterns* add `*.c4` and
   `*.likec4` with language id `c4`.
