# LikeC4 compatibility

Run `rustc4 check` on your model, then compare the views you use most.
View order, generated IDs and automatic layout can differ without a warning.

If you use v0.11.0, [build from source](install.md#build-from-source)
for project imports, `exclude`, `include.paths`, named diffs and saved
layouts. These features came after that release.

## Try an existing model

1. Replace `architecture` with your model directory and run these commands.

   ```bash
   rustc4 check architecture
   rustc4 views architecture
   ```

2. Look for `ok:` and the model counts, then check the list of view IDs
   and titles. Read any warnings even if the check passes. For example,
   a missing named icon leaves the box in place without its image.

3. Run `rustc4 serve architecture` and open [the viewer](http://127.0.0.1:8080).
   Open the same view in LikeC4 and compare the boxes, relationships,
   labels and icons.

If the model imports another [project](language.md#projects-and-imports),
pass both directories. For example, `rustc4 check shop payments` checks
both projects. Use `rustc4 serve shop payments --project shop` to preview
the shop.

## Deliberate differences

### Local files and network access

rustc4 renders offline so a model from another repository cannot make
requests from your machine or CI runner. Save remote images locally and
write `icon ./icons/db.svg`. Links still open when you click them.

You choose which [directories](cli.md#paths) the model can read.
An `include.paths` entry cannot grant access outside those directories.
If `shop/.likec4rc` includes `../shared`, run `rustc4 check shop shared`.

Use a JSON configuration such as `.likec4rc`. rustc4 skips JavaScript
and TypeScript configurations to avoid running code from the project.

### Missing icons and unchanged colors

rustc4 leaves out icon packs to keep the binary small. Each collection
can have its own redistribution and attribution requirements, separate
from rustc4's MIT license. Supply only icons you have permission to share.

For `icon tech:rust`, save `icons/tech/rust.svg` beside the file that uses
it. A [`likec4lib` declaration](language.md#icon-declarations) gives the
editor names to suggest. You still supply the SVG. For `iconColor`, use
an SVG painted with `currentColor`. Fixed colors and raster images keep
their original colors.

### View order and generated IDs

- **View order.** Give each view in a folder a distinct [`order`](language.md#folders)
  to get the same order in both tools. With equal or missing numbers,
  LikeC4 1.62.0 can reorder views that use `extends`. rustc4 keeps
  declaration order so adding `extends` keeps the view in place.
- **Group IDs.** rustc4 keeps IDs such as `@group1` to preserve existing
  review references and links from tools that read diagram JSON. The
  [snapshot reader](language.md#manual-layouts) maps LikeC4's `@gr1` to
  `@group1` automatically.
- **Anonymous views.** A [generated ID](language.md#generated-views)
  depends on the document URI, which can differ between tools. Give the
  view a name to keep links and export filenames stable.

### Layout and editing

Expect differences in spacing and line routes. rustc4 uses its own layout
engine so the CLI and browser can draw the same diagram without a separate
Graphviz installation.

The viewer treats [saved layouts](cli.md#manual-layouts) as read-only.
You can pan, zoom and review a diagram without rewriting its snapshot.
To move boxes permanently, edit the snapshot or save it from LikeC4.

## Common differences

- **A view lost its saved positions.** Save the view in LikeC4 and keep
  `.likec4/<view-id>.likec4.snap` with the project. rustc4 ignores old
  inline layout comments. If you add or remove boxes, save the layout
  again. A stale snapshot triggers a warning and automatic layout.
  Sequence views always use automatic lifelines.
- **An image or description is missing.** Check the [supported file formats](cli.md#icons-and-description-files)
  and the [language limits](language.md#not-supported-yet).

## Before you publish

Inspect the site's `model.json`. Anyone with access can read sources
from every supplied project, even when you select one with `--project`.
Check [exclusion warnings](language.md#project-files). A skipped pattern
can leave draft files in the site. To share only the drawing, [export
SVG or PNG](cli.md#export) and inspect the result.
