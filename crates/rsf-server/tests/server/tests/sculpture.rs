//! `BaseSculpture.SV_SendSculptureUpdate`: what vanilla's LZ4 decoder throws on kicks the sender.

use serde_json::json;

use super::blueprints::{Extra, Lab, content};
use super::harness::{Harness, kicked};

const SCULPTURE: u32 = 0x7200_0026;

/// The kick for a sent `block`.
fn sent(block: &[u8]) -> Option<String> {
    let chain = ["BaseSculpture", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    let prefab = json!({"prefabID": SCULPTURE, "path": "assets/test/sculpture.prefab", "type": chain[0], "typeChain": chain, "fields": {}});
    let mut l = Lab::joined(Harness::with_content(|_| {}, content(&Extra { prefabs: vec![prefab], ..Default::default() })));
    let e = l.spawn(SCULPTURE, 1.5);
    let args = [&(block.len() as u32).to_le_bytes()[..], block].concat();
    kicked(&l.call(e, "BaseSculpture.SV_SendSculptureUpdate", args), 1)
}

#[test]
fn a_block_vanillas_decoder_throws_on_kicks() {
    let why = Some("RPC Error in SV_SendSculptureUpdate".to_owned());
    // the recordings' calls: 11 vanilla kicks of this block
    assert_eq!(sent(&[0; 4]), why);
    // a literal run past the block's end, a match before the output's start, a block ending in a match
    assert_eq!(sent(&[0x50, 1, 2]), why);
    assert_eq!(sent(&[0x10, 0, 9, 0, 0x80, 0, 0, 0, 0, 0, 0, 0, 0]), why);
    assert_eq!(sent(&[0x10, 0, 1, 0]), why);
}

#[test]
fn a_block_it_reads_does_not() {
    assert_eq!(sent(&[]), None, "no bytes: not read at all");
    assert_eq!(sent(&[0]), None, "an empty sculpt");
    // `Sculpt.data` of 20 zeros: 3 literals, a match of 14, 5 literals
    assert_eq!(sent(&[0x3a, 0x12, 20, 0, 1, 0, 0x50, 0, 0, 0, 0, 0]), None);
    // a match of 15, 4 literals: its offset is within the last 8 bytes
    let late = [0x3b, 0x12, 20, 0, 1, 0, 0x40, 0, 0, 0, 0];
    assert_eq!(sent(&late).as_deref(), Some("RPC Error in SV_SendSculptureUpdate"));
}
