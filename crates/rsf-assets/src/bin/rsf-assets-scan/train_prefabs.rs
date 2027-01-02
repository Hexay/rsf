//! `--train-prefabs <file>`: truth `trainprefabs.json`, the train tracks of each catalog prefab (`TrainTrackSpline`, with
//! the transforms from the prefab's root down), the curves they share (`shared_curves`) and the train cars' bogie
//! offsets. Floats as hex bits.

use super::biome_choice::Choices;
use super::cargo_prefabs::{hex, hex_chain, owner};
use super::npc_zones::{Link, Res, by_root, chain, vec3};
use super::shared_curves;
use rsf_assets::{Library, Resolver, Value, behaviour, catalog};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::path::Path;

const CARS: [&str; 4] = ["TrainCar", "TrainCarUnloadable", "TrainCarUnloadableLoot", "TrainEngine"];

fn int(v: &Value<'_>, k: &str) -> Res<i64> {
    Ok(v.get(k).and_then(Value::as_i64).ok_or_else(|| format!("no {k}"))?)
}

fn points(v: &Value<'_>, k: &str) -> Res<Vec<[String; 3]>> {
    let Some(Value::Array(l)) = v.get(k) else { return Err(format!("no list {k}").into()) };
    l.iter().map(|p| Ok(vec3(Some(p))?.map(hex))).collect()
}

fn track(v: &Value<'_>, links: &[Link], choices: &Choices) -> Res<Json> {
    let interval = v.get("lutInterval").and_then(Value::as_f64).ok_or("no lutInterval")?;
    let (choice, active) = choices.of(links)?;
    Ok(json!({
        "$path": links.iter().skip(1).map(|l| l.name.as_str()).collect::<Vec<_>>().join("/"),
        "chain": hex_chain(links),
        "active": active,
        "choice": choice,
        "dataIndex": int(v, "dataIndex")?,
        "isStation": int(v, "isStation")? != 0,
        "aboveGroundSpawn": int(v, "aboveGroundSpawn")? != 0,
        "hierarchy": int(v, "hierarchy")?,
        "lutInterval": hex(interval as f32),
        "points": points(v, "points")?,
        "tangents": points(v, "tangents")?,
    }))
}

pub fn run(dir: &Path, out: &str) -> Res<()> {
    let curves = shared_curves::read(dir)?;
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let roots = by_root(&cat);
    let mut tracks: BTreeMap<&str, Vec<Json>> = BTreeMap::new();
    let mut cars: BTreeMap<&str, Json> = BTreeMap::new();
    for id in res.ids() {
        let choices = Choices::read(&res, id)?;
        for b in behaviour::in_section(&res, id, &["TrainTrackSpline"])? {
            let (root, links) = chain(&res, owner(&res, b.at)?)?;
            for name in roots.get(&(id, root)).into_iter().flatten() {
                let row = track(&behaviour::fields(&res, b.at)?, &links, &choices).map_err(|e| format!("{name}: {e}"))?;
                tracks.entry(name).or_default().push(row);
            }
        }
        for b in behaviour::in_section(&res, id, &CARS)? {
            let (root, _) = chain(&res, owner(&res, b.at)?)?;
            let v = behaviour::fields(&res, b.at)?;
            let bogie = |k: &str| Res::Ok(vec3(v.get(k))?.map(hex));
            let (front, rear) = (bogie("frontBogieLocalOffset")?, bogie("rearBogieLocalOffset")?);
            for name in roots.get(&(id, root)).into_iter().flatten() {
                cars.insert(name, json!({"prefab": name, "frontBogieLocalOffset": front, "rearBogieLocalOffset": rear}));
            }
        }
    }
    println!("{} shared curves, {} tracks in {} prefabs, {} train cars", curves.len(), tracks.values().map(Vec::len).sum::<usize>(), tracks.len(), cars.len());
    let cars: Vec<Json> = cars.into_values().collect();
    std::fs::write(out, serde_json::to_string(&json!({ "curves": curves, "tracks": tracks, "cars": cars }))?)?;
    Ok(())
}
