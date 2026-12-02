# 13 — Office: product management (list / create / edit / delete)

Type: task
Status: resolved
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

## Answer

Implemented on `myshop-port` (`bd1c138` feat → `dbc01cb` test →
`fec53e0` the review pass); gates green at the final tree.

### CRUD action surface

`OfficeController::dispatch` gains `c=products` over the shared
`store_context` store dimension (ticket 12's degrade: absent / unknown
`s=` → the default store, no-DB → the `None` degrade, never a 500):

- `c=products` (list): the store's `store_products ⋈ products`
  listings with the `storefront_media` thumbnail join off the
  `image` reference's id — `deleted_at` excluded, so a soft-deleted
  media drops the thumb while its pinned `c=media` URL keeps
  serving — via `office::products::listings`,
  `order by sp.sort_order, sp.id` (the deterministic tiebreak),
  rendered on the shared dynamic table (below). Columns: Product
  (thumb + name), Price (store currency), Visible, Sort, Actions
  (the Edit link + the row's delete form).
- `a=do_new` (create / edit form): the `#product-region` card —
  absent / unknown `id` → the blank create; a resolved listing →
  the prefill (`products::ProductValues::of`: the price's verbatim
  two-decimal major string, the checkbox from `is_visible`). The
  form posts to `do_save` (classic + htmx).
- `a=do_save` (the validated create / update): `name` non-empty,
  `price` a parseable major ≥ 0 (`products::validate`, en/th,
  field-ordered joined flash; `sort_order` degrades to the DDL
  default rather than flashing). Create = **one
  `Database::transaction` across `products` + `storefront_media` +
  `store_products`** (the census billing shape `one-time` written explicitly — `products.billing` is nullable with no DDL default; the
  placeholder media row; then the product's `image` set to
  `storefront-media:<media id>`; the listing link with
  `is_visible` / `sort_order` + the seo denormalizations,
  `external_slug` left `NULL` — the source's catalog-import shape).
  Update = the same transactional shape over the product + the
  listing (the media row untouched). `is_visible` rides the
  checkbox's presence (`params.contains_key`). Success flashes
  "Product created." / "Product saved."; failure = the joined
  errors, nothing written.
- `a=do_delete` (the listing id): the transaction — the media
  row's `deleted_at` / `updated_at` soft delete first (the row
  stays, so the already-pinned `?m=shop&c=media&id=<mid>` URL
  keeps serving the re-derived bytes — the media route does not
  read `deleted_at`), then the `store_products` row + the
  `products` row hard-removed (seeded order items are safe: they
  denormalize the name). Unknown listing id → "No such product.",
  no write.

All three answers follow ticket 12's ADR-0008 dual wire through
`OfficeEnv::{success, failure}`: success = the flash + the classic
302 → the store-scoped list / the htmx 200 + `HX-Redirect` to the
same with the empty body; failure = the classic 302 flash / the
htmx region fragment. The form's failure re-renders
`#product-region` (the error box + the re-prefilled values); the
delete form's `hx-target` is the `#product-list` container, so its
success navigation re-renders the list fresh and its failure keeps
the flash + the re-rendered container through the outerHTML swap.

### Dynamic-table usage (research-03's recommendation)

`c=products` renders on the shared `framework::dynamic_table`
ADR-0010 chunk contract (`num_columns = 5`): the classic first
page = the container + the bare (CSS-collapsed) selector form +
the scroll region + the rows + the end marker (the ~24-row census
set renders fully in one request — research-03) + the sticky
"Add product" footer; the htmx shell arm (no `offset`) = the
container's inner content + the offset-0 sentinel; the htmx chunk
arm (the `offset` param) = the 50-chunk's rows + the continuing /
end sentinel. The list belongs on this contract; the storefront's
`c=products` stays the one-shot list (ticket 09) — two surfaces,
one chunk engine.

### Image / generator seam

**The placeholder generator is shared through `core`, not
duplicated** — the ticket-09 seam
(`core::models::shop::product_image::{product_image_bytes,
sha256_hex}`, the deterministic 640×480 PNG; `mock::image`
re-exports the same functions). Office create derives the bytes +
hash + size from the storage key
`media/<slug>/office-<pid>.png` (the census's `NN` space stays
unoccupied; the key fits the `storage_key varchar(64)` UNIQUE) and
pins `byte_size` / `sha256` / width / height on the media row,
matching the census rows' shape.

### Acceptance outcomes

- `cargo fmt --all -- --check` ✓ · `cargo clippy --all-targets -- -D
  warnings` ✓ · `cargo test --workspace` ✓ — 43/43 harness spawn
  pins incl. the seven new ticket-13 pins; the app unit tests incl.
  `office::products`' six (the listing SQL byte-pin, the no-conn
  degrade, the storage-key shape, the validation arms, the prefill,
  the sort-order parse).
- New spawn pins (`crates/app/tests/cgi_harness.rs`): the
  live-census ADR-0010 first page (24 rows in the one request, the
  end marker, the row-1 thumb / price / visibility / sort /
  actions bytes), the shell + chunk-0 + past-end arms, the create
  form's blank prefill + the edit prefill (Table Lamp, ฿150.00,
  the checkbox checked), create (the product + media + listing row
  pins — billing `one-time`, the placeholder's byte_size / sha256
  equal the re-derived bytes, the seo denormalizations — plus the
  cross-surface: the office list shows the row, the storefront
  `c=products` shows the product link + price), edit (rename +
  reprice + the delist's cross-surface drop + the re-list's return,
  the media reference untouched), delete (the listing + product
  gone, the media `deleted_at` set, the pinned `c=media` URL still
  serving the re-derived bytes, the storefront dropping the
  product; the htmx success's `HX-Redirect` + empty body; the htmx
  failure's flash + container re-render), validation (the classic
  302 + the joined en flash in the session; the htmx fragment's
  re-prefill; zero rows written).
- Cross-surface visibility pinned both ways: office writes show on
  the storefront's next render (create; the re-listed edit) and
  delist / delete drop them (edit; delete), with the
  soft-deleted media's pinned URL keeping sensible bytes.
