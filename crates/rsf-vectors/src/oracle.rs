//! Generic method oracle rows (docs/truth/TRUTH-EXTRACTOR.md § Oracle): `data/oracle/<name>.toml`
//! names a vanilla fn and its input generators; a truth-only boot writes
//! `data/oracle/<name>.jsonl` (header, then one row per call, exact bits); [`check`] runs our port
//! over every row and reports exact / mismatched / skipped plus the worst inputs.

use serde_json::Value;
use std::fmt;
use std::path::PathBuf;

/// `data/oracle`, or `RSF_ORACLE_DIR` (to check staged rows before they are imported).
pub fn dir() -> PathBuf {
    std::env::var_os("RSF_ORACLE_DIR").map_or_else(config_dir, PathBuf::from)
}

/// `data/oracle`: the tomls (and `known`) always come from here.
pub fn config_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/oracle"))
}

pub struct Oracle {
    pub name: String,
    /// `{oracle, fn, build, world, in: [type specs], this: [{sel, state}]}`.
    pub header: Value,
    pub rows: Vec<Row>,
    /// The toml's `known`: mismatches are reported, not failed (a port fix is pending elsewhere).
    pub known: Option<String>,
}

pub struct Row {
    /// Index into the header's `this`.
    pub t: usize,
    pub inp: Vec<Value>,
    /// `None`: vanilla threw (`err`).
    pub out: Option<Vec<Value>>,
}

/// One output scalar of our port, compared by bits with vanilla's.
#[derive(Clone, Copy, Debug)]
pub enum Out {
    F32(f32),
    F64(f64),
    I(i64),
}

pub fn load(name: &str) -> Result<Oracle, String> {
    let d = dir();
    let text = std::fs::read_to_string(d.join(format!("{name}.jsonl")))
        .or_else(|_| std::fs::read_to_string(d.join(format!("oracle.{name}.jsonl"))))
        .map_err(|e| format!("{name}.jsonl: {e} (task oracle:run)"))?;
    let known = std::fs::read_to_string(config_dir().join(format!("{name}.toml")))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| t.get("known").and_then(|k| k.as_str()).map(str::to_owned));
    let mut lines = text.lines();
    let header: Value = serde_json::from_str(lines.next().unwrap_or("{}")).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    for l in lines {
        let v: Value = serde_json::from_str(l).map_err(|e| e.to_string())?;
        let arr = |k: &str| v.get(k).and_then(Value::as_array).cloned();
        rows.push(Row { t: v["t"].as_u64().unwrap_or(0) as usize, inp: arr("in").unwrap_or_default(), out: arr("out") });
    }
    Ok(Oracle { name: name.to_owned(), header, rows, known })
}

impl Oracle {
    /// The `state` member path recorded for `this` number `t`.
    pub fn state(&self, t: usize, path: &str) -> &Value {
        &self.header["this"][t]["state"][path]
    }
}

pub fn bits(v: &Value) -> u64 {
    match v {
        Value::String(s) => u64::from_str_radix(s, 16).unwrap_or(0),
        Value::Number(n) => n.as_i64().unwrap_or(0) as u64,
        _ => 0,
    }
}

pub fn f32_of(v: &Value) -> f32 {
    f32::from_bits(bits(v) as u32)
}

impl Row {
    pub fn f32(&self, i: usize) -> f32 {
        f32_of(&self.inp[i])
    }
    pub fn f64(&self, i: usize) -> f64 {
        f64::from_bits(bits(&self.inp[i]))
    }
    pub fn i64(&self, i: usize) -> i64 {
        self.inp[i].as_i64().unwrap_or(0)
    }
    pub fn vec3(&self, i: usize) -> [f32; 3] {
        [self.f32(i), self.f32(i + 1), self.f32(i + 2)]
    }
}

/// f32 distance in ulps (ordered bits); u64::MAX when one side is NaN or the widths differ.
fn ulps(ours: Out, theirs: &Value) -> u64 {
    let ord32 = |b: u32| if b & 0x8000_0000 != 0 { -((b & 0x7fff_ffff) as i64) } else { b as i64 };
    let ord64 = |b: u64| if b >> 63 != 0 { -((b & (u64::MAX >> 1)) as i128) } else { b as i128 };
    match (ours, theirs) {
        (Out::F32(a), Value::String(s)) if s.len() == 8 => {
            let b = f32::from_bits(bits(theirs) as u32);
            if a.is_nan() && b.is_nan() {
                return 0;
            }
            if a.is_nan() || b.is_nan() {
                return u64::MAX;
            }
            ord32(a.to_bits()).abs_diff(ord32(b.to_bits()))
        }
        (Out::F64(a), Value::String(s)) if s.len() == 16 => {
            let b = f64::from_bits(bits(theirs));
            if a.is_nan() && b.is_nan() {
                return 0;
            }
            ord64(a.to_bits()).abs_diff(ord64(b.to_bits())).min(u64::MAX as u128) as u64
        }
        (Out::I(a), Value::Number(n)) => n.as_i64().map_or(u64::MAX, |b| a.abs_diff(b)),
        _ => u64::MAX,
    }
}

