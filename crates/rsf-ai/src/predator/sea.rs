//! `JellyfishFSM.InitShared` and `SeaTurtleFSM.InitShared`, after `SwimmingNPCFSM.InitShared`
//! (the caller's). Both start in "Spawning".

use super::{B, Kind, Leaf};
use crate::fsm::mount::DebugMove;
use crate::fsm::{Fsm, Host, StateId, TransId};

#[derive(Debug, Clone, Copy)]
pub struct SeaHandles {
    pub death: TransId,
    pub dead: StateId,
    /// "Spawning", the state `InitShared` starts in.
    pub spawning: StateId,
    pub debug: DebugMove,
}

/// `JellyfishFSM`'s state fields (field, class), as `InitShared`'s record names them.
pub const JELLYFISH_STATES: [(&str, &str); 4] =
    [("drift", "State_Drift"), ("roamWater", "State_RoamWater"), ("deactivate", "State_Deactivate"), ("dead", "State_Dead")];

/// `SeaTurtleFSM`'s state fields (field, class).
pub const SEA_TURTLE_STATES: [(&str, &str); 5] = [
    ("randomIdle", "State_PlayRandomAnimation"),
    ("roamWater", "State_RoamWater"),
    ("flee", "State_Flee"),
    ("deactivate", "State_Deactivate"),
    ("dead", "State_Dead"),
];

fn no_players() -> Leaf {
    Leaf::NoPlayerConnectionsInRange(crate::animal::critter_fsm::NoPlayerConnections::new(10.0))
}

/// port: Rust.Ai.Gen2.SwimmingNPCFSM+Trans_NoPlayerConnectionsInRange.Init — on every one of the
/// graph's instances as `InitShared` adds it.
pub fn init_no_players<H: Host<State = Kind, Leaf = Leaf>>(fsm: &mut Fsm<H>, now: f32) {
    for t in &mut fsm.trans {
        if let crate::fsm::TransKind::Leaf(Leaf::NoPlayerConnectionsInRange(n)) = &mut t.kind {
            n.init(now);
        }
    }
}

/// port: Rust.Ai.Gen2.JellyfishFSM.InitShared
pub fn build_jellyfish<H: Host<State = Kind, Leaf = Leaf>>() -> (Fsm<H>, SeaHandles) {
    let mut f = Fsm::<H>::default();
    let mut b = B(&mut f);
    let drift = b.default_named("State_Drift", Kind::Drift);
    let roam_water = b.default_named("State_RoamWater", Kind::RoamWater);
    let deactivate = b.default_named("State_Deactivate", Kind::Deactivate);
    let dead = b.default_named("State_Dead", Kind::Dead);
    let death = b.triggerable();
    let root = b.named("Root", Kind::Nothing);
    let alive = b.named("Alive", Kind::Nothing);
    let can_drift = b.named("Can drift", Kind::Nothing);
    let spawning = b.named("Spawning", Kind::Nothing);

    b.tick(alive, dead, death);
    b.kids(root, &[alive, dead]);
    let t = b.always();
    b.tick(spawning, drift, t);
    let t = b.not_leaf(no_players());
    b.tick(deactivate, drift, t);
    let t = b.leaf(no_players());
    b.tick(can_drift, deactivate, t);
    b.end(drift, roam_water, None);
    b.end(roam_water, drift, None);
    b.kids(can_drift, &[drift, roam_water]);
    b.kids(alive, &[spawning, deactivate, can_drift]);
    let debug = b.debug_move_to(alive);
    (f, SeaHandles { death, dead, spawning, debug })
}

/// port: Rust.Ai.Gen2.SeaTurtleFSM.InitShared
pub fn build_sea_turtle<H: Host<State = Kind, Leaf = Leaf>>() -> (Fsm<H>, SeaHandles) {
    let mut f = Fsm::<H>::default();
    let mut b = B(&mut f);
    let random_idle = b.default_named("State_PlayRandomAnimation", Kind::PlayRandomAnimation);
    let roam_water = b.default_named("State_RoamWater", Kind::RoamWater);
    let flee = b.default_named("State_Flee", Kind::TurtleFlee);
    let deactivate = b.default_named("State_Deactivate", Kind::Deactivate);
    let dead = b.default_named("State_Dead", Kind::Dead);
    let death = b.triggerable();
    let root = b.named("Root", Kind::Nothing);
    let alive = b.named("Alive", Kind::Nothing);
    let can_flee = b.named("Can flee", Kind::Nothing);
    let spawning = b.named("Spawning", Kind::Nothing);

    b.tick(alive, dead, death);
    b.kids(root, &[alive, dead]);
    let t = b.always();
    b.tick(spawning, random_idle, t);
    let t = b.not_leaf(no_players());
    b.tick(deactivate, random_idle, t);
    let t = b.leaf(no_players());
    b.tick(can_flee, deactivate, t);
    let a = b.leaf(Leaf::RecentlyHurt { threshold: 5.0 });
    let c = b.leaf(Leaf::LoudNoiseNearby);
    let t = b.or(&[a, c]);
    b.tick(can_flee, flee, t);
    b.end(random_idle, roam_water, None);
    b.end(roam_water, random_idle, None);
    b.kids(can_flee, &[random_idle, roam_water]);
    b.end(flee, random_idle, None);
    b.kids(alive, &[spawning, deactivate, can_flee, flee]);
    let debug = b.debug_move_to(alive);
    (f, SeaHandles { death, dead, spawning, debug })
}
