//! `--lift <prefab> --lift-out <file>`: truth `carlift.json`, what moves a ModularCarGarage's platform: the
//! prefab's transforms down to `vehicleLift`, `vehicleLiftPos` and the occupant trigger (root first), the
//! rotation curves its Animation's clip puts on them, and the trigger's box. No runtime API reads a clip's curves.

use rsf_assets::serialized::CLASS_TRANSFORM;
use rsf_assets::typed::{GameObject, Transform};
use rsf_assets::{AssetRef, Library, Located, Resolver, SectionId, Value, behaviour, catalog};
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

const CLASS_BOX_COLLIDER: i32 = 65;
const CLASS_ANIMATION: i32 = 111;

type Res<T> = Result<T, Box<dyn Error>>;

struct Node<'a> {
    name: String,
    parent: Option<usize>,
    transform: (i64, Transform),
    go: Located<'a>,
}

/// The prefab's GameObjects, parents before children.
fn nodes<'a>(res: &'a Resolver<'a>, root: Located<'a>) -> Res<Vec<Node<'a>>> {
    let mut out: Vec<Node<'a>> = Vec::new();
    let mut stack = vec![(root, None)];
    while let Some((at, parent)) = stack.pop() {
        let go: GameObject = res.typed(at)?;
        let (id, t) = component(res, at, CLASS_TRANSFORM)?.map(|c| res.typed::<Transform>(c).map(|t| (c.object.path_id, t))).ok_or("no Transform")??;
        for k in &t.children {
            let kid: Transform = res.typed(res.resolve(at.section, *k)?.ok_or("child missing")?)?;
            stack.push((res.resolve(at.section, kid.game_object)?.ok_or("child GameObject missing")?, Some(out.len())));
        }
        out.push(Node { name: go.name.to_string(), parent, transform: (id, t), go: at });
    }
    Ok(out)
}

fn component<'a>(res: &'a Resolver<'a>, at: Located<'a>, class: i32) -> Res<Option<Located<'a>>> {
    let go: GameObject = res.typed(at)?;
    for c in &go.components {
        if let Some(c) = res.resolve(at.section, *c)?.filter(|c| c.object.class_id == class) {
            return Ok(Some(c));
        }
    }
    Ok(None)
}

fn pptr(v: &Value<'_>, field: &str) -> Res<AssetRef> {
    match v.get(field) {
        Some(Value::Pptr(f, p)) => Ok(AssetRef { file_id: *f, path_id: *p }),
        _ => Err(format!("no reference {field}").into()),
    }
}

fn f32s(v: Option<&Value<'_>>, keys: &str) -> Res<Vec<f32>> {
    keys.chars()
        .map(|k| v.and_then(|v| v.get(k.encode_utf8(&mut [0; 4]))).and_then(Value::as_f64).map(|f| f as f32).ok_or_else(|| format!("no {k}").into()))
        .collect()
}

/// A curve list's keys by path: `[time, value…, inSlope…, outSlope…]`; a weighted key is an error.
fn curves(clip: &Value<'_>, list: &str, axes: &str) -> Res<BTreeMap<String, Vec<Vec<f32>>>> {
    let mut out = BTreeMap::new();
    for c in clip.get(list).and_then(Value::as_array).ok_or("no curve list")? {
        let path = c.get("path").and_then(Value::as_str).ok_or("no path")?;
        let mut keys = Vec::new();
        for k in c.path("curve.m_Curve").and_then(Value::as_array).ok_or("no keys")? {
            if k.get("weightedMode").and_then(Value::as_f64) != Some(0.0) {
                return Err(format!("{path}: weighted key").into());
            }
            let mut row = vec![k.get("time").and_then(Value::as_f64).ok_or("no time")? as f32];
            for part in ["value", "inSlope", "outSlope"] {
                row.extend(f32s(k.get(part), axes)?);
            }
            keys.push(row);
        }
        out.insert(path.to_owned(), keys);
    }
    Ok(out)
}

fn holds(keys: Option<&Vec<Vec<f32>>>, bind: &[f32]) -> bool {
    let n = bind.len();
    keys.is_none_or(|k| k.iter().all(|r| r[1..=n] == *bind && r[n + 1..].iter().all(|&s| s == 0.0)))
}

