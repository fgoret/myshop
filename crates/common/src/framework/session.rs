//! Sessions, ported from spider6 `framework.Session` and `framework.ModuleSession`.
//!
//! The source keeps session strategy, an in-memory cache and the id generator
//! as globals on the `Session` object; here they live on a [`SessionStore`]
//! that callers thread through `save` / `delete` / `read` / `create`. This is
//! the idiomatic Rust equivalent of reaching into a singleton.
//!
//! The two DB-backed strategy arms (`InDatabase`) panic with the source's
//! message — that path needs the `Database` layer (ticket 07).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use crate::framework::json::{JArray, JObject, JSon};
use crate::framework::language::Language;
use crate::framework::logger::Logger;
use crate::framework::params_bag::ParamsBag;
use crate::misc::access_level::AccessLevel;
use crate::misc::logged_in::User as LoggedInUser;

/// Directory where on-disk sessions are stored. Mirrors `Session.SESSIONS_DIR`.
pub const SESSIONS_DIR: &str = "/opt/www/spider4/sessions";
/// Session id length. Mirrors `Session.ID_LENGTH`.
pub const ID_LENGTH: usize = 16;
/// Session id filename prefix. Mirrors `Session.ID_PREFIX`, but the source
/// keeps `spd6_` — this port deliberately uses `spd7_` so spider7's session
/// files are distinguished from spider6's in the shared
/// `/opt/www/spider4/sessions` dir (user directive 2026-11-20). Pinned by the
/// app's `home_login` filename assertions (`spd7_{id}`).
pub const ID_PREFIX: &str = "spd7_";

/// Reserved session-info field names. Mirrors the `Session` object constants.
pub const EMPLOYEE_NUMBER: &str = "employeeNumber";
pub const USER_NAME: &str = "userName";
pub const ACCESS_LEVEL_CODE: &str = "accessLevelCode";
pub const ACCESSIBLE_MODULES: &str = "accessibleModules";
pub const FLASH: &str = "flash";
pub const LANGUAGE: &str = "language";

/// Where session state is kept. Mirrors `Session.SessionStrategy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionStrategy {
    InMemory,
    OnDisk,
    InDatabase(String),
}

/// Deterministic-looking alphanumeric generator standing in for the source's
/// `scala.util.Random().alphanumeric` stream. Mirrors `Session.gen`.
struct IdGen {
    state: u64,
}

const ALPHABET: [char; 62] = [
    'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's',
    't', 'u', 'v', 'w', 'x', 'y', 'z', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L',
    'M', 'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '0', '1', '2', '3', '4',
    '5', '6', '7', '8', '9',
];

impl IdGen {
    fn new() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        Self {
            state: t.wrapping_add(0x9E3779B97F4A7C15),
        }
    }

    fn next_alnum(&mut self) -> char {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ALPHABET[((self.state >> 16) % 62) as usize]
    }
}

/// Owns the session strategy, in-memory cache and id generator. Mirrors the
/// mutable state on the source's `object Session`.
pub struct SessionStore {
    strategy: SessionStrategy,
    base_dir: String,
    cache: Mutex<HashMap<String, Session>>,
    gen: Mutex<IdGen>,
}

impl SessionStore {
    /// Create a store for the given strategy, using the default on-disk
    /// directory.
    pub fn new(strategy: SessionStrategy) -> Self {
        Self {
            strategy,
            base_dir: SESSIONS_DIR.to_string(),
            cache: Mutex::new(HashMap::new()),
            gen: Mutex::new(IdGen::new()),
        }
    }

    /// Same as [`Self::new`] but with an on-disk base directory override —
    /// handy for tests that must not touch `/opt/www/spider4/sessions`.
    pub fn with_dir(strategy: SessionStrategy, base_dir: impl Into<String>) -> Self {
        Self {
            strategy,
            base_dir: base_dir.into(),
            cache: Mutex::new(HashMap::new()),
            gen: Mutex::new(IdGen::new()),
        }
    }

    /// The active session strategy.
    pub fn strategy(&self) -> &SessionStrategy {
        &self.strategy
    }

    /// `/opt/www/spider4/sessions/spd7_<id>`. Mirrors `Session.sessionFileName`.
    pub fn session_file_name(&self, id: &str) -> String {
        format!("{}/{ID_PREFIX}{id}", self.base_dir)
    }

