# Your first diagram

Write a model of a small online shop, click through its diagrams in your browser and export them as SVG. Before you start, [install rustc4](install.md) and put it on your `PATH`.

## Write the model

Save this as `shop.c4`.

```text
specification {
  element actor { style { shape person; color green } }
  element system
  element service
}

model {
  customer = actor 'Customer'
  shop = system 'Shop' {
    web = service 'Storefront'
    api = service 'API'
    web -> api 'calls'
  }
  customer -> shop.web 'shops with'
}

views {
  view index { include * }
  view shop of shop { include * }
}
```

The `specification` names the kinds of element, the `model` says what exists and how it is connected, and each `view` chooses what to draw. The two views are two levels of detail: `index` shows the customer and the shop, and `shop` looks inside the shop at its services.

## Check the model and open it in your browser

1. Check the model for problems.

   ```bash
   rustc4 check shop.c4
   ```

   It prints `ok: 4 elements, 2 relationships, 2 views`.

2. Start the viewer.

   ```bash
   rustc4 serve shop.c4
   ```

   It prints the address it serves and keeps running.

3. Open [http://127.0.0.1:8080](http://127.0.0.1:8080). You see **Landscape**, your `index` view, with the customer and the shop.

4. Double-click **Shop** to open the view of what is inside it: the storefront and the API.

5. Click the line labelled **calls** between them. A panel shows the relationship, **Storefront → API**, and the rest of the diagram fades.

## Change the model and watch it redraw

With the viewer still running, change `'Storefront'` to `'Web store'` in `shop.c4` and save the file. The page in your browser redraws by itself, and the box now reads **Web store**. Both lines still connect to it, because the model refers to the service by its name, `web`, and you changed only its title. To change what a view shows, see [views](language.md#views).

## Export the diagrams as SVG

Press Ctrl+C in the terminal to stop the viewer, then run

```bash
rustc4 export svg shop.c4 -o images
```

It writes one SVG per view and prints their paths, `images/index.svg` and `images/shop.svg`. Open `images/shop.svg` to see the web store and the API. For PNG, a single view or a background color, see [export options](cli.md#export).

## Build a site to share

Anyone who can open the built site can read your model source and any icons and description files it uses. To share a picture without the source, send the SVG files instead.

```bash
rustc4 build shop.c4 -o dist
```

It prints `dist: 7 files, 2 views`. The site does not load when you open `dist/index.html` straight from disk. Upload the whole `dist` directory to [a static web server](publish.md#publish-on-another-host) to get the viewer you used above, or follow the [publishing guide](publish.md) to publish it on GitHub Pages.

## Try the playground without installing

The [playground](../../playground/) runs in your browser. It opens with a larger version of this shop, and the diagram redraws as you edit the model.
