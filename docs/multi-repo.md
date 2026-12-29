# One model from many repositories

To see how systems kept in separate repositories depend on each other,
check the repositories out side by side and pass every model directory to
one command. The examples here use files without project configurations.
They share one model. To keep separate specifications and views, use
[projects and imports](language.md#projects-and-imports). With several
configured projects, `check` covers them all. Give `--project <name>`
to `build` or `export` and run it once per project, with a separate
output directory for each.

Pass the directory that holds each model, not the whole checkout. A model
can use any image or text file under a directory you pass as an icon or a
description, and that file is copied into every bundle and site you build.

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
[http://127.0.0.1:8080](http://127.0.0.1:8080). **Landscape** shows
Payments and Ledger, joined by a line labelled "records payments in".

Every command takes several paths this way. [Paths](cli.md#paths) lists
what rustc4 reads from each one.

## Refer to an element in another repository

Write its name. `payments.api -> ledger.api` in the payments repository
means the `ledger.api` that the ledger repository defines. You do not
import it.

The name is found only when both repositories are read. A CI job or an
[editor](editors.md) that checks the payments repository alone reports:

```
repos/payments/architecture/payments.c4:11:19: error: There is no element 'ledger.api'. Did you mean payments.api?
```

## Add to an element another repository defines

Define each element in one repository. A second definition is an error,
`There is already an element 'ledger'.` To add children, tags, links or
metadata to an element that another repository owns, use
[`extend`](language.md#extend). In `payments.c4`:

```
model {
  extend ledger {
    audit = service 'Audit trail'
  }
}
```

View ids are shared in the same way, so write `index` in one repository
only. Each repository can repeat the `specification` its files use, as
both files above do, as long as every copy says the same about a kind.

Keep the default `title`, `summary` and `description` for each element or
deployment node kind in sync, including text read from `descriptionFile`.
Earlier versions ignored differences in these defaults. If `rustc4 check`
reports that a kind is specified twice and differently, give it the same
defaults in each repository. Put text that varies on the individual
elements or nodes.

## Find where an element is defined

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
that owns the element.

## Share icons and descriptions between repositories

Keep the shared files in a directory of their own, here `shared/` beside
`repos/`, and pass it as one more path to every command:

```bash
rustc4 check repos/*/architecture shared
```

## Publish the combined model

Anyone who can open the site can read the source of every model in it,
with its descriptions and icons. Publish it only where every repository's
model may be read.

```bash
rustc4 build repos/*/architecture -o site
```

The [`build` reference](cli.md#build) says how to host the result, and the
[GitHub Pages workflow](../apps/website/content/docs/publish.md) shows a
CI job for one repository.

To build where the checkouts are not at hand, gather the model into a
[bundle](cli.md#bundle) first. Whoever has that file can read every source
in it.

```bash
rustc4 bundle repos/*/architecture -o org.json
rustc4 build org.json -o site
```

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

**Landscape** now shows one box, Finance. Double-click it to see the
systems inside.
