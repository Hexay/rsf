//! `TriggerLadder` on monuments (monumenttriggers.json, placed by the map's prefab records): each
//! physics step's enter/leave against the players, as `vehicle::hurt_ex` does for entity hosts. A
//! record under an entity (`$entity`) is that entity's own components.json record, so not here.
//! Membership lives on the player (`Player::ladders.monument`): no component or resource is added.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use crate::math::unity::builtins::euler3 as euler;
use rsf_physics::{QueryFilter, Vec3, Volume, v3};

use super::WorldInfo;
use crate::entity::colliders::EntityColliders;
use crate::entity::net_cached::key_cached;
use crate::entity::player::Player;
use crate::entity::player_triggers::{enter_trigger, leave_trigger};
use crate::entity::{NetId, NetIndex, Transform};
use crate::physics::Physics;
use crate::truth::Prefabs;
use crate::truth::triggers::HostFrame;

/// Beyond a ladder's bounding sphere, how far a player's origin can be and still overlap.
const PLAYER_EXTENT: f32 = 2.5;

struct Ladder {
    interest: i32,
    volumes: Vec<Volume>,
    center: Vec3,
    radius: f32,
}

#[derive(PartialEq)]
struct LaddersKey(String, usize);

fn bound(v: &Volume) -> (Vec3, f32) {
    match *v {
        Volume::Sphere { center, radius } => (center, radius),
        Volume::Capsule { a, b, radius } => ((a + b) * 0.5, (b - a).length() * 0.5 + radius),
        Volume::Box(o) => (o.center, o.half.length()),
    }
}

/// Every active monument ladder in the world, in map record then dump order.
fn ladders(world: &mut World) -> Arc<Vec<Ladder>> {
    let Some(key) = world.get_resource::<WorldInfo>().map(|w| LaddersKey(w.checksum.clone(), w.prefabs.len())) else { return Arc::default() };
    key_cached(world, key, |world| {
        let (info, prefabs) = (world.resource::<WorldInfo>(), world.resource::<Prefabs>());
        let mut out = Vec::new();
        for p in &info.prefabs {
            let Some(m) = prefabs.monument_triggers.get(p.id) else { continue };
            let frame = HostFrame {
                pos: v3(p.position.x, p.position.y, p.position.z),
                rot: euler(p.rotation.x, p.rotation.y, p.rotation.z),
                scale: v3(p.scale.x, p.scale.y, p.scale.z),
                root_scale: m.root_scale,
            };
            let own = |r: &&crate::truth::triggers::TriggerRecord| r.raw.get("$entity").is_none_or(serde_json::Value::is_null);
            for r in m.triggers.iter().filter(|r| r.active && r.ty == "TriggerLadder").filter(own) {
                let volumes = r.world_volumes(&frame);
                let Some((center, _)) = volumes.first().map(bound) else { continue };
                let radius = volumes.iter().map(|v| (bound(v).0 - center).length() + bound(v).1).fold(0.0, f32::max);
                out.push(Ladder { interest: r.interest_layers, volumes, center, radius });
            }
        }
        out
    })
}

/// The ladders each player's colliders overlap now, ascending, for the ladders near a player.
fn overlaps(world: &World, ladders: &[Ladder]) -> Vec<(Entity, usize)> {
    let q = world.try_query_filtered::<&Transform, With<Player>>();
    let players: Vec<Vec3> = q.map(|mut q| q.iter(world).map(|t| t.position.into()).collect()).unwrap_or_default();
    let phys = world.resource::<Physics>().clone();
    let index = &world.resource::<NetIndex>().0;
    let mut found = Vec::new();
    for (i, l) in ladders.iter().enumerate() {
        if !players.iter().any(|&p| (p - l.center).length() <= l.radius + PLAYER_EXTENT) {
            continue;
        }
        let mut refs = Vec::new();
        for v in &l.volumes {
            phys.world.trigger_overlap(v, &QueryFilter::mask(l.interest), &mut refs);
        }
        let owners = refs.into_iter().filter_map(|c| phys.world.describe(c).map(|(_, o)| o));
        for e in owners.filter_map(|o| index.get(&NetId(o)).copied()) {
            let player = world.get::<Player>(e).is_some() && world.get::<EntityColliders>(e).is_some();
            if player && !found.contains(&(e, i)) {
                found.push((e, i));
            }
        }
    }
    found
}

/// port: TriggerBase.OnTriggerEnter
/// port: TriggerBase.OnTriggerExit
/// For monument ladders at each physics step, after `hurt_ex::frame`. The enter-only filter is
/// `hurt_ex`'s (TriggerLadder.InterestedInObjectEnterOnly).
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let ladders = ladders(world);
    if ladders.is_empty() {
        return;
    }
    let found = overlaps(world, &ladders);
    let mut q = world.query::<(Entity, &Player)>();
    let mut players: Vec<Entity> = q.iter(world).filter(|(_, p)| !p.ladders.monument.is_empty()).map(|(e, _)| e).collect();
    for &(e, _) in &found {
        if !players.contains(&e) {
            players.push(e);
        }
    }
    for e in players {
        let now: Vec<usize> = found.iter().filter(|f| f.0 == e).map(|f| f.1).collect();
        let before = world.get::<Player>(e).map(|p| p.ladders.monument.clone()).unwrap_or_default();
        let mut kept: Vec<usize> = before.iter().copied().filter(|i| now.contains(i)).collect();
        for _ in before.iter().filter(|i| !now.contains(i)) {
            leave_trigger(world, e, true);
        }
        for &i in now.iter().filter(|i| !before.contains(i)) {
            if crate::vehicle::hurt_ex::ladder_interested_enter_only(world, e) {
                enter_trigger(world, e, true);
                kept.push(i);
            }
        }
        kept.sort_unstable();
        if let Some(mut p) = world.get_mut::<Player>(e) {
            p.ladders.monument = kept;
        }
    }
}

/// `hurt::remove_from_triggers`'s monument ladder half (that fn carries the port tag).
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    let n = world.get_mut::<Player>(player).map_or(0, |mut p| std::mem::take(&mut p.ladders.monument).len());
    for _ in 0..n {
        leave_trigger(world, player, true);
    }
}
