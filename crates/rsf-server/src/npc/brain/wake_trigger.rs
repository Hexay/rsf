//! A dungeon base's `WakeTrigger` (`GenerateDungeonBase.SetupAI`'s WakeAIZ) on lockstep's invoke
//! list. Its pose and size are the world's (truth `spawngroups.<size>.<seed>.json` `wakes`: the map
//! places the lab, boot generates its modules from the seed and merges their zones). Init's
//! `SetTickRate(fast)` is pending at window start; `TickWakeAIZ` cancels itself over an empty coarse
//! grid, and a player entering or leaving a subscribed cell (`Dirty`) re-arms it.

use bevy_ecs::prelude::*;
use rsf_ai::math::{V3, rotate, sub};
use serde_json::Value;

use super::sleep::{Wake, ZoneSleep};
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key, cancel_invoke, is_invoking};
use crate::npc::wake_aiz_port::{self, WakeAizInvokes};

pub const TICK: &str = "WakeAIZ.TickWakeAIZ";
pub const SLEEP_AI: &str = "WakeAIZ.SleepAI";

/// The truth WakeTrigger of a [`Wake`] under lockstep: its invoke sender and query shape.
pub struct Trigger {
    pub sender: Entity,
    centre: V3,
    rotation: [f32; 4],
    half: V3,
    radius: f32,
    is_box: bool,
    delay: f32,
    had_contents: bool,
}

fn v3(v: &Value) -> V3 {
    let c = |k: &str| v[k].as_f64().unwrap_or(0.0) as f32;
    [c("x"), c("y"), c("z")]
}

/// SetupAI ran: `Bootstrap.StartServer`'s AiManager block (`!nav_disable && npc_enable`).
fn setup_ai_ran(world: &World) -> bool {
    crate::npc::npc_enable(world) && !crate::conn::convars::flag(world, "aimanager.nav_disable", false)
}

/// port: GenerateDungeonBase.SetupAI — each WakeTrigger's `Init` (`SetTickRate(true)`) as a start
/// row, sender spawned here; the trigger joins the zone wake whose zone it holds, else its own.
/// TODO(exact): ours' zones are npcs.json's world (1000/12345): a big map's lab has no zone to sleep.
#[crate::probe::hit]
pub fn start_rows(world: &mut World) -> Vec<crate::determinism::boot_queue::Row> {
    if !world.contains_resource::<ZoneSleep>() || !setup_ai_ran(world) {
        return Vec::new();
    }
    let Some(json) = crate::spawn_group::read(world) else { return Vec::new() };
    let w = world.resource::<crate::world::WorldInfo>();
    if json["seed"].as_u64() != Some(u64::from(w.seed)) || json["size"].as_u64() != Some(u64::from(w.size)) {
        return Vec::new();
    }
    let wakes = json["wakes"].as_array().into_iter().flatten().filter(|v| v["$name"] == "WakeTrigger" && v["$type"] == "WakeAIZ");
    let mut rows = Vec::new();
    for v in wakes {
        let (pos, size) = (v3(&v["$position"]), v3(&v["size"]));
        let is_box = v["isBox"].as_bool().unwrap_or(false);
        let r = &v["$rotation"];
        let q = |k: &str, d: f64| r[k].as_f64().unwrap_or(d) as f32;
        let path = format!("/{}", v["$path"].as_str().unwrap_or(""));
        let place = crate::determinism::start::place_bits(&path, rsf_physics::v3(pos[0], pos[1], pos[2]));
        let site = format!("WakeAIZ/{TICK}/{place}");
        let sender = world.spawn(crate::determinism::census::CensusId(crate::determinism::census::place_id(&place))).id();
        let trigger = Trigger {
            sender,
            centre: pos,
            rotation: [q("x", 0.0), q("y", 0.0), q("z", 0.0), q("w", 1.0)],
            half: size.map(|s| s * 0.5),
            radius: if is_box { rsf_ai::math::magnitude(size) * 0.5 } else { size[0] },
            is_box,
            delay: v["sleepDelaySeconds"].as_f64().unwrap_or(30.0) as f32,
            had_contents: false,
        };
        let mut s = world.resource_mut::<ZoneSleep>();
        match s.wakes.iter_mut().find(|w| w.trigger.is_none() && trigger.holds(w.centre)) {
            Some(w) => w.trigger = Some(trigger),
            None => s.wakes.push(Wake::unzoned(trigger)),
        }
        let t = wake_aiz_port::time_between_ticks_inactive_zone();
        rows.push((format!("{site}/{:020}", 0), site, InvokeAction { key: Key::named(sender, TICK), id: 0, initial: t, repeat: t, random: t * 0.25 }));
    }
    rows
}

impl Trigger {
    /// `FilterNonNPCInTrigger`: the OBB (`BoxCheck`) or the sphere (`SphereCheck`) holds `p`.
    fn holds(&self, p: V3) -> bool {
        let d = sub(p, self.centre);
        let in_box = || {
            let [x, y, z, w] = self.rotation;
            let l = rotate([-x, -y, -z, w], d);
            (0..3).all(|i| l[i].abs() <= self.half[i])
        };
        wake_aiz_port::filter_non_npc_in_trigger(self.is_box, in_box, || rsf_ai::math::dot(d, d) <= self.radius * self.radius)
    }
}

