# Your first diagram

A C4 model describes software at different levels of detail. Start with the people and systems around your application, then look inside it at the applications and services that do the work.

[Install rustc4](install.md), or explore the larger Shop model in the [playground](../../playground/).

## Describe a shop

Save this as `shop.c4`. The specification defines the vocabulary, the model connects the parts and the views choose what to draw.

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

## Check and explore

```bash
rustc4 check shop.c4
rustc4 serve shop.c4
```

Open [the local viewer](http://127.0.0.1:8080). The first view shows the customer and the shop. Double-click the shop to see its storefront and API. Click their connecting line to inspect the call.

## Make a change

Change `'Storefront'` to `'Web store'` and save. The viewer redraws the diagram. The relationship still points to the same service because its identifier is still `web`.

## Share the result

Stop the server with Ctrl+C, then export one picture per view or build an interactive site.

```bash
rustc4 export svg shop.c4 -o images
rustc4 build shop.c4 -o dist
```

Look for `images/index.svg` and `images/shop.svg`. To share the viewer with your team, follow the [publishing guide](publish.md). For more ways to select elements, see [views](language.md#views).
