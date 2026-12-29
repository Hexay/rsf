//! `Chandelier.SERVER_AdjustChandelierLength`: its length is a sync var.

use std::time::Duration;

use serde_json::json;

use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use crate::entity::saved::Restored;
use crate::entity::sync_vars::SentLog;

const CHANDELIER: u32 = 0x7200_0024;

#[test]
fn a_new_length_is_queued_as_a_sync_var_and_kept_in_the_record() {
    let extra = Extra {
        prefabs: vec![json!({"prefabID": CHANDELIER, "path": "assets/test/chandelier.prefab", "type": "Chandelier",
            "typeChain": ["Chandelier", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": {}})],
        ..Default::default()
    };
    let mut l = Lab::joined(Harness::with_content(|_| {}, content(&extra)));
    let e = l.spawn(CHANDELIER, 1.5);
    l.c.h.sim.world_mut().insert_resource(SentLog::default());
    // longer, longer, shorter, then shorter past the minimum twice
    for shorten in [0u8, 0, 1, 1, 1] {
        l.call(e, "Chandelier.SERVER_AdjustChandelierLength", vec![shorten]);
        l.c.h.advance(Duration::from_millis(400));
    }
    let world = l.c.h.sim.world();
    let sent: Vec<(u32, Vec<u8>)> = world.resource::<SentLog>().0.iter().map(|(_, m, v)| (*m, v.clone())).collect();
    let want = [0.25f32, 0.5, 0.25, 0.0].map(|v| (1, v.to_le_bytes().to_vec()));
    assert_eq!(sent, want);
    let base = world.get::<Restored>(e).unwrap().0.base_entity.as_deref().unwrap();
    assert_eq!(base.sync_vars.as_deref(), Some(&[0u8; 4][..]), "a snapshot carries it");
}
