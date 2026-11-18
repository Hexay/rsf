//! `callees = N` / `callers = N` on a `[[probe]]` (docs/net/PROBES.md § Call chains): the fn's
//! callees or callers to depth N from `rsre xref`, each a probe of its own, written once per
//! config text under `<root>/probes-expanded/`. Botfarm and repro expand `--probes` themselves;
//! `botfarm probes-expand IN [--out OUT]` does it for ours alone.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use toml::{Table, Value};

const DEFAULT_CAP: i64 = 40;

/// `path` itself when no probe asks for an expansion, else the expanded copy (cached by text).
pub fn auto(path: &Path, rsre: &Path, build: u32, root: &Path) -> Result<PathBuf, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: Table = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if !probes(&doc).any(|p| p.contains_key("callees") || p.contains_key("callers")) {
        return Ok(path.to_path_buf());
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("probes");
    let out = root.join("probes-expanded").join(format!("{stem}-{:016x}.toml", fnv(&text)));
    if out.exists() {
        return Ok(out);
    }
    let (doc, added) = expand(doc, |dir, f| xref(rsre, build, dir, f))?;
    write(&out, &doc)?;
    eprintln!("botfarm: {} → {}: {added} probes added", path.display(), out.display());
    Ok(out)
}

/// The subcommand: `IN [--out OUT] [--rsre EXE]`.
pub fn main(args: &[String], rsre: &Path, build: u32) -> Result<PathBuf, String> {
    let input = args.first().ok_or("probes-expand IN [--out OUT] [--rsre EXE]")?;
    let flag = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1));
    let out = flag("--out");
    let rsre = flag("--rsre").map_or(rsre, Path::new);
    let text = std::fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
    let doc: Table = toml::from_str(&text).map_err(|e| format!("{input}: {e}"))?;
    let (doc, added) = expand(doc, |dir, f| xref(rsre, build, dir, f))?;
    let out = out.map_or_else(|| Path::new(input).with_extension("expanded.toml"), PathBuf::from);
    write(&out, &doc)?;
    eprintln!("{added} probes added");
    Ok(out)
}

fn write(out: &Path, doc: &Table) -> Result<(), String> {
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(out, text(doc)).map_err(|e| format!("{}: {e}", out.display()))
}

/// `[[probe]]` tables with inline values only: the tap's parser has no `[probe.when]` headers.
fn text(doc: &Table) -> String {
    let mut s = String::new();
    for p in probes(doc) {
        s.push_str("[[probe]]\n");
        for (k, v) in p {
            s.push_str(&format!("{k} = {v}\n"));
        }
        s.push('\n');
    }
    s
}

fn probes(doc: &Table) -> impl Iterator<Item = &Table> {
    doc.get("probe").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_table)
}

/// Replaces each `callees`/`callers` key by probes of the fns `xref(dir, fn)` names, breadth
/// first, each [`child`] of the probe that asked.
pub fn expand(mut doc: Table, xref: impl Fn(&str, &str) -> Result<Vec<String>, String>) -> Result<(Table, usize), String> {
    let Some(Value::Array(list)) = doc.remove("probe") else { return Ok((doc, 0)) };
    let mut have: HashSet<String> = list.iter().filter_map(|p| p.get("fn")?.as_str().map(str::to_owned)).collect();
    let mut memo: HashMap<(String, String), Vec<String>> = HashMap::new();
    let (mut out, mut added) = (Vec::with_capacity(list.len()), Vec::new());
    for mut p in list {
        let Some(t) = p.as_table_mut() else { continue };
        for dir in ["callees", "callers"] {
            let Some(n) = t.remove(dir) else { continue };
            let n = n.as_integer().filter(|n| *n >= 0).ok_or_else(|| format!("{dir} must be a count"))?;
            let mut frontier = vec![t.get("fn").and_then(Value::as_str).ok_or("a [[probe]] without fn")?.to_owned()];
            for _ in 0..n {
                let mut next = Vec::new();
                for f in frontier {
                    let key = (dir.to_owned(), f.clone());
                    if !memo.contains_key(&key) {
                        memo.insert(key.clone(), xref(dir, &f)?);
                    }
                    for g in &memo[&key] {
                        if have.insert(g.clone()) {
                            added.push(Value::Table(child(t, g, dir == "callees")));
                            next.push(g.clone());
                        }
                    }
                }
                frontier = next;
            }
        }
        out.push(p);
    }
    let n = added.len();
    out.extend(added);
    doc.insert("probe".into(), Value::Array(out));
    Ok((doc, n))
}

