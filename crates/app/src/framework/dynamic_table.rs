//! The ADR-0010 dynamic list-table contract (bank 02, spec §6; the
//! 2026-11-23 amendment — bank 21): the three renderings a list screen
//! serves on one URL —
//!
//! Copied from spider7's `crates/app/src/framework/dynamic_table.rs`
//! (myshop-port ticket 05): the `myshop-table*` css markers re-prefix
//! spider7's `bank-table*` family, and [`BARE_CGI`] (spider7's
//! `framework::bank` / `framework::fo` const) moves here — myshop has no
//! bank module, and the bare-cgi action target is framework-level. The
//! "bank" ticket references below are spider7's own; the ADR is spider7's
//! `docs/adr/0010-dynamic-list-tables.md`.
//!
//!
//! - **First page** (no `HX-Request`): the container + the selector form +
//!   the sticky `<thead>` + the **first 50 rows server-rendered** + the
//!   continuing sentinel (`&offset=50`) — or the end marker when the
//!   matching set is under 50. The amendment retires the classic
//!   full-table wire arm: **no response carries more than [`CHUNK_SIZE`]
//!   data rows**, and a no-JS browser sees the first 50 rows + the "…"
//!   sentinel row and stops there (no longer a designed-for case — the
//!   thousands-to-millions directive, ADR-0010 amendment 2026-11-23).
//! - **Shell** (`HX-Request`, no `offset`): the container's inner content —
//!   the selector form, the sticky `<thead>`, an **empty** `<tbody>` — with
//!   the bottom sentinel fetching chunk 0 on scroll-into-view
//!   (`hx-trigger="intersect"` — the 2026-11-24 amendment's on-demand
//!   trigger; in the shell's empty tbody the sentinel is already inside
//!   the visible region, so the fetch fires immediately). Served
//!   as the htmx response to a selector-form submit (the form's
//!   `hx-target` is the container, so the shell replaces the whole table in
//!   place and the sentinel restarts the series from chunk 0). The shell
//!   carries the `.myshop-table-scroll` region so the sticky header pins
//!   inside the scroll box after the swap, exactly as on the first page.
//! - **Chunk** (`HX-Request` + `offset`): a uniform **50-row** slice
//!   (`[offset, offset + CHUNK_SIZE)`), rows + the next sentinel (at
//!   `offset + 50`) when the slice is full, else the end marker. The
//!   request carries **only `offset`** — the filter state lives in the
//!   session-persisted selector (ADR-0010; `framework::selector`).
//!
//! The sentinel is a `<tr>` inside the `<tbody>` that replaces itself
//! (`hx-target="#myshop-table-sentinel"` + `hx-swap="outerHTML"`): the chunk's
//! rows + fresh sentinel swap in where the old sentinel stood, staying valid
//! table markup. The trigger is on-demand (the ADR-0010 2026-11-24
//! amendment): the vendored `static/table-observer.js`
//! `IntersectionObserver` — rooted on the `.myshop-table-scroll` region with
//! a 500px pre-fetch margin — dispatches the sentinel's
//! `hx-trigger="intersect"` event when it scrolls near the region's visible
//! bottom, and re-attaches to the fresh sentinel on each `htmx:afterSwap`
//! (the end marker's missing `hx-get` stops the series). The retired
//! `hx-trigger="load"` fired on DOM insertion and chained every chunk
//! back-to-back on page open. A slice shorter than [`CHUNK_SIZE`] ends the
//! series — a row count exactly divisible by 50 costs one extra empty fetch
//! (the ADR's uniform 50-row mechanic, pinned).
//!
//! The table lives inside the `.myshop-table-scroll` region (the ADR-0010
//! amendment's fixed scroll box, marker-scoped CSS in
//! `static/css/myshop.css`): the page scroll is off, the region owns the
//! remaining viewport, and the sticky `<thead>` pins **inside** it — the
//! spreadsheet shape.
//!
//! **The sticky footer (bank 36):** a list screen's table can carry a
//! `<tfoot>` — the screen's "Add …" button row (`myshop-table-foot`,
//! [`add_foot_row`]) — after the `<tbody>`. The shell + the first page
//! take it as the `tfoot` parameter; the chunk responses carry no tfoot,
//! so the footer persists across chunk swaps. The sentinel "…" row sits
//! *under* the footer at the region's very bottom (occluded while a chunk
//! is in flight — the settled known behavior: the IntersectionObserver
//! is layout-based with its 500px `rootMargin`, so chunking is
//! unaffected).
//!
//! Provenance: ADR-0010 (`docs/adr/0010-dynamic-list-tables.md`, incl. the
//! 2026-11-23 + 2026-11-24 amendments); the htmx attributes use the vendored
//! htmx 2.0.11 (`intersect` trigger — the custom event
//! `static/table-observer.js` dispatches —, `outerHTML` swap).
//!
//! The contract lands ahead of the list screens (ticket 09's storefront
//! products, ticket 13's office product list), so the bin-target
//! dead-code lint is allowed until they wire up (the test target
//! constructs every rendering — the same shape spider7's `selector`
//! module uses).
#![allow(dead_code)]

