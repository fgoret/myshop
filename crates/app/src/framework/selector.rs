//! The session-persisted list selector — the spider4 `DataSelector`
//! mechanic (bank 02, spec §6; ADR-0010): a named selector's fields map to
//! `<selector>_<field>` keys in the caller module's session bag (the
//! [`resolve`]/[`reset`] `module` key — `bank::BANK` for the bank screens,
//! `fo::FO` for the FO screens, ticket 01's de-coupling); a request
//! **carrying the selector's params** rewrites the whole selector (every
//! field: the param when present, else the field's default — spider4's
//! `DataSelector#initialize` writes every column to the session when the
//! params hash is present); a **bare** request reconstructs it from the
//! session (the session value when present, else the field's default).
//!
//! The `conditions` build mirrors spider4 `DataSelector#conditions` /
//! `process_one_condition`: int fields with the `:day`/`:month`/`:year`
//! option map to `day(col)=?`/`month(col)=?`/`year(col)=?`, a plain int to
//! `col = ?` (skipped when 0), a string defaults to a prefix-LIKE
//! (`col like 'v%'`, skipped when empty), `:strict_equal` to `col = ?`,
//! `:string_include` to `col like '%v%'`; `skip_auto` fields are left to
//! the screen's hook (the spider4 `add_conditions_hook`), which extends
//! the [`Cond`] the screen receives.
//!
//! Divergence pinned from spider4: its `conditions` returns the joined
//! fragment **plus parallel bound values**; myshop's
//! `FindAllOpts.conditions` is a single inlined string, so [`Cond::finish`]
//! substitutes each `?` with the value — ints bare, strings
//! `'`-quoted with the spider4 `quote_sql` escaping (`\`→`\\`, `'`→`''`).
//!
//! Provenance: spider4 `framework/sql_table.rb` (`DataSelector`,
//! `DataField`, `process_one_condition`, `conditions`, `reset`) +
//! `framework/string_utilities.rb` (`quote_sql`).
//!
//! The probe screen (bank 02) exercises only the `String`/`Plain` slice of
//! this port (the [`Selector::resolve`]/[`Selector::value`] read path). The
//! `Int` + `Day`/`Month`/`Year`/`StrictEqual`/`StringInclude` options, the
//! [`Selector::auto_conditions`] → [`Cond`] → [`Cond::finish`] SQL build,
//! and [`reset`] are the full `DataSelector` port that the bank screens
//! (tickets 07–18) and the date selectors consume. The module lands ahead of
//! those screens, so the bin-target dead-code lint is allowed until they wire
//! up (the test target constructs `Day` and drives the SQL build).
#![allow(dead_code)]

use crate::framework::request::AppRequest;
use crate::framework::session_bag;

/// A selector field's type (spider4 `DataField#type`). The bank's list
/// selectors use `Int` (counts, ids, date-parts) and `String` (names,
/// search boxes); spider4's other `DataField` types (`:decimal`, `:date`,
/// `:bool`) are added with the screens that need them — the
/// `Selector::auto_conditions` `kind` match is the extension point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// The value is an integer (`0` is the "unset" value — skipped in the
    /// condition; spider4 `unless val == 0`).
    Int,
    /// The value is a string (`""` is the "unset" value — skipped; spider4
    /// `if val.length > 0`).
    String,
}

/// A selector field's condition mapping (spider4 `DataField#option`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldOption {
    /// The source default: int → `db_name = ?`; string → `db_name like ?`
    /// with the **prefix** value `val + '%'`.
    Plain,
    /// Int on a date column: `day(db_name) = ?`.
    Day,
    /// Int on a date column: `month(db_name) = ?`.
    Month,
    /// Int on a date column: `year(db_name) = ?`.
    Year,
    /// String: `db_name = ?`.
    StrictEqual,
    /// String: `db_name like ?` with the **include** value `'%' + val + '%'`.
    StringInclude,
}