/// A chain fn of `root`: a callee records only `within` it (a helper has no `ent`/`user` to
/// filter on); a caller, wherever it runs.
fn child(root: &Table, f: &str, callee: bool) -> Table {
    let mut c = Table::new();
    c.insert("fn".into(), f.into());
    c.insert("ret".into(), true.into());
    c.insert("cap".into(), root.get("cap").cloned().unwrap_or(Value::Integer(DEFAULT_CAP)));
    if let Some(s) = root.get("stack") {
        c.insert("stack".into(), s.clone());
    }
    if let Some(r) = root.get("fn").filter(|_| callee) {
        c.insert("within".into(), r.clone());
    }
    if let Some(Value::Table(w)) = root.get("when") {
        let w: Table = w.iter().filter(|(k, _)| matches!(k.as_str(), "frames" | "t")).map(|(k, v)| (k.clone(), v.clone())).collect();
        if !w.is_empty() {
            c.insert("when".into(), Value::Table(w));
        }
    }
    c
}

/// `rsre xref <build> callees|callers Type::Method --json` → the other end of each row as
/// probes name it, minus what a probe can't patch or shouldn't (engine, accessors, ctors).
fn xref(rsre: &Path, build: u32, dir: &str, f: &str) -> Result<Vec<String>, String> {
    let (ty, m) = f.rsplit_once('.').ok_or_else(|| format!("{f}: not Type.Method"))?;
    let o = Command::new(rsre)
        .env("DOTNET_ROLL_FORWARD", "Major")
        .args(["xref", &build.to_string(), dir, &format!("{}::{m}", ty.replace('+', "/")), "--json"])
        .output()
        .map_err(|e| format!("{}: {e}", rsre.display()))?;
    let rows: Vec<HashMap<String, serde_json::Value>> =
        serde_json::from_slice(&o.stdout).map_err(|e| format!("rsre xref {dir} {f}: {e}: {}", String::from_utf8_lossy(&o.stderr)))?;
    let end = if dir == "callees" { "To" } else { "From" };
    let mut names: Vec<String> = rows.iter().filter_map(|r| probe_name(r.get(end)?.as_str()?)).collect();
    names.dedup();
    Ok(names)
}

/// `Ns.Outer/Inner::Method(params)` → `Ns.Outer+Inner.Method`; `None` for what to skip.
pub fn probe_name(key: &str) -> Option<String> {
    let sig = key.split_once('(').map_or(key, |(s, _)| s);
    let (ty, m) = sig.rsplit_once("::")?;
    let skip_m = ["get_", "set_", "op_", "add_", "remove_", "."].iter().any(|p| m.starts_with(p)) || m.contains('<');
    let skip_ty = ["UnityEngine.", "System.", "Unity.", "Facepunch."].iter().any(|p| ty.starts_with(p)) || ty.contains('<') || ty.contains('`');
    (!skip_m && !skip_ty).then(|| format!("{}.{m}", ty.replace('/', "+")))
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn names_from_rsre_keys() {
        assert_eq!(probe_name("BasePlayer::Heal(System.Single)").as_deref(), Some("BasePlayer.Heal"));
        assert_eq!(probe_name("Rust.Ai.Gen2.FSM/State::Tick()").as_deref(), Some("Rust.Ai.Gen2.FSM+State.Tick"));
        assert_eq!(probe_name("BaseCombatEntity::get_health()"), None);
        assert_eq!(probe_name("UnityEngine.Vector3::MoveTowards(UnityEngine.Vector3)"), None);
        assert_eq!(probe_name("X::.ctor()"), None);
    }

    #[test]
    fn expands_breadth_first_once() {
        let doc: Table = toml::from_str(
            r#"[[probe]]
fn = "A.f"
callees = 2
stack = 3
when = { ent = [7], frames = "1-9", args = { x = 1 } }
[[probe]]
fn = "C.h"
"#,
        )
        .unwrap();
        let calls = std::cell::Cell::new(0);
        let (doc, n) = expand(doc, |dir, f| {
            assert_eq!(dir, "callees");
            calls.set(calls.get() + 1);
            Ok(match f {
                "A.f" => vec!["B.g".into(), "C.h".into()],
                "B.g" => vec!["A.f".into(), "D.i".into()],
                _ => vec![],
            })
        })
        .unwrap();
        assert_eq!((n, calls.get()), (2, 2));
        let ps: Vec<&Table> = probes(&doc).collect();
        assert!(!ps[0].contains_key("callees"));
        let fns: Vec<&str> = ps.iter().map(|p| p["fn"].as_str().unwrap()).collect();
        assert_eq!(fns, ["A.f", "C.h", "B.g", "D.i"]);
        assert_eq!(ps[2]["cap"].as_integer(), Some(DEFAULT_CAP));
        assert_eq!(ps[3]["stack"].as_integer(), Some(3));
        assert_eq!(ps[3]["within"].as_str(), Some("A.f"), "a grandchild is within the root");
        let w = ps[3]["when"].as_table().unwrap();
        assert_eq!(w.keys().collect::<Vec<_>>(), ["frames"]);
        let t = text(&doc);
        assert!(t.contains("when = { frames = \"1-9\" }") && !t.contains("[probe."), "{t}");
        assert_eq!(probes(&toml::from_str(&t).unwrap()).count(), 4);
    }
}