pub fn run(dir: &Path, prefab: &str, out: &str) -> Res<()> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let root = cat.find(&prefab.to_ascii_lowercase()).ok_or_else(|| format!("no prefab {prefab}"))?;
    let section: SectionId = root.section;
    let nodes = nodes(&res, root)?;
    let garage = behaviour::on_game_object(&res, root)?.into_iter().find(|b| b.script == "ModularCarGarage").ok_or("no ModularCarGarage")?;
    let garage = behaviour::fields(&res, garage.at)?;

    let anim_ref = pptr(&garage, "vehicleLiftAnim")?;
    let host = nodes
        .iter()
        .position(|n| component(&res, n.go, CLASS_ANIMATION).ok().flatten().is_some_and(|c| c.object.path_id == anim_ref.path_id))
        .ok_or("the Animation is not in the prefab")?;
    let anim = behaviour::fields(&res, component(&res, nodes[host].go, CLASS_ANIMATION)?.ok_or("no Animation")?)?;
    let clip_at = res.resolve(section, pptr(&anim, "m_Animation")?)?.ok_or("no clip")?;
    let clip = behaviour::fields(&res, clip_at)?;
    let rot = curves(&clip, "m_RotationCurves", "xyzw")?;
    let (pos, scale) = (curves(&clip, "m_PositionCurves", "xyz")?, curves(&clip, "m_ScaleCurves", "xyz")?);

    let chain = |leaf: usize| -> Res<Json> {
        let mut up = vec![leaf];
        while let Some(p) = nodes[up[up.len() - 1]].parent {
            up.push(p);
        }
        up.pop(); // the prefab root is the entity's own transform
        up.reverse();
        let below = up.iter().position(|&i| i == host).map_or(up.len(), |i| i + 1);
        let mut links = Vec::new();
        for (k, &i) in up.iter().enumerate() {
            let path = up.get(below..=k).unwrap_or_default().iter().map(|&i| nodes[i].name.as_str()).collect::<Vec<_>>().join("/");
            let t = &nodes[i].transform.1;
            if !holds(pos.get(&path), &t.local_position) || !holds(scale.get(&path), &t.local_scale) {
                return Err(format!("{path}: the clip moves or scales it").into());
            }
            let mut link = Map::from_iter([
                ("name".to_owned(), json!(nodes[i].name)),
                ("pos".to_owned(), json!(t.local_position)),
                ("rot".to_owned(), json!(t.local_rotation)),
                ("scale".to_owned(), json!(t.local_scale)),
            ]);
            if let Some(keys) = rot.get(&path).filter(|_| !path.is_empty()) {
                link.insert("curve".to_owned(), json!(keys));
            }
            links.push(Json::Object(link));
        }
        Ok(Json::Array(links))
    };
    let by_transform = |field: &str| -> Res<usize> {
        let id = pptr(&garage, field)?.path_id;
        nodes.iter().position(|n| n.transform.0 == id).ok_or_else(|| format!("{field} is not in the prefab").into())
    };
    let trigger_id = pptr(&garage, "occupantTrigger")?.path_id;
    let trigger = nodes
        .iter()
        .position(|n| res.typed::<GameObject>(n.go).is_ok_and(|g| g.components.iter().any(|c| c.path_id == trigger_id)))
        .ok_or("occupantTrigger is not in the prefab")?;
    let zone = behaviour::fields(&res, component(&res, nodes[trigger].go, CLASS_BOX_COLLIDER)?.ok_or("no trigger box")?)?;
    let layers = behaviour::on_game_object(&res, nodes[trigger].go)?.into_iter().find(|b| b.script == "VehicleLiftOccupantTrigger").ok_or("no VehicleLiftOccupantTrigger")?;
    let layers = behaviour::fields(&res, layers.at)?;
    let ends = rot.values().chain(pos.values()).chain(scale.values()).filter_map(|k| k.last()).map(|k| k[0]);
    let truth = json!({ prefab.to_ascii_lowercase(): {
        "clip": clip.get("m_Name").and_then(Value::as_str),
        "length": ends.fold(0.0f32, f32::max),
        "move_time": garage.get("liftMoveTime").and_then(Value::as_f64).ok_or("no liftMoveTime")? as f32,
        "vehicle_lift": chain(by_transform("vehicleLift")?)?,
        "vehicle_lift_pos": chain(by_transform("vehicleLiftPos")?)?,
        "occupant_zone": {
            "chain": chain(trigger)?,
            "center": f32s(zone.get("m_Center"), "xyz")?,
            "size": f32s(zone.get("m_Size"), "xyz")?,
            "layers": layers.path("interestLayers.m_Bits").and_then(Value::as_f64).ok_or("no interestLayers")? as i64,
        },
    }});
    std::fs::write(out, serde_json::to_string_pretty(&truth)?)?;
    println!("{out}: {} joints with curves", rot.len());
    Ok(())
}
