//! `MockMyshop` — the MyShop demo census (ADR-0011's single source of test
//! data; spec §6), implemented by myshop-port ticket 07.
//!
//! `generate(&mut self, db)` = production guard → `drop_all_tables` → DDL
//! (the [`ShopDatabase`] registry's eight tables) → the census in one
//! transaction, on any open non-production schema. Mirrors spider7's
//! `MockBank::generate` opening sequence (the `is_connected` early return,
//! the production guard's `DbException`, the drop-then-DDL-then-seed
//! shape, the transactional seed steps).
//!
//! **The census** (spec §6):
//! - five stores, one per Standard store theme — slug = theme key
//!   (`altura`, `sundial`, `pepita`, `hedgerow`, `kinema`), demo names,
//!   mixed `THB` / `USD` currencies, `status = 'published'` — each with a
//!   `theme_settings` row pinning its own theme key;
//! - 24 products per store (120 total): deterministic English
//!   names/descriptions and clean two-decimal prices (`base + j * step`
//!   minor per store), each with one `storefront_media` row
//!   (`slot = 'product'`; the generated 640×480 PNG's bytes are
//!   re-derived on demand from the `storage_key` — [`super::image`] —
//!   pinned by `sha256` / `byte_size` / `width` / `height`) and one
//!   `store_products` listing; `products.image` carries
//!   `storefront-media:<media row id>` (spec §5 note);
//! - five seeded orders (two items each, one per store): varied
//!   `ST-` + 12-uppercase-hex order numbers, a 3-unpaid / 2-paid
//!   `payment_status` mix (one paid order is `fulfilled`), amounts in
//!   minor units consistent with the products' major prices (the exact
//!   ×100 conversion, no rounding), and one `checkout_sessions` row per
//!   order (`provider = 'manual'`, a unique `public_token_hash`).
//!
//! **Idempotence + determinism**: `generate` drops the whole schema and
//! recreates it, so the auto-increment ids restart from 1 on every run —
//! the census is byte-identical across runs (pinned by
//! `tests/census_integration.rs`, the determinism check that covers the
//! generated PNGs too: the `image` crate's PNG encoder is deterministic
//! for identical pixels, so no embedded-time non-determinism survives).
//!
//! **Seeding convention** (spec §5): `orders` / `order_items` are seeded
//! read-only; the app only inserts. The seeded content is deterministic
//! literals + the generator — no `chrono::Utc::now()` anywhere, so the
//! census is stable across machines and runs.

use chrono::{Duration, NaiveDate, NaiveDateTime};
use common::database::connection::Database;
use common::misc::DbException;
use core::models::shop::checkout_session::{checkout_session_table, CheckoutSession};
use core::models::shop::order::{order_table, Order};
use core::models::shop::order_item::{order_item_table, OrderItem};
use core::models::shop::price;
use core::models::shop::product::{image_reference, product_table, Product};
use core::models::shop::shop_database::ShopDatabase;
use core::models::shop::store::{store_table, Store};
use core::models::shop::store_product::{store_product_table, StoreProduct};
use core::models::shop::storefront_media::{storefront_media_table, StorefrontMedia, SLOT_PRODUCT};
use core::models::shop::theme_settings::{theme_settings_table, ThemeSettings};

use crate::image;

/// The MyShop census seeder: five stores (one of the five demo
/// store-themes each), 24 products per store with generated PNG media,
/// five seeded orders (spec §6). No construction params — the census is
/// fully deterministic off the spec §6 shape.
#[derive(Default)]
pub struct MockMyshop;

/// A demo store's census content: its identity (slug = theme key, name,
/// business name, currency), its landing-directory `tagline` (seeded into
/// the `stores.tagline` column, ticket 16), its product descriptions'
/// `description_flavor` copy, its price progression
/// (`price_base_minor + j * price_step_minor` minor for product `j` —
/// always a clean two-decimal major value: the [`price`] conversion is
/// exact ×100, no rounding), and its 24 product names.
struct StoreSpec {
    slug: &'static str,
    name: &'static str,
    business: &'static str,
    currency: &'static str,
    tagline: &'static str,
    description_flavor: &'static str,
    price_base_minor: i32,
    price_step_minor: i32,
    products: &'static [&'static str; 24],
}

