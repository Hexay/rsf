//! AI sleep (`IAISleepable`). Only a dungeon base's merged `AIZ` sleeps: `GenerateDungeonBase.SetupAI`
//! adds its `WakeTrigger` (WakeAIZ, box = areaBox centre, size extents + 100 m) and calls `Init`,
//! which sleeps the zone. Tunnel and oil rig WakeAIZ are EntityComponents on non-entities: `InitShared`
//! never runs, so their zones stay awake (npcw1's det-invokes tick only the lab's `TickWakeAIZ`).
//! A brain registered in a sleeping zone skips Think; its movement tick still starts (InitializeAI
//! starts it after the registration).

use bevy_ecs::prelude::*;
use rsf_ai::math::V3;

use super::data::Zone;
use super::dump::core_mut;
use super::{Kind, Live, TICK_MOVEMENT};
use crate::entity::Transform;
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized};

/// `WakeAIZ.TimeBetweenTicksInactiveZone`; the active rate is `sleepDelaySeconds · 0.1`.
const FAST: f32 = 0.15;
const SLEEP_DELAY: f32 = 30.0;

struct Wake {
    zone: usize,
    sleeping: bool,
    sleepables: Vec<Entity>,
    centre: V3,
    half: V3,
    had_contents: bool,
    next_tick: f32,
    sleep_at: Option<f32>,
}

/// Each dungeon zone's WakeAIZ and its registered brains.
#[derive(Resource, Default)]
pub struct ZoneSleep(Vec<Wake>);

impl ZoneSleep {
    /// port: WakeAIZ.Init — `SetZonesSleeping(true)` (the zone's `ShouldSleepAI` is set).
    #[crate::probe::hit]
    pub fn new(zones: &[Zone]) -> Self {
        let wake = |(i, z): (usize, &Zone)| Wake {
            zone: i,
            sleeping: true,
            sleepables: Vec::new(),
            centre: z.center,
            half: z.extents.map(|e| (e + 100.0) * 0.5),
            had_contents: false,
            next_tick: FAST,
            sleep_at: None,
        };
        Self(zones.iter().enumerate().filter(|(_, z)| z.dungeon_wake).map(wake).collect())
    }
}

/// `AIInformationZone.GetForPoint(p) != null` (nearest fallback: null only with no zone at all).
pub fn zone_exists_at(world: &World, p: V3) -> bool {
    world.get_resource::<super::NpcAi>().is_some_and(|ai| super::zones::for_point(&ai.data.zones, p).is_some())
}

/// `AIInformationZone.Sleeping` of zone `zone` (an index into the zones).
pub fn zone_index_sleeping(world: &World, zone: usize) -> bool {
    world.get_resource::<ZoneSleep>().is_some_and(|s| s.0.iter().any(|w| w.zone == zone && w.sleeping))
}

/// `AIInformationZone.GetForPoint(p).Sleeping` (false without a zone: `AIZSleeping`).
pub fn zone_sleeping_at(world: &World, p: V3) -> bool {
    let Some(ai) = world.get_resource::<super::NpcAi>() else { return false };
    let Some(zone) = super::zones::for_point(&ai.data.zones, p) else { return false };
    world.get_resource::<ZoneSleep>().is_some_and(|s| s.0.iter().any(|w| w.zone == zone && w.sleeping))
}

/// port: AIInformationZone.RegisterSleepableEntity — from `InitializeAI`, the zone holding the
/// brain (`GetForPoint`, no fallback); a sleeping zone sleeps it at once.
#[crate::probe::hit]
pub(super) fn register(kind: &mut Kind, h: &mut Live) {
    if !h.b.class.prefab.allowed_to_sleep {
        return;
    }
    let pos = h.w.get::<Transform>(h.e).map_or([0.0; 3], |t| [t.position.x, t.position.y, t.position.z]);
    let Some(zi) = h.data.zones.iter().position(|z| !z.virtual_ && z.contains(pos)) else { return };
    let e = h.e;
    let Some(mut s) = h.w.get_resource_mut::<ZoneSleep>() else { return };
    let Some(w) = s.0.iter_mut().find(|w| w.zone == zi) else { return };
    if !w.sleepables.contains(&e) {
        w.sleepables.push(e);
        if w.sleeping {
            // InitializeAI's StartMovementTick follows, so the movement tick stays
            sleep_ai(kind, h, false);
        }
    }
}

