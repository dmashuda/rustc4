# LikeC4 compatibility

rustc4 reads models written in the LikeC4 language, so you can try it on a model you already have. Run `rustc4 check` to catch unsupported features. Some differences produce no warning, so compare your diagrams before migrating.

Automatic spacing and line routing can differ from LikeC4's. It is an early project, independent of LikeC4: the language, CLI and JSON format can change between releases.

## Try an existing model

1. [Install rustc4](install.md).

2. From your repository, check the model. Replace `architecture` with the directory containing one model.

   ```bash
   rustc4 check architecture
   ```

   Read the warnings even when the last line starts with `ok:`. Each one names a LikeC4 feature that rustc4 skipped.

   ```text
   architecture/model.c4:20:3: warning: Legacy inline layout ignored. Save the view as a .likec4.snap file.
   ok: 3 elements, 1 relationship, 2 views
   ```

3. Start the viewer and open [http://127.0.0.1:8080](http://127.0.0.1:8080).

   ```bash
   rustc4 serve architecture
   ```

   Open the same views in LikeC4 and compare the relationships, labels, icons and layout.

## Common differences

Keep the original model in version control as you make adjustments.

- **A view you arranged by hand looks different.** Keep the [manual layout](language.md#manual-layouts) in `.likec4/<view-id>.likec4.snap` or set `manualLayouts.outDir`. If the visible nodes have changed, save the layout again. Sequence views always use automatic layout.
- **A box is missing its icon.** rustc4 does not include LikeC4's icon packs. For `tech:rust`, save an SVG you are allowed to use as `icons/tech/rust.svg` beside the file that names it. See [local icons](cli.md#icons-and-description-files).
- **An icon keeps its original colors.** `iconColor` tints SVG parts painted with `currentColor`. Fixed SVG colors and raster images stay unchanged.

See the [full list of unsupported features](language.md#not-supported-yet).
