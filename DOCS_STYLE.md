# Writing user docs for rustc4

Give readers the answer in the first few lines. Keep the details they
need to act on it safely. Stop when they can tell it worked.

Use this guide for website copy, the project and VS Code READMEs and the
Markdown guides in `docs/` and `apps/website/content/`.

## Choose what comes first

| Where | Lead with | Leave for later |
| --- | --- | --- |
| Home page or README | What you can make with rustc4 and how to try it | The full list of commands and integrations |
| How-to guide | The outcome and anything that could rule it out | Other ways to do the same job |
| Command or language reference | The exact name, what it does and a small example | Options, defaults and exceptions under searchable headings |
| Troubleshooting | The symptom in the reader’s words and the first thing to check | Less common causes |

Use headings people can scan. “Export one diagram” tells someone where
to stop scrolling. “Getting started with exports” makes them guess.

Put a warning **before** the step it changes. Someone about to publish
a diagram needs to know who can read the source before they copy a workflow.

## Write like you’re helping one person

Use “you” and the words readers see in the product. Start steps with a
verb. Name the button, file or command. Skip the announcement of what
the guide will cover.

**Before**

> In this section, we’ll walk through the process of managing feedback
> as part of the design review workflow.

**After**

> Click a box or line to leave a comment. When you’re ready,
> click **Send** to share all your drafts.

Read the passage aloud. If you’d say “save the file” to a colleague,
write that. Drop “simply” and “just” when a step might be hard.

## Keep implementation details out

Explain what readers can do, see or change. Move explanations of how
rustc4 is built to [the contributor guide](CONTRIBUTING.md).

For VS Code setup, explain how to point the extension at `rustc4`.
Skip the description of the language server protocol.

> Install `rustc4` and add it to your `PATH`, or set `rustc4.path` to the
> executable. Open a `.c4` file to see problems as you type.

A technical detail belongs when it changes a decision. For example, skip
how rustc4 packages the viewer. Explain what publishing it exposes.

> Anyone with access to the site can read your model source and assets.
> To share one diagram, export it as an SVG and inspect it before sending.

## Keep the common path short

Give a how-to one job. Show one working example and a visible result.
Number steps when order matters. Link to [export options](docs/cli.md#export)
instead of repeating each flag. Keep the full list in the reference.

> **Export one diagram**
>
> From the rustc4 repository root, run
>
> ```bash
> rustc4 export svg examples/shop.c4 --view shop -o out
> ```
>
> Open `out/shop.svg` to see the storefront and API.

## Review a page or pull request

- [ ] Read only the title, opening and headings. Can you find the answer or first action?
- [ ] Are prerequisites and risks visible before the affected step?
- [ ] Does each technical detail help someone choose, act or fix a problem?
- [ ] Have you cut detours and repeated explanations?
- [ ] Try the example as written. Do the names and results match what you see?

Make review comments specific. For example, “Move the warning about
source files above the workflow. Someone copying the YAML could miss it.”
