//! Entity prefabs' own `AIInformationZone`s and `WakeAIZ`s (ghost ships, deep sea islands; truth
//! npcs.json `entityZones`, root space): they register as created, after the world's zones, the
//! WakeAIZ's Init sleeps them, a non-NPC player in its sphere/box wakes them. Gen2 NPCs
//! (`NpcSleepingComponent`) register in the zone holding them at spawn (docs/server/AI.md
//! § Scientist2). TODO: Gen1 brains' `GetForPoint` over these zones.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_ai::math::{V3, add, rotate, sub};
use serde_json::Value;

use super::brain::NpcAi;
use super::brain::data::Zone;
use crate::entity::{Networkable, Transform};

/// `WakeAIZ.TimeBetweenTicksInactiveZone`.
const FAST: f32 = 0.15;

#[derive(Debug, Clone)]
pub struct ZoneDef {
    position: V3,
    rotation: [f32; 4],
    scale: V3,
    center: V3,
    extents: V3,
    virtual_: bool,
    should_sleep: bool,
}

#[derive(Debug, Clone)]
pub struct WakeDef {
    position: V3,
    rotation: [f32; 4],
    size: V3,
    is_box: bool,
    delay: f32,
    /// Indices into the prefab's zones (-1: none found).
    zones: Vec<i64>,
}

/// One entity prefab's zones and wakes.
#[derive(Debug, Clone, Default)]
pub struct EntityZoneDef {
    zones: Vec<ZoneDef>,
    wakes: Vec<WakeDef>,
}

fn v3(v: Option<&Value>) -> V3 {
    let c = |k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    [c("x"), c("y"), c("z")]
}

fn quat(v: Option<&Value>) -> [f32; 4] {
    let c = |k: &str, d: f64| v.and_then(|v| v.get(k)).and_then(Value::as_f64).unwrap_or(d) as f32;
    [c("x", 0.0), c("y", 0.0), c("z", 0.0), c("w", 1.0)]
}

/// npcs.json `entityZones` by prefab id (prefabs with a zone or a wake).
pub fn parse(v: &Value) -> HashMap<u32, EntityZoneDef> {
    let list = |e: &Value, k: &str| e.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let zone = |z: &Value| ZoneDef {
        position: v3(z.get("position")),
        rotation: quat(z.get("rotation")),
        scale: v3(z.get("lossyScale")),
        center: v3(z.pointer("/bounds/center")),
        extents: v3(z.pointer("/bounds/extents")),
        virtual_: z.get("virtual").and_then(Value::as_bool).unwrap_or(false),
        should_sleep: z.get("shouldSleepAI").and_then(Value::as_bool).unwrap_or(false),
    };
    let wake = |w: &Value| WakeDef {
        position: v3(w.get("position")),
        rotation: quat(w.get("rotation")),
        size: v3(w.get("size")),
        is_box: w.get("isBox").and_then(Value::as_bool).unwrap_or(false),
        delay: w.get("sleepDelaySeconds").and_then(Value::as_f64).unwrap_or(30.0) as f32,
        zones: list(w, "zones").iter().filter_map(Value::as_i64).collect(),
    };
    let all = v.get("entityZones").and_then(Value::as_array).into_iter().flatten();
    let all = all.filter_map(|e| Some((e.get("prefabID")?.as_u64()? as u32, e)));
    all.map(|(id, e)| (id, EntityZoneDef { zones: list(e, "zones").iter().map(zone).collect(), wakes: list(e, "wakes").iter().map(wake).collect() }))
        .filter(|(_, d)| !d.zones.is_empty() || !d.wakes.is_empty())
        .collect()
}

struct LiveZone {
    owner: Entity,
    zone: Zone,
    should_sleep: bool,
    sleeping: bool,
    sleepables: Vec<Entity>,
}

struct LiveWake {
    owner: Entity,
    zones: Vec<usize>,
    centre: V3,
    rotation: [f32; 4],
    half: V3,
    r2: f32,
    is_box: bool,
    delay: f32,
    had_contents: bool,
    next_tick: f32,
    sleep_at: Option<f32>,
}

/// Spawned entities' zones (registration order) and wakes.
#[derive(Resource, Default)]
pub struct EntityZones {
    zones: Vec<LiveZone>,
    wakes: Vec<LiveWake>,
}

fn mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [aw * bx + ax * bw + ay * bz - az * by, aw * by + ay * bw + az * bx - ax * bz, aw * bz + az * bw + ax * by - ay * bx, aw * bw - ax * bx - ay * by - az * bz]
}

/// `e`'s prefab's zones and wakes, with its pose.
fn placed(world: &World, e: Entity) -> Option<(EntityZoneDef, V3, [f32; 4])> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let def = world.get_resource::<NpcAi>()?.data.entity_zones.get(&prefab)?.clone();
    let p = world.get::<Transform>(e)?.position;
    let r = crate::entity::bounds::rotation_of(world, e);
    Some((def, [p.x, p.y, p.z], [r.x, r.y, r.z, r.w]))
}

#[crate::probe::hit]
/// port: AIInformationZone.Init of an entity's own zones, from their OnEnable as it is created (a save's
/// entities all are before the first Spawns) — each zone's `areaBox` at the entity's pose. No-op without NPC AI.
pub fn on_enable(world: &mut World, e: Entity) {
    let Some((def, pos, rot)) = placed(world, e) else { return };
    let at = |p: V3| add(pos, rotate(rot, p));
    let mut live = world.remove_resource::<EntityZones>().unwrap_or_default();
    for z in &def.zones {
        let q = mul(rot, z.rotation);
        let scaled = |v: V3| [v[0] * z.scale[0], v[1] * z.scale[1], v[2] * z.scale[2]];
        let position = at(z.position);
        let zone = Zone { position, center: add(position, rotate(q, scaled(z.center))), extents: scaled(z.extents), rotation: q, virtual_: z.virtual_, ..Zone::default() };
        live.zones.push(LiveZone { owner: e, zone, should_sleep: z.should_sleep, sleeping: false, sleepables: Vec::new() });
    }
    world.insert_resource(live);
}

