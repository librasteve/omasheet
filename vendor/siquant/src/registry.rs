// Copyright (c) 2026 Stephen Roe

//! The registry: every unit, prefix and quantity type, loaded once from the
//! YAML resource files and never changed afterwards.
//!
//! It is normalised. Units, prefixes and types are separate tables addressed
//! by id; `symbol -> id` is one map per table; a prefixed unit such as `km`
//! is never stored, it is a prefix and a unit found at parse time. At load
//! every prefix x unit combination is checked for ambiguity, so a symbol has
//! one reading.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Arc, OnceLock, RwLock};

use serde::Deserialize;

use crate::dim::{Base, Dim};
use crate::error::{Error, Result};
use crate::quantity::QuantityType;
use crate::unit::{Term, Unit};

const PREFIXES_YAML: &str = include_str!("../resources/prefixes.yaml");
const UNITS_YAML: &str = concat!(
    include_str!("../resources/units.yaml"),
    include_str!("../resources/currency.yaml")
);
const RATES_JSON: &str = include_str!("../resources/rates.json");
const TYPES_YAML: &str = include_str!("../resources/quantity_types.yaml");
const MENU_TXT: &str = concat!(
    include_str!("../resources/menu.txt"),
    include_str!("../resources/currency-menu.txt")
);

/// Which unit a [`Term`] names: an index into the registry's unit table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnitId(pub(crate) u32);

/// Which prefix a [`Term`] has: an index into the registry's prefix table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrefixId(pub(crate) u32);

/// Which symbols a parse may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Cell text: only units marked `live`.
    Live,
    /// A column unit or a definition: any unit in the registry.
    Any,
}

/// Which prefixes a unit takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Prefixable {
    #[default]
    None,
    Si,
    Binary,
    Both,
    /// The prefixes of a count of data: the binary ones and the powers of
    /// ten from kilo up, so `kB` and `GiB` but not a deci-byte, which leaves
    /// `dB` for the decibel.
    Data,
}

/// Where two types share a dimension, the one a calculated result is given
/// (`Energy`, not `Torque`). Fixed, not a setting; a column can declare the
/// other.
pub const INFERRED: [&str; 5] = ["Area", "Energy", "Frequency", "SpecificEnergy", "Momentum"];

/// Whether a prefix is a power of ten or of two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixKind {
    Si,
    Binary,
}

impl Prefixable {
    pub(crate) fn allows(self, kind: PrefixKind, exp: i16) -> bool {
        matches!(
            (self, kind),
            (Prefixable::Both, _)
                | (Prefixable::Si, PrefixKind::Si)
                | (Prefixable::Binary, PrefixKind::Binary)
                | (Prefixable::Data, PrefixKind::Binary)
        ) || (self == Prefixable::Data && kind == PrefixKind::Si && exp >= 3)
    }
}

pub(crate) struct PrefixDef {
    pub symbol: String,
    pub name: String,
    pub alts: Vec<String>,
    pub base: u8,
    pub exp: i16,
    pub scale: f64,
    pub kind: PrefixKind,
}

impl PrefixDef {
    pub(crate) fn all_symbols(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.symbol.as_str()).chain(self.alts.iter().map(String::as_str))
    }
}

pub(crate) struct UnitDef {
    pub symbol: String,
    pub name: String,
    pub alts: Vec<String>,
    pub dims: Dim,
    /// The size of the unit in the coherent SI unit of its dimension.
    pub factor: f64,
    /// Added in the unit's own scale before scaling.
    pub offset: f64,
    pub prefixable: Prefixable,
    pub live: bool,
    pub metric: bool,
    pub currency: bool,
    /// What the unit is defined as; a base unit is defined as itself.
    pub defn: Vec<Term>,
    /// Is it a base unit, one defined by a dimension and not by other units?
    pub is_base: bool,
}

impl UnitDef {
    pub(crate) fn all_symbols(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.symbol.as_str()).chain(self.alts.iter().map(String::as_str))
    }
}

pub(crate) struct TypeDef {
    pub name: String,
    pub dims: Dim,
    pub unit: Option<Vec<Term>>,
}

