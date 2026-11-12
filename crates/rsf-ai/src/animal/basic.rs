//! `BasicAnimalFsm.InitShared`: the bear/polar bear/boar/stag/chicken graph, guards in vanilla's
//! add order (that order is evaluation order and `OnStateEnter` draw order).

use super::{Kind, Leaf};
use crate::fsm::{Fsm, Host, StateId, TransId, TransKind};

/// The FSM's serialized fields (prefab values; defaults as the class declares them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BasicParams {
    pub attack_range: f32,
    pub attack_offset: [f32; 3],
    pub attack_interval: f32,
    pub chase_give_up: f32,
    pub cooldown: f32,
    pub flee_below: f32,
    pub sleep_chance: f32,
}

impl Default for BasicParams {
    fn default() -> Self {
        Self {
            attack_range: 2.0,
            attack_offset: [0.0; 3],
            attack_interval: 1.5,
            chase_give_up: 20.0,
            cooldown: 5.0,
            flee_below: 0.3,
            sleep_chance: 0.05,
        }
    }
}

/// The guards the host fires from outside the tick.
#[derive(Debug, Clone, Copy)]
pub struct BasicHandles {
    /// `DeathTrans` (`OnDied`, payload = the hit).
    pub death: TransId,
    /// `AttackedTrans` (`Hurt` by a targetable attacker).
    pub attacked: TransId,
    /// `EncounterEndTrans` (`NPCEncounterTimer.onShouldGiveUp`).
    pub encounter_end: TransId,
    pub dead: StateId,
}

fn leaf<H: Host<Leaf = Leaf>>(f: &mut Fsm<H>, l: Leaf) -> TransId {
    f.guard(TransKind::Leaf(l))
}

fn slow<H: Host<Leaf = Leaf>>(f: &mut Fsm<H>, l: Leaf) -> TransId {
    f.guard(TransKind::Slow { leaf: l, cached: false, last: None })
}

fn triggerable<H: Host<Leaf = Leaf>>(f: &mut Fsm<H>) -> TransId {
    f.guard(TransKind::Triggerable { triggered: false, param: None })
}

