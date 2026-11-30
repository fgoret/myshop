//! Static-asset guard (myshop-port ticket 05): the vendored files under
//! `crates/app/static/` — htmx, Font Awesome 6.5.1 (css + webfonts), Inter
//! (woff2 + local css), Noto Sans Thai (woff2 + local css), and
//! `myshop.css` (placeholder until ticket 08) — exist on disk, are
//! non-empty, and internally consistent (every font the local Inter /
//! Noto css references ships alongside it). Apache serves this directory
//! tree as `/myshop/static/`.
//!
//! Mirrors the source `spider7` crate `app`'s `tests/static_tree.rs`
//! (vendored-file existence + the Inter / Noto local-css pins); the
//! `spider7.css` bank/fo/domain CSS pins stay with their domain tickets
//! (the `.myshop-table*` chrome is ticket 08's surface).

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

/// The placeholder `myshop.css` (ticket 05) keeps the base font stack that
/// the Inter / Noto pairing requires (Thai glyphs from Noto Sans Thai,
/// everything else from Inter); ticket 08 replaces the whole file.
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
