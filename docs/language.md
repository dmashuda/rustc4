# The language

rustc4 reads models written in the [LikeC4](https://likec4.dev) language.
If you are migrating a model, start with the
[compatibility guide](compatibility.md). It explains the differences
that can affect your diagrams even when [`rustc4 check`](cli.md#check)
succeeds.

Most examples on this page are fragments. To run one, add a `specification`
that declares the kinds and tags it uses, and the elements it names. The
models in [`examples/`](../examples) are complete, and use nearly
everything on this page.

If you are new to the language, start with LikeC4's own documentation:
most of what it says applies here.

- [Files](#files)
- [Projects and imports](#projects-and-imports)
- [Project files and exclusions](#project-files)
- [Icon declarations](#icon-declarations)
- [specification](#specification): the kinds of element and relationship
- [model](#model): elements and relationships
- [Named diffs](#named-diffs)
- [views](#views): what to draw
- [Manual layouts](#manual-layouts)
- [Dynamic views](#dynamic-views): steps in order, or a sequence diagram
- [deployment](#deployment): where things run
- [global](#global): named rules that views share
- [Styles](#styles)
- [Markdown](#markdown)
- [Deliberate differences](#deliberate-differences)
- [Not supported yet](#not-supported-yet)

## Files

A model is any number of `.c4` or `.likec4` files, read together. A file
can contain [imports](#projects-and-imports) and top-level blocks
(`specification`, `model`, `deployment`, `views`, `global`, `likec4lib` and
[`diff`](#named-diffs)) in any order.

```
// A comment to the end of the line.
/* A comment between markers. */

model {
  api = service 'API'            // strings take single quotes
  db = database "Orders"         // or double quotes
}
```

A string in three quotes (`'''` or `"""`) can span lines and contain quotes
of its own. In some places it is read as [Markdown](#markdown).

A mistake is reported with its file, line and column. Everything that could
be understood is still drawn.

Names can contain consecutive hyphens or end in one, as in `api-`.
Write `api- -> db` to make the boundary between the name and arrow clear.

Properties such as `link`, `icon`, `descriptionFile` and `routing` accept
an optional colon. For example, `link: /docs/runbook 'Details'` opens
the runbook at the root of the site hosting the viewer.

### Projects and imports

Files in the same project share names. Files outside configured
projects and their [includes](#project-files) share the default project.
To give a project its own names, put a JSON file called `.likec4rc`,
`.likec4.config.json` or `likec4.config.json` in its directory. The nearest
configuration among the supplied files applies to each model file.

For example, put `{"name":"payments"}` in `payments/.likec4rc` and the
following in `payments/model.c4`.

```c4
specification { element system element service }
model {
  billing = system 'Billing' {
    api = service 'Invoices'
  }
}
```

Give `shop/.likec4rc` a different name and an image directory.

```json
{
  "name": "shop",
  "imageAliases": { "@assets": "./art" }
}
```

In `shop/model.c4`, import the top-level element to use it and its children.

```c4
import { billing } from 'payments'

specification { element service }
model {
  checkout = service 'Checkout' {
    icon @assets/cart.svg
    link @docs/help.md 'Help'
  }
  checkout -> billing.api 'Creates invoices'
}
views { view index { include * } }
```

Save a cart icon as `shop/art/cart.svg`, then run
`rustc4 check shop payments --project shop`. A reference to `billing.api`
identifies `@payments.billing.api` in the diagram. The import brings in
the element tree with its styles. Relationships, views and other roots
stay in the project that defines them. An unconnected imported root
needs an explicit include to appear in a landscape view.

Both `import { a, b } from 'payments'` and `import a, b from 'payments'`
work. A missing project or root is an error, as is importing a name
already used for another root. Each project needs a unique name.
rustc4 reads the JSON fields `name`, `imageAliases`, `implicitViews`,
[`include` and `exclude`](#project-files), and
[`manualLayouts.outDir`](#manual-layouts).
It does not run JavaScript or TypeScript configurations.

### Project files

Use `include.paths` to share source files with a project and `exclude` to
leave old or generated models out. These are settings in a project
configuration file. The `include` and `exclude` rules inside a view still
control which elements appear in the diagram.

For example, put this in `shop/.likec4rc` and run
`rustc4 check shop shared` from their parent directory.

```json
{
  "name": "shop",
  "include": { "paths": ["../shared"], "maxDepth": 3, "fileThreshold": 30 },
  "exclude": ["archive/**", "**/*.draft.{c4,likec4}", "./scratch.c4"]
}
```

- Paths are relative to the configuration file. Pass a shared directory
  outside the project's [model roots](cli.md#paths) as an additional input.
  Absolute paths, URLs and backslashes are invalid in `include.paths`.
- Each source belongs to one project. A file's nearest supplied configuration
  takes precedence over other projects' includes. For unconfigured files
  covered by several includes, the most specific directory wins. Ties use
  the first configuration path in lexical order.
- `maxDepth` limits additional searches to that many levels below each
  include directory. The default is 3, with values from 1 to 20. A project
  still includes its own directory recursively. `fileThreshold` warns when
  a directory contributes more than the given number of sources. It defaults
  to 30 and accepts 1 to 10000. The warning keeps all selected files.
- Exclusions apply to model sources under the project and its include
  directories. A pattern can match at any depth. Start it with `./` to
  match from each root. Matching a directory excludes its descendants.
  Use `*` and `?` within a name, `**` for zero or more directory levels,
  `[0-9]` for a range, `[^0-9]` for a character outside the range, and
  `{c4,likec4}` for alternatives. Use forward slashes and avoid nested braces.

Extended globs group alternatives with `|`. For example,
`"exclude": ["@(draft|test).c4", "src/**/@(old|tmp)/**"]` leaves out
`draft.c4` and `test.c4` at any depth and skips `old` and `tmp` directories
under `src`.

| Group | Matches | Example |
| --- | --- | --- |
| `@(…)` | Exactly one alternative | `@(draft\|test).c4` |
| `?(…)` | Zero or one | `model?(-old).c4` |
| `+(…)` | One or more | `v+([0-9]).c4` |
| `*(…)` | Zero or more | `model*(-copy).c4` |
| `!(…)` | None of the alternatives | `!(zz)*.c4` excludes `.c4` files except those starting with `zz` |

Groups can nest up to 16 levels. A leading `!` outside a group
(`!keep.c4`) cannot re-include a file. rustc4 warns and skips that pattern,
unclosed or excessively nested groups, and ambiguous repeated choices
such as `*(a|aa)` or `+(*|a)`. Other exclusions and project settings still
apply. Files covered only by a skipped pattern can appear in bundles
and sites.

### Image aliases

An alias in `imageAliases` starts with `@` and can contain letters,
digits, underscores and hyphens. Its directory is relative to the
configuration file, even for icons used in a subdirectory. In a
configured project `@/cart.svg` defaults to `images/cart.svg`. Set the
`@` key to change the directory. An unknown alias warns and leaves out
the icon. A missing file under a known alias is an error.

A link such as `link @docs/help.md 'Help'` keeps the URL `@docs/help.md`.
Image aliases only apply to icons. The viewer resolves relative links
against the page URL.

### Icon declarations

Declare names in a `likec4lib` block to offer them in editor completions
throughout the same project. Separate names with spaces or newlines.

```c4
likec4lib {
  icons {
    tech:rust
    aws:lambda
  }
}

specification { element service }
model {
  api = service 'Orders API' { icon tech:rust }
}
```

The six LikeC4 collections are `aws`, `azure`, `bootstrap`, `gcp`, `md`
and `tech`. After `icon tech:` the editor suggests `rust` in this example.
A collection marker such as `tech:bundle` supplies no individual names.

Save the SVG as `./icons/tech/rust.svg` beside the file that **uses**
`icon tech:rust`. The declaration can live in another file. Only used
icons need files, so this example never looks for `aws:lambda`. A missing
SVG produces a warning. Named icons still work without a declaration.
rustc4 never downloads icons or installs packs.

## specification

A `specification` block declares the kinds of element, relationship and
deployment node, the tags and any custom colors that the model uses.

```
specification {
  element service {
    notation 'A service we run'      // shown in the legend
    technology 'Rust'                // default for every service
    #ours                            // every service gets this tag
    style { shape rectangle; color primary }
  }

  relationship async {
    notation 'Sends without waiting for an answer'
    line dotted
    head open
  }

  tag ours
  tag legacy { color amber }

  color brand #6d28d9
  color paper rgb(120, 113, 108)
  color glass rgba(18, 111, 201, 50%)
  color mist #126fc980
}
```

| Statement | Meaning |
| --- | --- |
| `element <kind> { }` | A kind of element. Its `title`, `description` (or `descriptionFile`), `summary`, `technology`, `style`, tags, links, `metadata` and `notation` apply to every element of the kind |
| `relationship <kind> { }` | A kind of relationship. Its `line`, `color`, `head`, `tail`, `multiple`, tags, links, `metadata`, `notation`, `title`, `description` (or `descriptionFile`) and `technology` apply to every relationship of the kind |
| `deploymentNode <kind> { }` | A kind of [deployment](#deployment) node, with the same properties as an element kind |
| `tag <name>` | A tag, written `#name` where it is used. `tag <name> { color red }` accepts a theme color, a declared name or a literal color. The viewer's panel shows the tag in that color |
| `color <name> <value>` | A custom color written as `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(r, g, b)` or `rgba(r, g, b, a)` |

The last two hex digits give the alpha channel, from `00` (transparent)
to `ff` (opaque). In `rgba`, write alpha as a fraction from 0 to 1 or a
percentage. The examples `glass` and `mist` above give the same tint.
Group fills multiply the color's alpha by the group's opacity. On
relationships the caption background takes the alpha, while lines and
arrowheads stay solid.

A value that an element or relationship sets itself replaces the value from
its kind. Tags and links are combined instead: the kind's come first, then
its own. Metadata is combined key by key: a key that it sets replaces the
kind's value for that key, and the kind's other keys stay.

A kind's `notation` is the text its entry gets in the
[legend](cli.md#legends). A view can override it for the elements it names:
`style a { notation '…' }` or `include a with { notation '…' }`.

## model

A `model` block holds the elements and the relationships between them.

### Elements

```
model {
  customer = actor 'Customer'

  shop = system 'Shop' 'Sells things online' {
    api = service 'API' 'One front door for every client' 'Rust' {
      #ours
      link https://example.com/runbooks/api 'Runbook'
      metadata {
        owner 'platform'
        regions ['us', 'eu']
      }
      style { color indigo }
    }

    service worker 'Worker'      // LikeC4's other order: kind, then name
  }
}
```

An element is `name = kind`, optionally followed by its title, summary and
technology in that order. A nonempty second string sets the box text even
when the body or the kind also gives a summary. The description can still
come from the body or the kind. LikeC4 and rustc4 ignore a fourth string,
where Structurizr writes an element's tags. Elements
nest to any depth, and an element is referred to by its full name,
`shop.api`.

Inside the braces:

| Property | Meaning |
| --- | --- |
| `title`, `summary`, `technology` | The same as the three strings |
| `description` | The text shown in the viewer's panel. The box shows it when there is no summary |
| `descriptionFile ./docs/api.md` | Read Markdown (`.md`, `.markdown` or `.mdx`) or plain text (`.txt`) relative to this source file |
| `#tag` | A tag declared in the specification |
| `link <url> 'label'` | A link shown in the viewer's panel |
| `metadata { key 'value' }` | Free-form keys. A value can be a list: `regions ['us', 'eu']` |
| `icon` | An image for the box. See [Styles](#styles) |
| `style { }` | How this one element is drawn. See [Styles](#styles) |

### Relationships

```
model {
  customer -> shop.api 'orders through'

  // Title, then description, then technology.
  shop.api -> shop.worker 'queues work' 'One job per order' 'AMQP'

  shop.api -[async]-> shop.worker 'notifies'    // a relationship of a kind
  shop.api .async shop.worker 'notifies'        // the same, in dot form
  shop.api <-> partner 'shares records with'    // an arrowhead at each end

  shop.worker -> partner 'reports to' {
    technology 'HTTPS'
    line dashed
    color red
    head diamond
    tail odot
    link https://example.com/partner-api
    navigateTo reporting
  }
}
```

Inside an element, `-> b` is a relationship from that element.

| Property | Values |
| --- | --- |
| `title`, `description`, `technology` | The same as the three strings |
| `line` | `solid`, `dashed`, `dotted` |
| `multiple true` | Draw this relationship on its own line |
| `color` | A theme color or one declared in the specification |
| `head`, `tail` | `normal`, `open`, `vee`, `crow`, `diamond`, `dot`, the hollow `onormal`, `odiamond` and `odot`, or `none` |
| `descriptionFile ./docs/calls.md` | Read the description from a file, as for an element |
| `#tag`, `link`, `metadata` | As for an element |
| `navigateTo <view>` | A view that shows more about this relationship. Double-clicking the line opens it, in every view where the line is drawn |

### extend

`extend` adds to an element or relationship that is defined elsewhere,
usually in another file or repository.

```
model {
  extend shop.api {
    #reviewed
    metadata { tier 'gold' }
    cache = service 'Cache'
  }

  extend shop.api -> shop.worker 'queues work' {
    link https://example.com/queue
  }
}
```

| Extending | Adds | Sets, where none is written yet |
| --- | --- | --- |
| An element | Child elements, tags, links and `metadata` | `description` (or `descriptionFile`), `summary`, `technology` |
| A relationship | Tags, links and `metadata` | `description` (or `descriptionFile`), `technology` |

Name a relationship by its two ends, its kind if it has one, and its title.
Without a title, the `extend` applies to every relationship between the two
ends that has the same kind, or that has no kind if you name none.

**Tags, links and metadata** are added to those already there. Where the
kind sets the same metadata key, the new value replaces the kind's. Where
the element or relationship sets the key itself, that value stays and the
new one is added beside it.

**A description, summary or technology** can be set only when the element
or relationship does not write one itself and no other `extend` has set it.
A value that comes from the kind does not count as written, so an `extend`
can replace it. Setting one that is already written is an error, and the
written value stays. When an `extend` names several relationships and one
of them already has the description or technology, none of them gets it.

**A title cannot be set.** A `title` or `notation` in the braces is an
error. In an `extend` of a relationship, a `title` in the braces also means
that nothing in that `extend` is applied: the title after the target is
what says which relationship you mean. Strings after that title
(`extend a -> b 'title' 'description'`) are an error too: write the
description and technology in the braces.

**A `style` or `icon` is ignored**, without a warning. Write it on the
element itself.

**Order.** An `extend` can be in any file, before or after the element or
relationship it extends. The exception is an element that another `extend`
adds, such as `cache` above: extend that one further down the same file, or
in a file that is read later. Paths are read in the order you give them,
and the files in a directory in the order of their names.

## Named diffs

A `diff` proposes changes to the current model. Give it a name and, optionally,
a title and description. Here the shop would send orders to a queue instead of
calling the email service directly.

```
specification { element service }
model {
  shop = service 'Shop'
  mail = service 'Email'
  shop -> mail 'Sends receipt'
}
views {
  view checkout { include * }
}
diff asyncReceipts 'Queue receipts' {
  description 'Deliver receipts asynchronously.'
  remove { shop -> mail 'Sends receipt' }
  add {
    queue = service 'Queue'
    shop -> queue 'Publishes order'
    queue -> mail 'Delivers order'
  }
}
```

Run `rustc4 serve examples/receipts.c4` and choose **Queue receipts** under
**Proposals**. Open **Changes** to see what differs in the selected view.
Green marks additions, amber marks changes, and faded pink marks removals.
**Hide the marks** shows the proposed design on its own. Choose **Current
design** to return to the base model. You can also
[export the comparison](cli.md#export).

- Blocks with the same name in one project contribute to a single proposal,
  even across files. Each proposal starts from the current model.
- `remove` takes an element and its descendants out of the design, along
  with their relationships. To remove just a relationship, repeat its
  endpoints, direction, kind and written title. A missing title matches
  only a relationship with no title of its own. All exact matches go.
- `add` declares elements and relationships with the [model](#model)
  syntax. Use `extend` to add tags, links, metadata or children to an
  element. Proposal metadata replaces the values of keys it specifies.
  To change a relationship, remove it and add its replacement.
- A `views` block inside a diff can add [dynamic views](#dynamic-views)
  visible only when that proposal is selected. Existing views use their
  normal selection rules, so an added element may appear in only some views.

Previewing leaves the source files and the [review baseline](cli.md#accept)
alone. **Accept** is unavailable during a preview. Each proposal has
[its own review threads](review.md#review-a-proposal).

Use [`rustc4 diff`](cli.md#diff) or your [editor's code actions](editors.md#what-you-get)
to apply or discard all blocks of a proposal together. Applying promotes
the additions and views into ordinary source and removes the declarations
matched by `remove`. Discarding deletes only the proposal.

Two proposals can use the same element. For example, both can add different
outgoing relationships from `shop`. If one removes `shop` and the other uses
it, rustc4 warns about the overlap and blocks applying either one. It also
checks for duplicate additions or removals, duplicate view IDs and conflicting
values for the same metadata key. Edit the proposals or discard one to
resolve an overlap.

## views

A view selects part of the model to draw.

```
views {
  view index {
    title 'Landscape'
    description 'The shop and everything around it'
    link https://example.com/architecture 'Architecture notes'
    include *
  }

  view api of shop.api {
    include *
    exclude shop.api.cache
    autoLayout LeftRight
  }

  view detail extends api {
    include shop.worker
  }
}
```

`view <id> of <element>` is a view of one element. In it, `include *`
selects that element, its children and their neighbours instead of the
top-level elements. The viewer opens such a view when you double-click the
element's box in another view.

A declaration without a body, such as `view overview`, produces no
diagram. A view that extends it also has no diagram. Write
`view overview { include * }` to show the top-level elements.

A view with no `title` takes the title of the element it is `of`. A view
of no element is called by its id, except `index`, which is called
`Landscape` unless it is a deployment view.

`view b extends a` starts from everything view `a` contains, then applies
its own rules. If `b` has no `title` and its `views` block names no
[folder](#folders), it takes the title and folder of `a`.

A view's description can be kept in a file:
`descriptionFile ./views/index.md`. A view's links are shown under its
title in the viewer, and by `rustc4 query`.

### Generated views

Unless a diagram already has the id `index`, rustc4 adds a landscape
as the first unnumbered view. It has the title `Landscape view` and
the rule `include *`. This
also applies when the only other views are dynamic or deployment views.
Write `view index { ... }` to supply your own landscape.

An anonymous view such as `view { include shop }` or
`view of shop { include * }` gets a separate `view_…` id. LikeC4 derives
it from the document URI, the view's position and the element it is of.
rustc4 uses the filename in a virtual URI, so adding unrelated files
keeps view links and comparisons intact. If two files with anonymous
views share a filename, rustc4 includes their distinct directory paths.
LikeC4 tools using different document URIs can produce different ids.
Use explicit ids to keep links and exports stable when renaming files,
introducing duplicate filenames or reordering views.

Set `"implicitViews": true` in the project's JSON configuration to list
views in the `Auto` folder for local elements without their own views,
including leaves. For example, `shop.api` gets `__shop_api` unless that
id is already taken. By default this setting is off. Containers without
a listed view still open in the viewer through an
[unlisted view](cli.md#generated-views).

### Folders

The viewer lists views in folders, as LikeC4 does. To put a view in a
folder, write the folder before the view's name in its `title`, with a `/`
between them: `title 'Cards / Checkout'` is the view `Checkout` in the
folder `Cards`. Each further `/` makes a folder inside the one before it.

A `views` block can name a folder too, as `views 'Payments'` does below.
Every view in the block goes in that folder, and the folders from a view's
title go inside it.

```
views 'Payments' {
  view cards { title 'Cards / Checkout'; include * }  // Payments / Cards
  view refunds { include * }                          // Payments
}
views {
  view io { title 'Read \/ Write'; include * }        // no folder
}
```

A view with no `title` in a `views` block that names a folder is called as
it would be anywhere else, and goes in the block's folder. LikeC4 calls it
by its id there instead.

To write a slash in a name, put a backslash before it:
`title 'Read \/ Write'` is one view called `Read / Write`, in no folder. A
title in three quotes is read as LikeC4 reads it: there `\/` separates
folders as `/` does, and `\\/` is the slash in a name.

In each folder, the viewer lists the folders inside it first, in the order
of their names with numbers counted as numbers (`Area 2` before `Area 10`),
then the views. It opens the folders that hold the view you are looking at.

Use `order` inside a view to set its position within its folder. Lower
numbers come first, starting at zero. Unnumbered views follow numbered
ones. Ties and unnumbered views keep their declaration order. For example,
the viewer lists Checkout, Refunds, then Support in Payments.

```
views 'Payments' {
  view support { title 'Support' include * }
  view refunds { title 'Refunds' order 20 include * }
  view checkout { title 'Checkout' order 10 include * }
}
```

Element, dynamic and deployment views all accept `order`. A view that
extends another has its own position. Give each view a distinct number
to [match LikeC4's order](compatibility.md#view-order-and-generated-ids)
when using `extends`. The viewer still opens `index` by default.

`rustc4 views`, `rustc4 query`, the MCP server and the language server name
a view by its whole path, `Payments / Cards / Checkout`, with a slash in a
name written `\/`.

### include and exclude

`include` and `exclude` each take one or more expressions, separated by
commas.

| Expression | Selects |
| --- | --- |
| `*` | In a view `of` an element: the element, its children and the children's neighbours, or the element's own neighbours if it has no children. Otherwise the top-level elements |
| `a.b` | One element |
| `a.*` | The children of `a` |
| `a.**` | Everything inside `a`, at any depth |
| `a._` | In an element view, include `a` and children connected to the previous selection |
| `element.kind = service`, `element.kind != service` | Every element of a kind, or not of it |
| `element.tag = #legacy`, `element.tag != #legacy` | Every element with a tag, or without it |
| `-> a` | `a` and whatever has a relationship to it |
| `a ->` | `a` and whatever it has a relationship to |
| `-> a ->` | Both |
| `a -> b` | `a` and `b`, if there is a relationship from `a` to `b` |
| `a -[async]-> b` | The same, for relationships of one kind |

You can write `!==` wherever you use `!=`, including in a `where` filter.

In an element view, if `a` has no children, `include a.*` and `include a.**`
both select `a`. This also works with `exclude` and at either end of a
relationship such as `a.* -> b`. The one-way shortcuts `a.* ->` and
`-> a.**` still need children. To follow a leaf's links, write `a ->`
or `-> a`.

If `app.api.write` calls `store`, `include app.** -> store` shows
`app.api.write` and `store`. The view keeps `app.api` when it groups
separate branches or has its own matching relationship. To keep it
in every case, write `include app.api, app.** -> store`.

Including elements also draws their relationships to the other elements
in the view. In a view `of` an element that has children, `include *`
follows the children's relationships to find the neighbours, and leaves out
relationships between one neighbour and another. In a view `of` an element
with no children, the element's parent is drawn around it unless one of its
neighbours is a sibling. A neighbour that only the `*` brought in drops out
when its last relationship is excluded.

A relationship added between collapsed boxes does not automatically move
to a newly visible child. Include the child or its relationship to select
that detail. Use `a.*` for all children, including disconnected ones.

In an empty element view, `include -> desk`, `include desk ->` and
`include -> desk ->` discover neighbours. Once the view contains elements,
the other end must already be visible. Expressions run in order, including
those separated by commas. To bring in new neighbours after selecting
`desk`, write `include * -> desk, desk -> *`.

A relationship expression adds only the matching relationships and their
ends. For example, `include a -[async]-> b` leaves out synchronous calls
and replies. Includes add to earlier selections, so this won't narrow an
earlier `include *`. Use `exclude` to remove a relationship.

A collapsed container can stand in for its children. A wildcard exclusion
like `exclude * where tag is #legacy` filters visible elements. Excluding
by name, tag (`exclude element.tag = #legacy`) or kind
(`exclude element.kind = component`) also removes relationships from
matching children inside collapsed containers.

When a more detailed arrow is visible, the view omits the summary arrow
in the same direction.

### where

`where` filters whatever the expression before it selects.

```
include * where kind is service and tag is not #legacy
include * where metadata.team is 'operations'
include -> parcels where source.tag is #pii
include * -> events where kind is async and source.kind is app
```

Conditions test `kind`, `tag` and `metadata.<key>` with `is` and `is not`,
combined with `and`, `or`, `not` and brackets. After a relationship
expression, `kind`, `tag` and `metadata.<key>` test the relationship
itself. Put `source.` or `target.` in front to test the element at that
end: `source.kind is app`. A metadata list matches when any of its values
does.

As in LikeC4, `not` negates the rest of the condition within the current
parentheses or to the end of the filter. Both `not A and B` and
`not (A) and B` mean `not (A and B)`. Likewise, `not A or B` means
`not (A or B)`. rustc4 warns when `not` extends across `and` or `or`
without explicit grouping. Write `not (A and B)` to confirm that intent.
To negate only the first test, write `(not A) and B` or use `is not`.
These two filters select the same elements.

```
include * where (not kind is app) and tag is #pii
include * where kind is not app and tag is #pii
```

### Overriding in one view

`with` changes how something is drawn in this view only.

```
include shop.api with {
  title 'The API, simplified'
  notes 'This diagram omits the internal queues.'
  color red
}

include shop.api -> shop.worker with {
  color red
  line solid
  title 'everything goes through here'
  description 'The worker processes each order in the background.'
  notes '''**Retry** failed orders from the operations panel.'''
  navigateTo reporting
}
```

Select a box or line to read its `notes` under **Notes** in the viewer.
The notes belong to this view. A view that extends it can replace them or
clear them with `notes ''`. They are separate from the description and
are also available through `rustc4 query` and JSON export.

Select the line to read its `description` in the viewer. Other views keep
the relationship's original description. When a line represents several
relationships, it shows their description if all the descriptions given
agree. You can override it with `with` even when they differ.

By default, relationships in the same direction between two boxes share
one line. To draw each call separately in this view, write

```
include shop.api -> shop.db with { multiple true }
```

Each line keeps its own label, description and links. To split just one
kind of relationship in every view, write `relationship async { multiple true }`
in the specification. Other relationships still share a line. A matching
`with { multiple false }` keeps the relationships together, even when
another rule asks to split them.

For reviews and design comparisons, give each call a distinct title.
A separate line keeps its identity when you reorder calls or filter out
other lines. Its identity comes from the original endpoints, kind and
title. A label set with `with` can change without moving the thread.
Calls with the same endpoints, kind and title are distinguished by
declaration order.

Use `style` to change the look of all elements that match an expression.

```
style shop.*, element.tag = #legacy {
  color muted
  opacity 40%
}
```

### Layout

`autoLayout` sets the direction a view is laid out in, and `rank` says
which boxes share a row.

```
autoLayout LeftRight          // or TopBottom, BottomTop, RightLeft
autoLayout TopBottom 160 24   // then the gap between rows, and between boxes

rank same { customers, parcels }   // on one row
rank min { sender }                // on the first row; max: on the last
rank source { sender, driver }     // on the first row, with nothing else; sink: the last
```

A rank can mix names and selectors. It only affects boxes already in the
view and counts each box once.

```
rank same { shop.*, payments }
rank min { element.kind = actor, element.tag = #external }
```

In an element view, both `shop.*` and `shop.**` in a rank match visible
descendants at any depth. They select nothing if `shop` has no children.
Use `shop._` for the box itself and its immediate children, or `*` for
all visible boxes.

Without an `autoLayout`, a view is laid out top to bottom, and a dynamic
view left to right. A gap of zero keeps the default for that gap. For
example, `autoLayout LeftRight 0 24` keeps the default distance between
columns and places boxes in each column 24 pixels apart.

An optional third distance sets the minimum gap between a top-level
container or group and its neighbors on the same row (or column).
For example, `autoLayout TopBottom 160 24 80` puts rows 160 pixels apart
and leaves 24 pixels between ordinary boxes in a row. Beside a top-level
container it leaves 80 pixels. Spacing inside the container stays the same.

### Manual layouts

Save a view in LikeC4 and keep its `.likec4/<view-id>.likec4.snap` file
with the project. rustc4 reads the saved geometry when it renders the
view. The coordinates take precedence over `autoLayout` and `rank`.
The snapshot belongs to that view alone. A view that extends it can
have its own snapshot.

For example, a view named `orders` with two elements can use this
`.likec4/orders.likec4.snap` file. Both JSON and the JSON5 syntax written
by LikeC4 work.

```json
{
  "id": "orders",
  "nodes": [
    { "id": "shop", "x": 40, "y": 40, "width": 200, "height": 100 },
    { "id": "api", "x": 360, "y": 240, "width": 200, "height": 100 }
  ]
}
```

Use the full ID of each visible node, including groups. rustc4 maps
LikeC4 group IDs such as `@gr1` to [its own IDs](compatibility.md#view-order-and-generated-ids)
such as `@group1`. Coordinates start at the top left. Optional `bounds`
set the canvas and its origin.
The drawing expands to fit labels and routes. Very small boxes can grow
to fit the shape's minimum dimensions.

The current model supplies all text, styles, icons, links and relationships.
For each directed pair of nodes, rustc4 matches saved edges in order. It
uses saved curves, waypoints and label positions where possible, and
routes new or disconnected edges between the saved boxes. Parallel lines
can change places if you reorder the relationships.

A missing file leaves automatic layout in place. A malformed snapshot,
a different view ID or kind, or a changed set of visible nodes produces
a warning and restores automatic layout. Save the layout again after
adding or removing boxes. If an earlier include already selected every
member of a group, rustc4 skips its empty frame and uses the saved
positions of the remaining nodes. Sequence views always use automatic lifelines.
A comparison that adds removed nodes also uses automatic layout.

See [loading manual layouts](cli.md#manual-layouts) for directory settings
and what gets included when sharing a project.

### Line routing

Lines follow smooth curves by default (`spline`). For horizontal and
vertical segments with right-angle turns, set `routing ortho` on a view.
You can also put `ortho` after the direction and any distances in
`autoLayout`.

```
view orders {
  include *
  autoLayout LeftRight 120 60 ortho
}
view detail extends orders {
  routing spline
}
```

Changing the layout direction alone keeps the inherited routing. When a
view sets both `routing` and an `autoLayout` suffix, `routing` takes precedence.

### group

A group draws a titled frame around the elements it includes. It belongs to
the view, not the model.

```
view index {
  group 'Run by others' {
    color muted
    border dashed
    opacity 30%
    size lg
    padding sm
    textSize lg
    multiple true
    include payments, mail
  }
  include *
}
```

`size` scales the space around the members and `padding` adjusts it further.
`textSize` changes the heading. `multiple true` draws a second frame behind
the first. These settings apply to the frame and leave its members' styles
alone.

Groups nest. An element stays in the first group that includes it, and an
element drawn inside its parent stays there. In a deployment view, the
frame is drawn inside the node that its members share.

## Dynamic views

A dynamic view shows steps in order rather than structure.

```
views {
  dynamic view checkout {
    title 'Placing an order'
    customer -> shop.web 'presses Buy'
    shop.web -> shop.api 'places the order' {
      description 'The API recalculates the basket total.'
      notes 'Explain how discounts affect the final price.'
    }
    shop.api -> payments -> bank          // a chain is one step after another
    shop.web <- shop.api 'order number'   // a reply
    parallel {
      shop.api -> shop.db 'saves the order'
      shop.api -> shop.events 'publishes the event'
    }
  }
}
```

By default the steps are drawn as numbered lines on a diagram. Add
`variant sequence` to draw a sequence diagram instead. Explicitly included
containers group their participants across the top. Only elements that
take part in steps get lifelines.

Select a step to read its `description`, `notes` and `metadata`. A step
can replace the description of the relationship it follows. Adding notes
keeps the description. A step can also have its own `navigateTo`.

A step of a kind is
written `a -[async]-> b` or `a .async b`.

Steps can be grouped into blocks. In a sequence diagram each block is drawn
as a frame around its steps. In the default variant the steps are shown in
order without the frame, as LikeC4 does.

| Block | Holds |
| --- | --- |
| `parallel { }` or `par { }` | Steps that happen together |
| `opt 'title' { }` | Optional steps |
| `loop 'title' { }` | Repeated steps |
| `break 'title' { }` | Steps that end the sequence |
| `critical 'title' { }` | Steps that must not be interrupted |
| `alt { when 'x' { } else 'y' { } }` | Alternatives. `if` can be written for `when` |
| `try { } catch 'x' { } finally { }` | An attempt and what follows it |

The title is optional, and blocks nest.

## deployment

A `deployment` block says where the elements run: in nodes, such as an
environment, a region or a cluster, that hold instances of the model's
elements.

```
specification {
  deploymentNode environment
  deploymentNode region
  deploymentNode cluster {
    notation 'Kubernetes cluster'
    technology 'Kubernetes'
  }
}

deployment {
  environment prod 'Production' {
    region eu 'Europe' {
      cluster k8s 'Services' {
        instanceOf shop.api
      }
      primary = instanceOf shop.db 'Primary database'
    }
    region us 'United States' {
      replica = instanceOf shop.db 'Read replica'
    }

    eu.primary -[async]-> us.replica 'replicates to'
  }
}

views {
  deployment view production {
    title 'Production'
    include prod.**
  }
}
```

### Nodes

A node is written like an element, as `environment prod 'Production'` or
`prod = environment 'Production'`. Its kind is declared with
`deploymentNode` in the specification. Nodes nest to any depth, take the
same properties as elements, and can be extended with `extend`.

### instanceOf

`instanceOf` deploys an element into a node. The instance is named after
the element unless you name it (`primary = instanceOf shop.db`).

An instance looks like its element unless it says otherwise. A `title`,
`description`, `technology`, `style` or `icon` on the instance replaces the
element's. Its tags and links are added to the element's. A `metadata` key
that it sets replaces the element's value for that key.

### Deployment relationships

A relationship between two elements in the model is drawn between their
instances. Where an element is deployed more than once, each instance is
joined to the nearest instance of the other element: one in the same node
is preferred over one in another region.

A relationship that exists only in the deployment, such as replication, is
written inside the `deployment` block, between nodes or instances.

A relationship can name a component inside an instance at either end.
For example, if `shop` contains `api` and `db`, a deployment can say

```
deployment {
  cluster prod {
    primary = instanceOf shop
    backup = instanceOf shop
    primary.api -> backup.db 'checks availability'
  }
}
```

The diagram connects `prod.primary` and `prod.backup`. Select the line or
query the view to see the full paths `prod.primary.api` and
`prod.backup.db`. A relationship selector such as
`include prod.primary.api -> prod.backup.db` selects the connections
between those instances, as in LikeC4. A style on an internal component
applies to its instance. To draw a component as its own box, deploy it
with its own `instanceOf`.

### Deployment views

A `deployment view` takes the same `include`, `exclude`, `where`, `style`,
`autoLayout` and `rank` as any view, naming nodes and instances instead of
elements.

- A name may skip levels when that is unambiguous: `eu.primary` for
  `prod.eu.primary`.
- `include prod.*` selects the children of `prod`, and `include prod.**`
  everything inside it. `prod` itself is drawn only where it keeps parts of
  the view apart. A node that would be a single box around the whole view
  is left out: to keep that outer box, write `include prod, prod.**`.
- `includeAncestors true` draws every enclosing node around whatever is
  shown.
- In `rank`, an element's name means every instance of that element. Naming
  an element that is deployed nowhere is a warning. Use `prod.*` for its
  immediate children or `prod.**` for all descendants. Kind and tag
  selectors apply only to element views.
- A deployment view takes no `global style` or `global predicate`, as in
  LikeC4. One written there is ignored, with a warning.

## global

A `global` block gives names to style rules and to groups of `include` and
`exclude` rules, so that any view can use them.

```
global {
  style quiet_legacy element.tag = #legacy {
    color muted
  }
  styleGroup marked {
    style element.tag = #pii { color red }
    style element.tag = #legacy { color muted }
  }
  predicateGroup current {
    include *
    exclude * where tag is #legacy
  }
}

views {
  view index {
    global predicate current
    global style marked
  }
}
```

`global style <name>` applies a named style or style group, and
`global predicate <name>` applies a predicate group. `global predicate`
also works inside a view's `group`.

## Styles

A `style { }` block can be written on an element kind, on an element, or in
a view.

| Property | Values |
| --- | --- |
| `shape` | `rectangle`, `person`, `browser`, `mobile`, `cylinder`, `storage`, `queue`, `component`, `document`, `bucket`, `agent` |
| `color` | `primary`, `secondary`, `muted`, `slate`, `blue`, `indigo`, `sky`, `red`, `gray`, `green`, `amber`, or a color declared in the specification |
| `border` | `solid`, `dashed`, `dotted`, `none` |
| `opacity` | Opacity of a group or expanded container fill, such as `40%` |
| `size`, `padding`, `textSize` | `xsmall`, `small`, `medium`, `large`, `xlarge`, or `xs`, `sm`, `md`, `lg`, `xl` |
| `sizing` | `auto` (default) or `fixed` |
| `multiple true` | Draw the box as a stack, for something that runs as several copies |
| `icon` | A quoted `data:image/…` URL, a local name (`tech:rust` → `./icons/tech/rust.svg`), an [image alias](#image-aliases), an image file beside the source (`./icons/db.svg`, `./logo.png`), or `none` |
| `iconColor` | A theme or custom color for SVG paints that use `currentColor` |
| `iconSize` | As `size` |
| `iconPosition` | `left`, `right`, `top`, `bottom` |

With `sizing auto`, the box can grow to fit its contents. With
`sizing fixed`, boxes of the same `size` and `shape` keep the same dimensions.
For example, `style { size lg; sizing fixed }` gives a row of services equal
space even when their descriptions differ. The icon and text fit inside
the box. A title can take two lines, technology and description one each.
When space is tight, the title stays at least 12 px and the other lines
at least 10 px. Long lines end in an ellipsis. If there is still too little
room, the box omits the description first, then the technology. The full
title stays available in the SVG.
An element or view can set `sizing auto` to override a fixed kind.

`icon` can also be written directly in an element, outside `style`. See
[Icons and description files](cli.md#icons-and-description-files) for how
image files are found and bundled.

For example, `style { icon ./service.svg; iconColor green }` colors the
parts of the SVG drawn with `fill="currentColor"` or `stroke="currentColor"`.
This works with local SVGs and SVG data URLs. Explicit paint colors and
raster images retain their original colors. A view can override the tint
without changing the source image.

## Markdown

A `description`, a `summary` or `notes` written in three quotes is
read as Markdown, as in LikeC4. So is a `descriptionFile` whose name does
not end in `.txt`. A string in ordinary quotes is plain text: asterisks
stay asterisks.

```
search = service 'Search' {
  description '''
    Finds a book by a phrase like "the one with the whale".

    - by **title**, *author* or subject
    - in the [[shelves]] and the [[union|regional catalogue]]

    Who shares what is in [[view:sharing]].
  '''
}
```

The viewer's panel renders headings, lists, block quotes, code, tables,
**strong**, *emphasis*, ~~strikethrough~~, `inline code` and links. Links
to `http`, `https`, `mailto` and relative paths are followed. A link with
any other scheme is shown as its text and goes nowhere.

Two link forms refer to the model:

- `[[shelves]]` links to the element with that full name. It is displayed
  as the element's title, or as the label after a `|`. Clicking it selects
  the element.
- `[[view:sharing]]` links to a view. Clicking it opens the view.

Boxes, tooltips, the line under a view's title and exported images show the
same text with the formatting removed.

Limitations:

- A `[[name]]` that matches nothing is shown as written, without a warning.
- The language server does not complete or follow `[[ ]]` links.
- HTML inside Markdown is shown as text.
- `rustc4 query` and the MCP server return a description as written, not
  rendered.

## Deliberate differences

rustc4 renders offline. For a remote or bundled icon, supply a
[local image](cli.md#icons-and-description-files). See
[LikeC4 compatibility](compatibility.md#deliberate-differences) for the
reasons behind local file access, icon licensing, view order, group IDs
and read-only layouts.

## Not supported yet

rustc4 warns about these inputs and draws the rest of the model.

- Legacy inline layout comments. Save a [manual layout](#manual-layouts)
  in a `.likec4.snap` file.
- Icons in formats other than SVG, PNG, JPEG, GIF or WebP.
- `descriptionFile` paths with extensions other than `.md`, `.markdown`,
  `.mdx` or `.txt`.

Check the [limits on exclusion patterns](#project-files) before you
publish. A warning about a skipped pattern means the files it would
have excluded may still be in the bundle or site.
