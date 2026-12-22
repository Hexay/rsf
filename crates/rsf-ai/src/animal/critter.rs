//! `CritterAnimalFSM.InitShared`: the rabbit/squirrel/frog/crabs graph (Rabbit/Squirrel/CrabsFSM
//! add nothing, FrogFSM overrides `idle`). Guards in vanilla's add order. Only the
//! `patrol.Enabled == false` branch: no critter prefab enables it (npc42 capture, `patrol.Enabled`).

use super::critter_fsm::{IdleState, critter_idle};
use super::{Kind, Leaf};
use crate::fsm::{Fsm, Host, StateId, TransId, TransKind};
use crate::math::V3;

/// The FSM's own fields (`Trans_IsInterestingLocationInRange`'s, as the class declares them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CritterParams {
    pub search_radius: f32,
    /// `TerrainTopology.Enum` Field | Forest | Forestside.
    pub interest_topology: i32,
    pub timeout_after_interest: f32,
    /// The class's `idle` override.
    pub idle: IdleState,
}

impl Default for CritterParams {
    fn default() -> Self {
        Self { search_radius: 10.0, interest_topology: 0x1 | 0x20 | 0x40, timeout_after_interest: 60.0, idle: critter_idle() }
    }
}

/// `CritterAnimalFSM.InterestedLocation` / `TimeSinceLastInterest` (`Time.time` it was zeroed).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mind {
    pub location: Option<V3>,
    pub last_interest: f32,
}

/// `CritterAnimal.lastLoudNoise` (`ServerInit` sets it to 100).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hearing {
    pub last_loud_noise: crate::timer::TimeSince,
}

impl Hearing {
    /// port: Rust.Ai.Gen2.CritterAnimal.ServerInit — after `base.ServerInit()` (the host's).
    pub fn server_init(now: f32) -> Self {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimal.ServerInit");
        let mut h = Self::default();
        h.last_loud_noise.set(now, 100.0);
        h
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.get_RecentlyHeardLoudNoise
    pub fn recently_heard_loud_noise(&self, now: f32) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimal.get_RecentlyHeardLoudNoise");
        self.last_loud_noise.get(now) < 10.0
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.OnHeardNoise
    pub fn on_heard_noise(&mut self, now: f32, intensity: crate::noise::Intensity) {
        if intensity >= crate::noise::Intensity::Medium {
            self.last_loud_noise.set(now, 0.0);
        }
    }
}

/// The states' names: vanilla's `FSMStateBase.Name` (an empty serialized `_Name` falls back to the
/// class name: tool5's watch shows `PlayRandomAnimation`); the containers' are InitShared's.
pub mod names {
    pub const WAIT: &str = "WaitForNavMesh";
    pub const IDLE: &str = "PlayRandomAnimation";
    /// FrogFSM's `stopIdle`.
    pub const STOP_IDLE: &str = "Idle";
    pub const ROAM: &str = "Roam";
    pub const FLEE: &str = "Flee";
    pub const STARTLE: &str = "Startle";
    pub const DEACTIVATE: &str = "Deactivate";
    pub const DEAD: &str = "Dead";
    pub const INTERESTED: &str = "Interested";
}

/// The guards the host fires from outside the tick.
#[derive(Debug, Clone, Copy)]
pub struct CritterHandles {
    /// `DeathTrans` (`OnDied`, payload = the hit).
    pub death: TransId,
    pub dead: StateId,
}

fn leaf<H: Host<Leaf = Leaf>>(f: &mut Fsm<H>, l: Leaf) -> TransId {
    f.guard(TransKind::Leaf(l))
}

fn no_players<H: Host<Leaf = Leaf>>(f: &mut Fsm<H>) -> TransId {
    leaf(f, Leaf::no_players())
}

fn hurt_or_noise<H: Host<Leaf = Leaf>>(f: &mut Fsm<H>) -> TransId {
    let hurt = leaf(f, Leaf::RecentlyHurt { threshold: 5.0 });
    let noise = leaf(f, Leaf::LoudNoiseNearby);
    f.or(&[hurt, noise])
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM.InitShared
/// Builds the graph; the caller then runs [`start`].
pub fn build<H: Host<State = Kind, Leaf = Leaf>>(p: &CritterParams) -> (Fsm<H>, CritterHandles) {
    use names::*;
    let mut f = Fsm::<H>::default();
    let idle = match p.idle {
        IdleState::RandomIdle => f.state(IDLE, Kind::RandomIdle),
        IdleState::StopIdle => f.state(STOP_IDLE, Kind::StopIdle),
    };
    let roam = f.state(ROAM, Kind::Roam);
    let flee = f.state(FLEE, Kind::Flee);
    let startle = f.state(STARTLE, Kind::Startle);
    let deactivate = f.state(DEACTIVATE, Kind::Deactivate);
    let dead = f.state(DEAD, Kind::Dead);
    let interest = leaf(&mut f, Leaf::IsInterestingLocationInRange { search_radius: p.search_radius, topology: p.interest_topology, timeout: p.timeout_after_interest });
    let interested = f.state(INTERESTED, Kind::Interested);
    let death = f.guard(TransKind::Triggerable { triggered: false, param: None });
    let root = f.state("Root", Kind::Nothing);
    let alive = f.state("Alive", Kind::Nothing);
    let wait = f.state(WAIT, Kind::Nothing);
    let can_flee = f.state("Can flee", Kind::Nothing);
    let can_follow = f.state("Can follow", Kind::Nothing);

    f.tick_to(alive, dead, death);
    f.children(root, &[alive, dead]);

    let ready = leaf(&mut f, Leaf::IsNavmeshReady);
    f.tick_to(wait, deactivate, ready);
    let t = no_players(&mut f);
    let t = f.not(t);
    f.tick_to(deactivate, idle, t);
    let t = no_players(&mut f);
    f.tick_to(can_flee, deactivate, t);
    let t = hurt_or_noise(&mut f);
    f.tick_to(can_flee, flee, t);
    let t = leaf(&mut f, Leaf::HasTarget);
    f.tick_to(can_flee, startle, t);
    f.end_to(idle, interested, Some(interest));
    f.end_to(idle, roam, None);
    f.end_to(interested, idle, None);
    f.end_to(roam, idle, None);
    f.children(can_follow, &[idle, interested, roam]);
    f.end_to(flee, idle, None);
    let t = hurt_or_noise(&mut f);
    f.tick_to(startle, flee, t);
    f.end_to(startle, idle, None);
    f.children(can_flee, &[can_follow, flee, startle]);
    f.children(alive, &[wait, deactivate, can_flee]);
    // RegisterDebugMoveTo(Alive): an admin-only state whose guard never fires unprompted
    let debug = f.state("DebugMoveTo", Kind::Nothing);
    f.children(alive, &[debug]);
    let t = f.guard(TransKind::Triggerable { triggered: false, param: None });
    f.tick_to(alive, debug, t);
    (f, CritterHandles { death, dead })
}

/// `SetState(WaitForNavMesh)` + `SetFsmActive(true)`, the end of `InitShared`.
pub fn start<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, host: &mut H) {
    if let Some(w) = f.find(names::WAIT) {
        f.set_state(host, w, H::Payload::default(), None);
    }
    f.set_active(true);
}