use maud::html;

use common::framework::language::Language;

use crate::framework::i18n::t;
use crate::framework::page::Pre;
use crate::framework::request::AppRequest;

/// The bare CGI path (`myshop.cgi`) a classic GET form targets as its
/// `action` — the spider4 `/#{$application}` analog, app-wide relative.
/// Mirrors spider7's `framework::bank::BARE_CGI` (the ticket 05 re-prefix
/// moves it to the framework level: myshop has no bank module).
pub const BARE_CGI: &str = "myshop.cgi";

/// The uniform chunk size (ADR-0010: 50 rows, one size).
pub const CHUNK_SIZE: usize = 50;

/// The sentinel row's `id` — fixed across bank tables (one table per page).
const SENTINEL_ID: &str = "myshop-table-sentinel";

/// The request's `offset` chunk param (the ADR-0010 chunk requests carry
/// only `offset`): `i64`-parse, clamped to zero when absent, non-numeric,
/// or negative (the first-page request has no offset at all → 0).
pub fn offset_of(req: &AppRequest) -> usize {
    req.params
        .get("offset")
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|n| *n >= 0)
        .unwrap_or(0) as usize
}

/// The selector form (shared by the first page and the shell): a GET
/// form whose fields are the session selector's params
/// (`<selector>_<field>`). The routing carrier is the `hx-get` (set to
/// `base_url`): with htmx, submitting swaps the shell into the container
/// (filter change ⇒ refetch from chunk 0). The `action` is the bare
/// [`BARE_CGI`] `myshop.cgi` — the no-JS classic-submit target (a same-path
/// GET submit drops the `action`'s query string; the form carries no
/// hidden routing fields, the `hx-get` owns that wire, so the no-JS
/// `m`/`c` loss lands on home either shape). `fields` is the form's
/// inner markup (the screen's labeled inputs, named after the selector
/// fields).
///
/// The `.myshop-selector` form is the grid filter panel (bank 28,
/// `static/css/myshop.css`): the screen's `selector_fields` emit one
/// `<div class="myshop-filter-group">` cell per filter field (label on
/// top, input below), the day/month/year triple inside a
/// `<div class="myshop-date-triple">` (one line within its cell), the
/// search submit carrying `class="myshop-search-btn"` (its own
/// right-aligned row). A bare form (empty `fields`) collapses via
/// `.myshop-selector:empty`.
pub fn selector_form(container: &str, base_url: &str, fields: Pre) -> Pre {
    html! {
        form id=(format!("{container}-selector"))
             class="myshop-selector"
             method="get"
             action=(maud::PreEscaped(BARE_CGI))
             hx-get=(maud::PreEscaped(base_url))
             hx-target=(format!("#{container}")) {
            (fields)
        }
    }
}

