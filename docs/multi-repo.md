# One model from many repositories

To see how systems kept in separate repositories depend on each other,
check the repositories out side by side and pass every model directory to
one command. rustc4 reads them as a single model, so a relationship written
in one repository can point at an element defined in another.

Before you combine repositories:

- Only pass directories whose contents you trust the combined model to
  read. A model file can use an image, Markdown or text file from any
  directory you pass, not only its own, as an icon or a description. That
  file then shows in the diagrams and is copied into every bundle and site
  you build. Pass the directory that holds each model, not the whole
  checkout.
- Element names and view ids are shared by all the repositories. Two
  repositories cannot define the same element or write a view with the
  same id.
- A model that names an element from another repository passes
  `rustc4 check` only when both repositories are read.

## Combine two repositories

Two repositories are checked out under `repos/`, each with its model in
`architecture/`. `repos/ledger/architecture/ledger.c4` describes the
ledger:

```
specification {
  element system
  element service
}

model {
  ledger = system 'Ledger' {
    api = service 'Ledger API'
  }
}
```

`repos/payments/architecture/payments.c4` describes payments, and says
that it uses the ledger:

```
specification {
  element system
  element service
}

model {
  payments = system 'Payments' {
    api = service 'Payments API'
  }

  payments.api -> ledger.api 'records payments in'
}
```

From the directory above `repos`, check the two together:

```bash
rustc4 check repos/*/architecture
# ok: 4 elements, 1 relationship, 1 view
```

Then run `rustc4 serve repos/*/architecture` and open
[http://127.0.0.1:8080](http://127.0.0.1:8080). Neither file writes a
view, so rustc4 draws one itself: **Landscape** shows Payments and Ledger,
joined by a line labelled "records payments in".

Every command takes several paths this way, written out one by one or as a
pattern your shell expands. [Paths](cli.md#paths) lists what rustc4 reads
from each one.

## Refer to an element in another repository

Write its name. `payments.api -> ledger.api` in the payments repository
means the `ledger.api` that the ledger repository defines. You do not
import it. An `import { ledger } from 'ledger'` line kept from a LikeC4
project is checked and otherwise ignored: see [Files](language.md#files).

The name is found only when the other repository is read too:

```bash
rustc4 check repos/payments/architecture
```

```
repos/payments/architecture/payments.c4:11:19: error: There is no element 'ledger.api'. Did you mean payments.api?
```

A CI job that checks the payments repository therefore needs a checkout of
the ledger repository as well. So does an editor: open the directory that
holds the checkouts, or pass every model directory to
[`rustc4 lsp`](editors.md).

## Add to an element another repository defines

If two repositories define `ledger`, rustc4 keeps the definition it reads
first and reports the other one: `There is already an element 'ledger'.`
The message gives the file and line of the second definition. To find the
first, [look the element up](#find-where-an-element-is-defined).

To add children, tags, links or metadata to an element that another
repository owns, use `extend`. In `payments.c4`:

```
model {
  extend ledger {
    audit = service 'Audit trail'
  }
}
```

The ledger now contains `ledger.audit`. The
[`extend` reference](language.md#extend) lists what else it can add.

## Repeat the specification in each repository

Each repository can keep the `specification` that its own files use, as
both files above do. Specifying the same kind in several repositories is
fine when they all say the same about it. If two differ, for example
because one adds a `style`, you get an error:
`The element kind 'service' is specified twice, and differently.`

## Write `index` in one repository

`index` is the landscape, so only one repository should write it. A view
whose id is already taken is left out, with the error
`There is already a view 'index'.`

## Find where an element is defined

Ask for the element by name:

```bash
rustc4 query repos/*/architecture -- element ledger.api
```

```
ledger.api (Ledger API, service)
Written in: repos/ledger/architecture/ledger.c4:8
Inside: ledger (Ledger, system)

Used by:
- payments.api (Payments API, service): records payments in
```

`Written in` is the file and line of the definition, and so the repository
that owns the element. To ask about a box you see in the viewer, click it:
the panel shows its full name under the title. The `element` tool of the
[MCP server](mcp.md) gives the same answer.

## Share icons and descriptions between repositories

Keep the shared files in a directory of their own, here `shared/` beside
`repos/`, and pass it as one more path. If an element in `ledger.c4` has
`icon ../../../shared/db.svg`, run:

```bash
rustc4 check repos/*/architecture shared
```

Without `shared`, the icon is an error:
`There is no file 'shared/db.svg' for this icon: check the path and the model roots.`
Add `shared` to every command that reads the model, `bundle` included.
[Paths](cli.md#paths) says which files a model can reach.

## Publish the combined model

Anyone who can open the site can read the source of every model in it,
with its descriptions and icons: they are all in the site's `model.json`.
Publish it only where every repository's model may be read.

```bash
rustc4 build repos/*/architecture -o site
# site: 6 files, 1 view
```

The [`build` reference](cli.md#build) says how to host the result. To
publish from CI, start from the
[GitHub Pages workflow](../apps/website/content/docs/publish.md), which
checks and builds one repository: check out every repository in the job and
pass all the model directories to `check` and `build`.

To build where the checkouts are not at hand, gather the model into a
[bundle](cli.md#bundle) first and build from that. A bundle is one file
that holds every source with its icons and description files, so whoever
has it can read them all.

```bash
rustc4 bundle repos/*/architecture -o org.json
rustc4 build org.json -o site
```

An editor cannot use a bundle: give the [language server](editors.md) the
source directories.

## Keep a large landscape readable

A landscape with a box for every system is hard to follow once there are
dozens of them. Group the systems, so that the landscape shows a few
groups and each group opens onto the systems inside it.

Define each group once, in the repository that should own it:

```
specification {
  element domain
}

model {
  finance = domain 'Finance'
}
```

Then, in every repository, move the system into an `extend` of its group:

```
model {
  extend finance {
    ledger = system 'Ledger' {
      api = service 'Ledger API'
    }
  }
}
```

The ledger's full name becomes `finance.ledger`, and **Landscape** shows
one box, Finance. Double-click it to see the systems inside. Any element
with children opens this way, whether or not a view of it was written.
Click a box to fade everything that is not connected to it.
[The viewer](cli.md#the-viewer) describes the rest.
