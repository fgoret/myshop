//! The office product CRUD — the store's listing read seam, the product
//! form's validation, and the create / update / delete write paths
//! (myshop-port ticket 13, spec §3.2 / §5).
//!
//! **The listing read** (`listings`): `store_products` ⋈ `products` for
//! the resolved store, **no `is_visible` filter** (the office manages
//! hidden listings too — the storefront's catalog seam filters its own),
//! in `sort_order` order, the ADR-0010 chunk-shaped fetch
//! (`limit {offset}, 50` — never fetch-all-then-slice). The image
//! thumbnail resolves the `products.image` `storefront-media:<id>`
//! reference against `storefront_media` (the catalog seam's join shape,
//! spec §5 note), excluding soft-deleted media rows (`deleted_at`
//! non-null): the office's list shows no thumbnail for a delisted
//! image, while the storefront's already-pinned `c=media` URL keeps
//! serving (the media route doesn't read `deleted_at`).
//!
//! **Create** (spec §3.2: create also generates the placeholder image
//! row in `storefront_media`): one `db.transaction` across
//! `products` → `storefront_media` → the `products.image` reference
//! write-back → `store_products`. The placeholder PNG's bytes are
//! re-derived on demand from the row's `storage_key` by the core
//! generator — `core::models::shop::product_image` (the ticket-09 seam
//! the storefront `c=media` route serves through; the same generator
//! the census pins, so the stored `sha256` / `byte_size` / dimension
//! pins stay authoritative). The "share vs duplicate" call the ticket
//! question left open is settled by that seam: **share** — `core`
//! carries the generator, `office` consumes it.
//!
//! **The storage-key scheme**: `media/<slug>/office-<product id>.png`
//! (the census's `media/<slug>/product-NN.png` shape, the `office-`
//! segment keeping created keys out of the census's `NN` space; the
//! global auto-increment product id makes the key UNIQUE across the
//! table's `storage_key` constraint).
//!
//! **Update**: the product fields (`name`, `description`, `price`) +
//! the listing fields (`is_visible`, `sort_order`, the `seo_title` /
//! `seo_description` denormalizations the census keeps in step), one
//! transaction. The product's media row stands untouched (the image
//! follows the key it was generated for).
//!
//! **Delete**: the `store_products` row + the `products` row go; the
//! media row takes the schema's soft-delete marker (`deleted_at`) —
//! the row stays, so an already-pinned `c=media` URL keeps serving
//! (spec §5's `deleted_at` semantics; seeded order items are
//! unaffected — they denormalize the name).
//!
//! **Validation** (spec §3.2: non-empty name, price ≥ 0): the localized
//! error list in field order (the joined flash reads top to bottom, the
//! ticket-12 seam). `price` is the major-unit `DECIMAL(15,2)` value
//! (spec §5) — required, numeric, non-negative; the minor-unit pipeline
//! (`core::models::shop::price`) stays the checkout's concern.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::framework::language::Language;
use common::misc::DbException;
use core::models::shop::product::{image_reference, image_reference_id, product_table, Product};
use core::models::shop::product_image::{
    product_image_bytes, sha256_hex, PNG_HEIGHT, PNG_MIME, PNG_WIDTH,
};
use core::models::shop::store::Store;
use core::models::shop::store_product::{store_product_table, StoreProduct};
use core::models::shop::storefront_media::{storefront_media_table, StorefrontMedia, SLOT_PRODUCT};
use rust_decimal::Decimal;

use crate::framework::i18n::t;
use crate::framework::request::media_file_path;

/// The resolved prefix length of the `products.image` reference
/// (`"storefront-media:"` is 17 characters) — the catalog seam's join
/// constant (the `substring(p.image, 18)` media row id, spec §5 note;
/// pinned by `core::models::shop::product::image_reference_id`).
const IMAGE_REF_PREFIX_LEN: i32 = 18;

/// The office list's table columns (the dynamic-table `colspan`):
/// product, price, visible, sort, actions.
pub const LIST_COLUMNS: u32 = 5;

