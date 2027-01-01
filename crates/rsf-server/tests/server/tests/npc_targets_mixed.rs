//! Whom live Gen1 brains attack when something else decides than who stands there alone (`npc_targets`): safe zones, the ignore
//! list, a hit from behind, several targets at once; and the scientists `npc_targets` leaves out.

use bevy_ecs::prelude::*;

use super::npc_targets::{Arena, FRAME, PEACEKEEPER, ROAM, SCARECROW, Victim};
use super::npc_throw::{AT, ground};
use super::scheduled_death_effects::sphere_zone;
use crate::combat::hurt::Combat;
use crate::combat::state::{CombatState, mark_hostile_for_player};
use crate::entity::antihack::teleport;
use crate::world::safe_zone_trigger::in_safe_zone;
use crate::world::safe_zones::SafeZones;

const HEAVY: [&str; 2] = ["scientist/scientistnpc_heavy.prefab", "scientist/scientistnpc_bradley_heavy.prefab"];
/// Not the outbreak scientist: its sprayer hurts nobody here, what vanilla's does is open.
const OTHERS: [&str; 11] = [
    "scientist/scientistnpc_full_any.prefab",
    "scientist/scientistnpc_full_lr300.prefab",
    "scientist/scientistnpc_full_mp5.prefab",
    "scientist/scientistnpc_full_pistol.prefab",
    "scientist/scientistnpc_full_shotgun.prefab",
    "scientist/scientistnpc_excavator.prefab",
    "scientist/scientistnpc_arena.prefab",
    "scientist/scientistnpc_cargo.prefab",
    "scientist/scientistnpc_patrol.prefab",
    "scientist/scientistnpc_roamtethered.prefab",
    "scientist/scientistnpc_roam_nvg_variant.prefab",
];

