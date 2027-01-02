//! `--npc-zones <file>`: truth `npczones.json`, every catalog prefab's own `NpcZone`s in hierarchy order: the
//! transforms from the prefab's root down to the zone, and its bounds.

use rsf_assets::serialized::CLASS_TRANSFORM;
use rsf_assets::typed::{GameObject, Transform};
use rsf_assets::{AssetRef, Library, Located, Resolver, SectionId, Value, behaviour, catalog};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::path::Path;

pub type Res<T> = Result<T, Box<dyn Error>>;

/// One transform of a chain, its GameObject's name and its place among its siblings.
pub struct Link {
    pub sibling: usize,
    pub name: String,
    /// The GameObject's path id.
    pub object: i64,
    row: Json,
}

impl Link {
    /// Local position, rotation, scale.
    pub fn floats(&self) -> Vec<f32> {
        ["pos", "rot", "scale"].iter().flat_map(|k| self.row[k].as_array().into_iter().flatten()).filter_map(Json::as_f64).map(|f| f as f32).collect()
    }

    pub fn active(&self) -> bool {
        self.row["active"] == true
    }
}

pub fn pptr(v: &Value<'_>, field: &str) -> Res<AssetRef> {
    match v.get(field) {
        Some(Value::Pptr(f, p)) => Ok(AssetRef { file_id: *f, path_id: *p }),
        _ => Err(format!("no reference {field}").into()),
    }
}

pub fn vec3(v: Option<&Value<'_>>) -> Res<[f32; 3]> {
    let c = |k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_f64).map(|f| f as f32).ok_or_else(|| format!("no {k}"));
    Ok([c("x")?, c("y")?, c("z")?])
}

fn transform_of<'r>(res: &'r Resolver<'_>, go: Located<'r>) -> Res<Located<'r>> {
    let g: GameObject = res.typed(go)?;
    for c in &g.components {
        if let Some(c) = res.resolve(go.section, *c)?.filter(|c| c.object.class_id == CLASS_TRANSFORM) {
            return Ok(c);
        }
    }
    Err(format!("{}: no Transform", g.name).into())
}

/// The root GameObject's path id and the chain from it down to `go`.
pub fn chain<'r>(res: &'r Resolver<'_>, go: Located<'r>) -> Res<(i64, Vec<Link>)> {
    let mut out = Vec::new();
    let (mut at, mut go) = (transform_of(res, go)?, go);
    loop {
        let t: Transform = res.typed(at)?;
        let g: GameObject = res.typed(go)?;
        let row = json!({"pos": t.local_position, "rot": t.local_rotation, "scale": t.local_scale, "active": g.is_active});
        let father = if t.father.path_id == 0 { None } else { res.resolve(at.section, t.father)? };
        let Some(father) = father else {
            out.push(Link { sibling: 0, name: g.name.to_string(), object: go.object.path_id, row });
            out.reverse();
            return Ok((go.object.path_id, out));
        };
        let up: Transform = res.typed(father)?;
        let sibling = up.children.iter().position(|c| c.path_id == at.object.path_id).ok_or("not among its father's children")?;
        out.push(Link { sibling, name: g.name.to_string(), object: go.object.path_id, row });
        go = res.resolve(father.section, up.game_object)?.ok_or("no GameObject")?;
        at = father;
    }
}

/// The catalog paths of each root GameObject.
pub fn by_root<'c>(cat: &'c catalog::Catalog<'_>) -> HashMap<(SectionId, i64), Vec<&'c str>> {
    let mut paths: HashMap<_, Vec<&str>> = HashMap::new();
    for (path, at) in &cat.entries {
        paths.entry((at.section, at.object.path_id)).or_default().push(path);
    }
    paths
}

pub fn run(dir: &Path, out: &str) -> Res<()> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let paths = by_root(&cat);
    let ids: BTreeMap<String, u32> = cat.manifest.pool.iter().map(|(id, p)| (p.to_ascii_lowercase(), *id)).collect();
    let mut prefabs: BTreeMap<&str, Vec<(Vec<usize>, Json)>> = BTreeMap::new();
    let mut unnamed = 0;
    for id in res.ids() {
        for b in behaviour::in_section(&res, id, &["NpcZone"])? {
            let v = behaviour::fields(&res, b.at)?;
            let go = res.resolve(id, pptr(&v, "m_GameObject")?)?.ok_or("no GameObject")?;
            let (root, links) = chain(&res, go)?;
            let Some(names) = paths.get(&(id, root)) else {
                unnamed += 1;
                continue;
            };
            let zone = json!({
                "chain": links.iter().map(|l| &l.row).collect::<Vec<_>>(),
                "center": vec3(v.path("bounds.m_Center"))?,
                "extents": vec3(v.path("bounds.m_Extent"))?,
            });
            let order: Vec<usize> = links.iter().map(|l| l.sibling).collect();
            for n in names {
                prefabs.entry(n).or_default().push((order.clone(), zone.clone()));
            }
        }
    }
    let mut rows = Vec::new();
    for (path, mut zones) in prefabs {
        zones.sort_by(|a, b| a.0.cmp(&b.0));
        let zones: Vec<Json> = zones.into_iter().map(|z| z.1).collect();
        println!("{path}: {} zones, prefab id {:?}", zones.len(), ids.get(path));
        rows.push(json!({"path": path, "prefabID": ids.get(path), "zones": zones}));
    }
    println!("{} prefabs with zones, {unnamed} zones under no catalog prefab", rows.len());
    std::fs::write(out, serde_json::to_string_pretty(&json!({"prefabs": rows}))?)?;
    Ok(())
}
