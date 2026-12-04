// Starts `rustc4 lsp` for .c4 files. Everything it shows (problems, the
// outline, hovers, the diagrams) comes from the server; this only says how to
// start it, and opens the viewer beside the source.

import * as vscode from "vscode";
import { LanguageClient, type LanguageClientOptions, type ServerOptions } from "vscode-languageclient/node";
import { Preview } from "./preview";

let client: LanguageClient | undefined;

function command(): string {
  return vscode.workspace.getConfiguration("rustc4").get<string>("path") || "rustc4";
}

async function start(): Promise<void> {
  const server: ServerOptions = { command: command(), args: ["lsp"] };
  const options: LanguageClientOptions = {
    documentSelector: [
      { scheme: "file", language: "c4" },
      { scheme: "untitled", language: "c4" },
    ],
    // Files changed outside the editor (a checkout, a pull) are read again.
    synchronize: { fileEvents: vscode.workspace.createFileSystemWatcher("**/*.{c4,likec4}") },
    // Told when the model changes, for the diagrams to follow.
    initializationOptions: { sources: true },
  };
  client = new LanguageClient("rustc4", "rustc4", server, options);
  client.onNotification("rustc4/sourcesChanged", () => Preview.changed());
  try {
    await client.start();
    // A new server: the diagrams from its model.
    Preview.changed();
  } catch (e) {
    client = undefined;
    const open = "Settings";
    const chosen = await vscode.window.showErrorMessage(
      `Could not start '${command()} lsp': ${e instanceof Error ? e.message : String(e)}. ` +
        "Install rustc4, or set rustc4.path to where it is.",
      open,
    );
    if (chosen === open) {
      await vscode.commands.executeCommand("workbench.action.openSettings", "rustc4.path");
    }
  }
}

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  context.subscriptions.push(
    vscode.commands.registerCommand("rustc4.preview", () => Preview.show(context.extensionUri, () => client)),
  );
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration(async (e) => {
      if (e.affectsConfiguration("rustc4.path")) {
        await client?.stop();
        await start();
      }
    }),
  );
  await start();
}

export async function deactivate(): Promise<void> {
  await client?.stop();
}