/// The five demo stores, in seed order — the first seeded store (`altura`)
/// is the default store (spec §3.1: absent or unknown `s=` falls back to
/// the first seeded, deterministic).
const STORE_SPECS: &[StoreSpec] = &[
    StoreSpec {
        slug: "altura",
        name: "Altura Home Goods",
        business: "Altura Goods Co.",
        currency: "THB",
        tagline: "Everyday essentials for a well-kept home.",
        description_flavor: "Hand-finished home goods for bright, quiet rooms.",
        price_base_minor: 15_000,
        price_step_minor: 1_200,
        products: &[
            "Table Lamp",
            "Floor Mirror",
            "Linen Throw Pillow",
            "Ceramic Vase",
            "Wall Clock",
            "Table Runner",
            "Candle Holder",
            "Area Rug",
            "Bookshelf Organizer",
            "Scented Candle",
            "Desk Organizer",
            "Picture Frame Set",
            "Coaster Set",
            "Taper Candles",
            "Wall Art Print",
            "Tea Light Holder",
            "Decorative Bowl",
            "Shelf Brackets",
            "Ottoman Stool",
            "Bedside Tray",
            "Photo Frame",
            "Plant Stand",
            "Curtain Rod",
            "Sideboard",
        ],
    },
    StoreSpec {
        slug: "sundial",
        name: "Sundial Coffee Roasters",
        business: "Sundial Roasting Co.",
        currency: "THB",
        tagline: "Small-batch roasts, ground and shipped fresh.",
        description_flavor: "Small-batch roasts, shipped fresh every week.",
        price_base_minor: 15_000,
        price_step_minor: 1_200,
        products: &[
            "Ethiopia Yirgacheffe Beans 250g",
            "Colombia Supremo Beans 250g",
            "House Blend Beans 500g",
            "Guatemala Antigua Beans 250g",
            "Kenya AA Beans 250g",
            "Drip Coffee Filters (100)",
            "Brew Guide Zine",
            "Gooseneck Kettle",
            "Pour-Over Dripper",
            "Ceramic Mug",
            "Espresso Scoop",
            "Manual Coffee Grinder",
            "Cold Brew Kit",
            "French Press",
            "Travel Tumbler",
            "Bean Storage Can",
            "Milk Frother",
            "Decaf House Blend 250g",
            "Sumatra Mandheling 250g",
            "Panama Geisha 100g",
            "Latte Art Class Card",
            "Coffee Subscription Box",
            "Roasters Choice 1kg",
            "Coffee Sachets (20)",
        ],
    },
    StoreSpec {
        slug: "pepita",
        name: "Pepita Paper & Print",
        business: "Pepita Print Co.",
        currency: "USD",
        tagline: "Stationery, paper, and print for the curious.",
        description_flavor: "Paper goods for letters, ledgers, and everything in between.",
        price_base_minor: 899,
        price_step_minor: 337,
        products: &[
            "Dot Grid Notebook A5",
            "Fountain Pen",
            "Ink Bottle (Indigo)",
            "Washi Tape Set",
            "Envelope Kit",
            "Sketch Pencil Set",
            "Letterpress Card Set",
            "Sticker Sheet",
            "Desk Mat",
            "Bookmark Tassel",
            "Pen Holder",
            "Calendar Pad",
            "Greeting Card Box",
            "Paper Clips (Tin)",
            "Sticky Note Pads",
            "Marker Set",
            "Stencil Set",
            "Wax Seal Kit",
            "Ruled Notebook A5",
            "Art Paper Pad",
            "Calligraphy Practice Kit",
            "Archive Box",
            "Postage Stamps Sheet",
            "Monogram Labels",
        ],
    },
    StoreSpec {
        slug: "hedgerow",
        name: "Hedgerow Garden Supply",
        business: "Hedgerow & Field Ltd.",
        currency: "USD",
        tagline: "Tools, soil, and plants for growing things.",
        description_flavor: "Honest tools and seeds for the backyard plot.",
        price_base_minor: 899,
        price_step_minor: 337,
        products: &[
            "Pruning Shears",
            "Garden Trowel",
            "Watering Can 4L",
            "Seed Starter Trays (12)",
            "Potting Mix 10L",
            "Garden Gloves",
            "Trellis Panel",
            "Hose Nozzle",
            "Bulb Planter",
            "Herb Starter Pack",
            "Plant Stakes (20)",
            "Worm Bin",
            "Solar Garden Light",
            "Mulch Bags (5)",
            "Grafting Knife",
            "Native Seed Collection",
            "Rain Gauge",
            "Bird Feeder",
            "Butterfly Nectar Plant Kit",
            "Garden Kneeler",
            "Plant Ties (50)",
            "Compost Sacks (10)",
            "Fertilizer Spoons",
            "Greenhouse Fan",
        ],
    },
    StoreSpec {
        slug: "kinema",
        name: "Kinema Cinema Kitsch",
        business: "Kinema Media Co.",
        currency: "THB",
        tagline: "Retro film gear and pop-culture collectibles.",
        description_flavor: "Screen-age keepsakes for the home cinema wall.",
        price_base_minor: 15_000,
        price_step_minor: 1_200,
        products: &[
            "Movie Poster Print",
            "Clapperboard",
            "Vintage Camera Body Replica",
            "Film Reel Ornament",
            "Projector Light Bulb",
            "Script Notebook",
            "Ticket Stub Frame",
            "Mini Directors Chair",
            "Celluloid Strips Set",
            "Neon Action Sign",
            "Sound Stage Pin",
            "Movie Quote Posters Set",
            "Blu-ray Storage Case",
            "Backdrop Cloth",
            "Cinema Bean Pouch",
            "Popcorn Tin",
            "Directors Monocle Replica",
            "Film Canister",
            "Screening Pass",
            "Star Map Poster",
            "Autograph Card Set",
            "Reel Decal",
            "Cinema Keychain",
            "Premiere Night Kit",
        ],
    },
];

