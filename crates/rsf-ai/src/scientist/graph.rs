//! `Scientist2FSM.InitShared` (the shotgun's and the heavy's in their own modules): guards in vanilla's
//! add order; shared guard instances are one `TransId` (their cooldowns and caches are shared, as
//! vanilla's objects are).

mod heavy;
mod shotgun;

use super::{Kind, Leaf, Voiceline};
use crate::fsm::{Fsm, Host, StateId, TransId, TransKind};

/// The FSM component of a `ScientistNPC2` prefab.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Class {
    /// `Scientist2FSM`.
    #[default]
    Plain,
    /// `Scientist2FSM_Shotgun`.
    Shotgun,
    /// `Scientist2FSM_Heavy`.
    Heavy,
}

/// The guards the host fires from outside the tick.
#[derive(Debug, Clone, Copy)]
pub struct Handles {
    /// `HurtTrans` (`Hurt`, payload = the hit).
    pub hurt: TransId,
    /// `DeathTrans` (`OnDied`).
    pub death: TransId,
    /// `RushPositionTrans` (`NpcPushHelper`) and `SearchTrans` (`State_Search`): both look for a
    /// `Scientist2FSM`, so nothing fires the shotgun's or the heavy's.
    pub rush: Option<TransId>,
    pub search: Option<TransId>,
    pub dead: StateId,
}

struct B<'a, H: Host<Leaf = Leaf>>(&'a mut Fsm<H>);

impl<H: Host<State = Kind, Leaf = Leaf>> B<'_, H> {
    fn leaf(&mut self, l: Leaf) -> TransId {
        self.0.guard(TransKind::Leaf(l))
    }
    fn not_leaf(&mut self, l: Leaf) -> TransId {
        let t = self.leaf(l);
        self.0.not(t)
    }
    /// `a & b & c …`: left-nested binary `Trans_And`s, as the operator builds them.
    fn and(&mut self, parts: &[TransId]) -> TransId {
        parts[1..].iter().fold(parts[0], |acc, &p| self.0.and(&[acc, p]))
    }
    fn or(&mut self, parts: &[TransId]) -> TransId {
        parts[1..].iter().fold(parts[0], |acc, &p| self.0.or(&[acc, p]))
    }
    fn cooldown(&mut self, s: f32) -> TransId {
        self.0.guard(TransKind::Cooldown { cooldown: s, only_when_started: false, last: None })
    }
    fn elapsed(&mut self, min: f64, max: f64) -> TransId {
        self.0.guard(TransKind::ElapsedTimeRandomized { min, max, duration: 0.0, start: 0.0 })
    }
    fn chance(&mut self, c: f32) -> TransId {
        self.0.guard(TransKind::RandomChance { chance: c, triggered: false })
    }
    fn triggerable(&mut self) -> TransId {
        self.0.guard(TransKind::Triggerable { triggered: false, param: None })
    }
    fn slow(&mut self, leaf: Leaf) -> TransId {
        self.0.guard(TransKind::Slow { leaf, cached: false, last: None })
    }
    /// The walk between Patrol and Idle every graph has.
    fn roam(&mut self, patrol: StateId, idle: StateId, dead: StateId) {
        let t = self.0.guard(TransKind::Dead);
        self.0.fail_to(patrol, dead, Some(t));
        self.0.end_to(patrol, idle, None);
        let t = self.elapsed(1.0, 10.0);
        self.0.tick_to(idle, patrol, t);
    }
    /// `RegisterDebugMoveTo(alive)`.
    fn debug_move(&mut self, alive: StateId) {
        let debug = self.0.state("DebugMoveTo", Kind::Nothing);
        self.0.children(alive, &[debug]);
        let t = self.triggerable();
        self.0.tick_to(alive, debug, t);
    }
}

/// `InitShared` of `class`; [`start`] then enters `WaitForNavMesh` and activates it.
pub fn build<H: Host<State = Kind, Leaf = Leaf>>(class: Class) -> (Fsm<H>, Handles) {
    match class {
        Class::Plain => plain(),
        Class::Shotgun => shotgun::build(),
        Class::Heavy => heavy::build(),
    }
}