#[derive(Default)]
pub(crate) struct Inner {
    pub prefixes: Vec<PrefixDef>,
    pub units: Vec<UnitDef>,
    pub types: Vec<TypeDef>,
    pub unit_by_symbol: HashMap<String, UnitId>,
    pub prefix_by_symbol: HashMap<String, PrefixId>,
    /// The dimensionless unit a bare prefix scales: `k.` is prefix `k` and
    /// this. It has no symbol, so it is reached only by that form.
    pub unity: UnitId,
    /// The menu: set once, after the registry exists, as reading it needs one.
    pub menu: OnceLock<Menu>,
    /// What a currency is worth, which changes while the rest never does.
    pub rates: RwLock<Rates>,
}

/// The exchange rates: for each currency but the base, the size of one of it
/// in the base currency, and the date they are as of.
#[derive(Default)]
pub(crate) struct Rates {
    pub as_of: String,
    pub factor: HashMap<UnitId, f64>,
}

/// The menu a host files units and quantity types under: the headings in
/// order, each with the units under it in order, and the heading of every
/// unit and every type.
#[derive(Default)]
pub(crate) struct Menu {
    /// Each heading and the units under it, as the registry writes them.
    pub sections: Vec<(String, Vec<String>)>,
    /// The heading of each unit, by its place in the unit table.
    pub unit_groups: Vec<String>,
    /// The heading of each quantity type, by its place in the type table.
    pub type_groups: Vec<String>,
}

const OTHER: &str = "Other";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PrefixRow {
    symbol: String,
    name: String,
    base: u8,
    exp: i16,
    #[serde(default)]
    alt: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitRow {
    symbol: String,
    name: String,
    #[serde(default)]
    alt: Vec<String>,
    base: Option<String>,
    defn: Option<String>,
    factor: Option<String>,
    offset: Option<String>,
    #[serde(default)]
    prefixable: Prefixable,
    #[serde(default = "yes")]
    live: bool,
    /// False for a unit of another system (imperial, US), which a menu may
    /// hide.
    #[serde(default = "yes")]
    metric: bool,
    /// True for a unit of currency, a sector of a menu of its own.
    #[serde(default)]
    currency: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TypeRow {
    name: String,
    dims: BTreeMap<String, i8>,
    unit: Option<String>,
}

fn resource<T>(what: &str, e: impl fmt::Display) -> Result<T> {
    Err(Error::Resource(format!("{what}: {e}")))
}

/// A symbol is written in cell text, so it cannot hold the notation itself.
fn check_symbol(symbol: &str) -> Result<()> {
    let bad = symbol.is_empty()
        || symbol
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '.' | '^' | '/' | '*' | '(' | ')'));
    if bad {
        return resource(
            "symbol",
            format!("`{symbol}` is empty or holds a space, `.`, `^`, `/`, `*` or a bracket"),
        );
    }
    Ok(())
}

fn parse_decimal(what: &str, text: &str) -> Result<f64> {
    match text.trim().parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => resource(what, format!("`{text}` is not a finite decimal number")),
    }
}

impl Inner {
    pub(crate) fn unit_def(&self, id: UnitId) -> &UnitDef {
        &self.units[id.0 as usize]
    }

    pub(crate) fn prefix_def(&self, id: PrefixId) -> &PrefixDef {
        &self.prefixes[id.0 as usize]
    }

    /// Makes `unity`, which must be the first unit (id 0).
    fn add_unity(&mut self) {
        let id = UnitId(self.units.len() as u32);
        self.unity = id;
        self.units.push(UnitDef {
            symbol: String::new(),
            name: "unity".to_string(),
            alts: Vec::new(),
            dims: Dim::NONE,
            factor: 1.0,
            offset: 0.0,
            prefixable: Prefixable::None,
            live: true,
            metric: true,
            currency: false,
            defn: vec![Term {
                prefix: None,
                unit: id,
                exp: 1,
            }],
            is_base: true,
        });
    }

    /// The size of one term in the coherent unit: (prefix x unit) ^ exponent.
    pub(crate) fn term_factor(&self, t: &Term) -> f64 {
        let scale = t.prefix.map_or(1.0, |p| self.prefix_def(p).scale);
        (scale * self.unit_factor(t.unit)).powi(i32::from(t.exp))
    }

