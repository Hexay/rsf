//! Our owner snapshot against vanilla's: the RustRelay fake player's own `Entities` in
//! out/tap/25675327/tap.jsonl is a `BasePlayer.Save` for its owner (docs/net/TAP.md).

use rsf_net::{Entities, Packet, Payload};
use rsf_proto::generated::protobuf::{BasePlayer, Entity, ItemContainer};

use super::harness::*;
use crate::entity::player::PLAYER_PREFAB;

fn hex(s: &str) -> Option<Vec<u8>> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

fn raw(line: &str) -> Option<Vec<u8>> {
    let start = line.find("\"raw\":\"")? + 7;
    let end = start + line[start..].find('"')?;
    hex(&line[start..end])
}

fn top_fields(e: &Entity) -> Vec<&'static str> {
    [
        ("baseNetworkable", e.base_networkable.is_some()),
        ("baseEntity", e.base_entity.is_some()),
        ("basePlayer", e.base_player.is_some()),
        ("baseCombat", e.base_combat.is_some()),
        ("parent", e.parent.is_some()),
    ]
    .into_iter()
    .filter_map(|(n, on)| on.then_some(n))
    .collect()
}

fn player_fields(p: &BasePlayer) -> Vec<&'static str> {
    [
        ("name", p.name.is_some()),
        ("userid", p.userid != 0),
        ("inventory", p.inventory.is_some()),
        ("metabolism", p.metabolism.is_some()),
        ("modelState", p.model_state.is_some()),
        ("playerFlags", p.player_flags != 0),
        ("heldEntity", p.held_entity.0 != 0),
        ("persistantData", p.persistant_data.is_some()),
        ("skinCol", p.skin_col != 0.0),
        ("skinTex", p.skin_tex != 0.0),
        ("skinMesh", p.skin_mesh != 0.0),
        ("currentTeam", p.current_team != 0),
        ("modifiers", p.modifiers.is_some()),
        ("missions", p.missions.is_some()),
        ("mortarCooldown", p.mortar_cooldown != 0.0),
    ]
    .into_iter()
    .filter_map(|(n, on)| on.then_some(n))
    .collect()
}

fn shape(c: &Option<Box<ItemContainer>>) -> Option<(i32, f32, i32, i32, i32)> {
    c.as_ref().map(|c| {
        (
            c.slots,
            c.temperature,
            c.flags,
            c.allowed_contents,
            c.volume,
        )
    })
}

#[test]
#[ignore = "needs out/tap/25675327/tap.jsonl (tools/tap-run.ps1)"]
fn owner_snapshot_fields_match_vanilla() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../out/tap/25675327/tap.jsonl"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let vanilla = text
        .lines()
        .filter(|l| l.contains("\"type\":\"Entities\""))
        .filter_map(raw)
        .filter_map(|b| Entities::decode(&b).ok())
        .find(|e| {
            e.entity.base_player.is_some()
                && e.entity.base_networkable.as_ref().map(|b| b.prefab_id) == Some(PLAYER_PREFAB)
        })
        .expect("a player.prefab snapshot in the capture")
        .entity;
    let mut h = Harness::new();
    let ours = packets(&h.join(1, 9), 1)
        .into_iter()
        .find_map(|p| match p {
            Packet::Entities(e) => Some(e.entity),
            _ => None,
        })
        .unwrap();
    assert_eq!(top_fields(&ours), top_fields(&vanilla));
    let (v, o) = (
        vanilla.base_player.as_deref().unwrap(),
        ours.base_player.as_deref().unwrap(),
    );
    let (vf, of) = (player_fields(v), player_fields(o));
    println!("vanilla basePlayer: {vf:?}\nours:    basePlayer: {of:?}");
    let missing: Vec<_> = vf.iter().filter(|f| !of.contains(f)).collect();
    assert!(
        missing.is_empty(),
        "vanilla has {missing:?} that we do not send"
    );
    // The capture's player is dead with no flags; ours is alive, sleeping, connected.
    let extra: Vec<_> = of.iter().filter(|f| !vf.contains(f)).collect();
    assert!(
        extra.iter().all(|f| **f == "playerFlags"),
        "extra {extra:?}"
    );
    let (vi, oi) = (
        v.inventory.as_deref().unwrap(),
        o.inventory.as_deref().unwrap(),
    );
    assert_eq!(shape(&oi.inv_main), shape(&vi.inv_main));
    assert_eq!(shape(&oi.inv_belt), shape(&vi.inv_belt));
    assert_eq!(shape(&oi.inv_wear), shape(&vi.inv_wear));
}
