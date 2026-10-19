//! Our own inventory and loot session as the server last sent them, applied from decoded packets
//! so the client's dispatch and rsf-game's packet tap share one reducer.

use rsf_net::{NetReader, Packet};
use rsf_proto::generated::protobuf::{ItemContainer, PlayerUpdateLoot};
use rsf_proto::{Limits, Message};

use crate::client::Client;
use crate::inventory::{Inventory, ids as inv_ids};
use crate::world::CachedEntity;

pub mod ids {
    /// `PlayerLoot.SendUpdate` → `UpdateLoot(PlayerUpdateLoot)` to the looter.
    pub const UPDATE_LOOT: u32 = 1_748_134_015;
    /// `RPC_OpenLootPanel(string panelName)` to the looter, after the first `UpdateLoot`.
    pub const RPC_OPEN_LOOT_PANEL: u32 = 3_394_540_410;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loot {
    /// Looted entity net id; 0 = closed.
    pub entity: u64,
    pub panel: String,
    pub containers: Vec<ItemContainer>,
}

impl Loot {
    /// `UpdateLoot`: the session's containers, or the close (no entity, no item source).
    pub fn apply_update(&mut self, args: &[u8]) {
        let Ok(u) = PlayerUpdateLoot::decode(args, Limits::NONE) else {
            return;
        };
        if u.entity_id.0 == 0 && u.item_id.0 == 0 {
            *self = Loot::default();
            return;
        }
        self.entity = u.entity_id.0;
        self.containers = u.containers;
    }

    pub fn is_open(&self) -> bool {
        self.entity != 0
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerState {
    pub inventory: Inventory,
    pub loot: Loot,
}

impl PlayerState {
    /// Applies one server packet. `own` is our cached player (`None` before its first snapshot,
    /// which is matched by `own_userid` instead); RPCs to other players are ignored.
    pub fn apply(&mut self, own: Option<&CachedEntity>, own_userid: u64, packet: &Packet) {
        match packet {
            Packet::Entities(e) => {
                if let Some(p) = e.entity.base_player.as_deref()
                    && p.userid == own_userid
                    && let Some(inv) = p.inventory.as_deref()
                {
                    self.inventory.apply_snapshot(inv);
                }
            }
            // Belt and wear updates go to the whole group: only our player's are ours.
            Packet::RpcMessage(m) if own.is_some_and(|o| o.id == m.entity) => match m.name_id {
                inv_ids::UPDATED_ITEM_CONTAINER => self.inventory.apply_update(&m.args),
                ids::UPDATE_LOOT => self.loot.apply_update(&m.args),
                ids::RPC_OPEN_LOOT_PANEL => {
                    if let Ok(panel) = NetReader::new(&m.args).string() {
                        self.loot.panel = panel;
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

impl Client {
    pub fn state(&self) -> &PlayerState {
        &self.state
    }
}
