//! Report scaffolding, ported from spider6 `framework.Report`.
//!
//! Batch 2 lands the structural pieces:
//! - `Report` / `ReportLine` — marker traits (the source's `trait Report {}` /
//!   `trait ReportLine`).
//! - `TreeLine` / `TreeBuilder` — the bottom-up hierarchical-report builder.
//! - `SelectAttribute`, `Selection`, `ReportDescriptor` — the attribute
//!   <-> code mapping and selection filtering.
//!
//! **Batch 3 adds** `ReportDescriptor`'s `encode_selection` /
//! `decode_selection` (they need `JSon::parse` + `misc.B64` + the full
//! `JObject`, which arrive with the completed `JSon` module).
//!
//! **The companion-object surface** (the source's `object
//! ReportDescriptor`) lands here too: `SelectedValue` / `SelectedModel` /
//! `SubReport`, and the two source `extension` blocks ported as free
//! functions — `is_selected` / `get` on `&Selection`, and
//! `is_selected_model` / `get_model` on `&[SelectedModel]` (Rust has no
//! extension methods).
//!
//! Provenance: spider6 `common/src/main/scala/framework/Report`.

use std::hash::{Hash, Hasher};

use indexmap::IndexMap;

use crate::framework::json::{JObject, JSon};
use crate::framework::model::ClonableModel;
use crate::framework::prototype::Prototype;

/// Marker trait. Mirrors `trait Report {}`.
pub trait Report {}

/// Marker trait. Mirrors `trait ReportLine`. Supertrait of `TreeLine`.
pub trait ReportLine {}

/// A hierarchical report line with a parent link. Mirrors
/// `trait TreeLine[P <: ReportLine] extends ReportLine`. Sub-lines are
/// type-erased to `Box<dyn TreeLine>` (Rust's stand-in for the source's
/// F-bounded `Seq[P]`). `Debug` is a supertrait so concrete lines can derive
/// it over their `Vec<Box<dyn TreeLine>>` sub-lines.
pub trait TreeLine: ReportLine + std::fmt::Debug {
    /// Node id. Mirrors `def id: Int`.
    fn id(&self) -> i32;

    /// Parent node id (0 = root). Mirrors `def parentId: Int`.
    fn parent_id(&self) -> i32;

    /// The attached sub-lines. Mirrors `var subLines: Seq[P]`.
    fn sub_lines(&self) -> &[Box<dyn TreeLine>];

    /// Attach a sub-line. Mirrors `addSubLine(sub: P)`.
    fn add_sub_line(&mut self, sub: Box<dyn TreeLine>);

    /// True when sub-lines exist. Mirrors `hasSubLines`.
    fn has_sub_lines(&self) -> bool {
        !self.sub_lines().is_empty()
    }
}

/// Builds a tree bottom-up from flat lines, creating missing parents on the
/// fly. Mirrors `abstract class TreeBuilder[T <: TreeLine[T]]`.
pub trait TreeBuilder {
    /// The concrete line type. Mirrors the F-bound `T <: TreeLine[T]`.
    /// `'static` so `gather` can box it into `Box<dyn TreeLine>`.
    type Line: TreeLine + 'static;

    /// Create a line for `id`, or `None` if it should not exist. Mirrors
    /// `def newLine(id: Int): Option[T]`.
    fn new_line(&self, id: i32) -> Option<Self::Line>;

    /// Assemble the tree. Mirrors `def build(lines: Seq[T]): Seq[T]`: the
    /// returned nodes are the roots (`parent_id == 0`), each carrying its
    /// sub-tree.
    fn build(&self, lines: Vec<Self::Line>) -> Vec<Self::Line>
    where
        Self: Sized,
    {
        build_impl(self, lines)
    }
}

