//! Monument generators' powergrid fields per instance: truth `powergrid.json` (a bigmap scene
//! dump, `PowergridDump`) by world position. A scene instance overrides its prefab's
//! `requiredPowergridStage` (monument lighting waits for a grid stage); entities.json has only the
//! prefab's. Without the file every generator keeps its prefab's fields.

use bevy_ecs::prelude::*;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Generator {
    x: f32,
    y: f32,
    z: f32,
    pub required_powergrid_stage: i32,
    pub if_powergrid_disabled: i32,
    pub electric_amount: f32,
}

#[derive(Resource, Debug, Default)]
pub struct PowergridTruth(Vec<Generator>);

#[derive(Deserialize)]
struct File {
    generators: Vec<Generator>,
}

fn load(world: &World) -> PowergridTruth {
    let Some(dir) = world.get_resource::<crate::config::ServerConfig>().map(|c| c.truth.clone()) else {
        return PowergridTruth::default();
    };
    let path = dir.join("powergrid.json");
    let parsed = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<File>(&t).ok());
    if parsed.is_none() {
        tracing::warn!("powergrid: {} missing — generators keep their prefab's stage", path.display());
    }
    PowergridTruth(parsed.map_or_else(Vec::new, |f| f.generators))
}

/// port: ElectricGenerator.Load(fromDisk) — a generator's powergrid fields: the scene instance's
/// at its position, then a save's `electricGenerator.requiredPowergridStage` over them.
#[crate::probe::hit]
pub fn seed_generator(world: &mut World, e: Entity, kind: &mut rsf_io::kind::Kind) {
    let rsf_io::kind::Kind::Generator(g) = kind else { return };
    if let Some(pos) = world.get::<crate::entity::Transform>(e).map(|t| t.position.into())
        && let Some(t) = instance(world, pos)
    {
        (g.required_powergrid_stage, g.if_powergrid_disabled, g.electric_amount) = (t.required_powergrid_stage, t.if_powergrid_disabled, t.electric_amount);
    }
    if let Some(s) = world.get::<crate::persist::load::SavedRecord>(e).and_then(|r| r.0.electric_generator.as_deref()) {
        g.required_powergrid_stage = s.required_powergrid_stage;
    }
}

/// The scene instance at `pos` (within 1 cm), when the dump has one.
pub fn instance(world: &mut World, pos: rsf_physics::Vec3) -> Option<Generator> {
    if !world.contains_resource::<PowergridTruth>() {
        let t = load(world);
        world.insert_resource(t);
    }
    let near = |g: &&Generator| (g.x - pos.x).abs() < 0.01 && (g.y - pos.y).abs() < 0.01 && (g.z - pos.z).abs() < 0.01;
    world.resource::<PowergridTruth>().0.iter().find(near).copied()
}