/// The dynamic-table container id (the ADR-0010 contract: the selector
/// form's `hx-target`, the sentinel's self-replace target, and the
/// row's delete-form `hx-target` all address this container).
pub const LIST_CONTAINER: &str = "product-list";

/// One office listing: the `store_products` row's fields + the joined
/// `products` fields + the resolved thumbnail media row id. The list
/// screen renders from this single row shape (no follow-up joins).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficeListing {
    /// The listing's id (the `do_new` / `do_save` / `do_delete`
    /// `id=` address).
    pub listing_id: i32,
    /// The catalog product's id.
    pub product_id: i32,
    /// The product display name (`''` when the source column is NULL).
    pub name: String,
    /// The product description.
    pub description: String,
    /// The price in major units, `None` when the source column is NULL.
    pub price: Option<Decimal>,
    /// The listing's storefront visibility.
    pub is_visible: bool,
    /// The listing's storefront sort position.
    pub sort_order: i32,
    /// The resolved thumbnail media row id, `None` when the product
    /// carries no live (non-`deleted_at`) `storefront_media` row.
    pub media_id: Option<i32>,
}

/// The listing query (spec §3.2's `c=products` — the store's products,
/// visible or not, in `sort_order`): the join, the thumbnail media
/// left join (the catalog seam's shape + the soft-delete exclusion),
/// the ordering, the ADR-0010 chunk-shaped `limit`. The SQL is pinned
/// byte-for-byte by the tests below.
pub fn listings_sql(store_id: i32, offset: usize, count: usize) -> String {
    format!(
        "select sp.id, sp.product_id, sp.is_visible, sp.sort_order, \
         coalesce(p.name, ''), p.description, p.price, m.id \
         from store_products sp \
         join products p on p.id = sp.product_id \
         left join storefront_media m \
           on p.image like 'storefront-media:%' \
           and m.id = cast(substring(p.image, {IMAGE_REF_PREFIX_LEN}) as unsigned) \
           and m.deleted_at is null \
         where sp.store_id = {store_id} \
         order by sp.sort_order, sp.id \
         limit {offset}, {count}"
    )
}

/// The store's office listings — the `[offset, offset + count)` chunk
/// (the list screen's chunk-0 fetch and the ADR-0010 chunk requests).
/// The no-DB "No Connection" sentinel degrades to the empty chunk
/// (the screen renders its empty state, never a 500).
pub fn listings(
    db: &mut Database,
    store_id: i32,
    offset: usize,
    count: usize,
) -> Result<Vec<OfficeListing>, DbException> {
    let sql = listings_sql(store_id, offset, count);
    let rows = db.query(&sql, 0)?;
    Ok(rows
        .into_iter()
        .map(|r| OfficeListing {
            listing_id: r.get_int(1, 0),
            product_id: r.get_int(2, 0),
            is_visible: r.get_boolean(3),
            sort_order: r.get_int(4, 0),
            name: r.get_string(5, ""),
            description: r.get_string(6, ""),
            price: r.opt_decimal(7),
            media_id: r.opt_int(8),
        })
        .collect())
}

/// One office listing + its product, by the `store_products` row id,
/// scoped to the resolved store (a listing of another store is absent —
/// the `do_new` / `do_save` / `do_delete` `id=` addresses). `Ok(None)`
/// when the id is unknown or is another store's listing; `Err` when the
/// listing
/// stands but its product row is gone (a data-shape error the caller
/// degrades with its generic arm).
pub fn find_listing(
    db: &mut Database,
    store_id: i32,
    listing_id: i32,
) -> Result<Option<(StoreProduct, Product)>, DbException> {
    let sp = match StoreProduct::find(db, listing_id, &HashSet::new())? {
        Some(sp) if sp.store_id == store_id => sp,
        _ => return Ok(None),
    };
    let p = Product::find(db, sp.product_id, &HashSet::new())?
        .ok_or_else(|| DbException::new("the listing points at a missing product"))?;
    Ok(Some((sp, p)))
}