    /// The size of a unit in the coherent unit of its dimension. A currency
    /// other than the base is worth what the rates say, and `NaN` while they
    /// do not.
    fn unit_factor(&self, id: UnitId) -> f64 {
        let def = self.unit_def(id);
        if def.currency && !def.is_base {
            let rates = self.rates.read().unwrap_or_else(|e| e.into_inner());
            return rates.factor.get(&id).copied().unwrap_or(f64::NAN);
        }
        def.factor
    }

    /// The dimension, factor and offset of a normalised list of terms.
    pub(crate) fn eval(&self, terms: &[Term]) -> Result<(Dim, f64, f64)> {
        let mut dims = Dim::NONE;
        let mut factor = 1.0;
        for t in terms {
            if self.unit_factor(t.unit).is_nan() {
                return Err(Error::NoRate(self.unit_def(t.unit).symbol.clone()));
            }
            let scaled = self
                .unit_def(t.unit)
                .dims
                .checked_scale(t.exp)
                .ok_or(Error::Overflow)?;
            dims = dims.checked_add(scaled).ok_or(Error::Overflow)?;
            factor *= self.term_factor(t);
        }
        if !factor.is_finite() || factor == 0.0 {
            return Err(Error::Overflow);
        }
        let offset = match terms {
            [t] if t.exp == 1 && t.prefix.is_none() => self.unit_def(t.unit).offset,
            _ => 0.0,
        };
        Ok((dims, factor, offset))
    }

    /// Terms with an affine unit only ever alone, like terms merged, zero
    /// exponents dropped, and in the canonical order: positive exponents
    /// first, named derived units before base units (`N.m`, not `m.N`), then
    /// the order of the resource file, then no prefix before a prefix.
    pub(crate) fn normalise(&self, terms: Vec<Term>) -> Result<Vec<Term>> {
        if let Some(t) = terms
            .iter()
            .find(|t| self.unit_def(t.unit).offset != 0.0)
            .filter(|t| terms.len() != 1 || t.exp != 1)
        {
            return Err(Error::AffineInCompound(
                self.unit_def(t.unit).symbol.clone(),
            ));
        }
        // A scale (`k.`) is a whole unit too: `k.m` would be unreadable.
        if let Some(t) = terms
            .iter()
            .find(|t| t.unit == self.unity)
            .filter(|t| terms.len() != 1 || t.exp != 1 || t.prefix.is_none())
        {
            let prefix = t.prefix.map_or("", |p| self.prefix_def(p).symbol.as_str());
            return Err(Error::ScaleInCompound(format!("{prefix}.")));
        }
        let mut out: Vec<Term> = Vec::with_capacity(terms.len());
        for t in terms {
            match out
                .iter_mut()
                .find(|o| o.prefix == t.prefix && o.unit == t.unit)
            {
                Some(o) => o.exp = o.exp.checked_add(t.exp).ok_or(Error::Overflow)?,
                None => out.push(t),
            }
        }
        out.retain(|t| t.exp != 0);
        out.sort_by_key(|t| (t.exp < 0, self.unit_def(t.unit).is_base, t.unit, t.prefix));
        Ok(out)
    }

    fn add_prefix(&mut self, row: PrefixRow) -> Result<()> {
        let what = format!("prefix `{}`", row.symbol);
        let (scale, kind) = match row.base {
            10 => (
                parse_decimal(&what, &format!("1e{}", row.exp))?,
                PrefixKind::Si,
            ),
            2 => (2f64.powi(i32::from(row.exp)), PrefixKind::Binary),
            b => return resource(&what, format!("base must be 10 or 2, not {b}")),
        };
        if !scale.is_finite() || scale == 0.0 {
            return resource(&what, "the scale is out of range");
        }
        let id = PrefixId(self.prefixes.len() as u32);
        let symbols = std::iter::once(row.symbol.clone()).chain(row.alt.iter().cloned());
        for s in symbols {
            check_symbol(&s)?;
            if self.prefix_by_symbol.insert(s.clone(), id).is_some() {
                return resource(&what, format!("symbol `{s}` is used twice"));
            }
        }
        self.prefixes.push(PrefixDef {
            symbol: row.symbol,
            name: row.name,
            alts: row.alt,
            base: row.base,
            exp: row.exp,
            scale,
            kind,
        });
        Ok(())
    }

