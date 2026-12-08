//! `replay probes-gen`: data/probes.auto.toml — the hand-written probes (data/probes.toml)
//! verbatim, then one probe per resolved `/// port:` method of the ledger (`task ledger --
//! <build>`), minus the built-in skips ([`canonical`]) and data/probes.exclude.txt.
//! docs/net/PROBES.md § Auto probes.
//!
//! ```text
//! replay probes-gen [--ledger out/ledger/26139947.json] [--hand data/probes.toml]
//!                   [--exclude data/probes.exclude.txt] [--cap 40] [--out data/probes.auto.toml]
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Ledger {
    build: String,
    tags: Vec<Tag>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Tag {
    #[serde(rename = "Where")]
    at: String,
    tag: String,
    kind: String,
    keys: Vec<String>,
}

/// Probe name → the `file:line` of each `/// port:` tag resolving to it; empty without a ledger.
pub fn locations(ledger: &str) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let Some(l) = std::fs::read_to_string(ledger).ok().and_then(|s| serde_json::from_str::<Ledger>(&s).ok()) else { return out };
    for t in l.tags.iter().filter(|t| t.kind == "method") {
        for f in t.keys.iter().filter_map(|k| canonical(k).ok()) {
            let at = out.entry(f).or_default();
            if !at.contains(&t.at) {
                at.push(t.at.clone());
            }
        }
    }
    out
}

/// `Type::Method(params)` → `Type.Method`, nested types joined by `+` as Harmony's `TypeByName`
/// reads them; or why the method is not probed.
pub fn canonical(key: &str) -> Result<String, &'static str> {
    let (ty, rest) = key.split_once("::").ok_or("malformed key")?;
    let (name, params) = rest.split_once('(').ok_or("malformed key")?;
    if ty.contains('`') || name.contains(['`', '<']) {
        return Err("generic");
    }
    if name.starts_with('.') {
        return Err("constructor");
    }
    if ["get_", "set_", "add_", "remove_", "op_"].iter().any(|p| name.starts_with(p)) {
        return Err("accessor or operator");
    }
    // Harmony boxes every argument into `__args`: a ref struct cannot be.
    if params.contains("Span`1") || params.contains('*') {
        return Err("ref-struct or pointer parameter");
    }
    Ok(format!("{}.{name}", ty.replace('/', "+")))
}

/// `*` matches any run of characters.
pub fn glob(pat: &str, s: &str) -> bool {
    let parts: Vec<&str> = pat.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if parts.len() == 1 {
        return pat == s;
    }
    if !s.starts_with(first) || !s[first.len()..].ends_with(last) || s.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    for p in &parts[1..parts.len() - 1] {
        match rest.find(p) {
            Some(i) => rest = &rest[i + p.len()..],
            None => return false,
        }
    }
    true
}

/// Patterns of an exclude file: one glob per line, `#` starts its reason.
pub fn excludes(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.split('#').next()).map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

fn hand_fns(text: &str) -> Result<BTreeSet<String>, String> {
    #[derive(Deserialize)]
    struct P {
        #[serde(rename = "fn")]
        f: String,
    }
    #[derive(Deserialize)]
    struct F {
        #[serde(default)]
        probe: Vec<P>,
    }
    let f: F = toml::from_str(text).map_err(|e| e.to_string())?;
    Ok(f.probe.into_iter().map(|p| p.f).collect())
}

pub struct PortFns {
    pub build: String,
    /// Probe name → its `/// port:` tags other than itself.
    pub fns: BTreeMap<String, BTreeSet<String>>,
    /// Method keys not probed, by reason.
    pub skipped: BTreeMap<&'static str, usize>,
}