    /// Build a new session for a logged-in user. Mirrors `Session.create`.
    pub fn create(&self, user: &LoggedInUser) -> Session {
        let modules: Vec<String> = user.accessible_modules.clone();
        let mut s = JObject::build(&[
            (
                EMPLOYEE_NUMBER.to_string(),
                JSon::String(user.employee_number.clone()),
            ),
            (USER_NAME.to_string(), JSon::String(user.full_name.clone())),
            (
                ACCESS_LEVEL_CODE.to_string(),
                JSon::String(user.access_level_code.clone()),
            ),
            (
                ACCESSIBLE_MODULES.to_string(),
                JSon::Array(JArray::build(
                    modules.iter().map(|m| JSon::String(m.clone())),
                )),
            ),
            (FLASH.to_string(), JSon::Object(JObject::empty())),
            (
                LANGUAGE.to_string(),
                JSon::String(Language::Th.cde().to_string()),
            ),
        ]);
        for m in &modules {
            s = s.add(m.clone(), JSon::Object(JObject::empty()));
        }
        Session {
            session_id: self.create_session_id(),
            infos: s,
            next_flash: JObject::empty(),
            deleted: false,
        }
    }

    /// Read a session back per the active strategy. Mirrors `Session.read`
    /// (the `optDb` argument is irrelevant in the ported strategies).
    pub fn read(&self, session_id: &str) -> Option<Session> {
        match &self.strategy {
            SessionStrategy::InMemory => self.cache.lock().unwrap().get(session_id).cloned(),
            SessionStrategy::InDatabase(_) => None,
            SessionStrategy::OnDisk => {
                let fname = self.session_file_name(session_id);
                if !Path::new(&fname).exists() {
                    return None;
                }
                let content = std::fs::read_to_string(&fname).ok()?;
                match JSon::parse(&content).unwrap_or(JSon::Null) {
                    JSon::Object(obj) => Some(Session {
                        session_id: session_id.to_string(),
                        infos: obj,
                        next_flash: JObject::empty(),
                        deleted: false,
                    }),
                    _ => None,
                }
            }
        }
    }

    fn create_session_id(&self) -> String {
        let mut gen = self.gen.lock().unwrap();
        (0..ID_LENGTH).map(|_| gen.next_alnum()).collect()
    }

    fn cache_insert(&self, session: &Session) {
        self.cache
            .lock()
            .unwrap()
            .insert(session.session_id.clone(), session.clone());
    }

    fn cache_remove(&self, id: &str) {
        self.cache.lock().unwrap().remove(id);
    }
}

/// A session: a stored `JObject` of info plus flash-message buffers. Mirrors
/// the `Session` case class.
#[derive(Debug, Clone)]
pub struct Session {
    session_id: String,
    infos: JObject,
    next_flash: JObject,
    deleted: bool,
}

