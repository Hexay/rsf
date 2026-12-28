//! `BasePlayer` life story: the per-frame counters (LifeStoryUpdate), the rich-presence time
//! category the client is told about, and the generic stats.

use bevy_ecs::prelude::*;

use super::network::subscribers_in_order;
use super::player::{Player, flags, model_flags};
use super::{Networkable, rpc};
use crate::net::Outbox;
use rsf_proto::generated::protobuf::{PlayerLifeStory, PlayerLifeStoryGenericStat as GenericStat, PlayerLifeStoryWeaponStats as WeaponStats};

/// `currentTimeCategory` bit for the wilderness (BasePlayer.UpdateTimeCategory).
const WILDERNESS: i32 = 1;
const IN_MONUMENT: i32 = 2;
const IN_BASE: i32 = 4;
const FLYING: i32 = 8;
const BOATING: i32 = 0x10;
const SWIMMING: i32 = 0x20;
const DRIVING: i32 = 0x40;
/// `TerrainTopology.MONUMENT`.
const MONUMENT_TOPOLOGY: i32 = 0x400;
/// `ModelState.Flag.Sprinting` (`IsRunning`).
const SPRINTING: i32 = 0x10;

/// `PlayerLifeStory`, as far as the server tracks it (the death-screen fields: combat::death).
#[derive(Debug, Clone, Default)]
pub struct LifeStory {
    /// `hasSentPresenceState` (`Some` once UpdateRichPresenceState went out this life).
    pub sent_category: Option<i32>,
    /// `timeBorn`, `Epoch.Current` seconds.
    pub time_born: u32,
    pub seconds_alive: f32,
    pub seconds_sleeping: f32,
    pub seconds_wilderness: f32,
    pub seconds_in_monument: f32,
    pub seconds_in_base: f32,
    pub seconds_swimming: f32,
    pub meters_walked: f32,
    pub meters_run: f32,
    pub seconds_flying: f32,
    pub seconds_boating: f32,
    pub seconds_driving: f32,
    pub total_damage_taken: f32,
    pub total_healing: f32,
    pub killed_players: i32,
    pub killed_scientists: i32,
    pub killed_animals: i32,
    /// `weaponStats`, in first-shot order.
    pub weapon_stats: Vec<WeaponStats>,
    /// The loaded `currentLife` of this life (a sleeper's): saved back under the tracked fields.
    pub loaded: Option<Box<PlayerLifeStory>>,
    /// `genericStats`, in first-added order.
    pub generic_stats: Vec<GenericStat>,
}

impl LifeStory {
    /// A loaded `currentLife`: its counters go on from the saved values.
    pub fn loaded(l: &PlayerLifeStory) -> Self {
        Self {
            time_born: l.time_born,
            seconds_alive: l.seconds_alive,
            seconds_sleeping: l.seconds_sleeping,
            seconds_wilderness: l.seconds_wilderness,
            seconds_in_monument: l.seconds_in_monument,
            seconds_in_base: l.seconds_in_base,
            seconds_swimming: l.seconds_swimming,
            meters_walked: l.meters_walked,
            meters_run: l.meters_run,
            seconds_flying: l.seconds_flying,
            seconds_boating: l.seconds_boating,
            seconds_driving: l.seconds_driving,
            total_damage_taken: l.total_damage_taken,
            total_healing: l.total_healing,
            killed_players: l.killed_players,
            killed_scientists: l.killed_scientists,
            killed_animals: l.killed_animals,
            weapon_stats: l.weapon_stats.clone(),
            generic_stats: l.generic_stats.clone(),
            loaded: Some(Box::new(l.clone())),
            ..Default::default()
        }
    }
}

/// The player object's time-category state, kept across its lives (vanilla's BasePlayer fields
/// `nextTimeCategoryUpdate`, `waitingForLifeStoryUpdate`, `currentTimeCategory`,
/// `LifeStoryIn*` as `in_category`'s bits; a new or loaded player starts at 0 / false).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct TimeCategory {
    next_update: f32,
    queued: bool,
    pub(crate) current: i32,
    in_category: i32,
    /// Recorded presence sends applied so far ([`presence_pins`]).
    presence_applied: usize,
    /// See [`credit_before_finalize`].
    credited: usize,
}

