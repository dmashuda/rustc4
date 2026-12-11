# Querying the model: MCP and `rustc4 query`

An architecture model answers questions that are hard to answer from source
code: what exists, who owns it, what depends on what. rustc4 exposes those
questions in two ways:

- `rustc4 mcp` serves them to an AI assistant over the
  [Model Context Protocol](https://modelcontextprotocol.io).
- `rustc4 query` answers them at the command line.

Both give the same answers. They are short plain text, and they refer to
every element by its full name (`shop.api.orders`), so one answer can be
fed straight into the next question.

## MCP server

`rustc4 mcp <path>...` speaks MCP on stdin and stdout. It reads the files
again whenever they change, so it can stay running while the model is
edited.

Register it with your client. With Claude Code:

```bash
claude mcp add architecture -- /path/to/rustc4 mcp /path/to/model
```

The path can be a file, a directory or a [bundle](cli.md#bundle), and you
can give several.

| Tool | What it answers |
| --- | --- |
| `overview` | What the model contains: counts, kinds, and the top-level elements with a line about each. The place to start |
| `search` | Elements whose name, title, description, technology or tags match some words, and relationships whose labels do. Optional `kind` and `tag` filters. Turns a topic such as "refunds" into element names |
| `element` | Everything about one element: description, technology, tags, the file and line where it is defined, its children, what it uses and what uses it |
| `neighbors` | Dependencies followed outward from an element for up to 10 steps: what it uses, what uses it, or both. Answers "what could break if this changes?" |
| `path` | The shortest chain of relationships from one element to another |
| `views` | The views the model defines, with their ids |
| `view` | One view as text: the elements it shows, nested as drawn, and the relationships between them |

Five more tools (`await_review`, `comments`, `changes`, `reply` and
`comment`) are for [design review](review.md).

## `rustc4 query`

Put the question after `--`:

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

| Question | Answer |
| --- | --- |
| `overview` | What the model contains |
| `search <words> [--kind <kind>] [--tag <tag>]` | Matching elements and relationships |
| `element <name>` | One element in full |
| `uses <name> [depth]` | What it depends on |
| `used-by <name> [depth]` | What depends on it |
| `path <from> <to>` | How one element reaches another |
| `views` | The views and their ids |
| `view <id>` | One view as text |
| `comments [all]` | The threads of a [review](review.md) |
| `changes` | What differs from the last accepted design |

An element can be named in full (`shop.api.orders`) or by its last part
(`orders`) when only one element has that name.

Dependencies are followed at the level of the element you name. Ask about a
service and the answer is in services, even when the relationship was
written between two of their components.
