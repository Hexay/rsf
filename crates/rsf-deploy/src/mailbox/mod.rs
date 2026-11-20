//! Mailboxes: `Mailbox` and its `DropBox` / `ApartmentMailbox`. A visitor's items go into the
//! `InputContainer`; `RPC_Submit` moves them into the inventory (On = new mail from a non-owner);
//! `Reserved1` marks a full `shouldMarkAsFull` box; the owner (per type: `PlayerIsOwner`) loots the
//! inventory. Containers, moves, drops and line of sight are the engine's ([`MailboxEnv`]);
//! docs/server/DEPLOYABLES.md § Mailboxes.

use serde_json::Value;

use crate::env::{Env, can_build, traced, traced_on};

/// `BaseEntity.Flags` a mailbox sets: `On` = mail from a non-owner, `Reserved1` = full.
pub mod flags {
    pub const ON: i32 = 0x2;
    pub const OPEN: i32 = 0x8;
    pub const RESERVED1: i32 = 0x80;
}

/// `ItemManager.Items.Note`'s itemid (`SubmitInputItems`' achievement).
pub const NOTE: i32 = 1_414_245_162;
pub const SEND_MAIL: &str = "SEND_MAIL";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mailbox,
    DropBox,
    ApartmentMailbox,
}

impl Kind {
    pub fn class(self) -> &'static str {
        match self {
            Kind::Mailbox => "Mailbox",
            Kind::DropBox => "DropBox",
            Kind::ApartmentMailbox => "ApartmentMailbox",
        }
    }
}

/// A mailbox prefab's fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MailboxDef {
    pub should_mark_as_full: bool,
    pub auto_submit_when_closed: bool,
    /// `allowedItems` (itemids).
    pub allowed_items: Vec<i32>,
    pub owner_panel: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mailbox {
    pub id: u64,
    pub kind: Kind,
    pub flags: i32,
    pub def: MailboxDef,
}

impl Mailbox {
    pub fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }
}

/// What a mailbox asks the engine. Players are (net id, SteamID).
pub trait MailboxEnv: Env {
    /// `ItemContainer.IsFull()` of the inventory.
    fn inventory_full(&mut self, m: &Mailbox) -> bool;
    fn input_capacity(&mut self, m: &Mailbox) -> i32;
    /// `InputContainer.GetSlot(slot)`: (uid, itemid).
    fn input_slot(&mut self, m: &Mailbox, slot: i32) -> Option<(u64, i32)>;
    /// `inventory.GetSlot(slot)`'s uid.
    fn inventory_slot(&mut self, m: &Mailbox, slot: i32) -> Option<u64>;
    /// `Item.MoveToContainer(inventory)` of input item `uid`, without the container callbacks.
    fn move_to_inventory(&mut self, m: &Mailbox, uid: u64) -> bool;
    /// `Item.Drop(GetDropPosition(), GetDropVelocity())` of inventory item `uid`, without callbacks.
    fn drop_item(&mut self, m: &Mailbox, uid: u64);
    /// `Effect.server.Run(mailDropSound, GetDropPosition())`.
    fn drop_sound(&mut self, m: &Mailbox);
    fn give_achievement(&mut self, player: u64, name: &str);
    /// `DropBox.PlayerBehind`: behind the box with a line of sight to its `EyePoint`.
    fn player_behind(&mut self, m: &Mailbox, player: u64) -> bool;
    /// `ApartmentMailbox.Room?.IsAuthed(userID)`; `None`: no room.
    fn room_authed(&mut self, m: &Mailbox, user: u64) -> Option<bool>;
    /// The entity's flag `flag` set to `on` (already in `m.flags`).
    fn set_flag(&mut self, m: &Mailbox, flag: i32, on: bool);
    fn send_network_update(&mut self, m: &Mailbox);
    /// `StorageContainer.PlayerStoppedLooting`: `Open` off (`flags::OPEN`), an update.
    fn base_stopped_looting(&mut self, m: &mut Mailbox, player: u64);
    /// `StorageContainer.CanOpenLootPanel`.
    fn base_can_open_loot_panel(&mut self, m: &Mailbox, player: u64, panel: &str) -> bool;
    /// `StorageContainer.PlayerOpenLoot(player, panel)`: an opened session sets `Open`.
    fn base_player_open_loot(&mut self, m: &mut Mailbox, player: u64, panel: &str) -> bool;
}

