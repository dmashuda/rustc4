# Spike: a model beside what the traces saw

Not part of the product, and in no release. It answers one question before
anything is designed: if the calls a tracing backend counted between
services were held against a model, where should what they say be shown?

Nothing in the core is changed. `//cli/spike:ground` reads a model and a
list of calls and says what differs, as `rustc4 check` might: the file and
line each finding is about, and what to do.

```bash
bazel run //cli/spike:ground -- examples/shop.c4 cli/spike/shop/bindings.c4 \
    --traces cli/spike/shop/traces.json -o /dev/null
```

An element says which service it is with `metadata { otel '<service.name>' }`.
The calls are made up for the example, in the shape Jaeger's
`/api/dependencies` answers: `parent`, `child`, `callCount`.

There are two takes on showing it.

## 1. On the lines (`shop/`)

`-o <file>` writes a `.c4` file to read with the model. It tags each
relationship with what the traces say of it, adds a relationship for each
call the model lacks and an element for each service nothing claims, and
beside each view writes one that draws the lines by their tags.

```bash
bazel run //cli -- serve examples/shop.c4 cli/spike/shop
```

Open a view whose title ends "against the traces".

| Line | Means |
| --- | --- |
| Green, solid | In the model, and in the traces |
| Amber, dotted | In the model; the traces know both ends and saw no call |
| Gray, dashed | In the model; the traces cannot tell |
| Red, solid | In the traces, not in the model |

The drawing changes with each week's traces, and a line now says two
things: what the design is, and what was measured.

## 2. Beside the diagram (`review/`)

Nothing is drawn that is not in the model. What the traces say becomes a
change to the model, proposed and reviewed like any other:

- `review/rustc4-baseline.json` is the model as it was accepted;
- `review/shop.c4` is that model changed as the findings ask: a service
  added, a line added, a line moved;
- `review/rustc4-review.json` holds a thread on each, started through
  `rustc4 mcp`, saying what the traces counted and asking what they
  cannot know.

```bash
bazel run //cli -- serve cli/spike/review --review
```

The marks are the ones a review already has (added, changed, removed), and
they go when the design is accepted. The numbers are in the threads, not on
the lines. Asked again, the traces have nothing left to say of it:

```bash
bazel run //cli/spike:ground -- cli/spike/review/shop.c4 cli/spike/review/shop.otel.c4 \
    --traces cli/spike/review/traces.json -o /dev/null
```

## How it is worked out

`src/witness.rs`. The traces know an element that names a service, what is
inside it and what is around it. A call from one service to another is the
model's if a relationship joins their elements at any level, or if a few in
a row do through things the traces cannot see: a queue, where the backend
draws the producer calling the consumer.
