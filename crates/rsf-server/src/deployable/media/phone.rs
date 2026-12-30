//! `PhoneController` (telephones, phone booths, mobile phones): the call state machine and its
//! client RPCs. An unpowered telephone hangs up as soon as someone picks it up (vanilla's
//! `OnFlagsChanged`). Answering machines: `voicemail`.

use bevy_ecs::prelude::*;

use super::phone_book::{active_calls, register, telephone, unused_number};
use super::{Timer, timer};
use crate::base::flags::{BUSY, RESERVED1, RESERVED8};
use crate::deployable::ctx::{self, Args};
use rsf_proto::generated::protobuf::VoicemailEntry;

/// `Telephone.CallState`.
pub const IDLE: i32 = 0;
pub const DIALING: i32 = 1;
pub const RINGING: i32 = 2;
pub const IN_PROCESS: i32 = 3;

/// `Telephone.DialFailReason`.
pub mod fail {
    pub const TIMED_OUT: i32 = 0;
    pub const ENGAGED: i32 = 1;
    pub const WRONG_NUMBER: i32 = 2;
    pub const CALL_SELF: i32 = 3;
    pub const REMOTE_HANG_UP: i32 = 4;
    pub const NETWORK_BUSY: i32 = 5;
    pub const TIME_OUT_DURING_CALL: i32 = 6;
    pub const SELF_HANG_UP: i32 = 7;
}

/// `TelephoneManager.MaxConcurrentCalls` / `MaxCallLength`.
const MAX_CONCURRENT_CALLS: usize = 10;
const MAX_CALL_LENGTH: f32 = 120.0;
/// Telephone/MobilePhone `OnFlagsChanged`: `InvokeRepeating(WatchForDisconnects, 0, 0.1)`.
const WATCH_PERIOD: f32 = 0.1;
/// `PhoneController.CallWaitingTime`.
const CALL_WAITING_TIME: f32 = 24.0;

/// One `PhoneController`.
#[derive(Component, Debug, Clone, Default)]
pub struct Phone {
    pub number: i32,
    pub name: String,
    pub can_modify_name: bool,
    pub require_power: bool,
    pub require_parent: bool,
    pub mobile: bool,
    pub state: i32,
    pub active_call: Option<Entity>,
    pub current_player: Option<Entity>,
    pub last_dialed: i32,
    /// `savedNumbers` (null until the first add, as vanilla's).
    pub saved_numbers: Option<Vec<(i32, String)>>,
    /// `savedVoicemail` (null until the first one, but never on a telephone loaded from a save).
    pub voicemail: Option<Vec<VoicemailEntry>>,
}

fn get(world: &World, e: Entity) -> Option<Phone> {
    world.get::<Phone>(e).cloned()
}

fn with(world: &mut World, e: Entity, f: impl FnOnce(&mut Phone)) {
    if let Some(mut p) = world.get_mut::<Phone>(e) {
        f(&mut p);
    }
}

pub fn is_phone(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "Telephone") || ctx::is(world, e, "MobilePhone")
}

/// port: PhoneController.ServerInit (+ the classes' `Load`) — a saved phone keeps
/// its number, name, saved numbers and voicemail list; a new one draws a number. Held phones
/// are not server-initialised by ours, so a mobile phone is set up on its first call.
/// port: PhoneController.PostServerLoad
#[crate::probe::hit]
pub fn ensure(world: &mut World, e: Entity) {
    if world.get::<Phone>(e).is_some() || !is_phone(world, e) {
        return;
    }
    let mobile = ctx::is(world, e, "MobilePhone");
    let path = ctx::prefab(world, e).map(|p| p.path.to_ascii_lowercase()).unwrap_or_default();
    let booth = path.contains("phonebooth");
    // A loading record first: a held phone's `Restored` is gone by now (`persist::rehydrate::held`).
    let saved = world
        .get::<crate::persist::load::SavedRecord>(e)
        .and_then(|r| r.0.telephone.as_deref().cloned())
        .or_else(|| world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.telephone.as_deref().cloned()));
    let mut phone = Phone {
        can_modify_name: !booth,
        require_power: !mobile && !booth,
        require_parent: mobile,
        mobile,
        ..Default::default()
    };
    if let Some(t) = saved {
        phone.number = t.phone_number;
        phone.name = t.phone_name.unwrap_or_default();
        phone.last_dialed = t.last_number;
        phone.saved_numbers = t
            .saved_numbers
            .map(|d| d.entries.into_iter().map(|x| (x.phone_number, x.phone_name.unwrap_or_default())).collect());
        phone.voicemail = (!mobile).then_some(t.voicemail);
    } else if world.get_resource::<crate::stability::LoadingSave>().is_none() {
        phone.number = unused_number(world);
    }
    let number = phone.number;
    world.entity_mut(e).insert(phone);
    if !mobile || world.get::<crate::entity::held::Held>(e).is_some_and(|h| h.owner.is_some()) {
        register(world, e, number);
    }
}

