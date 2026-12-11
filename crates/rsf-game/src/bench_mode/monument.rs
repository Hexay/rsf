//! The Monument benchmark: `MonumentBenchmarkScene` in `BuildPlayer-MonumentBenchmark` — its
//! vantage points, seconds per point, the CraggyIsland terrain and the scene's TOD clock.
//! Vanilla's coroutine spawns each monument from the GameManifest at the origin; its filter isn't
//! readable (IL2CPP), so the items are every `autospawn/monument` prefab in the catalog.

use super::{BenchArgs, Bench, Point};
use crate::assets::AssetDb;
use crate::convert;
use crate::fidelity_mode::day_of_year;
use crate::fidelity_mode::sun::SunClock;
use bevy::prelude::*;
use rsf_assets::sky::tod::TodSky;
use rsf_assets::typed::{GameObject, Transform as UnityTransform};
use rsf_assets::{Resolver, SectionId, Value, behaviour, scene, terrain_meta};
use std::path::PathBuf;
use std::sync::Arc;

const SCENE: &str = "BuildPlayer-MonumentBenchmark";
const MONUMENTS: &str = "assets/bundled/prefabs/autospawn/monument/";

pub(super) fn load(db: &AssetDb, args: &BenchArgs) -> Result<(Bench, Arc<rsf_map::Map>), String> {
    let res = db.res;
    let id = res.cab(SCENE).ok_or(format!("no {SCENE} in the install"))?;
    let e = |e: std::io::Error| format!("{SCENE}: {e}");
    let found = behaviour::in_section(res, id, &["MonumentBenchmarkScene", "TOD_Sky"]).map_err(e)?;
    let of = |name: &str| found.iter().find(|b| b.script.ends_with(name));
    let bench = of("MonumentBenchmarkScene").ok_or("no MonumentBenchmarkScene")?;
    let v = behaviour::fields(res, bench.at).map_err(e)?;
    let secs = v
        .get("MaxNumberOfSeconds")
        .and_then(Value::as_f64)
        .ok_or("MonumentBenchmarkScene has no MaxNumberOfSeconds")? as f32;
    let points = v
        .get("vantagePoints")
        .and_then(Value::as_array)
        .ok_or("MonumentBenchmarkScene has no vantagePoints")?
        .iter()
        .map(|p| vantage(res, id, p))
        .collect::<Result<Vec<_>, _>>()?;
    let (year, month, day, hours) = match of("TOD_Sky") {
        Some(b) => TodSky::read(&behaviour::fields(res, b.at).map_err(e)?).date,
        None => return Err(format!("{SCENE} has no TOD_Sky")),
    };
    let terrain = terrain_meta::load(res, id).map_err(e)?;
    info!(
        "bench: {SCENE} terrain {:?} {}m, {} points, {secs}s each",
        terrain.data_name,
        terrain.size[0],
        points.len()
    );
    let map = rsf_map::Map::from_layers(terrain.size[0] as u32, terrain.layers); // as-ok: client tooling
    let only = args.only.as_deref().unwrap_or("");
    let items = db
        .catalog
        .entries
        .iter()
        .map(|(p, _)| p)
        .filter(|p| p.starts_with(MONUMENTS) && p.ends_with(".prefab") && p.contains(only))
        .cloned()
        .collect();
    Ok((
        Bench {
            scene: "monument".into(),
            items,
            points,
            secs,
            clock: SunClock {
                hours,
                day_of_year: day_of_year([year.max(1) as u32, month, day]),
            },
            out: PathBuf::new(),
        },
        Arc::new(map),
    ))
}

/// A vantage point Transform: its GameObject's name and its world pose as a Bevy camera.
fn vantage(res: &Resolver<'_>, id: SectionId, p: &Value<'_>) -> Result<Point, String> {
    let at = p
        .as_asset_ref()
        .and_then(|r| res.resolve(id, r).ok().flatten())
        .ok_or("unresolved vantage point")?;
    let pose = scene::world_pose(res, at).map_err(|e| e.to_string())?;
    let t: UnityTransform = res.typed(at).map_err(|e| e.to_string())?;
    let name = res
        .resolve(at.section, t.game_object)
        .ok()
        .flatten()
        .and_then(|g| res.typed::<GameObject>(g).ok())
        .map_or_else(String::new, |g| g.name.into_owned());
    Ok(Point {
        name,
        camera: Transform::from_translation(Vec3::from_array(convert::position(pose.position)))
            .with_rotation(convert::rotation(pose.rotation)),
    })
}
