//! The storefront's store-scoped product-listing fetch (myshop-port
//! ticket 09, spec §3.1) — the one read seam every listing screen goes
//! through: `store_products` ⋈ `products` (the listing join),
//! `is_visible = 1`, `sort_order` ordering, the optional search `LIKE`
//! condition, and the product → media resolution (the `storefront_media`
//! left join off the `products.image` `storefront-media:<id>` reference,
//! spec §5 note / research 01(c)).
//!
//! **Search semantics** (spec §3.1 + research 01(d)): a SQL `LIKE` over
//! `name` + `description`, store-scoped by the join. Case and diacritic
//! behaviour is the schema's collation: the DDL's `character set utf8`
//! default collation (`utf8_general_ci`) is case- **and**
//! diacritic-insensitive for `LIKE`, which is the port's deliberate
//! improvement over the source's client-side diacritic-sensitive match
//! (research 01(d) "port-relevant default"). The user query is
//! literal-substring-escaped in two layers (see
//! [`like_pattern`]): its `LIKE` metacharacters (`%`, `_`, `\`) are
//! backslash-escaped for the `LIKE` pattern, and the whole result is
//! `qs`-escaped for the SQL string literal, so the match stays the
//! source's in-memory substring semantics rather than a glob.

use rust_decimal::Decimal;

use common::database::connection::Database;
use common::misc::DbException;

/// The resolved prefix length of the `products.image` reference
/// (`"storefront-media:"` is 17 characters) — `substring(p.image, 18)`
/// is the media row id (spec §5 note; pinned by
/// `core::models::shop::product::image_reference_id`).
const IMAGE_REF_PREFIX_LEN: i32 = 18;

/// One visible store listing: the product's fields + the joined
/// `storefront_media` dimensions (the product → image reference, spec §5
/// note) + the listing's `sort_order`. The listing screens render from
/// this single row shape (no follow-up joins).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The catalog product's id (the `c=product&id` address).
    pub product_id: i32,
    /// The product display name (`''` when the source column is NULL).
    pub name: String,
    /// The product description.
    pub description: String,
    /// The price in major units, `None` when the source column is NULL.
    pub price: Option<Decimal>,
    /// The billing type at the catalog row (the `order_items.billing_type`
    /// snapshot source at placement — ticket 11; `None` when the source
    /// column is NULL).
    pub billing: Option<String>,
    /// The raw `products.image` value (`storefront-media:<id>` or NULL).
    pub image: Option<String>,
    /// The resolved media row id, `None` when the reference is absent or
    /// dangling.
    pub media_id: Option<i32>,
    /// The media row's pixel width / height (the `<img>` attributes,
    /// research 01(c)'s kept part of the source's hero-srcset machinery).
    pub media_width: Option<i32>,
    pub media_height: Option<i32>,
    /// The listing's storefront sort position.
    pub sort_order: i32,
}

/// The `LIKE` literal *content* for a user query (the exact text that
/// goes inside the surrounding `'…'` of the SQL literal) — the
/// substring semantics of the source's client-side match, carried
/// through SQL in two escape layers:
///
/// 1. **`LIKE`-pattern layer**: `%` + the query + `%`, with the query's
///    `LIKE` metacharacters (`%`, `_`) and the escape character (`\`)
///    prefixed by a backslash so they match literally, not as
///    wildcards (the MySQL default `ESCAPE` is `\`).
/// 2. **SQL-literal layer**: the framework `qs` (Stuff.qs) rules on the
///    result — each backslash the first layer emitted is doubled so the
///    SQL string parse yields exactly the first layer's pattern.
///
/// A user `\` therefore lands as four backslashes in the SQL text: two
/// for the `LIKE` pattern, doubled again for the SQL literal.
pub fn like_pattern(q: &str) -> String {
    let mut pattern = String::with_capacity(q.len() + 2);
    pattern.push('%');
    for c in q.chars() {
        match c {
            '%' | '_' | '\\' => {
                pattern.push('\\');
                pattern.push(c);
            }
            _ => pattern.push(c),
        }
    }
    pattern.push('%');
    common::framework::stuff::qs(&pattern)
}