/// One declarative selector field (spider4's `column` call).
#[derive(Debug)]
pub struct Field {
    /// The field name — the request param name and the session-key suffix
    /// (the full session key is `<Spec::name>_<Field::name>`).
    pub name: &'static str,
    /// The column the condition applies to (spider4 `db_name`; defaults to
    /// the field name in the source — set it explicitly when they differ,
    /// e.g. `day` → `operation_date`).
    pub db_name: &'static str,
    pub kind: FieldKind,
    pub option: FieldOption,
    /// The value the field takes when the selector is rewritten and the
    /// request carries no param for it (spider4 `column … :default`);
    /// empty string for open search fields.
    pub default: &'static str,
    /// spider4 `skip_auto_processing`: the auto conditions skip the field;
    /// the screen's hook builds its fragment (reading the value via
    /// [`Selector::value`]).
    pub skip_auto: bool,
}

/// A named selector spec (spider4's `class XxxSelector < DataSelector`).
#[derive(Debug)]
pub struct Spec {
    /// The session-key prefix (spider4's `self.class.name.underscore`,
    /// e.g. `"operation_selector"`); the request param for a field is
    /// `"{name}_{field}"` — flat, which is also why "carrying the
    /// selector's params" is a plain key-presence check.
    pub name: &'static str,
    pub fields: &'static [Field],
}

impl Spec {
    /// The session-bag key for a field (`<name>_<field>`).
    pub fn session_key(&self, field: &str) -> String {
        format!("{}_{}", self.name, field)
    }
}

/// The request's resolved selector values (parallel to `spec.fields`).
pub struct Selector {
    spec: &'static Spec,
    values: Vec<String>,
}

impl Selector {
    /// Resolve this request's selector (spider4 `DataSelector#initialize`):
    /// a request carrying any of the selector's params rewrites the whole
    /// selector into the session bag (param when present, else the
    /// field's default); a bare request reconstructs it from the session
    /// (the stored value when present, else the field's default).
    /// No-op when the request has no session (pre-login requests can't
    /// persist — the values still resolve to the defaults/params).
    ///
    /// `module` is the session-bag module key the selector persists under
    /// (fo 01's de-coupling from the hard-coded bank key): `bank::BANK`
    /// for the bank screens, `fo::FO` for the FO screens — a bank
    /// selector's fields and an FO selector's fields never share a bag
    /// even when their `<name>_<field>` keys collide.
    pub fn resolve(req: &AppRequest, spec: &'static Spec, module: &str) -> Self {
        let carrying = spec
            .fields
            .iter()
            .any(|f| req.params.contains_key(&spec.session_key(f.name)));
        let values: Vec<String> = spec
            .fields
            .iter()
            .map(|f| {
                let key = spec.session_key(f.name);
                if carrying {
                    // The carried param, else the field's default (the whole
                    // selector is rewritten — spider4 `initialize`).
                    req.params
                        .get(&key)
                        .map_or(f.default, String::as_str)
                        .to_string()
                } else {
                    // The stored value, else the field's default (spider4's
                    // `if session_value`).
                    session_bag::get(req, module, &key).unwrap_or_else(|| f.default.to_string())
                }
            })
            .collect();
        if carrying {
            // One clone→save for every field (the session bag's one-key-per-
            // `set` rule): the whole selector lands in the bag together.
            session_bag::write(
                req,
                module,
                &spec
                    .fields
                    .iter()
                    .zip(values.iter())
                    .map(|(f, v)| (spec.session_key(f.name), v.as_str()))
                    .collect::<Vec<_>>(),
            );
        }
        Self { spec, values }
    }

    /// The spec this selector resolved against.
    pub fn spec(&self) -> &Spec {
        self.spec
    }

    /// A field's resolved value (by field name) — the skip_auto hook's
    /// read (spider4's `add_conditions_hook` consults the same values).
    /// Panics on an unknown field name (a spec/typo, not request data).
    pub fn value(&self, field: &str) -> &str {
        let idx = self
            .spec
            .fields
            .iter()
            .position(|f| f.name == field)
            .unwrap_or_else(|| panic!("unknown selector field '{field}'"));
        &self.values[idx]
    }

    /// Overwrite a resolved field's value **in memory** (spider4's
    /// controller-level `@operation_selector.com_kind =
    /// @current_compamy_kind` in `operations#list`, bank 09): the session
    /// rewrite already happened in [`resolve`]; this changes only the
    /// values this request's hook / conditions consult. Panics on an
    /// unknown field name (a spec/typo, not request data).
    pub fn set(&mut self, field: &str, value: &str) {
        let idx = self
            .spec
            .fields
            .iter()
            .position(|f| f.name == field)
            .unwrap_or_else(|| panic!("unknown selector field '{field}'"));
        self.values[idx] = value.to_string();
    }