/// The per-product description tail, cycled by product index — deterministic
/// copy variety without a per-product table.
const DESCRIPTION_TAILS: &[&str] = &[
    "A customer favorite.",
    "Made to order, shipped in recyclable packaging.",
    "Part of the seasonal demo line.",
    "Best seller in the demo catalog.",
];

/// A seeded order's census content: its `ST-…` number (the shape the
/// storefront order lookup, ticket 10, resolves against), its store, its
/// two line items (product index within the store + quantity), its payment
/// state, and its customer.
struct OrderSpec {
    number: &'static str,
    store_index: usize,
    items: &'static [(usize, i32); 2],
    paid: bool,
    delivered: bool,
    customer: &'static str,
    email: &'static str,
}

/// The five seeded orders (spec §6: a pending/paid mix so order lookup is
/// demoable without a fresh checkout).
const ORDER_SPECS: &[OrderSpec] = &[
    OrderSpec {
        number: "ST-9F3A7C21B4E8",
        store_index: 0,
        items: &[(2, 2), (9, 1)],
        paid: false,
        delivered: false,
        customer: "Nara S.",
        email: "nara@example.com",
    },
    OrderSpec {
        number: "ST-C45B10D877AA",
        store_index: 1,
        items: &[(3, 1), (12, 2)],
        paid: true,
        delivered: false,
        customer: "Marco P.",
        email: "marco@example.com",
    },
    OrderSpec {
        number: "ST-1E6F90AB32CD",
        store_index: 2,
        items: &[(7, 3), (0, 1)],
        paid: false,
        delivered: false,
        customer: "Elise D.",
        email: "elise@example.com",
    },
    OrderSpec {
        number: "ST-8D2B5C60F417",
        store_index: 3,
        items: &[(15, 2), (4, 1)],
        paid: true,
        delivered: true,
        customer: "Tom B.",
        email: "tom@example.com",
    },
    OrderSpec {
        number: "ST-3C0A94DE62B5",
        store_index: 4,
        items: &[(1, 2), (20, 1)],
        paid: false,
        delivered: false,
        customer: "Rin K.",
        email: "rin@example.com",
    },
];

impl MockMyshop {
    /// The census seeder's constructor (no construction params — the census
    /// is fully deterministic off the spec §6 shape).
    pub fn new() -> Self {
        Self
    }