/// `using (StartSetFlags(SendNetworkUpdate)) Set(flag, on)`: an update when the flags changed.
fn set_flag_scope(env: &mut dyn MailboxEnv, m: &mut Mailbox, flag: i32, on: bool) {
    let old = m.flags;
    m.flags = if on { m.flags | flag } else { m.flags & !flag };
    if m.flags != old {
        env.set_flag(m, flag, on);
        env.send_network_update(m);
    }
}

/// port: Mailbox.PlayerIsOwner
/// port: DropBox.PlayerIsOwner
/// port: ApartmentMailbox.PlayerIsOwner
pub fn player_is_owner(env: &mut dyn MailboxEnv, m: &Mailbox, player: (u64, u64)) -> bool {
    let f = format!("{}.PlayerIsOwner", m.kind.class());
    traced(env, &f, m.id, &[], |env| match env.answer(&f).and_then(|v| v.as_bool()) {
        Some(b) => b,
        None => is_owner(env, m, player),
    })
}

fn is_owner(env: &mut dyn MailboxEnv, m: &Mailbox, player: (u64, u64)) -> bool {
    match m.kind {
        Kind::Mailbox => can_build(env, player.0),
        Kind::DropBox => traced(env, "DropBox.PlayerBehind", m.id, &[], |env| env.player_behind(m, player.0)),
        Kind::ApartmentMailbox => env.room_authed(m, player.1).unwrap_or(false),
    }
}

/// port: Mailbox.IsFull
pub fn is_full(env: &mut dyn MailboxEnv, m: &Mailbox) -> bool {
    traced(env, "Mailbox.IsFull", m.id, &[], |_| m.def.should_mark_as_full && m.has(flags::RESERVED1))
}

/// port: Mailbox.HasFreeSpace
pub fn has_free_space(env: &mut dyn MailboxEnv, m: &Mailbox) -> bool {
    traced(env, "Mailbox.HasFreeSpace", m.id, &[], |env| !env.inventory_full(m))
}

/// port: Mailbox.MarkFull
pub fn mark_full(env: &mut dyn MailboxEnv, m: &mut Mailbox, full: bool) {
    traced(env, "Mailbox.MarkFull", m.id, &[("full", Value::Bool(full))], |env| {
        let on = m.def.should_mark_as_full && full;
        set_flag_scope(env, m, flags::RESERVED1, on);
    })
}

/// port: Mailbox.OnItemAddedOrRemoved — of the inventory or the input (`StorageContainer`'s is empty).
pub fn on_item_added_or_removed(env: &mut dyn MailboxEnv, m: &mut Mailbox, added: bool) {
    traced(env, "Mailbox.OnItemAddedOrRemoved", m.id, &[("added", Value::Bool(added))], |env| {
        let free = has_free_space(env, m);
        mark_full(env, m, !free);
    })
}

/// port: Mailbox.ItemFilter — `allowedItems` when set; `None`: `StorageContainer.ItemFilter`.
pub fn item_filter(env: &mut dyn MailboxEnv, m: &Mailbox, itemid: i32, target_slot: i32) -> Option<bool> {
    if m.def.allowed_items.is_empty() {
        return None;
    }
    let args = [("targetSlot", Value::from(target_slot))];
    Some(traced(env, "Mailbox.ItemFilter", m.id, &args, |_| m.def.allowed_items.contains(&itemid)))
}

/// port: Mailbox.RPC_Submit
pub fn rpc_submit(env: &mut dyn MailboxEnv, m: &mut Mailbox, player: (u64, u64)) {
    traced(env, "Mailbox.RPC_Submit", m.id, &[], |env| {
        if !is_full(env, m) {
            submit_input_items(env, m, Some(player));
        }
    })
}

