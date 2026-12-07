//! The office controller — the office's `c`/`a` dispatch
//! (myshop-port ticket 08 shell; ticket 12 screens; spec §3.2).
//!
//! - `c=home` (and the absent/empty-`c` default): the office landing —
//!   the current store + the launcher cards into settings / themes /
//!   products (the products screen lands in ticket 13; its href is
//!   ready).
//! - `c=settings`: the store settings form (`store_name`, `tagline`,
//!   `business_name`, `currency`, `support_email`), prefilled from the
//!   resolved store's `stores` row.
//! - `c=settings` + `a=do_save`: the validated save (spec §3.2 —
//!   non-empty, the currency shape, the email shape, the tagline's
//!   160-character width; [`crate::office::settings`]) — the office
//!   writes `stores` (spec §5).
//! - `c=themes`: the theme picker — the six available store themes
//!   (the five Standard keys + `default`) as CSS-variable
//!   palette swatches, the store's current pick marked.
//! - `c=themes` + `a=do_select`: the `theme_settings` upsert for the
//!   resolved store (the `UNIQUE(store_id)` row —
//!   [`crate::office::themes::upsert`]).
//! - `c=products`: the store's product list (`store_products` ⋈
//!   `products`, the research-03 recommendation's shared
//!   `dynamic_table` ADR-0010 chunk contract — at the census volume the
//!   first page renders every row + the end marker in one request;
//!   [`crate::office::products::listings`]).
//! - `c=products` + `a=do_new`: the create / edit form (the `id`
//!   address is the edit arm's prefill; the absent / unknown id is the
//!   blank create form — never a 500).
//! - `c=products` + `a=do_save`: the validated create (id absent:
//!   `products` + the placeholder-image `storefront_media` row + the
//!   `store_products` link, one transaction) / update (id present: the
//!   product + listing fields) — the office writes `products`,
//!   `store_products`, `storefront_media` (spec §5).
//! - `c=products` + `a=do_delete`: the listing + product rows go, the
//!   media row takes the `deleted_at` soft-delete marker (the
//!   already-pinned `c=media` URLs keep serving).
//! - any other `c`: a 404 full page on the office shell.
//!
//! **The ADR-0008 wire (the ticket-10/11 shape, every write action):**
//! - **success** — the one-shot flash + the redirect back to the
//!   screen: the classic wire is the 302 + `Set-Cookie` (the flash
//!   rides the full-page hook on the landed page); the htmx wire is
//!   the ADR-0008 navigation shape — 200 + `Set-Cookie` +
//!   `HX-Redirect` on the empty body (htmx navigates the whole page).
//! - **failure** (a validation / write error) — classic: the 302 +
//!   `Set-Cookie` (the joined errors flash on the hook); htmx: 200 +
//!   `Set-Cookie` + the region fragment alone (the in-view
//!   `flash-message error` box + the re-prefilled values — the
//!   spider7 `banks_controller` shape, ticket-11's `#checkout-region`
//!   wire). Both wires carry the exact `Set-Cookie` write-back.
//!
//! The office theme is the visitor's local choice (spec §4.6): the
//! server always renders `default` (light) — the head IIFE
//! ([`crate::framework::page::OFFICE_THEME_SCRIPT`]) applies the stored
//! `dark` pre-paint and persists the select's changes.
//!
//! Provenance: the store dimension is the shared
//! [`crate::framework::store_context`] (spec §3.2: the same `s=`
//! selector + switcher); the no-DB degrade follows spider7's
//! access-layer convention (never a 500); the flash write reuses
//! [`crate::shop::cart::save_flash`] (the app's one-shot framework
//! flash seam, ticket 10).

use std::path::PathBuf;

use chrono::Utc;
use common::database::connection::Database;
use common::framework::language::Language;
use common::misc::image_utils::resize_to_fill;
use common::misc::{ContentType, DbException};
use core::models::shop::product::image_reference_id;
use core::models::shop::product_image::{PNG_HEIGHT, PNG_WIDTH};
use core::models::shop::store::Store;
use maud::html;
use rust_decimal::Decimal;

use crate::framework::dynamic_table;
use crate::framework::i18n::t;
use crate::framework::page::{render_page, PageShell, Pre};
use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;
use crate::framework::session_bag::session_cookie;
use crate::framework::store_context;
use crate::office::{products, settings, themes, views};
use crate::shop::cart::save_flash;

/// The office theme the server always renders (spec §4.6: the office
/// offers `default` (light) + `dark`, the visitor's localStorage choice
/// applies `dark` pre-paint).
const OFFICE_THEME: &str = store_context::DEFAULT_THEME;

/// The office controller — dispatches `m=office` requests on the `c`
/// controller.
pub struct OfficeController;

impl OfficeController {
    /// Route a request to the office controller's action.
    pub fn dispatch(req: &AppRequest) -> AppResponse {
        let ctx = OfficeEnv::new(req);
        match req.controller.as_deref() {
            // `c` absent or empty parses to `"home"` — the office landing.
            Some("home") | None => home(ctx),
            Some("settings") => settings_screen(ctx),
            Some("themes") => themes_screen(ctx),
            Some("products") => products_screen(ctx),
            Some(other) => unknown_controller(ctx, other),
        }
    }
}

/// The office's request env (the ticket-09 `ShopEnv` shape): the
/// request's DB open (the no-DB degrade — every DB failure lands
/// `None`, never a 500), the `s=` resolved store (spec §3.2: the same
/// selector as the storefront), and the header's store switcher (built
/// once per request from the published stores).
pub(crate) struct OfficeEnv<'a> {
    req: &'a AppRequest,
    db: Option<Database>,
    store: Option<Store>,
    switcher: Option<Pre>,
}

impl<'a> OfficeEnv<'a> {
    fn new(req: &'a AppRequest) -> Self {
        let mut db = store_context::open_db(&req.site_name);
        let store = db
            .as_mut()
            .and_then(|d| store_context::resolve_store(d, req.params.get("s").map(|s| s.as_str())));
        let switcher = db
            .as_mut()
            .and_then(|d| store_switcher(req.lang, d, store.as_ref()));
        Self {
            req,
            db,
            store,
            switcher,
        }
    }

