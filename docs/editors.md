# rustc4 in an editor

Set up your editor to run `rustc4 lsp` for `.c4` and `.likec4` files. You
get colors, problems as you type in every file of the model, an outline,
hover, go to definition, completion, find references, rename and formatting.
[What you get](#what-you-get) describes each.

Before you start:

- [Install `rustc4`](install.md) and put it on the `PATH` the editor sees.
  An editor started from the dock or a launcher may not see your shell's
  `PATH`. If `rustc4` fails to start, give its full path in place of
  `rustc4` in the examples.
- Open the folder containing your model and any projects it imports.
  [Which files are read](#which-files-are-read) says why.
- The editor does not draw the diagrams. To see them, run
  [`rustc4 serve`](#see-the-diagrams-while-you-edit) beside it.

The sections below cover Neovim, Helix, Emacs, VS Code, JetBrains IDEs,
Sublime Text and Claude Code. [Zed](#zed) cannot use `rustc4 lsp` yet.

To check a setup, open a `.c4` file and change the target of a
relationship to a name the model does not have, such as `nowhere`. The
editor marks the name and says `There is no element 'nowhere'.`

## Neovim (0.11 or later)

Add this to `init.lua`:

```lua
vim.filetype.add({ extension = { c4 = "c4", likec4 = "c4" } })

vim.lsp.config("rustc4", {
  cmd = { "rustc4", "lsp" },
  filetypes = { "c4" },
  root_markers = { ".git" },
})
vim.lsp.enable("rustc4")
```

Open a `.c4` file, then run `:checkhealth vim.lsp` to check that `rustc4`
is attached to it. The model is read from the root that `root_markers`
finds, here the folder that holds `.git`.

Colors come on by themselves. Press `K` for hover, `<C-]>` to go to a
definition and `gO` for the outline.

## Helix

Helix shows no colors in `.c4` files. It colors only from tree-sitter
grammars, not from a language server. Everything else works.

Add this to `languages.toml` (`~/.config/helix/languages.toml`, or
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

Run `hx --health c4` to check that Helix finds `rustc4`. Press `Space k`
for hover, `g d` to go to a definition and `Space s` for the outline.

## Emacs (29 or later, with Eglot)

Colors need Eglot 1.20 or later. Emacs 29 and 30 come with an older one:
run `M-x eglot-upgrade-eglot` to get the latest.

Add this to your init file:

```elisp
(define-derived-mode c4-mode prog-mode "C4"
  "Mode for rustc4 architecture models.")
(add-to-list 'auto-mode-alist '("\\.\\(c4\\|likec4\\)\\'" . c4-mode))

(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(c4-mode . ("rustc4" "lsp"))))
(add-hook 'c4-mode-hook #'eglot-ensure)
```

Open a `.c4` file. Problems show through Flymake and hover through ElDoc.
Press `M-.` to go to a definition. The outline is `imenu`.

The other client, `lsp-mode`, shows colors once you set
`lsp-semantic-tokens-enable`. The lines above set up Eglot only.

## VS Code

The extension is not on the Marketplace yet. You build it from
[`editors/vscode`](../editors/vscode) in a checkout of the rustc4
repository. That needs the same setup as a
[build from source](install.md#build-from-source), Node.js for `npx`, and
VS Code's `code` command.

1. From the rustc4 repository root, build, package and install the
   extension:

   ```bash
   bazel build //editors/vscode:extension
   cp -r "$(bazel info bazel-bin)/editors/vscode/extension" /tmp/rustc4-vscode
   chmod -R u+w /tmp/rustc4-vscode
   (cd /tmp/rustc4-vscode && npx @vscode/vsce package)
   code --install-extension /tmp/rustc4-vscode/rustc4-0.1.0.vsix
   ```

2. Install `rustc4` and add it to your `PATH`, or set `rustc4.path` in
   your settings to the executable. Write the full path: `~` and `$HOME`
   are not expanded. In Restricted Mode only the value in your user
   settings counts, never a folder's. After you change the setting, run
   **Developer: Reload Window**.

3. Open a `.c4` file to see problems as you type.

To skip the build, use a generic LSP client extension instead. Set it up
to run `rustc4 lsp`, and give `*.c4` a language id with
`files.associations`.

## IntelliJ IDEA and other JetBrains IDEs

1. Install the free **LSP4IJ** plugin.
2. Open *Settings → Languages & Frameworks → Language Servers (LSP4IJ)*
   and click **+**.
3. On **Server**, enter the name `rustc4` and the command `rustc4 lsp`.
4. On **Mappings → File name patterns**, add `*.c4` and `*.likec4` with
   the language id `c4`.

Open a `.c4` file. Colors come on by themselves. The outline is the
Structure tool window.

## Sublime Text

1. Install the **LSP** package.

2. Give `.c4` files a syntax: Sublime matches a server to files by
   theirs. Save this as `Packages/User/C4.sublime-syntax`:

   ```yaml
   %YAML 1.2
   ---
   name: C4
   file_extensions: [c4, likec4]
   scope: source.c4
   contexts:
     main: []
   ```

3. Open *Preferences → Package Settings → LSP → Server Configurations*
   (`LanguageServers.sublime-settings`) and add the server:

   ```json
   {
     "rustc4": {
       "enabled": true,
       "command": ["rustc4", "lsp"],
       "selector": "source.c4"
     }
   }
   ```

4. For colors, set `"semantic_highlighting": true` in the LSP package's
   own settings (*Preferences → Package Settings → LSP → Settings*).

## Claude Code

This shows Claude the problems its edits make in `.c4` files. For
questions about the architecture rather than about a file ("what depends
on the ledger?"), [`rustc4 mcp`](mcp.md) is the better tool.

Claude Code takes a language server from a plugin. This one is two files.

1. Make a folder anywhere, say `~/rustc4-claude`, and save this in it as
   `.claude-plugin/plugin.json`:

   ```json
   {
     "name": "rustc4",
     "description": "rustc4 language server for C4 architecture models",
     "version": "0.1.0"
   }
   ```

2. Save this as `.lsp.json` in the same folder, beside `.claude-plugin`:

   ```json
   {
     "c4": {
       "command": "rustc4",
       "args": ["lsp"],
       "extensionToLanguage": { ".c4": "c4", ".likec4": "c4" }
     }
   }
   ```

3. Start Claude Code with `claude --plugin-dir ~/rustc4-claude`.

`rustc4 lsp` starts the first time Claude edits a `.c4` file. From then
on, every edit comes back with the problems it made, in that file and in
the others it breaks. Claude Code shows `Found N new diagnostic issues`.
Press Ctrl+O to see them.

Claude can also go to a definition, read a hover, find every reference to
an element and list a file's symbols. It cannot search symbols across the
workspace: `rustc4 lsp` does not answer that yet.

If nothing happens, run `/plugin` and open *Errors* to see why, for
example `Executable not found in $PATH`.

## Zed

You cannot use `rustc4 lsp` in Zed yet. Zed starts a language server only
for a language that an extension defines, so settings alone cannot add
one, and rustc4 has no Zed extension.

## Another editor

Any editor that can start a language server for a file type can use
`rustc4 lsp`. Tell it three things:

- the command: `rustc4 lsp`
- the files it is for: `*.c4` and `*.likec4`
- the project's root: the folder whose `.c4` files make up the model

Nothing else needs configuring. `rustc4 lsp` takes no settings and asks
for no initialization options. If the editor asks how to talk to it,
choose standard input and output (stdio).

For colors, the editor has to ask for semantic tokens, which its settings
may call semantic highlighting. There is no grammar file for it to color
from instead.

## What you get

- **Colors**, by what each piece is: an element, an element or relationship
  kind, a view, a tag, a keyword, a property, a value, a string, a comment.
  Names are colored by what the model says they are, so `shop` the element
  and `system` the kind differ, and a name the model does not have is left
  plain.
- **Problems as you type**, in every file of the model, not only the one
  you are typing in: a name used in one file and defined in another is fine,
  and renaming it in one shows where the others now break.
- **Format Document** uses your editor’s tabs or spaces to indent nested
  blocks. It adjusts spacing around assignments, arrows and braces while
  keeping your line breaks and the contents of multiline strings.
- **Code actions** inside a [named diff](language.md#named-diffs) let you
  apply or discard the whole proposal across files. The server uses the
  editor's open buffers, including unsaved changes, and returns the edits
  for the editor to apply.
- **An outline** of the elements and views a file defines, nested as
  written.
- **Hover** over an element's name: its title, kind, technology and
  description, and how many elements it contains, uses and is used by.
  Over a kind's name: how many elements are of that kind.
- **Go to definition** from any element name (each part of `shop.api`),
  in any file, and from a kind to the specification.
- **Completion** as you type: what a statement may start with where the
  cursor is, a property's values (`shape`, `color`, `head`), an element
  wherever a name goes, what is inside it after a dot (`shop.`), a kind
  after `name =`, a relationship kind in `-[ ]->`, a view after
  `navigateTo`, a tag after `#` and
  [declared icon names](language.md#icon-declarations) after a collection
  prefix such as `tech:`.
- **Find references**: everywhere an element is written, in every file,
  and everything of a kind.
- **Rename** an element, a deployment node or an instance from any place
  it is written; every file that names it is edited. A new name that is
  already taken is refused, and a kind cannot be renamed yet.

## Which files are read

The model is every `.c4` and `.likec4` file under the folder the editor has
open (its *workspace folder* or *root*), with unsaved text in place of what
is on disk, plus any open file outside it. Files without a configuration share one
model. [Configured projects](language.md#projects-and-imports) have
separate names. Go to definition, references and rename follow imports
across projects. If the editor names no folder, only open files are read.

The server follows [project file selection](language.md#project-files).
Add a shared include directory outside the current project to your
workspace folders or pass both paths to the server. Excluded sources
stay out of the model even when open in the editor.

To read other folders instead, add them to the command as absolute paths,
as in `rustc4 lsp /work/shop /work/billing`.

Use source files or directories for the language server. It does not
unpack JSON bundles. Scans skip hidden directories, `node_modules` and
symbolic links. Icons and descriptions must be under a
[model root](cli.md#paths). Include shared asset directories in the
workspace or pass them on the command line.

Editors that support dynamic file watcher registration notify the server
when a [manual layout](language.md#manual-layouts) changes. In other
editors, save a model file to refresh snapshot warnings.

## See the diagrams while you edit

Run [`rustc4 serve <folder>`](cli.md#serve) in a terminal and open
http://127.0.0.1:8080 beside the editor. It redraws when you save.
For [multiple projects](cli.md#paths), include the imported projects and
select the one to preview, for example `rustc4 serve shop payments --project shop`.