impl Session {
    /// Direct construction. Mirrors `Session(sessionId, infos)`.
    pub fn new(session_id: impl Into<String>, infos: JObject) -> Self {
        Self {
            session_id: session_id.into(),
            infos,
            next_flash: JObject::empty(),
            deleted: false,
        }
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn infos(&self) -> &JObject {
        &self.infos
    }

    /// Persist the session. Mirrors `Session.save`.
    ///
    /// # Panics
    /// Panics when the strategy is `InDatabase` (not yet implemented).
    pub fn save(&mut self, store: &SessionStore) {
        if !self.deleted {
            self.infos = self
                .infos
                .add(FLASH.to_string(), JSon::Object(self.next_flash.clone()));
            self.next_flash = JObject::empty();
            match &store.strategy {
                SessionStrategy::InMemory => store.cache_insert(self),
                SessionStrategy::InDatabase(_) => {
                    panic!("Database sessions not yet implemented !")
                }
                SessionStrategy::OnDisk => {
                    let fname = store.session_file_name(&self.session_id);
                    let _ = std::fs::write(&fname, self.infos.to_string());
                }
            }
        }
    }

    /// Delete the session. Mirrors `Session.delete`.
    ///
    /// # Panics
    /// Panics when the strategy is `InDatabase` (not yet implemented).
    pub fn delete(&mut self, store: &SessionStore) {
        match &store.strategy {
            SessionStrategy::InMemory => store.cache_remove(&self.session_id),
            SessionStrategy::InDatabase(_) => {
                panic!("Database sessions not yet implemented !")
            }
            SessionStrategy::OnDisk => {
                let fname = store.session_file_name(&self.session_id);
                match std::fs::remove_file(&fname) {
                    Ok(()) => self.deleted = true,
                    Err(e) => Logger::log(&format!("Session delete err: {e}")),
                }
            }
        }
    }

    /// Mirrors `Session.userName`.
    pub fn user_name(&self) -> String {
        self.infos.get_string(USER_NAME, "")
    }

    /// Mirrors `Session.employeeNumber`.
    pub fn employee_number(&self) -> String {
        self.infos.get_string(EMPLOYEE_NUMBER, "")
    }

    /// Mirrors `Session.accessLevel`.
    pub fn access_level(&self) -> AccessLevel {
        AccessLevel::decode(&self.infos.get_string(ACCESS_LEVEL_CODE, ""))
    }

    /// Mirrors `Session.language` — a bad/missing language must not crash.
    pub fn language(&self) -> Language {
        match self.infos.opt_string(LANGUAGE) {
            Some(name) => Language::find(&name),
            None => Language::En,
        }
    }

    /// Mirrors `Session.setLanguage`.
    pub fn set_language(&mut self, l: Language) {
        self.infos = self
            .infos
            .update(LANGUAGE, Some(JSon::String(l.cde().to_string())));
    }

    /// Mirrors `Session.accessibleModules`.
    pub fn accessible_modules(&self) -> Vec<String> {
        match self
            .infos
            .apply_str(ACCESSIBLE_MODULES)
            .unwrap_or(JSon::Null)
        {
            JSon::Array(arr) => arr.items().iter().map(|v| v.to_string()).collect(),
            _ => Vec::new(),
        }
    }

    /// Mirrors `Session.forModule`.
    pub fn for_module(&self, module: &str) -> JObject {
        match self.infos.apply_str(module).unwrap_or(JSon::Null) {
            JSon::Object(o) => o,
            _ => JObject::empty(),
        }
    }

    /// Mirrors `Session.update`.
    pub fn update(&mut self, module: &str, key: &str, opt_val: Option<JSon>) {
        let module_obj = self.for_module(module);
        let updated = module_obj.update(key, opt_val);
        self.infos = self.infos.add(module.to_string(), JSon::Object(updated));
    }

    /// Mirrors `Session.getFlashMessage`.
    pub fn get_flash_message(&self, tag: &str) -> Option<String> {
        match self.infos.nav_str(FLASH).nav_str(tag) {
            JSon::String(s) => Some(s),
            _ => None,
        }
    }

    /// Mirrors `Session.setFlashMessage` (deferred to the next save).
    pub fn set_flash_message(&mut self, tag: &str, msg: &str) {
        self.next_flash = self
            .next_flash
            .add(tag.to_string(), JSon::String(msg.to_string()));
    }

    /// Mirrors `Session.setImmediateMessage` (applies to the live flash now).
    pub fn set_immediate_message(&mut self, tag: &str, msg: &str) {
        let old_flash = self.infos.get_object(FLASH);
        let new_flash = old_flash.add(tag.to_string(), JSon::String(msg.to_string()));
        self.infos = self.infos.add(FLASH.to_string(), JSon::Object(new_flash));
    }

    /// Mirrors `Session.getJSMessage`.
    pub fn get_js_message(&self, tag: &str) -> JSon {
        self.infos.nav_str(FLASH).nav_str(tag)
    }

    /// Mirrors `Session.setJSMessage` (deferred to the next save).
    pub fn set_js_message(&mut self, tag: &str, msg: JSon) {
        self.next_flash = self.next_flash.add(tag.to_string(), msg);
    }

    /// Mirrors `Session.hasMessage`.
    pub fn has_message(&self, tag: &str) -> bool {
        match self.infos.nav_str(FLASH) {
            JSon::Object(o) => o.contains(tag),
            _ => false,
        }
    }
}

/// A per-module session bound to a user. Mirrors `framework.ModuleSession`.
/// The source derives `sessionId` from `db.uuid`; here the caller supplies it
/// (the `Database` layer lands in ticket 07).
#[derive(Debug, Clone)]
pub struct ModuleSession {
    user_name: String,
    user_id: String,
    session_id: String,
}

impl ModuleSession {
    /// Construct a module session with a caller-supplied id (source derives it
    /// from `db.uuid`).
    pub fn new(
        user_name: impl Into<String>,
        user_id: impl Into<String>,
        session_id: impl Into<String>,
    ) -> Self {
        Self {
            user_name: user_name.into(),
            user_id: user_id.into(),
            session_id: session_id.into(),
        }
    }

    /// The user name. Mirrors `val userName`.
    pub fn user_name(&self) -> &str {
        &self.user_name
    }

