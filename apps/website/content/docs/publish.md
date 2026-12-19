# Publish your model on GitHub Pages

This workflow builds the interactive viewer from a model in `architecture/`. It checks pull requests and publishes pushes to `main`. The output includes model sources and referenced files. Only publish material you intend to share with everyone who can access the site.

## Prepare the repository

Put one model in `architecture/`, then select **GitHub Actions** under **Settings → Pages → Build and deployment**. Save the following as `.github/workflows/architecture.yml`.

```yaml
name: Architecture
on:
  pull_request:
  push:
    branches: [main]
permissions:
  contents: read
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: docker run --rm -v "$PWD:/work" ghcr.io/dmashuda/rustc4 check architecture
      - run: docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" ghcr.io/dmashuda/rustc4 build architecture -o dist
      - uses: actions/upload-pages-artifact@v3
        with:
          path: dist
  deploy:
    if: github.event_name == 'push'
    needs: build
    runs-on: ubuntu-latest
    permissions:
      pages: write
      id-token: write
    environment: github-pages
    steps:
      - uses: actions/deploy-pages@v4
```

## Verify the deployment

Follow the Pages link in the workflow summary. Open a nested view and inspect a relationship. If the viewer is blank, check that the host serves `rustc4_bg.wasm` as `application/wasm` and that `model.json` is beside `index.html`.

For validation alone, keep the checkout and check steps. To host elsewhere, upload the entire [build directory](cli.md#build) to a static web server.