/// The listing query (spec §3.1: the visible listings in `sort_order`;
/// the optional `q` adds the store-scoped `LIKE` over `name` +
/// `description`; the optional `product_id` narrows to one product —
/// the detail page). The SQL is pinned byte-for-byte by the tests
/// below (the spec §8 "search SQL" unit pin).
pub fn listings_sql(store_id: i32, q: Option<&str>, product_id: Option<i32>) -> String {
    let mut sql = format!(
        "select p.id, coalesce(p.name, ''), p.description, p.price, p.image, \
         p.billing, m.id, m.width, m.height, sp.sort_order \
         from store_products sp \
         join products p on p.id = sp.product_id \
         left join storefront_media m \
           on p.image like 'storefront-media:%' \
           and m.id = cast(substring(p.image, {IMAGE_REF_PREFIX_LEN}) as unsigned) \
         where sp.store_id = {store_id} and sp.is_visible = 1"
    );
    if let Some(pid) = product_id {
        sql.push_str(&format!(" and p.id = {pid}"));
    }
    if let Some(query) = q.filter(|s| !s.trim().is_empty()) {
        let pat = like_pattern(query);
        sql.push_str(&format!(
            " and (p.name like '{pat}' or p.description like '{pat}')"
        ));
    }
    sql.push_str(" order by sp.sort_order, p.id");
    sql
}

/// The store's visible listings in `sort_order` order (the home's
/// "All products" tab; the home featured grid takes the first 8 off this
/// same list — research 01(e)'s photo-first ordering is identical at the
/// census volume, where every product carries a photo).
pub fn visible_listings(db: &mut Database, store_id: i32) -> Result<Vec<Listing>, DbException> {
    fetch(db, store_id, None, None)
}

/// The store's search hit (spec §3.1 `c=search`): the visible listings
/// whose `name` or `description` contains `q` (the collation's
/// case/diacritic-insensitive `LIKE`); an empty / whitespace `q` is the
/// full listing (the source's `find("")` = everything).
pub fn search_listings(
    db: &mut Database,
    store_id: i32,
    q: &str,
) -> Result<Vec<Listing>, DbException> {
    fetch(db, store_id, Some(q), None)
}

/// One product's listing in a store (the `c=product&id` detail screen):
/// `Ok(None)` when the product is absent, not listed, or hidden.
pub fn listing_for_product(
    db: &mut Database,
    store_id: i32,
    product_id: i32,
) -> Result<Option<Listing>, DbException> {
    Ok(fetch(db, store_id, None, Some(product_id))?
        .into_iter()
        .next())
}

