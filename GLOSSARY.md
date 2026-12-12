# MyShop

Proof-of-concept Rust CGI port of the upstream storefront and settings office, built on the spider7 conventions.

## Language

**Store**:
One tenant's shop, a row in `stores` addressed by its `store_slug` (the `s=` URL param).
Its `tagline` is the short directory copy the landing's store list shows for it.
_Avoid_: tenant, business, shop

**Storefront**:
The customer-visible surface (`m=shop`): home, products, product detail, search, cart, checkout, order lookup.
_Avoid_: customer app, public site

**Office**:
The shop-owner-facing back-office surface (`m=office`): store settings, theme picker, product management. Unauthenticated in the PoC.
_Avoid_: admin, back office (in code), My Business

**Store theme**:
The design-token palette a store owner pins for their storefront (`theme_settings.theme_key`): one of the five ported upstream Standard keys or the `default` house palette. Fixed for visitors — not visitor-selectable on the storefront.
_Avoid_: skin, look

**Office theme**:
The light/dark choice for the office surface, held in the browser (localStorage), not in the database.
_Avoid_: mode

**Default store**:
The store served when `s=` is absent or unknown — the first seeded store, deterministic.
_Avoid_: fallback store

**Census**:
The demo dataset `MockMyshop` generates (stores, products with images, orders); the single source of test data (spider7 ADR-0011).
_Avoid_: fixtures, seed data

**Product picture**:
The picture a store owner uploads for a product; it stands in place of the placeholder image wherever the product is shown. A product has at most one — uploading a new one replaces the old.
_Avoid_: image, photo, thumbnail

**Placeholder image**:
The stand-in image shown for a product that doesn't have its own picture.
_Avoid_: default image, fallback image, generated image

**MyShop**:
This port's product brand, replacing every trace of the source app (wordmark, copy, og:site_name, health payload).
_Avoid_: the source app's brand name, My Store
