//! `SimpleAIMemory.SetKnown` as `HumanNPC.Hurt` calls it (no senses passed) and for an ignored player.

use rsf_npc::senses::{Facts, SenseHost, Senses};

type V3 = [f32; 3];

struct Host {
    ignored: bool,
}

impl SenseHost for Host {
    fn time(&self) -> f32 {
        9.0
    }
    fn realtime(&self) -> f32 {
        10.0
    }
    fn owner_pos(&mut self) -> V3 {
        [0.0; 3]
    }
    fn owner_forward(&mut self) -> V3 {
        [0.0, 0.0, 1.0]
    }
    fn facts(&mut self, _: u64) -> Option<Facts> {
        Some(Facts {
            pos: [1.0, 2.0, 3.0],
            health: 100.0,
            prefab_id: 7,
            transfer_protected: false,
            player: true,
            npc: false,
            pet: false,
            scarecrow: false,
            base_npc: false,
            combat: true,
            dead: false,
            in_tutorial: false,
            ducked: false,
        })
    }
    fn players_in_sphere(&mut self, _: V3, _: f32) -> Vec<u64> {
        Vec::new()
    }
    fn brains_in_sphere(&mut self, _: V3, _: f32) -> Vec<u64> {
        Vec::new()
    }
    fn in_safe_zone(&mut self, _: u64) -> bool {
        false
    }
    fn last_noise(&mut self, _: u64) -> (f32, V3) {
        (0.0, [0.0; 3])
    }
    fn is_hostile(&mut self, _: u64) -> bool {
        false
    }
    fn can_see(&mut self, _: u64) -> bool {
        true
    }
    fn on_ignore_list(&self, _: u64) -> bool {
        self.ignored
    }
}

#[test]
fn an_attacker_is_a_target_and_a_threat_without_a_threat_stamp() {
    let mut s = Senses::default();
    s.set_known_with(5, &mut Host { ignored: false }, false);
    let m = &s.memory;
    assert_eq!((&m.players[..], &m.targets[..], &m.threats[..]), (&[5][..], &[5][..], &[5][..]));
    assert_eq!(s.last_threat_timestamp, 0.0);
    s.set_known_with(5, &mut Host { ignored: false }, true);
    assert_eq!(s.last_threat_timestamp, 10.0, "sensed: stamped");
}

#[test]
fn an_ignored_player_is_never_known() {
    let mut s = Senses::default();
    s.set_known_with(5, &mut Host { ignored: true }, true);
    assert_eq!(s, Senses::default());
}