#[derive(Default)]
pub struct Report {
    pub name: String,
    pub rows: usize,
    pub exact: usize,
    pub mismatched: usize,
    /// The port declined the row (outside what it models).
    pub skipped: usize,
    /// Vanilla threw.
    pub errs: usize,
    pub max_ulps: u64,
    /// The first and the largest mismatches: `(row, ulps, ours, vanilla)`.
    pub worst: Vec<(usize, u64, String, String)>,
    pub inputs: Vec<String>,
    pub known: Option<String>,
}

/// Runs `port` over every row; `None` from the port skips the row.
pub fn check(name: &str, port: impl Fn(&Oracle, &Row) -> Option<Vec<Out>>) -> Result<Report, String> {
    let o = load(name)?;
    let mut r = Report { name: name.to_owned(), rows: o.rows.len(), known: o.known.clone(), ..Report::default() };
    let mut largest: Option<(usize, u64, String, String)> = None;
    for (i, row) in o.rows.iter().enumerate() {
        let Some(theirs) = &row.out else {
            r.errs += 1;
            continue;
        };
        let Some(ours) = port(&o, row) else {
            r.skipped += 1;
            continue;
        };
        let d = if ours.len() == theirs.len() { ours.iter().zip(theirs).map(|(a, b)| ulps(*a, b)).max().unwrap_or(0) } else { u64::MAX };
        if d == 0 {
            r.exact += 1;
            continue;
        }
        r.mismatched += 1;
        r.max_ulps = r.max_ulps.max(d);
        let entry = (i, d, show_ours(&ours), show(theirs));
        if r.worst.len() < 3 {
            r.worst.push(entry.clone());
            r.inputs.push(show(&row.inp));
        }
        if largest.as_ref().is_none_or(|l| d > l.1) {
            largest = Some(entry);
        }
    }
    if let Some(l) = largest.filter(|l| !r.worst.iter().any(|w| w.0 == l.0)) {
        r.inputs.push(show(&o.rows[l.0].inp));
        r.worst.push(l);
    }
    Ok(r)
}

fn show(v: &[Value]) -> String {
    v.iter()
        .map(|x| match x {
            Value::String(s) if s.len() == 8 => format!("{:?}({s})", f32_of(x)),
            Value::String(s) if s.len() == 16 => format!("{:?}({s})", f64::from_bits(bits(x))),
            _ => x.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn show_ours(v: &[Out]) -> String {
    v.iter()
        .map(|x| match *x {
            Out::F32(f) => format!("{f:?}({:08x})", f.to_bits()),
            Out::F64(f) => format!("{f:?}({:016x})", f.to_bits()),
            Out::I(i) => i.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Report {
    /// Panics on a mismatch unless the oracle's toml declares it `known`.
    pub fn assert(&self) {
        println!("{self}");
        assert!(self.rows > 0 && self.exact + self.mismatched > 0, "{}: no rows checked", self.name);
        assert!(self.mismatched == 0 || self.known.is_some(), "{}: {} mismatches", self.name, self.mismatched);
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "oracle {:<28} rows {:>6}  exact {:>6}  mismatched {:>5}  skipped {:>5}  errs {:>4}", self.name, self.rows, self.exact, self.mismatched, self.skipped, self.errs)?;
        if self.mismatched > 0 {
            write!(f, "  max {} ulps", if self.max_ulps == u64::MAX { "∞".into() } else { self.max_ulps.to_string() })?;
        }
        if let Some(k) = &self.known {
            write!(f, "  [known: {k}]")?;
        }
        for ((row, d, ours, theirs), inp) in self.worst.iter().zip(&self.inputs) {
            write!(f, "\n  row {row} ({d} ulps) in [{inp}]\n    ours    {ours}\n    vanilla {theirs}")?;
        }
        Ok(())
    }
}
