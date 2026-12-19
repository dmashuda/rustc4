# LikeC4 compatibility

rustc4 is an independent implementation of the LikeC4 language. The CLI, editor server, interactive viewer and MCP server ship together. A Rust layout engine computes the diagrams, so expect differences in spacing and routing when moving between renderers.

## Try an existing model

Run these commands from your repository, replacing `architecture` with the directory containing one model.

```bash
rustc4 check architecture
rustc4 serve architecture
```

Read warnings even when validation succeeds. Open the same views in both tools and compare the relationships, labels, icons and layout. Keep the original model in version control as you make adjustments.

## Common differences

- Manual positions are ignored. Use automatic layout and check crowded views.
- Replace bundled icon names such as `tech:rust` with [local icons](cli.md#icons-and-description-files).
- Transparent colors render solid. Check labels and contrast.

See the [full list of unsupported features](language.md#not-supported-yet). The language, CLI and JSON format can change between releases.
