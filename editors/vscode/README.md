# rustc4 for VS Code

Write C4 architecture models in VS Code, in the
[LikeC4](https://likec4.dev) language. In `.c4` and `.likec4` files you
get colors, problems as you type in every file of the model, an outline,
hover, go to definition, completion, find references and rename. The
[editors guide](https://github.com/dmashuda/rustc4/blob/main/docs/editors.md#what-you-get)
says what each one does.

The extension is not on the Marketplace yet. You build it yourself from
the [rustc4 repository](https://github.com/dmashuda/rustc4), which takes
Bazel and Node.js.

## Set up

1. [Install `rustc4`](https://github.com/dmashuda/rustc4/blob/main/docs/install.md)
   and add it to your `PATH`, or set `rustc4.path` in your user settings
   to the executable.
2. [Build and install the extension](https://github.com/dmashuda/rustc4/blob/main/docs/editors.md#vs-code).
3. Open the folder that holds your model, then a `.c4` file in it. Every
   `.c4` and `.likec4` file under the folder is read as one model, so open
   one model's folder, not a folder that holds several.

The text is colored once `rustc4` is running. To see a problem, change the
target of a relationship to a name the model does not have, such as
`nowhere`. The name is underlined as you type, and the **Problems** panel
says `There is no element 'nowhere'.`

## See the diagrams while you edit

The extension does not draw them. In VS Code's terminal, run
`rustc4 serve .` and open the address it prints. The page redraws when you
save.

## Nothing happens when you open a `.c4` file

VS Code probably cannot find `rustc4`. When that is so, it says
`rustc4 client: couldn't create connection to server.` Started from the
Dock or a launcher, VS Code may not see your shell's `PATH`.

1. Set `rustc4.path` to the full path of the executable, such as
   `/home/you/.local/bin/rustc4`. Write it out: `~` and `$HOME` are not
   expanded. Set it in your user settings: in Restricted Mode, VS Code
   ignores a `rustc4.path` in the folder's own settings
   (`.vscode/settings.json`).
2. Run **Developer: Reload Window** from the Command Palette.

If that is not it, look in the **Output** panel under **rustc4** for the
error.
