//! `Scientist2FSM_Shotgun.InitShared`: it runs at its target and fights within 7 m.

use super::{B, Handles};
use crate::fsm::{Fsm, Host};
use crate::scientist::{Kind, Leaf, Voiceline};

/// Where it stops running and fights.
const CLOSE: f32 = 7.0;

/// port: Rust.Ai.Gen2.Scientist2FSM_Shotgun.InitShared
pub(super) fn build<H: Host<State = Kind, Leaf = Leaf>>() -> (Fsm<H>, Handles) {
    let mut f = Fsm::<H>::default();
    // names as scientist2.shotgun.prefab serializes them
    let idle = f.state("Idle", Kind::PatrolIdle);
    let patrol = f.state("Patrol", Kind::Patrol);
    let search = f.state("Search", Kind::Search { predict: false, looping: true });
    let chase = f.state("Rush", Kind::Rush);
    let dead = f.state("Dead", Kind::Dead);
    let dog = f.state("DogFight", Kind::DogFight);
    let hide = f.state("Go hide", Kind::GoHide);
    let cover = f.state("StayInCover", Kind::StayInCover);
    let surprised = f.state("Surprised", Kind::Surprised);
    let flank = f.state("Flank", Kind::Flank);
    let wait = f.state("WaitForNavMesh", Kind::Nothing);
    let mut b = B(&mut f);
    let ready = b.0.state("ReadyToChase", Kind::Nothing);
    let hurt = b.triggerable();
    let death = b.triggerable();
    let rush = b.triggerable();
    let root = b.0.state("Root", Kind::Nothing);
    let alive = b.0.state("Alive", Kind::Nothing);
    let on_nav = b.0.state("OnNavmesh", Kind::Nothing);
    let roaming = b.0.state("Roaming", Kind::Nothing);
    let has_target = b.0.state("Has target", Kind::Nothing);
    let searching = b.0.state("Searching", Kind::Nothing);
    let switch = b.0.state("See target switch", Kind::Nothing);
    let past_lkp = b.0.state("SearchPastLKP", Kind::Search { predict: true, looping: false });

    let not_reload = b.not_leaf(Leaf::IsReloading);
    let reload = b.leaf(Leaf::IsReloading);
    let see = b.leaf(Leaf::CanSeeTarget);
    let not_see = b.not_leaf(Leaf::CanSeeTarget);
    let cd = b.cooldown(5.0);
    let near = b.leaf(Leaf::TargetLkpInRange { range: CLOSE + 1.0 });
    let surp = b.leaf(Leaf::TargetSurprised);
    let surprise = b.and(&[cd, near, surp]);
    let cd = b.cooldown(5.0);
    let zone = b.leaf(Leaf::IsTargetLkpInOurZone);
    let to_flank = b.and(&[cd, zone]);
    let cd = b.cooldown(5.0);
    let hidden = b.not_leaf(Leaf::CanSeeTarget);
    let low = b.leaf(Leaf::TargetIsLowHealth);
    let under = b.leaf(Leaf::TargetIsUndergeared);
    let weak = b.or(&[low, under]);
    let to_rush = b.and(&[cd, hidden, weak]);

    b.0.tick_to(alive, dead, death);
    let t = b.leaf(Leaf::IsNavmeshReady);
    b.0.tick_to(wait, patrol, t);
    let has = b.leaf(Leaf::HasTarget);
    b.0.branch_to(roaming, hide, has, surprised, surprise);
    b.roam(patrol, idle, dead);

    let none = b.not_leaf(Leaf::HasTarget);
    b.0.tick_to(has_target, patrol, none);
    let t = b.and(&[not_reload, rush]);
    b.0.tick_to(ready, chase, t);

    let far = b.not_leaf(Leaf::TargetLkpInRange { range: 30.0 });
    let t = b.or(&[reload, far]);
    b.0.tick_to(switch, hide, t);
    let t = b.leaf(Leaf::TargetLkpInRange { range: 20.0 });
    b.0.tick_to(switch, chase, t);
    let t = b.leaf(Leaf::TargetLkpInRange { range: CLOSE });
    b.0.tick_to(switch, dog, t);

    let far = b.not_leaf(Leaf::TargetLkpInRange { range: 50.0 });
    let bark = b.leaf(Leaf::Bark(Voiceline::Reload));
    let reload_bark = b.and(&[reload, bark]);
    let t = b.or(&[far, reload_bark]);
    b.0.tick_to(dog, hide, t);
    b.0.tick_to(dog, chase, to_rush);
    let e = b.elapsed(1.0, 4.0);
    let t = b.and(&[e, not_reload]);
    b.0.tick_to(dog, chase, t);
    b.0.fail_to(dog, hide, None);

    let near3 = b.leaf(Leaf::TargetInRange { range: 3.0 });
    let t = b.and(&[not_reload, see, near3]);
    b.0.branch_to(hide, dog, t, surprised, surprise);
    b.0.tick_to(hide, chase, to_rush);
    b.0.fail_to(hide, chase, None);
    let far = b.not_leaf(Leaf::TargetLkpInRange { range: 50.0 });
    let c = b.chance(0.5);
    let t = b.or(&[far, reload, c]);
    b.0.end_to(hide, cover, Some(t));
    b.0.end_to(hide, flank, Some(to_flank));

    let running = b.leaf(Leaf::IsTargetRunning);
    let near20 = b.leaf(Leaf::TargetInRange { range: 20.0 });
    let run_near = b.and(&[running, near20]);
    let threat = b.or(&[see, hurt, run_near]);
    b.0.branch_to(cover, chase, threat, hide, reload);
    let lkp50 = b.leaf(Leaf::TargetLkpInRange { range: 50.0 });
    let e = b.elapsed(5.0, 10.0);
    let t = b.and(&[lkp50, not_reload, e]);
    b.0.branch_to(cover, chase, t, flank, to_flank);
    b.0.branch_to(cover, switch, see, surprised, surprise);

    b.0.branch_to(flank, switch, see, surprised, surprise);
    b.0.fail_to(flank, chase, None);
    b.0.end_to(flank, past_lkp, None);

    b.0.branch_to(searching, switch, see, surprised, surprise);
    let cd = b.cooldown(5.0);
    let noise = b.leaf(Leaf::HeardNoise);
    let t = b.and(&[cd, not_see, noise]);
    b.0.tick_to(searching, flank, t);
    b.0.fail_to(searching, hide, None);
    let bark = b.leaf(Leaf::Bark(Voiceline::Search));
    b.0.end_to(past_lkp, search, Some(bark));
    b.0.end_to(surprised, switch, None);

    let seen = b.leaf(Leaf::CanSeeTarget);
    let near = b.leaf(Leaf::TargetLkpInRange { range: CLOSE });
    let t = b.and(&[seen, near]);
    b.0.branch_to(chase, dog, t, surprised, surprise);
    b.0.fail_to(chase, hide, None);
    b.0.end_to(chase, past_lkp, None);

    b.0.children(searching, &[past_lkp, search]);
    b.0.children(ready, &[switch, dog, hide, cover, flank, searching, surprised]);
    b.0.children(has_target, &[ready, chase]);
    b.0.children(roaming, &[patrol, idle]);
    b.0.children(on_nav, &[roaming, has_target]);
    b.0.children(alive, &[wait, on_nav]);
    b.0.children(root, &[alive, dead]);
    b.debug_move(alive);
    (f, Handles { hurt, death, rush: None, search: None, dead })
}
