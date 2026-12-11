# Spike: a model beside what the traces saw

Not part of the product, and in no release. It answers one question before
anything is designed: if the calls a tracing backend counted between
services were held against a model, what would the diagrams look like?

Nothing in the core is changed. `//cli/spike:ground` reads a model and a
list of calls, and writes a `.c4` file to be read with the model.

```bash
bazel run //cli/spike:ground -- examples/shop.c4 cli/spike/shop/bindings.c4 \
    --traces cli/spike/shop/traces.json -o cli/spike/shop/observed.c4

bazel run //cli -- serve examples/shop.c4 cli/spike/shop
```

Open a view whose title ends "against the traces".

| In `shop/` | |
| --- | --- |
| `bindings.c4` | Which service each element is: `metadata { otel '<service.name>' }` |
| `traces.json` | The calls, made up for the example, in the shape Jaeger's `/api/dependencies` answers: `parent`, `child`, `callCount` |
| `observed.c4` | What the command writes. Not edited by hand |

## Reading the picture

| Line | Means |
| --- | --- |
| Green, solid | In the model, and in the traces |
| Amber, dotted | In the model; the traces know both ends and saw no call |
| Gray, dashed | In the model; the traces cannot tell (an end reports no spans, or both ends are inside one service) |
| Red, solid | In the traces, not in the model |

A red dashed box is a service in the traces that no element says it is.

The command also prints each finding as `rustc4 check` might: the file and
line it is about, and what to do.

## How it is worked out

`src/witness.rs`. The traces know an element that names a service, what is
inside it and what is around it. A call from one service to another is the
model's if a relationship joins their elements at any level, or if a few in
a row do through things the traces cannot see: a queue, where the backend
draws the producer calling the consumer.