    /// Seed the connected database: the production guard, then
    /// `drop_all_tables` → DDL → census (spec §6). Mirrors spider7's
    /// `MockBank::generate` opening sequence (the `is_connected` early
    /// return + the production guard's `DbException` + the drop → DDL →
    /// transactional-seed shape).
    pub fn generate(&mut self, db: &mut Database) -> Result<(), DbException> {
        if !db.is_connected() {
            return Ok(());
        }
        if db.is_production() {
            return Err(DbException::new(format!(
                "Cannot mock data on production database {}",
                db.name()
            )));
        }
        // Spec §6: drop the whole schema, recreate the eight spec §5
        // tables, then seed the census in one transaction.
        db.drop_all_tables()?;
        ShopDatabase::new().map_tables(db);
        db.create_all_tables(false, false)?;
        db.transaction(|db| {
            let stores = Self::create_stores(db)?;
            Self::create_theme_settings(db, &stores)?;
            let products = Self::create_catalog(db, &stores)?;
            Self::create_orders(db, &stores, &products)
        })?;
        Ok(())
    }

    /// The census's store rows. Seed order = spec order = the default-store
    /// order (the first seeded store is the fallback for absent/unknown
    /// `s=`).
    fn create_stores(db: &mut Database) -> Result<Vec<Store>, DbException> {
        let mut stores = Vec::with_capacity(STORE_SPECS.len());
        for spec in STORE_SPECS {
            let mut s = Store {
                store_name: spec.name.into(),
                tagline: spec.tagline.into(),
                store_slug: spec.slug.into(),
                business_name: spec.business.into(),
                support_email: format!("hello@{}.example.com", spec.slug),
                currency: spec.currency.into(),
                status: "published".into(),
                subscription_status: "active".into(),
                setup_completed: true,
                published_at: Some(Self::catalog_ts()),
                created_at: Self::stores_ts(),
                updated_at: Self::stores_ts(),
                ..Store::default()
            };
            store_table().create(db, &mut s)?;
            stores.push(s);
        }
        Ok(stores)
    }

    /// Each store's `theme_settings` row, pinning its own theme key (the
    /// slug is the theme key — spec §6).
    fn create_theme_settings(db: &mut Database, stores: &[Store]) -> Result<(), DbException> {
        for store in stores {
            let mut t = ThemeSettings {
                store_id: store.id,
                theme_key: store.store_slug.clone(),
                // Spec §5: "seed NULL or `{}`" — the ported column is
                // `text not null` (the ORM's `TextField`), so `{}` is the
                // faithful seed, consistent with `sections_json`.
                settings_json: "{}".into(),
                sections_json: "{}".into(),
                created_at: Self::catalog_ts(),
                updated_at: Self::catalog_ts(),
                ..ThemeSettings::default()
            };
            theme_settings_table().create(db, &mut t)?;
        }
        Ok(())
    }

    /// The census catalog: per store, 24 products — each with one
    /// `storefront_media` row (the generated 640×480 PNG, pinned by
    /// `sha256` / `byte_size` / `width` / `height`) and one
    /// `store_products` listing; `products.image` carries the
    /// `storefront-media:<media row id>` reference (spec §5 note), so the
    /// media row is created first and the product row after.
    fn create_catalog(db: &mut Database, stores: &[Store]) -> Result<Vec<Product>, DbException> {
        let mut products = Vec::with_capacity(STORE_SPECS.len() * 24);
        for (store_index, store) in stores.iter().enumerate() {
            let spec = &STORE_SPECS[store_index];
            for (j, &name) in spec.products.iter().enumerate() {
                let j = j as i32;
                let storage_key = format!("media/{}/product-{j:02}.png", spec.slug);
                let bytes = image::product_image_bytes(&storage_key);

                // The media row first — its auto-increment id is what
                // `products.image` references.
                let mut media = StorefrontMedia {
                    store_id: store.id,
                    slot: SLOT_PRODUCT.into(),
                    storage_key: storage_key.clone(),
                    original_name: format!("product-{j:02}.png"),
                    mime_type: image::PNG_MIME.into(),
                    byte_size: bytes.len() as i32,
                    width: image::PNG_WIDTH as i32,
                    height: image::PNG_HEIGHT as i32,
                    sha256: image::sha256_hex(&bytes),
                    alt_text: name.into(),
                    created_at: Self::catalog_ts(),
                    updated_at: Self::catalog_ts(),
                    ..StorefrontMedia::default()
                };
                storefront_media_table().create(db, &mut media)?;

                let price_minor = spec.price_base_minor + j * spec.price_step_minor;
                let description = format!(
                    "{name}. {} {}",
                    spec.description_flavor,
                    DESCRIPTION_TAILS[(j as usize) % 4]
                );
                let mut p = Product {
                    name: Some(name.into()),
                    description,
                    price: Some(price::minor_to_major(price_minor as i64)),
                    billing: Some("one-time".into()),
                    image: Some(image_reference(media.id)),
                    created_at: Some(Self::catalog_ts()),
                    updated_at: Some(Self::catalog_ts()),
                    ..Product::default()
                };
                product_table().create(db, &mut p)?;
                products.push(p.clone());

                let mut sp = StoreProduct {
                    store_id: store.id,
                    product_id: p.id,
                    is_visible: true,
                    sort_order: j,
                    external_slug: Some(slugify(name)),
                    seo_title: name.into(),
                    seo_description: p.description.clone(),
                    created_at: Self::catalog_ts(),
                    updated_at: Self::catalog_ts(),
                    ..StoreProduct::default()
                };
                store_product_table().create(db, &mut sp)?;
            }
        }
        Ok(products)
    }

