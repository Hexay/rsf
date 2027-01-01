//! Whom live Gen1 brains attack (real map, truth, colliders and nav mesh): each attacker alone with one victim, by the
//! damage it does.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::harness::Harness;
use super::npc_throw::{AT, boot, ground};
use crate::combat::hurt::Combat;
use crate::combat::state::{CombatState, mark_hostile_for_player};
use crate::entity::Transform;
use crate::entity::antihack::teleport;
use crate::entity::player::{Player, model_flags};
use crate::entity::player_flags::pf;
use crate::entity::sash::set_player_flag;
use crate::math::cast::f32_i32;
use crate::math::Vec3;

pub(super) const FRAME: Duration = Duration::from_millis(33);
const HUMAN: &str = "assets/rust.ai/agents/npcplayer/humannpc/";
pub(super) const SCARECROW: &str = "assets/prefabs/npc/scarecrow/scarecrow.prefab";
const STAG: &str = "assets/rust.ai/agents/stag/stag.prefab";
pub(super) const ROAM: &str = "scientist/scientistnpc_roam.prefab";
const JUNKPILE: &str = "scientist/scientistnpc_junkpile_pistol.prefab";
pub(super) const PEACEKEEPER: &str = "scientist/scientistnpc_peacekeeper.prefab";
const BANDIT: &str = "banditguard/npc_bandit_guard.prefab";
/// They attack whom they see; [`PEACEKEEPER`] and [`BANDIT`] have `HostileTargetsOnly`.
const AGGRESSIVE: [&str; 5] = [
    JUNKPILE,
    ROAM,
    "scientist/scientistnpc_oilrig.prefab",
    "tunneldweller/npc_tunneldweller.prefab",
    "underwaterdweller/npc_underwaterdweller.prefab",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Victim {
    Awake,
    Sleeper,
    Wounded,
    Hostile,
    Npc(&'static str),
}

pub(super) struct Arena {
    pub h: Harness,
    pub awake: Entity,
    pub sleeper: Entity,
    pub far: Vec3,
}

impl Arena {
    pub fn new() -> Self {
        let mut h = boot();
        // EquipTest draws the weapon from it
        h.sim.world_mut().insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
        let far = ground(h.sim.world(), AT.0 + 140.0, AT.1);
        for (conn, userid) in [(1, 100), (2, 101)] {
            h.join(conn, userid);
        }
        h.wake(1, far);
        let [awake, sleeper] = [1, 2].map(|c| super::damage_fixture::player(&h, c));
        teleport(h.sim.world_mut(), sleeper, far);
        Self { h, awake, sleeper, far }
    }

    pub fn put(&mut self, path: &str, dz: f32) -> Entity {
        let w = self.h.sim.world_mut();
        let path = if path.starts_with("assets/") { path.to_owned() } else { format!("{HUMAN}{path}") };
        let id = w.resource::<crate::truth::Prefabs>().id_of(&path).expect(&path);
        let at = ground(w, AT.0, AT.1 + dz);
        crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).expect(&path)
    }

    pub fn heal_players(&mut self) {
        for p in [self.awake, self.sleeper] {
            self.h.sim.world_mut().get_mut::<Player>(p).unwrap().health = 100.0;
        }
    }

    /// The damage `by` does to a victim `dz` m ahead of it (behind when negative) in `secs`.
    pub fn damage(&mut self, by: &str, victim: Victim, dz: f32, secs: f32, mut each: impl FnMut(&mut World, Entity)) -> f32 {
        let attacker = self.put(by, 0.0);
        let at = ground(self.h.sim.world(), AT.0, AT.1 + dz);
        let (e, player) = match victim {
            Victim::Npc(path) => (self.put(path, dz), false),
            Victim::Sleeper => (self.sleeper, true),
            _ => (self.awake, true),
        };
        let w = self.h.sim.world_mut();
        if player {
            teleport(w, e, at);
        }
        match victim {
            Victim::Wounded => set_player_flag(w, e, pf::WOUNDED, true),
            Victim::Hostile => mark_hostile_for_player(w, e, 60.0),
            _ => {}
        }
        let mut done = 0.0;
        for _ in 0..f32_i32(secs / FRAME.as_secs_f32()) {
            self.heal_players();
            let w = self.h.sim.world_mut();
            if !player && let Some(mut c) = w.get_mut::<Combat>(e) {
                c.health = 100.0;
            }
            each(w, e);
            self.h.advance(FRAME);
            let w = self.h.sim.world();
            let by_us = w.get::<CombatState>(e).and_then(|s| s.last_attacker) == Some(attacker);
            if by_us {
                done += 100.0 - crate::combat::state::health(w, e);
            }
        }
        let w = self.h.sim.world_mut();
        if victim == Victim::Wounded {
            set_player_flag(w, e, pf::WOUNDED, false);
        }
        crate::entity::kill::kill(w, attacker);
        if !player && w.get_entity(e).is_ok() {
            crate::entity::kill::kill(w, e);
        }
        if player {
            teleport(w, e, self.far);
        }
        self.heal_players();
        self.h.advance(FRAME);
        println!("{by} -> {victim:?} {dz} m: {done}");
        done
    }

    /// `(attacker, victim, damage)` of every pair whose outcome isn't `wanted`.
    pub fn wrong(&mut self, by: &[&'static str], victims: &[Victim], wanted: bool) -> Vec<(&'static str, Victim, f32)> {
        let mut out = Vec::new();
        for &a in by {
            for &v in victims {
                let d = self.damage(a, v, 6.0, 8.0, |_, _| {});
                if (d > 0.0) != wanted {
                    out.push((a, v, d));
                }
            }
        }
        out
    }
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn scientists_and_dwellers_shoot_players_and_scarecrows() {
    use Victim::*;
    let mut a = Arena::new();
    let missed = a.wrong(&AGGRESSIVE, &[Awake, Sleeper, Wounded, Npc(SCARECROW)], true);
    let friendly = a.wrong(&AGGRESSIVE, &[Npc(ROAM), Npc(STAG)], false);
    assert!(missed.is_empty() && friendly.is_empty(), "left alone: {missed:?}, attacked: {friendly:?}");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn safe_zone_guards_shoot_the_hostile_and_scarecrows() {
    use Victim::*;
    let mut a = Arena::new();
    let guards = [PEACEKEEPER, BANDIT];
    let friendly = a.wrong(&guards, &[Awake, Sleeper, Npc(ROAM), Npc(STAG)], false);
    let missed = a.wrong(&guards, &[Npc(SCARECROW), Hostile], true);
    assert!(missed.is_empty() && friendly.is_empty(), "left alone: {missed:?}, attacked: {friendly:?}");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn scarecrows_attack_players_and_who_shoots_them() {
    use Victim::*;
    let mut a = Arena::new();
    // Not who lies down: the strike is traced level from the eyes.
    let missed = a.wrong(&[SCARECROW], &[Awake, Npc(ROAM)], true);
    let friendly = a.wrong(&[SCARECROW], &[Npc(SCARECROW), Npc(STAG)], false);
    assert!(missed.is_empty() && friendly.is_empty(), "left alone: {missed:?}, attacked: {friendly:?}");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn nobody_thinks_with_ai_think_off() {
    let mut a = Arena::new();
    for (think, attacks) in [("false", false), ("true", true)] {
        a.h.sim.console(&format!("ai.think {think}"));
        let wrong = a.wrong(&[ROAM, SCARECROW], &[Victim::Awake], attacks);
        assert!(wrong.is_empty(), "ai.think {think}: {wrong:?}");
    }
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_shot_behind_its_back_gives_a_sneaker_away() {
    let mut a = Arena::new();
    let mut run = |shoots: bool| {
        a.damage(ROAM, Victim::Awake, -8.0, 3.0, |w, e| {
            w.get_mut::<Player>(e).unwrap().model_state.flags |= model_flags::DUCKED;
            if shoots {
                let at = w.get::<Transform>(e).unwrap().position.into();
                crate::combat::health_port::make_noise(w, e, at, crate::combat::health_port::ActionVolume::Loud);
            }
        })
    };
    assert_eq!(run(false), 0.0, "a ducked player 8 m behind it");
    assert!(run(true) > 0.0, "the shot was heard");
}