/// Populate `ix` with the full ancestor chain above `id`, creating missing
/// nodes via `b.new_line`. Mirrors the source's on-the-fly `newLine` calls.
fn ensure_ancestors<B: TreeBuilder>(b: &B, ix: &mut IndexMap<i32, B::Line>, id: i32) {
    let mut cur = id;
    loop {
        let node = match ix.get(&cur) {
            Some(n) => n,
            None => return,
        };
        let p = node.parent_id();
        if p <= 0 || ix.contains_key(&p) {
            return;
        }
        match b.new_line(p) {
            Some(nl) => {
                ix.insert(p, nl);
                cur = p;
            }
            None => return,
        }
    }
}

/// Recursively gather `id`'s sub-tree: pull it out of `ix`, then pull each of
/// its children (nodes whose `parent_id == id`) out as well, attaching them.
fn gather<L: TreeLine + 'static>(ix: &mut IndexMap<i32, L>, id: i32) -> L {
    let mut node = ix.swap_remove(&id).expect("gather: node present");
    let child_ids: Vec<i32> = ix
        .values()
        .filter(|m| m.parent_id() == id)
        .map(|m| m.id())
        .collect();
    for c in child_ids {
        let child = gather(ix, c);
        node.add_sub_line(Box::new(child));
    }
    node
}

/// The concrete bottom-up build. Mirrors `TreeBuilder.build`.
fn build_impl<B: TreeBuilder>(b: &B, lines: Vec<B::Line>) -> Vec<B::Line> {
    let mut ix: IndexMap<i32, B::Line> = IndexMap::new();
    let mut originals: Vec<i32> = Vec::new();
    for l in lines {
        let id = l.id();
        originals.push(id);
        ix.insert(id, l);
    }
    for id in &originals {
        ensure_ancestors(b, &mut ix, *id);
    }
    let roots: Vec<i32> = ix
        .values()
        .filter(|l| l.parent_id() == 0)
        .map(|l| l.id())
        .collect();
    let mut result: Vec<B::Line> = Vec::new();
    for r in roots {
        if ix.contains_key(&r) {
            result.push(gather(&mut ix, r));
        }
    }
    result
}

/// A report attribute that can be selected by the user. Mirrors
/// `type SelectAttribute = Prototype[? <: Model] | String`.
#[derive(Debug)]
pub enum SelectAttribute {
    /// A model-backed attribute. Mirrors the `Prototype[? <: Model]` arm.
    Proto(Box<dyn Prototype>),
    /// A plain string attribute. Mirrors the `String` arm.
    Str(String),
}

impl Clone for SelectAttribute {
    fn clone(&self) -> Self {
        match self {
            SelectAttribute::Proto(p) => SelectAttribute::Proto(p.clone_box()),
            SelectAttribute::Str(s) => SelectAttribute::Str(s.clone()),
        }
    }
}

// Equality for two `Proto` variants is by `class_name` (type identity), not
// by instance. The Scala source compares `Prototype` instances by reference
// (`AnyRef ==`), so two *distinct* instances of the same concrete prototype
// type would not be equal there. We use type identity instead because
// `SelectAttribute` is cloned when stored/returned (`code2_attr` clones the
// attribute back out), and a cloned trait object would otherwise fail to
// equal the original. In practice a report descriptor lists distinct
// attribute types, so behaviour matches; the edge case of two instances of
// one type in one descriptor is the only divergence.
impl PartialEq for SelectAttribute {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (SelectAttribute::Proto(a), SelectAttribute::Proto(b)) => {
                a.class_name() == b.class_name()
            }
            (SelectAttribute::Str(a), SelectAttribute::Str(b)) => a == b,
            _ => false,
        }
    }
}
impl Eq for SelectAttribute {}

impl Hash for SelectAttribute {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            SelectAttribute::Proto(p) => {
                0u8.hash(state);
                p.class_name().hash(state);
            }
            SelectAttribute::Str(s) => {
                1u8.hash(state);
                s.hash(state);
            }
        }
    }
}

/// An active selection: `(attribute, json value)` pairs. Mirrors
/// `type Selection = List[SelectedElem]` where
/// `SelectedElem = (selectAttribute, json)`.
pub type Selection = Vec<(SelectAttribute, JSon)>;

