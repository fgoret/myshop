//! The shopping cart — the session-bag line store + the totals math
//! (myshop-port ticket 10, spec §3.1 / §4.4).
//!
//! **Storage**: the cart lines live in the OnDisk session bag — module
//! `"shop"`, one key per store slug (`cart_<slug>`, the
//! [`lines_key`]). The store scoping **is** the key: switching `s=`
//! shows that store's lines (the source's per-slug `localStorage`
//! scoping, research 01(a), deliberately ported to the server-side
//! session, spec §9.14). No TTL beyond the session; the lines are
//! `product_id` + `qty` only — prices are re-derived from the catalog
//! at read time (research 01(a): the server trusts nothing the client
//! sent).
//!
//! **Line wire format** (the bag value): `pid:qty,pid:qty,…` in
//! insertion order — a compact string, so the bag's string-shaped
//! values stay the rule (`framework::session_bag`). Malformed entries
//! (non-positive `pid`, out-of-bounds `qty`, a stray segment) are
//! dropped on parse, never an error.
//!
//! **Quantity bounds**: 1–99 (research 01(a)'s `cleanLines` /
//! `addToCart` caps). The bounds are enforced at the action surface
//! (`do_add` clamps to 1–99, `do_remove` clamps to 0–99 where 0
//! removes the line), and re-validated on parse so a hand-edited bag
//! value cannot smuggle a 0 or a 100 through.
//!
//! **Totals**: minor units throughout (spec §5's faithful major/minor
//! split). A line's unit price is `products.price` major →
//! `core::models::shop::price::major_to_minor` (the exact ×100 seam,
//! ticket 06) × qty; the subtotal sums the resolvable lines only. The
//! entry point is [`subtotal_minor`], which the `c=cart` screen renders
//! through `minor_to_major` + the store-currency display, and which
//! ticket 11 (checkout) re-derives at placement.

use common::database::connection::Database;
use common::framework::json::JSon;
use common::framework::session::Session;
use common::misc::logged_in::User as LoggedInUser;

use crate::framework::page::FLASH_TAG;
use crate::framework::request::AppRequest;
use crate::framework::session_bag;
use crate::shop::catalog::{self, Listing};

/// The session module the cart bags under (spec §4.4: the session
/// carries the cart; `"shop"` is the storefront's module bag).
const BAG_MODULE: &str = "shop";

/// The quantity floor (research 01(a): a line's qty is `> 0`).
pub const CART_QTY_MIN: i32 = 1;
/// The quantity ceiling (research 01(a): the source's `min(99, …)` cap —
/// the PoC carries no stock, so the cap is the flat 99).
pub const CART_QTY_MAX: i32 = 99;

/// One cart line: the catalog product + the shopper's quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartLine {
    /// The catalog product's id (`products.id`).
    pub product_id: i32,
    /// The quantity, in [`CART_QTY_MIN`]..=[`CART_QTY_MAX`].
    pub qty: i32,
}

/// The store-scoped bag key (spec §9.14's per-store cart):
/// `cart_<slug>`.
pub fn lines_key(slug: &str) -> String {
    format!("cart_{slug}")
}

/// Serialize the lines to the bag value: `pid:qty,pid:qty,…`, insertion
/// order. An empty cart is `""`.
pub fn serialize_lines(lines: &[CartLine]) -> String {
    lines
        .iter()
        .map(|l| format!("{}:{}", l.product_id, l.qty))
        .collect::<Vec<_>>()
        .join(",")
}

/// Parse a bag value back to lines; a malformed entry is dropped, not
/// an error (the bag is shopper-writable only through the actions, so a
/// bad segment is a stale / hand-edited value — degrade it away). A
/// product may appear only once (research 01(a)'s dedup key = product
/// id): a duplicated `pid` in a hand-edited value keeps its **first**
/// entry.
pub fn parse_lines(raw: Option<&str>) -> Vec<CartLine> {
    let mut out = Vec::new();
    if let Some(s) = raw.filter(|s| !s.trim().is_empty()) {
        for entry in s.split(',') {
            let Some((pid, qty)) = entry.split_once(':') else {
                continue;
            };
            let Ok(pid) = pid.trim().parse::<i32>() else {
                continue;
            };
            let Ok(qty) = qty.trim().parse::<i32>() else {
                continue;
            };
            if pid > 0
                && (CART_QTY_MIN..=CART_QTY_MAX).contains(&qty)
                && !out.iter().any(|l: &CartLine| l.product_id == pid)
            {
                out.push(CartLine {
                    product_id: pid,
                    qty,
                });
            }
        }
    }
    out
}

