//! `--cargo-prefabs <file>`: truth `cargoprefabs.json`, what the cargo ship reads of each catalog prefab: the path into
//! a harbor (`CargoNotifier.cargoPath`'s nodes) and the spheres tagged FerryAvoid, each with the transforms from the
//! prefab's root down. Floats as hex bits.

use super::npc_zones::{Link, Res, by_root, chain, pptr, vec3};
use rsf_assets::serialized::CLASS_GAMEOBJECT;
use rsf_assets::typed::GameObject;
use rsf_assets::{Library, Located, Resolver, Value, behaviour, catalog};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::path::Path;

/// 20000 + FerryAvoid's index in globalgamemanagers' TagManager (26139947).
const FERRY_AVOID: u16 = 20033;
const CLASS_BOX_COLLIDER: i32 = 65;
const CLASS_MESH_COLLIDER: i32 = 64;
const CLASS_SPHERE_COLLIDER: i32 = 135;
const CLASS_CAPSULE_COLLIDER: i32 = 136;

type Rows<'c> = BTreeMap<&'c str, Vec<Json>>;

pub fn hex(f: f32) -> String {
    format!("{:08x}", f.to_bits())
}

pub fn hex_chain(links: &[Link]) -> Vec<Vec<String>> {
    links.iter().map(|l| l.floats().into_iter().map(hex).collect()).collect()
}

pub fn owner<'r>(res: &'r Resolver<'_>, at: Located<'r>) -> Res<Located<'r>> {
    Ok(res.resolve(at.section, pptr(&behaviour::fields(res, at)?, "m_GameObject")?)?.ok_or("no GameObject")?)
}

/// `CargoNotifier.cargoPath.nodes`, in list order.
fn nodes<'r>(res: &'r Resolver<'_>, notifier: Located<'r>) -> Res<Json> {
    let path = res.resolve(notifier.section, pptr(&behaviour::fields(res, notifier)?, "cargoPath")?)?.ok_or("no cargoPath")?;
    let fields = behaviour::fields(res, path)?;
    let Some(Value::Array(list)) = fields.get("nodes") else { return Err("no nodes".into()) };
    let mut out = Vec::new();
    for n in list {
        let node = res.resolve(path.section, n.as_asset_ref().ok_or("a node is no reference")?)?.ok_or("a node leads nowhere")?;
        let speed = behaviour::fields(res, node)?.get("maxVelocityOnApproach").and_then(Value::as_f64).ok_or("no maxVelocityOnApproach")?;
        let (_, links) = chain(res, owner(res, node)?)?;
        out.push(json!({"chain": hex_chain(&links), "maxVelocityOnApproach": hex(speed as f32)}));
    }
    Ok(json!({ "nodes": out }))
}

/// A tagged object's colliders; spheres are the only ones the server reads.
fn spheres<'r>(res: &'r Resolver<'_>, go: Located<'r>, g: &GameObject<'_>, links: &[Link]) -> Res<Vec<Json>> {
    let mut out = Vec::new();
    for c in &g.components {
        let Some(c) = res.resolve(go.section, *c)? else { continue };
        match c.object.class_id {
            CLASS_SPHERE_COLLIDER => {}
            CLASS_BOX_COLLIDER | CLASS_MESH_COLLIDER | CLASS_CAPSULE_COLLIDER => return Err(format!("{}: a FerryAvoid collider of class {}", g.name, c.object.class_id).into()),
            _ => continue,
        }
        let v = behaviour::fields(res, c)?;
        let on = |k: &str| v.get(k).and_then(Value::as_i64).map(|b| b != 0).ok_or_else(|| format!("no {k}"));
        out.push(json!({
            "chain": hex_chain(links),
            "type": "SphereCollider",
            "isTrigger": on("m_IsTrigger")?,
            // prefab roots ship inactive; placing one switches it on
            "enabled": on("m_Enabled")? && links.iter().skip(1).all(Link::active),
            "center": vec3(v.get("m_Center"))?.map(hex),
            "radius": hex(v.get("m_Radius").and_then(Value::as_f64).ok_or("no m_Radius")? as f32),
        }));
    }
    Ok(out)
}

pub fn run(dir: &Path, out: &str) -> Res<()> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let roots = by_root(&cat);
    let (mut harbors, mut avoid): (Rows<'_>, Rows<'_>) = Default::default();
    for id in res.ids() {
        for b in behaviour::in_section(&res, id, &["CargoNotifier"])? {
            let (root, _) = chain(&res, owner(&res, b.at)?)?;
            for name in roots.get(&(id, root)).into_iter().flatten() {
                harbors.entry(name).or_default().push(nodes(&res, b.at)?);
            }
        }
        for object in res.section(id)?.sf.objects.iter().filter(|o| o.class_id == CLASS_GAMEOBJECT) {
            let go = Located { section: id, object };
            let g: GameObject = res.typed(go)?;
            if g.tag != FERRY_AVOID {
                continue;
            }
            let (root, links) = chain(&res, go)?;
            for name in roots.get(&(id, root)).into_iter().flatten() {
                avoid.entry(name).or_default().extend(spheres(&res, go, &g, &links)?);
            }
        }
    }
    for (what, rows) in [("harbor paths", &harbors), ("FerryAvoid spheres", &avoid)] {
        rows.iter().for_each(|(name, r)| println!("{name}: {} {what}", r.len()));
    }
    std::fs::write(out, serde_json::to_string_pretty(&json!({ "harbors": harbors, "ferryAvoid": avoid }))?)?;
    Ok(())
}
