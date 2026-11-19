//! What the replay binary is built from (`cargo metadata`, all features and targets): its
//! workspace crates as repo-relative dirs, and every package name in its dependency closure.

use std::collections::{HashMap, HashSet};
use std::process::Command;

pub struct Closure {
    pub dirs: Vec<String>,
    pub packages: HashSet<String>,
}

pub fn replay_closure() -> Result<Closure, String> {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--offline"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let m: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let root = m["workspace_root"].as_str().unwrap_or_default().to_owned() + "/";
    let pkgs = m["packages"].as_array().into_iter().flatten();
    let name_of: HashMap<&str, &str> = pkgs.clone().filter_map(|p| Some((p["id"].as_str()?, p["name"].as_str()?))).collect();
    let dir_of: HashMap<&str, String> = pkgs
        .filter_map(|p| {
            let dir = p["manifest_path"].as_str()?.strip_prefix(&root)?.strip_suffix("Cargo.toml")?;
            Some((p["id"].as_str()?, dir.to_owned()))
        })
        .collect();
    let deps: HashMap<&str, Vec<&str>> = m["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["id"].as_str()?, n["deps"].as_array()?.iter().filter_map(|d| d["pkg"].as_str()).collect())))
        .collect();
    let start = dir_of.iter().find(|(_, d)| d.as_str() == "tools/replay/").map(|(id, _)| *id).ok_or("no tools/replay package")?;
    let (mut seen, mut todo) = (HashSet::from([start]), vec![start]);
    while let Some(id) = todo.pop() {
        for d in deps.get(id).into_iter().flatten() {
            if seen.insert(d) {
                todo.push(d);
            }
        }
    }
    Ok(Closure {
        dirs: seen.iter().filter_map(|id| dir_of.get(id).cloned()).collect(),
        packages: seen.iter().filter_map(|id| name_of.get(id).map(|n| (*n).to_owned())).collect(),
    })
}
