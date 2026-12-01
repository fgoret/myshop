//! The checkout placement — the storefront's only write surface
//! (myshop-port ticket 11, spec §3.1 / §5).
//!
//! **One transaction, three tables.** `do_place` resolves the bag's lines
//! against the *current* catalog (research 01(b): the server trusts nothing
//! the client sent — the major→minor conversion is re-derived at placement
//! from `products.price`), then in one `db.transaction` inserts:
//! - `orders` — fresh-order statuses per spec §9.12 (`pending` / `unpaid` /
//!   `pending` — the `Order::default` shape), the store's currency, the
//!   customer's name/email, the minor-unit `subtotal_minor` / `total_minor`
//!   (the no-payment port: total = subtotal, spec §3.3);
//! - `order_items` — one row per cart line, denormalizing the product name
//!   + the catalog `billing_type` + the minor-unit unit/line prices;
//! - `checkout_sessions` — one row per order (`order_id UNIQUE`),
//!   `provider = 'manual'` (the spec §3.3 re-key), the
//!   `public_token_hash` = the `sha256_hex` of `myshop:token:<order_number>`
//!   (the census shape, ticket 07 — a 64-hex unique value per unique
//!   order number), the source's one-hour `expires_at` (research 01(b)).
//!
//! **Amounts in the i32 pipeline.** `cart::subtotal_minor` is `i64`; the
//! ORM value pipeline is `i32` (the `price.rs` note), so a cart whose
//! lines don't fit answers [`PlaceError::AmountTooLarge`] before any row
//! is written (flash + re-render, the cart stands).
//!
//! **Unresolvable lines** (a product delisted after it landed in the bag)
//! stay in the order at zero price — the row snapshots the cart's
//! "No longer available" shape (ticket 10's display copy, the demo
//! content is English-only, spec §4.5) with the catalog-row's `product_id`
//! reference and the DDL-default `billing_type` — and they contribute 0 to
//! the subtotal, the same seam the cart screen already shows.

use chrono::{Duration, NaiveDateTime};
use common::database::connection::Database;
use common::misc::DbException;

use core::models::shop::checkout_session::{checkout_session_table, CheckoutSession};
use core::models::shop::order::{order_table, random_order_number, Order};
use core::models::shop::order_item::{order_item_table, OrderItem};
use core::models::shop::product_image::sha256_hex;
use core::models::shop::store::Store;

use crate::shop::cart::{self, ResolvedLine};

/// The `order_items.product_name` snapshot for a cart line whose product
/// no longer resolves in the store catalog (ticket 10's "No longer
/// available" row shape).
const UNAVAILABLE_LINE_NAME: &str = "No longer available";

/// The `checkout_sessions` one-hour expiry (research 01(b): the source's
/// Stripe checkout session `expires_at = now + 3600 s`).
const SESSION_LIFETIME: Duration = Duration::hours(1);

/// The `order_items.billing_type` snapshot when the catalog row carries
/// no billing type (the `order_items` DDL default, spec §9.12).
const DEFAULT_BILLING: &str = "one-time";

/// A placement failure the controller can flash: the cart's amounts don't
/// fit the ORM's i32 int pipeline (any line's minor price or the order
/// total above `i32::MAX`), or the transaction itself failed.
#[derive(Debug)]
pub enum PlaceError {
    /// No row was written; the cart stands.
    AmountTooLarge,
    /// The transaction rolled back; the cart stands.
    Db(DbException),
}

/// The customer's email shape check (spec §3.1 "validation: non-empty,
/// email shape"): at most 254 chars (the `orders.customer_email`
/// `varchar(254)` column), no whitespace, exactly one `@` splitting a
/// non-empty local part from a dotted non-empty domain. No MX /
/// provider validation — the PoC carries no auth or mail (spec §3.3).
pub fn valid_email_shape(email: &str) -> bool {
    if email.len() > 254 || email.bytes().any(|b| b.is_ascii_whitespace()) {
        return false;
    }
    let Some((local, domain)) = email.rsplit_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || local.contains('@') {
        return false;
    }
    // A dotted domain: at least two non-empty dot-separated labels.
    let labels = domain.split('.');
    let mut count = 0usize;
    for label in labels {
        if label.is_empty() {
            return false;
        }
        count += 1;
    }
    count >= 2
}