/// The `storefront_media.storage_key` of an office-created product's
/// placeholder image: `media/<slug>/office-<product id>.png` (the
/// census's `media/<slug>/product-NN.png` shape — the `office-` segment
/// keeps the created keys out of the census's `NN` space; the global
/// auto-increment product id keeps the table-wide UNIQUE
/// `storage_key` intact).
pub fn office_storage_key(slug: &str, product_id: i32) -> String {
    format!("media/{slug}/office-{product_id}.png")
}

/// The media row's `original_name` (the storage key's file segment).
pub fn office_original_name(product_id: i32) -> String {
    format!("office-{product_id}.png")
}

/// The product form's values (spec §3.2's editable set): the product's
/// `name` / `description` / `price` + the listing's `is_visible` /
/// `sort_order`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProductValues {
    pub name: String,
    pub description: String,
    /// The price input's raw text (major units, the `DECIMAL(15,2)`
    /// shape) — validation parses it; the save's `Decimal` is the
    /// caller's (the field-order error check precedes the parse).
    pub price: String,
    pub is_visible: bool,
    pub sort_order: i32,
    /// The product's current picture's media id — the edit form's
    /// thumbnail source (product-media ticket 03), resolved from the
    /// product's `storefront-media:` reference by [`ProductValues::of`].
    /// Not a form field: the form screen's render context; `None` on
    /// the create arm + the POSTed-values re-prefill.
    pub media_id: Option<i32>,
}

impl ProductValues {
    /// The edit prefill: the product's current fields (the major price
    /// as its two-decimal text) + the listing's current visibility /
    /// order + the current picture's media id (ticket 03's thumbnail).
    pub fn of(product: &Product, listing: &StoreProduct) -> Self {
        Self {
            name: product.name.clone().unwrap_or_default(),
            description: product.description.clone(),
            price: product.price.map(|d| d.to_string()).unwrap_or_default(),
            is_visible: listing.is_visible,
            sort_order: listing.sort_order,
            media_id: product.image.as_deref().and_then(image_reference_id),
        }
    }
}

/// The `sort_order` input's parse: a non-negative integer, `0` for the
/// absent / non-numeric / negative arms (the source DDL's
/// `CHECK (sort_order BETWEEN 0 AND 4294967295)` — the ticket's
/// validation set is name + price; a bad order degrades to the DDL
/// default rather than a flash error).
pub fn parse_sort_order(raw: &str) -> i32 {
    raw.trim().parse::<i32>().unwrap_or(0).max(0)
}

/// The form's validation — the localized error list in field order
/// (empty = valid; the caller trims the values, the ticket-12 seam).
pub fn validate(lang: Language, v: &ProductValues) -> Vec<String> {
    let mut errors = Vec::new();
    if v.name.is_empty() {
        errors.push(t(lang, "Product name is required.", "กรุณาระบุชื่อสินค้า").to_string());
    }
    if v.price.is_empty() {
        errors.push(t(lang, "Price is required.", "กรุณาระบุราคา").to_string());
    } else {
        match v.price.parse::<Decimal>() {
            Ok(p) if p < Decimal::ZERO => {
                errors.push(
                    t(
                        lang,
                        "Price must be zero or more.",
                        "ราคาต้องเป็นศูนย์หรือมากกว่า",
                    )
                    .to_string(),
                );
            }
            Err(_) => {
                errors.push(t(lang, "Price must be a number.", "ราคาต้องเป็นตัวเลข").to_string());
            }
            _ => {}
        }
    }
    errors
}

/// The validated + normalized picture upload (product-media ticket 03,
/// spec §2.3): the stored file's bytes — the center-crop-to-fill 640×480
/// PNG re-encode the controller's validation produced — the client's
/// file name (the media row's `original_name` pin), and the media root
/// the file lands under (ticket 02's resolution; the controller's
/// validation rejected an upload without a resolvable root, so the
/// field is always present).
pub struct PictureUpload {
    /// The stored file's bytes — the row's `sha256` / `byte_size` pins'
    /// source (the file on disk is the authoritative copy).
    pub bytes: Vec<u8>,
    /// The client's file name (the `original_name` pin).
    pub original_name: String,
    /// The media root the picture file lands under — the
    /// `<root>/<slug>/<file>` join's root (ticket 02).
    pub media_root: String,
}