impl Arena {
    /// Whom `by` hurts first: the awake player `player` m ahead of it, or the sleeper or a scarecrow (which runs to the player)
    /// `other` m ahead.
    fn first_hit(&mut self, by: &str, player: f32, sleeper: bool, other: f32, hostile: bool) -> Option<&'static str> {
        let attacker = self.put(by, 0.0);
        let crow = if sleeper { self.sleeper } else { self.put(SCARECROW, other) };
        let (me, far) = (self.awake, self.far);
        if sleeper {
            let w = self.h.sim.world_mut();
            let at = ground(w, AT.0 - 1.0, AT.1 + other);
            teleport(w, crow, at);
        }
        let at = ground(self.h.sim.world(), AT.0 + 1.0, AT.1 + player);
        let w = self.h.sim.world_mut();
        teleport(w, me, at);
        if hostile {
            mark_hostile_for_player(w, me, 60.0);
        }
        let mut first = None;
        for _ in 0..240 {
            self.heal_players();
            if let Some(mut c) = self.h.sim.world_mut().get_mut::<Combat>(crow) {
                c.health = 100.0;
            }
            self.h.advance(FRAME);
            let w = self.h.sim.world();
            let hit = |e: Entity| w.get::<CombatState>(e).and_then(|s| s.last_attacker) == Some(attacker);
            first = [(me, "player"), (crow, "other")].into_iter().find(|v| hit(v.0)).map(|v| v.1);
            if first.is_some() {
                break;
            }
        }
        let w = self.h.sim.world_mut();
        crate::entity::kill::kill(w, attacker);
        if !sleeper {
            crate::entity::kill::kill(w, crow);
        }
        for p in [me, self.sleeper] {
            if let Some(mut s) = w.get_mut::<CombatState>(p) {
                s.last_attacker = None;
            }
            teleport(w, p, far);
        }
        self.heal_players();
        self.h.advance(FRAME);
        println!("{by}: player {player} m (hostile {hostile}), other (sleeper {sleeper}) {other} m -> {first:?}");
        first
    }
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_scarecrow_strikes_nobody_in_a_safe_zone() {
    let mut a = Arena::new();
    let at = ground(a.h.sim.world(), AT.0, AT.1);
    a.h.sim.world_mut().insert_resource(sphere_zone(at, 30.0));
    let crow = a.put(SCARECROW, 20.0);
    for _ in 0..10 {
        a.h.advance(FRAME);
    }
    assert!(in_safe_zone(a.h.sim.world(), crow), "an NPC's own membership");
    crate::entity::kill::kill(a.h.sim.world_mut(), crow);
    for _ in 0..4 {
        a.h.advance(FRAME);
    }
    assert!(a.h.sim.world().resource::<SafeZones>().1.is_empty(), "a killed NPC leaves");
    assert_eq!(a.damage(SCARECROW, Victim::Awake, 3.0, 8.0, |_, _| {}), 0.0);
    a.h.sim.world_mut().insert_resource(SafeZones::default());
    assert!(a.damage(SCARECROW, Victim::Awake, 3.0, 8.0, |_, _| {}) > 0.0, "outside one it does");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn heavy_and_other_scientists_shoot_players_and_scarecrows() {
    use Victim::*;
    let mut a = Arena::new();
    let all: Vec<&'static str> = HEAVY.into_iter().chain(OTHERS).collect();
    let missed = a.wrong(&all, &[Awake, Npc(SCARECROW)], true);
    let friendly = a.wrong(&HEAVY, &[Npc(ROAM)], false);
    assert!(missed.is_empty() && friendly.is_empty(), "left alone: {missed:?}, attacked: {friendly:?}");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn the_best_target_is_the_nearer_one_it_cares_about() {
    let mut a = Arena::new();
    let got = [
        a.first_hit(ROAM, 5.0, true, 14.0, false),
        a.first_hit(ROAM, 14.0, true, 5.0, false),
        a.first_hit(HEAVY[0], 5.0, true, 14.0, false),
        a.first_hit(ROAM, 14.0, false, 4.0, false),
        a.first_hit(PEACEKEEPER, 4.0, false, 10.0, false),
        a.first_hit(PEACEKEEPER, 14.0, true, 5.0, true),
    ];
    assert_eq!(got.map(Option::unwrap), ["player", "other", "player", "other", "other", "player"]);
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn an_ignored_player_is_left_alone() {
    let mut a = Arena::new();
    let mut run = |command: &str| {
        let said = a.h.sim.console(command);
        (said, a.damage(ROAM, Victim::Awake, 6.0, 6.0, |_, _| {}) > 0.0)
    };
    assert_eq!(run("ai.addignoreplayer 100"), (Some(String::new()), false));
    assert_eq!(run("ai.removeignoreplayer 100"), (Some(String::new()), true));
    assert_eq!(run("ai.addignoreplayer nobody"), (Some("Player not found.".into()), true));
    a.h.sim.console("ai.addignoreplayer 100");
    let listed = a.h.sim.console("ai.printignoredplayers").unwrap();
    assert!(listed.starts_with("Name ") && listed.contains("100"), "{listed}");
    a.h.sim.console("ai.clearignoredplayers");
    assert!(!a.h.sim.console("ai.printignoredplayers").unwrap().contains("100"));
}

/// Hit once from 20 m behind, by a player none of them has noticed.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_hit_from_behind_is_returned() {
    let mut a = Arena::new();
    let mut missed = Vec::new();
    for by in [ROAM, PEACEKEEPER, HEAVY[0], SCARECROW] {
        let mut frame = 0;
        let d = a.damage(by, Victim::Awake, -20.0, 10.0, |w, e| {
            frame += 1;
            if frame == 30 {
                let id = w.resource::<crate::truth::Prefabs>().id_of(&prefab_path(by)).unwrap();
                let npc = w.query::<(Entity, &crate::entity::Networkable)>().iter(w).find(|(_, n)| n.prefab_id == id).unwrap().0;
                crate::combat::hurt_call::hurt_amount(w, npc, 1.0, crate::combat::damage::BULLET, Some(e), false);
            }
        });
        if d <= 0.0 {
            missed.push(by);
        }
    }
    assert!(missed.is_empty(), "never turned: {missed:?}");
}

fn prefab_path(by: &str) -> String {
    if by.starts_with("assets/") { by.to_owned() } else { format!("assets/rust.ai/agents/npcplayer/humannpc/{by}") }
}
