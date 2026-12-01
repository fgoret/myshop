//! Static-asset guard (myshop-port ticket 05; ticket 08 adds the
//! `myshop.css` 35-token contract pins, the logo PNG pins, and the
//! no-source-branding-string gate): the vendored files under
//! `crates/app/static/` — htmx, Font Awesome 6.5.1 (css + webfonts),
//! Inter (woff2 + local css), Noto Sans Thai (woff2 + local css),
//! `myshop.css` (the adapted spider7 stylesheet), and the generated
//! logo mark (`logo/myshop-64.png` favicon + `logo/myshop-512.png`
//! og image) — exist on disk, are non-empty, and internally
//! consistent (every font the local Inter / Noto css references ships
//! alongside it). Apache serves this directory tree as
//! `/myshop/static/`.
//!
//! Mirrors the source `spider7` crate `app`'s `tests/static_tree.rs`
//! (vendored-file existence + the Inter / Noto local-css pins).

const STATIC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/static");

/// Assert `STATIC/<path>` is an existing, non-empty file.
fn non_empty(path: &str) {
    let full = format!("{STATIC}/{path}");
    let meta =
        std::fs::metadata(&full).unwrap_or_else(|e| panic!("missing static asset {full}: {e}"));
    assert!(meta.is_file(), "{full} is not a file");
    assert!(meta.len() > 0, "{full} is empty");
}

/// Every `url(inter/...)` path the local Inter css references.
fn referenced_inter_files(css: &str) -> Vec<String> {
    referenced_font_files(css, "url(inter/")
}

/// Every `url(noto-thai/...)` path the local Noto Sans Thai css references.
fn referenced_noto_thai_files(css: &str) -> Vec<String> {
    referenced_font_files(css, "url(noto-thai/")
}

/// Scan `css` for `url(<prefix>…)` refs and return the path each encloses —
/// the shared shape of the Inter / Noto local-font reference checks.
fn referenced_font_files(css: &str, prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = css;
    while let Some(i) = rest.find(prefix) {
        let after = &rest[i + prefix.len()..];
        let end = after
            .find(')')
            .unwrap_or_else(|| panic!("closing paren after {prefix}…"));
        out.push(after[..end].to_string());
        rest = &after[end..];
    }
    out
}

#[test]
fn vendored_static_files_exist_and_are_non_empty() {
    for path in [
        "htmx.js",
        "htmx.min.js",
        "table-observer.js",
        "css/myshop.css",
        "fontawesome/css/all.css",
        "fontawesome/css/all.min.css",
        "fontawesome/webfonts/fa-solid-900.woff2",
        "fontawesome/webfonts/fa-solid-900.ttf",
        "fontawesome/webfonts/fa-regular-400.woff2",
        "fontawesome/webfonts/fa-regular-400.ttf",
        "fontawesome/webfonts/fa-brands-400.woff2",
        "fontawesome/webfonts/fa-brands-400.ttf",
        "fontawesome/webfonts/fa-v4compatibility.woff2",
        "fontawesome/webfonts/fa-v4compatibility.ttf",
        "fonts/inter.css",
        "fonts/noto-thai.css",
        "fonts/noto-thai/noto-thai-400.woff2",
        "fonts/noto-thai/noto-thai-600.woff2",
        "logo/myshop-64.png",
        "logo/myshop-512.png",
    ] {
        non_empty(path);
    }
}

#[test]
fn inter_css_references_only_shipped_local_woff2_files() {
    let css =
        std::fs::read_to_string(format!("{STATIC}/fonts/inter.css")).expect("read fonts/inter.css");
    let refs = referenced_inter_files(&css);
    // 35 @font-face blocks (5 weights x 7 unicode-range subsets) share 7
    // distinct subset files.
    assert!(
        refs.len() == 35,
        "expected 35 font refs, got {}",
        refs.len()
    );
    let distinct: std::collections::BTreeSet<_> = refs.iter().cloned().collect();
    assert_eq!(distinct.len(), 7, "expected 7 distinct woff2 files");
    for ref_ in &refs {
        // `inter.css` sits at `static/fonts/`; its `url(inter/…)` refs are
        // relative to that file, so the shipped path is `fonts/inter/…`.
        non_empty(&format!("fonts/inter/{ref_}"));
    }
}

