//! What plugins asked the server to do during one managed call: the outbox host callbacks fill
//! [`Effects`], which the caller takes once the call returned (the server applies them then).

use std::cell::RefCell;

use crate::abi::{Str, arg, guarded};
use crate::sites::{Route, Site};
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
/// `flags` = the `reads::METABOLISM` index, `value[0]` = the attribute's new `value`.
pub const WRITE_METABOLISM: u32 = 3;
/// `flags` = a gun's new `primaryMagazine.contents`.
pub const WRITE_MAGAZINE: u32 = 4;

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

/// `NetWrite.Send` of the stand-in's `Net.sv` (dotnet/RsfHost/NetServer.cs).
#[repr(C)]
pub struct PacketAbi {
    pub users: *const u64,
    pub user_count: usize,
    pub data: *const u8,
    pub len: usize,
    /// `Network.SendMethod`.
    pub method: u8,
    /// `Network.Priority`.
    pub priority: u8,
    pub channel: u8,
}

/// A packet built by vanilla's own writers in the stand-in: packet id first, then the message.
#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    /// Recipients by SteamID.
    pub users: Vec<u64>,
    pub data: Vec<u8>,
    pub method: u8,
    pub priority: u8,
    pub channel: u8,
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
    pub packets: Vec<Packet>,
    /// (user id, net id): `BasePlayer.SendEntitySnapshot`.
    pub snapshots: Vec<(u64, u64)>,
    /// Routed methods a plugin called itself: our port runs (after their patches ran).
    pub calls: Vec<(Site, Route)>,
    /// Storage containers a plugin changed: their whole new contents.
    pub containers: Vec<ContainerSet>,
    /// SpawnHandler edits and calls, as RsfHost/SpawnSync.cs words them (`populate::plugin`).
    pub spawn_commands: Vec<String>,
}

/// A storage entity's container as a plugin left it (RsfHost/ContainerSync.cs).
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerSet {
    pub net_id: u64,
    pub capacity: i32,
    pub items: Vec<crate::reads::ItemInfo>,
}

thread_local! {
    static OUTBOX: RefCell<Effects> = RefCell::default();
}

pub fn take_effects() -> Effects {
    OUTBOX.with(|o| std::mem::take(&mut *o.borrow_mut()))
}

/// `f`'s effects only: a call nested in a managed call in flight leaves that call's pending ones.
pub(crate) fn own_effects(f: impl FnOnce()) -> Effects {
    let outer = take_effects();
    f();
    OUTBOX.with(|o| std::mem::replace(&mut *o.borrow_mut(), outer))
}

/// The container sets the managed call in flight queued for `net_id`, out of its effects.
pub fn take_container_sets(net_id: u64) -> Vec<ContainerSet> {
    OUTBOX.with(|o| {
        let fx = &mut o.borrow_mut().containers;
        let (hit, rest) = std::mem::take(fx).into_iter().partition(|s| s.net_id == net_id);
        *fx = rest;
        hit
    })
}

pub(crate) fn push(f: impl FnOnce(&mut Effects)) {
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

pub(crate) extern "C" fn send_packet(p: *const PacketAbi) {
    if p.is_null() {
        return;
    }
    // SAFETY: valid for the call, as are its `users` and `data` buffers (null when empty).
    let packet = unsafe {
        let p = &*p;
        let slice = |ptr: *const u8, n: usize| if ptr.is_null() { &[][..] } else { std::slice::from_raw_parts(ptr, n) };
        let users = if p.users.is_null() { &[][..] } else { std::slice::from_raw_parts(p.users, p.user_count) };
        Packet { users: users.to_vec(), data: slice(p.data, p.len).to_vec(), method: p.method, priority: p.priority, channel: p.channel }
    };
    push(|fx| fx.packets.push(packet))
}

pub(crate) extern "C" fn set_container(net_id: u64, capacity: i32, items: *const crate::reads::ItemInfo, n: usize) {
    // SAFETY: `items` holds `n` entries for the call (null when empty).
    let items = if items.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(items, n) }.to_vec() };
    push(|fx| fx.containers.push(ContainerSet { net_id, capacity, items }))
}

pub(crate) extern "C" fn spawn_command(cmd: Str) {
    push(|fx| fx.spawn_commands.push(arg(cmd)))
}

pub(crate) extern "C" fn send_snapshot(user_id: u64, net_id: u64) {
    push(|fx| fx.snapshots.push((user_id, net_id)))
}
