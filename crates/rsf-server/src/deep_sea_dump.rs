//! tools/tap ScenarioDeepSea's `rsf.dumpev` lines (after `[rsf-tap] ev `), while the deep sea is
//! open or busy: the manager, the content roots, then the spawners' group spawns.

use bevy_ecs::prelude::*;

use crate::base::flags::{BUSY, OPEN};
use crate::deep_sea_open::{Content, GHOST_SHIPS, ISLANDS, OpenInfo};
use crate::deployable::ctx;

fn bits(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

fn alive(world: &World, e: Entity) -> bool {
    world.get_entity(e).is_ok() && world.get::<crate::entity::Networkable>(e).is_some()
}

pub fn dump_lines(world: &mut World) -> Vec<String> {
    let Some(e) = crate::deep_sea::instance(world).filter(|&e| ctx::has(world, e, OPEN) || ctx::has(world, e, BUSY)) else { return Vec::new() };
    let f = |id| crate::deep_sea::var(world, e, id).map_or(0.0, f32::from_le_bytes);
    let (wipe, next) = (f(0), f(1));
    let info = world.get::<OpenInfo>(e).copied().unwrap_or_default();
    let flags = ctx::flags(world, e);
    let entrance = crate::deep_sea::entrance_direction(world, e);
    let mut out = vec![format!("{} DeepSeaManager {flags} {} {} {entrance} {} {}", ctx::net_id(world, e), bits(wipe), bits(next), info.exit, info.placed)];
    let content = world.get_resource::<Content>().map(|c| c.0.clone()).unwrap_or_default();
    for r in content.concat().into_iter().filter(|&r| alive(world, r)) {
        let Some(n) = world.get::<crate::entity::Networkable>(r) else { continue };
        let ty = world.resource::<crate::truth::Prefabs>().get(n.prefab_id).map_or("?", |i| i.type_name.as_str());
        let (p, q) = (crate::entity::bounds::position(world, r).unwrap_or_default(), crate::entity::bounds::rotation_of(world, r));
        let pose = [p.x, p.y, p.z, q.x, q.y, q.z, q.w].map(bits).join(" ");
        out.push(format!("{} {ty} {} {pose}", n.id.0, n.prefab_id));
    }
    let spawners: Vec<Entity> = content[ISLANDS].iter().chain(&content[GHOST_SHIPS]).copied().filter(|&s| alive(world, s)).collect();
    out.extend(crate::deep_sea_spawners::dump_lines(world, &spawners));
    out
}