/// `do_add` without a `qty` param (the source's `addToCart`, research
/// 01(a)): a new line starts at qty 1; an existing line increments,
/// capped at [`CART_QTY_MAX`] (re-adding at the cap is a no-op the
/// shopper sees as "already maxed").
pub fn add_one(lines: &mut Vec<CartLine>, product_id: i32) {
    match lines.iter_mut().find(|l| l.product_id == product_id) {
        Some(l) => l.qty = (l.qty + 1).min(CART_QTY_MAX),
        None => lines.push(CartLine {
            product_id,
            qty: CART_QTY_MIN,
        }),
    }
}

/// `do_add` with a `qty` param (the stepper's set-to-target): clamp the
/// target to the bounds and upsert (a new line lands at the clamped
/// target).
pub fn set_qty(lines: &mut Vec<CartLine>, product_id: i32, target: i32) {
    let qty = target.clamp(CART_QTY_MIN, CART_QTY_MAX);
    match lines.iter_mut().find(|l| l.product_id == product_id) {
        Some(l) => l.qty = qty,
        None => lines.push(CartLine { product_id, qty }),
    }
}

/// `do_remove` with a positive `qty` param (the stepper's set-to-target
/// downward): set the line — **only if it is in the cart** (a remove
/// never creates a line; an absent id is a silent no-op).
pub fn set_qty_if_present(lines: &mut [CartLine], product_id: i32, target: i32) {
    let qty = target.clamp(CART_QTY_MIN, CART_QTY_MAX);
    if let Some(l) = lines.iter_mut().find(|l| l.product_id == product_id) {
        l.qty = qty;
    }
}

/// `do_remove` without a `qty` param (and the stepper's `qty=0`): drop
/// the line; an absent id is a silent no-op.
pub fn remove_line(lines: &mut Vec<CartLine>, product_id: i32) {
    lines.retain(|l| l.product_id != product_id);
}

/// A cart line joined to its store listing (the `c=cart` row source):
/// `listing` is `None` when the product no longer resolves in the
/// store (hidden / delisted / other-store) — the row renders its
/// "unavailable" shape and stays out of the subtotal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLine {
    pub line: CartLine,
    pub listing: Option<Listing>,
}

/// Resolve the bag's lines against the store's visible catalog — one
/// join-free `listing_for_product` round trip per line (the ticket-09
/// catalog seam; the no-DB / no-store degrade answers `None` for every
/// line, the rows' unavailable shape).
pub fn resolve_lines(db: &mut Database, store_id: i32, lines: &[CartLine]) -> Vec<ResolvedLine> {
    lines
        .iter()
        .map(|line| ResolvedLine {
            line: line.clone(),
            listing: catalog::listing_for_product(db, store_id, line.product_id)
                .ok()
                .flatten(),
        })
        .collect()
}

/// One line's total in **minor units**: `major_to_minor(listing.price)
/// × qty` — the single per-line money seam (the `c=cart` row's total
/// cell and the subtotal both derive from it; ticket 11 re-derives the
/// same math at placement). `None` when the line has no resolvable
/// listing or no price (the row renders `–` and stays out of the math).
pub fn line_minor(r: &ResolvedLine) -> Option<i64> {
    let listing = r.listing.as_ref()?;
    listing
        .price
        .and_then(core::models::shop::price::major_to_minor)
        .map(|minor| minor * i64::from(r.line.qty))
}

/// The cart's subtotal in **minor units** (the spec §8 "cart
/// invariants" pin target): the sum of the resolvable lines'
/// [`line_minor`] — a line without a resolvable listing or a price
/// contributes 0.
pub fn subtotal_minor(resolved: &[ResolvedLine]) -> i64 {
    resolved.iter().filter_map(line_minor).sum()
}

/// Read the resolved store's cart lines from the request's session bag
/// (module `"shop"`, key [`lines_key`]); an absent session / key is the
/// empty cart.
pub fn load_lines(req: &AppRequest, slug: &str) -> Vec<CartLine> {
    session_bag::get(req, BAG_MODULE, &lines_key(slug))
        .map_or(Vec::new(), |raw| parse_lines(Some(&raw)))
}

/// Write the store's cart lines back to the session bag (one key per
/// request, so the whole write is one `update` + save), creating the
/// guest session on a first write — and returns the session id (the
/// `Set-Cookie` value that carries the write back to the browser). An
/// optional flash message (the `do_add` unknown-product arm) lands in
/// the framework `flash` bag with the same save (spec §4.4).
pub fn save_cart(req: &AppRequest, slug: &str, lines: &[CartLine], flash: Option<&str>) -> String {
    with_session(req, |s| {
        s.update(
            BAG_MODULE,
            &lines_key(slug),
            Some(JSon::String(serialize_lines(lines))),
        );
        if let Some(msg) = flash {
            s.set_flash_message(FLASH_TAG, msg);
        }
    })
}