    /// The five seeded orders + their items + one `checkout_sessions` row
    /// per order (spec §6). Amounts: the item's `unit_price_minor` is the
    /// product's major price converted exactly (×100, no rounding — the
    /// census prices are clean two-decimal majors), the order's
    /// `subtotal_minor` / `total_minor` are the item-line sums (no shipping:
    /// spec §3.3).
    fn create_orders(
        db: &mut Database,
        stores: &[Store],
        products: &[Product],
    ) -> Result<(), DbException> {
        for (k, spec) in ORDER_SPECS.iter().enumerate() {
            let k = k as i32;
            let store = &stores[spec.store_index];
            let ts = Self::order_ts(k);

            let mut lines = Vec::with_capacity(spec.items.len());
            let mut subtotal = 0i32;
            for &(idx, quantity) in spec.items {
                let p = &products[spec.store_index * 24 + idx];
                let unit = price::major_to_minor(p.price.expect("census product price"))
                    .expect("the census prices are exact ×100 majors")
                    as i32;
                let line = unit * quantity;
                subtotal += line;
                lines.push(OrderItem {
                    id: 0,
                    order_id: 0,
                    product_id: p.id,
                    product_name: p.name.clone().expect("census product name"),
                    billing_type: "one-time".into(),
                    quantity,
                    unit_price_minor: unit,
                    line_total_minor: line,
                    delivery_file_key: String::new(),
                    created_at: ts,
                });
            }

            let mut o = Order {
                id: 0,
                store_id: store.id,
                order_number: spec.number.into(),
                // The source `external_orders.status` vocabulary is
                // `'pending'` / `'cancelled'` only — payment flips
                // `payment_status` / `paid_at` alone (spec §9.12).
                status: "pending".into(),
                payment_status: if spec.paid { "paid" } else { "unpaid" }.into(),
                delivery_status: if spec.delivered {
                    "fulfilled"
                } else {
                    "pending"
                }
                .into(),
                currency: store.currency.clone(),
                subtotal_minor: subtotal,
                total_minor: subtotal,
                customer_email: spec.email.into(),
                customer_name: spec.customer.into(),
                paid_at: spec.paid.then(|| ts + Duration::minutes(30)),
                created_at: ts,
                updated_at: ts,
            };
            order_table().create(db, &mut o)?;

            for mut item in lines {
                item.order_id = o.id;
                order_item_table().create(db, &mut item)?;
            }

            // One checkout session per order (the schema's
            // `order_id UNIQUE`): the manual provider, a deterministic
            // 64-hex token hash (the `public_token_hash UNIQUE` column),
            // the source's one-hour expiry (research 01).
            let mut cs = CheckoutSession {
                id: 0,
                store_id: store.id,
                order_id: o.id,
                provider: "manual".into(),
                public_token_hash: image::sha256_hex(
                    format!("myshop:token:{}", spec.number).as_bytes(),
                ),
                status: "created".into(),
                expires_at: ts + Duration::hours(1),
                created_at: ts,
                updated_at: ts,
            };
            checkout_session_table().create(db, &mut cs)?;
        }
        Ok(())
    }

    // ---- deterministic census timestamps (no `Utc::now()` — the census
    // must be identical across machines and runs) ----