/// port: Rust.Ai.Gen2.Scientist2FSM.InitShared
fn plain<H: Host<State = Kind, Leaf = Leaf>>() -> (Fsm<H>, Handles) {
    let mut f = Fsm::<H>::default();
    // names as scientist2.prefab serializes them (deepsea-npc32 state enters)
    let idle = f.state("Idle", Kind::PatrolIdle);
    let patrol = f.state("Patrol", Kind::Patrol);
    let search = f.state("Search", Kind::Search { predict: false, looping: true });
    let chase = f.state("ScientistRush", Kind::Rush);
    let dead = f.state("ScientistDead", Kind::Dead);
    let dog = f.state("DogFight", Kind::DogFight);
    let hide = f.state("MoveToCoverHiddenFromTarget", Kind::GoHide);
    let pop = f.state("MoveToPointWithLosOnTarget", Kind::PopOut);
    let cover = f.state("StayInCover", Kind::StayInCover);
    let surprised = f.state("ScientistSurprised", Kind::Surprised);
    let flank = f.state("Flank", Kind::Flank);
    let nade = f.state("ThrowGrenade", Kind::ThrowGrenade);
    let scripted = f.state("ScriptedNade", Kind::ScriptedNade);
    let wait = f.state("WaitForNavMesh", Kind::Nothing);
    let mut b = B(&mut f);
    let hurt = b.0.guard(TransKind::Triggerable { triggered: false, param: None });
    let death = b.triggerable();
    let rush = b.triggerable();
    let search_t = b.triggerable();
    let root = b.0.state("Root", Kind::Nothing);
    let alive = b.0.state("Alive", Kind::Nothing);
    let on_nav = b.0.state("OnNavmesh", Kind::Nothing);
    let no_target = b.0.state("No target", Kind::Nothing);
    let has_target = b.0.state("Has target", Kind::Nothing);
    let searching = b.0.state("Searching", Kind::Nothing);
    let ready = b.0.state("Ready to assist rush", Kind::Nothing);
    let grenade = b.0.state("Looking for grenade opportunities", Kind::Nothing);
    let past_lkp = b.0.state("SearchPastLKP", Kind::Search { predict: true, looping: false });

    let not_reload = b.not_leaf(Leaf::IsReloading);
    let reload = b.leaf(Leaf::IsReloading);
    let see = b.leaf(Leaf::CanSeeTarget);
    let not_see = b.not_leaf(Leaf::CanSeeTarget);
    let lkp50 = b.leaf(Leaf::TargetLkpInRange { range: 50.0 });
    let zone = b.leaf(Leaf::IsTargetLkpInOurZone);
    let lkp_zone = b.and(&[lkp50, zone]);
    let far = b.not_leaf(Leaf::TargetLkpInRange { range: 50.0 });
    let other_zone = b.not_leaf(Leaf::IsTargetLkpInOurZone);
    let lost_zone = b.or(&[far, other_zone]);
    let cd = b.cooldown(5.0);
    let surp = b.leaf(Leaf::TargetSurprised);
    let surprise = b.and(&[cd, surp]);
    let cd = b.cooldown(5.0);
    let to_flank = b.and(&[cd, lkp_zone]);
    let cd = b.cooldown(5.0);
    let low = b.leaf(Leaf::TargetIsLowHealth);
    let under = b.leaf(Leaf::TargetIsUndergeared);
    let under_near = b.and(&[under, lkp_zone]);
    let weak = b.or(&[low, under_near]);
    let dry = b.not_leaf(Leaf::IsTargetInWater);
    let to_rush = b.and(&[cd, not_see, weak, dry]);
    let fresh = b.not_leaf(Leaf::HasBlackboardBool { key: super::grenade::THROWN_RECENTLY });
    let lost2 = b.leaf(Leaf::TargetLost { min_lost: 2.0 });
    let camping = b.leaf(Leaf::TargetCamping);
    let not_close = b.not_leaf(Leaf::TargetLkpInRange { range: 6.0 });
    let lkp50b = b.leaf(Leaf::TargetLkpInRange { range: 50.0 });
    let can_throw = b.slow(Leaf::CanThrowGrenade);
    let to_nade = b.and(&[fresh, not_reload, lost2, camping, not_close, lkp50b, can_throw]);

    b.0.tick_to(alive, dead, death);
    let ready_t = b.leaf(Leaf::IsNavmeshReady);
    b.0.tick_to(wait, patrol, ready_t);
    let has = b.leaf(Leaf::HasTarget);
    let t = b.and(&[has, surprise]);
    b.0.tick_to(no_target, surprised, t);
    let has = b.leaf(Leaf::HasTarget);
    let t = b.and(&[has, see, lkp_zone]);
    b.0.tick_to(no_target, dog, t);
    let has = b.leaf(Leaf::HasTarget);
    b.0.tick_to(no_target, hide, has);
    b.roam(patrol, idle, dead);

    let none = b.not_leaf(Leaf::HasTarget);
    b.0.tick_to(has_target, patrol, none);
    let t = b.and(&[not_reload, rush]);
    b.0.tick_to(ready, chase, t);
    b.0.tick_to(grenade, nade, to_nade);
    let t = b.and(&[search_t, lkp_zone]);
    b.0.tick_to(grenade, search, t);

    let cd = b.cooldown(5.0);
    let bark = b.leaf(Leaf::Bark(Voiceline::Reload));
    let reload_bark = b.and(&[reload, bark]);
    let leave = b.or(&[lost_zone, reload_bark]);
    let t = b.and(&[cd, leave]);
    b.0.tick_to(dog, hide, t);
    b.0.tick_to(dog, chase, to_rush);
    let t = b.elapsed(1.0, 4.0);
    b.0.tick_to(dog, hide, t);
    b.0.fail_to(dog, hide, None);

    let near3 = b.leaf(Leaf::TargetInRange { range: 3.0 });
    let t = b.and(&[see, not_reload, near3]);
    b.0.branch_to(hide, dog, t, surprised, surprise);
    b.0.tick_to(hide, chase, to_rush);
    b.0.fail_to(hide, dog, None);
    let c = b.chance(0.5);
    let t = b.and(&[c, not_reload, lkp_zone]);
    b.0.end_to(hide, pop, Some(t));
    b.0.end_to(hide, cover, None);

    let running = b.leaf(Leaf::IsTargetRunning);
    let near20 = b.leaf(Leaf::TargetInRange { range: 20.0 });
    let run_near = b.and(&[running, near20]);
    let threat = b.or(&[see, hurt, run_near]);
    let t = b.and(&[reload, threat]);
    b.0.tick_to(cover, hide, t);
    let seen_or_hit = b.or(&[see, hurt]);
    let t = b.and(&[not_reload, seen_or_hit]);
    b.0.branch_to(cover, dog, t, surprised, surprise);
    let e = b.elapsed(5.0, 10.0);
    let t = b.and(&[lkp_zone, not_reload, e]);
    b.0.tick_to(cover, pop, t);
    let e = b.elapsed(0.75, 1.25);
    let flanked = b.leaf(Leaf::IsFlankedByTarget { previous: None });
    let t = b.and(&[e, flanked]);
    b.0.tick_to(cover, hide, t);

    b.0.branch_to(pop, dog, see, surprised, surprise);
    let c = b.chance(0.1);
    let lost = b.leaf(Leaf::TargetLost { min_lost: 10.0 });
    let t = b.and(&[c, lost, lkp_zone]);
    b.0.end_to(pop, chase, Some(t));
    b.0.end_to(pop, flank, Some(to_flank));
    b.0.end_to(pop, hide, None);

    b.0.branch_to(flank, dog, see, surprised, surprise);
    b.0.fail_to(flank, hide, None);
    b.0.end_to(flank, past_lkp, None);

    let t = b.and(&[see, lkp_zone]);
    b.0.end_to(surprised, dog, Some(t));
    b.0.end_to(surprised, hide, None);

    b.0.branch_to(searching, dog, see, surprised, surprise);
    let cd = b.cooldown(5.0);
    let noise = b.leaf(Leaf::HeardNoise);
    let t = b.and(&[cd, not_see, noise]);
    b.0.branch_to(searching, hide, t, chase, lkp_zone);
    b.0.fail_to(searching, hide, None);
    let bark = b.leaf(Leaf::Bark(Voiceline::Search));
    b.0.end_to(past_lkp, search, Some(bark));

    for s in [nade, scripted] {
        b.0.fail_to(s, hide, None);
        b.0.end_to(s, chase, None);
    }
    b.0.branch_to(chase, dog, see, surprised, surprise);
    b.0.fail_to(chase, hide, None);
    b.0.end_to(chase, past_lkp, None);

    b.0.children(searching, &[past_lkp, search]);
    b.0.children(grenade, &[dog, hide, cover, pop, flank]);
    b.0.children(ready, &[grenade, surprised, searching]);
    b.0.children(has_target, &[ready, nade, scripted, chase]);
    b.0.children(no_target, &[patrol, idle]);
    b.0.children(on_nav, &[no_target, has_target]);
    b.0.children(alive, &[wait, on_nav]);
    b.0.children(root, &[alive, dead]);
    b.debug_move(alive);
    (f, Handles { hurt, death, rush: Some(rush), search: Some(search_t), dead })
}

/// `SetState(WaitForNavMesh)` + `SetFsmActive(true)`, the end of `InitShared`.
pub fn start<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, host: &mut H) {
    if let Some(w) = f.find("WaitForNavMesh") {
        f.set_state(host, w, H::Payload::default(), None);
    }
    f.set_active(true);
}
