//! `rsf.pins <file>`: what a recording's server rolled with `UnityEngine.Random`, for a replay
//! (docs/net/replay/HOW-IT-WORKS.md § How it works (Pins), which lists every section). `spots`: ore hotspots and tree X markers
//! per owner in spawn order; `world`/`gone`: its population's entities (`populate::pinned`);
//! `gives`/`consumes`: its `note.inv` per action, deciding the coin flips (`ActionGives`);
//! `stream_pins`, `animal::pins`, `combat::pins` and `draws` (`crate::rand`) the rest. A bare
//! list is `spots` alone.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

pub use super::pin_records::{ChildPin, FirePin, GivePin, Pin, WorldPin};

#[derive(Deserialize, Default)]
struct Full {
    #[serde(default)]
    spots: Vec<Pin>,
    #[serde(default)]
    world: Vec<WorldPin>,
    #[serde(default)]
    gone: Vec<u64>,
    #[serde(default)]
    hosted: Vec<ChildPin>,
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
    thrown_bodies: Vec<crate::weapons::body_pins::BodyPin>,
    #[serde(default)]
    fixed_grid: Vec<[f64; 2]>,
    #[serde(default)]
    game_lag: Vec<[f64; 2]>,
    #[serde(default)]
    bradley: Vec<serde_json::Value>,
    #[serde(flatten)]
    inventory: super::inventory_pins::InventoryPins,
    // Gotcha: string keys — `flatten` above buffers the map, and u64 keys then fail to parse.
    #[serde(default)]
    spawns: HashMap<String, Vec<[f32; 4]>>,
    #[serde(default)]
    new_players: HashMap<String, Vec<[f32; 4]>>,
    #[serde(default)]
    hold_clock: bool,
    #[serde(default)]
    live_save: bool,
    #[serde(default)]
    uid_base: Option<u64>,
    #[serde(default)]
    boot: bool,
    #[serde(flatten)]
    combat: crate::combat::pins::CombatPins,
    #[serde(default)]
    missions: Vec<[u64; 3]>,
    #[serde(flatten)]
    vehicles: crate::vehicle::pins::VehiclePins,
    #[serde(flatten)]
    rest: crate::item_physics::rest_pins::RestPins,
    #[serde(default)]
    update_phases_by_user: HashMap<String, Vec<[f64; 2]>>,
    #[serde(default)]
    update_frames_by_user: HashMap<String, Vec<u32>>,
    #[serde(default)]
    subscription_passes_by_user: HashMap<String, Vec<f64>>,
    #[serde(default)]
    group_invokes_by_user: HashMap<String, Vec<[f64; 2]>>,
    #[serde(default)]
    group_switches_by_user: HashMap<String, Vec<f64>>,
    #[serde(default)]
    npcs: Vec<crate::npc::pins::NpcPin>,
    #[serde(default)]
    contacts_phase: Option<f64>,
    #[serde(default)]
    npc_throws: Vec<crate::npc::pins::ThrowPin>,
    #[serde(default)]
    hack_ticks: HashMap<String, Vec<f64>>,
    #[serde(default)]
    clock_ticks: crate::clocks::pins::ClockPins,
    #[serde(flatten)]
    greetings: crate::npc::greeting_pins::GreetingPins,
    #[serde(flatten)]
    teams: crate::teams::pins::TeamPins,
    #[serde(flatten)]
    notify: crate::notify::pins::NotifyPins,
    #[serde(flatten)]
    metabolism: crate::metabolism::pins::MetabolismPins,
    #[serde(flatten)]
    plants: crate::farming::pins::PlantPins,
    #[serde(flatten)]
    chickens: crate::deployable::farm::pins::ChickenPins,
    #[serde(flatten)]
    conveyors: crate::io::industrial::conveyor_frames::ConveyorPins,
    #[serde(flatten)]
    stage_runs: crate::io::grid_stage_run::StageRunPins,
    #[serde(flatten)]
    standing: super::standing::StandingPins,
    #[serde(flatten)]
    warm: crate::entity::warm_cache::WarmPins,
    #[serde(flatten)]
    players: crate::entity::player_pins::PlayerStatePins,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SpawnPins {
    spots: HashMap<u64, VecDeque<Pin>>,
    pub(super) gives: HashMap<u64, VecDeque<Vec<(i32, i32)>>>,
    /// Per client `itemcmd "consume"`, in order: the products vanilla gave.
    pub(super) consumes: VecDeque<Vec<(i32, i32)>>,
    pub world: Vec<WorldPin>,
    pub gone: Vec<u64>,
    /// Unsaved children of saved junk piles alive at the start (tools/replay world.rs `hosted`).
    pub hosted: Vec<ChildPin>,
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
    /// Thrown explosives' falls after their first contact, to rest (`weapons::body_pins`, W4).
    pub thrown_bodies: Vec<crate::weapons::body_pins::BodyPin>,
    /// Where the recording's `FixedUpdate` grid lay on the pins' clock, (seconds, phase) per
    /// moving body (`weapons::body_pins`).
    pub fixed_grid: Vec<[f64; 2]>,
    /// Hitches that set the recording's game clock back while bodies flew: (seconds, lost);
    /// consumed as they pass (`weapons::body_pins::apply_lag`).
    pub game_lag: VecDeque<[f64; 2]>,
    /// Vanilla's Bradley pose records (`events::bradley::pins`), taken at startup.
    pub bradley: Vec<serde_json::Value>,
    pub inventory: super::inventory_pins::InventoryPins,
    /// Per userid, each next `RespawnAt`'s point `[x, y, z, yaw]` (several replayed players;
    /// `rsf.spawnpoint` is one point for everyone).
    spawns: HashMap<u64, VecDeque<[f32; 4]>>,
    /// Per userid, each next `SpawnNewPlayer`'s point (tools/replay `plan::new_player_point`).
    new_players: HashMap<u64, VecDeque<[f32; 4]>>,
    /// The pins' clock waits for the replay's `populate::pinned::start_clock` instead of starting
    /// with the first player in game (a replayed window's players join before it opens).
    pub hold_clock: bool,
    /// The `.sav` is a running vanilla server's state (a botfarm window), not one vanilla loaded:
    /// held entities keep their saved holster visibility (`persist::rehydrate::held`).
    pub live_save: bool,
    /// Vanilla's last net id given when the window opened (the start mark's `uid`).
    pub uid_base: Option<u64>,
    /// `replay bootpins`: the draws start at vanilla's process start, so a loaded save's come first.
    pub boot: bool,
    pub combat: crate::combat::pins::CombatPins,
    /// Vanilla's mission valid states `[provider, mission, canAccept]` (`notify::missions`).
    pub missions: Vec<[u64; 3]>,
    /// Vehicle collisions and mount decisions (`crate::vehicle::pins`).
    pub vehicles: crate::vehicle::pins::VehiclePins,
    /// Bodies vanilla had at rest when the window opened (`item_physics::rest_pins`).
    pub rest: crate::item_physics::rest_pins::RestPins,
    /// Per userid, `[from, phase]` on the pins' clock (`entity::admission`).
    pub update_phases: HashMap<u64, Vec<[f64; 2]>>,
    /// Per userid, the `Time.time` of each frame vanilla admitted its update in (`entity::admission`).
    pub update_frames: HashMap<u64, Vec<f32>>,
    /// Per userid, the frames (pins' clock) vanilla's limited subscription passes sent in
    /// (tools/replay `sub_passes.rs`; `entity::network::update_subscriptions_of`'s tie).
    pub subscription_passes: HashMap<u64, Vec<f64>>,
    /// Per userid, each session's `[join, run]` of its pending group invoke on the pins' clock, in
    /// join order (`entity::group_pins`).
    pub group_invokes: HashMap<u64, Vec<[f64; 2]>>,
    /// Per userid, the pins'-clock starts of vanilla's invoke-run group switches (`entity::group_pins`).
    pub group_switches: HashMap<u64, Vec<f64>>,
    /// The recording's player-type NPCs (`crate::npc`), taken by `animal::puppet::init`.
    pub npcs: Vec<crate::npc::pins::NpcPin>,
    /// A time (pins' clock) vanilla's `RelationshipManager.SendRelationships` ran (`notify::contacts`).
    pub contacts_phase: Option<f64>,
    /// Grenades the NPCs' AI threw (`crate::npc::throws`), taken with `npcs`.
    pub npc_throws: Vec<crate::npc::pins::ThrowPin>,
    /// Per crate uid, when vanilla's `HackProgress` invoke broadcast, pins' clock seconds
    /// (`loot::hackable`).
    pub hack_ticks: HashMap<u64, Vec<f64>>,
    /// World clocks' recorded ticks and their state (`crate::clocks`).
    pub clocks: crate::clocks::pins::ClockPins,
    pub greetings: crate::npc::greeting_pins::GreetingPins,
    pub teams: crate::teams::pins::TeamPins,
    pub notify: crate::notify::pins::NotifyPins,
    pub metabolism: crate::metabolism::pins::MetabolismPins,
    pub plants: crate::farming::pins::PlantPins,
    pub chickens: crate::deployable::farm::pins::ChickenPins,
    pub conveyors: crate::io::industrial::conveyor_frames::ConveyorPins,
    pub stage_runs: crate::io::grid_stage_run::StageRunPins,
    pub standing: super::standing::StandingPins,
    /// Caches vanilla held from before the capture (`entity::warm_cache`).
    pub warm: crate::entity::warm_cache::WarmPins,
    /// Players' state from earlier sessions (`entity::player_pins`).
    pub players: crate::entity::player_pins::PlayerStatePins,
}

pub use super::action_pins::{
    ActionGives, action_win, begin_action, end_action, pinned_win, take_consume,
};

fn by_user<T>(m: HashMap<String, T>) -> Result<HashMap<u64, T>, String> {
    m.into_iter()
        .map(|(k, v)| k.parse().map(|u| (u, v)).map_err(|e| format!("userid {k:?}: {e}")))
        .collect()
}

impl SpawnPins {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let err = |e: serde_json::Error| format!("{}: {e}", path.display());
        // Not an untagged enum: that buffers the whole file (tens of MB) before parsing it.
        let f = if text.trim_start().starts_with('[') {
            Full { spots: serde_json::from_str(&text).map_err(err)?, ..Default::default() }
        } else {
            serde_json::from_str(&text).map_err(err)?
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
            hosted: f.hosted,
            launches: f.launches.into(),
            fireballs: f.fireballs,
            draws: f.draws,
            animals: f.animals,
            stream: f.stream,
            bodies: f.bodies,
            thrown_bodies: f.thrown_bodies,
            fixed_grid: f.fixed_grid,
            game_lag: f.game_lag.into(),
            bradley: f.bradley,
            inventory: f.inventory,
            spawns: by_user(f.spawns)?.into_iter().map(|(u, v)| (u, v.into())).collect(),
            new_players: by_user(f.new_players)?.into_iter().map(|(u, v)| (u, v.into())).collect(),
            hold_clock: f.hold_clock,
            live_save: f.live_save,
            uid_base: f.uid_base,
            boot: f.boot,
            combat: f.combat,
            missions: f.missions,
            vehicles: f.vehicles,
            rest: f.rest,
            update_phases: by_user(f.update_phases_by_user)?,
            update_frames: by_user(f.update_frames_by_user)?.into_iter().map(|(u, v)| (u, v.into_iter().map(f32::from_bits).collect())).collect(),
            subscription_passes: by_user(f.subscription_passes_by_user)?,
            group_invokes: by_user(f.group_invokes_by_user)?,
            group_switches: by_user(f.group_switches_by_user)?,
            npcs: f.npcs,
            contacts_phase: f.contacts_phase,
            npc_throws: f.npc_throws,
            hack_ticks: by_user(f.hack_ticks)?,
            clocks: f.clock_ticks,
            greetings: f.greetings,
            teams: f.teams,
            notify: f.notify,
            metabolism: f.metabolism,
            plants: f.plants,
            chickens: f.chickens,
            conveyors: f.conveyors,
            stage_runs: f.stage_runs,
            standing: f.standing,
            warm: f.warm,
            players: f.players,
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

    /// `userid`'s next pinned `SpawnNewPlayer` point, consumed.
    pub fn take_new_player(&mut self, userid: u64) -> Option<[f32; 4]> {
        self.new_players.get_mut(&userid)?.pop_front()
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
