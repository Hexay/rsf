//! PuzzleReset's remaining leaves: Start, the player and AI-zone checks, the cached spawn groups,
//! Save ([`saved`]: `persist::disk`). The others are unwired (`puzzle_tick` keeps its own Load/ResetTick path).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::PuzzleReset as ProtoPuzzle;

use super::puzzle_tick::Cfg;
use crate::math::Vec3;

fn v3a(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// port: PuzzleReset.Start — `ResetTimer` unless `timeBetweenResets` is infinite.
#[crate::probe::hit]
pub fn start(world: &mut World, sender: Entity, cfg: &Cfg) {
    if cfg.time_between != f32::INFINITY {
        super::puzzle::reset_timer(world, sender);
    }
}

/// port: PuzzleReset.OnDisable — `AllResets.Remove(this)`.
#[crate::probe::hit]
pub fn on_disable(all_resets: &mut Vec<Entity>, sender: Entity) {
    if let Some(i) = all_resets.iter().position(|&e| e == sender) {
        all_resets.remove(i);
    }
}

/// port: PuzzleReset.PlayersWithinDistance
#[crate::probe::hit]
pub fn players_within_distance(world: &mut World, cfg: &Cfg, include_sleepers: bool) -> bool {
    // TODO(exact): a null playerDetectionOrigin throws in vanilla; ours falls back to the reset's position
    let origin = cfg.origin.unwrap_or(cfg.position);
    super::puzzle_tick::any_players_within(world, origin, cfg.radius, cfg.min_height, cfg.ignore_above_ground, include_sleepers)
}

/// port: PuzzleReset.GetAIZone — `zone` is the cached zone (an index into the AI zones).
#[crate::probe::hit]
pub fn get_ai_zone(world: &World, zone: &mut Option<usize>, position: Vec3) -> Option<usize> {
    let ai = world.get_resource::<crate::npc::brain::NpcAi>()?;
    let zones = &ai.data.zones;
    let p = v3a(position);
    match *zone {
        Some(z) if zones.get(z).is_some_and(|x| x.contains(p)) => {}
        _ => *zone = crate::npc::brain::zone_for_point(zones, p),
    }
    *zone
}

/// port: PuzzleReset.AIZSleeping
#[crate::probe::hit]
pub fn aiz_sleeping(world: &World, zone: &mut Option<usize>, position: Vec3) -> bool {
    match get_ai_zone(world, zone, position) {
        None => false,
        Some(z) => crate::npc::brain::zone_index_sleeping(world, z),
    }
}

/// port: PuzzleReset.GetSpawnGroups — `Vis.Components(position, 1, mask 262144)` once, cached:
/// the live groups placed within 1 m.
#[crate::probe::hit]
pub fn get_spawn_groups(world: &World, cached: &mut Option<Vec<usize>>, position: Vec3) -> Vec<usize> {
    if let Some(c) = cached {
        return c.clone();
    }
    // TODO(exact): Vis.Components hits each SpawnGroup's trigger collider, not its transform position
    let groups = world.get_resource::<super::SpawnGroups>().map(|g| {
        g.live.iter().enumerate().filter(|(_, l)| {
            let d = l.def.position;
            let (dx, dy, dz) = (d.x - position.x, d.y - position.y, d.z - position.z);
            dx * dx + dy * dy + dz * dz <= 1.0
        }).map(|(i, _)| i).collect::<Vec<_>>()
    }).unwrap_or_default();
    *cached = Some(groups.clone());
    groups
}

/// port: PuzzleReset.Save — `groups` = GetSpawnGroups, `dangling` = `danglingSpawnedInstances`.
#[crate::probe::hit]
pub fn save(world: &World, cfg: &Cfg, groups: &[usize], dangling: &[u64]) -> ProtoPuzzle {
    let mut m = ProtoPuzzle {
        player_blocks_reset: cfg.players_block,
        player_detection_radius: cfg.radius,
        time_between_resets: cfg.time_between,
        check_sleeping_aiz_for_players: cfg.check_aiz,
        ignore_above_ground_players: cfg.ignore_above_ground,
        radiation_reset: cfg.radiation_reset,
        pause_until_looted: cfg.pause_until_looted,
        scale_with_server_population: cfg.scale_with_server_population,
        // TODO(exact): broadcastResetMessage, resetPhrase.token (not in Cfg)
        reset_phrase: Some(String::new()),
        ..Default::default()
    };
    if let Some(o) = cfg.origin {
        m.player_detection_origin = o.proto();
    }
    if let Some(sg) = world.get_resource::<super::SpawnGroups>() {
        for &g in groups {
            let Some(l) = sg.live.get(g) else { continue };
            if l.def.block_saving {
                continue;
            }
            for &(e, _) in &l.spawned {
                // TODO(exact): `Entity.enableSaving` per instance
                if let Some(n) = world.get::<crate::entity::Networkable>(e) {
                    m.dangling_spawned_instances.push(NetworkableId(n.id.0));
                }
            }
        }
    }
    for &d in dangling {
        if !m.dangling_spawned_instances.iter().any(|x| x.0 == d) {
            m.dangling_spawned_instances.push(NetworkableId(d));
        }
    }
    m
}

/// The save message of the puzzle reset `carrier` holds; `loaded`: the one its record brought, whose settings
/// outside [`Cfg`] it keeps.
pub fn saved(world: &World, carrier: Entity, loaded: Option<&ProtoPuzzle>) -> Option<ProtoPuzzle> {
    use super::puzzle::{Puzzle, PuzzleOf, dangling};
    use rsf_unity::unity::transform::{Local, inverse_transform_point};
    let &PuzzleOf(sender) = world.get(carrier)?;
    let cfg = &world.get::<super::puzzle_tick::Timer>(sender)?.cfg;
    let mut m = save(world, cfg, &world.get::<Puzzle>(sender)?.0, &dangling(world, carrier).unwrap_or_default());
    if let Some(l) = loaded {
        m.broadcast_reset_message = l.broadcast_reset_message;
        m.reset_phrase = l.reset_phrase.clone();
        m.reset_positions = l.reset_positions.clone();
        return Some(m);
    }
    let position = world.get::<crate::entity::Transform>(carrier)?.position.into();
    let at = [Local { position, rotation: crate::entity::bounds::rotation_of(world, carrier), scale: rsf_physics::Vec3::ONE }];
    m.reset_positions = cfg.reset_world.iter().map(|&p| Vec3::from(inverse_transform_point(&at, p.into())).proto()).collect();
    Some(m)
}