/// `serverState`, the other phone's number: `SetClientState` to the group.
fn send_state(world: &mut World, e: Entity) {
    let Some(p) = get(world, e) else { return };
    let other = p.active_call.and_then(|o| world.get::<Phone>(o)).map_or(0, |o| o.number);
    ctx::rpc_group(world, e, "SetClientState", Args::new().i32(p.state).i32(other));
}

/// port: MobilePhone.ToggleRinging — `Reserved1` on the item's `MobileInventoryEntity`.
#[crate::probe::hit]
fn toggle_ringing(world: &mut World, e: Entity, on: bool) {
    let (Some(h), Some(owner)) = (
        world.get::<crate::entity::held::Held>(e).cloned(),
        crate::entity::held::owner_player(world, e),
    ) else {
        return;
    };
    let assoc = world.get::<crate::entity::inventory::PlayerInventory>(owner).and_then(|inv| {
        let (c, i) = inv.containers.find(h.item_uid)?;
        crate::entity::associated::entity_of(world, &inv.containers.0[c].items[i])
    });
    if let Some(a) = assoc {
        ctx::set(world, a, RESERVED1, on);
    }
}

/// port: PhoneController.SetPhoneStateWithPlayer
#[crate::probe::hit]
pub fn set_state_with_player(world: &mut World, e: Entity, state: i32) {
    with(world, e, |p| p.state = state);
    send_state(world, e);
    if get(world, e).is_some_and(|p| p.mobile) {
        toggle_ringing(world, e, state == RINGING);
    }
}

/// port: PhoneController.SetPhoneState
#[crate::probe::hit]
fn set_state(world: &mut World, e: Entity, state: i32) {
    if state == IDLE && get(world, e).is_some_and(|p| p.current_player.is_none()) {
        set_busy(world, e, false);
    }
    with(world, e, |p| p.state = state);
    send_state(world, e);
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| rsf_io::device::media::phone_state_set(io, id, matches!(state, RINGING | IN_PROCESS)));
    }
    if get(world, e).is_some_and(|p| p.mobile) {
        toggle_ringing(world, e, state == RINGING);
    }
}

/// Busy through `FlagsUpdateMode.SendNetworkUpdate`, then the phone classes' `OnFlagsChanged`:
/// an unpowered telephone hangs up; `WatchForDisconnects` runs while busy.
fn set_busy(world: &mut World, e: Entity, on: bool) {
    let was = ctx::has(world, e, BUSY);
    ctx::set(world, e, BUSY, on);
    let Some(p) = get(world, e).filter(|_| was != on) else { return };
    if on && p.require_power && !ctx::has(world, e, RESERVED8) {
        server_hang_up(world, e);
    }
    if !on {
        ctx::cancel(world, e, timer(Timer::PhoneWatch));
    } else if !ctx::is_invoking(world, e, timer(Timer::PhoneWatch)) {
        ctx::invoke_repeating(world, e, timer(Timer::PhoneWatch), 0.0, WATCH_PERIOD);
    }
}

/// port: PhoneController.ClearCurrentUser()
#[crate::probe::hit]
pub fn clear_current_user(world: &mut World, e: Entity) {
    with(world, e, |p| p.current_player = None);
    set_busy(world, e, false);
}

/// port: PhoneController.UpdateServerPlayer
#[crate::probe::hit]
pub fn update_server_player(world: &mut World, e: Entity, player: Entity) {
    if get(world, e).is_none_or(|p| p.current_player == Some(player)) {
        return;
    }
    with(world, e, |p| p.current_player = Some(player));
    set_busy(world, e, true);
}

/// port: PhoneController.OnDialFailed
#[crate::probe::hit]
pub fn on_dial_failed(world: &mut World, e: Entity, reason: i32) {
    set_state(world, e, IDLE);
    ctx::rpc_group(world, e, "ClientOnDialFailed", Args::new().i32(reason));
    with(world, e, |p| p.active_call = None);
    for t in [Timer::PhoneTimeOutCall, Timer::PhoneTriggerTimeOut, Timer::PhoneTimeOutDialing] {
        ctx::cancel(world, e, timer(t));
    }
}

/// port: PhoneController.ServerHangUp() — the other side gets `RemoteHangUp`.
#[crate::probe::hit]
pub fn server_hang_up(world: &mut World, e: Entity) {
    if let Some(other) = get(world, e).and_then(|p| p.active_call).filter(|&o| world.get::<Phone>(o).is_some()) {
        on_dial_failed(world, other, fail::REMOTE_HANG_UP);
    }
    on_dial_failed(world, e, fail::SELF_HANG_UP);
}

