# Reviewing a design with an assistant

Review a design on its diagrams while an AI assistant edits the model.
Click a box or a line and say what should change. The assistant reads your
comments, edits the model and replies in the same thread. The diagrams
mark what it changed until you accept the design.

In this Shop example, the reviewer asks for a second Kafka consumer.
The new Analytics service and its connection appear in green. Fulfilment
still receives the same order events.

![The reviewer comments on Order events, reads the assistant's reply, resolves the thread and accepts the design](review-loop.gif)

You need:

- `rustc4` [installed](install.md).
- An assistant that can run `rustc4 mcp` as an
  [MCP server](mcp.md#mcp-server) and edit the model's files. The examples
  use Claude Code.
- A model to review, in a directory that you and the assistant can both
  write to. The review is
  [stored beside the model](#where-the-review-is-stored).

When the assistant runs somewhere your browser cannot reach, such as a
cloud session, review [in the Claude app](#in-the-claude-app) instead.

## Who can post comments

`rustc4 serve --review` does not ask who you are. Anything that can reach
its port, such as a script or `curl`, can post as the reviewer. `serve`
writes what is posted to the review and baseline files, and the assistant
acts on what it reads.

- Keep the default address, `127.0.0.1`. Only this machine can reach it.
- Use `--host` only on a network where you trust everyone who can reach
  the port.
- In [Docker](install.md#serve-a-live-preview), publish the port on host
  loopback with `-p 127.0.0.1:8080:8080`. The container listens on all
  interfaces internally. Mount the model without `:ro`, because the
  review is written beside it.

From a browser, `serve` takes posts only from the page it served itself,
so another website open in your browser cannot comment in your name. That
check is not authentication.

## Start a review

1. Start the viewer in review mode on your model, here
   `designs/checkout`.

   ```bash
   rustc4 serve designs/checkout --review
   ```

   Open the address it prints, `http://127.0.0.1:8080` by default. The
   top bar has **Comments**, **Send** and **Accept**.

2. Give the assistant the review tools. With Claude Code:

   ```bash
   claude mcp add design -- /path/to/rustc4 mcp /path/to/designs/checkout
   ```

   Use the same paths in the same order as for `serve`. Both commands
   look for the review beside the first path.

3. Tell the assistant what to design or change, and to wait for your
   review when it is done. It waits until you click **Send** or
   **Accept**, so you do not need to type anything to it in between.

## Comment on the diagrams

1. Click a box or a line. To comment on the view as a whole, for example
   when something is missing from it, click **Comments** instead.
2. Type what should change and click **Comment**.
3. Do the same wherever you have something to say, in any view. Each
   comment is a draft, marked **Not sent yet**, so you can go through the
   whole design first. **Discard** takes a draft back.
4. Click **Send** to send your drafts for the selected design in one batch.

Each comment starts a thread. A pin marks every box and line that has an
open thread. The pin is dashed while the thread holds something unsent,
and orange when the thread is waiting for you.

## Answer and resolve threads

Once you send, the assistant reads the threads and edits the files. The
page redraws as each file is saved. The assistant replies in each thread
to say what it changed or why it did not, and it can start threads of its
own to ask you something.

A thread reads **Waiting for the agent** once the assistant has it, and
**Waiting for you** when it has replied. If it stays at
**Sent, not read yet**, ask the assistant to wait for your review again.

- Click an orange pin to read the reply. **Comments** lists every open
  thread, in this view and the others.
- To answer, type your reply, click **Reply**, then **Send**. A reply is
  a draft too.
- When a thread is settled, click **Resolve**. The pin leaves the diagram
  and the thread is kept in the review file. To bring it back, click the
  box or line again, then **1 resolved**, then **Reopen**.

A thread on a box or a line belongs to it in that view only, and stays
with it when the diagram is redrawn. If the box or line is renamed or
removed, the thread is not lost. **Comments** lists it, with the name of
what it was on, until you resolve it.

## See what changed

When the assistant changes a design you have already looked at, the diagram
marks the differences:

| Mark | Meaning |
| --- | --- |
| Green | Added |
| Amber | Changed |
| Faint, with a dashed red outline | Removed. It is still drawn where it used to be |

Each view that differs is labelled **changed** or **new** in the list of
views. Click **Changes** to list the differences in the current view, then
click one to select it. **Hide the marks** in the same panel shows the
design as it now stands.

Differences are measured against a baseline: the design you last accepted.
Until you accept one, that is the design as it was when you first ran
`serve --review` on the model.

## Review a proposal

Choose a [named diff](language.md#named-diffs) under **Proposals**. Pins,
threads and drafts belong to the selected proposal, even on a box that
also appears in **Current design**. **Send** sends only that design's
drafts. Switch back to see any drafts you left in another design.

Send any feedback you want the assistant to see before you
[apply or discard](cli.md#diff) a proposal. The review file keeps its
threads under the proposal name. They stay off the current design, and
`rustc4 query designs/checkout -- comments all` still shows sent feedback.
Reusing the same proposal name can bring those threads back. Accept the
current design separately to update the baseline.

## Accept the design

When the design is right, click **Accept**. The marks clear, the assistant
is told, and the accepted design becomes the new baseline. Open threads
stay open until you resolve them.

## Review tools for the assistant

`rustc4 mcp` adds five tools to the [query tools](mcp.md#mcp-server):

| Tool | What it does |
| --- | --- |
| `await_review` | Waits until you click **Send** or **Accept**, then returns every thread that has something new. Returns at once if you sent something while it was not waiting |
| `comments` | Returns all open threads: what each one is attached to and whose turn it is. Drafts you have not sent are not included |
| `changes` | Lists what differs from the last accepted design, with the views that show each difference |
| `reply` | Posts a reply in a thread |
| `comment` | Starts a new thread on a view, or on a box or line in it |

To read the same threads and differences in a terminal, run:

```bash
rustc4 query designs/checkout -- comments
rustc4 query designs/checkout -- changes
```

## Where the review is stored

A review and its baseline are stored beside the first input path.

| Model | Review | Baseline |
| --- | --- | --- |
| A directory, `designs/checkout` | `designs/checkout/rustc4-review.json` | `designs/checkout/rustc4-baseline.json` |
| A file, `shop.c4` | `shop.review.json` | `shop.baseline.json` |

Use the same paths in the same order for `serve`, `mcp` and `accept`.
For [multiple projects](cli.md#paths), also pass the same `--project <name>`
to each command. The first input path determines where review files
live, so changing the project name alone does not separate reviews.

These files must be regular files, not links. Keep their directory
writable when posting comments or accepting a design.

- **The review file** holds every thread. Commit it if you want a record of
  why the design is the way it is, or leave it out of version control.
- **The baseline** is the last accepted design, stored as a
  [bundle](cli.md#bundle). You can open it like any model:
  `rustc4 serve designs/checkout/rustc4-baseline.json`.
- **A `.lock` file** appears beside the review file. It is empty. Leave it
  in place and do not commit it.

## In the Claude app

When the assistant runs in a cloud session there is no local `serve` for
your browser to open. The assistant can publish the review as an artifact
in the Claude app instead.

Anyone with access to the artifact can read your current model and the
last accepted version, including material you have since removed.

Ask the assistant to publish the review. It builds the page with
`rustc4 build designs/checkout --review -o site`. The
[contributor guide](../CONTRIBUTING.md#a-review-inside-the-claude-app)
says which files it publishes and how.

- **To comment**, use the app's comment mode: click a box, a line or the
  empty canvas and write. Sending the comment to Claude wakes the session
  that published the page. There are no drafts and no **Send** button.
- **To see what changed**, wait for the reply in the thread. The assistant
  edits the model and publishes the page again. Changes are marked the
  same way as under `serve`.
- **To accept**, tell the assistant that you accept the design. The page
  has no **Accept** button. The assistant runs
  `rustc4 accept designs/checkout` before its next build.