impl TimeCategory {
    pub(crate) fn with_current(current: i32) -> Self {
        Self { current, ..Default::default() }
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "<currentTimeCategory>k__BackingField",
        read: |w, e| w.get::<Player>(e).map(|_| crate::probe::V::Int(w.get::<TimeCategory>(e).map_or(0, |c| c.current).into())),
        set: Some(|w, e, v| {
            let x = v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or_else(|| format!("not an int: {v}"))?;
            match w.get_mut::<TimeCategory>(e) {
                Some(mut c) => c.current = x,
                None if x == 0 => {}
                None => _ = w.entity_mut(e).insert(TimeCategory::with_current(x)),
            }
            Ok(())
        }),
    }
}

/// port: PlayerStatistics.Add's `Stats.Life` part → BasePlayer.LifeStoryGenericStat — adds to
/// `key`'s count, appended on first use; nothing without a life story.
#[crate::probe::hit]
pub fn add_life_stat(world: &mut World, e: Entity, key: &str, value: i32) {
    let stats = if world.get::<Player>(e).is_some() {
        world.get_mut::<Player>(e).and_then(|p| p.into_inner().life_story.as_mut()).map(|s| &mut s.generic_stats)
    } else {
        crate::npc::disk_state::life_story(world, e).map(|l| &mut l.generic_stats)
    };
    let Some(stats) = stats else { return };
    match stats.iter_mut().find(|s| s.key.as_deref() == Some(key)) {
        Some(s) => s.value += value,
        None => stats.push(GenericStat { key: Some(key.to_owned()), value }),
    }
}

/// port: BasePlayer.LifeStoryUpdate(ReadOnly,float) (static, ServerUpdateParallel: every frame, `Time.deltaTime`,
/// over `activePlayerList`, before the frame's messages and the ticks' finalize). The speed is
/// last frame's `estimatedSpeed`, 0 off the ground. A due category update queues (`run_queue`).
/// A replayed window runs each of vanilla's frames since the last step (`clocks::frames`), each
/// with its `RunQueue` (those frames ended before this step's messages).
/// port: BasePlayer.LifeStoryUpdate(float,float) — each player's, as `tick`.
#[crate::probe::hit]
pub fn update(world: &mut World) {
    let recorded = crate::clocks::frames::take_due(world);
    let Some(dts) = recorded else {
        let dt = world.resource::<crate::sim::SimTime>().delta;
        subscribers_in_order(world).into_iter().for_each(|e| tick(world, e, dt));
        return;
    };
    let first = crate::clocks::frames::next_due(world) - dts.len();
    for e in subscribers_in_order(world) {
        for (k, &dt) in (first..).zip(&dts) {
            if k >= credited(world, e) {
                tick(world, e, dt);
            }
            if world.get::<TimeCategory>(e).is_some_and(|c| c.queued) {
                update_time_category(world, e);
            }
        }
    }
}

/// [`update`]'s recorded frames for `e` alone whose finalize ours is about to run (`clocks::frames::started_pending`):
/// vanilla's ServerUpdateParallel runs LifeStoryUpdate before FinalizeTickParallel, so they count with the speed
/// and model state before their ticks, and in a life the finalize ends (terrain kill). Their `RunQueue` stays [`update`]'s.
pub fn credit_before_finalize(world: &mut World, e: Entity) {
    let (dts, to) = crate::clocks::frames::started_pending(world, credited(world, e));
    for &dt in &dts {
        tick(world, e, dt);
    }
    if let Some(mut c) = world.get_mut::<TimeCategory>(e).filter(|_| !dts.is_empty()) {
        c.credited = to;
    }
}

/// The first recorded frame `e`'s life has not counted ahead of [`update`].
fn credited(world: &World, e: Entity) -> usize {
    world.get::<TimeCategory>(e).map_or(0, |c| c.credited)
}

/// One frame of [`update`] for `e`.
fn tick(world: &mut World, e: Entity, dt: f32) {
    let speed = super::estimated::get(world, e).speed;
    let mut cat = time_category(world, e);
    let pinned = presence_pins(world, e);
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    let move_speed = if p.model_state.flags & model_flags::ON_GROUND != 0 { speed } else { 0.0 };
    let (sleeping, running) = (p.has(flags::SLEEPING), p.model_state.flags & SPRINTING != 0);
    let Some(s) = p.life_story.as_mut() else {
        return;
    };
    credit(s, cat.in_category, dt, move_speed, (sleeping, running));
    // TODO(exact): a life's first update stays ours. LifeStoryStart resets only hasSentPresenceState, so
    // it waits on the carried 7-14 s timer, whose phase a window doesn't record (det matches; see presence_pins)
    let first = s.sent_category.is_none();
    cat.next_update -= dt * if move_speed > 0.1 { 1.0 } else { 0.25 };
    if cat.next_update <= 0.0 && !cat.queued {
        cat.next_update = 7.0 + 7.0 * crate::rand::unpinned_range(world, "BasePlayer.LifeStoryUpdate", 0.2, 1.0);
        cat.queued = true;
    }
    world.entity_mut(e).insert(cat);
    if let Some(sends) = pinned.filter(|_| !first) {
        apply_presence_sends(world, e, &sends);
    }
}

