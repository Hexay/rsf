//! What plugins asked the server to do during one managed call: the outbox host callbacks fill
//! [`Effects`], which the caller takes once the call returned (the server applies them then).

use std::cell::RefCell;

use crate::abi::{Str, arg, guarded};
use crate::world::SkyTime;

/// A plugin changed an entity proxy (dotnet/RsfHost/WriteBack.cs diffs proxies after each call).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityWrite {
    pub net_id: u64,
    pub kind: u32,
    /// `WRITE_FLAGS`: the new `BaseEntity.flags`.
    pub flags: i32,
    /// `WRITE_POSITION`: world position; `WRITE_HEALTH`: `[health, 0, 0]`.
    pub value: [f32; 3],
}

pub const WRITE_POSITION: u32 = 0;
pub const WRITE_FLAGS: u32 = 1;
pub const WRITE_HEALTH: u32 = 2;

/// `BasePlayer.GiveItem` / `PlayerInventory.GiveItem` of a plugin-created item.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemGive {
    pub user_id: u64,
    pub item_id: i32,
    pub amount: i32,
    pub skin: u64,
    /// `GiveItemReason`.
    pub reason: i32,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Effects {
    pub replies: Vec<String>,
    pub console: Vec<String>,
    /// (user id, message); user 0 = everyone.
    pub chat: Vec<(u64, String)>,
    /// (user id, built command line) to run on that client.
    pub client_commands: Vec<(u64, String)>,
    /// The last `TOD_Sky.Cycle` a plugin set.
    pub sky: Option<SkyTime>,
    /// In the order plugins made them.
    pub writes: Vec<EntityWrite>,
    pub gives: Vec<ItemGive>,
}

thread_local! {
    static OUTBOX: RefCell<Effects> = RefCell::default();
}

pub fn take_effects() -> Effects {
    OUTBOX.with(|o| std::mem::take(&mut *o.borrow_mut()))
}

fn push(f: impl FnOnce(&mut Effects)) {
    guarded(|| OUTBOX.with(|o| f(&mut o.borrow_mut())))
}

pub(crate) extern "C" fn reply(msg: Str) {
    push(|fx| fx.replies.push(arg(msg)))
}

pub(crate) extern "C" fn run_console(line: Str) {
    push(|fx| fx.console.push(arg(line)))
}

pub(crate) extern "C" fn chat(user_id: u64, msg: Str) {
    push(|fx| fx.chat.push((user_id, arg(msg))))
}

pub(crate) extern "C" fn client_command(user_id: u64, line: Str) {
    push(|fx| fx.client_commands.push((user_id, arg(line))))
}

pub(crate) extern "C" fn set_sky(time: *const SkyTime) {
    if !time.is_null() {
        // SAFETY: valid for the call.
        let t = unsafe { *time };
        push(|fx| fx.sky = Some(t))
    }
}

pub(crate) extern "C" fn entity_write(w: *const EntityWrite) {
    if !w.is_null() {
        // SAFETY: valid for the call.
        let w = unsafe { *w };
        push(|fx| fx.writes.push(w))
    }
}

pub(crate) extern "C" fn give_item(g: *const ItemGive) {
    if !g.is_null() {
        // SAFETY: valid for the call.
        let g = unsafe { *g };
        push(|fx| fx.gives.push(g))
    }
}
