//! Decompile cases for the breadth-pass Gen1 ports: NPC rules, aim offsets, state clock, groups.

use std::collections::HashMap;

use rsf_npc::base_states::Common;
use rsf_npc::brain::Core;
use rsf_npc::brain_life::{self as life, Life, LifeHost};
use rsf_npc::design::AiState;
use rsf_npc::move_host::AimTarget;
use rsf_npc::nav_move::{nav_mesh_agent_id, target_aim_position_offset};
use rsf_npc::npc_player::{self as np, EntityClass, NpcKind, NpcPlayer};

fn class(is_player: bool, is_npc: bool) -> EntityClass {
    EntityClass { is_player, is_npc, is_pet: false, is_scarecrow: false, is_combat: true, prefab_id: 7 }
}

#[test]
fn targets_by_kind() {
    let human = class(true, false);
    let scarecrow = EntityClass { is_scarecrow: true, ..class(true, true) };
    let pet = EntityClass { is_pet: true, ..class(false, true) };
    assert!(np::is_target(NpcKind::Human, Some(human)));
    assert!(np::is_target(NpcKind::Human, Some(scarecrow)));
    assert!(np::is_target(NpcKind::Human, Some(pet)));
    assert!(!np::is_target(NpcKind::Scarecrow, Some(scarecrow)));
    assert!(!np::is_target(NpcKind::Scarecrow, Some(pet)));
    assert!(np::is_threat(NpcKind::Scarecrow, Some(human)));
    assert!(!np::is_target(NpcKind::Human, None));
    assert!(np::is_friendly(NpcKind::Human, 7, Some(human)));
    assert!(!np::is_friendly(NpcKind::Human, 8, Some(human)));
    assert!(!np::is_friendly(NpcKind::Scarecrow, 7, Some(human)));
}

#[test]
fn engagement_range_doubles_unless_only_in_range() {
    assert_eq!(np::engagement_range(Some((10.0, false)), 1.5, 30.0), 30.0);
    assert_eq!(np::engagement_range(Some((10.0, true)), 1.5, 30.0), 15.0);
    assert_eq!(np::engagement_range(None, 1.5, 30.0), 30.0);
    assert_eq!(np::is_target_in_range([3.0, 0.0, 4.0], [0.0; 3], 5.0), (true, 5.0));
}

#[test]
fn health_and_sway() {
    let n = NpcPlayer { start_health: 150.0, last_gun_shot_time: 10.0, ..Default::default() };
    assert_eq!(n.max_health(), 150.0);
    assert_eq!(NpcPlayer { max_health_override: 80.0, ..n.clone() }.max_health(), 80.0);
    assert_eq!(n.aim_sway_scalar(10.5), 1.0);
    assert_eq!(n.aim_sway_scalar(12.0), 0.5);
    assert_eq!(n.aim_sway_scalar(20.0), 0.0);
    assert!(n.is_load_balanced());
    assert!(!NpcPlayer { kind: NpcKind::Scarecrow, ..n }.is_load_balanced());
}

#[test]
fn corpse_and_attacker_names() {
    let s = np::corpse_rules(NpcKind::Scarecrow);
    assert_eq!((s.path, s.take_children, s.override_name), ("assets/prefabs/npc/murderer/murderer_corpse.prefab", false, Some("Scarecrow")));
    assert!(np::corpse_rules(NpcKind::Human).take_children);
    let mut out = np::AttackerNames::default();
    np::human_attacker_info(None, Some("rifle.ak"), Some("assets/icons/skull.png"), "scientistnpc_heavy", &mut out);
    assert_eq!(out, np::AttackerNames { inflictor_name: Some("rifle.ak".into()), attacker_name: "skull".into() });
    np::human_attacker_info(Some("pistol.m92"), None, None, "scientistnpc_heavy", &mut out);
    assert_eq!(out.inflictor_name.as_deref(), Some("pistol.m92"));
    assert_eq!(out.attacker_name, "scientistnpc_heavy");
}

#[test]
fn aim_offset_by_target() {
    let t = AimTarget { position: [0.0, 1.0, 0.0], is_player: true, sleeping_or_wounded: false, eyes: Some([0.0, 2.5, 0.0]), center: [0.0, 1.5, 0.0] };
    assert_eq!(target_aim_position_offset(&t), [0.0, 2.35, 0.0]);
    assert_eq!(target_aim_position_offset(&AimTarget { sleeping_or_wounded: true, ..t }), [0.0, 1.1, 0.0]);
    assert_eq!(target_aim_position_offset(&AimTarget { is_player: false, ..t }), [0.0, 1.5, 0.0]);
    let s = vec![(0, "Humanoid".to_string()), (-1372625422, "Animal".to_string())];
    assert_eq!(nav_mesh_agent_id(&s, "Animal"), -1372625422);
    assert_eq!(nav_mesh_agent_id(&s, "Boat"), -1);
}

