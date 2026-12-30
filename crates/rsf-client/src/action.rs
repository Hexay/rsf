//! The player's actions as one enum, so a script and rsf-game drive them the same way. Buttons and
//! the attack RPC wait for the next tick ([`Pending`]); everything else is sent at once.

use rsf_net::{Payload, RpcMessage};
use rsf_proto::Message;
use rsf_raknet::Priority;
use tracing::info;

use crate::attack::{MeleeHit, player_attack};
use crate::client::Client;
use crate::dispatch::RELIABLE;
use crate::error::{ClientError, Result};
use crate::gather::ids as gather_ids;
use crate::inventory::ids as inv_ids;
use crate::movement::buttons;

pub mod ids {
    pub const ITEM_CMD: u32 = 3_482_449_460;
    /// `StorageContainer.RPC_OpenLoot` (no arguments).
    pub const RPC_OPEN_LOOT: u32 = 331_989_034;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// PlayerTick.activeItem from the next tick on; 0 holsters.
    Hold(u64),
    /// FIRE_PRIMARY on the next tick, then PlayerAttack to the held entity of the active item.
    Attack(MeleeHit),
    /// FIRE_PRIMARY on the next tick without a hit (swing at air).
    Swing,
    /// RPC Pickup on a collectible / dropped item.
    Pickup(u64),
    /// RPC_OpenLoot on a storage entity.
    OpenLoot(u64),
    /// RPC MoveItem on our player (also moves items out of an open loot container).
    MoveItem {
        item: u64,
        container: u64,
        slot: i8,
        amount: u32,
    },
    /// RPC ItemCmd "drop" on our player.
    Drop { item: u64, amount: i32 },
    /// RPC ItemCmd with a command without arguments ("study") on our player.
    ItemCmd(u64, String),
    /// console `inventory.endloot`.
    EndLoot,
    Console(String),
}

/// What the next sent tick carries besides the driver's input.
#[derive(Debug, Default)]
pub struct Pending {
    buttons: i32,
    after_tick: Vec<Vec<u8>>,
}

impl Pending {
    pub fn press(&mut self, buttons: i32) {
        self.buttons |= buttons;
    }

    /// The driver's buttons for this tick with the pressed ones OR'd in, once.
    pub fn tick_buttons(&mut self, driver: i32) -> i32 {
        driver | std::mem::take(&mut self.buttons)
    }

    /// Packets to send right after this tick.
    pub fn take_after_tick(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.after_tick)
    }
}

