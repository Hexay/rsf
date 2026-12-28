//! `CLIENT_HorseUpdate` of a horse spawned in a replay's window: no model, no saved record.

use rsf_net::Packet;

use super::harness::packets;
use super::horse_claim::{HORSE_UPDATE, SINGLE, Stable};
use super::metabolism_fixture::give;
use crate::vehicle::engine::Engine;

#[test]
fn a_spawned_horse_without_a_model_has_the_prefabs_stamina() {
    let mut s = Stable::for_sale();
    give(&mut s.h, 1, SINGLE, 1);
    let horse = s.horse;
    s.h.sim.world_mut().entity_mut(horse).remove::<Engine>();
    let mut out = s.claim(SINGLE);
    out.extend((0..5).flat_map(|_| s.h.advance(std::time::Duration::from_millis(200))).collect::<Vec<_>>());
    let sent: Vec<[f32; 2]> = packets(&out, 1)
        .iter()
        .filter_map(|p| if let Packet::RpcMessage(r) = p { Some(r) } else { None })
        .filter(|r| r.name_id == HORSE_UPDATE)
        .map(|r| [0, 4].map(|i| f32::from_le_bytes(r.args[i..i + 4].try_into().unwrap())))
        .collect();
    assert!(!sent.is_empty() && sent.iter().all(|&s| s == [30.0, 30.0]), "{sent:?}");
}