/// The picture file's write (product-media ticket 03's write order,
/// both arms): the slug directory is created on first write
/// (`create_dir_all`), the resized bytes land at `path`. A failed
/// write removes any partial file — the pins and the disk never
/// disagree.
pub(crate) fn write_picture_file(path: &Path, bytes: &[u8]) -> Result<(), DbException> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| {
            DbException::new(format!(
                "the media directory {} could not be created: {e}",
                dir.display()
            ))
        })?;
    }
    std::fs::write(path, bytes).map_err(|e| {
        let _ = std::fs::remove_file(path);
        DbException::new(format!(
            "the picture file {} could not be written: {e}",
            path.display()
        ))
    })?;
    Ok(())
}

/// The rollback unlink (product-media ticket 03's write order): a
/// written picture file whose transaction then failed goes — the pins
/// and the disk never disagree. `None` (no upload, or nothing written
/// yet) unlinks nothing; the caller's write order supplies the path
/// (the create arm's is known only inside its transaction, the edit
/// arm's caller writes the file before it). Best-effort — the unlink's
/// own failure is not an error worth surfacing; the caller flashes the
/// save failure regardless.
pub(crate) fn unlink_written_picture(path: Option<PathBuf>) {
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
}

/// The existing product's picture file path (product-media ticket 03's
/// update arm): the product's `storefront-media:<id>` reference → the
/// media row's `storage_key` → [`media_file_path`] under `media_root`
/// (both storage-key shapes resolve — the census's `product-NN.png` and
/// the office's `office-<id>.png`; a census-seeded product receives its
/// picture at its own key's path). `Ok(None)` when the product carries
/// no media reference, the row is missing, or the key is malformed —
/// the caller's generic form-error arm (no resolvable file, no pin
/// update: the pins and the disk never disagree).
pub fn upload_picture_path(
    db: &mut Database,
    product: &Product,
    media_root: &str,
) -> Result<Option<PathBuf>, DbException> {
    let Some(media_id) = product.image.as_deref().and_then(image_reference_id) else {
        return Ok(None);
    };
    let Some(media) = StorefrontMedia::find(db, media_id, &HashSet::new())? else {
        return Ok(None);
    };
    Ok(media_file_path(media_root, &media.storage_key))
}