    fn add_unit(&mut self, row: UnitRow) -> Result<()> {
        let what = format!("unit `{}`", row.symbol);
        let id = UnitId(self.units.len() as u32);
        let row_factor = parse_decimal(&what, row.factor.as_deref().unwrap_or("1"))?;
        let offset = parse_decimal(&what, row.offset.as_deref().unwrap_or("0"))?;
        if row_factor <= 0.0 {
            return resource(&what, "the factor must be positive");
        }
        if offset != 0.0 && row.prefixable != Prefixable::None {
            return resource(&what, "an affine unit cannot take prefixes");
        }
        let (dims, factor, defn) = match (&row.base, &row.defn) {
            (Some(b), None) => {
                let Some(base) = Base::from_name(b) else {
                    return resource(&what, format!("`{b}` is not a base dimension"));
                };
                let me = Term {
                    prefix: None,
                    unit: id,
                    exp: 1,
                };
                (Dim::of(base), row_factor, vec![me])
            }
            (None, Some(d)) => {
                let terms = self
                    .parse_terms(d, Scope::Any)
                    .or_else(|e| resource(&what, format!("defn `{d}`: {e}")))?;
                let (dims, f, off) = self.eval(&terms)?;
                if off != 0.0 {
                    return resource(&what, "defn must not be an affine unit");
                }
                (dims, f * row_factor, terms)
            }
            _ => return resource(&what, "needs exactly one of `base` and `defn`"),
        };
        let symbols = std::iter::once(row.symbol.clone()).chain(row.alt.iter().cloned());
        for s in symbols {
            check_symbol(&s)?;
            if self.unit_by_symbol.insert(s.clone(), id).is_some() {
                return resource(&what, format!("symbol `{s}` is used twice"));
            }
        }
        self.units.push(UnitDef {
            symbol: row.symbol,
            name: row.name,
            alts: row.alt,
            dims,
            factor,
            offset,
            prefixable: row.prefixable,
            live: row.live,
            metric: row.metric,
            currency: row.currency,
            defn,
            is_base: row.base.is_some(),
        });
        Ok(())
    }

