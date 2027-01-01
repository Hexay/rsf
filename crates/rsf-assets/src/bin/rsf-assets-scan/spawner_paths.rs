//! `--spawner-paths <file>`: truth `spawnerpaths.json`, which `AIMovePointPath` each catalog prefab's `NPCSpawner.Path`
//! refers to (mapscene.json has the target's own name only). Both as GameObject names below the prefab's root; spawners
//! sharing a place are listed in hierarchy order, null for one without a path.

use super::npc_zones::{Link, Res, by_root, chain, pptr};
use rsf_assets::{Library, Located, Resolver, behaviour, catalog};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

/// Spawners by their sibling indices from the root down.
type Spawners = BTreeMap<Vec<usize>, (String, Option<String>)>;

fn below(links: &[Link]) -> String {
    links.iter().skip(1).map(|l| l.name.as_str()).collect::<Vec<_>>().join("/")
}

/// A component's prefab root and the chain down to it.
fn place<'r>(res: &'r Resolver<'_>, at: Located<'r>) -> Res<(i64, Vec<Link>)> {
    let owner = pptr(&behaviour::fields(res, at)?, "m_GameObject")?;
    chain(res, res.resolve(at.section, owner)?.ok_or("no GameObject")?)
}

pub fn run(dir: &Path, out: &str) -> Res<()> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let roots = by_root(&cat);
    let mut prefabs: BTreeMap<&str, Spawners> = BTreeMap::new();
    for id in res.ids() {
        for b in behaviour::in_section(&res, id, &["NPCSpawner"])? {
            let (root, links) = place(&res, b.at)?;
            let Some(names) = roots.get(&(id, root)) else { continue };
            let to = pptr(&behaviour::fields(&res, b.at)?, "Path")?;
            let path = if to.path_id == 0 {
                None
            } else {
                let target = res.resolve(id, to)?.ok_or("Path leads nowhere")?;
                let (target_root, target_links) = place(&res, target)?;
                if (target.section, target_root) != (id, root) {
                    return Err(format!("{}: its Path is in another prefab", below(&links)).into());
                }
                Some(below(&target_links))
            };
            let order: Vec<usize> = links.iter().map(|l| l.sibling).collect();
            for n in names {
                prefabs.entry(n).or_default().insert(order.clone(), (below(&links), path.clone()));
            }
        }
    }
    prefabs.retain(|_, s| s.values().any(|(_, path)| path.is_some()));
    let mut rows = BTreeMap::new();
    for (prefab, spawners) in prefabs {
        println!("{prefab}: {} spawners", spawners.len());
        let mut places: BTreeMap<String, Vec<Option<String>>> = BTreeMap::new();
        for (spawner, path) in spawners.into_values() {
            places.entry(spawner).or_default().push(path);
        }
        rows.insert(prefab, places);
    }
    std::fs::write(out, serde_json::to_string_pretty(&json!({ "prefabs": rows }))?)?;
    Ok(())
}