#[test]
fn state_clock() {
    let mut c = Common::default();
    c.enter(AiState::Roam);
    c.think(0.25);
    c.think(0.25);
    assert_eq!(c.time_in_state(), 0.5);
    c.leave(AiState::Roam, 12.0);
    assert_eq!(c.time_since_state(AiState::Roam, 15.0), 3.0);
    assert_eq!(c.time_since_state(AiState::Chase, 15.0), 15.0);
}

/// Brains by id: (Life, Core).
#[derive(Default)]
struct World {
    brains: HashMap<u64, (Life, Core)>,
    friendlies: Vec<u64>,
}

impl World {
    fn add(&mut self, id: u64, max: i32) {
        let mut l = Life::default();
        l.group.max_group_size = max;
        self.brains.insert(id, (l, Core { owner: id, ..Default::default() }));
    }

    fn with<R>(&mut self, id: u64, f: impl FnOnce(&mut Core, &mut Life, &mut World) -> R) -> R {
        let (mut l, mut c) = self.brains.remove(&id).unwrap_or_else(|| panic!("brain {id} not registered"));
        let r = f(&mut c, &mut l, self);
        self.brains.insert(id, (l, c));
        r
    }
}

impl LifeHost for World {
    fn realtime(&self) -> f32 { 1.0 }
    fn invoke_tick_movement(&mut self, _: f32, _: f32, _: f32) {}
    fn cancel_tick_movement(&mut self) {}
    fn has_navigator(&mut self) -> bool { false }
    fn navigator_think(&mut self, _: f32) {}
    fn navigator_pause(&mut self) {}
    fn navigator_is_base_nav(&mut self) -> bool { false }
    fn queued_movements_allowed(&self) -> bool { false }
    fn only_queue_base_nav_movements(&self) -> bool { false }
    fn enqueue_pet_movement(&mut self) {}
    fn is_quitting(&self) -> bool { false }
    fn add_brain(&mut self, _: u64) {}
    fn remove_brain(&mut self, _: u64) {}
    fn zone_for_brain(&mut self, _: u64, _: bool) -> Option<u64> { None }
    fn register_sleepable(&mut self, _: u64, _: u64) {}
    fn unregister_sleepable(&mut self, _: u64, _: u64) {}
    fn client_change_state(&mut self, _: u64, _: i32) {}
    fn debug_state_change(&mut self, _: u64, _: i32, _: i32, _: i32) {}
    fn groups_enabled(&self) -> bool { true }
    fn groupable_friendlies(&mut self) -> Vec<u64> { self.friendlies.clone() }
    fn other_in_group(&mut self, b: u64) -> bool { self.brains[&b].0.group.is_grouped }
    fn other_add_member(&mut self, b: u64, m: u64) -> bool { self.with(b, |c, l, w| life::add_member(c, l, w, m)) }
    fn other_remove_member(&mut self, b: u64, m: u64) { self.with(b, |_, l, w| life::remove_member(l, w, m)) }
    fn other_join_group(&mut self, b: u64, leader: u64, e: u64) { self.with(b, |c, l, _| life::join_group(c, l, 1.0, leader, e)) }
    fn other_set_ungrouped(&mut self, b: u64) { self.with(b, |_, l, _| life::set_ungrouped(l)) }
    fn other_set_group_roam_root(&mut self, _: u64, _: [f32; 3]) {}
}

#[test]
fn groups_form_and_hand_over() {
    let mut w = World::default();
    for id in 1..=5 {
        w.add(id, 4);
    }
    // 1 forms a group with free friendly 2; 3 asks 2 (a member) → forwarded to leader 1.
    w.friendlies = vec![2];
    w.with(1, |c, l, w| life::update_group(c, l, w));
    assert!(w.other_add_member(2, 3));
    let g1 = w.brains[&1].0.group.clone();
    assert_eq!((g1.is_group_leader, g1.members.clone()), (true, vec![2, 3]));
    assert_eq!(w.brains[&3].0.group.group_leader, Some(1));
    // Size cap: `members.Count + 1 >= MaxGroupSize` refuses once 3 are in.
    assert!(w.with(1, |c, l, w| life::add_member(c, l, w, 4)));
    assert!(!w.with(1, |c, l, w| life::add_member(c, l, w, 5)));
    // The leader leaves: heir 2 takes the rest, walked from the end.
    w.with(1, |c, l, w| life::leave_group(c, l, w));
    assert!(!w.brains[&1].0.group.is_grouped);
    let g2 = w.brains[&2].0.group.clone();
    assert_eq!((g2.is_group_leader, g2.members), (true, vec![4, 3]));
    assert_eq!(w.brains[&3].0.group.group_leader, Some(2));
}