/// The per-line `order_items` snapshot (the placement's money + copy
/// seam): the resolvable lines re-derive the major→minor unit price at
/// the *current* catalog price (research 01(b)'s placement
/// re-validation) and carry the product's name + the catalog's
/// `billing_type` (absent catalog billing → the DDL default
/// `'one-time'`); the unresolvable lines take the zero-price
/// "No longer available" shape. `Err(AmountTooLarge)` when any line's
/// minor price doesn't fit the i32 pipeline — no row is written.
fn item_snapshots(
    resolved: &[ResolvedLine],
    now: NaiveDateTime,
) -> Result<Vec<OrderItem>, PlaceError> {
    let mut items = Vec::with_capacity(resolved.len());
    for r in resolved {
        let (name, billing, unit) = match &r.listing {
            Some(l) => {
                let unit = l
                    .price
                    .and_then(core::models::shop::price::major_to_minor)
                    .ok_or(PlaceError::AmountTooLarge)?;
                (
                    l.name.clone(),
                    l.billing
                        .clone()
                        .unwrap_or_else(|| DEFAULT_BILLING.to_string()),
                    unit,
                )
            }
            None => (UNAVAILABLE_LINE_NAME.into(), DEFAULT_BILLING.to_string(), 0),
        };
        items.push(OrderItem {
            product_id: r.line.product_id,
            product_name: name,
            billing_type: billing,
            quantity: r.line.qty,
            unit_price_minor: i32::try_from(unit).map_err(|_| PlaceError::AmountTooLarge)?,
            line_total_minor: (unit * i64::from(r.line.qty))
                .try_into()
                .map_err(|_| PlaceError::AmountTooLarge)?,
            created_at: now,
            ..OrderItem::default()
        });
    }
    Ok(items)
}