/// The htmx **shell** fragment — the container's inner content on a
/// selector-form submit: the selector form + the `.myshop-table-scroll`
/// region carrying the sticky-header table with the empty `<tbody>` + the
/// offset-0 sentinel (+ the sticky footer row, bank 36).
///
/// `container` — the container div's `id` (the selector form's
/// `hx-target="#{container}"`).
/// `base_url` — the screen's list URL without the offset/selector params
/// (`framework::bank::url_for(c, a, None, &[])`); the sentinel appends
/// `&offset=`.
/// `colspan` — the table's column count (the sentinel row's `colspan`).
/// `selector_fields` / `thead` — the screen's form fields and the header
/// row (`<tr><th>…</th></tr>`).
/// `tfoot` — the screen's sticky footer row ([`add_foot_row`], bank 36)
/// or `None` (the probe dev screen): emitted inside the
/// `table.myshop-table-grid` **after** the `<tbody>` — the chunk
/// responses carry no tfoot, so the footer persists across chunk swaps.
pub fn shell(
    container: &str,
    base_url: &str,
    colspan: u32,
    selector_fields: Pre,
    thead: Pre,
    tfoot: Option<Pre>,
) -> Pre {
    html! {
        (selector_form(container, base_url, selector_fields))
        div class="myshop-table-scroll" {
            table class="myshop-table-grid" {
                thead class="myshop-table-head" { (thead) }
                tbody {
                    (sentinel_tr(base_url, colspan, 0))
                }
                @if let Some(foot) = tfoot {
                    tfoot { (foot) }
                }
            }
        }
    }
}

/// The sticky footer's "Add …" button row (bank 36): the
/// `myshop-table-foot` row — **not** `myshop-row` (the shell's
/// `!contains("myshop-row")` pin) and no `data-href` (ticket 29's
/// `tr[data-href]{ cursor:pointer }` rule would otherwise make the whole
/// footer row look clickable) — whose colspan cell left-aligns the
/// compact house primary link to the screen's no-id add URL (the removed
/// sub-nav add item's target, the full-page navigation — no `id`). The
/// CSS mirrors the sticky thead: `.myshop-table-grid tfoot td` at
/// `bottom:0`, opaque `--header-bg`, the sentinel "…" row settling
/// occluded at the region's very bottom (the settled known behavior — the
/// IntersectionObserver is layout-based with its 500px `rootMargin`).
pub fn add_foot_row(lang: Language, colspan: u32, en: &str, th: &str, url: &str) -> Pre {
    html! {
        tr class="myshop-table-foot" {
            td colspan=(colspan) {
                a class="btn-primary myshop-add-btn"
                 href=(maud::PreEscaped(url)) { (t(lang, en, th)) }
            }
        }
    }
}

/// The **first-page** fragment (no `HX-Request`, the ADR-0010 amendment's
/// replacement of the classic arm): the container div carrying the
/// selector form + the `.myshop-table-scroll` region with the sticky-header
/// table, the **first [`CHUNK_SIZE`] rows server-rendered**, and the
/// continuing sentinel (`&offset=50`) when the fetch is full — or the
/// end marker when the matching set is under 50 (0 rows = the
/// unreachable-DB / empty-set degrade; a count exactly at the boundary is
/// a full fetch and the series walks to the divisible-by-50 end).
///
/// `container` — the container div's `id` (the selector form's
/// `hx-target="#{container}"`).
/// `base_url` — the screen's list URL without the offset/selector params;
/// the sentinel appends `&offset=`.
/// `colspan` — the table's column count (the sentinel row's `colspan`).
/// `selector_fields` / `thead` — the screen's form fields and the header
/// row. `rows` / `row_count` — the chunk-0 body and its row count
/// (≤ [`CHUNK_SIZE`]). `tfoot` — the screen's sticky footer row
/// ([`add_foot_row`], bank 36) or `None` (the probe dev screen), emitted
/// after the `<tbody>` exactly as in [`shell`].
#[allow(clippy::too_many_arguments)] // the 7 first-page render inputs + the bank-36 tfoot
pub fn first_page(
    container: &str,
    base_url: &str,
    colspan: u32,
    selector_fields: Pre,
    thead: Pre,
    rows: Pre,
    row_count: usize,
    tfoot: Option<Pre>,
) -> Pre {
    html! {
        div id=(container.to_string()) class="myshop-table" {
            (selector_form(container, base_url, selector_fields))
            div class="myshop-table-scroll" {
                table class="myshop-table-grid" {
                    thead class="myshop-table-head" { (thead) }
                    tbody {
                        @if row_count == CHUNK_SIZE {
                            (rows)
                            (sentinel_tr(base_url, colspan, CHUNK_SIZE))
                        } @else {
                            (rows)
                            (end_tr(colspan))
                        }
                    }
                    @if let Some(foot) = tfoot {
                        tfoot { (foot) }
                    }
                }
            }
        }
    }
}