/// port: Mailbox.SubmitInputItems — every input item the inventory takes (its removal and
/// insertion each `OnItemAddedOrRemoved`), the drop sound; a non-owner's sets On.
pub fn submit_input_items(env: &mut dyn MailboxEnv, m: &mut Mailbox, from: Option<(u64, u64)>) {
    traced(env, "Mailbox.SubmitInputItems", m.id, &[], |env| {
        for i in 0..env.input_capacity(m) {
            let Some((uid, itemid)) = env.input_slot(m, i) else { continue };
            let moved = traced_on(env, "Item.MoveToContainer", None, &[("iTargetPos", Value::from(-1))], |env| {
                let moved = env.move_to_inventory(m, uid);
                if moved {
                    on_item_added_or_removed(env, m, false);
                    on_item_added_or_removed(env, m, true);
                }
                moved
            });
            if !moved {
                continue;
            }
            env.drop_sound(m);
            if let Some(p) = from
                && !player_is_owner(env, m, p)
            {
                set_flag_scope(env, m, flags::ON, true);
                if itemid == NOTE {
                    let args = [("name", Value::from(SEND_MAIL))];
                    traced(env, "BasePlayer.GiveAchievement", p.0, &args, |env| env.give_achievement(p.0, SEND_MAIL));
                }
            }
        }
    })
}

/// port: Mailbox.PlayerStoppedLooting — `autoSubmitWhenClosed`; a full box drops slot 0; the
/// base close; an owner's clears On.
pub fn player_stopped_looting(env: &mut dyn MailboxEnv, m: &mut Mailbox, player: (u64, u64)) {
    traced(env, "Mailbox.PlayerStoppedLooting", m.id, &[], |env| {
        if m.def.auto_submit_when_closed {
            submit_input_items(env, m, Some(player));
        }
        if is_full(env, m)
            && let Some(uid) = env.inventory_slot(m, 0)
        {
            traced_on(env, "Item.Drop", None, &[], |env| {
                env.drop_item(m, uid);
                on_item_added_or_removed(env, m, false);
            });
        }
        env.base_stopped_looting(m, player.0);
        if player_is_owner(env, m, player) {
            set_flag_scope(env, m, flags::ON, false);
        }
    })
}

/// port: Mailbox.PlayerOpenLoot — an owner gets `ownerPanel`.
pub fn player_open_loot(env: &mut dyn MailboxEnv, m: &mut Mailbox, player: (u64, u64), panel: &str) -> bool {
    let args = [("panelToOpen", Value::from(panel))];
    traced(env, "Mailbox.PlayerOpenLoot", m.id, &args, |env| {
        let owner = player_is_owner(env, m, player);
        let panel = if owner { m.def.owner_panel.clone() } else { panel.to_owned() };
        let args = [("panelToOpen", Value::from(panel.as_str()))];
        traced(env, "StorageContainer.PlayerOpenLoot", m.id, &args, |env| env.base_player_open_loot(m, player.0, &panel))
    })
}

/// port: Mailbox.AddContainers — `true`: the owner's inventory; `false`: the input.
pub fn loots_inventory(env: &mut dyn MailboxEnv, m: &Mailbox, player: (u64, u64)) -> bool {
    player_is_owner(env, m, player)
}

/// port: Mailbox.CanOpenLootPanel — `ownerPanel` for owners only; a full `shouldMarkAsFull` box
/// opens no other panel.
pub fn can_open_loot_panel(env: &mut dyn MailboxEnv, m: &Mailbox, player: (u64, u64), panel: &str) -> bool {
    let args = [("panelName", Value::from(panel))];
    traced(env, "Mailbox.CanOpenLootPanel", m.id, &args, |env| {
        if panel == m.def.owner_panel {
            return player_is_owner(env, m, player) && env.base_can_open_loot_panel(m, player.0, panel);
        }
        has_free_space(env, m) || !m.def.should_mark_as_full
    })
}
