//! Per-packet handling shared by every phase: decode, handshake, entity cache, RPC reactions.

use bytes::Bytes;
use rsf_net::{Direction, Packet};
use tracing::{debug, info, warn};

use crate::client::Client;
use crate::error::{ClientError, Result};
use crate::inventory::ids as inv_ids;
use crate::rpc::ServerRpc;
use crate::world::player_flags;

impl Client {
    pub(crate) fn handle(&mut self, raw: &Bytes) -> Result<()> {
        let packet = match Packet::decode(Direction::ServerToClient, raw) {
            Ok(p) => p,
            Err(e) => {
                let id = raw.first().copied().unwrap_or(0);
                *self.report.undecodable.entry(id).or_default() += 1;
                warn!(id, len = raw.len(), "undecodable packet: {e}");
                return Ok(());
            }
        };
        *self
            .report
            .received
            .entry(format!("{:?}", packet.message_type()))
            .or_default() += 1;
        if let Some(tap) = &self.packet_tap {
            // A dropped receiver only means nobody watches any more.
            _ = tap.send(packet.clone());
        }
        if let Packet::DisconnectReason(r) = &packet {
            return Err(ClientError::Kicked(r.0.clone()));
        }
        for out in self.handshake.on_packet(&packet)? {
            self.conn
                .send_raw(out, RELIABLE, rsf_raknet::Priority::Normal)?;
        }
        if let Packet::Entities(e) = &packet
            && let Some(p) = e.entity.base_player.as_deref()
            && p.userid == self.cache.own_userid()
            && let Some(inv) = p.inventory.as_deref()
        {
            self.inventory.apply_snapshot(inv);
        }
        if self.cache.apply(&packet) {
            self.note_own_player();
            self.request_trees_once()?;
            return Ok(());
        }
        match &packet {
            // Belt and wear updates go to the whole group: only our player's are ours.
            Packet::RpcMessage(m) if m.name_id == inv_ids::UPDATED_ITEM_CONTAINER => {
                if self.cache.own_player().is_some_and(|o| o.id == m.entity) {
                    self.inventory.apply_update(&m.args);
                }
            }
            Packet::RpcMessage(m) if m.name_id == inv_ids::CLIENT_RECEIVE_TREES => {
                self.inventory.tree_cells += 1;
            }
            Packet::RpcMessage(m) => match ServerRpc::parse(m) {
                Ok(rpc) => self.on_rpc(rpc, m.entity),
                Err(e) => warn!(id = m.name_id, "bad RPC arguments: {e}"),
            },
            Packet::ConsoleReplicatedVars(v) => {
                info!(count = v.0.len(), "ConsoleReplicatedVars")
            }
            Packet::ConsoleCommandS2C(c) => {
                debug!(cmd = %c.0, "server console command");
                if let Some(n) = crate::gather::parse_note(&c.0) {
                    info!(itemid = n.0, amount = n.1, "note.inv");
                    self.report.notes.push(n);
                }
            }
            Packet::ConsoleMessage(c) => debug!(msg = %c.0, "console message"),
            _ => {}
        }
        Ok(())
    }

    fn on_rpc(&mut self, rpc: ServerRpc, entity: u64) {
        match rpc {
            ServerRpc::StartLoading => info!(entity, "RPC StartLoading"),
            ServerRpc::FinishLoading => {
                self.handshake.finished_loading();
                info!(
                    entities = self.cache.len(),
                    groups = self.cache.groups(),
                    "RPC FinishLoading: in game"
                );
            }
            ServerRpc::ForceViewAnglesTo(dir) => {
                debug!(?dir, "RPC ForceViewAnglesTo");
                if let Some(m) = &mut self.mover {
                    m.face(dir.clone());
                }
                self.facing = Some(dir);
            }
            ServerRpc::ForcePosition { pos, parent } => {
                self.report.corrections += 1;
                warn!(
                    ?pos,
                    parent, "RPC ForcePosition: server corrected our position"
                );
                if let Some(m) = &mut self.mover {
                    m.pos = pos;
                }
            }
            ServerRpc::Other(id) => debug!(entity, id, "RPC"),
        }
    }

    fn note_own_player(&mut self) {
        let Some(own) = self.cache.own_player() else {
            return;
        };
        let flags = own.player.as_ref().map_or(0, |p| p.flags);
        if self.own_flags != Some(flags) {
            info!(
                id = own.id,
                pos = ?own.pos,
                flags,
                sleeping = flags & player_flags::SLEEPING != 0,
                receiving_snapshot = flags & player_flags::RECEIVING_SNAPSHOT != 0,
                "own player snapshot"
            );
            self.own_flags = Some(flags);
        }
        self.report.server_pos = Some(own.pos.clone());
    }
}

pub(crate) const RELIABLE: rsf_raknet::Reliability = rsf_raknet::Reliability::ReliableOrdered;