    /// The auto-built condition fragments (spider4 `process_one_condition`
    /// over every non-`skip_auto` field; the screen extends the returned
    /// [`Cond`] with its hook fragments, then [`Cond::finish`]).
    pub fn auto_conditions(&self) -> Cond {
        let mut cond = Cond::new();
        for (f, v) in self.spec.fields.iter().zip(self.values.iter()) {
            if f.skip_auto {
                continue;
            }
            match f.kind {
                FieldKind::Int => {
                    // spider4's int coercion: the `db_name = ?` value is the
                    // integer; gap G7's `"A5"` grouped-select value parses to
                    // 0 here and is skipped (pin: a non-int int-field value
                    // is "unset").
                    let n: i64 = v.parse().unwrap_or(0);
                    if n == 0 {
                        continue;
                    }
                    let frag = match f.option {
                        FieldOption::Day => format!("day({}) = ?", f.db_name),
                        FieldOption::Month => format!("month({}) = ?", f.db_name),
                        FieldOption::Year => format!("year({}) = ?", f.db_name),
                        _ => format!("{} = ?", f.db_name),
                    };
                    cond.push_int(&frag, n);
                }
                FieldKind::String => {
                    if v.is_empty() {
                        continue;
                    }
                    match f.option {
                        FieldOption::StrictEqual => cond.push_str(&format!("{} = ?", f.db_name), v),
                        FieldOption::StringInclude => {
                            cond.push_str(&format!("{} like ?", f.db_name), &format!("%{v}%"))
                        }
                        _ => cond.push_str(&format!("{} like ?", f.db_name), &format!("{v}%")),
                    }
                }
            }
        }
        cond
    }
}

/// Restore every field to its default: write each `<spec>_<field>` session
/// key to `default` (spider4 `DataSelector.reset`). Callers then re-resolve
/// — a subsequent bare `Selector::resolve` (no params) reads those defaults
/// back into the view; the write alone changes nothing this request.
/// `module` is the session-bag module key, as in [`Selector::resolve`].
pub fn reset(req: &AppRequest, spec: &Spec, module: &str) {
    session_bag::write(
        req,
        module,
        &spec
            .fields
            .iter()
            .map(|f| (spec.session_key(f.name), f.default))
            .collect::<Vec<_>>(),
    );
}

/// The condition-fragment builder (spider4 `conditions`'s `@conditions` +
/// `@values`), finished into the single inlined string myshop's
/// `FindAllOpts.conditions` takes.
#[derive(Debug, Default)]
pub struct Cond {
    /// Fragment + its optional `?` value (a literal carries `None`).
    items: Vec<(String, Option<V>)>,
}

/// A fragment's `?` value: ints inline bare, strings `'`-quoted.
#[derive(Debug)]
enum V {
    Int(i64),
    Str(String),
}

impl Cond {
    pub fn new() -> Self {
        Self::default()
    }

    /// A fragment with one `?` bound to an int value (inlined bare).
    pub fn push_int(&mut self, fragment: &str, value: i64) {
        self.items.push((fragment.to_string(), Some(V::Int(value))));
    }

    /// A fragment with one `?` bound to a string value (inlined
    /// `'`-quoted, spider4 `quote_sql` escaping).
    pub fn push_str(&mut self, fragment: &str, value: &str) {
        self.items
            .push((fragment.to_string(), Some(V::Str(value.to_string()))));
    }

    /// A fully-inlined fragment (no `?`) — the screen hook's
    /// `account_id > 0` / `account_id in (…)` shape.
    pub fn push_literal(&mut self, fragment: &str) {
        self.items.push((fragment.to_string(), None));
    }