#[crate::probe::hit]
/// port: WakeAIZ.Init from InitShared, at the entity's Spawn before its ServerInit — each wake's sphere and
/// `SetZonesSleeping(true)` (`SleepAI`: `AI.sleepwake` on, the zone's `ShouldSleepAI`).
pub fn init_shared(world: &mut World, e: Entity) {
    let Some((def, pos, rot)) = placed(world, e).filter(|p| !p.0.wakes.is_empty()) else { return };
    let at = |p: V3| add(pos, rotate(rot, p));
    let mut live = world.remove_resource::<EntityZones>().unwrap_or_default();
    let base = live.zones.iter().position(|z| z.owner == e).unwrap_or(live.zones.len());
    for w in &def.wakes {
        let zones: Vec<usize> = w.zones.iter().filter(|&&i| i >= 0 && (i as usize) < def.zones.len()).map(|&i| base + i as usize).collect();
        for &z in &zones {
            live.zones[z].sleeping |= live.zones[z].should_sleep;
        }
        let radius = if w.is_box { rsf_ai::math::magnitude(w.size) * 0.5 } else { w.size[0] };
        let half = w.size.map(|s| s * 0.5);
        let now = crate::determinism::start::time(world);
        live.wakes.push(LiveWake { owner: e, zones, centre: at(w.position), rotation: mul(rot, w.rotation), half, r2: radius * radius, is_box: w.is_box, delay: w.delay, had_contents: false, next_tick: now + FAST, sleep_at: None });
    }
    world.insert_resource(live);
}

#[crate::probe::hit]
/// port: NpcSleepingComponent.InitShared — `GetForPoint(pos, fallBackToNearest: false)`: the world's
/// zones first (a hit there registers nowhere: TODO), then the entities'; `RegisterSleepableEntity`.
/// Whether the NPC starts asleep.
pub fn register(world: &mut World, npc: Entity, p: V3) -> bool {
    if world.get_resource::<NpcAi>().is_some_and(|ai| ai.data.zones.iter().any(|z| !z.virtual_ && z.contains(p))) {
        return false;
    }
    let alive: Vec<bool> = world.get_resource::<EntityZones>().map(|l| l.zones.iter().map(|z| world.get_entity(z.owner).is_ok()).collect()).unwrap_or_default();
    let Some(mut live) = world.get_resource_mut::<EntityZones>() else { return false };
    let Some(z) = live.zones.iter_mut().zip(alive).find(|(z, ok)| *ok && !z.zone.virtual_ && z.zone.contains(p)).map(|(z, _)| z) else { return false };
    if !z.sleepables.contains(&npc) {
        z.sleepables.push(npc);
    }
    z.sleeping
}

/// Every non-NPC player's `TriggerPoint`.
pub(crate) fn player_points(world: &mut World) -> Vec<V3> {
    let offset = rsf_antihack::noclip::noclip_offset();
    let mut q = world.query_filtered::<(Entity, &Transform), With<crate::entity::player::Player>>();
    let players: Vec<(Entity, V3)> = q.iter(world).map(|(e, t)| (e, [t.position.x, t.position.y + offset.y, t.position.z])).collect();
    players.into_iter().filter(|&(e, _)| !crate::npc::is(world, e)).map(|(_, p)| p).collect()
}

#[crate::probe::hit]
/// port: WakeAIZ.TickWakeAIZ — the first player inside wakes the zones, the last one leaving sleeps
/// them `sleepDelaySeconds` later. TODO: the invoke's jitter draw, the active rate and the coarse
/// grid cancel (checked every 0.15 s here). Returns the sleepables to wake (true) or sleep.
pub fn tick(world: &mut World) -> Vec<(Entity, bool)> {
    let Some(mut live) = world.remove_resource::<EntityZones>() else { return Vec::new() };
    let now = crate::determinism::start::time(world);
    let players = player_points(world);
    let mut out = Vec::new();
    for w in &mut live.wakes {
        if now < w.next_tick || world.get_entity(w.owner).is_err() {
            continue;
        }
        w.next_tick = now + FAST;
        let inside = players.iter().any(|&p| {
            let d = sub(p, w.centre);
            if !w.is_box {
                return rsf_ai::math::dot(d, d) <= w.r2;
            }
            let [x, y, z, s] = w.rotation;
            let l = rotate([-x, -y, -z, s], d);
            (0..3).all(|i| l[i].abs() <= w.half[i])
        });
        let mut set = |flag: bool| {
            for &z in &w.zones {
                let z = &mut live.zones[z];
                if flag && !z.should_sleep {
                    continue;
                }
                z.sleeping = flag;
                out.extend(z.sleepables.iter().map(|&e| (e, !flag)));
            }
        };
        if !w.had_contents && inside {
            w.sleep_at = None;
            set(false);
        }
        if w.had_contents && !inside {
            w.sleep_at = Some(now + w.delay);
        }
        w.had_contents = inside;
        if w.sleep_at.is_some_and(|t| now >= t) {
            w.sleep_at = None;
            set(true);
        }
    }
    world.insert_resource(live);
    out
}
