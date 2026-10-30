//! `rsf.pins <file>`: what a recording's server rolled with `UnityEngine.Random`, for a replay
//! (docs/net/REPLAY.md). `spots`: bonus-spot poses per owner in spawn order — ore hotspots and tree
//! X markers (OreResourceEntity.SpawnBonusSpot, TreeMarkerData.GetNearbyPoint). `world`: the
//! entities its spawn populations placed, with their net ids, which replace ours
//! (`populate::pinned`); `gone`: saved uids it had destroyed; `gives`: its `note.inv` per client
//! action on a node, which decide the coin flips (`ActionGives`); `consumes`, `launches` and
//! `fireballs` likewise for food products, launcher aim cones and impact fireballs (`lookups`,
//! `despawns` and `impacts`: `stream_pins`), read off
//! snapshots for recordings without `draws`: vanilla's Random.State around each call of a curated
//! method (`crate::rand`); `animals`: what its animals did (`crate::animal::pins`); `spawns`,
//! `inventory_ticks_by_user` and `hold_clock` for several replayed players. A bare list is
//! `spots` alone.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

use crate::math::Vec3;

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Pin {
    /// The ore node or tree the spot belongs to.
    pub node: u64,
    pub pos: [f32; 3],
    /// Euler degrees, as networked.
    pub rot: [f32; 3],
}