/// port: PhoneController.CanReceiveCall
#[crate::probe::hit]
fn can_receive_call(world: &World, e: Entity, p: &Phone) -> bool {
    if p.require_power && !ctx::has(world, e, RESERVED8) {
        return false;
    }
    !p.require_parent || world.get::<crate::entity::held::Held>(e).is_some_and(|h| h.owner.is_some())
}

/// port: PhoneController.CallPhone
#[crate::probe::hit]
pub fn call_phone(world: &mut World, e: Entity, number: i32) {
    let Some(me) = get(world, e) else { return };
    if number == me.number {
        return on_dial_failed(world, e, fail::CALL_SELF);
    }
    if active_calls(world) + 1 > MAX_CONCURRENT_CALLS {
        return on_dial_failed(world, e, fail::NETWORK_BUSY);
    }
    let Some(other) = telephone(world, number) else {
        return on_dial_failed(world, e, fail::WRONG_NUMBER);
    };
    let o = get(world, other).unwrap_or_default();
    if o.state == IDLE && can_receive_call(world, other, &o) {
        set_state(world, e, DIALING);
        with(world, e, |p| {
            p.last_dialed = number;
            p.active_call = Some(other);
        });
        with(world, other, |p| p.active_call = Some(e));
        set_state(world, other, RINGING);
        ctx::invoke(world, other, timer(Timer::PhoneTimeOutDialing), CALL_WAITING_TIME);
    } else {
        on_dial_failed(world, e, fail::ENGAGED);
        ctx::rpc_group(world, other, "OnIncomingCallDuringCall", Args::new());
    }
}

/// port: PhoneController.AnswerPhone
#[crate::probe::hit]
pub fn answer(world: &mut World, e: Entity, player: Entity) {
    ctx::cancel(world, e, timer(Timer::PhoneTimeOutDialing));
    let Some(other) = get(world, e).and_then(|p| p.active_call) else { return };
    update_server_player(world, e, player);
    begin_call(world, e);
    if world.get::<Phone>(other).is_some() {
        begin_call(world, other);
    }
}

/// port: PhoneController.BeginCall
#[crate::probe::hit]
fn begin_call(world: &mut World, e: Entity) {
    set_state_with_player(world, e, IN_PROCESS);
    ctx::invoke(world, e, timer(Timer::PhoneTimeOutCall), MAX_CALL_LENGTH);
}

/// port: PhoneController.TimeOutDialing — the callee keeps its `activeCallTo`, as vanilla's.
#[crate::probe::hit]
pub fn time_out_dialing(world: &mut World, e: Entity) {
    if let Some(caller) = get(world, e).and_then(|p| p.active_call).filter(|&c| world.get::<Phone>(c).is_some()) {
        super::voicemail::play_answering_message(world, caller, e);
    }
    set_state(world, e, IDLE);
}

/// port: PhoneController.TriggerTimeOut — the answering message is over.
#[crate::probe::hit]
pub fn trigger_time_out(world: &mut World, e: Entity) {
    on_dial_failed(world, e, fail::TIMED_OUT);
}

/// port: PhoneController.TimeOutCall
#[crate::probe::hit]
pub fn time_out_call(world: &mut World, e: Entity) {
    on_dial_failed(world, e, fail::TIME_OUT_DURING_CALL);
}

/// port: PhoneController.WatchForDisconnects (every 0.1 s while busy) — the user asleep, dead,
/// more than 5 m away, or gone.
#[crate::probe::hit]
pub fn watch_for_disconnects(world: &mut World, e: Entity) {
    let Some(p) = get(world, e) else { return };
    let gone = match p.current_player.filter(|&u| world.get_entity(u).is_ok()) {
        None => true,
        Some(u) => {
            let pl = world.get::<crate::entity::player::Player>(u);
            let asleep = pl.is_some_and(|x| x.has(crate::entity::player::flags::SLEEPING));
            let dead = pl.is_none_or(|x| x.lifestate != crate::entity::player::life::ALIVE);
            asleep || dead || distance(world, e, u) > 5.0
        }
    };
    if gone {
        server_hang_up(world, e);
        clear_current_user(world, e);
    }
    if ctx::has(world, e, BUSY) {
        ctx::rearm(world, e, timer(Timer::PhoneWatch), WATCH_PERIOD);
    }
}

/// A held phone sits in its owner's hand, so its owner's position stands for its own.
fn distance(world: &World, e: Entity, player: Entity) -> f32 {
    let at = crate::entity::held::owner_player(world, e).unwrap_or(e);
    let pos = |x: Entity| world.get::<crate::entity::Transform>(x).map(|t| t.position);
    match (pos(at), pos(player)) {
        (Some(a), Some(b)) => ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt(),
        _ => f32::MAX,
    }
}
