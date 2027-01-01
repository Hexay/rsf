//! `--npc-shooting <file>`: truth `npcshooting.json`, each catalog prefab's `NpcShootingComponent`
//! serialized fields.

use crate::npc_zones::{Res, by_root, chain, pptr, vec3};
use rsf_assets::{Library, Resolver, Value, behaviour, catalog};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::path::Path;

const SCRIPT: &str = "NpcShootingComponent";

pub fn run(dir: &Path, out: &str) -> Res<()> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let paths = by_root(&cat);
    let ids: BTreeMap<String, u32> = cat.manifest.pool.iter().map(|(id, p)| (p.to_ascii_lowercase(), *id)).collect();
    let mut rows: BTreeMap<&str, Json> = BTreeMap::new();
    for id in res.ids() {
        for b in behaviour::in_section(&res, id, &[SCRIPT])? {
            let v = behaviour::fields(&res, b.at)?;
            let go = res.resolve(id, pptr(&v, "m_GameObject")?)?.ok_or("no GameObject")?;
            let (root, _) = chain(&res, go)?;
            let names = paths.get(&(id, root)).ok_or_else(|| format!("{SCRIPT} #{}: under no catalog prefab", b.at.object.path_id))?;
            let damage = v.get("damageModifier").and_then(Value::as_f64).ok_or("no damageModifier")? as f32;
            let offset = vec3(v.get("offset"))?;
            for path in names {
                let prefab = ids.get(*path).ok_or_else(|| format!("{path}: no prefab id"))?;
                println!("{path}: prefab id {prefab}, damageModifier {damage}, offset {offset:?}");
                rows.insert(path, json!({"path": path, "prefabID": prefab, "damageModifier": damage, "offset": offset}));
            }
        }
    }
    if rows.is_empty() {
        return Err(format!("no {SCRIPT} in {}", dir.display()).into());
    }
    std::fs::write(out, serde_json::to_string_pretty(&json!({"prefabs": rows.into_values().collect::<Vec<_>>()}))?)?;
    Ok(())
}