/// `WakeAIZ`'s invokes on its lockstep sender.
struct Host<'w> {
    world: &'w mut World,
    sender: Entity,
}

impl WakeAizInvokes for Host<'_> {
    fn is_invoking_tick(&self) -> bool {
        is_invoking(self.world, self.sender, TICK)
    }
    fn cancel_tick(&mut self) {
        cancel_invoke(self.world, self.sender, TICK);
    }
    fn invoke_randomized_tick(&mut self, delay: f32, rate: f32, random: f32) {
        self.add(TICK, delay, rate, random);
    }
    fn invoke_repeating_tick(&mut self, delay: f32, rate: f32) {
        self.add(TICK, delay, rate, 0.0);
    }
}

impl Host<'_> {
    fn add(&mut self, method: &'static str, initial: f32, repeat: f32, random: f32) {
        if let Some(mut h) = self.world.get_resource_mut::<InvokeHandler>() {
            h.queue_add(InvokeAction { key: Key::named(self.sender, method), id: 0, initial, repeat, random });
        }
    }
}

fn take(world: &mut World, sender: Entity) -> Option<(ZoneSleep, usize)> {
    let s = world.remove_resource::<ZoneSleep>()?;
    match s.wakes.iter().position(|w| w.trigger.as_ref().is_some_and(|t| t.sender == sender)) {
        Some(i) => Some((s, i)),
        None => {
            world.insert_resource(s);
            None
        }
    }
}

/// port: WakeAIZ.TickWakeAIZ — `AnyPlayersInSphereFast` over the PlayerGrid (NPCs ignored: ours'
/// grid holds none); the first player inside wakes the zone and ticks slow, the last one leaving
/// queues `SleepAI` and ticks fast; an empty coarse grid cancels the tick.
#[crate::probe::hit]
pub fn tick_wake_aiz(world: &mut World, sender: Entity) {
    let Some((mut s, i)) = take(world, sender) else { return };
    let Some(t) = s.wakes[i].trigger.as_mut() else { return world.insert_resource(s) };
    let offset = rsf_antihack::noclip::noclip_offset().y;
    let found = crate::entity::player_grid::players_in_grid(world, rsf_physics::v3(t.centre[0], t.centre[1], t.centre[2]), t.radius);
    let empty = found.is_empty();
    let point = |e: Entity| world.get::<crate::entity::Transform>(e).map(|tf| [tf.position.x, tf.position.y + offset, tf.position.z]);
    let flag = found.iter().filter_map(|&e| point(e)).any(|p| t.holds(p));
    let (had, delay) = (t.had_contents, t.delay);
    t.had_contents = flag;
    let mut host = Host { world, sender };
    if !had && flag {
        cancel_invoke(host.world, sender, SLEEP_AI);
        s.wakes[i].set_sleeping(false, &mut s.pending);
        wake_aiz_port::set_tick_rate(&mut host, false, delay);
    }
    if had && !flag {
        cancel_invoke(host.world, sender, SLEEP_AI);
        host.add(SLEEP_AI, delay, -1.0, 0.0);
        wake_aiz_port::set_tick_rate(&mut host, true, delay);
    }
    if empty && host.is_invoking_tick() {
        host.cancel_tick();
    }
    world.insert_resource(s);
}

/// port: WakeAIZ.SleepAI
#[crate::probe::hit]
pub fn sleep_ai(world: &mut World, sender: Entity) {
    let Some((mut s, i)) = take(world, sender) else { return };
    s.wakes[i].set_sleeping(true, &mut s.pending);
    world.insert_resource(s);
}

/// port: WakeAIZ.Dirty — `Grid.Node.Add` / `Remove` of a player in a cell a trigger subscribed
/// (`SubscribePlayerChanges(spherePos, radius)`): back to fast ticking if the tick stopped.
#[crate::probe::hit]
pub fn grid_changed(world: &mut World, cell: (i32, i32)) {
    let Some(s) = world.get_resource::<ZoneSleep>() else { return };
    let hit: Vec<(Entity, f32)> = s
        .wakes
        .iter()
        .filter_map(|w| w.trigger.as_ref())
        .filter(|t| {
            let ((x0, x1), (z0, z1)) = crate::entity::player_grid::cell_rect(rsf_physics::v3(t.centre[0], t.centre[1], t.centre[2]), t.radius);
            (x0..=x1).contains(&cell.0) && (z0..=z1).contains(&cell.1)
        })
        .map(|t| (t.sender, t.delay))
        .collect();
    for (sender, delay) in hit {
        wake_aiz_port::dirty(&mut Host { world, sender }, delay);
    }
}

/// A BasePlayer's `Query.Server.AddPlayer` / `RemovePlayer` (ServerInit / DoServerDestroy) at its
/// position, an NPC's too: [`grid_changed`]. TODO(exact): `Query.Server.Move` (NetworkPositionTick) of an NPC.
pub fn player_added_or_removed(world: &mut World, e: Entity) {
    if !crate::entity::trigger_subclass_port::prefab_is(world, e, "BasePlayer") {
        return;
    }
    if let Some(p) = world.get::<crate::entity::Transform>(e).map(|t| t.position) {
        grid_changed(world, crate::entity::player_grid::cell(p));
    }
}