    /// Join with `" and "` and substitute each fragment's `?` (at most
    /// one); `None` when no fragments (spider4 `conditions` returning nil
    /// — the caller omits the WHERE).
    pub fn finish(self) -> Option<String> {
        if self.items.is_empty() {
            return None;
        }
        let mut out = String::new();
        for (i, (frag, value)) in self.items.iter().enumerate() {
            if i > 0 {
                out.push_str(" and ");
            }
            match value {
                Some(v) => out.push_str(frag.replacen('?', &render_value(v), 1).as_str()),
                None => out.push_str(frag),
            }
        }
        Some(out)
    }
}

fn render_value(v: &V) -> String {
    match v {
        V::Int(n) => n.to_string(),
        V::Str(s) => format!("'{}'", quote_sql(s)),
    }
}

/// The spider4 `String#quote_sql` port (`\`→`\\`, `'`→`''`) — the inline
/// string-literal escaping.
fn quote_sql(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "''")
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::framework::session::{SessionStore, SessionStrategy};

    /// The bank module key the bank-flavored pins below persist under
    /// (fo 01's de-coupling: the key is now a caller argument).
    const BANK: &str = "shop";

    /// The fixture spec: two int date fields on `operation_date`, a string
    /// prefix field, a strict-equal field, an include field, and a
    /// skip_auto field the hook handles.
    const SPEC: Spec = Spec {
        name: "operation_selector",
        fields: &[
            Field {
                name: "day",
                db_name: "operation_date",
                kind: FieldKind::Int,
                option: FieldOption::Day,
                default: "0",
                skip_auto: false,
            },
            Field {
                name: "vday",
                db_name: "value_date",
                kind: FieldKind::Int,
                option: FieldOption::Day,
                default: "0",
                skip_auto: false,
            },
            Field {
                name: "pl_acct_no",
                db_name: "pl_acct_no",
                kind: FieldKind::String,
                option: FieldOption::Plain,
                default: "",
                skip_auto: false,
            },
            Field {
                name: "kind",
                db_name: "kind",
                kind: FieldKind::String,
                option: FieldOption::StrictEqual,
                default: "",
                skip_auto: false,
            },
            Field {
                name: "remarks",
                db_name: "remarks",
                kind: FieldKind::String,
                option: FieldOption::StringInclude,
                default: "",
                skip_auto: false,
            },
            Field {
                name: "com_kind",
                db_name: "kind",
                kind: FieldKind::String,
                option: FieldOption::Plain,
                default: "COMPANY",
                skip_auto: true,
            },
        ],
    };

    /// A hermetic (dir, session id) pair the way the spawn tests drive
    /// `from_env` — two `from_env` calls stand for two requests.
    fn sessions(tag: &str) -> (String, String) {
        let dir = std::env::temp_dir().join(format!("myshop_sel_{tag}_{}", std::process::id()));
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
        (dir.to_str().unwrap().to_string(), id)
    }

    fn req(dir: &str, id: &str, query: &str) -> AppRequest {
        AppRequest::from_env(
            vec![
                ("MYSHOP_SESSIONS_DIR".to_string(), dir.to_string()),
                ("HTTP_COOKIE".to_string(), format!("mshop={id}")),
                ("QUERY_STRING".to_string(), format!("m=bank&{query}")),
            ],
            "",
        )
    }

    // ---- resolve: rewrite vs. reconstruct --------------------------------

    #[test]
    fn a_carrying_request_rewrites_every_field_into_the_session_bag() {
        let (dir, id) = sessions("rewrite");
        // One param present: the other fields take their defaults — the
        // whole selector is rewritten (spider4: the params hash present ⇒
        // every column written).
        let sel = req(&dir, &id, "c=operations&a=list&operation_selector_day=5");
        let s = Selector::resolve(&sel, &SPEC, "shop");
        assert_eq!(s.value("day"), "5", "the carried param wins");
        assert_eq!(s.value("vday"), "0", "an absent param takes the default");
        assert_eq!(
            s.value("com_kind"),
            "COMPANY",
            "the default, not a session value"
        );
        // The session now carries every field.
        let after = req(&dir, &id, "c=operations&a=list");
        assert_eq!(
            session_bag::get(&after, BANK, "operation_selector_day"),
            Some("5".to_string())
        );
        assert_eq!(
            session_bag::get(&after, BANK, "operation_selector_kind"),
            Some(String::new())
        );
    }

    #[test]
    fn resolve_persists_under_the_callers_module_key_not_the_banks() {
        // Fo 01's de-coupling: the same spec resolved under the "fo" key
        // lands in the fo module's bag — the bank key stays untouched.
        let (dir, id) = sessions("module_key");
        let sel = req(&dir, &id, "c=operations&a=list&operation_selector_day=5");
        let s = Selector::resolve(&sel, &SPEC, "fo");
        assert_eq!(s.value("day"), "5");
        let after = req(&dir, &id, "c=operations&a=list");
        assert_eq!(
            session_bag::get(&after, "fo", "operation_selector_day"),
            Some("5".to_string())
        );
        assert_eq!(
            session_bag::get(&after, BANK, "operation_selector_day"),
            None,
            "the bank bag is a different module namespace"
        );
    }

    #[test]
    fn a_bare_request_reconstructs_from_the_session() {
        let (dir, id) = sessions("reconstruct");
        // Seed the session the way a prior carrying request would.
        let r0 = req(&dir, &id, "c=operations&a=list");
        session_bag::write(
            &r0,
            BANK,
            &[
                ("operation_selector_day".into(), "17"),
                ("operation_selector_kind".into(), "DEP"),
            ],
        );
        let sel = req(&dir, &id, "c=operations&a=list");
        let s = Selector::resolve(&sel, &SPEC, "shop");
        assert_eq!(s.value("day"), "17");
        assert_eq!(s.value("kind"), "DEP");
        // Unstored fields fall back to the defaults.
        assert_eq!(s.value("vday"), "0");
        assert_eq!(s.value("com_kind"), "COMPANY");
    }

    #[test]
    fn reset_restores_the_defaults_in_the_session() {
        let (dir, id) = sessions("reset");
        let r0 = req(&dir, &id, "c=operations&a=list");
        session_bag::set(&r0, BANK, "operation_selector_day", "9");
        let r1 = req(&dir, &id, "c=operations&a=list");
        reset(&r1, &SPEC, "shop");
        let after = req(&dir, &id, "c=operations&a=list");
        let s = Selector::resolve(&after, &SPEC, "shop");
        assert_eq!(s.value("day"), "0", "the default, not the stored 9");
    }

    #[test]
    fn resolve_without_a_session_still_resolves_the_values() {
        let bare = AppRequest::from_env(
            vec![(
                "QUERY_STRING".to_string(),
                "m=bank&c=operations&a=list&operation_selector_kind=DEP".to_string(),
            )],
            "",
        );
        let s = Selector::resolve(&bare, &SPEC, "shop");
        assert_eq!(s.value("kind"), "DEP");
        assert_eq!(s.value("day"), "0");
    }

    // ---- the session keys --------------------------------------------------

    #[test]
    fn the_session_key_is_name_underscore_field() {
        assert_eq!(SPEC.session_key("day"), "operation_selector_day");
        // The spider4 `<selector_class.underscore>_<column>` shape, pinned.
        assert_eq!(SPEC.session_key("remarks"), "operation_selector_remarks");
    }

    // ---- the condition build (spider4 `conditions` semantics) --------------

    #[test]
    fn day_month_year_map_to_the_sql_date_functions() {
        let (dir, id) = sessions("dmy");
        let r0 = req(&dir, &id, "c=operations&a=list");
        session_bag::write(
            &r0,
            BANK,
            &[
                ("operation_selector_day".into(), "5"),
                ("operation_selector_vday".into(), "3"),
            ],
        );
        let sel = req(&dir, &id, "c=operations&a=list");
        let s = Selector::resolve(&sel, &SPEC, "shop");
        assert_eq!(
            s.auto_conditions().finish(),
            Some("day(operation_date) = 5 and day(value_date) = 3".to_string())
        );
    }

    #[test]
    fn zero_int_fields_are_skipped_like_the_source() {
        let (dir, id) = sessions("intzero");
        let sel = req(&dir, &id, "c=operations&a=list");
        let s = Selector::resolve(&sel, &SPEC, "shop");
        // All ints at their default 0: no int fragment at all.
        assert_eq!(s.auto_conditions().finish(), None);
    }

    #[test]
    fn a_non_int_value_in_an_int_field_is_unset_gap_g7() {
        // Gap G7's quirk: the grouped-select `"A5"` value parses to 0 →
        // skipped (the account filter drops silently, as in spider4).
        let (dir, id) = sessions("g7");
        let r0 = req(&dir, &id, "c=operations&a=list");
        session_bag::set(&r0, BANK, "operation_selector_day", "A5");
        let sel = req(&dir, &id, "c=operations&a=list");
        let s = Selector::resolve(&sel, &SPEC, "shop");
        assert_eq!(s.auto_conditions().finish(), None);
    }

    #[test]
    fn string_fields_build_like_and_equal_fragments() {
        let (dir, id) = sessions("strings");
        let r0 = req(&dir, &id, "c=operations&a=list");
        session_bag::write(
            &r0,
            BANK,
            &[
                ("operation_selector_pl_acct_no".into(), "100"),
                ("operation_selector_kind".into(), "DEP"),
                ("operation_selector_remarks".into(), "rent"),
            ],
        );
        let sel = req(&dir, &id, "c=operations&a=list");
        let s = Selector::resolve(&sel, &SPEC, "shop");
        assert_eq!(
            s.auto_conditions().finish(),
            Some("pl_acct_no like '100%' and kind = 'DEP' and remarks like '%rent%'".to_string())
        );
    }

    #[test]
    fn the_condition_string_escapes_quotes_and_backslashes() {
        let mut c = Cond::new();
        c.push_str("remarks like ?", "a'b\\c");
        assert_eq!(
            c.finish(),
            Some("remarks like 'a''b\\\\c'".to_string()),
            "the spider4 quote_sql port: ' → '', \\ → \\\\"
        );
    }

    #[test]
    fn the_screen_hook_extends_the_cond_before_finish() {
        let mut c = Cond::new();
        c.push_literal("account_id > 0");
        c.push_int("day(value_date) = ?", 12);
        c.push_str("remarks like ?", &format!("%{}%", "vat"));
        assert_eq!(
            c.finish(),
            Some("account_id > 0 and day(value_date) = 12 and remarks like '%vat%'".to_string())
        );
    }

    #[test]
    fn skip_auto_fields_are_left_to_the_hook() {
        let (dir, id) = sessions("skipauto");
        let r0 = req(&dir, &id, "c=operations&a=list");
        session_bag::set(&r0, BANK, "operation_selector_com_kind", "PRIVATE");
        let sel = req(&dir, &id, "c=operations&a=list");
        let s = Selector::resolve(&sel, &SPEC, "shop");
        // `com_kind` (skip_auto) resolves its value but builds no fragment.
        assert_eq!(s.value("com_kind"), "PRIVATE");
        assert_eq!(s.auto_conditions().finish(), None);
    }

    // ---- set: the controller-level overwrite (bank 09) ----------------------

    #[test]
    fn set_overwrites_the_value_in_memory_only() {
        let (dir, id) = sessions("set");
        let r0 = req(&dir, &id, "c=operations&a=list");
        // The session carries a com_kind value; the rewrite preserves it.
        session_bag::set(&r0, BANK, "operation_selector_com_kind", "PRIVATE");
        let sel = req(&dir, &id, "c=operations&a=list");
        let mut s = Selector::resolve(&sel, &SPEC, "shop");
        assert_eq!(s.value("com_kind"), "PRIVATE", "the rewrite stands");
        s.set("com_kind", "COMPANY");
        assert_eq!(
            s.value("com_kind"),
            "COMPANY",
            "the in-memory overwrite (the operations list's spider4 quirk)"
        );
        // It is not persisted: the next bare request still resolves PRIVATE.
        let after = req(&dir, &id, "c=operations&a=list");
        assert_eq!(
            Selector::resolve(&after, &SPEC, "shop").value("com_kind"),
            "PRIVATE",
            "the session value is untouched"
        );
    }

    #[test]
    fn set_panics_on_an_unknown_field() {
        let sel = AppRequest::from_env(
            vec![(
                "QUERY_STRING".to_string(),
                "m=bank&c=operations&a=list".to_string(),
            )],
            "",
        );
        let mut s = Selector::resolve(&sel, &SPEC, "shop");
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.set("nope", "x")));
        assert!(res.is_err(), "an unknown field name panics");
    }
}
