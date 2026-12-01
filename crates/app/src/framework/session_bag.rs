//! The per-module session bag helpers — the thin app-level read/write path
//! over [`Session::for_module`] / [`Session::update`] for the spider4
//! `$session[module]` per-module storage (myshop's consumers: the
//! `<selector>_<field>` selector fields the list screens persist, screen
//! tags, and the cart lines — spec §4.4).
//!
//! Copied from spider7's `crates/app/src/framework/session_bag.rs`
//! (myshop-port ticket 05); spider7's bank 01 was the first consumer.
//!
//! [`AppRequest`] owns its loaded session by value, so the write path is
//! clone→mutate→`save(&req.store())`; `get` reads the loaded session
//! directly. All three are no-ops / `None` for a session-less request
//! (the landing doesn't reach the bag).
//!
//! Provenance: spider4's `$session[mod]` per-module storage.

use common::framework::json::JSon;

use crate::framework::request::AppRequest;

/// Read a bag value as a string: `Some` for a `String` (or a numeric —
/// coerced to its decimal text) entry under `module`/`key` in the
/// request's loaded session; `None` when the session or entry is absent.
pub fn get(req: &AppRequest, module: &str, key: &str) -> Option<String> {
    req.session
        .as_ref()
        .and_then(|s| match s.for_module(module).get(key) {
            Some(JSon::String(v)) => Some(v.clone()),
            Some(JSon::Int(v)) => Some(v.to_string()),
            Some(JSon::Long(v)) => Some(v.to_string()),
            _ => None,
        })
}

/// Write a bag value (string; the bag's values — selector fields, screen
/// tags, the cart lines — are all string-shaped). clone→mutate→save;
/// no-op when the request has no session.
///
/// **One key per request:** the clone is of the request's *loaded* session
/// (not the on-disk file), so two `set` calls in the same request each
/// start from the same in-memory snapshot and the last save wins the
/// whole file. For a multi-key write in one request, use [`write`].
/// The single-value write lands ahead of the screen that needs it (the
/// shop/office modules, tickets 09–13); the bin-target dead-code lint is
/// allowed until then.
#[allow(dead_code)]
pub fn set(req: &AppRequest, module: &str, key: &str, value: &str) {
    write(req, module, &[(key.to_string(), value)]);
}

/// Write several bag values in one clone→mutate→save (the ticket-02
/// selector rewrite — every field of the selector is written when the
/// request carries its params). Keys are owned (they're built per call,
/// e.g. `Spec::session_key`), values borrowed. No-op when the request has
/// no session.
pub fn write(req: &AppRequest, module: &str, pairs: &[(String, &str)]) {
    if pairs.is_empty() {
        return;
    }
    let Some(mut s) = req.session.clone() else {
        return;
    };
    for (key, value) in pairs {
        s.update(module, key, Some(JSon::String(value.to_string())));
    }
    s.save(&req.store());
}

/// The exact `Set-Cookie` write-back every session write rides with
/// (ADR-0008: the `mshop=<id>` session id + the exact
/// `Path=/; HttpOnly` attribute string). One seam the shop's cart /
/// checkout actions and the office's settings / theme actions both
/// format through — the wire literal lives in exactly one place.
pub fn session_cookie(session_id: &str) -> String {
    format!("mshop={session_id}; Path=/; HttpOnly")
}

