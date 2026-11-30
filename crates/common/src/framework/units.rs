//! `UnitKind` / `MUnit` / `PackageInfos` / `QtyUnit`, ported from spider6
//! `framework.UnitsProcessor` (batch 4 of the rust-port effort).
//!
//! A `MUnit` carries a numeric `cde` whose bits encode both the base-unit id
//! (the low 9 bits, `EACH_MASK`) and optional packaging (plt/box/pack). Wrapped
//! units are reconstructed from `cde` by [`MUnit::get`].
//!
//! Notes on fidelity:
//! - `MUnit.to_string` is the numeric `cde`, matching the source's overridden
//!   `toString`.
//! - `PackageInfos.to_string` renders `"1x<plt>x<box>x<pack>"` with any `1`
//!   factors omitted, or `""` for the identity package.
//! - The source's `MUnit.get`/`apply` panic/throw on unknown codes; here
//!   [`MUnit::get`] returns `Option` and [`MUnit::apply`] panics.

use std::fmt;

use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;

use crate::framework::json::{JObject, JSCodec, JSon};
use crate::framework::params_bag::ParamsBag;

// Bit layout — mirrors the source's `MUnit` masks/shifts.
/// Base-unit id bits (low 9). Mirrors `MUnit.EACH_MASK`.
pub const EACH_MASK: i32 = 0x0000_01FF;
/// Pack bits. Mirrors `MUnit.PACK_MASK`.
pub const PACK_MASK: i32 = 0x0007_FE00;
/// Box bits. Mirrors `MUnit.BOX_MASK`.
pub const BOX_MASK: i32 = 0x0FF8_0000;
/// Plate bits. Mirrors `MUnit.PLT_MASK`.
pub const PLT_MASK: i32 = 0x7000_0000;
/// Mirrors `MUnit.PACK_SHIFT`.
pub const PACK_SHIFT: i32 = 9;
/// Mirrors `MUnit.BOX_SHIFT`.
pub const BOX_SHIFT: i32 = 19;
/// Mirrors `MUnit.PLT_SHIFT`.
pub const PLT_SHIFT: i32 = 28;

// Unit codes — mirrors the source's `MUnit` constants.
/// Mirrors `MUnit.METER`.
pub const METER: i32 = 100;
/// Mirrors `MUnit.KILOGRAM`.
pub const KILOGRAM: i32 = 200;
/// Mirrors `MUnit.LITER`.
pub const LITER: i32 = 300;
/// Mirrors `MUnit.PIECE`.
pub const PIECE: i32 = 400;
/// Mirrors `MUnit.PORTION`.
pub const PORTION: i32 = 404;

/// A unit category. Mirrors the source's `UnitKind(cde, name)` case class.
///
/// `name` is `&'static str`: in practice only the five canonical kinds
/// (`Unknown`/`Length`/`Weight`/`Volume`/`Count`) occur, and the JSON codec's
/// `decode` maps a known code to its canonical kind (the source's decode reads
/// the literal `"NAME"` key it never writes, so it always yields an empty
/// name — unknown codes fall back to `""` here too).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnitKind {
    cde: i32,
    name: &'static str,
}

impl UnitKind {
    fn new(cde: i32, name: &'static str) -> Self {
        Self { cde, name }
    }

    /// The numeric code. Mirrors the `cde` field.
    pub fn cde(&self) -> i32 {
        self.cde
    }

    /// The category name. Mirrors the `name` field.
    pub fn name(&self) -> &str {
        self.name
    }

    /// `true` for the unknown category (code 0). Mirrors `UnitKind.UNKNOWN`.
    pub fn is_unknown(&self) -> bool {
        self.cde == 0
    }

    /// Categories in the source's display order (unknown last-agnostic order):
    /// `Unknown, Count, Weight, Volume, Length`. Mirrors `UnitKind.kinds`.
    pub fn kinds() -> [UnitKind; 5] {
        [
            Self::unknown(),
            Self::count(),
            Self::weight(),
            Self::volume(),
            Self::length(),
        ]
    }

    /// Categories sorted by code: `0..=4`. Mirrors `UnitKind.kArray`.
    fn k_array() -> [UnitKind; 5] {
        [
            Self::unknown(),
            Self::length(),
            Self::weight(),
            Self::volume(),
            Self::count(),
        ]
    }

    /// Mirrors `UnitKind.apply(cde)`: code in `0..=4` → that kind, else panic.
    pub fn apply(cde: i32) -> UnitKind {
        if (0..=4).contains(&cde) {
            Self::k_array()[cde as usize]
        } else {
            panic!("Invalid UnitKind code: {cde}");
        }
    }