#[test]
fn noto_thai_css_references_only_shipped_local_woff2_files() {
    let css = std::fs::read_to_string(format!("{STATIC}/fonts/noto-thai.css"))
        .expect("read noto-thai.css");
    let refs = referenced_noto_thai_files(&css);
    // Two @font-face blocks (400 + 600), each pointing at a shipped local file.
    // The ref is the woff2 filename only; `referenced_noto_thai_files` has
    // already consumed the `noto-thai/` directory, so the shipped path is
    // `fonts/noto-thai/<ref>`.
    assert_eq!(
        refs,
        vec!["noto-thai-400.woff2", "noto-thai-600.woff2"],
        "unexpected noto-thai font refs: {refs:?}"
    );
    for ref_ in &refs {
        non_empty(&format!("fonts/noto-thai/{ref_}"));
    }
}

#[test]
fn noto_thai_css_pins_the_font_family_weights_and_thai_unicode_range() {
    let css = std::fs::read_to_string(format!("{STATIC}/fonts/noto-thai.css"))
        .expect("read noto-thai.css");
    assert!(css.contains("Noto Sans Thai"), "font-family marker missing");
    assert!(
        css.contains("font-weight: 400;"),
        "the 400 @font-face weight is missing"
    );
    assert!(
        css.contains("font-weight: 600;"),
        "the 600 @font-face weight is missing"
    );
    assert!(
        css.contains("unicode-range: U+02D7, U+0303, U+0331, U+0E01-0E5B, U+200C-200D, U+25CC;"),
        "the Thai unicode-range is missing or drifted"
    );
}

/// Guard against vendoring the SAME woff2 for both weights: gstatic's
/// variable Noto Sans Thai hands a variable-capable UA one shared `thai`
/// file for 400 *and* 600. The two shipped files must be distinct woff2s
/// (each a static single-weight instance), so the 600 `@font-face` isn't a
/// byte-for-byte copy of the 400.
#[test]
fn noto_thai_woff2_weights_are_distinct_files() {
    let a = std::fs::read(format!("{STATIC}/fonts/noto-thai/noto-thai-400.woff2"))
        .expect("read noto-thai-400.woff2");
    let b = std::fs::read(format!("{STATIC}/fonts/noto-thai/noto-thai-600.woff2"))
        .expect("read noto-thai-600.woff2");
    for (path, bytes) in [("noto-thai-400.woff2", &a), ("noto-thai-600.woff2", &b)] {
        assert!(
            bytes.starts_with(b"wOF2"),
            "{path} is not a woff2 (missing the `wOF2` magic)"
        );
    }
    assert_ne!(
        a, b,
        "the 400 and 600 Thai woff2 files are byte-identical — one weight \
        vendored for both"
    );
}

/// `myshop.css` (ticket 08) keeps the base font stack that the Inter /
/// Noto pairing requires (Thai glyphs from Noto Sans Thai, everything
/// else from Inter).
#[test]
fn the_base_stack_lists_inter_before_noto_sans_thai() {
    let css = std::fs::read_to_string(format!("{STATIC}/css/myshop.css")).expect("read myshop.css");
    let stack = "font-family:Inter,\"Noto Sans Thai\"";
    assert!(
        css.contains(stack),
        "the base font stack must list Inter first, then \"Noto Sans Thai\" (per-range \
        selection: Thai glyphs from Noto, everything else from Inter)"
    );
}

/// The 35-token contract (spec §4.6, spider7's `:root` set): every theme
/// block — `:root` (the fallback), `html[data-theme]` `default` (the
/// house palette), `dark` (the office dark set), and the five Standard
/// store palettes — must define the whole set, so nothing is inherited
/// across blocks.
#[test]
fn myshop_css_covers_the_35_token_contract_for_every_theme_block() {
    let css = std::fs::read_to_string(format!("{STATIC}/css/myshop.css")).expect("read myshop.css");
    let tokens = [
        "--bg-page",
        "--card-bg",
        "--border-c",
        "--text-primary",
        "--text-muted",
        "--text-faint",
        "--field-bg",
        "--chip-bg",
        "--row-hover",
        "--header-bg",
        "--seg-bg",
        "--seg-active-bg",
        "--seg-active-text",
        "--progress-track",
        "--brand",
        "--hero-grad",
        "--status-keep",
        "--status-keep-bg",
        "--status-review",
        "--status-review-bg",
        "--status-stop",
        "--status-stop-bg",
        "--chart-keep",
        "--chart-review",
        "--chart-stop",
        "--chart-grid",
        "--chart-label",
        "--tooltip-bg",
        "--tooltip-text",
        "--tooltip-border",
        "--card-radius",
        "--card-shadow",
        "--card-border-width",
        "--field-radius",
        "--seg-radius",
    ];
    let blocks = [
        ":root{",
        // The dark set: the office IIFE's attribute + family-class
        // selectors, one shared block.
        r#"html[data-theme="dark"], .dark{"#,
        r#"html[data-theme="default"]{"#,
        r#"html[data-theme="altura"]{"#,
        r#"html[data-theme="sundial"]{"#,
        r#"html[data-theme="pepita"]{"#,
        r#"html[data-theme="hedgerow"]{"#,
        r#"html[data-theme="kinema"]{"#,
    ];
    for sel in blocks {
        // Each block is brace-flat (the token values carry no nested
        // braces): from the opener's `{` to the first `}`.
        let start = css
            .find(sel)
            .unwrap_or_else(|| panic!("missing theme block selector: {sel}"));
        let open = start + sel.len() - 1;
        let end = css[open..]
            .find('}')
            .map(|i| open + i)
            .unwrap_or_else(|| panic!("no closing brace for {sel}"));
        let block = &css[open..=end];
        for tok in tokens {
            assert!(
                block.contains(tok),
                "block {sel} misses token {tok}:\n{block}"
            );
        }
        assert!(
            block.contains("color-scheme"),
            "block {sel} misses color-scheme (the open <select> chrome \
             follows the theme): {block}"
        );
    }
}