    /// Fails if any prefix x unit symbol reads as another, or as a unit.
    fn validate_symbols(&self) -> Result<()> {
        let mut seen: HashMap<String, String> = self
            .unit_by_symbol
            .keys()
            .map(|s| (s.clone(), format!("the unit `{s}`")))
            .collect();
        for p in &self.prefixes {
            for u in &self.units {
                if !u.prefixable.allows(p.kind, p.exp) {
                    continue;
                }
                for ps in p.all_symbols() {
                    for us in u.all_symbols() {
                        let s = format!("{ps}{us}");
                        let this = format!("`{ps}` + `{us}`");
                        if let Some(prev) = seen.insert(s.clone(), this.clone()) {
                            return resource(
                                "symbols",
                                format!("`{s}` is ambiguous: {prev} and {this}"),
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn add_type(&mut self, row: TypeRow) -> Result<()> {
        let what = format!("quantity type `{}`", row.name);
        if self.types.iter().any(|t| t.name == row.name) {
            return resource(&what, "the name is used twice");
        }
        let mut dims = Dim::NONE;
        for (k, v) in &row.dims {
            let Some(base) = Base::from_name(k) else {
                return resource(&what, format!("`{k}` is not a base dimension"));
            };
            dims = dims.with(base, *v);
        }
        let unit = match &row.unit {
            None => None,
            Some(text) => {
                let terms = self
                    .parse_terms(text, Scope::Any)
                    .or_else(|e| resource(&what, format!("unit `{text}`: {e}")))?;
                if self.eval(&terms)?.0 != dims {
                    return resource(&what, format!("unit `{text}` has a different dimension"));
                }
                Some(terms)
            }
        };
        self.types.push(TypeDef {
            name: row.name,
            dims,
            unit,
        });
        Ok(())
    }
}

/// The registry of units, prefixes and quantity types: a cheap handle to
/// immutable data.
#[derive(Clone)]
pub struct Registry(pub(crate) Arc<Inner>);

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Registry {{ units: {}, prefixes: {}, types: {} }}",
            self.0.units.len(),
            self.0.prefixes.len(),
            self.0.types.len()
        )
    }
}

/// The snapshot of rates compiled into the crate: the shape of the file
/// currency-api serves, `{"date": "2026-11-18", "usd": {"eur": 0.86, ...}}`.
#[derive(Deserialize)]
struct Bundled {
    date: String,
    usd: HashMap<String, f64>,
}

/// What a caller may know of one unit.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitInfo<'a> {
    pub symbol: &'a str,
    pub name: &'a str,
    pub dims: Dim,
    pub prefixable: Prefixable,
    pub live: bool,
    /// Is it a metric unit? A menu may hide the others.
    pub metric: bool,
    /// Is it a currency? A menu keeps these in a sector of their own.
    pub currency: bool,
    /// The heading a menu files it under, one of [`Registry::groups`].
    pub group: &'a str,
    /// The other symbols it is written with: `€` for `EUR`, `º` for `°`.
    pub alts: &'a [String],
}

/// What a caller may know of one prefix.
#[derive(Clone, Debug, PartialEq)]
pub struct PrefixInfo<'a> {
    pub symbol: &'a str,
    pub name: &'a str,
    pub base: u8,
    pub exp: i16,
}

impl Registry {
    /// The registry built from the resource files compiled into the crate.
    pub fn builtin() -> &'static Registry {
        static BUILTIN: OnceLock<Registry> = OnceLock::new();
        BUILTIN.get_or_init(|| {
            let bundled: Bundled =
                serde_yaml_ng::from_str(RATES_JSON).expect("the embedded rates are valid");
            Registry::load(
                PREFIXES_YAML,
                UNITS_YAML,
                TYPES_YAML,
                MENU_TXT,
                Some(&bundled),
            )
            .expect("the embedded resource files are valid")
        })
    }

    /// A registry from three YAML documents, in the schema of `resources/`.
    /// Units may only be defined over units listed before them.
    /// Everything is then filed under `Other`.
    pub fn from_yaml(prefixes: &str, units: &str, types: &str) -> Result<Registry> {
        Registry::from_yaml_with_menu(prefixes, units, types, "")
    }

    /// A registry from three YAML documents and a menu, in the schema of
    /// `resources/menu.txt`: `== Heading` lines, each followed by the units
    /// under it, one a line, the unit first and anything after ` | ` a note.
    /// With a menu every live unit and every preferred unit of a type must be
    /// named in it, once.
    pub fn from_yaml_with_menu(
        prefixes: &str,
        units: &str,
        types: &str,
        menu: &str,
    ) -> Result<Registry> {
        Registry::load(prefixes, units, types, menu, None)
    }

    /// As [`Registry::from_yaml_with_menu`], with rates set before the menu
    /// is read, as reading it converts every unit in it.
    fn load(
        prefixes: &str,
        units: &str,
        types: &str,
        menu: &str,
        rates: Option<&Bundled>,
    ) -> Result<Registry> {
        let prefix_rows: Vec<PrefixRow> =
            serde_yaml_ng::from_str(prefixes).or_else(|e| resource("prefixes.yaml", e))?;
        let unit_rows: Vec<UnitRow> =
            serde_yaml_ng::from_str(units).or_else(|e| resource("units.yaml", e))?;
        let type_rows: Vec<TypeRow> =
            serde_yaml_ng::from_str(types).or_else(|e| resource("quantity_types.yaml", e))?;
        let mut inner = Inner::default();
        inner.add_unity();
        for row in prefix_rows {
            inner.add_prefix(row)?;
        }
        for row in unit_rows {
            inner.add_unit(row)?;
        }
        inner.validate_symbols()?;
        for row in type_rows {
            inner.add_type(row)?;
        }
        let reg = Registry(Arc::new(inner));
        if let Some(r) = rates {
            reg.set_rates(&r.date, r.usd.iter().map(|(k, v)| (k.as_str(), *v)));
        }
        let menu = reg.read_menu(menu)?;
        let _ = reg.0.menu.set(menu);
        Ok(reg)
    }

    /// Reads a menu, and files every unit and type under one of its headings.
    fn read_menu(&self, text: &str) -> Result<Menu> {
        let mut sections: Vec<(String, Vec<String>)> = Vec::new();
        let mut group_of_unit: HashMap<String, usize> = HashMap::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = || format!("menu.txt line {}", n + 1);
            if let Some(heading) = line.strip_prefix("==") {
                sections.push((heading.trim().to_string(), Vec::new()));
                continue;
            }
            let Some(section) = sections.len().checked_sub(1) else {
                return resource(&at(), "a unit before any `== heading`");
            };
            let unit = line.split(" | ").next().unwrap_or(line).trim();
            let shown = match self.parse_unit(unit, Scope::Any) {
                Ok(u) => u.to_string(),
                Err(e) => return resource(&at(), format!("`{unit}` is not a unit: {e}")),
            };
            if group_of_unit.insert(shown.clone(), section).is_some() {
                return resource(&at(), format!("`{shown}` is in the menu twice"));
            }
            sections[section].1.push(shown);
        }
        let filed = !sections.is_empty();
        let heading = |shown: &str, what: &str| -> Result<String> {
            match group_of_unit.get(shown) {
                Some(&i) => Ok(sections[i].0.clone()),
                None if filed => resource("menu.txt", format!("{what} `{shown}` is in no group")),
                None => Ok(OTHER.to_string()),
            }
        };
        let mut unit_groups = Vec::with_capacity(self.0.units.len());
        for u in &self.0.units {
            let group = if u.symbol.is_empty() || !u.live {
                OTHER.to_string()
            } else {
                let shown = self.parse_unit(&u.symbol, Scope::Any)?.to_string();
                heading(&shown, "the unit")?
            };
            unit_groups.push(group);
        }
        let mut type_groups = Vec::with_capacity(self.0.types.len());
        for t in &self.0.types {
            let group = match &t.unit {
                Some(terms) => {
                    let shown = Unit::from_terms(self, terms.clone())?.to_string();
                    heading(&shown, "the preferred unit")?
                }
                None => OTHER.to_string(),
            };
            type_groups.push(group);
        }
        // What is filed under `Other` with no such heading still has one.
        let uses_other = unit_groups.iter().chain(&type_groups).any(|g| g == OTHER);
        if uses_other && !sections.iter().any(|(h, _)| h == OTHER) {
            sections.push((OTHER.to_string(), Vec::new()));
        }
        Ok(Menu {
            sections,
            unit_groups,
            type_groups,
        })
    }

