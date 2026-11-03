//! Seeds built from our own encoders instead of recordings: a valid packet of every
//! client→server message type, and valid-shaped samples of every surface RPC aimed at its
//! declaring type. Deterministic, so the pool (and with it each generator seed) is stable.

use rsf_net::{
    ConsoleCommandC2S, DisconnectReason, Eac, GiveUserInformation, PROTOCOL, Payload, Ready, VoiceDataC2S,
    WorldRequest,
};
use rsf_proto::generated::protobuf::ClientReady;

use crate::case::hex;
use crate::generate::surface::{self, Surface};
use crate::rng::Rng;
use crate::seeds::Seed;
use crate::view::View;

/// Valid-shaped samples per surface RPC (different argument values).
const PER_RPC: usize = 2;
/// Console seeds: `Console` already draws from every surface command, these only feed mutation.
const CONSOLE: usize = 24;

pub fn seeds(surface: &Surface) -> Vec<Seed> {
    let mut rng = Rng::new(0x5EED);
    let mut out: Vec<Seed> = messages(&surface.console).into_iter().filter_map(|(ty, p)| p.ok().map(|p| plain(ty, &p))).collect();
    let view = View::default();
    for r in &surface.rpcs {
        for _ in 0..PER_RPC {
            if let Some((p, _)) = surface::encode(&mut rng, &view, r, 0, false) {
                out.push(Seed {
                    ty: "RPCMessage".into(),
                    name: Some(r.id),
                    own: r.ty == "BasePlayer",
                    on: Some(r.ty.clone()),
                    hex: hex(&p),
                    ..Seed::default()
                });
            }
        }
    }
    out
}

fn plain(ty: &str, p: &[u8]) -> Seed {
    Seed { ty: ty.into(), hex: hex(p), ..Seed::default() }
}

type Encoded = rsf_net::NetResult<Vec<u8>>;

/// Every non-RPC client→server layout (`rsf_net::Packet` c2s + both); `Tick` is built from live
/// state by `generate::tick`.
fn messages(console: &[surface::Command]) -> Vec<(&'static str, Encoded)> {
    let info = GiveUserInformation {
        userid: 76_561_190_000_900_000,
        protocol: PROTOCOL,
        os: "windows".into(),
        username: "synth".into(),
        token: vec![7; 32],
        language: "en".into(),
        ..Default::default()
    };
    let mut v: Vec<(&'static str, Encoded)> = vec![
        ("GiveUserInformation", info.encode()),
        ("Ready", Ready(ClientReady { global_networking: true, ..Default::default() }).encode()),
        ("Ready", Ready(ClientReady::default()).encode()),
        ("World", WorldRequest(WorldRequest::REQUEST).encode()),
        ("World", WorldRequest(0).encode()),
        ("VoiceData", VoiceDataC2S(vec![0; 64]).encode()),
        ("VoiceData", VoiceDataC2S(Vec::new()).encode()),
        ("EAC", Eac(vec![1, 2, 3, 4]).encode()),
        ("DisconnectReason", DisconnectReason("Disconnecting".into()).encode()),
    ];
    let step = (console.len() / CONSOLE).max(1);
    v.extend(console.iter().step_by(step).take(CONSOLE).map(|c| ("ConsoleCommand", ConsoleCommandC2S(c.name.clone()).encode())));
    v
}

#[cfg(test)]
mod tests {
    use super::seeds;
    use crate::generate::surface::{Command, Rpc, Surface};
    use rsf_net::{Direction, MessageType, Packet};

    #[test]
    fn every_seed_decodes_and_rpcs_aim_at_their_type() {
        let rpc = |ty: &str, id| Rpc { ty: ty.into(), name: format!("R{id}"), id, args: Vec::new() };
        let surface = Surface {
            rpcs: vec![rpc("BasePlayer", 1), rpc("Door", 2)],
            console: vec![Command { name: "global.status".into(), args: Vec::new() }],
        };
        let s = seeds(&surface);
        for seed in &s {
            assert!(Packet::decode(Direction::ClientToServer, &seed.raw()).is_ok(), "{} {}", seed.ty, seed.hex);
        }
        let types: std::collections::BTreeSet<&str> = s.iter().map(|x| x.ty.as_str()).collect();
        for t in [MessageType::GiveUserInformation, MessageType::Ready, MessageType::World, MessageType::VoiceData,
            MessageType::EAC, MessageType::DisconnectReason, MessageType::ConsoleCommand, MessageType::RPCMessage]
        {
            assert!(types.contains(t.name()), "no {} seed", t.name());
        }
        let door: Vec<_> = s.iter().filter(|x| x.name == Some(2)).collect();
        assert_eq!(door.len(), 2);
        assert!(door.iter().all(|x| x.on.as_deref() == Some("Door") && !x.own));
        assert!(s.iter().filter(|x| x.name == Some(1)).all(|x| x.own));
    }
}