/// The `.myshop-table*` contract markers (ticket 05's `dynamic_table.rs`
/// re-prefix of spider7's `bank-table*` family) need their CSS rules to
/// keep the list-table region rendering (spec §4.7: keep the list-table
/// region).
#[test]
fn myshop_css_keeps_the_myshop_table_contract_markers() {
    let css = std::fs::read_to_string(format!("{STATIC}/css/myshop.css")).expect("read myshop.css");
    for marker in [
        ".myshop-table{",
        ".myshop-table-grid",
        ".myshop-table-scroll",
        ".myshop-table-grid tfoot td",
        ".myshop-sentinel",
        ".myshop-add-btn",
        ".myshop-selector",
        ".myshop-filter-group",
        ".myshop-search-btn",
        ".myshop-row:hover",
        "tr[data-href]",
    ] {
        assert!(css.contains(marker), "missing marker rule {marker}");
    }
}

/// The generated PNG mark (spec §4.7: "a basic generated PNG mark —
/// favicon + og image"): both files carry the PNG magic, and the
/// IHDR dimensions are pinned (64×64 favicon, 512×512 og image).
#[test]
fn the_logo_pngs_carry_the_pinned_dimensions() {
    for (path, w, h) in [
        ("logo/myshop-64.png", 64u32, 64u32),
        ("logo/myshop-512.png", 512u32, 512u32),
    ] {
        let full = format!("{STATIC}/{path}");
        let bytes = std::fs::read(&full).unwrap_or_else(|e| panic!("read {full}: {e}"));
        assert!(
            bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "{path} is not a PNG"
        );
        // IHDR: fixed at bytes 8..24 — signature(8) + len(4) + "IHDR"(4)
        // + width(4) + height(4) big-endian.
        assert_eq!(&bytes[12..16], b"IHDR", "{path} missing IHDR");
        let gw = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let gh = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        assert_eq!((gw, gh), (w, h), "{path} dimensions");
    }
}

/// Recollect every text-carrying file (`*.rs` / `*.css` / `*.js`) under
/// `dir` into `out` (the app crate's `src/` + `examples/` + `static/`).
fn collect_text_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries {
        let path = e.unwrap().path();
        if path.is_dir() {
            collect_text_files(&path, out);
        } else if matches!(
            path.extension().and_then(|x| x.to_str()),
            Some("rs" | "css" | "js")
        ) {
            out.push(path);
        }
    }
}

/// The spec's success criterion: zero source-branding strings in the
/// crate sources or static assets (the re-branded port names the source
/// app without naming the source brand). The search term is built by
/// `concat!` so this very file does not carry the literal it hunts for;
/// the check mirrors the acceptance gate `grep -ri <brand> crates/` over
/// the text-carrying files.
#[test]
fn no_source_branding_string_survives_in_the_crate_sources_or_static_assets() {
    // Built from parts so the literal does not appear in this source.
    let needle = concat!("ven", "diac");
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    collect_text_files(std::path::Path::new(env!("CARGO_MANIFEST_DIR")), &mut files);
    let mut bad: Vec<String> = Vec::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        if text.to_lowercase().contains(needle) {
            bad.push(f.display().to_string());
        }
    }
    assert!(bad.is_empty(), "'{needle}' survives in: {}", bad.join(", "));
}
