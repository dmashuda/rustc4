// The diagrams, beside the source: the same viewer as `rustc4 build` and
// `rustc4 serve` publish, in a webview. The model it shows is the language
// server's (what is saved, with what is typed and not yet saved), given to
// the viewer whenever the server says it changed.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";

type Source = { name: string; text: string };

export class Preview {
  private static current: Preview | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;

  static show(extension: vscode.Uri, client: () => LanguageClient | undefined) {
    if (Preview.current) {
      Preview.current.panel.reveal(vscode.ViewColumn.Beside, true);
      return;
    }
    const viewer = vscode.Uri.joinPath(extension, "viewer");
    const panel = vscode.window.createWebviewPanel(
      "rustc4.preview",
      "Diagrams",
      { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
      { enableScripts: true, localResourceRoots: [viewer], retainContextWhenHidden: true },
    );
    Preview.current = new Preview(panel, viewer, client);
  }

  /// The model changed: send it again, once typing pauses.
  static changed() {
    const preview = Preview.current;
    if (!preview) return;
    clearTimeout(preview.timer);
    preview.timer = setTimeout(() => void preview.send(), 150);
  }

  private constructor(
    private readonly panel: vscode.WebviewPanel,
    private readonly viewer: vscode.Uri,
    private readonly client: () => LanguageClient | undefined,
  ) {
    panel.onDidDispose(() => {
      clearTimeout(this.timer);
      Preview.current = undefined;
    });
    panel.webview.onDidReceiveMessage(async (message) => {
      if (message?.type === "ready") await this.send();
      if (message?.type === "save") await save(message.name, message.bytes);
    });
    void this.load();
  }

  private async load() {
    const webview = this.panel.webview;
    const shell = new TextDecoder().decode(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(this.viewer, "index.html")),
    );
    // The viewer's own page, with its files found where the extension keeps
    // them, and allowed to run its WebAssembly and nothing from elsewhere
    // but icons.
    const base = `${webview.asWebviewUri(this.viewer)}/`;
    const policy = [
      "default-src 'none'",
      `img-src ${webview.cspSource} data: https:`,
      `style-src ${webview.cspSource} 'unsafe-inline'`,
      `script-src ${webview.cspSource} 'wasm-unsafe-eval'`,
      `connect-src ${webview.cspSource}`,
      `font-src ${webview.cspSource}`,
    ].join("; ");
    webview.html = shell.replace(
      "<head>",
      `<head>\n    <base href="${base}" />\n    <meta http-equiv="Content-Security-Policy" content="${policy}" />`,
    );
  }

  private async send() {
    const client = this.client();
    if (!client) return;
    try {
      const model = await client.sendRequest<{ sources: Source[] }>("rustc4/sources");
      await this.panel.webview.postMessage({ type: "sources", sources: model.sources });
    } catch {
      // The server is restarting; it says when it has the model again.
    }
  }
}

/// A diagram exported from the viewer: where the user says.
async function save(name: string, bytes: Uint8Array) {
  const folder = vscode.workspace.workspaceFolders?.[0]?.uri;
  const target = await vscode.window.showSaveDialog({
    defaultUri: folder ? vscode.Uri.joinPath(folder, name) : undefined,
    saveLabel: "Export",
  });
  if (target) await vscode.workspace.fs.writeFile(target, new Uint8Array(bytes));
}