/// The value carried by a selected model attribute. Mirrors the source
/// `Model | String | Boolean | Int` union on
/// `object ReportDescriptor`'s `SelectedModel`.
///
/// The `Model` arm is `Box<dyn ClonableModel>` rather than a plain
/// `Box<dyn Model>`: a bare trait object is not clonable, and a required
/// `clone_box` on `Model` (the `Prototype` precedent) would ripple through
/// the ~390 `impl Model for` sites. `ClonableModel` is blanket-implemented
/// over `T: Model + Clone + 'static`, so every concrete model already
/// qualifies. The source's `map(_.model)` handed back the *same*
/// reference; ours hands back a deep copy of the boxed model — documented
/// Rust-enabling divergence.
///
/// `Debug` / `Clone` / `PartialEq` are all hand-rolled because the
/// `Model` arm's boxed trait object blocks straight derives (a derived
/// `Debug` would need `dyn Model: Debug`, i.e. a `Debug` supertrait on
/// `Model`, a wider trait change than this companion surface warrants):
/// - `Debug` renders the `Model` arm as `Model(<class_name>)` — the
///   concrete pointee is not guaranteed to be `Debug` itself.
/// - `Clone` copies the scalar arms by value; the `Model` arm is a deep
///   clone of the boxed model (via `ClonableModel::clone_box`).
/// - `PartialEq` compares the scalar arms structurally and the `Model` arm
///   by pointee identity — the source's `==` on a `Model` is reference
///   equality (`AnyRef.equals`), so two selections only compare equal when
///   they wrap the same boxed model.
#[allow(clippy::large_enum_variant)]
pub enum SelectedValue {
    /// A model value. Mirrors the `Model` arm.
    Model(Box<dyn ClonableModel>),
    /// A string value. Mirrors the `String` arm.
    Str(String),
    /// A boolean value. Mirrors the `Boolean` arm.
    Bool(bool),
    /// An integer value. Mirrors the `Int` arm.
    Int(i32),
}

impl std::fmt::Debug for SelectedValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SelectedValue::Model(m) => {
                write!(f, "Model({})", m.class_name())
            }
            SelectedValue::Str(s) => write!(f, "Str({s:?})"),
            SelectedValue::Bool(b) => write!(f, "Bool({b})"),
            SelectedValue::Int(i) => write!(f, "Int({i})"),
        }
    }
}

impl Clone for SelectedValue {
    fn clone(&self) -> Self {
        match self {
            SelectedValue::Model(m) => SelectedValue::Model(m.clone_box()),
            SelectedValue::Str(s) => SelectedValue::Str(s.clone()),
            SelectedValue::Bool(b) => SelectedValue::Bool(*b),
            SelectedValue::Int(i) => SelectedValue::Int(*i),
        }
    }
}

impl PartialEq for SelectedValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (SelectedValue::Model(a), SelectedValue::Model(b)) => {
                std::ptr::eq(a.as_ref(), b.as_ref())
            }
            (SelectedValue::Str(a), SelectedValue::Str(b)) => a == b,
            (SelectedValue::Bool(a), SelectedValue::Bool(b)) => a == b,
            (SelectedValue::Int(a), SelectedValue::Int(b)) => a == b,
            _ => false,
        }
    }
}

/// A selected model attribute: `(attribute, model value)` pairs. Mirrors
/// `object ReportDescriptor`'s `type SelectedModel =
/// (selectAttribute, model: Model | String | Boolean | Int)`.
pub type SelectedModel = (SelectAttribute, SelectedValue);

/// A sub-report attached to an attribute: `(attribute, lines)`. Mirrors
/// `object ReportDescriptor`'s `type SubReport =
/// (selectAttribute, lines: Seq[ReportLine])`. Lines are type-erased to
/// `Box<dyn ReportLine>` (the `TreeLine` precedent).
pub type SubReport = (SelectAttribute, Vec<Box<dyn ReportLine>>);

