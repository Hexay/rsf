//! `fidelity statediff`: two graphics state files (docs/client/STATE-DUMP.md) compared by name.
//! Keys are `<section>.<item>[.<field>]`, e.g. `globals.TOD_Fogginess`,
//! `materials.<name>|<shader>.<prop>`, `compute.<shader>.<name>`, `objects.<type>.<field>`;
//! allow-list globs (`allow`) match them.

pub mod allow;
mod draws;
pub mod report;
mod scale;
mod sections;
pub mod value;

use crate::state::StateFile;
use serde::Serialize;
use serde_json::Value;
pub use value::Tol;

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Value,
    Type,
    OnlyA,
    OnlyB,
    Keywords,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Value => "value",
            Kind::Type => "type",
            Kind::OnlyA => "only_a",
            Kind::OnlyB => "only_b",
            Kind::Keywords => "keywords",
        }
    }
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Finding {
    pub key: String,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<Value>,
    pub rel: f64,
    pub abs: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_a: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_b: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<String>,
    /// Scale-factor groups this value belongs to (its material, its property across materials).
    #[serde(skip)]
    pub groups: Vec<String>,
    #[serde(skip)]
    pub ratio: Option<f64>,
}

impl Finding {
    pub fn new(key: String, kind: Kind) -> Self {
        Self {
            key,
            kind,
            a: None,
            b: None,
            rel: 0.0,
            abs: 0.0,
            by_a: None,
            by_b: None,
            flags: Vec::new(),
            allowed: None,
            groups: Vec::new(),
            ratio: None,
        }
    }
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Side {
    pub path: String,
    pub source: String,
    pub build: String,
    pub scene: String,
}

impl Side {
    pub fn of(path: &str, f: &StateFile) -> Self {
        Self {
            path: path.into(),
            source: f.source.clone(),
            build: f.build.clone(),
            scene: f.scene.clone(),
        }
    }
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Report {
    pub a: Side,
    pub b: Side,
    pub tol: Tol,
    /// Names compared in both files, per section.
    pub matched: std::collections::BTreeMap<String, usize>,
    pub findings: Vec<Finding>,
}

impl Report {
    pub fn open(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| f.allowed.is_none())
    }

    /// 0 clean or fully allow-listed, 1 any open finding.
    pub fn exit_code(&self) -> u8 {
        u8::from(self.open().next().is_some())
    }
}

pub fn diff(a: &StateFile, b: &StateFile, tol: Tol, (pa, pb): (&str, &str)) -> Report {
    let mut c = sections::Ctx::new(tol);
    sections::compare_all(&mut c, a, b);
    draws::compare(&mut c, &a.draws, &b.draws);
    scale::flag_shared_factors(&mut c.out);
    let mut findings = c.out;
    findings.sort_by(|x, y| {
        (x.kind, std::cmp::Reverse(ordered(x.rel)), &x.key).cmp(&(y.kind, std::cmp::Reverse(ordered(y.rel)), &y.key))
    });
    Report {
        a: Side::of(pa, a),
        b: Side::of(pb, b),
        tol,
        matched: c.matched,
        findings,
    }
}

/// Total order for sorting by error (NaN, an unmeasurable mismatch, sorts as worst).
fn ordered(x: f64) -> u64 {
    if x.is_nan() { u64::MAX } else { x.to_bits() }
}
