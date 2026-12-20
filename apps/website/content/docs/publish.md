# Publish your model on GitHub Pages

Add one workflow file to your repository to check the model on every pull request and publish the interactive viewer on GitHub Pages after each push to `main`.

On GitHub's free plan, Pages works only in public repositories. In a private repository there, you can still [check pull requests without publishing](#check-pull-requests-without-publishing).

## Who can read your model source

Anyone who can open the site can read your model files in full, with the comments in them, and the icons and description files they use. A GitHub Pages site is open to everyone on the internet, even when the repository is private, unless your organization uses GitHub Enterprise Cloud and [publishes the site privately](https://docs.github.com/en/enterprise-cloud@latest/pages/getting-started-with-github-pages/changing-the-visibility-of-your-github-pages-site).

To choose who can read it, [publish on a host](#publish-on-another-host) you control. To share one diagram, [export it](cli.md#export) as an SVG and inspect the file before you send it.

## Add the workflow

1. Put one model in `architecture/` at the root of the repository.

2. On GitHub, open the repository's **Settings → Pages**. Under **Build and deployment**, set **Source** to **GitHub Actions**.

3. Save this workflow as `.github/workflows/architecture.yml` and merge it into `main`. If your default branch has another name, change `branches` first.

   The workflow runs the newest stable release of rustc4 from its [container image](install.md#container-image). To stay on one release, replace `ghcr.io/dmashuda/rustc4` in both steps with the name and digest shown in that guide.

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

   The build step passes `--user` so that the runner's user, not root, owns the files in `dist`.

## Check that it worked

When the **Architecture** workflow has finished on `main`, open **Settings → Pages** and click **Visit site**. Your views are listed on the left. Double-click a box that has a magnifying glass to open the view inside it, and click a line to open a panel about that relationship.

On a pull request, the workflow checks and builds the model and publishes nothing. If the model has an error, such as a relationship to an element that does not exist, the check step fails and its log names the file, line and column:

```text
architecture/shop.c4:14:15: error: There is no element 'shop.wbe'.
```

## Check pull requests without publishing

Skip step 2. In the workflow, delete every line below the one that ends with `check architecture`. Nothing is published.

## Publish on another host

Anyone who can reach the host can read your model source, so choose one where you control access. With [rustc4 installed](install.md), run this from the root of the repository:

```bash
rustc4 build architecture -o dist
```

Upload everything in `dist` to a static web server. The [`build` reference](cli.md#build) lists the files.

- **The page is blank.** Check that `main.js` and `rustc4_bg.wasm` are beside `index.html` on the server.
- **The page shows an empty editor and "Nothing to draw yet".** Check that `model.json` is beside `index.html`.
