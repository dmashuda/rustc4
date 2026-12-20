# Your first diagram

Write a model of a small online shop and click through its diagrams in your browser. [Install rustc4](install.md) first. To try rustc4 without installing it, open the [playground](../../playground/).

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

The `specification` names the kinds of element, the `model` says what exists and how it is connected, and each `view` chooses what to draw.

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

3. Open [http://127.0.0.1:8080](http://127.0.0.1:8080). You see **Landscape**, your `index` view, with the customer and the shop.

4. Double-click **Shop** to open the view of what is inside it: the storefront and the API.

5. Click the line labelled **calls** between them. A panel shows the relationship, **Storefront → API**.

## Change the model and watch it redraw

With the viewer still running, change `'Storefront'` to `'Web store'` in `shop.c4` and save the file. The page redraws by itself, and the box now reads **Web store**. Press Ctrl+C in the terminal to stop the viewer.

## Next steps

- Run `rustc4 export svg shop.c4 -o images` and open `images/shop.svg` to see **Web store**. For PNG or a single view, see [export options](cli.md#export).
- [Publish the viewer](publish.md) for your team.
- [Choose what each view shows](language.md#views).