/// A window replay's recorded `UpdateRichPresenceState` sends for `e`'s user (`notify::pins`),
/// `None` under det or when the user wasn't connected in the capture. A window-only stand-in for
/// the unrecorded `nextTimeCategoryUpdate` phase: vanilla's recorded changes replace ours' category
/// decision. The 7–14 s timer and queue keep running as vanilla's, so a respawn's first (unpinned)
/// update lands on a timer that never stopped. Under det the unpinned sample and [`category`] match
/// vanilla: det-q-presence (teleports into and out of a displayed monument) has the same six
/// `UpdateRichPresenceState` sends and LifeStoryUpdate draw frames under `rsf.detfill`.
fn presence_pins(world: &World, e: Entity) -> Option<Vec<[f64; 2]>> {
    if crate::determinism::det(world) {
        return None;
    }
    let user = world.get::<Player>(e)?.userid;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    pins.notify.presence_sends_of(user).map(<[_]>::to_vec)
}

/// [`presence_pins`]' sends due by the pins' clock, each as its `UpdateTimeCategory`'s change.
fn apply_presence_sends(world: &mut World, e: Entity, sends: &[[f64; 2]]) {
    let Some(clock) = crate::populate::pinned::clock(world) else { return };
    let mut applied = time_category(world, e).presence_applied;
    while let Some(&[t, current]) = sends.get(applied)
        && t <= clock
    {
        applied += 1;
        let current = current as i32; // as-ok: a recorded integer category carried in the pin's f64 pair
        let previous = crate::emit::live::player::current_time_category(world, e);
        set_time_category(world, e, current, previous != current);
    }
    if let Some(mut c) = world.get_mut::<TimeCategory>(e) {
        c.presence_applied = applied;
    }
}

/// [`tick`]'s counters.
fn credit(s: &mut LifeStory, in_category: i32, dt: f32, move_speed: f32, (sleeping, running): (bool, bool)) {
    s.seconds_alive += dt;
    let counters = [
        (WILDERNESS, &mut s.seconds_wilderness),
        (IN_MONUMENT, &mut s.seconds_in_monument),
        (IN_BASE, &mut s.seconds_in_base),
        (FLYING, &mut s.seconds_flying),
        (BOATING, &mut s.seconds_boating),
        (SWIMMING, &mut s.seconds_swimming),
        (DRIVING, &mut s.seconds_driving),
    ];
    for (bit, seconds) in counters {
        if in_category & bit != 0 {
            *seconds += dt;
        }
    }
    // Mono evaluates `+= moveSpeed * deltaTime` in double, one rounding
    let further = |meters: f32| (f64::from(meters) + f64::from(move_speed) * f64::from(dt)) as f32;
    if sleeping {
        s.seconds_sleeping += dt;
    } else if running {
        s.meters_run = further(s.meters_run);
    } else {
        s.meters_walked = further(s.meters_walked);
    }
}

/// `e`'s life story as vanilla's save at `time` wrote it: a connected player's counters also run
/// over the recorded frames not yet handed out (`clocks::frames::pending_before`).
pub fn at_save(world: &World, e: Entity, s: &LifeStory, time: f32) -> LifeStory {
    let mut s = s.clone();
    let Some(p) = world.get::<Player>(e).filter(|p| p.owner.is_some()) else { return s };
    let speed = if p.model_state.flags & model_flags::ON_GROUND != 0 { super::estimated::get(world, e).speed } else { 0.0 };
    let state = (p.has(flags::SLEEPING), p.model_state.flags & SPRINTING != 0);
    let in_category = time_category(world, e).in_category;
    let ahead = credited(world, e).saturating_sub(crate::clocks::frames::next_due(world));
    for dt in crate::clocks::frames::pending_before(world, time).into_iter().skip(ahead) {
        credit(&mut s, in_category, dt, speed, state);
    }
    s
}

/// port: ServerMgr.Update's `lifeStoryQueue.RunQueue` (after the players' updates; its budget fits
/// every queued player).
#[crate::probe::hit]
pub fn run_queue(world: &mut World) {
    for e in subscribers_in_order(world) {
        if world.get::<TimeCategory>(e).is_some_and(|c| c.queued) {
            update_time_category(world, e);
        }
    }
}

