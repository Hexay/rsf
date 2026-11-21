//! `AIDesign` / `AIDesigns` accessors and the `HumanNPC` / `NPCPlayer` body ports.

use rsf_npc::design::{AiState, Design};
use rsf_npc::designs::Designs;
use rsf_npc::human::{ammo_fraction_remaining, set_ducked, HumanBody};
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

#[test]
fn get_by_name_or_instance_prefers_instance_then_custom() {
    let base = proto();
    let custom = pb::AIDesign { default_state_container: 2, ..proto() };
    let (b, c) = (base.to_bytes().unwrap_or_default(), custom.to_bytes().unwrap_or_default());
    let mut paths = Vec::new();
    let mut read = |p: &str| {
        paths.push(p.to_owned());
        match p {
            "cfg/ai/sci" => Some(b.clone()),
            "cfg/ai/sci_custom" => Some(c.clone()),
            "cfg/ai/plain" => Some(b.clone()),
            _ => None,
        }
    };
    let mut d = Designs::default();
    let own = pb::AIDesign { default_state_container: 77, ..Default::default() };
    assert_eq!(d.get_by_name_or_instance("sci", Some(&own), &mut read).map(|x| x.default_state_container), Some(77));
    assert_eq!(d.get_by_name_or_instance("sci", None, &mut read).map(|x| x.default_state_container), Some(2));
    assert_eq!(d.get_by_name_or_instance("plain", None, &mut read).map(|x| x.default_state_container), Some(4));
    assert_eq!(paths, ["cfg/ai/sci_custom", "cfg/ai/plain_custom", "cfg/ai/plain"]);
}

#[derive(Default)]
struct Body {
    log: Vec<String>,
    ammo: Option<f32>,
}

impl HumanBody for Body {
    fn set_model_state_ducked(&mut self, flag: bool) { self.log.push(format!("ducked={flag}")) }
    fn send_network_update(&mut self) { self.log.push("SendNetworkUpdate".into()) }
    fn attack_entity_ammo_fraction(&mut self) -> Option<f32> { self.ammo }
}

#[test]
fn set_ducked_writes_model_state_then_network_update() {
    let mut b = Body::default();
    set_ducked(&mut b, true);
    assert_eq!(b.log, ["ducked=true", "SendNetworkUpdate"]);
}

#[test]
fn ammo_fraction_remaining_zero_without_attack_entity() {
    let mut b = Body::default();
    assert_eq!(ammo_fraction_remaining(&mut b), 0.0);
    b.ammo = Some(0.75);
    assert_eq!(ammo_fraction_remaining(&mut b), 0.75);
}