fn fetch(
    db: &mut Database,
    store_id: i32,
    q: Option<&str>,
    product_id: Option<i32>,
) -> Result<Vec<Listing>, DbException> {
    let sql = listings_sql(store_id, q, product_id);
    let rows = db.query(&sql, 0)?;
    Ok(rows
        .into_iter()
        .map(|r| Listing {
            product_id: r.get_int(1, 0),
            name: r.get_string(2, ""),
            description: r.get_string(3, ""),
            price: r.opt_decimal(4),
            billing: r.opt_string(6).map(str::to_string),
            image: r.opt_string(5).map(str::to_string),
            media_id: r.opt_int(7),
            media_width: r.opt_int(8),
            media_height: r.opt_int(9),
            sort_order: r.get_int(10, 0),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spec §8 "search SQL" unit pin: the join, the visibility
    /// filter, the media left join off the reference, the ordering, and
    /// the three arms (no condition / one product / the `LIKE`).
    #[test]
    fn the_listing_sql_pins_the_join_visibility_and_ordering() {
        assert_eq!(
            listings_sql(1, None, None),
            "select p.id, coalesce(p.name, ''), p.description, p.price, p.image, \
             p.billing, m.id, m.width, m.height, sp.sort_order \
             from store_products sp \
             join products p on p.id = sp.product_id \
             left join storefront_media m \
               on p.image like 'storefront-media:%' \
               and m.id = cast(substring(p.image, 18) as unsigned) \
             where sp.store_id = 1 and sp.is_visible = 1 \
             order by sp.sort_order, p.id"
        );
    }

    #[test]
    fn the_detail_sql_narrows_to_the_one_product() {
        assert_eq!(
            listings_sql(1, None, Some(7)),
            "select p.id, coalesce(p.name, ''), p.description, p.price, p.image, \
             p.billing, m.id, m.width, m.height, sp.sort_order \
             from store_products sp \
             join products p on p.id = sp.product_id \
             left join storefront_media m \
               on p.image like 'storefront-media:%' \
               and m.id = cast(substring(p.image, 18) as unsigned) \
             where sp.store_id = 1 and sp.is_visible = 1 and p.id = 7 \
             order by sp.sort_order, p.id"
        );
    }

    #[test]
    fn the_search_sql_pins_the_like_over_name_and_description() {
        assert_eq!(
            listings_sql(2, Some("roasts"), None),
            "select p.id, coalesce(p.name, ''), p.description, p.price, p.image, \
             p.billing, m.id, m.width, m.height, sp.sort_order \
             from store_products sp \
             join products p on p.id = sp.product_id \
             left join storefront_media m \
               on p.image like 'storefront-media:%' \
               and m.id = cast(substring(p.image, 18) as unsigned) \
             where sp.store_id = 2 and sp.is_visible = 1 \
             and (p.name like '%roasts%' or p.description like '%roasts%') \
             order by sp.sort_order, p.id"
        );
    }

    /// An empty / whitespace-only `q` takes the full listing (the
    /// source's `find("")` = everything) — no `LIKE` condition is
    /// emitted.
    #[test]
    fn an_empty_query_is_the_full_listing() {
        assert_eq!(listings_sql(1, Some(""), None), listings_sql(1, None, None));
        assert_eq!(
            listings_sql(1, Some("   "), None),
            listings_sql(1, None, None)
        );
    }

    /// The literal-substring contract: the user's `q` is quoted with the
    /// framework `qs` rules and its `LIKE` metacharacters escaped, so
    /// `%` / `_` / `\` in the query are matched literally, not as
    /// wildcards or escapes.
    #[test]
    fn like_patterns_escape_the_metacharacters_and_quotes() {
        assert_eq!(like_pattern("lamp"), r#"%lamp%"#);
        // Two layers: the `LIKE` escape prefix is itself `\`-doubled for
        // the SQL literal, so `%` / `_` land as `\\%` / `\\_`.
        assert_eq!(like_pattern("100%"), r#"%100\\%%"#);
        assert_eq!(like_pattern("x_y"), r#"%x\\_y%"#);
        // A user backslash: `\\` in the `LIKE` pattern, `\\\\` in the
        // SQL text.
        assert_eq!(like_pattern("a\\b"), r#"%a\\\\b%"#);
        assert_eq!(like_pattern("a'b"), r#"%a\'b%"#);
    }

    /// The no-DB degrade seam: the "No Connection" sentinel answers an
    /// empty listing without error (the screens render their empty
    /// state, never a 500).
    #[test]
    fn the_fetch_degrades_to_empty_on_the_no_conn_sentinel() {
        let mut db = Database::empty();
        assert_eq!(visible_listings(&mut db, 1).unwrap(), Vec::<Listing>::new());
        assert_eq!(
            search_listings(&mut db, 1, "lamp").unwrap(),
            Vec::<Listing>::new()
        );
        assert_eq!(listing_for_product(&mut db, 1, 7).unwrap(), None);
    }
}
