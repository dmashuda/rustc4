# LikeC4 compatibility

rustc4 reads models written in the LikeC4 language, so you can try it on a model you already have. Run `rustc4 check` on it to find out what will differ. rustc4 warns about the LikeC4 features it [does not support yet](language.md#not-supported-yet) and still draws the rest of the model.

Expect the diagrams to look different. rustc4 lays out every view itself, so spacing and line routing differ from LikeC4's. rustc4 is also an early project, independent of LikeC4. The language, CLI and JSON format can change between releases.

## Try an existing model

1. [Install rustc4](install.md).

2. From your repository, check the model. Replace `architecture` with the directory containing one model.

   ```bash
   rustc4 check architecture
   ```

   Warnings come first, each with the file, line and column it is about. The last line starts with `ok:` when rustc4 could read the whole model.

   ```text
   architecture/model.c4:4:3: warning: A see-through color ('rgba(120,113,108,50%)') is not supported yet; it is drawn solid.
   architecture/model.c4:10:7: warning: No local SVG for 'tech:rust'. Supply './icons/tech/rust.svg' beside this source.
   architecture/model.c4:20:3: warning: Manual layout is not supported yet; this view is laid out automatically.
   ok: 3 elements, 1 relationship, 2 views
   ```

   Read the warnings even when the last line starts with `ok:`. They are where rustc4 says which LikeC4 features it skipped. If the last line counts errors instead, such as `2 errors`, each `error:` line marks something rustc4 could not read and left out. The rest is still drawn.

3. Start the viewer.

   ```bash
   rustc4 serve architecture
   ```

   Open [the local viewer](http://127.0.0.1:8080). Your views are listed on the left. Open the same views in LikeC4 and compare the relationships, labels, icons and layout. Stop the server with Ctrl+C.

## Common differences

Keep the original model in version control as you make adjustments.

- **A view you arranged by hand is laid out automatically.** rustc4 ignores manual positions. Check crowded views, and adjust their direction and spacing with `autoLayout`. `check` warns `Manual layout is not supported yet` when the layout is in a `@likec4-generated` comment in the model file. A layout saved in a `.likec4.snap` file is ignored without a warning.
- **A box is missing its icon.** rustc4 does not include LikeC4's icon packs, so `check` warns `No local SVG for 'tech:rust'`. Keep the name and save an SVG you are allowed to use as `icons/tech/rust.svg`, in the same directory as the file that declares the icon. See [local icons](cli.md#icons-and-description-files).
- **A color with transparency is drawn solid.** `check` warns about `A see-through color` for a value such as `rgba(120, 113, 108, 50%)` or `#6d28d980`. Check labels and contrast.

See the [full list of unsupported features](language.md#not-supported-yet).