/// The create write (spec §3.2 + §5: the office writes `products`,
/// `store_products`, `storefront_media`): one transaction across the
/// product row → the placeholder media row → the `products.image`
/// reference write-back → the listing row. Returns the fresh
/// `store_products` row id (the screen's flash-copy source is the
/// caller's; the id is the pin's address).
///
/// `upload` (product-media ticket 03): the validated picture — the
/// placeholder media row becomes the uploaded-bytes row (the same row
/// shape, the uploaded pins) and the picture file lands at the key's
/// path under the upload's media root. The product id is fresh, so the
/// key — and the file's path — is only known inside the transaction;
/// a failed transaction unlinks the written file (the pins and the
/// disk never disagree).
pub fn create(
    db: &mut Database,
    store: &Store,
    v: &ProductValues,
    price: Decimal,
    now: NaiveDateTime,
    upload: Option<&PictureUpload>,
) -> Result<i32, DbException> {
    // The written picture file's path (ticket 03): the transaction's
    // failure unlinks it — a rolled-back transaction never leaves the
    // file behind.
    let mut written: Option<PathBuf> = None;
    let result = db.transaction(|db| {
        let mut p = Product {
            name: Some(v.name.clone()),
            description: v.description.clone(),
            price: Some(price),
            // The census's listing shape: the one-time billing default
            // (spec §5's `billing` values; the order-item snapshot the
            // checkout reads).
            billing: Some("one-time".into()),
            created_at: Some(now),
            updated_at: Some(now),
            ..Product::default()
        };
        product_table().create(db, &mut p)?;

        // The media row — the placeholder's pins without a picture,
        // the uploaded bytes' pins with one (ticket 03: the same row
        // shape, the uploaded pins). The placeholder's bytes are
        // re-derived on demand from the storage key by the core
        // generator (the census pins the same seam), so the pins stay
        // authoritative either way.
        let storage_key = office_storage_key(&store.store_slug, p.id);
        let mut media = StorefrontMedia {
            store_id: store.id,
            slot: SLOT_PRODUCT.into(),
            storage_key: storage_key.clone(),
            original_name: office_original_name(p.id),
            mime_type: PNG_MIME.into(),
            byte_size: 0,
            width: PNG_WIDTH as i32,
            height: PNG_HEIGHT as i32,
            sha256: String::new(),
            alt_text: v.name.clone(),
            created_at: now,
            updated_at: now,
            ..StorefrontMedia::default()
        };
        if let Some(upload) = upload {
            // The upload's file write (ticket 03's write order): the
            // resized bytes land at the key's path under the media
            // root (the slug directory created on first write).
            let path =
                media_file_path(upload.media_root.as_str(), &storage_key).ok_or_else(|| {
                    DbException::new("the office storage key does not resolve to a picture file")
                })?;
            write_picture_file(&path, &upload.bytes)?;
            written = Some(path);
            media.byte_size = upload.bytes.len() as i32;
            media.sha256 = sha256_hex(&upload.bytes);
            media.original_name = upload.original_name.clone();
        } else {
            let bytes = product_image_bytes(&storage_key);
            media.byte_size = bytes.len() as i32;
            media.sha256 = sha256_hex(&bytes);
        }
        storefront_media_table().create(db, &mut media)?;

        // The product's image reference points at the fresh media row
        // (spec §5 note — the reference, not the storage key).
        p.image = Some(image_reference(media.id));
        p.updated_at = Some(now);
        product_table().update(db, &mut p)?;

        let mut sp = StoreProduct {
            store_id: store.id,
            product_id: p.id,
            is_visible: v.is_visible,
            sort_order: v.sort_order,
            // The office carries no slug surface: the nullable
            // `external_slug` stays absent (the app-level composite
            // unique's slug arm is NULL-tolerant, the source's shape).
            external_slug: None,
            seo_title: v.name.clone(),
            seo_description: v.description.clone(),
            created_at: now,
            updated_at: now,
            ..StoreProduct::default()
        };
        let err = sp.validate(db)?;
        if !err.is_empty() {
            return Err(DbException::new(format!(
                "the fresh listing violates a composite unique: {err:?}"
            )));
        }
        store_product_table().create(db, &mut sp)?;
        Ok(sp.id)
    });
    if result.is_err() {
        // The transaction failed: the written picture file goes — the
        // pins and the disk never disagree.
        unlink_written_picture(written);
    }
    result
}

/// The update write (spec §3.2: on update, write the product + listing
/// fields): one transaction across the product row (`name` /
/// `description` / `price`) and the listing row (`is_visible` /
/// `sort_order` + the seo denormalizations). The product's media row
/// stands untouched.
///
/// `upload` (product-media ticket 03): the validated picture — the
/// media row's pins update to the stored bytes (`sha256` / `byte_size` /
/// the 640×480 dimensions / `image/png` / the client's file name;
/// `alt_text` stays the product name, the `storage_key` unchanged).
/// The caller writes the picture file before the transaction (ticket
/// 03's write order); a failed transaction is the caller's to unlink —
/// the pins and the disk never disagree.
pub fn update(
    db: &mut Database,
    listing: &StoreProduct,
    product: &mut Product,
    v: &ProductValues,
    price: Decimal,
    now: NaiveDateTime,
    upload: Option<&PictureUpload>,
) -> Result<(), DbException> {
    db.transaction(|db| {
        product.name = Some(v.name.clone());
        product.description = v.description.clone();
        product.price = Some(price);
        product.updated_at = Some(now);
        product_table().update(db, product)?;

        let mut sp = listing.clone();
        sp.is_visible = v.is_visible;
        sp.sort_order = v.sort_order;
        sp.seo_title = v.name.clone();
        sp.seo_description = v.description.clone();
        sp.updated_at = now;
        let err = sp.validate(db)?;
        if !err.is_empty() {
            return Err(DbException::new(format!(
                "the listing update violates a composite unique: {err:?}"
            )));
        }
        store_product_table().update(db, &mut sp)?;

        // The media row's pins (ticket 03): the uploaded bytes' pins —
        // the file the caller wrote stands at the row's `storage_key`
        // (unchanged). An upload without a resolvable media row is a
        // write error (the caller unlinks the file).
        if let Some(upload) = upload {
            let media_id = product
                .image
                .as_deref()
                .and_then(image_reference_id)
                .ok_or_else(|| DbException::new("the product carries no media reference"))?;
            let mut media = StorefrontMedia::find(db, media_id, &HashSet::new())?
                .ok_or_else(|| DbException::new("the media reference points at a missing row"))?;
            media.byte_size = upload.bytes.len() as i32;
            media.sha256 = sha256_hex(&upload.bytes);
            media.width = PNG_WIDTH as i32;
            media.height = PNG_HEIGHT as i32;
            media.mime_type = PNG_MIME.into();
            media.original_name = upload.original_name.clone();
            media.alt_text = v.name.clone();
            media.updated_at = now;
            storefront_media_table().update(db, &mut media)?;
        }
        Ok(())
    })
}