    /// The headings a menu files units and quantity types under, in order.
    pub fn groups(&self) -> Vec<&str> {
        self.menu().map(|(heading, _)| heading).collect()
    }

    /// Each heading with the units under it, in the order of the menu
    /// (`resources/menu.txt`), each as the registry writes it: `N.m`.
    pub fn menu(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.0
            .menu
            .get()
            .into_iter()
            .flat_map(|m| m.sections.iter())
            .map(|(h, units)| (h.as_str(), units.as_slice()))
    }

    /// Sets what currencies are worth: for each code, how many of it make one
    /// US dollar, as of the date `as_of`. A code is read in either case; one
    /// that is no currency, or the dollar itself, or a rate that is not a
    /// positive number, is left out. A currency not named keeps its rate.
    /// Returns how many were set.
    ///
    /// The registry is shared, so every user of it sees the new rates; a
    /// [`Unit`] already parsed keeps the rates it was parsed with.
    pub fn set_rates<'a>(
        &self,
        as_of: &str,
        per_usd: impl IntoIterator<Item = (&'a str, f64)>,
    ) -> usize {
        let mut set = 0;
        let mut rates = self.0.rates.write().unwrap_or_else(|e| e.into_inner());
        for (code, rate) in per_usd {
            let Some(&id) = self.0.unit_by_symbol.get(&code.to_uppercase()) else {
                continue;
            };
            let def = self.0.unit_def(id);
            if !def.currency || def.is_base || !rate.is_finite() || rate <= 0.0 {
                continue;
            }
            rates.factor.insert(id, 1.0 / rate);
            set += 1;
        }
        if set > 0 {
            rates.as_of = as_of.to_string();
        }
        set
    }

    /// How many of a currency make one US dollar, if there is a rate for it.
    pub fn rate(&self, code: &str) -> Option<f64> {
        let id = *self.0.unit_by_symbol.get(&code.to_uppercase())?;
        let def = self.0.unit_def(id);
        if !def.currency {
            return None;
        }
        if def.is_base {
            return Some(1.0);
        }
        let rates = self.0.rates.read().unwrap_or_else(|e| e.into_inner());
        rates.factor.get(&id).map(|f| 1.0 / f)
    }

