# Reviewing a design with an assistant

rustc4 supports a review loop between a person and an AI assistant. The
assistant writes the model. You look at the diagrams and comment directly
on them. The assistant reads your comments, edits the model and replies.
The diagrams mark what it changed.

In this Shop example, the reviewer asks for a second Kafka consumer.
The new Analytics service and its connection appear in green. Fulfilment
still receives the same order events.

![The reviewer comments on Order events, reads the assistant's reply, resolves the thread and accepts the design](review-loop.gif)

The loop has two halves:

- `rustc4 serve --review` shows the diagrams in your browser and records
  your comments.
- `rustc4 mcp`, pointed at the same paths, gives the assistant tools to
  read those comments and reply.

```bash
rustc4 serve designs/checkout --review                                  # you, in a browser
claude mcp add design -- /path/to/rustc4 mcp /path/to/designs/checkout  # the assistant
```

When the assistant runs somewhere your browser cannot reach, such as a
cloud session, use the [Claude app](#in-the-claude-app) variant instead.

## Commenting

- Click a box or a line and type to comment on it.
- Click **Comments** to comment on the view as a whole, for example when
  something is missing from it.

Each comment starts a thread, and a pin on the diagram marks where it is.

Comments are drafts until you press **Send**, so you can go through the
whole design and send everything in one batch. A pin is dashed while it
holds something unsent, and orange when the thread is waiting for you.

Once you send, the assistant reads the threads and edits the files. The
page redraws as each file is saved. It replies in each thread to say what
it changed or why it did not, and it can start threads of its own to ask
you something.

When a thread is settled, **Resolve** it. The pin leaves the diagram and
the thread is kept in the review file. **Reopen** brings it back.

A thread is attached to a box or a line by its id within a view, not by a
position on the canvas. If that element is renamed or removed, the thread
is not lost: **Comments** lists it as no longer attached to anything until
you resolve it.

## What the assistant sees

The MCP server adds these tools to the
[query tools](mcp.md#mcp-server):

| Tool | What it does |
| --- | --- |
| `await_review` | Blocks until you press Send or Accept, then returns every thread that has something new |
| `comments` | Returns all open threads: what each one is attached to and whose turn it is. Drafts you have not sent are not included |
| `changes` | Lists what differs from the last accepted design, with the views that show each difference |
| `reply` | Posts a reply in a thread |
| `comment` | Starts a new thread on a view, or on a box or line in it |

After proposing a design, the assistant calls `await_review` and waits. You
do not need to type anything to it in between. If the MCP client asks for
progress notifications, the server sends one every few seconds, which keeps
the call open for as long as the client allows. If it does not, the call
returns empty after 25 minutes and the assistant calls it again.

`rustc4 query designs/checkout -- comments` and `-- changes` print the same
information in a terminal.

## Seeing what changed

When the assistant changes a design you have already looked at, the diagram
marks the differences:

| Mark | Meaning |
| --- | --- |
| Green | Added |
| Amber | Changed |
| Faint, with a dashed red outline | Removed. It is still drawn where it used to be |

Each view that differs is flagged in the list of views. **Changes** lists
the differences in the current view. Click one to select it. The same panel
can hide the marks so you can see the design as it now stands.

Differences are measured against a baseline. At first, that is the design
as it was when `serve --review` started. Press **Accept** when the design
is right. The marks clear, the assistant is told, and the accepted design
becomes the new baseline.

## Files

A review and its baseline are stored beside the first input path.
Use the same paths in the same order for `serve`, `mcp` and `accept`.
These files must be regular files. Keep their directory writable when
posting comments or accepting a design.

| Model | Review | Baseline |
| --- | --- | --- |
| A directory, `designs/checkout` | `designs/checkout/rustc4-review.json` | `designs/checkout/rustc4-baseline.json` |
| A file, `shop.c4` | `shop.review.json` | `shop.baseline.json` |

- **The review file** holds every thread. Commit it if you want a record of
  why the design is the way it is, or leave it out of version control.
- **The baseline** is the last accepted design, stored as a
  [bundle](cli.md#bundle). You can open it like any model:
  `rustc4 serve designs/checkout/rustc4-baseline.json`.
- **A `.lock` file** appears beside the review file. It is empty. `serve`
  and `mcp` use it to take turns writing. Leave it in place and do not
  commit it.

## Who can post comments

With `--review`, `serve` writes the review and baseline files from what is
posted to it. It accepts posts from a browser only when they come from the
page it served itself, so another website open in your browser cannot
comment in your name.

That check is not authentication. Anything else that can reach the port,
such as a script or `curl`, can post as the reviewer, and the assistant
will act on what it reads. By default `serve` listens on `127.0.0.1` only.
Use `--host` only on a network where you trust everyone who can reach
the port. In [Docker](install.md#container-image), publish the port on
host loopback with `-p 127.0.0.1:8080:8080`. The container listens on
all interfaces internally.

## In the Claude app

When the assistant runs in a cloud session there is no local `serve` for
your browser to open. The viewer can instead be published as an artifact in
the Claude app, which has a comment system of its own.

```bash
rustc4 build designs/checkout --review -o site
```

This writes the viewer, the model and the last accepted design. The
assistant publishes `index.html`, `style.css`, `main.js`, `rustc4_bg.wasm`
and `model.json` from `site/` as an artifact, declared with the `comments`
capability and `customAnchors` so that the page may place comment pins
itself.

In the app's comment mode, click a box, a line or the empty canvas and
write. Sending a comment to Claude wakes the session that published the
page. The app draws the pins and threads. The viewer tells it what each
click landed on, by view and id (`shop/node.shop.api`), and where each pin
belongs as you pan and zoom, so a pin stays on its box when the diagram is
redrawn.

The assistant then edits the model, runs `rustc4 build` again, publishes
the new `model.json` and replies in the thread. Changes are marked the same
way as under `serve`.

Two things differ from `serve --review`:

- **There is no Accept button**, because the page has nowhere to store a
  baseline. Tell the assistant you accept the design, and it runs
  `rustc4 accept designs/checkout` before its next build.
- **Send, drafts and `await_review` do not apply.** The app's own comment
  sending replaces them.