/// Save the flash alone (the no-store / no-DB action arm: there is no
/// slug to key the bag under, but the flash still has to ride back to
/// the redirected page).
pub fn save_flash(req: &AppRequest, flash: Option<&str>) -> String {
    with_session(req, |s| {
        if let Some(msg) = flash {
            s.set_flash_message(FLASH_TAG, msg);
        }
    })
}

/// The guest user a first-write session is created under (spec §3.3: no
/// auth — the session carries the cart, nothing identity-shaped is read
/// back from it; the framework `create` seam is user-shaped, so the
/// values are the standing "guest" placeholders).
fn guest_user() -> LoggedInUser {
    LoggedInUser {
        employee_number: "guest".into(),
        full_name: "Guest".into(),
        access_level_code: "1".into(),
        accessible_modules: vec!["shop".into()],
        external_employee: false,
    }
}

/// clone→mutate→save over the request's session, creating a guest
/// session when the request carries no `mshop` cookie; returns the
/// session id. Mirrors the `framework::session_bag` write rule (the
/// write lands on the on-disk file under the request's sessions dir).
fn with_session(req: &AppRequest, mutate: impl FnOnce(&mut Session)) -> String {
    let mut s = match req.session.clone() {
        Some(s) => s,
        None => req.store().create(&guest_user()),
    };
    mutate(&mut s);
    s.save(&req.store());
    s.session_id().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn line(pid: i32, qty: i32) -> CartLine {
        CartLine {
            product_id: pid,
            qty,
        }
    }

    fn listing(pid: i32, price: Option<&str>) -> Listing {
        Listing {
            product_id: pid,
            name: format!("Product {pid}"),
            description: String::new(),
            price: price.map(|p| Decimal::from_str(p).unwrap()),
            billing: None,
            image: None,
            media_id: None,
            media_width: None,
            media_height: None,
            sort_order: 0,
        }
    }

    /// The bag value's wire shape: insertion order, `pid:qty` pairs.
    #[test]
    fn the_line_serialization_round_trips_in_insertion_order() {
        assert_eq!(serialize_lines(&[]), "");
        assert_eq!(serialize_lines(&[line(2, 3), line(1, 1)]), "2:3,1:1");
        assert_eq!(parse_lines(Some("2:3,1:1")), vec![line(2, 3), line(1, 1)]);
        // A round trip keeps the order.
        let lines = vec![line(5, 99), line(1, 1)];
        assert_eq!(parse_lines(Some(&serialize_lines(&lines))), lines);
    }

    /// The parse degrades the malformed entries, not the whole value.
    #[test]
    fn parse_drops_malformed_entries_and_keeps_the_valid_ones() {
        assert_eq!(parse_lines(None), Vec::new());
        assert_eq!(parse_lines(Some("")), Vec::new());
        assert_eq!(parse_lines(Some("  ")), Vec::new());
        // `abc` (bad pid), `2:0` (below the floor), `3:100` (above the
        // cap), a bare `4` (no qty), a trailing comma — all dropped;
        // `1:5` and `4:1` kept in order.
        assert_eq!(
            parse_lines(Some("abc,1:5,2:0,3:100,4,4:1,")),
            vec![line(1, 5), line(4, 1)]
        );
        // A non-numeric pid with a valid shape (`0:5`) is dropped too:
        // the id must be positive.
        assert_eq!(parse_lines(Some("0:5")), Vec::new());
    }

    /// A product may appear only once (the dedup key = product id): a
    /// duplicated `pid` in a hand-edited value keeps its first entry.
    #[test]
    fn parse_keeps_the_first_entry_of_a_duplicated_product() {
        assert_eq!(parse_lines(Some("1:2,1:3")), vec![line(1, 2)]);
        // A malformed duplicate still keeps the first valid entry.
        assert_eq!(parse_lines(Some("1:2,1:200")), vec![line(1, 2)]);
    }

    /// `add_one` — the `do_add` no-`qty` arm: new lines start at 1,
    /// existing lines increment, the cap holds at 99.
    #[test]
    fn add_one_starts_at_one_increments_and_caps_at_ninety_nine() {
        let mut lines = Vec::new();
        add_one(&mut lines, 7);
        assert_eq!(lines, vec![line(7, 1)]);
        add_one(&mut lines, 8);
        add_one(&mut lines, 7);
        assert_eq!(lines, vec![line(7, 2), line(8, 1)], "insertion order kept");
        let mut capped = vec![line(7, CART_QTY_MAX)];
        add_one(&mut capped, 7);
        assert_eq!(capped, vec![line(7, CART_QTY_MAX)], "the cap holds");
    }

    /// The clamps follow the action surface: `do_add` set-to-target
    /// clamps to 1–99; `do_remove` set-to-target clamps to 0–99 (0 is
    /// the remove).
    #[test]
    fn the_target_clamps_follow_the_action_surface() {
        let mut lines = Vec::new();
        set_qty(&mut lines, 1, 0);
        assert_eq!(lines, vec![line(1, 1)], "do_add clamps up to the floor");
        let mut lines = Vec::new();
        set_qty(&mut lines, 1, 100);
        assert_eq!(lines, vec![line(1, 99)], "do_add clamps down to the cap");
        let mut lines = vec![line(1, 3)];
        set_qty(&mut lines, 1, 7);
        assert_eq!(lines, vec![line(1, 7)], "do_add sets the existing line");
        let mut lines = vec![line(1, 3)];
        set_qty_if_present(&mut lines, 2, 5);
        assert_eq!(lines, vec![line(1, 3)], "do_remove never creates a line");
        set_qty_if_present(&mut lines, 1, 0);
        assert_eq!(lines, vec![line(1, 1)], "do_remove clamps to the floor");
        set_qty_if_present(&mut lines, 1, 150);
        assert_eq!(lines, vec![line(1, 99)], "do_remove clamps to the cap");
    }

    /// `remove_line` drops only the named product (the `qty`-absent /
    /// `qty=0` arm); an absent id is a no-op.
    #[test]
    fn remove_line_drops_only_the_named_product() {
        let mut lines = vec![line(1, 2), line(2, 3)];
        remove_line(&mut lines, 2);
        assert_eq!(lines, vec![line(1, 2)]);
        remove_line(&mut lines, 99);
        assert_eq!(lines, vec![line(1, 2)], "absent id: a no-op");
    }

    /// The minor-unit subtotal: the exact ×100 majors × qty, summed over
    /// the resolvable lines only — the spec §8 "totals" pin.
    #[test]
    fn the_subtotal_is_the_minor_unit_sum_over_the_resolved_lines() {
        let resolved = vec![
            ResolvedLine {
                line: line(1, 2),
                listing: Some(listing(1, Some("150.00"))),
            },
            ResolvedLine {
                line: line(2, 3),
                listing: Some(listing(2, Some("8.99"))),
            },
        ];
        // 15000 × 2 + 899 × 3 = 32697.
        assert_eq!(subtotal_minor(&resolved), 32_697);
        // The unavailable arms: no listing, no price — both 0.
        let degraded = vec![
            ResolvedLine {
                line: line(1, 2),
                listing: None,
            },
            ResolvedLine {
                line: line(2, 3),
                listing: Some(listing(2, None)),
            },
        ];
        assert_eq!(subtotal_minor(&degraded), 0);
        assert_eq!(subtotal_minor(&[]), 0);
        // A two-decimal-carrying major: 19.99 × 1 = 1999.
        let single = vec![ResolvedLine {
            line: line(1, 1),
            listing: Some(listing(1, Some("19.99"))),
        }];
        assert_eq!(subtotal_minor(&single), 1999);
    }

    /// The session-bag seam: the key is per-store, the value is the
    /// serialized lines (a live OnDisk store, the `session_bag` test
    /// fixture's shape).
    #[test]
    fn the_cart_round_trips_through_the_session_bag_scoped_per_store() {
        let dir = std::env::temp_dir().join(format!("myshop_cart_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let user = LoggedInUser {
            employee_number: "E001".into(),
            full_name: "Somchai Sample".into(),
            access_level_code: "1".into(),
            accessible_modules: vec!["shop".into()],
            external_employee: false,
        };
        let store = common::framework::session::SessionStore::with_dir(
            common::framework::session::SessionStrategy::OnDisk,
            dir.to_str().unwrap(),
        );
        let mut s = store.create(&user);
        let id = s.session_id().to_string();
        s.save(&store);

        fn req(dir: &str, id: &str) -> AppRequest {
            AppRequest::from_env(
                vec![
                    ("MYSHOP_SESSIONS_DIR".to_string(), dir.to_string()),
                    ("HTTP_COOKIE".to_string(), format!("mshop={id}")),
                ],
                "",
            )
        }
        let dir = dir.to_str().unwrap().to_string();
        // Two stores, two keys: the other store's cart is untouched by
        // this write (the per-slug scoping).
        let r1 = req(&dir, &id);
        save_cart(&r1, "altura", &[line(1, 2)], None);
        let r2 = req(&dir, &id);
        assert_eq!(load_lines(&r2, "altura"), vec![line(1, 2)]);
        assert_eq!(load_lines(&r2, "sundial"), Vec::new(), "no key, no lines");
        save_cart(&r2, "sundial", &[line(25, 1)], None);
        let r3 = req(&dir, &id);
        assert_eq!(
            load_lines(&r3, "altura"),
            vec![line(1, 2)],
            "the first key survives"
        );
        assert_eq!(load_lines(&r3, "sundial"), vec![line(25, 1)]);
    }

    /// The first-write arm: a session-less request (no `mshop` cookie)
    /// gets a guest session created, saved, and its id returned — the
    /// `Set-Cookie` value.
    #[test]
    fn save_without_a_loaded_session_creates_a_guest_session_and_returns_its_id() {
        let dir = std::env::temp_dir().join(format!("myshop_cart_guest_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();
        let req = AppRequest::from_env(vec![("MYSHOP_SESSIONS_DIR".to_string(), dir.clone())], "");
        assert!(req.session.is_none(), "no cookie, no session");
        let id = save_cart(&req, "altura", &[line(1, 1)], None);
        assert_eq!(id.len(), 16, "the framework session id length");
        // The file landed, and a re-read request (the cookie now set)
        // sees the line.
        let follow = AppRequest::from_env(
            vec![
                ("MYSHOP_SESSIONS_DIR".to_string(), dir),
                ("HTTP_COOKIE".to_string(), format!("mshop={id}")),
            ],
            "",
        );
        assert_eq!(
            load_lines(&follow, "altura"),
            vec![line(1, 1)],
            "the guest session carries the cart"
        );
    }

    /// `save_flash` lands the framework flash bag on the saved session
    /// (the one-shot flash: the next load sees it, the next save
    /// without a flash clears it).
    #[test]
    fn save_flash_round_trips_the_flash_bag_one_shot() {
        let dir = std::env::temp_dir().join(format!("myshop_cart_flash_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();
        let req = AppRequest::from_env(vec![("MYSHOP_SESSIONS_DIR".to_string(), dir.clone())], "");
        let id = save_flash(&req, Some("That product is no longer available."));
        let follow = AppRequest::from_env(
            vec![
                ("MYSHOP_SESSIONS_DIR".to_string(), dir.clone()),
                ("HTTP_COOKIE".to_string(), format!("mshop={id}")),
            ],
            "",
        );
        assert_eq!(
            follow
                .session
                .as_ref()
                .and_then(|s| s.get_flash_message(FLASH_TAG)),
            Some("That product is no longer available.".into())
        );
        // The next save (no flash) commits the empty pending flash: the
        // message is gone on the following load.
        let id2 = save_flash(&follow, None);
        assert_eq!(id2, id, "the same session persists");
        let after = AppRequest::from_env(
            vec![
                ("MYSHOP_SESSIONS_DIR".to_string(), dir),
                ("HTTP_COOKIE".to_string(), format!("mshop={id}")),
            ],
            "",
        );
        assert_eq!(
            after
                .session
                .as_ref()
                .and_then(|s| s.get_flash_message(FLASH_TAG)),
            None,
            "the flash is one-shot"
        );
    }

    /// The store-scoping key is the per-slug bag key (the spec §9.14
    /// deviation's seam).
    #[test]
    fn the_lines_key_is_the_per_slug_bag_key() {
        assert_eq!(lines_key("altura"), "cart_altura");
        assert_eq!(lines_key("sundial"), "cart_sundial");
    }

    /// `resolve_lines` on the no-DB sentinel: every line degrades to
    /// the unavailable shape (the rows' "no longer available" arm), in
    /// order.
    #[test]
    fn resolve_lines_degrades_every_line_to_unavailable_without_the_db() {
        let mut db = Database::empty();
        let lines = vec![line(1, 2), line(2, 1)];
        let resolved = resolve_lines(&mut db, 1, &lines);
        assert_eq!(
            resolved,
            vec![
                ResolvedLine {
                    line: line(1, 2),
                    listing: None
                },
                ResolvedLine {
                    line: line(2, 1),
                    listing: None
                }
            ]
        );
        assert_eq!(subtotal_minor(&resolved), 0);
    }

    /// The bag module constant is the storefront module (spec §4.4's
    /// per-module storage).
    #[test]
    fn the_cart_bags_under_the_shop_module() {
        assert_eq!(BAG_MODULE, "shop");
    }
}