/// Remove a bag value (the selector's `reset` mechanic, ticket 02).
/// clone→mutate→save; no-op when the request has no session.
#[allow(dead_code)]
// bank 02: the DataSelector port calls `clear` on the selector's reset.
pub fn clear(req: &AppRequest, module: &str, key: &str) {
    let Some(mut s) = req.session.clone() else {
        return;
    };
    s.update(module, key, None);
    s.save(&req.store());
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::framework::session::{SessionStore, SessionStrategy};

    /// A temp OnDisk dir + a saved session; the (dir, id) pair drives
    /// [`AppRequest::from_env`] the way a spawned request would.
    fn session_fixture(tag: &str) -> (String, String, SessionStore) {
        let dir = std::env::temp_dir().join(format!("myshop_bag_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let user = common::misc::logged_in::User {
            employee_number: "E001".into(),
            full_name: "Somchai Sample".into(),
            access_level_code: "1".into(),
            accessible_modules: vec!["shop".into()],
            external_employee: false,
        };
        let store = SessionStore::with_dir(SessionStrategy::OnDisk, dir.to_str().unwrap());
        let mut s = store.create(&user);
        let id = s.session_id().to_string();
        s.save(&store);
        (dir.to_str().unwrap().to_string(), id, store)
    }

    fn req(dir: &str, id: &str) -> AppRequest {
        // A fresh `from_env` re-reads the on-disk session file — the same
        // load path a spawned CGI process takes, so two `from_env` calls
        // stand for two requests.
        AppRequest::from_env(
            vec![
                ("MYSHOP_SESSIONS_DIR".to_string(), dir.to_string()),
                ("HTTP_COOKIE".to_string(), format!("mshop={id}")),
            ],
            "",
        )
    }

    #[test]
    fn get_absent_value_is_none() {
        let (dir, id, _store) = session_fixture("get_absent");
        assert_eq!(get(&req(&dir, &id), "shop", "company_kind"), None);
    }

    #[test]
    fn set_persists_across_requests_and_clear_removes_it() {
        let (dir, id, _store) = session_fixture("round_trip");
        // Request 1: write.
        let r1 = req(&dir, &id);
        set(&r1, "shop", "company_kind", "PRIVATE");
        // Request 2: the value round-trips through the on-disk file.
        assert_eq!(
            get(&req(&dir, &id), "shop", "company_kind"),
            Some("PRIVATE".to_string())
        );
        // Request 3: clear, and request 4 sees it gone.
        let r3 = req(&dir, &id);
        clear(&r3, "shop", "company_kind");
        assert_eq!(get(&req(&dir, &id), "shop", "company_kind"), None);
    }

    #[test]
    fn two_sets_in_one_request_last_write_wins_but_write_lands_every_key() {
        let (dir, id) = {
            let (d, i, _s) = session_fixture("multi");
            (d, i)
        };
        let r1 = req(&dir, &id);
        // The documented one-key-per-`set` rule: each `set` clones the same
        // in-memory session, so the second save drops the first key.
        set(&r1, "shop", "first", "1");
        set(&r1, "shop", "second", "2");
        let r2 = req(&dir, &id);
        assert_eq!(get(&r2, "shop", "first"), None);
        assert_eq!(get(&r2, "shop", "second"), Some("2".to_string()));
        // `write` lands every key in one request.
        let r3 = req(&dir, &id);
        write(
            &r3,
            "shop",
            &[("third".into(), "3"), ("fourth".into(), "4")],
        );
        let r4 = req(&dir, &id);
        assert_eq!(get(&r4, "shop", "third"), Some("3".to_string()));
        assert_eq!(get(&r4, "shop", "fourth"), Some("4".to_string()));
    }

    #[test]
    fn bag_entries_are_module_namespaced() {
        let (dir, id, _store) = session_fixture("namespacing");
        let r = req(&dir, &id);
        set(&r, "shop", "tag", "x");
        assert_eq!(
            get(&r, "home", "tag"),
            None,
            "other modules' bags are untouched"
        );
        assert_eq!(get(&req(&dir, &id), "shop", "tag"), Some("x".to_string()));
    }

    #[test]
    fn get_coerces_numeric_bag_entries_to_text() {
        // The ticket 02 DataSelector port writes int-typed selector values
        // straight into the session bag; `get` reads them back as text.
        let (dir, id, _store) = session_fixture("numeric");
        let r0 = req(&dir, &id);
        {
            let mut s = r0.session.clone().unwrap();
            s.update("shop", "account_id", Some(JSon::Int(7)));
            s.save(&r0.store());
        }
        assert_eq!(
            get(&req(&dir, &id), "shop", "account_id"),
            Some("7".to_string())
        );
    }

    #[test]
    fn writes_without_a_session_are_noops() {
        let bare = AppRequest::from_env(
            vec![("MYSHOP_SESSIONS_DIR".to_string(), "/tmp/nowhere".into())],
            "",
        );
        set(&bare, "shop", "k", "v");
        clear(&bare, "shop", "k");
        assert_eq!(get(&bare, "shop", "k"), None);
    }
}
