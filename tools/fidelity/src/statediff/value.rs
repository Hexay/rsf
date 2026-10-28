//! One value against another: tolerance, relative error, and the hints that name a likely cause
//! (colour space, swapped/negated axes, a uniform scale).

use crate::state::Entry;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Tol {
    pub rel: f64,
    pub abs: f64,
}

impl Default for Tol {
    fn default() -> Self {
        Self { rel: 1e-3, abs: 1e-5 }
    }
}

impl Tol {
    /// `rel=1e-3,abs=1e-5` (either part may be left out).
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut t = Self::default();
        for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (k, v) = part.split_once('=').ok_or_else(|| format!("--tol: want k=v, got {part}"))?;
            let v: f64 = v.trim().parse().map_err(|_| format!("--tol: not a number: {v}"))?;
            match k.trim() {
                "rel" => t.rel = v,
                "abs" => t.abs = v,
                other => return Err(format!("--tol: unknown key {other}")),
            }
        }
        Ok(t)
    }

    pub fn close(&self, a: f64, b: f64) -> bool {
        let d = (a - b).abs();
        d <= self.abs || d <= self.rel * a.abs().max(b.abs())
    }

    fn all_close(&self, a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| self.close(*x, *y))
    }

    /// 4x4 matrices: each element against its column's magnitude, so float noise on a ~0 entry
    /// beside 1e4 ones is not a mismatch.
    fn matrix_close(&self, a: &[f64], b: &[f64]) -> bool {
        a.len() == 16
            && b.len() == 16
            && a.chunks(4).zip(b.chunks(4)).all(|(ca, cb)| {
                let m = ca.iter().chain(cb).fold(0.0f64, |m, v| m.max(v.abs()));
                ca.iter().zip(cb).all(|(x, y)| {
                    let d = (x - y).abs();
                    d <= self.abs || d <= self.rel * m
                })
            })
    }
}

/// A number or an array of numbers; anything else is not numeric.
pub fn nums(v: &Value) -> Option<Vec<f64>> {
    match v {
        Value::Number(n) => n.as_f64().map(|x| vec![x]),
        Value::Array(a) => a.iter().map(Value::as_f64).collect(),
        _ => None,
    }
}

/// A raw field value (objects, render settings, lights, cbuffers) typed by its shape.
pub fn entry_of(v: &Value) -> Entry {
    let ty = match v {
        Value::Number(_) => "float",
        Value::Array(a) if a.len() == 16 => "matrix",
        Value::Array(_) => "vector",
        Value::Object(o) if o.contains_key("width") => "texture",
        Value::Bool(_) => "bool",
        Value::String(_) => "string",
        _ => "other",
    };
    Entry {
        ty: ty.into(),
        value: v.clone(),
        by: None,
        space: None,
    }
}

/// A value mismatch: worst relative and absolute component error, hints, and the uniform
/// b / a ratio when every component shares one (the scale-factor pass groups these).
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    pub rel: f64,
    pub abs: f64,
    pub flags: Vec<String>,
    pub ratio: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    /// `a-type vs b-type` when the declared types are incompatible.
    pub type_note: Option<String>,
    pub diff: Option<Diff>,
}

fn compatible(a: &str, b: &str) -> bool {
    // Unity stores SetInt as a float; int vs float is not a type change.
    let num = |t: &str| matches!(t, "float" | "int");
    a == b || (num(a) && num(b))
}

pub fn compare(a: &Entry, b: &Entry, tol: Tol) -> Outcome {
    let type_note = (!compatible(&a.ty, &b.ty)).then(|| format!("{} vs {}", a.ty, b.ty));
    let diff = match (nums(&a.value), nums(&b.value)) {
        (Some(mut x), Some(mut y)) => {
            let n = x.len().min(y.len());
            let linear = |e: &Entry| e.space.as_deref() == Some("linear");
            // One side uploads converted colours (`space: linear`), the other reports stored ones.
            let converted = match (linear(a), linear(b)) {
                (false, true) => to_linear(&mut x),
                (true, false) => to_linear(&mut y),
                _ => false,
            };
            numeric(&x[..n], &y[..n], tol).map(|mut d| {
                if converted {
                    d.flags.push("compared in linear (stored side converted)".into());
                }
                d
            })
        }
        _ if a.ty == "texture" || b.ty == "texture" => texture(&a.value, &b.value),
        _ => (a.value != b.value).then(whole),
    };
    Outcome { type_note, diff }
}

fn whole() -> Diff {
    Diff {
        rel: 1.0,
        abs: f64::NAN,
        flags: Vec::new(),
        ratio: None,
    }
}

/// rgb of a colour to linear (alpha kept); false when it is not 3-4 components.
fn to_linear(v: &mut [f64]) -> bool {
    if !(3..=4).contains(&v.len()) {
        return false;
    }
    v[..3].iter_mut().for_each(|c| *c = gamma_to_linear(*c));
    true
}

