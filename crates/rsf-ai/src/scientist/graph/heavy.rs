//! `Scientist2FSM_Heavy.InitShared`: it walks at its target shooting all the way, and stands and shoots within 8 m.

use super::{B, Handles};
use crate::fsm::{Fsm, Host};
use crate::scientist::{Kind, Leaf, Voiceline};

/// port: Rust.Ai.Gen2.Scientist2FSM_Heavy.InitShared
pub(super) fn build<H: Host<State = Kind, Leaf = Leaf>>() -> (Fsm<H>, Handles) {
    let mut f = Fsm::<H>::default();
    // names as scientist2.heavy.prefab serializes them (capture gf1's SetState)
    let idle = f.state("Idle", Kind::PatrolIdle);
    let patrol = f.state("Patrol", Kind::Patrol);
    let search = f.state("Search", Kind::Search { predict: false, looping: true });
    let chase = f.state("Suppress", Kind::Rush);
    let pop = f.state("MoveToPointWithLosOnTarget", Kind::PopOut);
    let dead = f.state("Dead", Kind::Dead);
    let surprised = f.state("Surprised", Kind::Surprised);
    let wait = f.state("WaitForNavMesh", Kind::Nothing);
    let mut b = B(&mut f);
    let hurt = b.triggerable();
    let death = b.triggerable();
    let rush = b.triggerable();
    let root = b.0.state("Root", Kind::Nothing);
    let alive = b.0.state("Alive", Kind::Nothing);
    let on_nav = b.0.state("OnNavmesh", Kind::Nothing);
    let roaming = b.0.state("Roaming", Kind::Nothing);
    let has_target = b.0.state("Has target", Kind::Nothing);
    let searching = b.0.state("Searching", Kind::Nothing);
    let still = b.0.state("Shoot while still", Kind::Nothing);
    let past_lkp = b.0.state("SearchPastLKP", Kind::Search { predict: true, looping: false });

    let see = b.leaf(Leaf::CanSeeTarget);
    let not_see = b.not_leaf(Leaf::CanSeeTarget);
    let cd = b.cooldown(5.0);
    let surp = b.leaf(Leaf::TargetSurprised);
    let surprise = b.and(&[cd, surp]);

    b.0.tick_to(alive, dead, death);
    let t = b.leaf(Leaf::IsNavmeshReady);
    b.0.tick_to(wait, patrol, t);
    let has = b.leaf(Leaf::HasTarget);
    b.0.branch_to(roaming, chase, has, surprised, surprise);
    b.roam(patrol, idle, dead);

    let none = b.not_leaf(Leaf::HasTarget);
    b.0.tick_to(has_target, patrol, none);
    b.0.end_to(surprised, chase, None);

    let near = b.leaf(Leaf::TargetLkpInRange { range: 8.0 });
    let clear = b.slow(Leaf::IsMuzzleClear);
    let t = b.and(&[see, near, clear]);
    b.0.tick_to(chase, still, t);
    let short = b.not_leaf(Leaf::TargetPredictedLkpInRange { range: 3.0 });
    b.0.end_to(chase, pop, Some(short));
    b.0.end_to(chase, past_lkp, None);

    b.0.end_to(pop, still, Some(see));
    b.0.end_to(pop, past_lkp, None);

    let away = b.not_leaf(Leaf::TargetLkpInRange { range: 10.0 });
    let clear = b.slow(Leaf::IsMuzzleClear);
    let blocked = b.0.not(clear);
    let t = b.or(&[not_see, away, blocked]);
    b.0.tick_to(still, chase, t);

    b.0.tick_to(searching, chase, rush);
    b.0.branch_to(searching, chase, see, surprised, surprise);
    let cd = b.cooldown(5.0);
    let noise = b.leaf(Leaf::HeardNoise);
    let t = b.and(&[cd, not_see, noise]);
    b.0.tick_to(searching, chase, t);
    b.0.fail_to(searching, patrol, None);
    let bark = b.leaf(Leaf::Bark(Voiceline::Search));
    b.0.end_to(past_lkp, search, Some(bark));

    b.0.children(searching, &[past_lkp, search]);
    b.0.children(has_target, &[surprised, chase, pop, still, searching]);
    b.0.children(roaming, &[patrol, idle]);
    b.0.children(on_nav, &[roaming, has_target]);
    b.0.children(alive, &[wait, on_nav]);
    b.0.children(root, &[alive, dead]);
    b.debug_move(alive);
    (f, Handles { hurt, death, rush: None, search: None, dead })
}