/// port: Rust.Ai.Gen2.BasicAnimalFsm.InitShared
/// Builds the graph; the caller then `set_state(WaitForNavmesh)` and `set_active(true)` (see [`start`]).
pub fn build<H: Host<State = Kind, Leaf = Leaf>>(p: &BasicParams) -> (Fsm<H>, BasicHandles) {
    let mut f = Fsm::<H>::default();
    let wait = f.state("WaitForNavmesh", Kind::Nothing);
    let cooldown = f.state("Cooldown", Kind::Nothing);
    let roam = f.state("Roam", Kind::Roam);
    let idle = f.state("Idle", Kind::Idle);
    let sleep = f.state("Sleep", Kind::Sleep);
    let chase = f.state("Chase", Kind::Chase);
    let attack = f.state("Attack", Kind::Attack);
    let flee = f.state("Flee", Kind::Flee);
    let dead = f.state("Dead", Kind::Dead);
    let death = triggerable(&mut f);
    let attacked = f.guard(TransKind::TriggeredWithin { window: 1.0, last: None });
    let encounter_end = triggerable(&mut f);
    let in_range = leaf(&mut f, Leaf::TargetInRange { range: p.attack_range, offset: p.attack_offset });
    let cool = f.guard(TransKind::Cooldown { cooldown: p.attack_interval, only_when_started: false, last: None });
    let range_cool = f.and(&[in_range, cool]);
    let straight = leaf(&mut f, Leaf::HasStraightPathToTarget);
    let to_attack = f.and(&[range_cool, straight]);
    let root = f.state("Root", Kind::Nothing);
    let alive = f.state("Alive", Kind::Nothing);
    let on_nav = f.state("OnNavmesh", Kind::Nothing);
    let passive = f.state("Passive", Kind::Nothing);
    let combat = f.state("Combat", Kind::Nothing);

    f.tick_to(alive, dead, death);
    let ready = leaf(&mut f, Leaf::IsNavmeshReady);
    f.tick_to(wait, roam, ready);
    let not_ready = leaf(&mut f, Leaf::IsNavmeshReady);
    let not_ready = f.not(not_ready);
    f.tick_to(on_nav, wait, not_ready);

    let afraid = leaf(&mut f, Leaf::IsAfraidOfTarget);
    let has = leaf(&mut f, Leaf::HasTarget);
    let t = f.and(&[afraid, has]);
    f.tick_to(passive, flee, t);
    let has = leaf(&mut f, Leaf::HasTarget);
    let wet = slow(&mut f, Leaf::IsInWater { min_depth: 1.0 });
    let dry = f.not(wet);
    let twet = leaf(&mut f, Leaf::IsTargetInWater);
    let tdry = f.not(twet);
    let t = f.and(&[has, dry, tdry]);
    f.tick_to(passive, chase, t);

    let t = f.guard(TransKind::Dead);
    f.fail_to(roam, dead, Some(t));
    let t = f.guard(TransKind::RandomChance { chance: p.sleep_chance, triggered: false });
    f.end_to(roam, sleep, Some(t));
    f.end_to(roam, idle, None);
    f.end_to(sleep, roam, None);
    f.end_to(idle, roam, None);
    f.children(passive, &[roam, sleep, idle]);

    let has = leaf(&mut f, Leaf::HasTarget);
    let no_target = f.not(has);
    f.tick_to(combat, cooldown, no_target);
    f.tick_to(combat, flee, encounter_end);
    let t = leaf(&mut f, Leaf::IsHealthBelow { fraction: p.flee_below });
    f.tick_to(combat, flee, t);
    let t = leaf(&mut f, Leaf::TargetIsInSafeZone);
    f.tick_to(combat, flee, t);
    let wet = slow(&mut f, Leaf::IsInWater { min_depth: 1.0 });
    let twet = leaf(&mut f, Leaf::IsTargetInWater);
    let t = f.or(&[wet, twet]);
    f.tick_to(combat, flee, t);

    f.tick_to(chase, attack, to_attack);
    let t = f.guard(TransKind::ElapsedTime { duration: f64::from(p.chase_give_up), start: 0.0 });
    f.tick_to(chase, cooldown, t);
    let reach = slow(&mut f, Leaf::CanReachTarget);
    let unreachable = f.not(reach);
    f.tick_to(chase, flee, unreachable);
    f.fail_to(chase, flee, None);
    f.end_to(attack, chase, None);
    f.children(combat, &[chase, attack]);

    let afraid = leaf(&mut f, Leaf::IsAfraidOfTarget);
    let has = leaf(&mut f, Leaf::HasTarget);
    let t = f.and(&[afraid, has]);
    f.tick_to(cooldown, flee, t);
    f.tick_to(cooldown, chase, attacked);
    let t = f.guard(TransKind::ElapsedTime { duration: f64::from(p.cooldown), start: 0.0 });
    f.tick_to(cooldown, roam, t);

    let has = leaf(&mut f, Leaf::HasTarget);
    let reach = slow(&mut f, Leaf::CanReachTarget);
    let wet = slow(&mut f, Leaf::IsInWater { min_depth: 1.0 });
    let dry = f.not(wet);
    let twet = leaf(&mut f, Leaf::IsTargetInWater);
    let tdry = f.not(twet);
    let t = f.and(&[has, reach, dry, tdry]);
    f.fail_to(flee, chase, Some(t));
    f.end_to(flee, roam, None);

    f.children(on_nav, &[passive, combat, cooldown, flee]);
    f.children(alive, &[wait, on_nav]);
    f.children(root, &[alive, dead]);
    // RegisterDebugMoveTo(Alive): an admin-only state whose guard never fires unprompted
    let debug = f.state("DebugMoveTo", Kind::Nothing);
    f.children(alive, &[debug]);
    let t = triggerable(&mut f);
    f.tick_to(alive, debug, t);
    (f, BasicHandles { death, attacked, encounter_end, dead })
}

/// `SetState(WaitForNavmesh)` + `SetFsmActive(true)`, the end of `InitShared`.
pub fn start<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, host: &mut H) {
    if let Some(w) = f.find("WaitForNavmesh") {
        f.set_state(host, w, H::Payload::default(), None);
    }
    f.set_active(true);
}
