//! A vanilla client packet with its ids remapped, re-encoded for our server. Ticks are decoded
//! against vanilla's stream and re-encoded against ours (the delta baselines differ once ids do).

use capdiff::names::Names;
use rsf_net::{ConsoleCommandC2S, NetReader, Packet, Payload, RpcMessage, TickStream};
use rsf_proto::generated::protobuf::{Attack, CreateBuilding, PlayerAttack, PlayerProjectileAttack, WireConnectionMessage};
use rsf_proto::{Limits, Message};

use crate::remap::Remap;
use crate::view::View;

#[derive(Default)]
pub struct Rewriter {
    pub remap: Remap,
    vanilla_ticks: TickStream,
    our_ticks: TickStream,
}

/// The entity id of an `entid <verb> <id>` console line.
pub fn entid_target(line: &str) -> Option<u64> {
    let mut words = line.split_whitespace();
    let cmd = words.next()?;
    if !["entid", "global.entid"].contains(&cmd.to_ascii_lowercase().as_str()) {
        return None;
    }
    words.next()?;
    words.next()?.trim_matches('"').parse().ok()
}

pub struct Ctx<'a> {
    pub van: &'a View,
    pub ours: &'a View,
    pub names: &'a Names,
}

impl Rewriter {
    /// Advances vanilla's tick baseline over a tick that is not replayed.
    pub fn skip_tick(&mut self, body: &[u8]) {
        _ = self.vanilla_ticks.decode(&tick_packet(body));
    }

    pub fn rewrite(&mut self, raw: &[u8], packet: Option<&Packet>, cx: &Ctx) -> Result<Vec<u8>, String> {
        match packet {
            Some(Packet::Tick(body)) => {
                // A tick vanilla could not decode either (NaN: "Invalid Packet") goes to ours as is.
                let Ok(mut t) = self.vanilla_ticks.decode(&tick_packet(body)) else {
                    return Ok(raw.to_vec());
                };
                t.active_item.0 = self.remap.id(t.active_item.0, cx.van, cx.ours);
                t.parent_id.0 = self.remap.id(t.parent_id.0, cx.van, cx.ours);
                self.our_ticks.encode(&t).map_err(|e| format!("tick: {e}"))
            }
            Some(Packet::RpcMessage(m)) => self.rpc(m, cx),
            Some(Packet::ConsoleCommandC2S(c)) => match self.entid(&c.0, cx).or_else(|| self.invite(&c.0, cx)) {
                Some(line) => ConsoleCommandC2S(line).encode().map_err(|e| e.to_string()),
                None => Ok(raw.to_vec()),
            },
            _ => Ok(raw.to_vec()),
        }
    }

    /// `entid <verb> <id>` (an admin's command on an entity it spawned) with the id remapped.
    fn entid(&mut self, line: &str, cx: &Ctx) -> Option<String> {
        let id = entid_target(line)?;
        let mut words = line.split_whitespace();
        let (cmd, verb) = (words.next()?, words.next()?);
        let ours = self.remap.id(id, cx.van, cx.ours);
        Some(format!("{cmd} {verb} {ours}"))
    }

    /// `relationshipmanager.sendinvite <id>` (the invited player's net id) with the id remapped.
    fn invite(&mut self, line: &str, cx: &Ctx) -> Option<String> {
        let mut words = line.split_whitespace();
        let cmd = words.next()?;
        if !cmd.eq_ignore_ascii_case("relationshipmanager.sendinvite") {
            return None;
        }
        let id: u64 = words.next()?.trim_matches('"').parse().ok()?;
        Some(format!("{cmd} {}", self.remap.id(id, cx.van, cx.ours)))
    }

    fn rpc(&mut self, m: &RpcMessage, cx: &Ctx) -> Result<Vec<u8>, String> {
        let mut out = RpcMessage {
            entity: self.remap.id(m.entity, cx.van, cx.ours),
            name_id: m.name_id,
            args: m.args.clone(),
        };
        let name = cx.names.get(m.name_id);
        match name.as_str() {
            "playerattack" => {
                let mut a: PlayerAttack = proto(&m.args)?;
                if let Some(at) = a.attack.as_deref_mut() {
                    self.attack(at, cx);
                }
                out.args = a.to_bytes().map_err(|e| e.to_string())?;
            }
            "onprojectileattack" => {
                let mut a: PlayerProjectileAttack = proto(&m.args)?;
                if let Some(at) = a.player_attack.as_deref_mut().and_then(|p| p.attack.as_deref_mut()) {
                    self.attack(at, cx);
                }
                out.args = a.to_bytes().map_err(|e| e.to_string())?;
            }
            "doplace" => {
                let mut b: CreateBuilding = proto(&m.args)?;
                b.entity.0 = self.remap.id(b.entity.0, cx.van, cx.ours);
                out.args = b.to_bytes().map_err(|e| e.to_string())?;
            }
            "rpc_makeconnection" => {
                let mut w: WireConnectionMessage = proto(&m.args)?;
                for id in [&mut w.input_id, &mut w.output_id] {
                    id.0 = self.remap.id(id.0, cx.van, cx.ours);
                }
                for a in &mut w.line_anchors {
                    a.parent_id.0 = self.remap.id(a.parent_id.0, cx.van, cx.ours);
                }
                out.args = w.to_bytes().map_err(|e| e.to_string())?;
            }
            name => {
                for &at in id_offsets(name) {
                    let Some(b) = out.args.get(at..at + 8) else { break };
                    let v = u64::from_le_bytes(b.try_into().map_err(|_| "short id")?);
                    let o = self.remap.id(v, cx.van, cx.ours);
                    out.args[at..at + 8].copy_from_slice(&o.to_le_bytes());
                }
            }
        }
        out.encode().map_err(|e| e.to_string())
    }

    fn attack(&mut self, a: &mut Attack, cx: &Ctx) {
        for id in [&mut a.hit_id, &mut a.src_parent_id, &mut a.dst_parent_id] {
            id.0 = self.remap.id(id.0, cx.van, cx.ours);
        }
    }
}

/// Byte offsets of raw u64 net/item ids in an RPC's args.
fn id_offsets(rpc: &str) -> &'static [usize] {
    match rpc {
        // ItemID, ItemContainerID, …
        "moveitem" => &[0, 8],
        // ItemID, command, …
        "itemcmd" => &[0],
        // the item's uid; the held entity's or its mod's net id
        "reqlighttoggle" | "reqlighttoggleentity" => &[0],
        // Handcuffs: the victim's net id
        "rpc_reqlock" => &[0],
        // Ray origin, Ray direction (2 × Vector3), EntityID
        "dodeploy" => &[24],
        // bool relative, Vector3, NetworkableId
        "rpc_startclimb" => &[13],
        // WireTool: EntityID, slot, …
        "rpc_wirestarted" | "rpc_requestclear" | "rpc_requestchangecolor" => &[0],
        // SprayCan: EntityID, skin or colour, …
        "changeitemskin" | "changewallpaper" | "server_setentitycolour" => &[0],
        _ => &[],
    }
}

fn proto<M: Message>(args: &[u8]) -> Result<M, String> {
    NetReader::new(args)
        .proto(Limits::rpc())
        .map_err(|e| format!("rpc args: {e}"))
}

fn tick_packet(body: &[u8]) -> Vec<u8> {
    let mut p = vec![rsf_net::MessageType::Tick.wire()];
    p.extend_from_slice(body);
    p
}