/// Place the resolved store's cart: the one transaction across
/// `orders` + `order_items` + `checkout_sessions` (the module contract).
/// `now` is the caller's single clock read: one timestamp for every row
/// and the `expires_at` arithmetic (the no-DB degrade answers the
/// zero-time shape, the live write answers the request time). Returns
/// the fresh `order_number`.
pub fn place_order(
    db: &mut Database,
    store: &Store,
    resolved: &[ResolvedLine],
    name: &str,
    email: &str,
    now: NaiveDateTime,
) -> Result<String, PlaceError> {
    let items = item_snapshots(resolved, now)?;
    let subtotal =
        i32::try_from(cart::subtotal_minor(resolved)).map_err(|_| PlaceError::AmountTooLarge)?;
    let order_number = random_order_number();
    db.transaction(|db| {
        let mut o = Order {
            store_id: store.id,
            order_number: order_number.clone(),
            currency: store.currency.clone(),
            subtotal_minor: subtotal,
            total_minor: subtotal,
            customer_email: email.into(),
            customer_name: name.into(),
            created_at: now,
            updated_at: now,
            // Spec §9.12: `pending` / `unpaid` / `pending` — the
            // `Order::default` fresh statuses.
            ..Order::default()
        };
        order_table().create(db, &mut o)?;
        for mut item in items {
            item.order_id = o.id;
            order_item_table().create(db, &mut item)?;
        }
        let mut cs = CheckoutSession {
            store_id: store.id,
            order_id: o.id,
            public_token_hash: sha256_hex(format!("myshop:token:{order_number}").as_bytes()),
            expires_at: now + SESSION_LIFETIME,
            created_at: now,
            updated_at: now,
            // `provider = 'manual'` / `status = 'created'` — the
            // re-keyed defaults (spec §3.3, ticket 06).
            ..CheckoutSession::default()
        };
        checkout_session_table().create(db, &mut cs)?;
        Ok(())
    })
    .map(|_| order_number)
    .map_err(PlaceError::Db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shop::cart::CartLine;
    use crate::shop::catalog::Listing;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn listing(pid: i32, price: Option<&str>, billing: Option<&str>) -> Listing {
        Listing {
            product_id: pid,
            name: format!("Product {pid}"),
            description: String::new(),
            price: price.map(|p| Decimal::from_str(p).unwrap()),
            billing: billing.map(str::to_string),
            image: None,
            media_id: None,
            media_width: None,
            media_height: None,
            sort_order: 0,
        }
    }

    fn rline(pid: i32, qty: i32, listing: Option<Listing>) -> ResolvedLine {
        ResolvedLine {
            line: CartLine {
                product_id: pid,
                qty,
            },
            listing,
        }
    }

    fn ts() -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 1)
            .unwrap()
            .and_hms_opt(10, 30, 0)
            .unwrap()
    }

    /// The email shape arms (spec §3.1 validation): the dotted-domain
    /// contract, the `@`-count, the whitespace, the column-width cap.
    #[test]
    fn the_email_shape_pins_the_validation_arms() {
        assert!(valid_email_shape("buyer@example.com"));
        assert!(valid_email_shape("a.b-c_d@sub.domain.co"));
        assert!(!valid_email_shape(""), "empty");
        assert!(!valid_email_shape("no-at-sign"));
        assert!(!valid_email_shape("@example.com"), "empty local part");
        assert!(!valid_email_shape("buyer@"), "empty domain");
        assert!(!valid_email_shape("buyer@example"), "undotted domain");
        assert!(
            !valid_email_shape("buyer@.example.com"),
            "empty first label"
        );
        assert!(!valid_email_shape("buyer@example.com."), "trailing dot");
        assert!(!valid_email_shape("buyer@@example.com"), "two at-signs");
        assert!(!valid_email_shape("buyer @example.com"), "whitespace");
        assert!(
            !valid_email_shape(&("a".repeat(250) + "@b.co")),
            "the 254 cap"
        );
        assert!(
            valid_email_shape(&("a".repeat(249) + "@b.co")),
            "exactly 254 is in"
        );
    }

    /// The item snapshot seam: the current-catalog major→minor prices,
    /// the catalog billing, the zero-price unavailable shape (the
    /// product reference stays — the bag's line is what stands).
    #[test]
    fn the_item_snapshots_re_derive_the_prices_and_snapshot_the_catalog() {
        let now = ts();
        let items = item_snapshots(
            &[
                rline(1, 3, Some(listing(1, Some("19.99"), Some("one-time")))),
                rline(2, 1, Some(listing(2, Some("0.00"), Some("free")))),
                // Catalog billing absent → the DDL default `one-time`.
                rline(3, 2, Some(listing(3, Some("8.50"), None))),
                // The unavailable shape: zero price, the display copy,
                // the bag's product reference.
                rline(4, 2, None),
            ],
            now,
        )
        .expect("the census-shape amounts fit");
        assert_eq!(items.len(), 4);
        assert_eq!(
            items[0],
            OrderItem {
                id: 0,
                order_id: 0,
                product_id: 1,
                product_name: "Product 1".into(),
                billing_type: "one-time".into(),
                quantity: 3,
                unit_price_minor: 1999,
                line_total_minor: 5997,
                delivery_file_key: String::new(),
                created_at: now,
            }
        );
        assert_eq!(
            items[1].unit_price_minor, 0,
            "the 0.00 major is the 0 minor"
        );
        assert_eq!(items[1].billing_type, "free", "the catalog billing wins");
        assert_eq!(
            (items[2].unit_price_minor, items[2].line_total_minor),
            (850, 1700)
        );
        assert_eq!(
            items[2].billing_type, "one-time",
            "absent billing → the DDL default"
        );
        assert_eq!(items[3].product_id, 4, "the bag's reference stays");
        assert_eq!(items[3].product_name, UNAVAILABLE_LINE_NAME);
        assert_eq!(items[3].billing_type, "one-time");
        assert_eq!(
            (
                items[3].quantity,
                items[3].unit_price_minor,
                items[3].line_total_minor
            ),
            (2, 0, 0)
        );
        assert!(
            items.iter().all(|i| i.created_at == now),
            "the single clock read lands on every row"
        );
    }

    /// A three-decimal major (an unrepresentable minor price) is the
    /// `AmountTooLarge`-family error — no row is written for it.
    #[test]
    fn the_unconvertible_price_is_the_amount_error() {
        let items = item_snapshots(&[rline(1, 1, Some(listing(1, Some("1.999"), None)))], ts());
        assert!(matches!(items, Err(PlaceError::AmountTooLarge)));
    }

    /// `place_order` on the no-DB sentinel: the transaction is a
    /// no-op-success (the `Database::empty` degrade — the same shape the
    /// cart's fetch seams rely on), the fresh order number's shape, and
    /// nothing observable beyond the returned key.
    #[test]
    fn the_no_db_place_degrades_to_the_fresh_number_shape() {
        let mut db = Database::empty();
        let store = Store {
            id: 1,
            currency: "THB".into(),
            ..Store::default()
        };
        let n = place_order(
            &mut db,
            &store,
            &[rline(
                1,
                1,
                Some(listing(1, Some("150.00"), Some("one-time"))),
            )],
            "Buyer",
            "buyer@example.com",
            ts(),
        )
        .expect("the no-DB transaction succeeds like every no-DB write");
        assert_eq!(n.len(), 15, "ST- + 12 hex: {n}");
        assert!(n.starts_with("ST-"));
    }
}
