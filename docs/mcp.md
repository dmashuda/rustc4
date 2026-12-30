# Ask questions about your model

You can ask rustc4 what a model contains, where an element is defined and
what depends on what:

- `rustc4 mcp` answers an AI assistant, over the
  [Model Context Protocol](https://modelcontextprotocol.io) (MCP).
- `rustc4 query` answers you at the command line.

Both give the same answers. They are short plain text, and they refer to
every element by its full name (`shop.api.orders`), so one answer can be
fed straight into the next question.

## Connect an assistant

You need `rustc4` [installed](install.md) where the assistant runs, and an
assistant that can start an MCP server as a local command, as Claude Code
can. Once connected, the assistant can read everything in the model, and
may send it to its own service.

1. Register `rustc4 mcp <path>...` as an MCP server in your assistant.
   With Claude Code:

   ```bash
   claude mcp add architecture -- /path/to/rustc4 mcp /path/to/model
   ```

   Replace the two paths with the full paths of the binary and of your
   model: a file, a directory or a [bundle](cli.md#bundle). You can give
   several. For [multiple projects](cli.md#paths), supply the directories
   needed for imports and select one project. For example, register
   `rustc4 mcp shop payments --project shop` and check the same model with
   `rustc4 query shop payments --project shop -- overview`.

2. Ask the assistant what the model contains. For `examples/shop.c4` it
   should report 14 elements, 15 relationships and 7 views. If it cannot,
   run `rustc4 query /path/to/model -- overview` in a terminal to see the
   answer, or which path is wrong.

The assistant starts `rustc4 mcp` itself, so you do not run it in a
terminal. It reads the files again whenever they change, so it can stay
running while the model is edited.

## MCP server

`rustc4 mcp <path>...` gives the assistant these tools. Each is also a
question for `rustc4 query`, written as the second column shows.

| Tool | Question | What it answers |
| --- | --- | --- |
| `overview` | `overview` | What the model contains: counts, kinds, and the top-level elements with a line about each. The place to start |
| `search` | `search <words> [--kind <kind>] [--tag <tag>]` | Elements whose name, title, description, technology or tags match some words, and relationships whose labels do. Optional `kind` and `tag` filters. Turns a topic such as "Kafka" into element names |
| `element` | `element <name>` | Everything about one element: description, technology, tags, the file and line where it is defined, its children, what it uses and what uses it |
| `neighbors` | `uses <name> [depth]`, `used-by <name> [depth]` | Dependencies followed outward from an element: what it uses, what uses it, or (the tool only) both. One step unless you give a depth, and 10 at most. Answers "what could break if this changes?" |
| `path` | `path <from> <to>` | The shortest chain of relationships from one element to another |
| `views` | `views` | The views the model defines, with their ids |
| `view` | `view <id>` | One view as text: the elements it shows, nested as drawn, and the relationships between them |

Five more tools (`await_review`, `comments`, `changes`, `reply` and
`comment`) are for
[design review](review.md#review-tools-for-the-assistant).

For a [named diff](language.md#named-diffs), get the proposal name and its
view IDs from `overview`. Pass the name as `proposal` to `comment`, for
example `{"proposal":"asyncReceipts","view":"checkout","on":"queue","text":"Who retries delivery?"}`.
Omit `proposal` for the current design. Both `comments` and `await_review`
identify proposal threads by name. Use the thread number with `reply` to
continue the same conversation.

## `rustc4 query`

Put the question after `--`. From the rustc4 repository root:

```bash
rustc4 query examples/shop.c4 -- used-by shop.db 2
```

```
shop.db (Database, database)

shop.db is used by:
Directly (1):
- shop.api (API, service): reads
2 steps away (2):
- shop.web (Storefront, app): calls [HTTPS, JSON] (through shop.api)
- shop.mobile (Mobile app, app): calls [HTTPS, JSON] (through shop.api)
```

The questions are in the second column of the [table above](#mcp-server).
Two more are about a [design review](review.md): `comments` prints its
open threads, `comments all` the resolved ones too, and `changes` prints
what differs from the last accepted design.

An element can be named in full (`shop.api.orders`) or by its last part
(`orders`) when only one element has that name. If several do, the answer
says there is no such element and lists the closest full names.

Dependencies are followed at the level of the element you name. Ask about a
service and the answer is in services, even when the relationship was
written between two of their components.