/// True when `sel` carries an entry for `attr`. Mirrors the source
/// `extension (sel: Selection) { def isSelected(attr): Boolean }` on
/// `object ReportDescriptor`.
pub fn is_selected(sel: &Selection, attr: &SelectAttribute) -> bool {
    sel.iter().any(|(a, _)| a == attr)
}

/// The JSON value selected for `attr`, if any. Mirrors the source
/// `extension (sel: Selection) { def get(attr): Option[JSon] }` on
/// `object ReportDescriptor`.
pub fn get(sel: &Selection, attr: &SelectAttribute) -> Option<JSon> {
    sel.iter().find(|(a, _)| a == attr).map(|(_, v)| v.clone())
}

/// True when `sel` carries an entry for `attr`. Mirrors the source
/// `extension (sel: Seq[SelectedModel]) { def isSelected(attr): Boolean }`
/// on `object ReportDescriptor`.
pub fn is_selected_model(sel: &[SelectedModel], attr: &SelectAttribute) -> bool {
    sel.iter().any(|(a, _)| a == attr)
}

/// The selected value for `attr`, if any. Mirrors the source
/// `extension (sel: Seq[SelectedModel]) {
/// def get(attr): Option[Model | String | Boolean | Int] }` on
/// `object ReportDescriptor`.
pub fn get_model(sel: &[SelectedModel], attr: &SelectAttribute) -> Option<SelectedValue> {
    sel.iter().find(|(a, _)| a == attr).map(|(_, v)| v.clone())
}

/// A report with selectable attributes. Mirrors `abstract class
/// ReportDescriptor`. The attribute <-> code mapping, selection filtering,
/// `encode`/`decode`, and the companion-object surface (`SelectedValue` /
/// `SelectedModel` / `SubReport` + the `is_selected*` / `get*` free
/// functions) are all ported in this file.
pub trait ReportDescriptor {
    /// The report name. Mirrors `val rptName: String`.
    fn rpt_name(&self) -> &str;

    /// The menu label. Mirrors `val menuName: String`.
    fn menu_name(&self) -> &str;

    /// The selectable attributes, in order. Mirrors `def attributes`.
    fn attributes(&self) -> Vec<SelectAttribute>;

    /// 1-based code for an attribute, or -1 if unknown. Mirrors `attr2Code`.
    fn attr2_code(&self, attr: &SelectAttribute) -> i32 {
        for (i, a) in self.attributes().iter().enumerate() {
            if a == attr {
                return (i + 1) as i32;
            }
        }
        -1
    }

    /// Reverse lookup: the attribute for a 1-based code, or the `Invalid`
    /// sentinel (`EmptyPrototype`) if unknown. Mirrors `code2Attr`.
    fn code2_attr(&self, i: i32) -> SelectAttribute {
        let attrs = self.attributes();
        if i >= 1 && (i as usize) <= attrs.len() {
            attrs[(i - 1) as usize].clone()
        } else {
            SelectAttribute::Proto(Box::new(crate::framework::prototype::EmptyPrototype))
        }
    }

    /// Drop every selection entry matching `p`. Mirrors `removeSelection`.
    fn remove_selection(&self, sel: &Selection, p: &SelectAttribute) -> Selection {
        sel.iter().filter(|(attr, _)| attr != p).cloned().collect()
    }

    /// Encode a selection into a Base64 string. Mirrors `encodeSelection`:
    /// each attribute is replaced by its 1-based code (as a string key) and the
    /// resulting object is Base64-encoded.
    fn encode_selection(&self, sel: &Selection) -> String {
        let pairs: Vec<(String, JSon)> = sel
            .iter()
            .map(|(a, v)| (self.attr2_code(a).to_string(), v.clone()))
            .collect();
        let obj = JObject::build(&pairs);
        crate::misc::b64::encode_string(&obj.to_string())
    }