    /// The user id. Mirrors `val userId`.
    pub fn user_id(&self) -> &str {
        &self.user_id
    }

    /// The session id (source: `db.uuid`). Mirrors `val sessionId`.
    pub fn session_id(&self) -> &str {
        &self.session_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_user() -> LoggedInUser {
        LoggedInUser {
            employee_number: "E123".into(),
            full_name: "Ada Lovelace".into(),
            access_level_code: "2".into(),
            accessible_modules: vec!["stock".into(), "mart".into()],
            external_employee: false,
        }
    }

    #[test]
    fn create_populates_reserved_fields() {
        let store = SessionStore::new(SessionStrategy::InMemory);
        let s = store.create(&test_user());
        assert_eq!(s.user_name(), "Ada Lovelace");
        assert_eq!(s.employee_number(), "E123");
        assert_eq!(s.access_level(), AccessLevel::DptManager);
        assert_eq!(
            s.accessible_modules(),
            vec!["stock".to_string(), "mart".to_string()]
        );
        // Language defaults to TH on create (source: Language.TH.cde).
        assert_eq!(s.language(), Language::Th);
        // Per-module slots are created.
        assert!(s.for_module("stock").is_empty());
        assert_eq!(s.session_id().len(), ID_LENGTH);
    }

    #[test]
    fn session_id_is_unique_per_call() {
        let store = SessionStore::new(SessionStrategy::InMemory);
        let a = store.create(&test_user());
        let b = store.create(&test_user());
        assert_ne!(a.session_id(), b.session_id());
    }

    #[test]
    fn flash_message_flow() {
        let store = SessionStore::new(SessionStrategy::InMemory);
        let mut s = store.create(&test_user());
        // setFlashMessage is deferred until save.
        s.set_flash_message("welcome", "hello");
        assert!(!s.has_message("welcome"));
        s.save(&store);
        // After save the pending flash is committed into infos.
        assert_eq!(s.get_flash_message("welcome"), Some("hello".into()));
        assert!(s.has_message("welcome"));
    }

    #[test]
    fn immediate_message_visible_now() {
        let store = SessionStore::new(SessionStrategy::InMemory);
        let mut s = store.create(&test_user());
        s.set_immediate_message("now", "shown");
        assert_eq!(s.get_flash_message("now"), Some("shown".into()));
    }

    #[test]
    fn js_message_round_trip() {
        let store = SessionStore::new(SessionStrategy::InMemory);
        let mut s = store.create(&test_user());
        s.set_js_message("cfg", JSon::Int(42));
        s.save(&store);
        assert_eq!(s.get_js_message("cfg"), JSon::Int(42));
    }

    #[test]
    fn set_language_round_trips() {
        let store = SessionStore::new(SessionStrategy::InMemory);
        let mut s = store.create(&test_user());
        s.set_language(Language::En);
        assert_eq!(s.language(), Language::En);
    }

    #[test]
    fn update_module_key() {
        let store = SessionStore::new(SessionStrategy::InMemory);
        let mut s = store.create(&test_user());
        s.update("stock", "count", Some(JSon::Int(7)));
        assert_eq!(s.for_module("stock").get("count"), Some(&JSon::Int(7)));
        s.update("stock", "count", None);
        assert_eq!(s.for_module("stock").get("count"), None);
    }

    #[test]
    fn on_disk_round_trip() {
        let dir = std::env::temp_dir().join(format!("spider7_session_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = SessionStore::with_dir(SessionStrategy::OnDisk, dir.to_str().unwrap());
        let user = test_user();
        let mut s = store.create(&user);
        let id = s.session_id().to_string();
        s.save(&store);
        let path = store.session_file_name(&id);
        assert!(std::path::Path::new(&path).exists());
        let reloaded = store.read(&id).expect("session should be readable");
        assert_eq!(reloaded.user_name(), "Ada Lovelace");
        // clean up
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn in_memory_read_back() {
        let store = SessionStore::new(SessionStrategy::InMemory);
        let mut s = store.create(&test_user());
        let id = s.session_id().to_string();
        s.save(&store);
        assert!(store.read(&id).is_some());
        s.delete(&store);
        assert!(store.read(&id).is_none());
    }

    #[test]
    fn module_session_accessors() {
        let m = ModuleSession::new("ada", "E123", "spd7_abc");
        assert_eq!(m.user_name(), "ada");
        assert_eq!(m.user_id(), "E123");
        assert_eq!(m.session_id(), "spd7_abc");
    }
}
