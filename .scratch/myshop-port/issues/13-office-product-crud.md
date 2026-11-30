# 13 — Office: product management (list / create / edit / delete)

Type: task
Status: open
Blocked by: 12

## Question

Implement the office product CRUD per spec §3.2, following ticket 03's pattern
recommendation (dynamic table vs plain list, form/flash shape):

- **`c=products`** — the store's products (`store_products` ⋈ `products`): image
  thumb, name, price, visibility, sort order; ~24 rows at census volume
- **`do_new` / `do_save`** — create/update: `name`, `description`, `price`
  (major units, `DECIMAL(15,2)`), `is_visible`, `sort_order`; on create also
  insert the `store_products` link row and **generate the placeholder image**
  (deterministic PNG via the `image` crate, the same generator MockMyshop uses —
  share the generator between `mock` and `office` via `core` or duplication per
  the no-cross-crate-leak rule, decided here) and its `storefront_media` row,
  pointing `products.image` at the `storage_key`
- **`do_delete`** — remove the product for the store: `store_products` row,
  `products` row, media row marked `deleted_at` (soft delete, schema semantics);
  deleting a product referenced by seeded order items is fine (items
  denormalize the name)
- validation: non-empty name, price ≥ 0; errors via flash, htmx-aware re-render

Spawn pins (render arms) + live-DB tests against the census: create → row in
products + store_products + media + new product visible on the storefront
`c=products`; edit → updated; delete → gone from storefront. Gates green.