/// The seat's (else the parent mountable's) `mountTimeStatType` bit.
fn mount_category(world: &World, e: Entity) -> i32 {
    let seat = match world.get::<crate::vehicle::mount::Mounted>(e) {
        Some(m) => Some(m.seat),
        None => world.get::<Player>(e).and_then(|p| p.parent).map(|p| p.entity),
    };
    let prefabs = world.resource::<crate::truth::Prefabs>();
    seat.and_then(|s| world.get::<Networkable>(s))
        .and_then(|n| prefabs.get(n.prefab_id))
        .and_then(|i| i.fields.vehicle.as_ref())
        .map_or(0, |v| v.mount_time_category)
}

/// UpdateTimeCategory's `currentTimeCategory`: wilderness, in base when building-authed, in a
/// monument (replacing either) on monument topology inside a map-shown monument's bounds; then
/// swimming's and the mount's bits.
fn category(world: &World, e: Entity) -> i32 {
    let mut cat = if crate::privilege::lookup::is_building_authed(world, e) { IN_BASE } else { WILDERNESS };
    let pos = world.get::<super::Transform>(e).map(|t| t.position);
    let topology = |p: crate::math::Vec3| world.get_resource::<crate::world::layers::TerrainLayers>().is_some_and(|l| l.topology.topology(l.normalize(p.x), l.normalize(p.z)) & MONUMENT_TOPOLOGY != 0);
    let monuments = world.get_resource::<crate::world::monuments::Monuments>();
    if let Some(p) = pos
        && topology(p)
        && monuments.is_some_and(|m| m.displayed_in_bounds(p))
    {
        cat = IN_MONUMENT;
    }
    if super::standing::is_swimming(world, e) {
        cat |= SWIMMING;
    }
    cat | mount_category(world, e)
}

/// `e`'s time category; a player first seen in a replayed window (a loaded sleeper) gets its
/// `LifeStoryIn*` flags as vanilla's long-lived player object last set them, taken to be the
/// category where it lies: vanilla counts its first frame as wilderness (hunt-13 s30).
fn time_category(world: &World, e: Entity) -> TimeCategory {
    if let Some(c) = world.get::<TimeCategory>(e) {
        return *c;
    }
    let window = world.contains_resource::<crate::gather::pins::SpawnPins>();
    let loaded = world.get::<crate::persist::player_disk::LoadedTimers>(e).is_some();
    TimeCategory { in_category: if window && loaded { category(world, e) } else { 0 }, ..Default::default() }
}

/// port: BasePlayer.UpdateTimeCategory — [`category`]; flags and UpdateRichPresenceState on a
/// change or when nothing was sent this life.
#[crate::probe::hit]
fn update_time_category(world: &mut World, e: Entity) {
    let sent = world.get::<Player>(e).and_then(|p| p.life_story.as_ref()).is_some_and(|s| s.sent_category.is_some());
    // pinned users keep vanilla's timer and queue; the decision itself is the recorded sends' ([`tick`])
    if sent && presence_pins(world, e).is_some() {
        if let Some(mut c) = world.get_mut::<TimeCategory>(e) {
            c.queued = false;
        }
        return;
    }
    let previous = crate::emit::live::player::current_time_category(world, e);
    let current = category(world, e);
    set_time_category(world, e, current, previous != current);
}

/// UpdateTimeCategory's tail: `currentTimeCategory`, then the `LifeStoryIn*` flags and
/// UpdateRichPresenceState when it `changed` or nothing was sent this life.
fn set_time_category(world: &mut World, e: Entity, current: i32, changed: bool) {
    let Some(mut cat) = world.get::<TimeCategory>(e).copied() else { return };
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else { return };
    crate::emit::live::player::set_current_time_category(world, e, current);
    cat.queued = false;
    cat.current = current;
    let Some(mut p) = world.get_mut::<Player>(e) else { return };
    let conn = p.owner;
    let sent = p.life_story.as_ref().is_some_and(|s| s.sent_category.is_some());
    if changed || !sent {
        cat.in_category = cat.current;
        if let Some(s) = p.life_story.as_mut() {
            s.sent_category = Some(cat.current);
        }
        if let Some(conn) = conn {
            let args = cat.current.to_le_bytes().to_vec();
            let mut out = world.resource_mut::<Outbox>();
            rpc::client_rpc(&mut out, conn, id, rpc::UPDATE_RICH_PRESENCE_STATE, args);
        }
    }
    world.entity_mut(e).insert(cat);
}