    /// Mirrors `UnitKind.unknown`.
    pub fn unknown() -> Self {
        Self::new(0, "Unknown")
    }
    /// Mirrors `UnitKind.count`.
    pub fn count() -> Self {
        Self::new(4, "Count")
    }
    /// Mirrors `UnitKind.weight`.
    pub fn weight() -> Self {
        Self::new(2, "Weight")
    }
    /// Mirrors `UnitKind.volume`.
    pub fn volume() -> Self {
        Self::new(3, "Volume")
    }
    /// Mirrors `UnitKind.length`.
    pub fn length() -> Self {
        Self::new(1, "Length")
    }

    /// The concrete units in this category, in table order. Mirrors
    /// `UnitKind.units`.
    pub fn units(&self) -> Vec<MUnit> {
        UNITS.iter().filter(|u| u.kind == *self).cloned().collect()
    }

    /// The "normal" (base) unit of this category, if any. Mirrors
    /// `UnitKind.normal`.
    pub fn normal(&self) -> Option<MUnit> {
        self.units().into_iter().find(|u| u.is_normal)
    }

    /// `(name, code)` pairs in display order. Mirrors `UnitKind.kindSelector`.
    pub fn kind_selector() -> Vec<(String, String)> {
        Self::kinds()
            .iter()
            .map(|k| (k.name().to_string(), k.cde().to_string()))
            .collect()
    }
}

impl fmt::Display for UnitKind {
    /// Mirrors `UnitKind.toString` (the code).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.cde)
    }
}

/// Packaging multiplier. Mirrors the source's `MUnit.PackageInfos(plt, box,
/// pack)` case class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageInfos {
    plt: i32,
    box_: i32,
    pack: i32,
}

impl PackageInfos {
    /// The identity package `PackageInfos(1,1,1)`. Mirrors `ONE`.
    pub const ONE: PackageInfos = PackageInfos {
        plt: 1,
        box_: 1,
        pack: 1,
    };

    /// Mirrors `PackageInfos(plt, box, pack)`.
    pub fn new(plt: i32, box_: i32, pack: i32) -> Self {
        Self { plt, box_, pack }
    }

    /// Parse a packaging string like `"1x3x12x2"` / `"2x3"`. Mirrors
    /// `PackageInfos.apply(str)`: tokens are split on `x`/`*`/space; a leading
    /// `[1,1,1]` is prepended, `1`s dropped, and the last three become
    /// `(plt, box, pack)`. Returns `None` when fewer than three survive (in
    /// practice always `Some` because of the leading `[1,1,1]`).
    pub fn parse(s: &str) -> Option<Self> {
        let mut ints: Vec<i32> = vec![1, 1, 1];
        // Source splits on the regex `[x* ]` — x, *, and space only (not all
        // whitespace). Mirrors `PackageInfos.apply(str)`.
        for e in s.to_lowercase().split(['x', '*', ' ']) {
            let t = e.trim();
            if t.is_empty() || t == "x" || t == "*" {
                continue;
            }
            let v = t.parse::<i32>().unwrap_or(0);
            if v > 1 {
                ints.push(v);
            }
        }
        if ints.len() < 3 {
            return None;
        }
        let n = ints.len();
        let last3 = &ints[n - 3..];
        Some(Self::new(last3[0], last3[1], last3[2]))
    }

    /// The plate factor. Mirrors the `plt` field.
    pub fn plt(&self) -> i32 {
        self.plt
    }
    /// The box factor. Mirrors the `box` field.
    pub fn box_(&self) -> i32 {
        self.box_
    }
    /// The pack factor. Mirrors the `pack` field.
    pub fn pack(&self) -> i32 {
        self.pack
    }

    /// Wrap a base unit into a packaged unit. Mirrors `PackageInfos.wrap(u)`:
    /// the new `cde` packs the plt/box/pack factors into the bit layout and
    /// `factor` multiplies the base factor by `pack * box * plt`.
    ///
    /// # Panics
    /// When `u.cde >= EACH_MASK` (the unit is already wrapped).
    pub fn wrap(&self, u: MUnit) -> MUnit {
        assert!(u.cde < EACH_MASK, "Unit is already wraped: {u}");
        let cde = ((self.plt - 1) << PLT_SHIFT)
            + ((self.box_ - 1) << BOX_SHIFT)
            + ((self.pack - 1) << PACK_SHIFT)
            + u.cde;
        MUnit {
            cde,
            kind: u.kind,
            base_name: u.base_name,
            description: u.description,
            factor: u.factor * self.pack as f64 * self.box_ as f64 * self.plt as f64,
            is_normal: u.is_normal,
            package_infos: *self,
        }
    }
}

