# rustc4 in an editor

`rustc4 lsp` is a language server: it speaks the
[Language Server Protocol](https://microsoft.github.io/language-server-protocol/)
on stdin and stdout. Any editor that can start a language server for a file
type can use it. Point it at the command `rustc4 lsp`, for files ending in
`.c4` or `.likec4`.

What it gives you:

- **Problems as you type**, in every file of the model, not only the one
  you are typing in: a name used in one file and defined in another is fine,
  and renaming it in one shows where the others now break.
- **An outline** of the elements and views a file defines, nested as
  written.
- **Hover** over an element's or a kind's name: its title, kind,
  technology, description, what it contains, uses and is used by.
- **Go to definition** from any element name (each part of `shop.api`),
  in any file, and from a kind to the specification.

The model is every `.c4` and `.likec4` file under the folder the editor has
open (its *workspace folder* or *root*), with unsaved text in place of what
is on disk, plus any open file outside it. If the editor names no folder,
only the open files are read. To read other folders instead, give them:
`rustc4 lsp ../other-repo ./here`.

`rustc4 lsp` does not color the text. To see the diagrams while you edit, run
`rustc4 serve <folder>` and open http://localhost:8080 beside the editor; it
redraws whenever a file is saved.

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
with `:checkhealth vim.lsp`. Hover is `K`, go to definition `<C-]>`, and the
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

`hx --health c4` says whether Helix finds the server. Hover is `Space k`, go to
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
`M-.`, and the outline is `imenu`.

## VS Code

VS Code starts a language server only from an extension made for it, so this
takes a generic one: install **Generic LSP Client**
(`llllvvuu.llllvvuu-glspc`) from the Marketplace, then in `settings.json`:

```json
{
  "files.associations": { "*.c4": "c4", "*.likec4": "c4" },
  "glspc.serverCommand": "rustc4",
  "glspc.serverCommandArguments": ["lsp"],
  "glspc.languageId": "c4"
}
```

It runs one server per window. If it says `spawn rustc4 ENOENT`, give the
full path in `glspc.serverCommand`, or start VS Code with `code .` from a
shell that has `rustc4` on its `PATH`. In Restricted Mode extensions are
off: trust the folder for it to start.

## IntelliJ IDEA and other JetBrains IDEs

Install the free **LSP4IJ** plugin, then *Settings → Languages & Frameworks
→ Language Servers → +*:

- **Server**: name `rustc4`, command `rustc4 lsp`.
- **Mappings → File name patterns**: `*.c4` and `*.likec4`, language id `c4`.

The outline is the Structure tool window.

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

## Zed

Zed starts a language server only for a language that an extension defines,
so there is no settings-only way to use `rustc4 lsp` in it yet.

## Something else

Most editors that speak LSP need the same three things: the command
(`rustc4 lsp`), the files it is for (`*.c4`, `*.likec4`), and where the
project's root is (the folder whose `.c4` files make up the model). Nothing
else needs configuring: `rustc4 lsp` takes no settings and asks for no
initialization options.