/// A list-table chunk fragment (`HX-Request` + `offset`): the
/// `[offset, offset + CHUNK_SIZE)` rows, then the **next** sentinel (at
/// `offset + CHUNK_SIZE`) when `row_count == CHUNK_SIZE`, else the end
/// marker (a slice shorter than the chunk size ends the series; 0 rows is
/// the past-the-end arm).
pub fn chunk(base_url: &str, colspan: u32, offset: usize, row_count: usize, rows: Pre) -> Pre {
    if row_count == CHUNK_SIZE {
        html! {
            (rows)
            (sentinel_tr(base_url, colspan, offset + CHUNK_SIZE))
        }
    } else {
        html! {
            (rows)
            (end_tr(colspan))
        }
    }
}

/// The on-demand sentinel row: `hx-trigger="intersect"` fires when the
/// vendored `static/table-observer.js` IntersectionObserver scrolls the
/// row within 500px of the `.myshop-table-scroll` region's visible bottom
/// (the ADR-0010 2026-11-24 amendment's scroll-proximity trigger — the
/// retired `load` trigger's DOM-insertion cascade), and
/// `hx-swap="outerHTML"` makes the chunk replace the row in place.
fn sentinel_tr(base_url: &str, colspan: u32, offset: usize) -> Pre {
    html! {
        tr id=(SENTINEL_ID.to_string())
           class="myshop-sentinel"
           hx-get=(maud::PreEscaped(format!("{base_url}&offset={offset}")))
           hx-trigger="intersect"
           hx-target=(format!("#{SENTINEL_ID}"))
           hx-swap="outerHTML" {
            td colspan=(colspan) { "…" }
        }
    }
}

