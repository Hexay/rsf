//! Source the gate's replay build leaves out: a `#[cfg(feature = "x")] mod m;` in a crate it links whose
//! feature `x` that build (tools/fixgate.sh's `-p replay -p botfarm -p porttags`) doesn't enable.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;

/// `(module path prefix, feature)` per gated-off module: `crates/x/src/m.rs` and `crates/x/src/m/` share
/// the prefix `crates/x/src/m`.
pub fn off_modules(closure: &[String]) -> Result<Vec<(String, String)>, String> {
    let on = enabled()?;
    let mut out = Vec::new();
    for dir in closure {
        let src = Path::new(dir).join("src");
        if !src.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        crate::lint::rs_files(&src, &mut files)?;
        let feats = on.get(dir.trim_end_matches('/')).cloned().unwrap_or_default();
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            for (name, feat) in gated_mods(&text) {
                if !feats.contains(&feat) {
                    out.push((module_prefix(&f.to_string_lossy(), &name), feat));
                }
            }
        }
    }
    Ok(out)
}

/// `(mod name, feature)` for each `#[cfg(feature = "…")]` directly on an out-of-line `mod name;` (other
/// attributes may sit between; a `#[path]` one leaves the module unmapped, so it isn't listed).
fn gated_mods(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut feat: Option<String> = None;
    let mut path_attr = false;
    for line in text.lines().map(str::trim) {
        if let Some(f) = line.strip_prefix("#[cfg(feature = \"").and_then(|r| r.strip_suffix("\")]")) {
            feat = Some(f.to_owned());
        } else if line.starts_with("#[") {
            path_attr |= line.starts_with("#[path");
        } else {
            let decl = line.strip_prefix("pub ").or(line.strip_prefix("pub(crate) ")).unwrap_or(line);
            if let (Some(f), Some(name)) = (feat.take(), decl.strip_prefix("mod ").and_then(|r| r.strip_suffix(';'))) {
                if !path_attr {
                    out.push((name.trim().to_owned(), f));
                }
            }
            path_attr = false;
        }
    }
    out
}

fn module_prefix(file: &str, name: &str) -> String {
    let p = Path::new(file);
    let dir = p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    match p.file_stem().and_then(|s| s.to_str()).unwrap_or_default() {
        "lib" | "main" | "mod" => format!("{dir}/{name}"),
        stem => format!("{dir}/{stem}/{name}"),
    }
}

/// Repo-relative crate dir → the features the gate's replay build enables on it.
fn enabled() -> Result<HashMap<String, HashSet<String>>, String> {
    let out = Command::new("cargo")
        .args(["tree", "-p", "replay", "-p", "botfarm", "-p", "porttags", "-e", "features", "--offline"])
        .args(["--prefix", "none", "-f", "{p}|{f}"])
        .output()
        .map_err(|e| format!("cargo tree: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo tree: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let root = std::env::current_dir().map_err(|e| e.to_string())?.to_string_lossy().into_owned() + "/";
    let mut m: HashMap<String, HashSet<String>> = HashMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((pkg, feats)) = line.split_once('|') else { continue };
        let Some(dir) = pkg.rsplit_once(" (").and_then(|(_, d)| d.strip_suffix(')')).and_then(|d| d.strip_prefix(&root)) else {
            continue;
        };
        m.entry(dir.to_owned()).or_default().extend(feats.split(',').filter(|f| !f.is_empty()).map(str::to_owned));
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gated_mod_decls() {
        let t = "#[cfg(feature = \"emit\")]\npub mod emit;\n#[cfg(feature = \"x\")]\n#[allow(dead_code)]\nmod y;\n\
                 #[cfg(feature = \"p\")]\n#[path = \"q.rs\"]\nmod p;\n#[cfg(feature = \"i\")]\nmod inl {}\nmod plain;\n";
        assert_eq!(gated_mods(t), vec![("emit".into(), "emit".into()), ("y".into(), "x".into())]);
        assert_eq!(module_prefix("crates/a/src/lib.rs", "emit"), "crates/a/src/emit");
        assert_eq!(module_prefix("crates/a/src/conn/auth/mod.rs", "steam"), "crates/a/src/conn/auth/steam");
        assert_eq!(module_prefix("crates/a/src/item_physics.rs", "physx"), "crates/a/src/item_physics/physx");
    }
}
