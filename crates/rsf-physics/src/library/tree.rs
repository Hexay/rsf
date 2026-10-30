//! `rsf-physics tree`: a prefab's hierarchy as the bake sees it — names, tags, activity, local
//! transforms and components (MonoBehaviours by script class) — for checking what the walk keeps.

use std::collections::HashSet;
use std::fmt::Write;
use std::io;
use std::path::PathBuf;

use rustmap_assets::object::Value;

use super::components::{CLASS_GAMEOBJECT, CLASS_MONOBEHAVIOUR, CLASS_RECT_TRANSFORM, CLASS_TRANSFORM, trs};
use super::walk::{Site, Sources};

/// Each named prefab's hierarchies (every GameObject so named), one line per GameObject.
pub fn dump_trees(bundles: &[PathBuf], cache_dir: &std::path::Path, names: &[String]) -> io::Result<String> {
    let mut sources = Sources::open(bundles, cache_dir)?;
    let wanted: HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let found = sources.index_names(&wanted);
    let mut out = String::new();
    for name in names {
        for &site in found.get(&name.to_lowercase()).map(Vec::as_slice).unwrap_or(&[]) {
            let _ = writeln!(out, "== {name} {site:?}");
            sources.dump(site, site.path_id(), 0, &mut out);
        }
    }
    Ok(out)
}

impl Sources {
    fn dump(&mut self, root: Site, id: i64, depth: usize, out: &mut String) {
        let Some((CLASS_GAMEOBJECT, go)) = self.read(root.with_path_id(id)) else {
            return;
        };
        let name = go.get("m_Name").and_then(Value::as_str).unwrap_or("?").to_owned();
        let int = |k: &str| go.get(k).and_then(Value::as_i64).unwrap_or(-1);
        let mut comps = Vec::new();
        let mut children = Vec::new();
        let mut pose = String::new();
        for e in go.get("m_Component").and_then(Value::as_array).unwrap_or(&[]) {
            let Some(Value::Pptr(0, cid)) = e.get("component") else { continue };
            let site = root.with_path_id(*cid);
            let Some((class, v)) = self.read(site) else { continue };
            match class {
                CLASS_TRANSFORM | CLASS_RECT_TRANSFORM => {
                    let t = trs(&v);
                    pose = format!(
                        "pos ({:.3},{:.3},{:.3}) rot ({:.4},{:.4},{:.4},{:.4}) scale ({:.2},{:.2},{:.2})",
                        t.position.x, t.position.y, t.position.z, t.rotation.x, t.rotation.y,
                        t.rotation.z, t.rotation.w, t.scale.x, t.scale.y, t.scale.z
                    );
                    for c in v.get("m_Children").and_then(Value::as_array).unwrap_or(&[]) {
                        let Value::Pptr(0, t) = c else { continue };
                        if let Some((_, tv)) = self.read(root.with_path_id(*t))
                            && let Some(Value::Pptr(0, g)) = tv.get("m_GameObject")
                        {
                            children.push(*g);
                        }
                    }
                }
                CLASS_MONOBEHAVIOUR => {
                    let script = v
                        .get("m_Script")
                        .and_then(Value::as_asset_ref)
                        .and_then(|r| self.locate(site, r))
                        .and_then(|s| self.read(s))
                        .and_then(|(_, s)| s.get("m_ClassName").and_then(Value::as_str).map(str::to_owned))
                        .unwrap_or_else(|| "?".into());
                    let enabled = v.get("m_Enabled").and_then(Value::as_i64).unwrap_or(1);
                    comps.push(format!("{script}#{cid}{}", if enabled == 0 { "(off)" } else { "" }));
                }
                _ => {
                    let enabled = v.get("m_Enabled").and_then(Value::as_i64).unwrap_or(1);
                    comps.push(format!("c{class}#{cid}{}", if enabled == 0 { "(off)" } else { "" }));
                }
            }
        }
        let _ = writeln!(
            out,
            "{:indent$}{name} [go {id} layer {} tag {} active {}] {pose} {}",
            "",
            int("m_Layer"),
            int("m_Tag"),
            int("m_IsActive"),
            comps.join(" "),
            indent = depth * 2
        );
        if depth < 24 {
            for c in children {
                self.dump(root, c, depth + 1, out);
            }
        }
    }
}
