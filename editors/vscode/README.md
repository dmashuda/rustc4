# rustc4 for VS Code

Write C4 architecture models in VS Code, in the
[LikeC4](https://likec4.dev) language. In `.c4` and `.likec4` files you
get colors, problems as you type, an outline, hover, go to definition,
completion, find references, rename and **Format Document**.

The extension is not on the Marketplace yet. You build it yourself from
the [rustc4 repository](https://github.com/dmashuda/rustc4).

## Set up

1. [Install `rustc4`](https://github.com/dmashuda/rustc4/blob/main/docs/install.md)
   and add it to your `PATH`, or set `rustc4.path` in your user settings
   to the executable.
2. [Build and install the extension](https://github.com/dmashuda/rustc4/blob/main/docs/editors.md#vs-code).
3. Open the folder containing the model and its imported projects,
   then open a `.c4` file.

The text is colored once `rustc4` is running. To see a problem, change the
target of a relationship to a name the model does not have, such as
`nowhere`. The **Problems** panel says `There is no element 'nowhere'.`

## Nothing happens when you open a `.c4` file

VS Code probably cannot find `rustc4`. Set `rustc4.path` in your user
settings to the full path of the executable, without `~` or `$HOME`, then
run **Developer: Reload Window**.
