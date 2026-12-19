# The language

rustc4 reads the [LikeC4](https://likec4.dev) language. This page lists
what is supported, with a short example of each part, and what is
[not supported yet](#not-supported-yet). If you are new to the language,
LikeC4's own documentation is the best introduction, and most of what it
says applies here.

The models in [`examples/`](../examples) use nearly everything on this
page.

- [Files](#files)
- [specification](#specification): the kinds of element and relationship
- [model](#model): elements and relationships
- [views](#views): what to draw
- [Dynamic views](#dynamic-views): steps in order, or a sequence diagram
- [deployment](#deployment): where things run
- [global](#global): named rules that views share
- [Styles](#styles)
- [Markdown](#markdown)
- [Not supported yet](#not-supported-yet)

## Files

A model is any number of `.c4` or `.likec4` files, read together. A file
holds top-level blocks (`specification`, `model`, `deployment`, `views`,
`global`), in any order and as many of each as you like.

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

`import { a } from 'project'` is accepted and checked, but does nothing:
names are already global across every file.

## specification

The specification declares the vocabulary of the model.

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
}
```

| Statement | Meaning |
| --- | --- |
| `element <kind> { }` | A kind of element. Its `style`, `technology`, tags, links, `metadata` and `notation` apply to every element of the kind. Its `title`, `description` (or `descriptionFile`) and `summary` say what the kind is, and are not given to its elements |
| `relationship <kind> { }` | A kind of relationship. Its `line`, `color`, `head`, `tail`, tags, links, `metadata`, `notation`, `title`, `description` (or `descriptionFile`) and `technology` apply to every relationship of the kind |
| `deploymentNode <kind> { }` | A kind of [deployment](#deployment) node, with the same properties as an element kind |
| `tag <name>` | A tag, written `#name` where it is used. `tag <name> { color red }` gives it a color (a theme color, one declared here, or `#hex`), which the viewer's panel shows it in |
| `color <name> <value>` | A custom color, as `#hex` or `rgb(r, g, b)`, usable wherever a theme color is |

What an element or relationship says itself is said instead of what its
kind gives it. Tags and links are both, the kind's first. Metadata is both too,
except that a key the element gives replaces the kind's.

A kind's `notation` is the text its entry gets in the
[legend](cli.md#legends). A view can override it for the elements it names:
`style a { notation '…' }` or `include a with { notation '…' }`.

## model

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

An element is `name = kind`, optionally followed by up to three strings:
its title, description and technology. A fourth string, tags in
Structurizr's way, is read and ignored, as LikeC4 does. Elements nest to any depth, and an
element is referred to by its full name, `shop.api`.

Inside the braces:

| Property | Meaning |
| --- | --- |
| `title`, `description`, `technology` | The same as the three strings |
| `summary` | The text shown in the box, when it should differ from the description. The viewer's panel still shows the description |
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
| `color` | A theme color or one declared in the specification |
| `head`, `tail` | `normal`, `open`, `vee`, `crow`, `diamond`, `dot`, the hollow `onormal`, `odiamond` and `odot`, or `none` |
| `descriptionFile ./docs/calls.md` | Read the description from a file, as for an element |
| `#tag`, `link`, `metadata` | As for an element |
| `navigateTo <view>` | A view that shows more about this relationship. Double-clicking the line opens it, in every view where the line is drawn |

### extend

`extend` adds to something defined elsewhere, usually in another file or
repository.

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

An `extend` can be in any file, before or after what it extends, if that
is written out as an element; one added inside another `extend` can be
extended only after it. An
element can be given more children, tags, metadata and links; a key of
metadata it gives replaces its kind's. A
relationship, identified by its ends, kind and title, can be given more
tags, metadata and links.

An `extend` can also give a `description`, `summary` or `technology` (a
relationship: a `description` or `technology`) to something that does not
say one itself; what its kind gives it does not count. Giving one it says,
or one another extend gave, is an error, and so is a `title`: an extend
never changes what a thing is called: an extend of a relationship with a
`title` in its body changes nothing. A description can also come from a
`descriptionFile`. An extend that names several relationships changes none
of them if any says the word already. Strings after the title
(`extend a -> b 'title' 'description'`) are an error: write them in the
braces.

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

`view <id> of <element>` scopes the view to an element. `view b extends a`
starts from everything view `a` contains; with no title of its own, and in
no folder of its own, it is called what `a` is, in `a`'s folder. A view's description can be kept
in a file: `descriptionFile ./views/index.md`. A view's links are shown
under its title in the viewer, and by `rustc4 query`.

### Folders

The viewer lists views in folders, as LikeC4 does. A view's title is a
path: its last part is what the view is called, and the parts before it
are folders, the outermost first. A `views` block can name a folder for
every view in it, outside any its titles name.

```
views 'Payments' {
  view cards { title 'Cards / Checkout'; include * }  // Payments / Cards
  view refunds { include * }                          // Payments
}
views {
  view io { title 'Read \/ Write'; include * }        // no folder
}
```

A view with no title is named as it is anywhere else, in its block's
folder: after the element it is of, or `Landscape` for `index`. LikeC4 names
it by its id there instead.

`\/` in a title is a slash in a name, not between folders; in a title in
three quotes, as in LikeC4, it is a slash between folders, and `\\/` one in
a name. In each folder, its folders come first, in the order of their names
(`Area 2` before `Area 10`), then its views, in the order they are written.
A folder opens when the view showing is in it. `rustc4 views`,
`rustc4 query`, the MCP server and the language server name a view by its
whole path: `Payments / Cards / Checkout`.

Any element with children that has no written view gets a generated one,
so the viewer can open it. Its id is the element's name with `_` in place
of `.`.

### include and exclude

Each takes one or more expressions separated by commas.

| Expression | Selects |
| --- | --- |
| `*` | In a view `of` an element: the element, its children and their neighbours. Otherwise the top-level elements |
| `a.b` | One element |
| `a.*` | The children of `a` |
| `a.**` | Everything inside `a`, at any depth |
| `a._` | In an element view, include `a` and children connected to the previous selection |
| `element.kind = service`, `element.kind != service` | Every element of a kind, or not of it |
| `element.tag = #legacy`, `element.tag != #legacy` | Every element with a tag, or without it |
| `-> a` | `a` and whatever has a relationship to it |
| `a ->` | `a` and whatever it has a relationship to |
| `-> a ->` | Both |
| `a -> b` | `a` and `b`, if there is a relationship from one to the other |
| `a -[async]-> b` | The same, for relationships of one kind |

Including elements also draws their relationships to the other elements
in the view. In a view `of` a container, `include *` follows its children's
relationships. It leaves out links between external neighbours. A leaf without
links to siblings keeps its parent for context. A neighbour brought in only
by the wildcard drops out when its last relationship is excluded.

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
expression, `kind` and `tag` are the relationship's own, and `source.` or
`target.` tests one of its ends. A metadata list matches when any of its
values does.

### Overriding in one view

`with` changes how something is drawn in this view only.

```
include shop.api with {
  title 'The API, simplified'
  color red
}

include shop.api -> shop.worker with {
  color red
  line solid
  title 'everything goes through here'
  navigateTo reporting
}
```

A `style` rule does the same for every element that matches an expression:

```
style shop.*, element.tag = #legacy {
  color muted
  opacity 40%
}
```

### Layout

```
autoLayout LeftRight          // or TopBottom, BottomTop, RightLeft
autoLayout TopBottom 160 24   // then the gap between rows, and between boxes

rank same { customers, parcels }   // on one row
rank min { sender }                // on the first row; max: on the last
rank source { sender, driver }     // on the first row, with nothing else; sink: the last
```

Without an `autoLayout`, a view is laid out top to bottom, and a dynamic
view left to right.

### group

A group draws a titled frame around the elements it includes. It belongs to
the view, not the model.

```
view index {
  group 'Run by others' {
    color muted
    border dashed
    opacity 30%
    include payments, mail
  }
  include *
}
```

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
      notes 'The basket is priced again here.'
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

A step can have `notes`, `metadata` (shown in the viewer's panel when the
step is selected) and its own `navigateTo`. A step of a kind is
written `a -[async]-> b` or `a .async b`.

Steps can be grouped into blocks. In a sequence diagram each block is drawn
as a frame around its steps. In the default variant the steps are shown in
order without the frame, as LikeC4 does.

| Block | |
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

The deployment model describes where the elements run. It is a second tree
beside the elements.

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

**Nodes** are written like elements (`environment prod 'Production'` or
`prod = environment 'Production'`), nest to any depth, take the same
properties, and can be extended with `extend`.

**`instanceOf`** deploys an element into a node. The instance is named
after the element unless you name it (`primary = instanceOf shop.db`). It
looks like the element except where it says otherwise: `title`,
`description`, `technology`, `style` and `icon` replace the element's, its
tags and links are added to the element's, and a key of `metadata` it
gives replaces the element's.

**Relationships** come from two places. A relationship in the model between
two elements is drawn between their instances, each joined to the nearest
instance of the other: one in the same node is preferred over one in
another region. Relationships that exist only in the deployment, such as
replication, are written between nodes and instances inside the
`deployment` block.

**A `deployment view`** takes the same `include`, `exclude`, `where`,
`style`, `autoLayout` and `rank` as any view, naming nodes and instances.

- A name may skip levels when that is unambiguous: `eu.primary` for
  `prod.eu.primary`.
- `include prod.*` selects children and `include prod.**` selects all
  descendants. Containers can separate branches, but a single implicit
  container around the entire view is omitted. To keep that outer box,
  write `include prod, prod.**`.
- `includeAncestors true` draws every enclosing node around whatever is
  shown.
- An element named in `rank` means each of its instances; one deployed
  nowhere is a warning.
- As in LikeC4, a deployment view takes no `global` style or predicate.

## global

Rules with a name, for any view to use.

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
| `opacity` | A percentage, such as `40%` |
| `size`, `padding`, `textSize` | `xsmall`, `small`, `medium`, `large`, `xlarge`, or `xs`, `sm`, `md`, `lg`, `xl` |
| `multiple true` | Draw the box as a stack, for something that runs as several copies |
| `icon` | A quoted `data:image/…` URL, a local name (`tech:rust` → `./icons/tech/rust.svg`), an image file beside the source (`./icons/db.svg`, `./logo.png`), or `none` |
| `iconSize` | As `size` |
| `iconPosition` | `left`, `right`, `top`, `bottom` |

`icon` can also be written directly in an element, outside `style`. See
[Icons and description files](cli.md#icons-and-description-files) for how
image files are found and bundled.

## Markdown

A `description`, a `summary` or a step's `notes` written in three quotes is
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

## Not supported yet

These LikeC4 features have limited support in rustc4. The renderer
warns and continues with the rest of the model.

Views:

- manual layout, and `ortho` line routing (lines are drawn as curves)
- a third distance in `autoLayout`, between a box and what is around it
- `notes` on a box or a line in `with { }` (a step's notes are shown)
- `order` (views are listed in the order they are written)
- `multiple`, `size`, `padding` and `textSize` on a `group`

Styles:

- colors with transparency (drawn solid)
- `sizing fixed` (a box grows to fit its text)
- `iconColor`
- HTTP and HTTPS icons. Save the image locally or use a
  [data URL](cli.md#icons-and-description-files). Ordinary links still
  open when clicked.
- Automatic access to LikeC4's icon packs and `@/` image aliases

Model:

- `diff` blocks
- `multiple` on a relationship (relationships between the same two boxes
  are drawn as one line)

Deployment:

- naming something inside an instance: `vm.db.log` is read as the instance
  `vm.db`