    /// Decode a Base64 selection string back into a [`Selection`]. Mirrors
    /// `decodeSelection`: Base64-decode, parse the JSON object, and reverse-map
    /// each (string) key back to an attribute via `code2_attr`. A non-object
    /// payload (e.g. decode/parse failure) yields an empty selection.
    fn decode_selection(&self, code: &str) -> Selection {
        let decoded = match crate::misc::b64::decode_string(code) {
            Ok(d) => d,
            Err(_) => return Vec::new(),
        };
        let js = JSon::parse(&decoded).unwrap_or(JSon::Null);
        match js {
            JSon::Object(obj) => obj
                .iter()
                .map(|(k, v)| (self.code2_attr(k.parse::<i32>().unwrap_or(0)), v.clone()))
                .collect(),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- concrete line / builder to exercise TreeBuilder.build ----

    #[derive(Debug)]
    struct TestLine {
        id: i32,
        parent: i32,
        subs: Vec<Box<dyn TreeLine>>,
    }

    impl ReportLine for TestLine {}

    impl TreeLine for TestLine {
        fn id(&self) -> i32 {
            self.id
        }
        fn parent_id(&self) -> i32 {
            self.parent
        }
        fn sub_lines(&self) -> &[Box<dyn TreeLine>] {
            &self.subs
        }
        fn add_sub_line(&mut self, sub: Box<dyn TreeLine>) {
            self.subs.push(sub);
        }
    }

    impl TestLine {
        fn new(id: i32, parent: i32) -> Self {
            Self {
                id,
                parent,
                subs: vec![],
            }
        }
    }

    struct TestBuilder;

    impl TreeBuilder for TestBuilder {
        type Line = TestLine;
        // Only id 1 exists as a creatable parent; anything else -> None.
        fn new_line(&self, id: i32) -> Option<TestLine> {
            if id == 1 {
                Some(TestLine::new(1, 0))
            } else {
                None
            }
        }
    }

    #[test]
    fn build_creates_missing_parent_and_attaches_children() {
        // L2->L1, L3->L1, L4->L2. Node 1 isn't in the input; the builder must
        // create it and nest the rest.
        let lines = vec![
            TestLine::new(2, 1),
            TestLine::new(3, 1),
            TestLine::new(4, 2),
        ];
        let result = TestBuilder.build(lines);
        assert_eq!(result.len(), 1, "exactly one root");
        let root = &result[0];
        assert_eq!(root.id(), 1);
        assert_eq!(root.parent_id(), 0);
        assert_eq!(root.sub_lines().len(), 2, "root has children 2 and 3");
        // Find child 2 among the root's sub-lines and check 4 nested under it.
        let child2 = root
            .sub_lines()
            .iter()
            .find(|s| s.id() == 2)
            .expect("child 2 present under root");
        assert_eq!(child2.sub_lines().len(), 1);
        assert_eq!(child2.sub_lines()[0].id(), 4);
        assert!(child2.has_sub_lines());
        let child3 = root.sub_lines().iter().find(|s| s.id() == 3).unwrap();
        assert!(!child3.has_sub_lines());
    }

    #[test]
    fn build_orphan_when_parent_not_creatable() {
        // L2->L7 where 7 is not creatable; L2 is orphaned and dropped from
        // the roots (parent_id != 0).
        let lines = vec![TestLine::new(2, 7)];
        let result = TestBuilder.build(lines);
        assert!(result.is_empty(), "orphan line is not a root");
    }

    #[test]
    fn build_existing_parent_is_not_recreated() {
        // L1 present in the input as a real node; L2 attaches to it.
        let lines = vec![TestLine::new(1, 0), TestLine::new(2, 1)];
        let result = TestBuilder.build(lines);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id(), 1);
        assert_eq!(result[0].sub_lines().len(), 1);
        assert_eq!(result[0].sub_lines()[0].id(), 2);
    }

    // ---- concrete ReportDescriptor to exercise the attr<->code mapping ----

    struct TestDescriptor {
        attrs: Vec<SelectAttribute>,
    }

    impl ReportDescriptor for TestDescriptor {
        fn rpt_name(&self) -> &str {
            "test-rpt"
        }
        fn menu_name(&self) -> &str {
            "Test Rpt"
        }
        fn attributes(&self) -> Vec<SelectAttribute> {
            self.attrs.clone()
        }
    }

    #[test]
    fn attr_code_round_trip_is_1_based() {
        let d = TestDescriptor {
            attrs: vec![
                SelectAttribute::Str("foo".into()),
                SelectAttribute::Proto(Box::new(crate::framework::prototype::EmptyPrototype)),
            ],
        };
        assert_eq!(d.attr2_code(&SelectAttribute::Str("foo".into())), 1);
        assert_eq!(
            d.attr2_code(&SelectAttribute::Proto(Box::new(
                crate::framework::prototype::EmptyPrototype
            ))),
            2
        );
        assert_eq!(d.attr2_code(&SelectAttribute::Str("missing".into())), -1);
        assert_eq!(d.code2_attr(1), SelectAttribute::Str("foo".into()));
        assert_eq!(
            d.code2_attr(2),
            SelectAttribute::Proto(Box::new(crate::framework::prototype::EmptyPrototype))
        );
    }

    #[test]
    fn code2_attr_out_of_range_is_invalid_sentinel() {
        let d = TestDescriptor {
            attrs: vec![SelectAttribute::Str("foo".into())],
        };
        // Code 0 and 3 -> Invalid (EmptyPrototype).
        assert_eq!(
            d.code2_attr(0),
            SelectAttribute::Proto(Box::new(crate::framework::prototype::EmptyPrototype))
        );
        assert_eq!(
            d.code2_attr(3),
            SelectAttribute::Proto(Box::new(crate::framework::prototype::EmptyPrototype))
        );
    }

    #[test]
    fn remove_selection_filters_matching_attr() {
        let d = TestDescriptor {
            attrs: vec![
                SelectAttribute::Str("foo".into()),
                SelectAttribute::Str("bar".into()),
            ],
        };
        let foo = SelectAttribute::Str("foo".into());
        let bar = SelectAttribute::Str("bar".into());
        let sel = vec![(foo.clone(), JSon::Int(1)), (bar.clone(), JSon::Int(2))];
        let filtered = d.remove_selection(&sel, &foo);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].0, bar);
        assert_eq!(filtered[0].1, JSon::Int(2));
    }

    #[test]
    fn encode_selection_is_base64_of_coded_object() {
        let d = TestDescriptor {
            attrs: vec![
                SelectAttribute::Str("foo".into()),
                SelectAttribute::Str("bar".into()),
            ],
        };
        let foo = SelectAttribute::Str("foo".into());
        let bar = SelectAttribute::Str("bar".into());
        let sel = vec![(foo, JSon::Int(1)), (bar, JSon::String("x".into()))];
        // attr2_code: foo=1, bar=2 -> {"1":1, "2":"x"}
        let encoded = d.encode_selection(&sel);
        let expected_obj = JObject::build(&[
            ("1".into(), JSon::Int(1)),
            ("2".into(), JSon::String("x".into())),
        ]);
        assert_eq!(
            encoded,
            crate::misc::b64::encode_string(&expected_obj.to_string())
        );
    }

    #[test]
    fn encode_decode_selection_round_trip() {
        let d = TestDescriptor {
            attrs: vec![
                SelectAttribute::Str("foo".into()),
                SelectAttribute::Str("bar".into()),
            ],
        };
        let sel = vec![
            (SelectAttribute::Str("foo".into()), JSon::Int(5)),
            (SelectAttribute::Str("bar".into()), JSon::Boolean(true)),
        ];
        let decoded = d.decode_selection(&d.encode_selection(&sel));
        assert_eq!(decoded, sel);
    }

    #[test]
    fn decode_selection_non_object_is_empty() {
        let d = TestDescriptor {
            attrs: vec![SelectAttribute::Str("foo".into())],
        };
        // base64 of "123" (a bare number, not an object).
        let num = crate::misc::b64::encode_string("123");
        assert!(d.decode_selection(&num).is_empty());
        // base64 of "[1,2]" (an array, not an object).
        let arr = crate::misc::b64::encode_string("[1,2]");
        assert!(d.decode_selection(&arr).is_empty());
    }

    // ---- object ReportDescriptor companion: SelectedValue / SelectedModel
    // ---- / SubReport + the two extension blocks as free fns ----

    use crate::framework::model::ModelEmpty;

    #[test]
    fn selected_value_arms_construct_and_match() {
        let model = SelectedValue::Model(Box::new(ModelEmpty));
        assert!(matches!(
            &model,
            SelectedValue::Model(m) if m.class_name().contains("ModelEmpty")
        ));
        // The arm guard is a field-presence check: the empty model knows no
        // fields, so its `opt_field` is `None`.
        assert!(ModelEmpty.opt_field("k").is_none());
        assert!(matches!(
            SelectedValue::Str("hi".into()),
            SelectedValue::Str(s) if s == "hi"
        ));
        assert!(matches!(
            SelectedValue::Bool(false),
            SelectedValue::Bool(false)
        ));
        assert!(matches!(SelectedValue::Int(42), SelectedValue::Int(42)));
    }

    #[test]
    fn selected_value_clone_and_eq_follow_the_documented_rules() {
        // Model arm: Clone is a deep copy to a fresh allocation, and
        // PartialEq is pointee identity — so a clone is NOT equal to the
        // original (the source's `==` on a `Model` is reference equality,
        // and the source shared the one reference; `get_model` hands out
        // clones, so two of its results never compare equal).
        let a = SelectedValue::Model(Box::new(ModelEmpty));
        let b = a.clone();
        assert_ne!(a, b);
        // Scalar arms compare structurally.
        assert_eq!(
            SelectedValue::Str("x".into()),
            SelectedValue::Str("x".into())
        );
        assert_eq!(SelectedValue::Bool(true), SelectedValue::Bool(true));
        assert_eq!(SelectedValue::Int(7), SelectedValue::Int(7));
        assert_ne!(SelectedValue::Int(7), SelectedValue::Bool(true));
    }

    #[test]
    fn selection_is_selected_and_get_hit_and_miss() {
        let foo = SelectAttribute::Str("foo".into());
        let sel: Selection = vec![
            (foo.clone(), JSon::Int(1)),
            (SelectAttribute::Str("bar".into()), JSon::String("x".into())),
        ];
        assert!(is_selected(&sel, &foo));
        assert!(!is_selected(&sel, &SelectAttribute::Str("nope".into())));
        assert_eq!(get(&sel, &foo), Some(JSon::Int(1)));
        assert_eq!(get(&sel, &SelectAttribute::Str("nope".into())), None);
    }

    #[test]
    fn selected_model_is_selected_and_get_model_hit_and_miss() {
        let sel: Vec<SelectedModel> = vec![
            (
                SelectAttribute::Str("foo".into()),
                SelectedValue::Model(Box::new(ModelEmpty)),
            ),
            (
                SelectAttribute::Str("bar".into()),
                SelectedValue::Bool(false),
            ),
        ];
        let foo = SelectAttribute::Str("foo".into());
        assert!(is_selected_model(&sel, &foo));
        assert!(!is_selected_model(
            &sel,
            &SelectAttribute::Str("nope".into())
        ));
        assert!(matches!(
            get_model(&sel, &foo),
            Some(SelectedValue::Model(_))
        ));
        assert_eq!(
            get_model(&sel, &SelectAttribute::Str("bar".into())),
            Some(SelectedValue::Bool(false))
        );
        assert_eq!(get_model(&sel, &SelectAttribute::Str("nope".into())), None);
    }

    #[test]
    fn sub_report_carries_type_erased_lines() {
        let lines: Vec<Box<dyn ReportLine>> = vec![Box::new(TestLine::new(1, 0))];
        let sub: SubReport = (SelectAttribute::Str("x".into()), lines);
        assert_eq!(sub.1.len(), 1);
    }
}
