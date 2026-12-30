// The whole extension: start `rustc4 lsp` for .c4 files. Everything it
// shows (problems, outline, hover, go to definition) is the server's, so
// this does not change when the server learns something new.

const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

exports.activate = async () => {
  const command = vscode.workspace.getConfiguration("rustc4").get("path") || "rustc4";
  client = new LanguageClient(
    "rustc4",
    "rustc4",
    { command, args: ["lsp"] },
    {
      documentSelector: [{ language: "c4" }],
      // Files changed outside the editor (a checkout, a pull) are read again.
      synchronize: { fileEvents: vscode.workspace.createFileSystemWatcher("**/*.{c4,likec4,likec4.snap}") },
    },
  );
  await client.start();
};

exports.deactivate = () => client?.stop();