    /// The stores' creation timestamp.
    fn stores_ts() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 15)
            .expect("census date")
            .and_hms_opt(9, 0, 0)
            .expect("census time")
    }

    /// The stores' publication + the catalog/theme creation timestamp.
    fn catalog_ts() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 16)
            .expect("census date")
            .and_hms_opt(8, 0, 0)
            .expect("census time")
    }

    /// The seeded order k's timestamp (09:00 + k hours, 2026-11-20).
    fn order_ts(k: i32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 20)
            .expect("census date")
            .and_hms_opt(9u32 + k as u32, 0, 0)
            .expect("census time")
    }
}

/// The `store_products.external_slug` for a product name: lowercased,
/// spaces to dashes (deterministic, unique within a store — the census
/// product names are).
fn slugify(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::models::shop::order;

    #[test]
    fn generate_is_a_no_op_on_the_empty_sentinel() {
        // The `is_connected` early return: the "No Connection" sentinel
        // (an unconfigured site's connect) runs to `Ok(())` without
        // touching any SQL.
        let mut db = Database::empty();
        let mut mock = MockMyshop::new();
        mock.generate(&mut db).expect("no-op generate");
    }

    #[test]
    fn the_census_specs_are_consistent() {
        // The static census content pins the shape the live test asserts
        // (no live socket required): 5 stores, 24 products each, the
        // price progression stays clean two-decimal majors inside the
        // DECIMAL(15,2) / i32-minor pipeline, the order numbers are
        // `ST-` + 12 uppercase hex, and every order item index is within
        // its store's 24 products.
        assert_eq!(STORE_SPECS.len(), 5, "spec §6: five demo stores");
        let theme_keys = ["altura", "sundial", "pepita", "hedgerow", "kinema"];
        // The landing-directory taglines seeded into `stores.tagline`
        // (ticket 16) — pinned per store so a value drift is caught.
        let taglines = [
            "Everyday essentials for a well-kept home.",
            "Small-batch roasts, ground and shipped fresh.",
            "Stationery, paper, and print for the curious.",
            "Tools, soil, and plants for growing things.",
            "Retro film gear and pop-culture collectibles.",
        ];
        for (i, spec) in STORE_SPECS.iter().enumerate() {
            assert_eq!(spec.slug, theme_keys[i], "slug = the theme key");
            assert_eq!(
                spec.tagline, taglines[i],
                "the store's landing-directory tagline (stores.tagline)"
            );
            assert!(
                !spec.tagline.is_empty() && spec.tagline.chars().count() <= 160,
                "the tagline is non-empty and fits the varchar(160) column"
            );
            assert_eq!(spec.products.len(), 24, "24 products per store");
            assert!(!spec.products.is_empty());
            let names: std::collections::HashSet<&str> = spec.products.iter().copied().collect();
            assert_eq!(names.len(), 24, "the product names are unique per store");
            for j in 0..24i32 {
                let minor = spec.price_base_minor + j * spec.price_step_minor;
                let major = price::minor_to_major(minor as i64);
                assert_eq!(
                    price::major_to_minor(major),
                    Some(minor as i64),
                    "the price round-trips exact ×100"
                );
            }
        }
        // Both currencies are present (spec §6: mixed THB/USD).
        let currencies: std::collections::HashSet<&str> =
            STORE_SPECS.iter().map(|s| s.currency).collect();
        assert_eq!(currencies, std::collections::HashSet::from(["THB", "USD"]));

        assert_eq!(ORDER_SPECS.len(), 5, "spec §6: five seeded orders");
        let numbers: std::collections::HashSet<&str> =
            ORDER_SPECS.iter().map(|o| o.number).collect();
        assert_eq!(numbers.len(), 5, "the order numbers are unique");
        for spec in ORDER_SPECS {
            assert_eq!(spec.number.len(), 15, "ST- + 12 chars");
            assert!(spec.number.starts_with(order::ORDER_NUMBER_PREFIX));
            assert!(
                spec.number[3..].chars().all(
                    |c| c.is_ascii_hexdigit() && (c.is_ascii_digit() || c.is_ascii_uppercase())
                ),
                "12 uppercase hex chars"
            );
            assert!(spec.store_index < STORE_SPECS.len());
            for &(idx, _) in spec.items {
                assert!(
                    idx < 24,
                    "the item indexes are within the store's 24 products"
                );
            }
        }
        let paid = ORDER_SPECS.iter().filter(|o| o.paid).count();
        assert!(
            (1..5).contains(&paid),
            "a pending/paid mix: {paid} paid of 5"
        );
    }
}