/// Every resolved `/// port:` method of the ledger.
pub fn port_fns(ledger_path: &str) -> Result<PortFns, String> {
    let text = std::fs::read_to_string(ledger_path).map_err(|e| format!("{ledger_path}: {e}"))?;
    let ledger: Ledger = serde_json::from_str(&text).map_err(|e| format!("{ledger_path}: {e}"))?;
    let mut out = PortFns { build: ledger.build, fns: BTreeMap::new(), skipped: BTreeMap::new() };
    for t in ledger.tags.iter().filter(|t| t.kind == "method") {
        for k in &t.keys {
            match canonical(k) {
                Ok(f) => {
                    let tags = out.fns.entry(f.clone()).or_default();
                    if t.tag != f {
                        tags.insert(t.tag.clone());
                    }
                }
                Err(why) => *out.skipped.entry(why).or_default() += 1,
            }
        }
    }
    Ok(out)
}

pub fn main(args: &[(String, String)]) -> Result<(), String> {
    if let Some((_, system)) = args.iter().rev().find(|a| a.0 == "vectors") {
        return crate::probes_vectors::main(system, args);
    }
    let get = |k: &str, d: &str| args.iter().rev().find(|a| a.0 == k).map_or(d.to_owned(), |a| a.1.clone());
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let ledger_path = get("ledger", "out/ledger/26139947.json");
    let hand_path = get("hand", "data/probes.toml");
    let hand = read(&hand_path)?;
    let hand_set = hand_fns(&hand).map_err(|e| format!("{hand_path}: {e}"))?;
    let excl = excludes(&read(&get("exclude", "data/probes.exclude.txt"))?);
    let cap: u32 = get("cap", "40").parse().map_err(|_| "--cap: a count")?;
    let PortFns { build, mut fns, mut skipped } = port_fns(&ledger_path)?;
    fns.retain(|f, _| {
        let why = if hand_set.contains(f) {
            "hand-written"
        } else if excl.iter().any(|p| glob(p, f)) {
            "excluded"
        } else {
            return true;
        };
        *skipped.entry(why).or_default() += 1;
        false
    });
    let mut s = format!(
        "# Generated by `replay probes-gen` from {ledger_path} (build {build}): data/probes.toml, then every\n\
         # resolved `/// port:` method but data/probes.exclude.txt. Do not edit; docs/net/PROBES.md § Auto probes.\n\n",
    );
    s.push_str(&hand);
    _ = writeln!(s, "\n# ---- auto: {} fns\n", fns.len());
    for (f, tags) in &fns {
        _ = writeln!(s, "[[probe]]\nfn = \"{f}\"");
        if !tags.is_empty() {
            let list: Vec<String> = tags.iter().map(|t| format!("\"{t}\"")).collect();
            _ = writeln!(s, "tags = [{}]", list.join(", "));
        }
        _ = writeln!(s, "ret = true\nauto = true\ncap = {cap}\n");
    }
    let out = get("out", "data/probes.auto.toml");
    std::fs::write(&out, s).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: {} hand-written + {} auto fns; method keys skipped: {skipped:?}", hand_set.len(), fns.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_harmony_names_or_skips() {
        assert_eq!(canonical("ConVar.Admin::moderatorid(ConsoleSystem/Arg)").as_deref(), Ok("ConVar.Admin.moderatorid"));
        assert_eq!(canonical("BasePlayer/PlayerServerStates::Foo()").as_deref(), Ok("BasePlayer+PlayerServerStates.Foo"));
        assert_eq!(canonical("HitInfo::get_isHeadshot()"), Err("accessor or operator"));
        assert_eq!(canonical("A::B(System.Span`1<UnityEngine.Collider>)"), Err("ref-struct or pointer parameter"));
        assert_eq!(canonical("A`1::B()"), Err("generic"));
    }

    #[test]
    fn globs_anchor_both_ends() {
        assert!(glob("*.ServerUpdate", "BasePlayer.ServerUpdate"));
        assert!(glob("AntiHackJobs.*", "AntiHackJobs.X.Execute"));
        assert!(glob("A*B*C", "AxxBxxC"));
        assert!(!glob("A*B", "AxxBx"));
        assert!(glob("Exact.Fn", "Exact.Fn") && !glob("Exact.Fn", "Exact.Fnx"));
        assert_eq!(excludes("# head\nA.* # why\n\n B.C\n"), ["A.*", "B.C"]);
    }
}
