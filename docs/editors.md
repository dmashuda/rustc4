# rustc4 in an editor

`rustc4 lsp` is a language server: it speaks the
[Language Server Protocol](https://microsoft.github.io/language-server-protocol/)
on stdin and stdout. Any editor that can start a language server for a file
type can use it. Point it at the command `rustc4 lsp`, for files ending in
`.c4` or `.likec4`.

What it gives you:

- **Colors**, by what each piece is: an element, an element or relationship
  kind, a view, a tag, a keyword, a property, a value, a string, a comment.
  Names are colored by what the model says they are, so `shop` the element
  and `system` the kind differ, and a name the model does not have is left
  plain. They come as LSP *semantic tokens*; there is no grammar file.
- **Problems as you type**, in every file of the model, not only the one
  you are typing in: a name used in one file and defined in another is fine,
  and renaming it in one shows where the others now break.
- **An outline** of the elements and views a file defines, nested as
  written.
- **Hover** over an element's or a kind's name: its title, kind,
  technology, description, what it contains, uses and is used by.
- **Go to definition** from any element name (each part of `shop.api`),
  in any file, and from a kind to the specification.
- **Completion** as you type: what a statement may start with where the
  cursor is, a property's values (`shape`, `color`, `head`), an element
  wherever a name goes, what is inside it after a dot (`shop.`), a kind
  after `name =`, a relationship kind in `-[ ]->`, a view after
  `navigateTo`, a tag after `#`.
- **Find references**: everywhere an element is written, in every file,
  and everything of a kind.
- **Rename** an element, a deployment node or an instance from any place
  it is written; every file that names it is edited. A name something
  beside it already has is refused, and a kind cannot be renamed yet.

The model is every `.c4` and `.likec4` file under the folder the editor has
open (its *workspace folder* or *root*), with unsaved text in place of what
is on disk, plus any open file outside it. If the editor names no folder,
only the open files are read. To read other folders instead, pass them
explicitly, as in `rustc4 lsp ../other-repo ./here`.

Use source files or directories for the language server. It does not
unpack JSON bundles. Scans skip hidden directories, `node_modules` and
symbolic links. Icons and descriptions must be under a
[model root](cli.md#paths). Include shared asset directories in the
workspace or pass them on the command line.

To see the diagrams while you edit, run `rustc4 serve <folder>` and open
http://127.0.0.1:8080 beside the editor. It redraws whenever a file is
saved.

In every example below, `rustc4` must be on the `PATH` the editor sees. An
editor started from the dock or a launcher may not see your shell's `PATH`,
so if the server fails to start, give the full path to `rustc4` instead.

## Neovim (0.11 or later)

In `init.lua`:

```lua
vim.filetype.add({ extension = { c4 = "c4", likec4 = "c4" } })

vim.lsp.config("rustc4", {
  cmd = { "rustc4", "lsp" },
  filetypes = { "c4" },
  root_markers = { ".git" },
})
vim.lsp.enable("rustc4")
```

The root found from `root_markers` is the folder the model is read from. Check
with `:checkhealth vim.lsp`. Colors come on by themselves. Hover is `K`, go to definition `<C-]>`, and the
outline is `gO`.

## Helix

In `languages.toml` (`~/.config/helix/languages.toml`, or
`.helix/languages.toml` in a project):

```toml
[[language]]
name = "c4"
scope = "source.c4"
file-types = ["c4", "likec4"]
roots = [".git"]
language-servers = ["rustc4"]

[language-server.rustc4]
command = "rustc4"
args = ["lsp"]
```

`hx --health c4` says whether Helix finds the server. Helix colors only from
tree-sitter grammars, not from a language server, so `.c4` files stay plain
in it; everything else works. Hover is `Space k`, go to
definition `g d`, and the outline `Space s`.

## Emacs (29 or later, with Eglot)

```elisp
(define-derived-mode c4-mode prog-mode "C4"
  "Mode for rustc4 architecture models.")
(add-to-list 'auto-mode-alist '("\\.\\(c4\\|likec4\\)\\'" . c4-mode))

(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(c4-mode . ("rustc4" "lsp"))))
(add-hook 'c4-mode-hook #'eglot-ensure)
```

Problems show through Flymake, hover through ElDoc, go to definition is
`M-.`, and the outline is `imenu`. Colors need a client that asks for
semantic tokens: `lsp-mode` does; Eglot does only in recent versions.

## VS Code

VS Code starts a language server only from an extension made for it, so
there is one here, [`editors/vscode`](../editors/vscode), as thin as one can
be: about twenty lines that start `rustc4 lsp` for `.c4` and `.likec4` files,
with Microsoft's language client library and nothing else. It is not on the
Marketplace yet; build and install it:

```bash
bazel build //editors/vscode:extension
cp -r "$(bazel info bazel-bin)/editors/vscode/extension" /tmp/rustc4-vscode
chmod -R u+w /tmp/rustc4-vscode
(cd /tmp/rustc4-vscode && npx @vscode/vsce package)
code --install-extension /tmp/rustc4-vscode/rustc4-0.1.0.vsix
```

It turns on semantic highlighting for `.c4` files, so the colors show
whatever the theme. If `rustc4` is not on the `PATH` VS Code sees, set
`rustc4.path` in your settings to where it is. In Restricted Mode only your user settings' value
counts, never a folder's.

Instead of it, any generic LSP client extension works too, set up for the
command `rustc4 lsp` and a language id given to `*.c4` by
`files.associations`.

## IntelliJ IDEA and other JetBrains IDEs

Install the free **LSP4IJ** plugin, then *Settings → Languages & Frameworks
→ Language Servers → +*:

- **Server**: name `rustc4`, command `rustc4 lsp`.
- **Mappings → File name patterns**: `*.c4` and `*.likec4`, language id `c4`.

The outline is the Structure tool window. Colors come on by themselves.

## Sublime Text

Install the **LSP** package. Sublime matches a server to files by their
syntax, so first give `.c4` files one: save this as
`Packages/User/C4.sublime-syntax`:

```yaml
%YAML 1.2
---
name: C4
file_extensions: [c4, likec4]
scope: source.c4
contexts:
  main: []
```

Then *Preferences → Package Settings → LSP → Server Configurations*
(`LanguageServers.sublime-settings`):

```json
{
  "rustc4": {
    "enabled": true,
    "command": ["rustc4", "lsp"],
    "selector": "source.c4"
  }
}
```

For colors, also set `"semantic_highlighting": true` in the LSP package's own
settings (*Preferences → Package Settings → LSP → Settings*).

## Claude Code

Claude Code reads a language server from a plugin, which for this is two
files and no code. Make a folder anywhere, say `~/rustc4-claude`, with
`.claude-plugin/plugin.json`:

```json
{
  "name": "rustc4",
  "description": "rustc4 language server for C4 architecture models",
  "version": "0.1.0"
}
```

and `.lsp.json` beside `.claude-plugin`:

```json
{
  "c4": {
    "command": "rustc4",
    "args": ["lsp"],
    "extensionToLanguage": { ".c4": "c4", ".likec4": "c4" }
  }
}
```

Start Claude Code with `claude --plugin-dir ~/rustc4-claude`. The server
starts the first time Claude edits a `.c4` file, and from then on every
edit comes back with the problems it made (`Found N new diagnostic
issues`, shown with Ctrl+O), in that file and in the others it breaks.
Claude can also go to a definition, read a hover, find every reference
to an element and list a file's symbols; searching symbols across the
workspace comes back empty, as `rustc4 lsp` does not answer that yet. If nothing
happens, `/plugin` → *Errors* says why (`Executable not found in $PATH`,
for one).

For questions about the architecture rather than about a file ("what
depends on the ledger?"), `rustc4 mcp` is the better tool. See
[mcp.md](mcp.md).

## Zed

Zed starts a language server only for a language that an extension defines,
so there is no settings-only way to use `rustc4 lsp` in it yet.

## Something else

Most editors that speak LSP need the same three things: the command
(`rustc4 lsp`), the files it is for (`*.c4`, `*.likec4`), and where the
project's root is (the folder whose `.c4` files make up the model). Nothing
else needs configuring: `rustc4 lsp` takes no settings and asks for no
initialization options.
