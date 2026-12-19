# One model from many repositories

In an organisation with many teams, the description of each system belongs
in that system's repository, next to the code, where the people who change
the system will also change the model. rustc4 is built for that
arrangement. Pass several paths to read their model files together.
See [input paths](cli.md#paths) for how directory scans work.

With the repositories checked out side by side:

```bash
rustc4 check  repos/*/architecture              # check the combined model
rustc4 bundle repos/*/architecture -o org.json  # gather it into one file
rustc4 build  org.json -o site                  # build one site for all of it
```

If a source refers to an icon or description in a shared directory,
include that directory too, for example `rustc4 check app/architecture shared`.
Only pass roots whose contents you trust the combined model to read.

A bundle holds all the sources, with their icons and description files, in
a single JSON file. You can build the site from that file alone. Use
the source directories for the [language server](editors.md). A typical
scheduled job checks out each model, bundles the sources and publishes
the site. Anyone who can download `model.json` can read the combined
source, including descriptions and icons.

## How the pieces fit together

**Element names are global.** `payments.api -> ledger.api` written in the
payments repository refers to the `ledger.api` defined in the ledger
repository. Nothing needs to be imported. An `import { a } from 'project'`
statement is accepted and checked, for compatibility with LikeC4, but has
no effect.

**One repository defines an element. Others extend it.** Two repositories
that define the same element get an error that names both files. To add
children, tags, links or metadata to an element that another repository
owns, use `extend`:

```
model {
  extend ledger {
    audit = service 'Audit trail'
  }
}
```

**Specifications can repeat.** Each repository can carry the
`specification` that its own files are checked against. Defining the same
kind identically in two places is fine. Two definitions that disagree are
an error.

**View ids are global too.** Only one repository should define `index`.

**Every element knows where it was defined.** The file and line are shown
in the viewer's panel and in the answers of `rustc4 query` and the MCP
server, so there is always a way back from a box to the repository that
owns it.

## Keeping a large model readable

Any element with children can be opened in the viewer, whether or not
someone wrote a view of it. The landscape shows the top level, clicking
into a system shows its services, and clicking into a service shows its
components. Selecting a box fades everything that is not connected to it.

Layout speed is not the limit: a hundred services side by side at the top
level are laid out in milliseconds. Readability is. No drawing of a hundred
boxes and the lines between them is easy to follow. Group the services
instead:

```
model {
  payments = domain 'Payments' {
    ledger = service 'Ledger'
    cards = service 'Cards'
  }
}
```

The landscape then shows a dozen domains, and each domain's services are
one click away.
