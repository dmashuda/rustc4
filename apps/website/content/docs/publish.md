# Publish your model on GitHub Pages

Add one workflow file to your repository to check the model on every pull request and publish the interactive viewer on GitHub Pages after each push to `main`. On GitHub's free plan, Pages needs a public repository.

## Who can read your model source

Anyone who can open the site can read sources from all supplied projects,
including configuration, icons, descriptions and saved layouts. GitHub Pages
sites are public even for private repositories unless your organization uses
GitHub Enterprise Cloud and [publishes the site privately](https://docs.github.com/en/enterprise-cloud@latest/pages/getting-started-with-github-pages/changing-the-visibility-of-your-github-pages-site).

The workflow uses the stable release. If you rely on `exclude` or
`include.paths`, use a version that supports them. They were added after
v0.11.0. Before you merge the workflow, run the build locally, read the
warnings and inspect `dist/model.json` for files you meant to leave out.

To share one diagram instead, [export it](cli.md#export) as an SVG and inspect the file before you send it.

## Add the workflow

1. Put one model in `architecture/` at the root of the repository.

2. On GitHub, open the repository's **Settings → Pages**. Under **Build and deployment**, set **Source** to **GitHub Actions**.

3. Save this workflow as `.github/workflows/architecture.yml` and merge it into `main`.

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

The workflow runs the newest stable release of rustc4. To stay on one release, replace `ghcr.io/dmashuda/rustc4` in both steps with the name and digest in the [install guide](install.md#container-image).

## Check that it worked

When the **Architecture** workflow has finished on `main`, open **Settings → Pages** and click **Visit site**. Your views are listed on the left.

On a pull request, the workflow checks and builds the model and publishes nothing. If the model has an error, the check step fails and its log names the file, line and column.

## Other ways to use it

- **Check pull requests without publishing.** Skip step 2, and delete every line of the workflow below the one that ends with `check architecture`.
- **Publish on another host.** Run `rustc4 build architecture -o dist` and upload everything in `dist` to a static web server where you control access. If the page is blank, check that `main.js` and `rustc4_bg.wasm` are beside `index.html`. If it shows an empty editor, check `model.json`. The [`build` reference](cli.md#build) lists the files.