/// Size (and the name when both sides have one); formats differ by API and are not compared.
fn texture(a: &Value, b: &Value) -> Option<Diff> {
    let field = |v: &Value, k: &str| v.get(k).cloned();
    if a.is_null() != b.is_null() {
        return Some(whole());
    }
    let named = |v: &Value| field(v, "name").filter(|n| !n.is_null());
    let names_differ = matches!((named(a), named(b)), (Some(x), Some(y)) if x != y);
    let size_differs = ["width", "height"].iter().any(|k| field(a, k) != field(b, k));
    if !(names_differ || size_differs) {
        return None;
    }
    let mut d = whole();
    let dim = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (wa, ha, wb, hb) = (dim(a, "width"), dim(a, "height"), dim(b, "width"), dim(b, "height"));
    if !names_differ && wb > 0.0 && wb < wa && (wa / wb - ha / hb.max(1.0)).abs() < 1e-6 {
        d.flags.push(format!("lower mip resident? b is 1/{} size (streaming)", wa / wb));
    }
    Some(d)
}

/// q and -q are one rotation: b's sign flipped to a's hemisphere.
pub fn same_hemisphere(a: &[f64], b: &mut [f64]) {
    if a.len() == 4 && b.len() == 4 && a.iter().zip(b.iter()).map(|(x, y)| x * y).sum::<f64>() < 0.0 {
        b.iter_mut().for_each(|v| *v = -*v);
    }
}

pub fn numeric(a: &[f64], b: &[f64], tol: Tol) -> Option<Diff> {
    if tol.all_close(a, b) || tol.matrix_close(a, b) {
        return None;
    }
    let (mut rel, mut abs) = (0.0f64, 0.0f64);
    for (x, y) in a.iter().zip(b) {
        let d = (x - y).abs();
        abs = abs.max(d);
        let m = x.abs().max(y.abs());
        if m > 1e-12 {
            rel = rel.max(d / m);
        }
    }
    let mut flags = Vec::new();
    flags.extend(colour_space(a, b, tol));
    flags.extend(permuted(a, b, tol));
    let ratio = uniform_ratio(a, b, tol);
    if let Some(r) = ratio
        && a.iter().filter(|x| x.abs() > 1e-9).count() >= 3
    {
        flags.push(format!("scale factor? x{r:.5} (all components)"));
    }
    Some(Diff { rel, abs, flags, ratio })
}

/// Unity's Mathf.GammaToLinearSpace.
pub fn gamma_to_linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else if v < 1.0 {
        ((v + 0.055) / 1.055).powf(2.4)
    } else {
        v.powf(2.2)
    }
}

/// rgb (alpha ignored) of one side equals the other's gamma-to-linear.
fn colour_space(a: &[f64], b: &[f64], tol: Tol) -> Option<String> {
    // Zero or tiny rgb (and rgb that already agree) match any transfer curve: no evidence.
    let big = |v: &[f64]| v[..3].iter().any(|x| x.abs() > 0.02);
    if a.len() < 3 || !(big(a) || big(b)) || tol.all_close(&a[..3], &b[..3]) {
        return None;
    }
    let loose = Tol { rel: tol.rel.max(2e-3), abs: tol.abs.max(1e-4) };
    let lin = |v: &[f64]| v[..3].iter().map(|x| gamma_to_linear(*x)).collect::<Vec<_>>();
    if loose.all_close(&lin(a), &b[..3]) {
        Some("colour space? b = linear(a)".into())
    } else if loose.all_close(&a[..3], &lin(b)) {
        Some("colour space? a = linear(b)".into())
    } else {
        None
    }
}

const AXES: [char; 3] = ['x', 'y', 'z'];
const PERMS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

/// b's xyz is a permutation and/or negation of a's (w, when present, unchanged).
fn permuted(a: &[f64], b: &[f64], tol: Tol) -> Option<String> {
    if !(3..=4).contains(&a.len()) || (a.len() == 4 && !tol.close(a[3], b[3])) {
        return None;
    }
    for p in PERMS {
        for signs in 0..8u8 {
            if p == [0, 1, 2] && signs == 0 {
                continue;
            }
            let s = |i: usize| if signs >> i & 1 == 1 { -1.0 } else { 1.0 };
            if (0..3).all(|i| tol.close(b[i], s(i) * a[p[i]])) && a[..3].iter().any(|v| v.abs() > tol.abs) {
                let names: Vec<String> =
                    (0..3).map(|i| format!("{}{}", if s(i) < 0.0 { "-" } else { "" }, AXES[p[i]])).collect();
                return Some(format!("permuted/negated? b = a.({})", names.join(",")));
            }
        }
    }
    None
}

/// The one b / a every component shares (zero components must stay zero), if not 1.
fn uniform_ratio(a: &[f64], b: &[f64], tol: Tol) -> Option<f64> {
    let mut r: Option<f64> = None;
    for (x, y) in a.iter().zip(b) {
        if x.abs() <= 1e-9 {
            if y.abs() > tol.abs {
                return None;
            }
            continue;
        }
        let q = y / x;
        match r {
            None => r = Some(q),
            Some(r0) if (q - r0).abs() <= 1e-3 * r0.abs().max(1e-9) => {}
            Some(_) => return None,
        }
    }
    r.filter(|r| (r - 1.0).abs() > tol.rel && r.abs() > 1e-9)
}
