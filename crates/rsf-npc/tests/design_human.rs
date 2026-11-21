//! `AIDesign` / `AIDesigns` accessors and the `HumanNPC` / `NPCPlayer` Nav defaults.

use rsf_ai::math::V3;
use rsf_npc::design::{AiState, Design};
use rsf_npc::designs::Designs;
use rsf_npc::nav::{MovePointQuery, Nav, NavParams, Speed};
use rsf_proto::generated::protobuf as pb;
use rsf_proto::Message;

fn proto() -> pb::AIDesign {
    let c = |id, state| pb::AIStateContainer { id, state, ..Default::default() };
    pb::AIDesign { default_state_container: 4, state_containers: vec![c(2, 1), c(4, 2)], ..Default::default() }
}

#[test]
fn default_state_container_and_available_states() {
    let mut d = Design::from_proto(&proto());
    assert_eq!(d.default_state_container(), Some(1));
    d.default_container = 9;
    assert_eq!(d.default_state_container(), None);
    d.set_available_states(&[AiState::Idle, AiState::Roam]);
    d.set_available_states(&[AiState::Chase]);
    assert_eq!(d.available_states, [AiState::Chase], "replaced, not appended");
}

#[test]
fn get_by_name_caches_successful_reads_only() {
    let bytes = proto().to_bytes().unwrap_or_default();
    let mut paths = Vec::new();
    let mut read = |p: &str| {
        paths.push(p.to_owned());
        match p {
            "cfg/ai/good" => Some(bytes.clone()),
            "cfg/ai/bad" => Some(vec![0xff, 0xff, 0xff]),
            _ => None,
        }
    };
    let mut d = Designs::default();
    assert_eq!(d.get_by_name("good", &mut read).map(|x| x.default_state_container), Some(4));
    assert!(d.get_by_name("good", &mut read).is_some());
    assert!(d.get_by_name("missing", &mut read).is_none());
    assert!(d.get_by_name("bad", &mut read).is_none());
    assert!(d.get_by_name("bad", &mut read).is_none());
    assert_eq!(paths, ["cfg/ai/good", "cfg/ai/missing", "cfg/ai/bad", "cfg/ai/bad"]);
    assert_eq!(d.designs.len(), 1);
}

#[derive(Default)]
struct Body {
    log: Vec<String>,
    ammo: Option<f32>,
}

impl Nav for Body {
    fn set_model_state_ducked(&mut self, flag: bool) { self.log.push(format!("ducked={flag}")) }
    fn send_network_update(&mut self) { self.log.push("SendNetworkUpdate".into()) }
    fn attack_entity_ammo_fraction(&mut self) -> Option<f32> { self.ammo }

    fn nav_params(&self) -> NavParams { unimplemented!() }
    fn set_destination(&mut self, _: V3, _: Speed, _: f32) -> bool { unimplemented!() }
    fn stop(&mut self) { unimplemented!() }
    fn moving(&mut self) -> bool { unimplemented!() }
    fn set_current_speed(&mut self, _: Speed) { unimplemented!() }
    fn set_facing_entity(&mut self, _: u64) { unimplemented!() }
    fn set_facing_direction(&mut self, _: V3) { unimplemented!() }
    fn clear_facing_override(&mut self) { unimplemented!() }
    fn set_braking(&mut self, _: bool) { unimplemented!() }
    fn random_position_around(&mut self, _: V3, _: f32, _: f32) -> V3 { unimplemented!() }
    fn best_roam_point(&mut self, _: V3, _: V3, _: V3, _: f32, _: f32) -> Option<u64> { unimplemented!() }
    fn information_zone(&mut self, _: V3) -> Option<u64> { unimplemented!() }
    fn best_move_point_near(&mut self, _: u64, _: u64, _: f32, _: MovePointQuery) -> Option<u64> { unimplemented!() }
    fn best_cover_point(&mut self, _: u64, _: V3, _: V3, _: f32, _: f32) -> Option<u64> { unimplemented!() }
    fn point_position(&mut self, _: u64) -> V3 { unimplemented!() }
    fn point_radius(&mut self, _: u64) -> f32 { unimplemented!() }
    fn set_used_by(&mut self, _: u64, _: Option<f32>) { unimplemented!() }
    fn clear_if_used_by(&mut self, _: u64) { unimplemented!() }
    fn nav_path(&mut self) -> Option<u64> { unimplemented!() }
    fn zone_for_point(&mut self, _: V3) -> Option<u64> { unimplemented!() }
    fn zone_nearest_path(&mut self, _: u64, _: V3) -> Option<u64> { unimplemented!() }
    fn path_nearest_index(&mut self, _: u64, _: V3) -> i32 { unimplemented!() }
    fn path_nearest_point(&mut self, _: u64, _: V3) -> Option<u64> { unimplemented!() }
    fn path_next_index(&mut self, _: u64, _: i32, _: &mut i32) -> i32 { unimplemented!() }
    fn path_point_at(&mut self, _: u64, _: i32) -> Option<u64> { unimplemented!() }
    fn point_has_look_at_points(&mut self, _: u64) -> bool { unimplemented!() }
    fn point_random_look_at(&mut self, _: u64) -> Option<V3> { unimplemented!() }
    fn point_wait_time(&mut self, _: u64) -> f32 { unimplemented!() }
    fn start_gesture(&mut self, _: u32) { unimplemented!() }
    fn cancel_gesture(&mut self) { unimplemented!() }
    fn attempt_reload(&mut self) { unimplemented!() }
    fn has_healing_item(&mut self) -> bool { unimplemented!() }
    fn use_healing_item(&mut self) { unimplemented!() }
    fn health_fraction(&mut self) -> f32 { unimplemented!() }
    fn eyes_body_forward(&mut self) -> V3 { unimplemented!() }
    fn last_attacked_dir(&mut self) -> V3 { unimplemented!() }
    fn seconds_since_attacked(&mut self) -> f32 { unimplemented!() }
    fn kill(&mut self) { unimplemented!() }
    fn set_relaxed(&mut self, _: bool) { unimplemented!() }
    fn linecast(&mut self, _: V3, _: V3, _: i32) -> bool { unimplemented!() }
}

#[test]
fn set_ducked_writes_model_state_then_network_update() {
    let mut b = Body::default();
    b.set_ducked(true);
    assert_eq!(b.log, ["ducked=true", "SendNetworkUpdate"]);
}

#[test]
fn ammo_fraction_remaining_zero_without_attack_entity() {
    let mut b = Body::default();
    assert_eq!(b.ammo_fraction_remaining(), 0.0);
    b.ammo = Some(0.75);
    assert_eq!(b.ammo_fraction_remaining(), 0.75);
}
