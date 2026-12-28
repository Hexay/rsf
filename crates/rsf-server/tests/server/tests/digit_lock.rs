//! DigitSendCodeLock.OnDigitEntered through its RPC: the digit count reaches the others once per change.

use std::time::Duration;

use serde_json::json;

use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use crate::entity::sync_vars::SentLog;

const LOCK: u32 = 0x7200_0023;

#[test]
fn the_digit_count_is_sent_when_it_changes() {
    let extra = Extra {
        prefabs: vec![json!({"prefabID": LOCK, "path": "assets/test/digitlock.prefab", "type": "DigitSendCodeLock",
            "typeChain": ["DigitSendCodeLock", "CodeLock", "BaseLock", "BaseEntity"], "fields": {}})],
        ..Default::default()
    };
    let mut l = Lab::joined(Harness::with_content(|_| {}, content(&extra)));
    let e = l.spawn(LOCK, 1.5);
    l.c.h.sim.world_mut().insert_resource(SentLog::default());
    for n in [2i16, 2, 5, -1, 3] {
        l.call(e, "DigitSendCodeLock.OnDigitEntered", n.to_le_bytes().to_vec());
        l.c.h.advance(Duration::from_millis(400));
    }
    let sent: Vec<(u32, Vec<u8>)> = l.c.h.sim.world().resource::<SentLog>().0.iter().map(|(_, m, v)| (*m, v.clone())).collect();
    assert_eq!(sent, [(1, vec![2, 0, 0, 0]), (1, vec![3, 0, 0, 0])]);
}