/// `PlayerInventory.MoveItem` args: `ItemID, ItemContainerID, Int8 slot, UInt32 amount, Int32
/// modifier`. Amount 0 moves the whole stack.
pub fn move_item_args(item: u64, container: u64, slot: i8, amount: u32) -> Vec<u8> {
    let mut args = item.to_le_bytes().to_vec();
    args.extend(container.to_le_bytes());
    args.push(slot as u8);
    args.extend(amount.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    args
}

/// `PlayerInventory.ItemCmd` args: `ItemID, String cmd`.
fn item_cmd_args(item: u64, cmd: &str) -> Vec<u8> {
    let mut args = item.to_le_bytes().to_vec();
    args.extend((cmd.len() as u32).to_le_bytes());
    args.extend(cmd.as_bytes());
    args
}

/// `item_cmd_args` for "drop": an `Int32 amount` follows.
pub fn drop_args(item: u64, amount: i32) -> Vec<u8> {
    let mut args = item_cmd_args(item, "drop");
    args.extend(amount.to_le_bytes());
    args
}

fn rpc_packet(entity: u64, name_id: u32, args: Vec<u8>) -> Result<Vec<u8>> {
    Ok(RpcMessage {
        entity,
        name_id,
        args,
    }
    .encode()?)
}

impl Client {
    pub(crate) fn rpc(&mut self, entity: u64, name_id: u32, args: Vec<u8>) -> Result<()> {
        let packet = rpc_packet(entity, name_id, args)?;
        self.conn.send_raw(packet, RELIABLE, Priority::Normal)?;
        Ok(())
    }

    /// Any packet as is (id byte first): the `mutate` bots' malformed messages.
    pub fn send_packet(&mut self, packet: Vec<u8>) -> Result<()> {
        self.conn.send_raw(packet, RELIABLE, Priority::Normal)
    }

    /// An extra tick `t`, sent now (`Mover::tick_with`).
    pub fn send_tick(&mut self, t: &rsf_proto::generated::global::PlayerTick) -> Result<()> {
        let mover = self.mover.as_mut().ok_or(ClientError::Protocol("not spawned".into()))?;
        let packet = mover.tick_with(t)?;
        self.send_packet(packet)
    }

    fn own_id(&self) -> Result<u64> {
        self.cache
            .own_player()
            .map(|e| e.id)
            .ok_or(ClientError::Protocol("no own player".into()))
    }

    fn active_item(&self) -> Result<u64> {
        self.mover
            .as_ref()
            .map(|m| m.active_item)
            .ok_or(ClientError::Protocol("not spawned".into()))
    }

    /// [`Action::Attack`] with a caller-built `PlayerAttack` (a bone on a player hit): FIRE_PRIMARY
    /// on the next tick, then the RPC to the held entity.
    pub fn attack_with(&mut self, held: u64, attack: &rsf_proto::generated::protobuf::PlayerAttack) -> Result<()> {
        let args = attack
            .to_bytes()
            .map_err(|e| ClientError::Protocol(format!("encoding PlayerAttack: {e}")))?;
        self.pending.press(buttons::FIRE_PRIMARY);
        self.pending.after_tick.push(rpc_packet(held, gather_ids::PLAYER_ATTACK, args)?);
        Ok(())
    }

    pub fn act(&mut self, a: Action) -> Result<()> {
        match a {
            Action::Hold(item) => {
                self.mover
                    .as_mut()
                    .ok_or(ClientError::Protocol("not spawned".into()))?
                    .active_item = item;
                info!(item, "holding");
            }
            Action::Attack(hit) => {
                let active = self.active_item()?;
                let held = self
                    .state
                    .inventory
                    .held_entity(active)
                    .ok_or(ClientError::Protocol(format!("item {active} holds nothing")))?;
                let args = player_attack(&hit, self.cache.get(hit.target))
                    .to_bytes()
                    .map_err(|e| ClientError::Protocol(format!("encoding PlayerAttack: {e}")))?;
                info!(target = hit.target, held, "PlayerAttack");
                let packet = rpc_packet(held, gather_ids::PLAYER_ATTACK, args)?;
                self.pending.press(buttons::FIRE_PRIMARY);
                self.pending.after_tick.push(packet);
            }
            Action::Swing => {
                self.active_item()?;
                self.pending.press(buttons::FIRE_PRIMARY);
            }
            Action::Pickup(entity) => {
                info!(entity, "Pickup");
                self.rpc(entity, gather_ids::PICKUP, Vec::new())?;
            }
            Action::OpenLoot(entity) => {
                info!(entity, "RPC_OpenLoot");
                self.rpc(entity, ids::RPC_OPEN_LOOT, Vec::new())?;
            }
            Action::MoveItem {
                item,
                container,
                slot,
                amount,
            } => {
                info!(item, container, slot, amount, "MoveItem");
                let own = self.own_id()?;
                let args = move_item_args(item, container, slot, amount);
                self.rpc(own, inv_ids::MOVE_ITEM, args)?;
            }
            Action::Drop { item, amount } => {
                info!(item, amount, "ItemCmd drop");
                let own = self.own_id()?;
                self.rpc(own, ids::ITEM_CMD, drop_args(item, amount))?;
            }
            Action::ItemCmd(item, command) => {
                info!(item, command, "ItemCmd");
                let own = self.own_id()?;
                self.rpc(own, ids::ITEM_CMD, item_cmd_args(item, &command))?;
            }
            Action::EndLoot => self.console("inventory.endloot")?,
            Action::Console(line) => self.console(&line)?,
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/action.rs"]
mod tests;