/// port: BaseAIBrain.SleepAI (IAISleepable)
#[crate::probe::hit]
fn sleep_ai(kind: &mut Kind, h: &mut Live, stop_movement: bool) {
    let c = core_mut(kind);
    if c.sleeping {
        return;
    }
    c.sleeping = true;
    let mut n = std::mem::take(&mut h.b.navigator);
    n.pause(h);
    h.b.navigator = n;
    if stop_movement {
        cancel_invoke(h.w, h.e, TICK_MOVEMENT);
        h.b.next_move = None;
    }
}

/// port: BaseAIBrain.WakeAI (IAISleepable)
#[crate::probe::hit]
fn wake_ai(kind: &mut Kind, h: &mut Live) {
    let c = core_mut(kind);
    if !c.sleeping {
        return;
    }
    c.sleeping = false;
    let mut n = std::mem::take(&mut h.b.navigator);
    n.resume(h);
    h.b.navigator = n;
    let delay = super::overrides::tick_start_delay(h.w, h.e, h.b.class.prefab.movement_tick_start_delay);
    if h.w.get_resource::<crate::entity::invoke_handler::InvokeHandler>().is_some() {
        cancel_invoke(h.w, h.e, TICK_MOVEMENT);
        invoke_randomized(h.w, h.e, TICK_MOVEMENT, delay, 0.1, 0.010_000_001);
    } else {
        h.b.next_move = Some(h.now() + delay);
    }
}

/// Any non-NPC player whose `TriggerPoint` is in the box.
fn any_player_inside(world: &mut World, centre: V3, half: V3) -> bool {
    crate::npc::entity_zones::player_points(world).into_iter().any(|p| (0..3).all(|i| (p[i] - centre[i]).abs() <= half[i]))
}

/// port: WakeAIZ.TickWakeAIZ — a player in the box wakes the zone; the last one leaving sleeps it
/// `sleepDelaySeconds` later. TODO: the invoke's jitter draws (InvokeRandomized 0.15 ± 0.0375),
/// its 3 s active rate and the coarse-grid cancel / `Dirty` re-arm; checked every 0.15 s here.
/// Returns the zones' brains to wake (true) or sleep (false).
#[crate::probe::hit]
fn tick(world: &mut World, now: f32) -> Vec<(Entity, bool)> {
    let Some(mut s) = world.remove_resource::<ZoneSleep>() else { return Vec::new() };
    let mut out = Vec::new();
    for w in &mut s.0 {
        if now < w.next_tick {
            continue;
        }
        w.next_tick = now + FAST;
        let inside = any_player_inside(world, w.centre, w.half);
        if !w.had_contents && inside {
            w.sleep_at = None;
            w.sleeping = false;
            out.extend(w.sleepables.iter().map(|&e| (e, true)));
        }
        if w.had_contents && !inside {
            w.sleep_at = Some(now + SLEEP_DELAY);
        }
        w.had_contents = inside;
        if w.sleep_at.is_some_and(|t| now >= t) {
            w.sleep_at = None;
            w.sleeping = true;
            out.extend(w.sleepables.iter().map(|&e| (e, false)));
        }
    }
    world.insert_resource(s);
    out
}

/// The frame's WakeAIZ ticks, applied to their zones' brains.
pub(super) fn frame(world: &mut World, ai: &mut super::NpcAi) {
    let now = crate::determinism::start::time(world);
    for (e, wake) in tick(world, now) {
        let Some(mut brain) = world.entity_mut(e).take::<super::NpcBrain>() else { continue };
        super::with_host(world, e, ai, &mut brain, |kind, h| if wake { wake_ai(kind, h) } else { sleep_ai(kind, h, true) });
        world.entity_mut(e).insert(brain);
    }
}