    /// The sign a currency is written with, `€` for `EUR`, if it has one: the
    /// first alternate of its code, which is how a front end shows an amount
    /// of it before the number.
    pub fn currency_sign(&self, code: &str) -> Option<&str> {
        let id = *self.0.unit_by_symbol.get(code)?;
        let def = self.0.unit_def(id);
        if !def.currency {
            return None;
        }
        def.alts.first().map(String::as_str)
    }

    /// The date the rates are as of, as it was given to [`Registry::set_rates`].
    pub fn rates_as_of(&self) -> String {
        let rates = self.0.rates.read().unwrap_or_else(|e| e.into_inner());
        rates.as_of.clone()
    }

    /// The unit written as `text`, in the notation of cell text.
    pub fn parse_unit(&self, text: &str, scope: Scope) -> Result<Unit> {
        let terms = self.0.parse_terms(text, scope)?;
        Unit::from_terms(self, terms)
    }

    /// The quantity type called `name`.
    pub fn quantity_type(&self, name: &str) -> Option<QuantityType> {
        let index = self.0.types.iter().position(|t| t.name == name)?;
        Some(QuantityType::new(self.clone(), index))
    }

    /// The quantity type with this id (see [`QuantityType::id`]).
    pub fn quantity_type_by_id(&self, id: u16) -> Option<QuantityType> {
        let index = usize::from(id);
        (index < self.0.types.len()).then(|| QuantityType::new(self.clone(), index))
    }

    /// Every quantity type, in the order of the resource file, for menus
    /// and help.
    pub fn quantity_types(&self) -> impl Iterator<Item = QuantityType> + '_ {
        (0..self.0.types.len()).map(|i| QuantityType::new(self.clone(), i))
    }

    /// A bare prefix and a `.`, `k.`, as the power it stands for: the base
    /// (10, or 2 for a binary prefix) and the exponent, so `k.` is `(10, 3)`.
    /// A host that reads `1k.` as the number 1000 uses this to shift an exact
    /// decimal. `None` if the text is not a prefix and a trailing `.`.
    pub fn scale(&self, text: &str) -> Option<(u8, i16)> {
        let body = text.strip_suffix('.')?;
        let p = self.0.prefix_by_symbol.get(body)?;
        let def = self.0.prefix_def(*p);
        Some((def.base, def.exp))
    }

    /// The quantity type a result of this dimension is given: the only type
    /// that has it, or where several do, the one in [`INFERRED`]; `None`
    /// where no type has it, and the result is a plain `Quantity`. A column
    /// declared as another type of the same dimension (`Torque` for
    /// `Energy`) still takes the result, as any unit of its dimension fits.
    pub fn infer_type(&self, dims: Dim) -> Option<QuantityType> {
        let all = self.quantity_types_for(dims);
        match all.len() {
            0 | 1 => all.into_iter().next(),
            _ => {
                let fixed = all.iter().find(|t| INFERRED.contains(&t.name()));
                fixed.or(all.first()).cloned()
            }
        }
    }

    /// Every quantity type with exactly this dimension, to suggest a column
    /// type; `infer_type` chooses the one a result is given.
    pub fn quantity_types_for(&self, dims: Dim) -> Vec<QuantityType> {
        (0..self.0.types.len())
            .filter(|&i| self.0.types[i].dims == dims)
            .map(|i| QuantityType::new(self.clone(), i))
            .collect()
    }

    /// Every unit, in the order of the resource file. (Not the unity that a
    /// bare prefix scales; it has no symbol.)
    pub fn units(&self) -> impl Iterator<Item = UnitInfo<'_>> {
        self.0
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| !u.symbol.is_empty())
            .map(|(i, u)| UnitInfo {
                symbol: &u.symbol,
                name: &u.name,
                dims: u.dims,
                prefixable: u.prefixable,
                live: u.live,
                metric: u.metric,
                currency: u.currency,
                group: self
                    .0
                    .menu
                    .get()
                    .map_or(OTHER, |m| m.unit_groups[i].as_str()),
                alts: &u.alts,
            })
    }

    /// Every prefix, in the order of the resource file.
    pub fn prefixes(&self) -> impl Iterator<Item = PrefixInfo<'_>> {
        self.0.prefixes.iter().map(|p| PrefixInfo {
            symbol: &p.symbol,
            name: &p.name,
            base: p.base,
            exp: p.exp,
        })
    }

    pub(crate) fn same(&self, other: &Registry) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