/// The series' end marker: the sentinel id without the `hx-get` (nothing
/// to fetch) + the `-end` class.
fn end_tr(colspan: u32) -> Pre {
    html! {
        tr id=(SENTINEL_ID.to_string()) class="myshop-sentinel myshop-sentinel-end" {
            td colspan=(colspan) { }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework::page::join;
    use maud::html;

    fn thead() -> Pre {
        html! {
            tr { th { "No." } th { "Name" } th { "Note" } }
        }
    }

    fn fields() -> Pre {
        html! {
            label for="probe-name" { "Name" }
            input id="probe-name" class="field" name="probe_selector_name" type="text" {}
        }
    }

    /// The bank-36 sticky footer's "Add …" button row (the spawn pins'
    /// byte shape, mirrored at each URL-quirk screen).
    fn foot() -> Pre {
        add_foot_row(
            Language::En,
            3,
            "Add Probe",
            "เพิ้ม",
            "?m=bank&c=probe&a=edit",
        )
    }

    fn rows(n: usize) -> Pre {
        join((0..n).map(|i| {
            html! {
                tr class="myshop-row" { td { (i) } td { (format!("probe-{i}")) } td { "probe" } }
            }
        }))
    }

    /// The byte-pins the spawn tests mirror on the wire.
    #[test]
    fn the_shell_pins_the_empty_tbody_and_the_offset_zero_sentinel() {
        let out = shell(
            "probe",
            "?m=bank&c=probe&a=list",
            3,
            fields(),
            thead(),
            Some(foot()),
        )
        .into_string();
        // The selector form: htmx GET targeting the container (the bare
        // `myshop.cgi` action is the no-JS fallback target; the `hx-get` is
        // the routing carrier). Maud splices the URL `PreEscaped`, so the
        // query-string `&` separators stay literal on the wire (the
        // page.rs convention).
        assert!(
            out.contains(
                r##"<form id="probe-selector" class="myshop-selector" method="get" action="myshop.cgi" hx-get="?m=bank&c=probe&a=list" hx-target="#probe">"##
            ),
            "the form's htmx wiring: {out}"
        );
        // The scroll region (the ADR-0010 amendment) wraps the sticky
        // header + the empty tbody carrying the sentinel.
        assert!(
            out.contains(r#"<div class="myshop-table-scroll">"#),
            "the scroll region: {out}"
        );
        assert!(
            out.contains(
                r##"<thead class="myshop-table-head"><tr><th>No.</th><th>Name</th><th>Note</th></tr></thead>"##
            ),
            "the thead: {out}"
        );
        assert!(
            out.contains(
                r##"<tr id="myshop-table-sentinel" class="myshop-sentinel" hx-get="?m=bank&c=probe&a=list&offset=0" hx-trigger="intersect" hx-target="#myshop-table-sentinel" hx-swap="outerHTML"><td colspan="3">…</td></tr>"##
            ),
            "the offset-0 sentinel: {out}"
        );
        // The bank-36 sticky footer: emitted after the tbody, the
        // `myshop-table-foot` row (not `myshop-row`, no `data-href`) with the
        // compact primary link's byte shape.
        assert!(
            out.contains(
                r##"</tbody><tfoot><tr class="myshop-table-foot"><td colspan="3"><a class="btn-primary myshop-add-btn" href="?m=bank&c=probe&a=edit">Add Probe</a></td></tr></tfoot>"##
            ),
            "the tfoot after the tbody: {out}"
        );
        assert!(
            !out.contains("myshop-row"),
            "the footer row is not a myshop-row: {out}"
        );
        assert!(
            !out.contains("data-href"),
            "no row-click on the footer: {out}"
        );
        // The None arm (the probe dev screen): no tfoot element at all.
        let bare = shell(
            "probe",
            "?m=bank&c=probe&a=list",
            3,
            fields(),
            thead(),
            None,
        )
        .into_string();
        assert!(
            !bare.contains("<tfoot"),
            "the None tfoot emits nothing: {bare}"
        );
    }

    #[test]
    fn a_full_chunk_pins_the_rows_and_the_next_sentinel() {
        let out = chunk("?m=bank&c=probe&a=list", 3, 0, CHUNK_SIZE, rows(CHUNK_SIZE)).into_string();
        assert_eq!(
            out.matches(r#"class="myshop-row""#).count(),
            CHUNK_SIZE,
            "all 50 rows: {out}"
        );
        assert!(
            out.contains(r#"hx-get="?m=bank&c=probe&a=list&offset=50""#),
            "the next sentinel advances the offset: {out}"
        );
        assert!(
            !out.contains("myshop-sentinel-end"),
            "no end marker on a full chunk: {out}"
        );
    }

    #[test]
    fn a_short_chunk_pins_the_rows_and_the_end_marker() {
        let out = chunk("?m=bank&c=probe&a=list", 3, 50, 5, rows(5)).into_string();
        assert!(
            out.contains(
                r##"<tr id="myshop-table-sentinel" class="myshop-sentinel myshop-sentinel-end">"##
            ),
            "the end marker: {out}"
        );
        assert!(
            !out.contains("hx-get"),
            "the end marker fetches nothing: {out}"
        );
    }

    #[test]
    fn the_past_end_chunk_is_the_end_marker_alone() {
        let out = chunk("?m=bank&c=probe&a=list", 3, 100, 0, rows(0)).into_string();
        assert_eq!(
            out,
            r##"<tr id="myshop-table-sentinel" class="myshop-sentinel myshop-sentinel-end"><td colspan="3"></td></tr>"##,
            "0 rows + end marker only: {out}"
        );
    }

    /// First-page pin (the ADR-0010 amendment): a full chunk-0 fetch
    /// (50 of more) server-renders the 50 rows + the continuing sentinel
    /// at `&offset=50` — never the full set, no end marker.
    #[test]
    fn the_first_page_with_a_full_fetch_pins_the_rows_and_the_continuing_sentinel() {
        let out = first_page(
            "probe",
            "?m=bank&c=probe&a=list",
            3,
            fields(),
            thead(),
            rows(CHUNK_SIZE),
            CHUNK_SIZE,
            Some(foot()),
        )
        .into_string();
        assert!(
            out.starts_with(r#"<div id="probe" class="myshop-table">"#),
            "the container div: {out}"
        );
        assert!(
            out.contains(r#"<div class="myshop-table-scroll">"#),
            "the scroll region: {out}"
        );
        assert_eq!(
            out.matches(r#"class="myshop-row""#).count(),
            CHUNK_SIZE,
            "the first 50 rows: {out}"
        );
        assert!(
            out.contains(r#"hx-get="?m=bank&c=probe&a=list&offset=50""#),
            "the continuing sentinel: {out}"
        );
        assert!(
            !out.contains("myshop-sentinel-end"),
            "no end marker on a full fetch: {out}"
        );
        assert!(
            out.contains(r#"<thead class="myshop-table-head">"#),
            "the sticky header class: {out}"
        );
        // The bank-36 sticky footer: the `myshop-table-foot` row after the
        // continuing sentinel's tbody close (the settled known behavior —
        // the sentinel sits *under* the opaque footer).
        assert!(
            out.contains(
                r##"</tbody><tfoot><tr class="myshop-table-foot"><td colspan="3"><a class="btn-primary myshop-add-btn" href="?m=bank&c=probe&a=edit">Add Probe</a></td></tr></tfoot>"##
            ),
            "the tfoot after the continuing sentinel: {out}"
        );
    }

    /// First-page pin: a fetch shorter than the chunk (here 25 of more)
    /// carries every row + the end marker — the series is done on the
    /// wire.
    #[test]
    fn the_first_page_with_a_short_fetch_pins_the_rows_and_the_end_marker() {
        let out = first_page(
            "probe",
            "?m=bank&c=probe&a=list",
            3,
            fields(),
            thead(),
            rows(25),
            25,
            None,
        )
        .into_string();
        assert_eq!(
            out.matches(r#"class="myshop-row""#).count(),
            25,
            "every row: {out}"
        );
        assert!(
            out.contains(
                r##"<tr id="myshop-table-sentinel" class="myshop-sentinel myshop-sentinel-end">"##
            ),
            "the end marker: {out}"
        );
        assert!(
            !out.contains("&offset="),
            "the end marker fetches nothing (the selector form's \
             action carries no offset): {out}"
        );
    }

    /// First-page pin: a 0-row fetch (the unreachable-DB / empty-set
    /// degrade) is the end marker alone inside the container.
    #[test]
    fn the_first_page_with_a_zero_row_fetch_is_the_end_marker_alone() {
        let out = first_page(
            "probe",
            "?m=bank&c=probe&a=list",
            3,
            fields(),
            thead(),
            rows(0),
            0,
            None,
        )
        .into_string();
        assert!(
            out.contains(r#"<div id="probe" class="myshop-table">"#),
            "the container div: {out}"
        );
        assert_eq!(
            out.matches(r#"class="myshop-row""#).count(),
            0,
            "no data rows: {out}"
        );
        assert!(out.contains("myshop-sentinel-end"), "the end marker: {out}");
        assert!(
            !out.contains("&offset="),
            "nothing to fetch (the selector form's action carries no \
             offset): {out}"
        );
    }

    #[test]
    fn offset_of_parses_clamps_and_defaults() {
        fn off(params: &[(&str, &str)]) -> usize {
            let req = AppRequest::from_env(
                params
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
                "",
            );
            offset_of(&req)
        }
        assert_eq!(off(&[("QUERY_STRING", "m=bank&offset=50")]), 50);
        assert_eq!(
            off(&[("QUERY_STRING", "m=bank&offset=0")]),
            0,
            "0 is a real chunk offset"
        );
        assert_eq!(off(&[("QUERY_STRING", "m=bank")]), 0, "absent → 0");
        assert_eq!(
            off(&[("QUERY_STRING", "m=bank&offset=garbage")]),
            0,
            "non-numeric → 0"
        );
        assert_eq!(
            off(&[("QUERY_STRING", "m=bank&offset=-3")]),
            0,
            "negative → 0"
        );
    }
}