fn vec3(a: [f32; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

impl Pin {
    pub fn pose(&self) -> (Vec3, Vec3) {
        (vec3(self.pos), vec3(self.rot))
    }
}

/// A population-spawned entity of the recording, spawned with its net id.
#[derive(Debug, Clone, Deserialize)]
pub struct WorldPin {
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// Seconds after the first player's FinishLoading; `None`: at startup.
    #[serde(default)]
    pub at: Option<f64>,
    /// A junkpile's `SinkAndDestroy`, on the same clock: its `TimeOut` jitter is rolled.
    #[serde(default)]
    pub sink: Option<f64>,
    /// The uids its spawn groups held at the sink.
    #[serde(default)]
    pub sink_group: Vec<u64>,
}

impl WorldPin {
    pub fn pose(&self) -> (Vec3, Vec3) {
        (vec3(self.pos), vec3(self.rot))
    }
}

/// What the recording's server gave (`note.inv` itemid, amount) in reply to one client action
/// on `node` — a PlayerAttack naming it as `hitID`, or a Pickup of it.
#[derive(Debug, Clone, Deserialize)]
pub struct GivePin {
    pub node: u64,
    pub items: Vec<[i32; 2]>,
}

/// A `FireBall` the recording spawned: its spawn position (which impact it came from), when its
/// `Think` first found it stationary and where (rest), and its lifetime — its rolls.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct FirePin {
    pub pos: [f32; 3],
    /// Seconds after spawn; `None`: never at rest in the recording.
    #[serde(default)]
    pub rest_after: Option<f32>,
    #[serde(default)]
    pub rest: Option<[f32; 3]>,
    /// Seconds from spawn to its destroy; `None`: outlived the recording.
    #[serde(default)]
    pub life: Option<f32>,
}

#[derive(Deserialize, Default)]
struct Full {
    #[serde(default)]
    spots: Vec<Pin>,
    #[serde(default)]
    world: Vec<WorldPin>,
    #[serde(default)]
    gone: Vec<u64>,
    #[serde(default)]
    gives: Vec<GivePin>,
    #[serde(default)]
    consumes: Vec<Vec<[i32; 2]>>,
    #[serde(default)]
    launches: Vec<[f32; 3]>,
    #[serde(default)]
    fireballs: Option<Vec<FirePin>>,
    #[serde(default)]
    draws: HashMap<String, Vec<[u32; 8]>>,
    #[serde(default)]
    animals: crate::animal::pins::AnimalPins,
    #[serde(flatten)]
    stream: super::stream_pins::StreamPins,
    #[serde(default)]
    bodies: Vec<crate::weapons::body_pins::BodyPin>,
    #[serde(default)]
    fixed_grid: Vec<[f64; 2]>,
    #[serde(default)]
    inventory_ticks: Vec<f64>,
    // Gotcha: string keys — `flatten` above buffers the map, and u64 keys then fail to parse.
    #[serde(default)]
    inventory_ticks_by_user: HashMap<String, Vec<f64>>,
    #[serde(default)]
    spawns: HashMap<String, Vec<[f32; 4]>>,
    #[serde(default)]
    hold_clock: bool,
    #[serde(default)]
    live_save: bool,
    #[serde(flatten)]
    combat: crate::combat::pins::CombatPins,
    #[serde(default)]
    missions: Vec<[u64; 3]>,
    #[serde(flatten)]
    vehicles: crate::vehicle::pins::VehiclePins,
    #[serde(default)]
    contacts_phase: Option<f64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum File {
    Spots(Vec<Pin>),
    Full(Box<Full>),
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SpawnPins {
    spots: HashMap<u64, VecDeque<Pin>>,
    gives: HashMap<u64, VecDeque<Vec<(i32, i32)>>>,
    /// Per client `itemcmd "consume"`, in order: the products vanilla gave.
    consumes: VecDeque<Vec<(i32, i32)>>,
    pub world: Vec<WorldPin>,
    pub gone: Vec<u64>,
    /// Each launched server projectile's spawn rotation (euler degrees), in launch order: the
    /// recording's `AimConeUtil` draw (see `weapons::launcher`).
    launches: VecDeque<[f32; 3]>,
    /// The recording's fireballs not yet matched to an impact of ours; `Some` (even empty) means
    /// impact spawns are pinned: no fireball without a match (see `weapons::fireball`).
    pub fireballs: Option<Vec<FirePin>>,
    /// Vanilla's Random.State per call of each site, for `rand::Draws` (taken at startup).
    pub draws: HashMap<String, Vec<[u32; 8]>>,
    /// The recording's animals (`crate::animal::puppet`), taken at startup.
    pub animals: crate::animal::pins::AnimalPins,
    /// Effect variants and despawn times read off the recording's stream.
    pub stream: super::stream_pins::StreamPins,
    /// Falls of explosives knocked loose, after their first contact (`weapons::body_pins`).
    pub bodies: Vec<crate::weapons::body_pins::BodyPin>,
    /// Where the recording's `FixedUpdate` grid lay on the pins' clock, (seconds, phase) per
    /// moving body (`weapons::body_pins`).
    pub fixed_grid: Vec<[f64; 2]>,
    /// When vanilla's `InventoryUpdate` ran, pin-clock seconds (`entity::inventory`).
    pub inventory_ticks: Vec<f64>,
    /// The same per player (userid), when several replayed players are pinned.
    pub inventory_ticks_by_user: HashMap<u64, Vec<f64>>,
    /// Per userid, each next `RespawnAt`'s point `[x, y, z, yaw]` (several replayed players;
    /// `rsf.spawnpoint` is one point for everyone).
    spawns: HashMap<u64, VecDeque<[f32; 4]>>,
    /// The pins' clock waits for the replay's `populate::pinned::start_clock` instead of starting
    /// with the first player in game (a replayed window's players join before it opens).
    pub hold_clock: bool,
    /// The `.sav` is a running vanilla server's state (a botfarm window), not one vanilla loaded:
    /// held entities keep their saved holster visibility (`persist::rehydrate::held`).
    pub live_save: bool,
    pub combat: crate::combat::pins::CombatPins,
    /// Vanilla's mission valid states `[provider, mission, canAccept]` (`notify::missions`).
    pub missions: Vec<[u64; 3]>,
    /// Vehicle collisions and mount decisions (`crate::vehicle::pins`).
    pub vehicles: crate::vehicle::pins::VehiclePins,
    /// A time (pins' clock) vanilla's `RelationshipManager.SendRelationships` ran (`notify::contacts`).
    pub contacts_phase: Option<f64>,
}

/// The recording's products for the next `itemcmd "consume"`, consumed; `None` when unpinned.
pub fn take_consume(world: &mut bevy_ecs::world::World) -> Option<Vec<(i32, i32)>> {
    world.get_resource_mut::<SpawnPins>()?.consumes.pop_front()
}

/// The recording's `note.inv` for the client action being handled, when pinned: the coin flips
/// it decided with `UnityEngine.Random` are read off it (see `pinned_win`).
#[derive(Resource, Debug, Clone, Default)]
pub struct ActionGives(Option<Vec<(i32, i32)>>);

impl ActionGives {
    pub fn pinned(&self) -> Option<&[(i32, i32)]> {
        self.0.as_deref()
    }
}

/// A roll that awards `amount` of `itemid` or nothing: won iff the recording gave exactly that
/// in this action; `None` when unpinned.
pub fn pinned_win(gives: Option<&[(i32, i32)]>, itemid: i32, amount: i32) -> Option<bool> {
    gives.map(|g| g.contains(&(itemid, amount)))
}

/// `pinned_win` for the action in flight.
pub fn action_win(world: &bevy_ecs::world::World, itemid: i32, amount: i32) -> Option<bool> {
    pinned_win(world.get_resource::<ActionGives>().and_then(ActionGives::pinned), itemid, amount)
}

/// Starts a client action on `node`: its pinned gives, consumed, become the `ActionGives`.
pub fn begin_action(world: &mut bevy_ecs::world::World, node: u64) {
    let gives = world
        .get_resource_mut::<SpawnPins>()
        .and_then(|mut p| p.gives.get_mut(&node)?.pop_front());
    world.insert_resource(ActionGives(gives));
}

pub fn end_action(world: &mut bevy_ecs::world::World) {
    world.insert_resource(ActionGives(None));
}

fn by_user<T>(m: HashMap<String, T>) -> Result<HashMap<u64, T>, String> {
    m.into_iter()
        .map(|(k, v)| k.parse().map(|u| (u, v)).map_err(|e| format!("userid {k:?}: {e}")))
        .collect()
}

impl SpawnPins {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file: File =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let f = match file {
            File::Spots(spots) => Full { spots, ..Default::default() },
            File::Full(f) => *f,
        };
        let consumes = f
            .consumes
            .into_iter()
            .map(|g| g.iter().map(|&[i, a]| (i, a)).collect())
            .collect();
        let mut spots: HashMap<u64, VecDeque<Pin>> = HashMap::new();
        for p in f.spots {
            spots.entry(p.node).or_default().push_back(p);
        }
        let mut gives: HashMap<u64, VecDeque<Vec<(i32, i32)>>> = HashMap::new();
        for g in f.gives {
            let items = g.items.iter().map(|&[i, a]| (i, a)).collect();
            gives.entry(g.node).or_default().push_back(items);
        }
        Ok(Self {
            spots,
            gives,
            consumes,
            world: f.world,
            gone: f.gone,
            launches: f.launches.into(),
            fireballs: f.fireballs,
            draws: f.draws,
            animals: f.animals,
            stream: f.stream,
            bodies: f.bodies,
            fixed_grid: f.fixed_grid,
            inventory_ticks: f.inventory_ticks,
            inventory_ticks_by_user: by_user(f.inventory_ticks_by_user)?,
            spawns: by_user(f.spawns)?.into_iter().map(|(u, v)| (u, v.into())).collect(),
            hold_clock: f.hold_clock,
            live_save: f.live_save,
            combat: f.combat,
            missions: f.missions,
            vehicles: f.vehicles,
            contacts_phase: f.contacts_phase,
        })
    }

    /// The pinned point of `userid`'s next `RespawnAt`.
    pub fn spawn_of(&self, userid: u64) -> Option<[f32; 4]> {
        self.spawns.get(&userid)?.front().copied()
    }

    /// `userid`'s next `RespawnAt` happened: its pinned point is used up.
    pub fn spawned(&mut self, userid: u64) {
        if let Some(q) = self.spawns.get_mut(&userid) {
            q.pop_front();
        }
    }

    /// The `InventoryUpdate` runs pinned for `userid`.
    pub fn inventory_ticks_of(&self, userid: u64) -> &[f64] {
        self.inventory_ticks_by_user.get(&userid).unwrap_or(&self.inventory_ticks)
    }

    /// The next pinned launch rotation, consumed.
    pub fn take_launch(&mut self) -> Option<[f32; 3]> {
        self.launches.pop_front()
    }

    /// The next pinned spot of `node`, consumed.
    pub fn take(&mut self, node: u64) -> Option<Pin> {
        self.spots.get_mut(&node)?.pop_front()
    }

    /// The recording's world replaces the spawn populations' rolls.
    pub fn pins_world(&self) -> bool {
        !self.world.is_empty() || !self.gone.is_empty() || self.hold_clock
    }
}