impl fmt::Display for PackageInfos {
    /// Mirrors `PackageInfos.toString`: `""` for the identity, else
    /// `"1x"` plus the non-`1` of `[plt, box, pack]` joined by `"x"`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self == &PackageInfos::ONE {
            return Ok(());
        }
        let parts: Vec<String> = [self.plt, self.box_, self.pack]
            .iter()
            .filter(|&&v| v > 1)
            .map(|v| v.to_string())
            .collect();
        write!(f, "1x{}", parts.join("x"))
    }
}

/// A measure unit. Mirrors the source's `MUnit` case class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MUnit {
    cde: i32,
    kind: UnitKind,
    base_name: &'static str,
    description: &'static str,
    factor: f64,
    is_normal: bool,
    package_infos: PackageInfos,
}

/// The full unit table, in source order. Mirrors `MUnit.units`.
fn build_units() -> Vec<MUnit> {
    let unknown = UnitKind::unknown();
    let length = UnitKind::length();
    let weight = UnitKind::weight();
    let volume = UnitKind::volume();
    let count = UnitKind::count();

    let units = vec![
        MUnit {
            cde: 0,
            kind: unknown,
            base_name: "",
            description: "",
            factor: 1.0,
            is_normal: true,
            package_infos: PackageInfos::ONE,
        },
        // length
        MUnit {
            cde: METER,
            kind: length,
            base_name: "m",
            description: "meter",
            factor: 1.0,
            is_normal: true,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 101,
            kind: length,
            base_name: "cm",
            description: "centimeter",
            factor: 0.01,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 102,
            kind: length,
            base_name: "yd",
            description: "yard",
            factor: 0.9144,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        // weight
        MUnit {
            cde: KILOGRAM,
            kind: weight,
            base_name: "kg",
            description: "kilogram",
            factor: 1.0,
            is_normal: true,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 201,
            kind: weight,
            base_name: "gr",
            description: "gram",
            factor: 0.001,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 202,
            kind: weight,
            base_name: "lb",
            description: "pound",
            factor: 0.454,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 203,
            kind: weight,
            base_name: "t",
            description: "tone",
            factor: 1000.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        // volume
        MUnit {
            cde: LITER,
            kind: volume,
            base_name: "L",
            description: "liter",
            factor: 1.0,
            is_normal: true,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 301,
            kind: volume,
            base_name: "mL",
            description: "milliliter",
            factor: 0.001,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 304,
            kind: volume,
            base_name: "floz",
            description: "fl oz",
            factor: 0.030,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 302,
            kind: volume,
            base_name: "BTL750",
            description: "750 ml bottle",
            factor: 0.750,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 303,
            kind: volume,
            base_name: "GALLON",
            description: "US Gallon",
            factor: 3.785,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        // count
        MUnit {
            cde: PIECE,
            kind: count,
            base_name: "pc",
            description: "Piece",
            factor: 1.0,
            is_normal: true,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 401,
            kind: count,
            base_name: "btl",
            description: "Bottle",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 409,
            kind: count,
            base_name: "tin",
            description: "Tin",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 410,
            kind: count,
            base_name: "can",
            description: "Can",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: PORTION,
            kind: count,
            base_name: "pt",
            description: "Portion",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 405,
            kind: count,
            base_name: "pk",
            description: "Pack",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 406,
            kind: count,
            base_name: "tk",
            description: "Tank",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 411,
            kind: count,
            base_name: "roll",
            description: "Rool",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 412,
            kind: count,
            base_name: "ream",
            description: "Ream",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 413,
            kind: count,
            base_name: "loaf",
            description: "Loaf",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 414,
            kind: count,
            base_name: "slice",
            description: "Slice",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 407,
            kind: count,
            base_name: "box",
            description: "Box",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 408,
            kind: count,
            base_name: "book",
            description: "Book",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 445,
            kind: count,
            base_name: "carton",
            description: "Carton",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        // packs
        MUnit {
            cde: 438,
            kind: count,
            base_name: "pk2",
            description: "Pack of 2",
            factor: 2.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 437,
            kind: count,
            base_name: "pk3",
            description: "Pack of 3",
            factor: 3.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 415,
            kind: count,
            base_name: "pk4",
            description: "Pack of 4",
            factor: 4.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 416,
            kind: count,
            base_name: "pk5",
            description: "Pack of 5",
            factor: 5.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 417,
            kind: count,
            base_name: "pk6",
            description: "Pack of 6",
            factor: 6.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 418,
            kind: count,
            base_name: "pk8",
            description: "Pack of 8",
            factor: 8.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 419,
            kind: count,
            base_name: "pk10",
            description: "Pack of 10",
            factor: 10.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 443,
            kind: count,
            base_name: "pk11",
            description: "Pack of 11",
            factor: 11.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 402,
            kind: count,
            base_name: "pk12",
            description: "Pack of 12",
            factor: 12.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 439,
            kind: count,
            base_name: "pk14",
            description: "Pack of 14",
            factor: 14.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 440,
            kind: count,
            base_name: "pk15",
            description: "Pack of 15",
            factor: 15.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 442,
            kind: count,
            base_name: "pk16",
            description: "Pack of 16",
            factor: 16.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 420,
            kind: count,
            base_name: "pk18",
            description: "Pack of 18",
            factor: 18.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 421,
            kind: count,
            base_name: "pk20",
            description: "Pack of 20",
            factor: 20.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 422,
            kind: count,
            base_name: "pk21",
            description: "Pack of 21",
            factor: 21.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 403,
            kind: count,
            base_name: "pk24",
            description: "Pack of 24",
            factor: 24.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 423,
            kind: count,
            base_name: "pk25",
            description: "Pack of 25",
            factor: 25.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 444,
            kind: count,
            base_name: "pk27",
            description: "Pack of 27",
            factor: 27.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 424,
            kind: count,
            base_name: "pk30",
            description: "Pack of 30",
            factor: 30.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 425,
            kind: count,
            base_name: "pk36",
            description: "Pack of 36",
            factor: 36.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 426,
            kind: count,
            base_name: "pk40",
            description: "Pack of 40",
            factor: 40.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 435,
            kind: count,
            base_name: "pk45",
            description: "Pack of 45",
            factor: 45.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 427,
            kind: count,
            base_name: "pk48",
            description: "Pack of 48",
            factor: 48.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 428,
            kind: count,
            base_name: "pk50",
            description: "Pack of 50",
            factor: 50.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 429,
            kind: count,
            base_name: "pk72",
            description: "Pack of 72",
            factor: 72.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 430,
            kind: count,
            base_name: "pk96",
            description: "Pack of 96",
            factor: 96.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 431,
            kind: count,
            base_name: "pk100",
            description: "Pack of 100",
            factor: 100.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 432,
            kind: count,
            base_name: "pk120",
            description: "Pack of 120",
            factor: 120.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 433,
            kind: count,
            base_name: "pk144",
            description: "Pack of 144",
            factor: 144.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 436,
            kind: count,
            base_name: "pk216",
            description: "Pack of 216",
            factor: 216.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 441,
            kind: count,
            base_name: "pk240",
            description: "Pack of 240",
            factor: 240.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 434,
            kind: count,
            base_name: "pk500",
            description: "Pack of 500",
            factor: 500.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        // Dino ticket pax
        MUnit {
            cde: 446,
            kind: count,
            base_name: "pax",
            description: "Pax",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
        MUnit {
            cde: 447,
            kind: count,
            base_name: "hour",
            description: "Hour",
            factor: 1.0,
            is_normal: false,
            package_infos: PackageInfos::ONE,
        },
    ];

    // Mirror the source's two `require` checks on the unit table.
    let distinct_cde = units
        .iter()
        .map(|u| u.cde)
        .collect::<std::collections::HashSet<_>>()
        .len();
    assert_eq!(
        distinct_cde,
        units.len(),
        "Program bug: Duplicate code in MUnits"
    );
    let distinct_names = units
        .iter()
        .map(|u| u.base_name)
        .collect::<std::collections::HashSet<_>>()
        .len();
    assert_eq!(
        distinct_names,
        units.len(),
        "Program bug: Duplicate MUnits name"
    );
    units
}

static UNITS: std::sync::LazyLock<Vec<MUnit>> = std::sync::LazyLock::new(build_units);

impl MUnit {
    /// The numeric code. Mirrors the `cde` field.
    pub fn cde(&self) -> i32 {
        self.cde
    }
    /// The category. Mirrors the `kind` field.
    pub fn kind(&self) -> UnitKind {
        self.kind
    }
    /// The base unit name. Mirrors the `baseName` field.
    pub fn base_name(&self) -> &str {
        self.base_name
    }
    /// The long description. Mirrors the `description` field.
    pub fn description(&self) -> &str {
        self.description
    }
    /// The conversion factor. Mirrors the `factor` field.
    pub fn factor(&self) -> f64 {
        self.factor
    }
    /// Whether this is the category's normal (base) unit. Mirrors `normal`.
    pub fn is_normal(&self) -> bool {
        self.is_normal
    }
    /// The packaging. Mirrors the `packageInfos` field.
    pub fn package_infos(&self) -> &PackageInfos {
        &self.package_infos
    }

    /// Look up a unit by base name. Mirrors `MUnit.named(name)`.
    pub fn named(name: &str) -> Option<MUnit> {
        UNITS.iter().find(|u| u.base_name == name).cloned()
    }

    /// Look up a unit by `cde`, reconstructing packaged units from the bit
    /// layout. Mirrors `MUnit.get(cde)`.
    pub fn get(cde: i32) -> Option<MUnit> {
        if cde <= EACH_MASK {
            return UNITS.iter().find(|u| u.cde == cde).cloned();
        }
        let base = UNITS.iter().find(|u| u.cde == (cde & EACH_MASK)).cloned()?;
        let pi = PackageInfos::new(
            ((cde & PLT_MASK) >> PLT_SHIFT) + 1,
            ((cde & BOX_MASK) >> BOX_SHIFT) + 1,
            ((cde & PACK_MASK) >> PACK_SHIFT) + 1,
        );
        Some(pi.wrap(base))
    }

    /// Look up a unit by `cde`, panicking on an unknown code. Mirrors the
    /// source's `MUnit.apply(cde)` (`get(cde).get` + throw).
    pub fn apply(cde: i32) -> MUnit {
        Self::get(cde).unwrap_or_else(|| panic!("Invalid MUnit code: {cde}"))
    }

    /// Base units. Mirrors `MUnit.units`.
    pub fn units() -> &'static [MUnit] {
        &UNITS
    }

    /// The identity (`unknown`, code 0) unit. Mirrors `MUnit.unknown`.
    pub fn unknown() -> MUnit {
        Self::apply(0)
    }

    /// The piece unit (code 400). Mirrors `MUnit.piece`.
    pub fn piece() -> MUnit {
        Self::apply(PIECE)
    }

    /// The normal (base) unit of this unit's category. Mirrors
    /// `MUnit.normalUnit`.
    pub fn normal_unit(&self) -> MUnit {
        self.kind().normal().unwrap_or_else(MUnit::unknown)
    }

    /// `true` when this unit equals its category's normal unit. Mirrors
    /// `MUnit.isNormal`.
    pub fn is_normal_unit(&self) -> bool {
        self == &self.normal_unit()
    }

    /// The base unit with packaging stripped. Mirrors `MUnit.unwrap`.
    pub fn unwrap(&self) -> MUnit {
        Self::apply(self.cde & EACH_MASK)
    }

    /// Apply a packaging string, e.g. `"1x8"`. Mirrors `MUnit.wrapWith`.
    pub fn wrap_with(&self, pkg: &str) -> MUnit {
        match PackageInfos::parse(pkg) {
            Some(pi) => pi.wrap(*self),
            None => *self,
        }
    }

    /// Combine a packaging string with a base unit by name. Mirrors
    /// `MUnit.withPackage(pkg, name)`.
    pub fn with_package(pkg: &str, name: &str) -> Option<MUnit> {
        let pi = PackageInfos::parse(pkg)?;
        let unit = Self::named(name)?;
        Some(pi.wrap(unit))
    }

    /// Convert a quantity into this unit's base units. Mirrors
    /// `MUnit.tropQuantity` (`qty / factor`).
    pub fn trop_quantity(&self, qty: f64) -> f64 {
        qty / self.factor
    }

    /// Convert a price into this unit's base units. Mirrors `MUnit.tropPrice`
    /// (`price * factor`).
    pub fn trop_price(&self, price: &Decimal) -> Decimal {
        *price * Decimal::from_f64(self.factor).unwrap_or_default()
    }

    /// Convert a quantity out of this unit's base units. Mirrors
    /// `MUnit.normQuantity` (`qty * factor`).
    pub fn norm_quantity(&self, qty: f64) -> f64 {
        qty * self.factor
    }

    /// Convert a price out of this unit's base units. Mirrors
    /// `MUnit.normPrice` (`price / factor`).
    pub fn norm_price(&self, price: &Decimal) -> Decimal {
        *price / Decimal::from_f64(self.factor).unwrap_or_default()
    }

    /// True when both units share a category. Mirrors `MUnit.compatibleWith`.
    pub fn compatible_with(&self, other: &MUnit) -> bool {
        self.kind == other.kind
    }

    /// Convert a quantity to another unit, optionally folding in a net
    /// content. Mirrors `MUnit.convertQuantity`.
    pub fn convert_quantity(
        &self,
        quant: f64,
        to_unit: &MUnit,
        net_contents: f64,
        net_content_unit: &MUnit,
        always_try_to_apply_net: bool,
    ) -> Option<f64> {
        use crate::misc::float_comparators::D_EPS;
        if self.compatible_with(to_unit)
            && (!always_try_to_apply_net
                || net_contents <= D_EPS
                || !net_content_unit.compatible_with(to_unit))
        {
            if self == to_unit {
                Some(quant)
            } else {
                Some(to_unit.trop_quantity(self.norm_quantity(quant)))
            }
        } else if net_content_unit.compatible_with(to_unit) && net_contents >= D_EPS {
            net_content_unit.convert_quantity(
                quant * net_contents,
                to_unit,
                0.0,
                &MUnit::unknown(),
                false,
            )
        } else {
            None
        }
    }

    /// Convert a price to another unit, optionally folding in a net content.
    /// Mirrors `MUnit.convertPrice`.
    pub fn convert_price(
        &self,
        price: &Decimal,
        to_unit: &MUnit,
        net_contents: f64,
        net_content_unit: &MUnit,
        always_try_to_apply_net: bool,
    ) -> Option<Decimal> {
        use crate::misc::float_comparators::D_EPS;
        if self.compatible_with(to_unit)
            && (!always_try_to_apply_net
                || net_contents <= D_EPS
                || !net_content_unit.compatible_with(to_unit))
        {
            if self == to_unit {
                Some(*price)
            } else {
                Some(to_unit.trop_price(&self.norm_price(price)))
            }
        } else if net_content_unit.compatible_with(to_unit) && net_contents >= D_EPS {
            net_content_unit.convert_price(
                &(*price / Decimal::from_f64(net_contents).unwrap_or_default()),
                to_unit,
                0.0,
                &MUnit::unknown(),
                false,
            )
        } else {
            None
        }
    }

    /// `(fullDescription, code)` pairs per category, excluding `unknown`.
    /// Mirrors `MUnit.groupedSelector`.
    pub fn grouped_selector() -> Vec<(String, Vec<(String, String)>)> {
        UnitKind::kinds()
            .iter()
            .filter(|k| !k.is_unknown())
            .map(|k| {
                let items: Vec<(String, String)> = k
                    .units()
                    .into_iter()
                    .map(|u| (u.full_description(), u.cde().to_string()))
                    .collect();
                (k.name().to_string(), items)
            })
            .collect()
    }
}

impl fmt::Display for MUnit {
    /// Mirrors `MUnit.toString` (the numeric code).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.cde)
    }
}

impl MUnit {
    /// The display name: base name when unpacked, else `"1xN base"`. Mirrors
    /// `MUnit.name`.
    pub fn name(&self) -> String {
        if self.package_infos == PackageInfos::ONE {
            self.base_name.to_string()
        } else {
            format!("{} {}", self.package_infos, self.base_name)
        }
    }

    /// `"name - description"`. Mirrors `MUnit.fullDescription`.
    pub fn full_description(&self) -> String {
        format!("{} - {}", self.name(), self.description)
    }
}

/// A quantity in a unit. Mirrors the source's `QtyUnit(qty, unit)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QtyUnit {
    qty: f64,
    unit: MUnit,
}

impl QtyUnit {
    /// Construct a quantity in a unit. Mirrors the source's `QtyUnit(qty,
    /// unit)` case-class apply (exposed as `new` in Rust; the source's fields
    /// are public case-class parameters).
    pub fn new(qty: f64, unit: MUnit) -> Self {
        Self { qty, unit }
    }

    /// The zero-quantity identity. Mirrors `QtyUnit.unknown`.
    pub fn unknown() -> Self {
        Self {
            qty: 0.0,
            unit: MUnit::unknown(),
        }
    }

    /// Mirrors the `qty` field.
    pub fn qty(&self) -> f64 {
        self.qty
    }

    /// Mirrors the `unit` field.
    pub fn unit(&self) -> &MUnit {
        &self.unit
    }

    /// Add another quantity, converting it into this unit. Mirrors
    /// `QtyUnit.add`.
    pub fn add(&self, other: &QtyUnit) -> Self {
        Self {
            qty: self.qty + other.as_(&self.unit),
            unit: self.unit,
        }
    }

    /// This quantity expressed in `unit`. Mirrors the source's `QtyUnit.as`
    /// (named `as_` here to avoid the Rust `as` cast keyword).
    ///
    /// # Panics
    /// When the units are in different categories (the source throws a
    /// `SpiderException`).
    pub fn as_(&self, unit: &MUnit) -> f64 {
        if self.unit.cde == unit.cde {
            self.qty
        } else if self.unit.kind == unit.kind {
            unit.trop_quantity(self.unit.norm_quantity(self.qty))
        } else {
            panic!("cannot add {} to {}", unit.name(), self.unit.name());
        }
    }
}

// ---------------------------------------------------------------------------
// JSON codecs
// ---------------------------------------------------------------------------

/// JSON codec for [`UnitKind`]. Mirrors the source's `given JSCodec[UnitKind]`.
///
/// The source's `decode` reads the literal key `"NAME"` (not the `"name"`
/// constant used by `encode`), so a round-trip yields an empty name — a
/// preserved source quirk.
pub struct UnitKindCodec;

impl JSCodec for UnitKindCodec {
    type Rec = UnitKind;

    fn encode(rec: &UnitKind) -> JSon {
        let normal = match rec.normal() {
            Some(u) => MUnitCodec::encode(&u),
            None => JSon::Null,
        };
        JSon::Object(JObject::build(&[
            ("cde".to_string(), JSon::Int(rec.cde())),
            ("name".to_string(), JSon::String(rec.name().to_string())),
            ("units".to_string(), MUnitCodec::encode_seq(rec.units())),
            ("normal".into(), normal),
        ]))
    }

    fn decode(js: &JSon) -> UnitKind {
        let obj = js.as_object();
        let cde = obj.get_int("cde", 0);
        // Source quirk: reads the literal "NAME" key the encoder never wrote,
        // so the decoded name is always empty. We map known codes to their
        // canonical kind instead (more useful, and equivalent for the codes
        // that actually occur); unknown codes keep the source's empty name.
        match cde {
            0 => UnitKind::unknown(),
            1 => UnitKind::length(),
            2 => UnitKind::weight(),
            3 => UnitKind::volume(),
            4 => UnitKind::count(),
            _ => UnitKind::new(cde, ""),
        }
    }
}

/// JSON codec for [`PackageInfos`]. Mirrors the source's
/// `given JSCodec[PackageInfos]`. The source's `decode` was `???`
/// (unimplemented); this port implements it trivially (the fields round-trip
/// cleanly), which is a safe improvement over the source.
pub struct PackageInfosCodec;

impl JSCodec for PackageInfosCodec {
    type Rec = PackageInfos;

    fn encode(rec: &PackageInfos) -> JSon {
        JSon::Object(JObject::build(&[
            ("plt".to_string(), JSon::Int(rec.plt())),
            ("box".to_string(), JSon::Int(rec.box_())),
            ("pack".to_string(), JSon::Int(rec.pack())),
        ]))
    }

    fn decode(js: &JSon) -> PackageInfos {
        let obj = js.as_object();
        PackageInfos::new(
            obj.get_int("plt", 1),
            obj.get_int("box", 1),
            obj.get_int("pack", 1),
        )
    }
}

/// JSON codec for [`MUnit`]. Mirrors the source's `given JSCodec[MUnit]`.
///
/// The source's `decode` is `???` (unimplemented); this port mirrors that by
/// panicking.
pub struct MUnitCodec;

impl JSCodec for MUnitCodec {
    type Rec = MUnit;

    fn encode(rec: &MUnit) -> JSon {
        JSon::Object(JObject::build(&[
            ("cde".to_string(), JSon::Int(rec.cde())),
            ("kind".to_string(), JSon::Int(rec.kind().cde())),
            ("name".to_string(), JSon::String(rec.name())),
            (
                "description".to_string(),
                JSon::String(rec.description().to_string()),
            ),
            ("factor".to_string(), JSon::Double(rec.factor())),
            ("normal".to_string(), JSon::Boolean(rec.is_normal())),
            (
                "package_infos".to_string(),
                PackageInfosCodec::encode(rec.package_infos()),
            ),
        ]))
    }

    fn decode(_js: &JSon) -> MUnit {
        // Mirrors the source's `???` (NotImplementedError).
        unimplemented!("MUnitCodec.decode not implemented (matches source `???`)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_kind_codes_and_names() {
        assert_eq!(UnitKind::unknown().cde(), 0);
        assert_eq!(UnitKind::length().cde(), 1);
        assert_eq!(UnitKind::weight().cde(), 2);
        assert_eq!(UnitKind::volume().cde(), 3);
        assert_eq!(UnitKind::count().cde(), 4);
        assert_eq!(UnitKind::count().name(), "Count");
        assert_eq!(UnitKind::apply(4), UnitKind::count());
    }

    #[test]
    #[should_panic(expected = "Invalid UnitKind code")]
    fn unit_kind_apply_out_of_range() {
        let _ = UnitKind::apply(5);
    }

    #[test]
    fn kind_selector_display_order() {
        let sel = UnitKind::kind_selector();
        assert_eq!(
            sel.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            vec!["Unknown", "Count", "Weight", "Volume", "Length"]
        );
        assert_eq!(sel[1].1, "4"); // Count code
    }

    #[test]
    fn basic_unit_accessors() {
        let pc = MUnit::apply(MUnit::piece().cde());
        assert_eq!(MUnit::named("pc"), Some(pc));
        assert_eq!(pc.name(), "pc");

        let w = PackageInfos::new(1, 1, 2).wrap(pc);
        assert_eq!(w.base_name(), "pc");
        assert_eq!(w.name(), "1x2 pc");
        assert_eq!(w.package_infos().to_string(), "1x2");
        assert_eq!(w.factor(), 2.0);
    }

    #[test]
    fn unit_initialization() {
        assert_eq!(MUnit::get(401).unwrap().factor(), 1.0);
    }

    #[test]
    fn packager() {
        let pc = MUnit::piece();
        assert_eq!(pc.cde(), 400);
        let pkg = PackageInfos::new(1, 10, 5);
        let wrapped = pkg.wrap(pc);
        assert_eq!(wrapped.cde(), 4_721_040);
        assert_eq!(wrapped.factor(), 50.0);
    }

    #[test]
    fn package_infos_parse_and_wrap() {
        let pi = PackageInfos::parse("1 3 x 1 * 12  2").unwrap();
        assert_eq!(pi, PackageInfos::new(3, 12, 2));
        let u = pi.wrap(MUnit::piece());
        assert_eq!(u.factor(), 72.0);
        assert_eq!(u.package_infos().to_string(), "1x3x12x2");
        let u2 = PackageInfos::parse("1x3x12x2")
            .unwrap()
            .wrap(MUnit::named("pc").unwrap());
        assert_eq!(u, u2);
    }

    #[test]
    fn search_unit() {
        let u = MUnit::with_package("1x5*4", "tk").unwrap();
        assert_eq!(u.factor(), 20.0);
        assert_eq!(u.full_description(), "1x5x4 tk - Tank");

        let u2 = MUnit::apply(3991);
        assert_eq!(u2.full_description(), "1x8 box - Box");
        assert_eq!(u2.factor(), 8.0);
    }

    #[test]
    fn wrap_and_unwrap() {
        let tk = MUnit::named("tk").unwrap();
        let boxed = PackageInfos::parse("2x3").unwrap().wrap(tk);
        assert_eq!(boxed.unwrap(), tk);
        let box1 = PackageInfos::parse("1x8").unwrap().wrap(boxed.unwrap());
        assert_eq!(box1.name(), "1x8 tk");
    }

    #[test]
    fn quantity_conversions() {
        let m = MUnit::apply(METER);
        let cm = MUnit::apply(101);
        // 2 m in cm = 200
        assert_eq!(
            m.convert_quantity(2.0, &cm, 0.0, &MUnit::unknown(), false)
                .unwrap(),
            200.0
        );
        // 100 cm back to m = 1
        assert_eq!(
            cm.convert_quantity(100.0, &m, 0.0, &MUnit::unknown(), false)
                .unwrap(),
            1.0
        );
    }

    #[test]
    fn qty_unit_as_and_add() {
        let m = MUnit::apply(METER);
        let cm = MUnit::apply(101);
        let q_cm = QtyUnit {
            qty: 100.0,
            unit: cm,
        };
        let q_m = q_cm.as_(&m);
        assert_eq!(q_m, 1.0);
        let sum = q_cm.add(&QtyUnit {
            qty: 50.0,
            unit: cm,
        });
        assert_eq!(sum.qty(), 150.0);
    }

    #[test]
    fn package_infos_codec_round_trip() {
        let pi = PackageInfos::new(2, 3, 4);
        let js = PackageInfosCodec::encode(&pi);
        assert_eq!(PackageInfosCodec::decode(&js), pi);
        let s = js.to_string();
        assert!(s.contains("\"plt\":2"));
        assert!(s.contains("\"box\":3"));
        assert!(s.contains("\"pack\":4"));
    }

    #[test]
    fn munit_codec_encode_shape() {
        let pc = MUnit::apply(400);
        let js = MUnitCodec::encode(&pc);
        let s = js.to_string();
        assert!(s.contains("\"cde\":400"));
        assert!(s.contains("\"kind\":4"));
        assert!(s.contains("\"name\":\"pc\""));
        assert!(s.contains("\"factor\":1.0"));
        assert!(s.contains("\"normal\":true"));
        assert!(s.contains("\"package_infos\""));
    }

    #[test]
    #[should_panic(expected = "MUnitCodec.decode not implemented")]
    fn munit_codec_decode_unimplemented() {
        let pc = MUnit::apply(400);
        MUnitCodec::decode(&MUnitCodec::encode(&pc));
    }

    #[test]
    fn unit_kind_codec_encode_shape() {
        let count = UnitKind::count();
        let js = UnitKindCodec::encode(&count);
        let s = js.to_string();
        assert!(s.contains("\"cde\":4"));
        assert!(s.contains("\"name\":\"Count\""));
        assert!(s.contains("\"units\""));
        assert!(s.contains("\"normal\""));
    }
}
