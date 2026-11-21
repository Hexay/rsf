//! `porttags pins [--base REV]`: the pins ratchet (docs/net/replay/REGRESS.md § Pins ratchet). Every
//! `rsf.pins` section the server reads (`pin_sections.rs`) has an entry in data/pins.toml naming
//! the vanilla methods it stands in for; the pinned methods are their union. A method that is
//! pinned at the working tree but not at merge-base(REV, HEAD) needs a `Pin-Add: <Type.Method>:
//! <why it can't be seeded>` trailer in merge-base..HEAD. Removals are progress and only reported.

use std::collections::{BTreeMap, BTreeSet};

use crate::diff;

pub const MAP: &str = "data/pins.toml";
const SERVER_SRC: &str = "crates/rsf-server/src";

#[derive(Debug, Default, PartialEq)]
pub struct Mapping {
    /// Section → the vanilla `Type.Method`s (globs as in data/systems.toml) it stands in for.
    pub pins: BTreeMap<String, Vec<String>>,
    /// Section → why it stands in for no vanilla method (replay plumbing).
    pub none: BTreeMap<String, String>,
}

impl Mapping {
    pub fn parse(text: &str) -> Result<Self, String> {
        let doc: toml::Table = text.parse().map_err(|e| format!("{MAP}: {e}"))?;
        let mut m = Self::default();
        for (table, v) in &doc {
            let t = v.as_table().ok_or_else(|| format!("{MAP}: `{table}` is not a table"))?;
            for (s, v) in t {
                match (table.as_str(), v) {
                    ("pins", toml::Value::Array(a)) => {
                        let ms: Option<Vec<String>> = a.iter().map(|x| x.as_str().map(str::to_owned)).collect();
                        let ms = ms.ok_or_else(|| format!("{MAP}: [pins] {s}: expected strings"))?;
                        if ms.is_empty() {
                            return Err(format!("{MAP}: [pins] {s} names no method; move it to [none] with a reason"));
                        }
                        m.pins.insert(s.clone(), ms);
                    }
                    ("none", toml::Value::String(why)) if !why.trim().is_empty() => {
                        m.none.insert(s.clone(), why.clone());
                    }
                    ("pins" | "none", _) => return Err(format!("{MAP}: [{table}] {s}: expected [\"Type.Method\", …] in [pins], a reason in [none]")),
                    _ => return Err(format!("{MAP}: unknown table [{table}]")),
                }
            }
        }
        if let Some(s) = m.pins.keys().find(|s| m.none.contains_key(*s)) {
            return Err(format!("{MAP}: section {s} is in both [pins] and [none]"));
        }
        Ok(m)
    }

    pub fn methods(&self) -> BTreeSet<&str> {
        self.pins.values().flatten().map(String::as_str).collect()
    }

    fn sections(&self) -> BTreeSet<&str> {
        self.pins.keys().chain(self.none.keys()).map(String::as_str).collect()
    }
}

/// `Pin-Add` trailer values (`Type.Method: why`) → method → why; values without a reason are dropped.
pub fn trailers(values: &str) -> BTreeMap<String, String> {
    values
        .lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(m, why)| (m.trim().to_owned(), why.trim().to_owned()))
        .filter(|(m, why)| !m.is_empty() && !why.is_empty())
        .collect()
}

#[derive(Debug, Default)]
pub struct Report {
    pub base_count: Option<usize>,
    pub count: usize,
    pub added: Vec<(String, Option<String>)>,
    pub removed: Vec<String>,
    /// Sections the server reads that data/pins.toml lacks.
    pub unmapped: Vec<String>,
    /// data/pins.toml entries the server no longer reads.
    pub stale: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.unmapped.is_empty() && self.stale.is_empty() && self.added.iter().all(|(_, why)| why.is_some())
    }
}

/// `base` = None: no mapping at the merge base yet (nothing to ratchet against).
pub fn check(base: Option<&Mapping>, head: &Mapping, code: &BTreeSet<String>, adds: &BTreeMap<String, String>) -> Report {
    let now = head.methods();
    let mut r = Report { base_count: base.map(|b| b.methods().len()), count: now.len(), ..Report::default() };
    if let Some(b) = base {
        let was = b.methods();
        r.added = now.difference(&was).map(|m| (m.to_string(), adds.get(*m).cloned())).collect();
        r.removed = was.difference(&now).map(ToString::to_string).collect();
    }
    let mapped = head.sections();
    r.unmapped = code.iter().filter(|s| !mapped.contains(s.as_str())).cloned().collect();
    r.stale = mapped.iter().filter(|s| !code.contains(**s)).map(ToString::to_string).collect();
    r
}

pub fn render(r: &Report, sections: usize) -> String {
    let mut o = String::new();
    let base = r.base_count.map_or("no base mapping".to_owned(), |b| format!("base {b}"));
    o += &format!("porttags pins: {} pinned methods over {sections} sections ({base}): +{} -{}\n", r.count, r.added.len(), r.removed.len());
    for (m, why) in &r.added {
        match why {
            Some(w) => o += &format!("  + {m}  (Pin-Add: {w})\n"),
            None => o += &format!("  + {m}  UNJUSTIFIED: add a commit trailer `Pin-Add: {m}: <why it can't be seeded>`\n"),
        }
    }
    for m in &r.removed {
        o += &format!("  - {m}  (unpinned: progress)\n");
    }
    for s in &r.unmapped {
        o += &format!("  section {s}: read by the server, missing from {MAP} ([pins] with its methods, or [none] with a reason)\n");
    }
    for s in &r.stale {
        o += &format!("  section {s}: in {MAP}, no longer read by the server; drop it\n");
    }
    o
}

pub fn pins(base: &str) -> Result<u8, String> {
    let mb = diff::git(&["merge-base", base, "HEAD"])?.trim().to_owned();
    let head = Mapping::parse(&diff::content(None, MAP).ok_or_else(|| format!("{MAP}: missing"))?)?;
    let was = diff::content(Some(&mb), MAP).map(|t| Mapping::parse(&t)).transpose()?;
    let read = |p: &str| diff::content(None, p);
    let code = crate::pin_sections::sections(SERVER_SRC, &read)?;
    let log = diff::git(&["log", "--format=%(trailers:key=Pin-Add,valueonly,separator=%x0A)", &format!("{mb}..HEAD")])?;
    let r = check(was.as_ref(), &head, &code, &trailers(&log));
    print!("{}", render(&r, code.len()));
    Ok(u8::from(!r.ok()))
}
