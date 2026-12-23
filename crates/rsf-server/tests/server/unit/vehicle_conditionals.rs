use std::collections::HashMap;

use serde_json::Value;

use rsf_server::vehicle::conditionals::data::ModuleData;
use rsf_server::vehicle::conditionals::{Placed, conditional_active};

fn truth() -> Option<Value> {
    let p = std::env::var("RSF_VEHICLEMODULES_JSON").unwrap_or_else(|_| "../../out/truth/26139947/vehiclemodules.json".into());
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Every conditional collider's module-space centre is one baked part's (`disabled`'s match).
#[test]
#[ignore = "needs truth vehiclemodules.json (RSF_VEHICLEMODULES_JSON) and the colliders bake"]
fn conditional_colliders_match_parts() {
    use rsf_physics::library::{ColliderLibrary, Trs, read_stringpool};
    let j = truth().expect("vehiclemodules.json");
    let lib = ColliderLibrary::load(format!("{ROOT}/{}", crate::config::DEFAULT_COLLIDERS).as_ref()).unwrap();
    let pool = read_stringpool(&std::fs::read_to_string(format!("{ROOT}/{}/stringpool.json", crate::config::DEFAULT_TRUTH)).unwrap()).unwrap();
    let ids: HashMap<String, u32> = pool.into_iter().map(|(id, p)| (p.to_ascii_lowercase(), id)).collect();
    let data = ModuleData::from_json(&j, |p| ids.get(&p.to_ascii_lowercase()).copied());
    let local = Trs { position: rsf_physics::Vec3::ZERO, rotation: rsf_physics::Quat::IDENTITY, scale: rsf_physics::Vec3::ONE };
    let (mut n, mut missing) = (0, Vec::new());
    for (id, def) in &data.modules {
        let centres: Vec<_> = lib.prefab(*id).unwrap_or_default().iter().filter_map(|p| lib.place_part(p, &local, None)).map(|g| g.aabb().center()).collect();
        for c in def.conditionals.iter().flat_map(|c| &c.colliders) {
            n += 1;
            if !centres.iter().any(|k| (*k - *c).length_squared() < 4e-4) {
                missing.push((*id, *c, centres.len()));
            }
        }
    }
    assert!(n > 0);
    assert!(missing.is_empty(), "{} of {n} unmatched: {:?}", missing.len(), &missing[..missing.len().min(8)]);
}

/// Every spawned car's conditionals as vanilla set them (truth `cars`), from its modules'
/// sockets and health alone.
#[test]
#[ignore = "needs truth vehiclemodules.json (RSF_VEHICLEMODULES_JSON)"]
fn conditionals_match_vanilla() {
    let j = truth().expect("vehiclemodules.json");
    let mut ids: HashMap<String, u32> = HashMap::new();
    let mut id = |p: &str| {
        let n = ids.len() as u32;
        *ids.entry(p.to_owned()).or_insert(n)
    };
    let cars = j["cars"].as_array().unwrap();
    for c in cars {
        id(c["prefab"].as_str().unwrap());
    }
    for k in j["modules"].as_object().unwrap().keys() {
        id(k);
    }
    let data = ModuleData::from_json(&j, |p| ids.get(p).copied());
    let (mut checked, mut bad) = (0, Vec::new());
    for (n, c) in cars.iter().enumerate() {
        assert!(!c["lockable"].as_bool().unwrap(), "car {n} lockable");
        let sockets = &data.chassis[&ids[c["prefab"].as_str().unwrap()]];
        let mods: Vec<(Placed, f32, Vec<Option<bool>>)> = c["modules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                let prefab = ids[m["prefab"].as_str().unwrap()];
                let health = f32::from_bits(u32::from_str_radix(m["health"].as_str().unwrap(), 16).unwrap());
                let active = m["active"].as_array().unwrap().iter().map(Value::as_bool).collect();
                let first = m["socket"].as_u64().unwrap() as usize;
                (Placed { e: bevy_ecs::entity::Entity::PLACEHOLDER, prefab, first, taken: data.modules[&prefab].sockets }, health, active)
            })
            .collect();
        let placed: Vec<Placed> = mods.iter().map(|m| m.0).collect();
        let look = |p: &Placed| (p.prefab, data.modules[&p.prefab].visual_group);
        let at = |s: isize| placed.iter().find(|p| p.first as isize <= s && s < (p.first + p.taken) as isize).map(look);
        for (m, health, active) in &mods {
            for (i, (cond, want)) in data.modules[&m.prefab].conditionals.iter().zip(active).enumerate() {
                checked += 1;
                let mut adjacent = || (at(m.first as isize - 1), at((m.first + m.taken) as isize));
                let got = conditional_active(cond, *m, look(m), &mut adjacent, sockets, *health, false);
                if Some(got) != *want {
                    bad.push(format!("car {n} socket {} cond {i}: ours {got} vanilla {want:?}", m.first));
                }
            }
        }
    }
    assert!(checked > 0);
    assert!(bad.is_empty(), "{} of {checked} differ: {:?}", bad.len(), &bad[..bad.len().min(10)]);
}