    fn lang(&self) -> Language {
        self.req.lang
    }

    /// The trimmed string of a form param (the empty string when it is
    /// absent or blank).
    fn param(&self, key: &str) -> String {
        self.req
            .params
            .get(key)
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    }

    fn render(&self, title: &str, content: Pre) -> String {
        render_page(
            self.lang(),
            title,
            self.req.session.as_ref(),
            &PageShell::Office,
            OFFICE_THEME,
            self.switcher.clone(),
            None,
            content,
        )
        .into_string()
    }

    /// The resolved store's pinned theme key (the `c=themes` picker's
    /// current-mark source; the `default` house fallback on the no-DB /
    /// no-store degrade and for a store without a settings row — spec
    /// §4.6).
    fn current_theme(&mut self) -> String {
        self.db
            .as_mut()
            .and_then(|d| self.store.as_ref().map(|s| store_context::theme_key(d, s)))
            .unwrap_or_else(|| store_context::DEFAULT_THEME.to_string())
    }

    /// The resolved store's office listings chunk
    /// (`[offset, offset + CHUNK_SIZE)` — the ADR-0010 fetch shape;
    /// the no-DB / no-store degrade is the empty chunk, the screen's
    /// empty state).
    fn office_listings(&mut self, offset: usize) -> Vec<products::OfficeListing> {
        match (&mut self.db, self.store.as_ref()) {
            (Some(db), Some(store)) => {
                products::listings(db, store.id, offset, dynamic_table::CHUNK_SIZE)
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }

    /// The success wire (every write action): the flash + the redirect
    /// — classic 302 / htmx 200 + `HX-Redirect`, the exact `Set-Cookie`
    /// write-back (ADR-0008).
    fn success(&self, flash: &str, target: String) -> AppResponse {
        let cookie = session_cookie(&save_flash(self.req, Some(flash)));
        if self.req.hx_request {
            AppResponse::html_hx("", Some(cookie), Some(target))
        } else {
            AppResponse::redirect(target, Some(cookie))
        }
    }

    /// The failure wire (every write action): the flash — classic 302
    /// (the errors ride the full-page hook) / htmx the region fragment
    /// alone
    /// (the in-view error box, ADR-0008), the exact `Set-Cookie`
    /// write-back.
    fn failure(&self, flash: &str, target: String, fragment: Pre) -> AppResponse {
        let cookie = session_cookie(&save_flash(self.req, Some(flash)));
        if self.req.hx_request {
            AppResponse::html_hx(fragment.into_string(), Some(cookie), None)
        } else {
            AppResponse::redirect(target, Some(cookie))
        }
    }
}

/// The flash both write actions carry when the request resolves no
/// store (the no-DB degrade — the ticket-11 "no store" copy the
/// office's two actions share, one seam).
fn no_store_flash(lang: Language) -> String {
    t(lang, "No store is available.", "ไม่พบร้านที่จะแก้ไข").to_string()
}

/// The office's store switcher (spec §3.2): the published stores as the
/// top-bar `<select id="storeSwitch">` (the `header_extra` slot, before
/// the language switcher), the current store's option `selected`
/// (server-rendered — the switcher's value is request state, unlike the
/// theme select's browser-local state). The head IIFE wires the change
/// (ticket 08). `None` when no store is published — a zero-option
/// switcher is useless, and the no-DB degrade carries no switcher.
fn store_switcher(lang: Language, db: &mut Database, current: Option<&Store>) -> Option<Pre> {
    let stores = store_context::published_stores(db).unwrap_or_default();
    if stores.is_empty() {
        return None;
    }
    let current_slug = current.map(|s| s.store_slug.clone());
    Some(html! {
        select id="storeSwitch" class="store-switch"
               aria-label=(t(lang, "Store", "ร้านค้า")) {
            @for s in &stores {
                @if current_slug.as_deref() == Some(s.store_slug.as_str()) {
                    option value=(s.store_slug.clone()) selected=("selected") {
                        (s.store_name.clone())
                    }
                } @else {
                    option value=(s.store_slug.clone()) {
                        (s.store_name.clone())
                    }
                }
            }
        }
    })
}

/// `c=home` (and the absent-`c` default): the office landing (spec
/// §3.2) — the current store + the launcher cards into the settings /
/// themes / products screens (products is ticket 13; its href is ready
/// and 404s gracefully until then).
fn home(ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    AppResponse::html(ctx.render(
        t(lang, "Office", "สำนักงาน"),
        views::home(lang, ctx.store.as_ref()),
    ))
}

/// `c=settings` (spec §3.2, ticket 12): the absent-`a` / unknown-`a`
/// arm is the settings page; `a=do_save` is the validated save.
fn settings_screen(ctx: OfficeEnv) -> AppResponse {
    match ctx.req.action.as_deref() {
        Some("do_save") => save_settings(ctx),
        _ => {
            let lang = ctx.lang();
            let values = settings::SettingsValues::of(ctx.store.as_ref());
            AppResponse::html(ctx.render(
                t(lang, "Store settings", "การตั้งค่าร้าน"),
                views::settings(lang, ctx.store.as_ref(), &values, None),
            ))
        }
    }
}

/// `c=settings` + `a=do_save` (spec §3.2): the validated save to
/// `stores` — non-empty, the currency shape, the email shape
/// ([`settings::validate`]); a store-less request (the no-DB degrade)
/// flashes the "no store" arm without writing.
fn save_settings(mut ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    let values = settings::SettingsValues {
        store_name: ctx.param("store_name"),
        tagline: ctx.param("tagline"),
        business_name: ctx.param("business_name"),
        currency: ctx.param("currency"),
        support_email: ctx.param("support_email"),
    };
    let target = views::office_c_href("settings", ctx.store.as_ref());

    let outcome = match ctx.store.as_mut() {
        None => {
            eprintln!("myshop: office: do_save without a resolved store → the no-store arm");
            Err(no_store_flash(lang))
        }
        Some(store) => {
            let errors = settings::validate(lang, &values);
            if errors.is_empty() {
                match settings::save(
                    ctx.db.as_mut().expect("the store resolved from this db"),
                    store,
                    &values,
                    Utc::now().naive_local(),
                ) {
                    Ok(()) => Ok(t(lang, "Settings saved.", "บันทึกการตั้งค่าแล้ว").to_string()),
                    Err(e) => {
                        eprintln!("myshop: office: the settings save failed: {}", e.msg);
                        Err(t(
                            lang,
                            "Settings could not be saved.",
                            "ไม่สามารถบันทึกการตั้งค่าได้",
                        )
                        .to_string())
                    }
                }
            } else {
                Err(errors.join(" "))
            }
        }
    };

    // The outcome is decided (the borrow ends); re-render the fragments
    // off the env.
    match outcome {
        Ok(flash) => ctx.success(&flash, target),
        Err(flash) => ctx.failure(
            &flash,
            target,
            views::settings_region(lang, ctx.store.as_ref(), Some(&flash), &values),
        ),
    }
}

/// `c=themes` (spec §3.2, ticket 12): the absent-`a` / unknown-`a` arm
/// is the picker; `a=do_select` is the `theme_settings` upsert.
fn themes_screen(mut ctx: OfficeEnv) -> AppResponse {
    match ctx.req.action.as_deref() {
        Some("do_select") => select_theme(ctx),
        _ => {
            let lang = ctx.lang();
            let current = ctx.current_theme();
            AppResponse::html(ctx.render(
                t(lang, "Store theme", "ธีมของร้าน"),
                views::themes(lang, ctx.store.as_ref(), &current, None),
            ))
        }
    }
}

/// `c=themes` + `a=do_select` (spec §3.2): the POST's `theme` key is
/// validated against the picker's catalog; a valid key upserts the
/// resolved store's `theme_settings` row (the storefront's next render
/// picks the new key up — no cache, spec §4.6). A store-less request
/// flashes the "no store" arm without writing.
fn select_theme(mut ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    let key = ctx
        .req
        .params
        .get("theme")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    let target = views::office_c_href("themes", ctx.store.as_ref());

    let unknown = t(lang, "Unknown theme.", "ไม่พบธีมนี้");
    let outcome = match (ctx.store.as_ref(), themes::is_available(key)) {
        (None, _) => {
            eprintln!("myshop: office: do_select without a resolved store → the no-store arm");
            Err(no_store_flash(lang))
        }
        (_, false) => {
            eprintln!("myshop: office: do_select with the unknown theme key '{key}'");
            Err(unknown.to_string())
        }
        (Some(store), true) => match themes::upsert(
            ctx.db.as_mut().expect("the store resolved from this db"),
            store.id,
            key,
            Utc::now().naive_local(),
        ) {
            Ok(()) => Ok(format!(
                "{} {}",
                t(lang, "Theme set to", "ตั้งค่าธีมเป็น"),
                themes::label(key, lang)
            )),
            Err(e) => {
                eprintln!("myshop: office: the theme upsert failed: {}", e.msg);
                Err(t(lang, "Theme could not be saved.", "ไม่สามารถบันทึกธีมได้").to_string())
            }
        },
    };

    let current = ctx.current_theme();
    match outcome {
        Ok(flash) => ctx.success(&flash, target),
        Err(flash) => ctx.failure(
            &flash,
            target,
            views::themes_region(lang, ctx.store.as_ref(), &current, Some(&flash)),
        ),
    }
}

/// The products screen's `id` param when it parses to a positive
/// integer (the `do_new` / `do_save` / `do_delete` listing address; a
/// non-positive / malformed id is the same as absent — the blank form
/// / the "no such product" arm).
fn office_positive_id(req: &AppRequest) -> Option<i32> {
    req.params
        .get("id")
        .and_then(|s| s.trim().parse::<i32>().ok())
        .filter(|i| *i > 0)
}

/// `c=products` (spec §3.2, ticket 13): the absent-`a` / unknown-`a`
/// arm is the list; `a=do_new` the create / edit form; `a=do_save` the
/// validated create / update; `a=do_delete` the delete.
fn products_screen(ctx: OfficeEnv) -> AppResponse {
    match ctx.req.action.as_deref() {
        Some("do_new") => product_form_screen(ctx),
        Some("do_save") => save_product(ctx),
        Some("do_delete") => delete_product(ctx),
        _ => product_list_screen(ctx),
    }
}

/// `c=products` (spec §3.2): the store's product list on the shared
/// `dynamic_table` ADR-0010 chunk contract (the research-03
/// recommendation — the ~24-row census set renders fully in the first
/// page's one request; the screen degrades to the end-marker-only
/// table on the no-DB / empty-store arms):
/// - **first page** (no `HX-Request`): the full document — the
///   container + the (bare, collapsed) selector form + the sticky
///   header + the chunk-0 rows + the end marker / the continuing
///   sentinel;
/// - **shell** (`HX-Request`, no `offset`): the container's inner
///   content — the selector form, the header, the empty body, the
///   offset-0 sentinel (the selector-form submit's answer; the bare
///   form's arm stands for the contract);
/// - **chunk** (`HX-Request` + `offset`): the `[offset, +50)` rows +
///   the next sentinel / the end marker (the sentinel's `hx-get` arm —
///   live past the chunk size).
fn product_list_screen(mut ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    let base = views::products_list_href(ctx.store.as_ref());
    if ctx.req.hx_request {
        if ctx.req.params.contains_key("offset") {
            let offset = dynamic_table::offset_of(ctx.req);
            let rows = ctx.office_listings(offset);
            let fragment = dynamic_table::chunk(
                &base,
                products::LIST_COLUMNS,
                offset,
                rows.len(),
                views::product_rows(lang, ctx.store.as_ref(), &rows),
            );
            return AppResponse::html(fragment.into_string());
        }
        let fragment = dynamic_table::shell(
            products::LIST_CONTAINER,
            &base,
            products::LIST_COLUMNS,
            maud::PreEscaped(String::new()),
            views::products_thead(lang),
            Some(views::product_foot_row(lang, ctx.store.as_ref())),
        );
        return AppResponse::html(fragment.into_string());
    }
    let rows = ctx.office_listings(0);
    AppResponse::html(ctx.render(
        t(lang, "Products", "สินค้า"),
        views::product_list(lang, ctx.store.as_ref(), None, &rows),
    ))
}

/// `c=products` + `a=do_new` (spec §3.2): the create / edit form —
/// the `id` listing address prefills the edit arm (the product +
/// listing fields; a missing / other-store row degrades to the blank
/// create form, the spider7 `banks_controller` load shape — never a
/// 500).
fn product_form_screen(mut ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    let id = office_positive_id(ctx.req);
    let prefill = if let (Some(db), Some(store), Some(id)) = (&mut ctx.db, ctx.store.as_ref(), id) {
        products::find_listing(db, store.id, id)
            .ok()
            .flatten()
            .map(|(sp, p)| products::ProductValues::of(&p, &sp))
    } else {
        None
    };
    let (edit_id, values) = match prefill {
        Some(values) => (id, values),
        None => (None, products::ProductValues::default()),
    };
    let title = if edit_id.is_some() {
        t(lang, "Edit product", "แก้ไขสินค้า")
    } else {
        t(lang, "New product", "สินค้าใหม่")
    };
    AppResponse::html(ctx.render(
        title,
        views::product_form(lang, ctx.store.as_ref(), edit_id, &values),
    ))
}

/// The upload picture's size cap (product-media ticket 03, spec §2.3:
/// ≤ 10 MB per picture — the validation's form-error arm).
const MAX_PICTURE_BYTES: usize = 10 * 1024 * 1024;

/// The office product form's picture field name (the file input's
/// `name` — the multipart file part's key in [`AppRequest::files`]).
const PICTURE_FIELD: &str = "picture";

/// The picture upload's validation + normalization (product-media
/// ticket 03, spec §2.3): the `picture` file part from `req.files` →
/// the crop-to-fill 640×480 PNG bytes + the client's file name + the
/// resolved media root ([`products::PictureUpload`]).
///
/// - An absent part or an empty file part (the form submitted without
///   choosing a file) is "no picture" → `Ok(None)`: the create keeps
///   its placeholder, the edit's media row stands untouched.
/// - Each failure is a form error (`Err` — the flash's joined error
///   list's member, EN/TH via [`t`]): PNG only by content detection
///   (the magic bytes — not the file name, not the part's declared
///   type), ≤ [`MAX_PICTURE_BYTES`], decodable / resizable (ticket
///   01's helper's error), the media root resolvable (ticket 02's
///   resolution). Nothing is written on failure.
fn picture_upload(
    req: &AppRequest,
    lang: Language,
) -> Result<Option<products::PictureUpload>, String> {
    let Some(part) = req.files.get(PICTURE_FIELD) else {
        return Ok(None);
    };
    let bytes = part.content();
    if bytes.is_empty() {
        // The empty file part: "no picture".
        return Ok(None);
    }
    if ContentType::detect(bytes) != Some(ContentType::Png) {
        return Err(t(lang, "Picture must be a PNG image.", "รูปภาพต้องเป็นไฟล์ PNG").to_string());
    }
    if bytes.len() > MAX_PICTURE_BYTES {
        return Err(t(
            lang,
            "Picture must be 10 MB or smaller.",
            "รูปภาพต้องไม่เกิน 10 MB",
        )
        .to_string());
    }
    let Some(media_root) = req.media_root.clone() else {
        return Err(t(
            lang,
            "Picture storage is not configured.",
            "การเก็บรูปภาพยังไม่ได้รับการตั้งค่า",
        )
        .to_string());
    };
    let resized = resize_to_fill(bytes, PNG_WIDTH, PNG_HEIGHT).map_err(|e| {
        eprintln!(
            "myshop: office: the picture upload could not be resized: {}",
            e.msg
        );
        t(
            lang,
            "Picture could not be read as an image.",
            "ไม่สามารถอ่านรูปภาพได้",
        )
        .to_string()
    })?;
    Ok(Some(products::PictureUpload {
        bytes: resized,
        original_name: part.file_name().to_string(),
        media_root,
    }))
}

/// `c=products` + `a=do_save` (spec §3.2): the validated create /
/// update — `name` / `description` / `price` (major units) /
/// `is_visible` (the checkbox's presence) / `sort_order`. The `id`
/// param decides the arm: absent → the create (the `products` row +
/// the placeholder-image `storefront_media` row + the `store_products`
/// link, one transaction — [`products::create`]); present → the update
/// (the product + listing fields — [`products::update`]). A store-less
/// request (the no-DB degrade) flashes the "no store" arm without
/// writing; a present-but-missing id flashes "no such product" without
/// writing. Errors flash joined in field order (the ticket-12 wire);
/// the htmx failure re-render is the `#product-region` fragment with
/// the re-prefilled POSTed values.
///
/// The picture upload (product-media ticket 03, spec §2.3): the
/// `picture` file part validates + normalizes via [`picture_upload`]
/// (each failure joins the form's error list); an empty file part is
/// "no picture". The write order keeps the pins and the disk from
/// disagreeing: the create's file lands inside the transaction (the
/// product id is fresh); the edit's file lands before the transaction
/// and a failed transaction unlinks it.
fn save_product(mut ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    let mut values = products::ProductValues {
        name: ctx.param("name"),
        description: ctx.param("description"),
        price: ctx.param("price"),
        // The checkbox POSTs `is_visible=1` when checked, nothing when
        // unchecked (the form's `value="1"` + the browser's
        // unchecked-absent convention).
        is_visible: ctx.req.params.contains_key("is_visible"),
        sort_order: products::parse_sort_order(&ctx.param("sort_order")),
        // The POSTed values carry no thumbnail source (the create
        // arm's shape); the failure re-render resolves the edit arm's
        // current picture's media id below.
        media_id: None,
    };
    let id = office_positive_id(ctx.req);
    let target = views::products_list_href(ctx.store.as_ref());
    let now = Utc::now().naive_local();

    let outcome = match (&mut ctx.db, ctx.store.as_ref()) {
        (Some(db), Some(store)) => {
            let mut errors = products::validate(lang, &values);
            // The picture upload's validation (ticket 03): only when
            // the fields pass (a field failure flashes alone — nothing
            // is written either way); each upload failure joins the
            // form's error list.
            let upload = if errors.is_empty() {
                match picture_upload(ctx.req, lang) {
                    Ok(u) => u,
                    Err(e) => {
                        errors.push(e);
                        None
                    }
                }
            } else {
                None
            };
            if !errors.is_empty() {
                Err(errors.join(" "))
            } else {
                let price = values
                    .price
                    .parse::<Decimal>()
                    .expect("validate passed the price arms");
                match id {
                    None => {
                        match products::create(db, store, &values, price, now, upload.as_ref()) {
                            Ok(_) => Ok(t(lang, "Product created.", "สร้างสินค้าแล้ว").to_string()),
                            Err(e) => {
                                eprintln!("myshop: office: the product create failed: {}", e.msg);
                                Err(t(lang, "Product could not be saved.", "ไม่สามารถบันทึกสินค้าได้")
                                    .to_string())
                            }
                        }
                    }
                    Some(id) => match products::find_listing(db, store.id, id) {
                        Ok(Some((sp, mut p))) => {
                            // The upload's file write precedes the
                            // transaction (ticket 03's write order):
                            // the resized bytes land at the media row's
                            // `storage_key`'s path under the media root.
                            // A failed write or transaction unlinks the
                            // written file — the pins and the disk never
                            // disagree.
                            let mut written: Option<PathBuf> = None;
                            let write = match upload.as_ref() {
                                None => Ok(()),
                                Some(u) => {
                                    match products::upload_picture_path(db, &p, &u.media_root) {
                                        Ok(Some(path)) => {
                                            products::write_picture_file(&path, &u.bytes)
                                                .map(|()| written = Some(path))
                                        }
                                        Ok(None) => Err(DbException::new(
                                            "the product's media row or storage key does not resolve to a picture file",
                                        )),
                                        Err(e) => Err(e),
                                    }
                                }
                            };
                            match write.and_then(|()| {
                                products::update(
                                    db,
                                    &sp,
                                    &mut p,
                                    &values,
                                    price,
                                    now,
                                    upload.as_ref(),
                                )
                            }) {
                                Ok(()) => Ok(t(lang, "Product saved.", "บันทึกสินค้าแล้ว").to_string()),
                                Err(e) => {
                                    if let Some(path) = written {
                                        let _ = std::fs::remove_file(path);
                                    }
                                    eprintln!(
                                        "myshop: office: the product update failed: {}",
                                        e.msg
                                    );
                                    Err(t(
                                        lang,
                                        "Product could not be saved.",
                                        "ไม่สามารถบันทึกสินค้าได้",
                                    )
                                    .to_string())
                                }
                            }
                        }
                        Ok(None) => {
                            eprintln!("myshop: office: do_save id={id} has no listing in the resolved store");
                            Err(t(lang, "No such product.", "ไม่พบสินค้านี้.").to_string())
                        }
                        Err(e) => {
                            eprintln!("myshop: office: the listing read failed: {}", e.msg);
                            Err(t(lang, "Product could not be saved.", "ไม่สามารถบันทึกสินค้าได้")
                                .to_string())
                        }
                    },
                }
            }
        }
        // `(Some, None)`: the DB stands but the store didn't resolve —
        // the no-store arm (no write without a resolved store).
        _ => {
            eprintln!("myshop: office: do_save without a resolved store → the no-store arm");
            Err(no_store_flash(lang))
        }
    };

    match outcome {
        Ok(flash) => ctx.success(&flash, target),
        Err(flash) => {
            // The edit arm's re-render carries the current picture's
            // thumbnail (the product's media reference — the create
            // arm + the unreadable row degrade to none, the ticket-13
            // failure wire's shape).
            if let Some(id) = id {
                if let (Some(db), Some(store)) = (ctx.db.as_mut(), ctx.store.as_ref()) {
                    if let Ok(Some((_, p))) = products::find_listing(db, store.id, id) {
                        values.media_id = p.image.as_deref().and_then(image_reference_id);
                    }
                }
            }
            ctx.failure(
                &flash,
                target,
                views::product_form_region(lang, ctx.store.as_ref(), Some(&flash), id, &values),
            )
        }
    }
}

/// `c=products` + `a=do_delete` (spec §3.2): the listing's `id`
/// address removes the `store_products` row + the `products` row and
/// marks the media row's `deleted_at` (the soft delete — the
/// already-pinned `c=media` URLs keep serving). A store-less request
/// flashes the "no store" arm; an absent / missing / other-store id
/// flashes "no such product" — both without writing. The htmx failure
/// re-render is the flash + the re-rendered list container (the
/// delete form's `hx-target`); the success wire is the ADR-0008
/// navigation to the list.
fn delete_product(mut ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    let id = office_positive_id(ctx.req);
    let target = views::products_list_href(ctx.store.as_ref());
    let now = Utc::now().naive_local();

    let outcome = match (&mut ctx.db, ctx.store.as_ref()) {
        (Some(db), Some(store)) => match id {
            Some(id) => match products::find_listing(db, store.id, id) {
                Ok(Some((sp, p))) => match products::delete(db, &sp, &p, now) {
                    Ok(()) => Ok(t(lang, "Product deleted.", "ลบสินค้าแล้ว").to_string()),
                    Err(e) => {
                        eprintln!("myshop: office: the product delete failed: {}", e.msg);
                        Err(t(lang, "Product could not be deleted.", "ไม่สามารถลบสินค้าได้")
                            .to_string())
                    }
                },
                Ok(None) => {
                    eprintln!(
                        "myshop: office: do_delete id={id} has no listing in the resolved store"
                    );
                    Err(t(lang, "No such product.", "ไม่พบสินค้านี้.").to_string())
                }
                Err(e) => {
                    eprintln!("myshop: office: the listing read failed: {}", e.msg);
                    Err(t(lang, "Product could not be deleted.", "ไม่สามารถลบสินค้าได้").to_string())
                }
            },
            None => {
                eprintln!("myshop: office: do_delete without an id → the no-such arm");
                Err(t(lang, "No such product.", "ไม่พบสินค้านี้.").to_string())
            }
        },
        // `(Some, None)`: the DB stands but the store didn't resolve —
        // the no-store arm (no write without a resolved store).
        _ => {
            eprintln!("myshop: office: do_delete without a resolved store → the no-store arm");
            Err(no_store_flash(lang))
        }
    };

    match outcome {
        Ok(flash) => ctx.success(&flash, target),
        // The failure re-render fetches the rows (the success navigation
        // re-renders the list fresh, so the chunk SQL runs only when the
        // fragment needs it).
        Err(flash) => {
            let rows = ctx.office_listings(0);
            ctx.failure(
                &flash,
                target,
                views::product_list(lang, ctx.store.as_ref(), Some(&flash), &rows),
            )
        }
    }
}

/// An unknown `c` under the office controller: a 404 full page on the
/// office shell (the store dimension still resolves — the 404 reads in
/// the office chrome).
fn unknown_controller(ctx: OfficeEnv, controller: &str) -> AppResponse {
    let lang = ctx.lang();
    eprintln!("myshop: office: unknown controller '{controller}'");
    let content = html! {
        div class="office-404" {
            h1 { "404" }
            p { (t(lang, "No such screen.", "ไม่พบหน้านี้.")) }
        }
    };
    AppResponse::html_status(404, ctx.render(t(lang, "Not found", "ไม่พบ"), content))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The no-DB degrade tests' process-env override (the spider7
    /// `bank::open` shape: `store_context::open_db` reads the *process*
    /// `MYSHOP_DB_NAME` env, not the request's env map) — the absent
    /// schema the tests' request envs name, so a DB-opening degrade test
    /// does not depend on whether the production `myshop` carries the
    /// census (ticket 15 seeds it). The guard's `Drop` unsets the env
    /// even on a mid-test panic.
    struct NoDbEnv;
    impl NoDbEnv {
        fn new() -> Self {
            std::env::set_var(
                core::coreutils::myshop_site::PRODUCTION_DB_NAME_ENV,
                "myshop-port-test-no-db",
            );
            Self
        }
    }
    impl Drop for NoDbEnv {
        fn drop(&mut self) {
            std::env::remove_var(core::coreutils::myshop_site::PRODUCTION_DB_NAME_ENV);
        }
    }

    fn spawn(req_query: &str, extra: &[(&str, &str)]) -> AppRequest {
        AppRequest::from_env(
            vec![
                ("QUERY_STRING".to_string(), req_query.to_string()),
                ("HTTP_HOST".to_string(), "myshop".to_string()),
                // The env override points at the absent schema: the
                // no-DB degrade without touching the real socket.
                (
                    "MYSHOP_DB_NAME".to_string(),
                    "myshop-port-test-no-db".to_string(),
                ),
            ]
            .into_iter()
            .chain(extra.iter().map(|(k, v)| (k.to_string(), v.to_string()))),
            "",
        )
    }

    fn status_of(resp: &AppResponse) -> u16 {
        match resp {
            AppResponse::Html { status, .. } | AppResponse::Binary { status, .. } => *status,
            AppResponse::Redirect { .. } => 302,
        }
    }

    /// The `c` dispatch on the no-DB degrade (spec §3.2): `c` absent /
    /// empty → the office landing, the settings / themes / products
    /// screens render their no-store shapes, an unknown `c` takes the
    /// 404 arm.
    #[test]
    fn the_c_dispatch_defaults_to_home_and_404s_unknown_controllers() {
        // The process-env guard (the request-env `MYSHOP_DB_NAME` below
        // documents the CGI shape but `open_db` reads the process env):
        // every arm — the home / settings / themes reads and the
        // products writes, `do_delete&id=1` included — lands on the
        // genuine no-DB sentinel, never a live schema (ticket 15's
        // census on the production `myshop` made the unguarded arm
        // load-bearing: `do_delete&id=1` would delete listing 1 for
        // real on every `cargo test`).
        let _no_db = NoDbEnv::new();
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn("m=office", &[]))),
            200,
            "absent c → home"
        );
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn("m=office&c=", &[]))),
            200,
            "empty c → home"
        );
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn(
                "m=office&c=settings",
                &[]
            ))),
            200,
            "settings degrade"
        );
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn(
                "m=office&c=themes",
                &[]
            ))),
            200,
            "themes degrade"
        );
        // The no-store write actions land the classic 302 wire (the
        // flash rides the session back to the landed list) — the
        // hermetic sessions dir keeps the guest writes out of the
        // default dir.
        let dir = std::env::temp_dir().join(format!(
            "myshop_office_products_dispatch_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();
        for (query, status) in [
            ("m=office&c=products", 200),
            ("m=office&c=products&a=do_new", 200),
            ("m=office&c=products&a=do_new&id=1", 200),
            ("m=office&c=products&a=do_save", 302),
            ("m=office&c=products&a=do_save&id=1", 302),
            ("m=office&c=products&a=do_delete", 302),
            ("m=office&c=products&a=do_delete&id=1", 302),
        ] {
            assert_eq!(
                status_of(&OfficeController::dispatch(&spawn(
                    query,
                    &[("MYSHOP_SESSIONS_DIR", dir.as_str())]
                ))),
                status,
                "{query} → the products screen's no-DB arm"
            );
        }
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn(
                "m=office&c=nosuch",
                &[]
            ))),
            404,
            "unknown c → 404"
        );
    }

    /// The no-DB office shell: the light theme attribute + the
    /// light/dark select + the head IIFE; no store switcher (the no-DB
    /// degrade carries no switcher).
    #[test]
    fn the_no_db_office_shell_carries_the_theme_select_and_the_iife() {
        let _no_db = NoDbEnv::new();
        let resp = OfficeController::dispatch(&spawn("m=office&c=home", &[]));
        let AppResponse::Html { body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert!(
            body.contains(r#"<html lang="en" data-theme="default">"#),
            "the office ships the light theme: {body}"
        );
        assert!(
            body.contains(r##"<option value="dark">Dark</option>"##)
                && body.contains(r#"var KEY = "theme";"#),
            "the light/dark select + the head IIFE: {body}"
        );
        assert!(
            !body.contains(r#"class="store-switch""#),
            "no store switcher on the no-DB degrade: {body}"
        );
    }

    /// The no-DB settings screen: the 200 degrade — the `#settings-
    /// region` card with the empty-prefilled fields, the store-less
    /// `do_save` answers the 302 + the guest session's `Set-Cookie`
    /// (the flash rides the session back to the landed page).
    #[test]
    fn the_no_db_settings_screen_degrades_the_form_and_the_save_shape() {
        let _no_db = NoDbEnv::new();
        let dir = std::env::temp_dir().join(format!(
            "myshop_office_settings_no_db_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();

        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=settings",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200, "the no-DB settings page is a 200");
        assert!(
            body.contains(r#"id="settings-region""#)
                && body.contains(r#"action="?m=office&c=settings&a=do_save""#)
                && body.contains(r#"name="store_name" type="text" value="""#)
                && body.contains(r#"name="currency" type="text" value="""#),
            "the empty-prefilled form card: {body}"
        );

        // The store-less save: the classic 302 to the bare settings
        // screen + the guest session's write-back.
        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=settings&a=do_save&store_name=A&business_name=B&currency=THB&support_email=a@b.co",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Redirect { url, set_cookie } = resp else {
            panic!("expected the Redirect arm: {resp:?}");
        };
        assert_eq!(url, "?m=office&c=settings", "the no-store target: {url}");
        let cookie = set_cookie.expect("the session write-back rides the cookie");
        assert!(
            cookie.starts_with("mshop=") && cookie.ends_with("; Path=/; HttpOnly"),
            "the mshop guest-session cookie: {cookie}"
        );

        // The store-less htmx save: the 200 + the region fragment alone
        // (the failure wire — the no-store degrade lands the in-view
        // error box, ADR-0008); the empty-body HX-Redirect navigation
        // shape is the live-DB success's, pinned by the spawn test.
        let mut req = spawn(
            "m=office&c=settings&a=do_save&store_name=A",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        );
        req.hx_request = true;
        let resp = OfficeController::dispatch(&req);
        let AppResponse::Html {
            status,
            body,
            set_cookie,
            hx_redirect,
        } = resp
        else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200);
        assert!(set_cookie.is_some(), "the htmx wire carries the cookie");
        assert!(
            hx_redirect.is_none(),
            "the failure wire carries no navigation: {hx_redirect:?}"
        );
        assert!(
            body.contains(r#"id="settings-region""#)
                && body.contains(r#"class="flash-message error""#)
                && body.contains("No store is available."),
            "the in-region error fragment: {body}"
        );
    }

    /// The no-DB themes screen: the 200 degrade — the `#themes-region`
    /// swatch grid (the six catalog keys, `default` marked current —
    /// the no-store fallback) + the store-less `do_select`'s 302 /
    /// htmx shapes.
    #[test]
    fn the_no_db_themes_screen_degrades_the_picker_and_the_select_shape() {
        let _no_db = NoDbEnv::new();
        let dir =
            std::env::temp_dir().join(format!("myshop_office_themes_no_db_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();

        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=themes",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200, "the no-DB themes page is a 200");
        assert!(
            body.contains(r#"id="themes-region""#)
                && body.contains(r#"action="?m=office&c=themes&a=do_select""#),
            "the picker card: {body}"
        );
        for key in [
            "default", "altura", "sundial", "pepita", "hedgerow", "kinema",
        ] {
            // The no-store degrade marks `default` current (the house
            // fallback) — its tile carries the `is-active` class.
            let class = if key == "default" {
                "theme-swatch is-active"
            } else {
                "theme-swatch"
            };
            assert!(
                body.contains(&format!(r#"<label class="{class}" data-theme="{key}">"#)),
                "the swatch tile {key}: {body}"
            );
            assert!(
                body.contains(&format!(r#"name="theme" value="{key}""#)),
                "the radio {key}: {body}"
            );
        }
        // The no-store degrade marks `default` current (the house
        // fallback — the census-less picker's baseline).
        assert!(
            body.contains(r#"<label class="theme-swatch is-active" data-theme="default">"#),
            "the default swatch is marked current: {body}"
        );

        // The store-less select: the classic 302 + the guest session's
        // write-back.
        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=themes&a=do_select&theme=kinema",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Redirect { url, set_cookie } = resp else {
            panic!("expected the Redirect arm: {resp:?}");
        };
        assert_eq!(url, "?m=office&c=themes", "the no-store target: {url}");
        assert!(
            set_cookie
                .as_deref()
                .is_some_and(|c| c.starts_with("mshop=")),
            "the mshop guest-session cookie"
        );

        // The htmx select of the unknown key: the 200 fragment with the
        // in-view error box (the no-store arm flashes first — the store
        // resolution precedes the key check).
        let mut req = spawn(
            "m=office&c=themes&a=do_select&theme=nosuch",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        );
        req.hx_request = true;
        let resp = OfficeController::dispatch(&req);
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200);
        assert!(
            body.starts_with(r#"<div id="themes-region">"#)
                && body.contains(r#"class="flash-message error""#)
                && body.contains("No store is available."),
            "the no-store fragment: {body}"
        );
    }

    /// The no-DB products screen (spec §3.2, ticket 13): the list
    /// degrades to the end-marker-only table (the ADR-0010 zero-row
    /// arm — no data rows, the "Add product" footer stands, no
    /// continuing sentinel); the `do_new` screen renders the
    /// empty-prefilled create form (the absent- and the unknown-`id`
    /// arms share the shape); the no-store `do_save` / `do_delete` land
    /// the classic 302 + the guest session's `Set-Cookie`, the htmx
    /// wires the in-region / in-list error fragments.
    #[test]
    fn the_no_db_products_screen_degrades_the_list_the_form_and_the_write_arms() {
        let _no_db = NoDbEnv::new();
        let dir = std::env::temp_dir().join(format!(
            "myshop_office_products_no_db_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();

        // The list: the 200 degrade — the `#product-list` container's
        // zero-row first page (the end marker alone, the footer row,
        // no continuing sentinel).
        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=products",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200, "the no-DB products page is a 200");
        assert!(
            body.contains(r#"id="product-list" class="myshop-table""#)
                && body.contains(r#"<div class="myshop-table-scroll">"#)
                && body.contains(
                    r#"<thead class="myshop-table-head"><tr><th>Product</th><th class="num">Price</th><th>Visible</th><th class="num">Sort</th><th>Actions</th></tr></thead>"#
                ),
            "the container + the sticky header: {body}"
        );
        assert_eq!(
            body.matches(r#"class="myshop-row""#).count(),
            0,
            "no data rows on the no-DB degrade: {body}"
        );
        assert!(
            body.contains(
                r#"<tr id="myshop-table-sentinel" class="myshop-sentinel myshop-sentinel-end"><td colspan="5"></td></tr>"#
            )
                && !body.contains("&offset="),
            "the zero-row first page is the end marker alone: {body}"
        );
        assert!(
            body.contains(
                r##"<a class="btn-primary myshop-add-btn" href="?m=office&c=products&a=do_new">Add product</a>"##
            ),
            "the footer's add link (the no-store bare href): {body}"
        );

        // The htmx shell + the past-end chunk arms (the ADR-0010
        // contract's htmx twins, no-DB shapes).
        let mut req = spawn(
            "m=office&c=products",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        );
        req.hx_request = true;
        let resp = OfficeController::dispatch(&req);
        let AppResponse::Html { body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert!(
            body.contains(r#"hx-get="?m=office&c=products&offset=0""#),
            "the shell's offset-0 sentinel: {body}"
        );
        let mut req = spawn(
            "m=office&c=products&offset=50",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        );
        req.hx_request = true;
        let resp = OfficeController::dispatch(&req);
        let AppResponse::Html { body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(
            body,
            r#"<tr id="myshop-table-sentinel" class="myshop-sentinel myshop-sentinel-end"><td colspan="5"></td></tr>"#,
            "the past-end chunk is the end marker alone: {body}"
        );

        // The `do_new` screens: the empty-prefilled create form (the
        // `#product-region` swap target, the htmx twin, the absent-id
        // action) — the `id` arm degrades to the same blank shape.
        for query in [
            "m=office&c=products&a=do_new",
            "m=office&c=products&a=do_new&id=1",
        ] {
            let resp =
                OfficeController::dispatch(&spawn(query, &[("MYSHOP_SESSIONS_DIR", dir.as_str())]));
            let AppResponse::Html { status, body, .. } = resp else {
                panic!("expected the Html arm: {resp:?}");
            };
            assert_eq!(status, 200);
            assert!(
                body.contains(r#"id="product-region""#)
                    && body.contains(r#"action="?m=office&c=products&a=do_save""#)
                    && body.contains(r#"hx-post="?m=office&amp;c=products&amp;a=do_save""#)
                    && body.contains("hx-target=\"#product-region\"")
                    && body.contains(r#"name="name" type="text" value="" maxlength="255""#)
                    && body.contains(r#"name="price" type="text" value="" placeholder="0.00""#)
                    && body.contains(r#"name="sort_order" type="number" value="0" min="0""#)
                    && body.contains(r#"type="checkbox" name="is_visible" value="1""#),
                "the empty-prefilled create form: {body}"
            );
            assert!(
                !body.contains("checked"),
                "the absent-id and unknown-id arms share the blank create shape: {body}"
            );
        }

        // The no-store `do_save`: the classic 302 to the bare products
        // screen + the guest session's write-back; the htmx wire the
        // `#product-region` fragment with the in-view error box.
        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=products&a=do_save&name=A&price=1",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Redirect { url, set_cookie } = resp else {
            panic!("expected the Redirect arm: {resp:?}");
        };
        assert_eq!(url, "?m=office&c=products", "the no-store target: {url}");
        assert!(
            set_cookie
                .as_deref()
                .is_some_and(|c| c.starts_with("mshop=") && c.ends_with("; Path=/; HttpOnly")),
            "the mshop guest-session cookie: {set_cookie:?}"
        );
        let mut req = spawn(
            "m=office&c=products&a=do_save&name=A&price=1",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        );
        req.hx_request = true;
        let resp = OfficeController::dispatch(&req);
        let AppResponse::Html {
            status,
            body,
            set_cookie,
            hx_redirect,
        } = resp
        else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200);
        assert!(set_cookie.is_some(), "the htmx wire carries the cookie");
        assert!(
            hx_redirect.is_none(),
            "the failure wire carries no navigation: {hx_redirect:?}"
        );
        assert!(
            body.starts_with(r#"<div id="product-region">"#)
                && body.contains(r#"class="flash-message error""#)
                && body.contains("No store is available.")
                && body.contains(r#"name="price" type="text" value="1" placeholder="0.00""#),
            "the in-region error fragment + the re-prefilled values: {body}"
        );

        // The no-store `do_delete`: the classic 302; the htmx wire the
        // flash + the re-rendered container (the delete form's
        // `hx-target`).
        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=products&a=do_delete&id=1",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Redirect { url, .. } = resp else {
            panic!("expected the Redirect arm: {resp:?}");
        };
        assert_eq!(url, "?m=office&c=products", "the no-store target: {url}");
        let mut req = spawn(
            "m=office&c=products&a=do_delete&id=1",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        );
        req.hx_request = true;
        let resp = OfficeController::dispatch(&req);
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200);
        assert!(
            body.contains(r#"class="flash-message error""#)
                && body.contains("No store is available.")
                && body.contains(r#"id="product-list" class="myshop-table""#)
                && body.contains("myshop-sentinel-end"),
            "the flash + the re-rendered container: {body}"
        );
    }
}