/// The delete write (spec §3.2: the `store_products` row, the
/// `products` row, the media row's `deleted_at` soft delete): one
/// transaction. Seeded order items are untouched (they denormalize the
/// name — the ticket's "deleting a product referenced by seeded order
/// items is fine").
pub fn delete(
    db: &mut Database,
    listing: &StoreProduct,
    product: &Product,
    now: NaiveDateTime,
) -> Result<(), DbException> {
    db.transaction(|db| {
        // The media row's soft delete first: the row stays, so the
        // already-pinned `c=media` URLs keep serving the re-derived
        // bytes (the media route doesn't read `deleted_at`).
        if let Some(media_id) = product.image.as_deref().and_then(image_reference_id) {
            if let Some(mut media) = StorefrontMedia::find(db, media_id, &HashSet::new())? {
                media.deleted_at = Some(now);
                media.updated_at = now;
                storefront_media_table().update(db, &mut media)?;
            }
        }
        store_product_table().delete_record(db, listing.id)?;
        product_table().delete_record(db, product.id)?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    /// The chunk-shaped listing SQL (the ticket-09 catalog seam's join
    /// shape + the office's own surface: no `is_visible` filter, the
    /// soft-delete media exclusion, the `sort_order` order, the
    /// ADR-0010 `limit`).
    #[test]
    fn the_listing_sql_pins_the_join_ordering_and_the_chunk_limit() {
        assert_eq!(
            listings_sql(1, 0, 50),
            "select sp.id, sp.product_id, sp.is_visible, sp.sort_order, \
             coalesce(p.name, ''), p.description, p.price, m.id \
             from store_products sp \
             join products p on p.id = sp.product_id \
             left join storefront_media m \
               on p.image like 'storefront-media:%' \
               and m.id = cast(substring(p.image, 18) as unsigned) \
               and m.deleted_at is null \
             where sp.store_id = 1 \
             order by sp.sort_order, sp.id \
             limit 0, 50"
        );
        // The chunk arm (the sentinel's `&offset=50` request).
        assert!(listings_sql(1, 50, 50).ends_with("limit 50, 50"));
    }

    /// The no-DB degrade seam: the "No Connection" sentinel answers an
    /// empty chunk without error (the screen renders its empty state,
    /// never a 500).
    #[test]
    fn the_listing_fetch_degrades_to_empty_on_the_no_conn_sentinel() {
        let mut db = Database::empty();
        assert_eq!(
            listings(&mut db, 1, 0, 50).unwrap(),
            Vec::<OfficeListing>::new()
        );
        assert_eq!(find_listing(&mut db, 1, 7).unwrap(), None);
    }

    /// The storage-key scheme: the census's `media/<slug>/product-NN.
    /// png` shape with the `office-` segment + the global product id
    /// (the UNIQUE `storage_key` across the table).
    #[test]
    fn the_office_storage_key_stays_out_of_the_census_nn_space() {
        assert_eq!(
            office_storage_key("altura", 125),
            "media/altura/office-125.png"
        );
        assert_eq!(office_original_name(125), "office-125.png");
        // The key fits the `varchar(64)` column at the census slug width
        // and a six-digit product id.
        let key = office_storage_key("hedgerow", 123456);
        assert!(key.chars().count() <= 64, "{key}");
    }

    /// The validation arms (spec §3.2): the name-required, the
    /// price-required, the price-shape, the price-negative — and the
    /// clean pass; the field order is the error order; the th half.
    #[test]
    fn the_validation_pins_each_field_error_and_the_clean_pass() {
        fn values(name: &str, price: &str) -> ProductValues {
            ProductValues {
                name: name.into(),
                price: price.into(),
                ..Default::default()
            }
        }
        assert!(validate(Language::En, &values("Mug", "9.99")).is_empty());
        // Zero is valid (price ≥ 0).
        assert!(validate(Language::En, &values("Mug", "0")).is_empty());
        // The field order is the error order: name first, then price.
        assert_eq!(
            validate(Language::En, &values("", "")),
            vec!["Product name is required.", "Price is required."]
        );
        assert_eq!(
            validate(Language::En, &values("", "abc")),
            vec!["Product name is required.", "Price must be a number."]
        );
        assert_eq!(
            validate(Language::En, &values("Mug", "")),
            vec!["Price is required."]
        );
        assert_eq!(
            validate(Language::En, &values("Mug", "abc")),
            vec!["Price must be a number."]
        );
        assert_eq!(
            validate(Language::En, &values("Mug", "-5")),
            vec!["Price must be zero or more."]
        );
        // The th half.
        assert_eq!(
            validate(Language::Th, &values("", "abc")),
            vec!["กรุณาระบุชื่อสินค้า", "ราคาต้องเป็นตัวเลข"]
        );
        // A three-decimal price passes the office's validation (the
        // `DECIMAL(15,2)` column rounds at the DB — the office's seam
        // is shape + sign, not scale).
        assert!(validate(Language::En, &values("Mug", "1.999")).is_empty());
    }

    /// The prefill: the product's fields (the two-decimal major price
    /// text) + the listing's visibility / order; the NULL columns
    /// degrade empty.
    #[test]
    fn the_prefill_reads_the_product_and_the_listing() {
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 5, 1)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        let product = Product {
            name: Some("Table Lamp".into()),
            description: "A lamp.".into(),
            price: Some(Decimal::from_str("150.00").unwrap()),
            billing: Some("one-time".into()),
            image: Some(image_reference(7)),
            created_at: Some(ts),
            updated_at: Some(ts),
            ..Product::default()
        };
        let listing = StoreProduct {
            id: 3,
            store_id: 1,
            product_id: product.id,
            is_visible: true,
            sort_order: 9,
            created_at: ts,
            updated_at: ts,
            ..StoreProduct::default()
        };
        assert_eq!(
            ProductValues::of(&product, &listing),
            ProductValues {
                name: "Table Lamp".into(),
                description: "A lamp.".into(),
                price: "150.00".into(),
                is_visible: true,
                sort_order: 9,
                // The ticket-03 thumbnail source: the product's
                // `storefront-media:` reference resolves the media id.
                media_id: Some(7),
            }
        );
        // The absent price / NULL name arms.
        let bare = Product::default();
        assert_eq!(
            ProductValues::of(&bare, &listing).name,
            "",
            "a NULL name prefills empty"
        );
        assert_eq!(
            ProductValues::of(&bare, &listing).price,
            "",
            "an absent price prefills empty"
        );
        assert_eq!(
            ProductValues::of(&bare, &listing).media_id,
            None,
            "a product without an image reference prefills no thumbnail"
        );
    }

    /// The `sort_order` parse arms: the clean value, the absent, the
    /// non-numeric, the negative (the DDL `CHECK`'s floor).
    #[test]
    fn the_sort_order_parse_clamps_to_the_non_negative_arms() {
        assert_eq!(parse_sort_order("7"), 7);
        assert_eq!(parse_sort_order(" 12 "), 12);
        assert_eq!(parse_sort_order(""), 0);
        assert_eq!(parse_sort_order("abc"), 0);
        assert_eq!(parse_sort_order("-4"), 0);
    }
}
