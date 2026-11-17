//! `CodeLock`: codes and guest codes, the whitelist and guest list, lock/unlock, wrong-code
//! shocks and the entry lockout (`codelock.maxfailedattempts`, `codelock.lockoutcooldown`).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};
use rsf_plugins::Hook;
use rsf_proto::generated::protobuf::{CodeLock as ProtoCodeLock, Entity as ProtoEntity};

use super::flags::{self, LOCKED, RESERVED11};
use super::lock::{Kind, LockState, effect, fields, user};
use crate::combat::hit::HitInfo;
use crate::entity::NetworkDirty;
use crate::net::ConnId;
use crate::sim::SimTime;

pub const RPC_CHANGE_CODE: u32 = 4_013_784_361;
pub const TRY_LOCK: u32 = 2_626_067_433;
pub const TRY_UNLOCK: u32 = 1_718_262;
pub const UNLOCK_WITH_CODE: u32 = 418_605_506;

/// `codelock.maxfailedattempts` / `codelock.lockoutcooldown` (convars.json defaults).
const MAX_FAILED_ATTEMPTS: f32 = 8.0;
const LOCKOUT_COOLDOWN: f32 = 900.0;
/// `CodeLock.blockwarning`.
const BLOCK_WARNING: (&str, &str) = (
    "codelock.blockwarning",
    "Further failed attempts will block code entry for some time",
);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Code {
    pub code: String,
    pub guest_code: String,
    pub whitelist: Vec<u64>,
    pub guests: Vec<u64>,
    pub has_code: bool,
    pub has_guest_code: bool,
    pub wrong_codes: i32,
    pub last_wrong_time: Option<f32>,
    /// The `ClearCodeEntryBlocked` invoke.
    pub unblock_at: Option<f32>,
}

impl Code {
    pub fn is_authed(&self, userid: u64) -> bool {
        self.whitelist.contains(&userid) || self.guests.contains(&userid)
    }
}

pub fn rpc_name(id: u32) -> Option<&'static str> {
    Some(match id {
        RPC_CHANGE_CODE => "RPC_ChangeCode",
        TRY_LOCK => "TryLock",
        TRY_UNLOCK => "TryUnlock",
        UNLOCK_WITH_CODE => "UnlockWithCode",
        _ => return None,
    })
}

fn code(world: &World, l: Entity) -> Option<Code> {
    match &world.get::<LockState>(l)?.kind {
        Kind::Code(c) => Some((**c).clone()),
        Kind::Key(_) => None,
    }
}

fn with_code(world: &mut World, l: Entity, f: impl FnOnce(&mut Code)) {
    if let Some(mut s) = world.get_mut::<LockState>(l)
        && let Kind::Code(c) = &mut s.kind
    {
        f(c);
    }
}

/// port: CodeLock.OnTryToOpen / OnTryToClose — unlocked, or a listed player (unlock effect);
/// else the denied effect.
#[crate::probe::hit]
pub fn on_try(world: &mut World, l: Entity, player: Entity) -> bool {
    if !flags::has(world, l, LOCKED) {
        return true;
    }
    let ok = code(world, l).is_some_and(|c| c.is_authed(user(world, player)));
    let f = fields(world, l).unwrap_or_default();
    let fx = if ok { f.effect_unlocked } else { f.effect_denied };
    effect(world, l, fx.as_deref());
    ok
}

pub fn on_rpc(world: &mut World, player: Entity, l: Entity, id: u32, args: &[u8]) -> NetResult<()> {
    let mut r = NetReader::new(args);
    match id {
        RPC_CHANGE_CODE => change_code(world, player, l, &mut r)?,
        TRY_LOCK => try_lock(world, player, l),
        TRY_UNLOCK => try_unlock(world, player, l),
        _ => unlock_with_code(world, player, l, &mut r)?,
    }
    Ok(())
}

/// `StringEx.IsNumeric`: .NET's `^[0-9]+$`, whose `$` also matches before a final newline.
fn is_numeric(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// port: CodeLock.RPC_ChangeCode — `String code, Bit guest`; the first code locks the lock.
#[crate::probe::hit]
fn change_code(world: &mut World, player: Entity, l: Entity, r: &mut NetReader) -> NetResult<()> {
    if !crate::loot::pickup::can_interact(world, player) {
        tracing::debug!(target: "rsf_server::validate", "RPC_ChangeCode: CanInteract failed");
        return Ok(());
    }
    let text = r.game_string(256)?;
    let guest = r.bool()?;
    let Some(c) = code(world, l) else {
        return Ok(());
    };
    let len = text.encode_utf16().count();
    let locked = flags::has(world, l, LOCKED);
    if locked || len != 4 || !is_numeric(&text) || (!c.has_code && guest) {
        tracing::debug!(target: "rsf_server::validate",
            "RPC_ChangeCode refused (locked {locked}, code {text:?}, guest {guest}, has code {})",
            c.has_code);
        return Ok(());
    }
    if crate::plugins::interact_hooks::change_code(world, Hook::CanChangeCode, player, l, &text, guest) {
        return Ok(());
    }
    if !c.has_code && !guest {
        flags::set(world, l, LOCKED, true);
    }
    let who = user(world, player);
    let changed = text.clone();
    with_code(world, l, |c| {
        if guest {
            c.guest_code = text;
            c.has_guest_code = !c.guest_code.is_empty();
            c.guests = vec![who];
        } else {
            c.code = text;
            c.has_code = !c.code.is_empty();
            c.whitelist = vec![who];
        }
    });
    let fx = fields(world, l).and_then(|f| f.effect_code_changed);
    effect(world, l, fx.as_deref());
    world.entity_mut(l).insert(NetworkDirty);
    mark_group_upkeep_dirty(world, l);
    crate::plugins::interact_hooks::change_code(world, Hook::OnCodeChanged, player, l, &changed, guest);
    Ok(())
}

/// port: CodeLock.MarkGroupUpkeepDirty — the parent's cupboard recalculates its group upkeep.
#[crate::probe::hit]
fn mark_group_upkeep_dirty(world: &mut World, l: Entity) {
    if let Some(tc) = super::slots::parent_of(world, l)
        .filter(|&p| world.get::<crate::building::Decay>(p).is_some())
        .and_then(|p| crate::privilege::decay::entity_privilege(world, p))
    {
        crate::privilege::cupboard::recalculate_group_upkeep(world, tc);
    }
}

/// port: CodeLock.TryUnlock — a whitelisted player, entry not blocked.
#[crate::probe::hit]
fn try_unlock(world: &mut World, player: Entity, l: Entity) {
    if crate::loot::pickup::can_interact(world, player)
        && flags::has(world, l, LOCKED)
        && !crate::plugins::interact_hooks::pair(world, Hook::CanUnlock, player, l)
        && !flags::has(world, l, RESERVED11)
        && code(world, l).is_some_and(|c| c.whitelist.contains(&user(world, player)))
    {
        let fx = fields(world, l).and_then(|f| f.effect_unlocked);
        effect(world, l, fx.as_deref());
        flags::set(world, l, LOCKED, false);
    }
}

/// port: CodeLock.TryLock — a whitelisted player and a 4-character code.
#[crate::probe::hit]
fn try_lock(world: &mut World, player: Entity, l: Entity) {
    if crate::loot::pickup::can_interact(world, player)
        && !flags::has(world, l, LOCKED)
        && code(world, l).is_some_and(|c| c.code.encode_utf16().count() == 4)
        && !crate::plugins::interact_hooks::pair(world, Hook::CanLock, player, l)
        && code(world, l).is_some_and(|c| c.whitelist.contains(&user(world, player)))
    {
        let fx = fields(world, l).and_then(|f| f.effect_locked);
        effect(world, l, fx.as_deref());
        flags::set(world, l, LOCKED, true);
    }
}

/// port: CodeLock.UnlockWithCode — `String code`: the code whitelists, the guest code (when set)
/// guest-lists; a wrong one shocks `(wrongCodes + 1) × 5` ElectricShock without protection,
/// warns past 5, and blocks entry at `maxFailedAttempts` for `lockoutCooldown` s.
#[crate::probe::hit]
fn unlock_with_code(world: &mut World, player: Entity, l: Entity, r: &mut NetReader) -> NetResult<()> {
    if !crate::loot::pickup::can_interact(world, player)
        || !flags::has(world, l, LOCKED)
        || flags::has(world, l, RESERVED11)
    {
        return Ok(());
    }
    let text = r.game_string(256)?;
    if crate::plugins::world_hooks::code_entered(world, l, player, &text) {
        return Ok(());
    }
    let Some(c) = code(world, l) else {
        return Ok(());
    };
    let (is_guest, is_code) = (text == c.guest_code, text == c.code);
    let f = fields(world, l).unwrap_or_default();
    let now = world.resource::<SimTime>().seconds();
    if !is_code && !(c.has_guest_code && is_guest) {
        let reset = c.last_wrong_time.is_none_or(|t| now > t + 60.0);
        let wrong = if reset { 0 } else { c.wrong_codes };
        effect(world, l, f.effect_denied.as_deref());
        effect(world, l, f.effect_shock.as_deref());
        shock(world, player, l, (wrong + 1) as f32 * 5.0);
        let wrong = wrong + 1;
        if wrong > 5 {
            crate::base::toast(world, player, 1, BLOCK_WARNING);
        }
        let block = wrong as f32 >= MAX_FAILED_ATTEMPTS;
        if block {
            flags::set(world, l, RESERVED11, true);
        }
        with_code(world, l, |c| {
            c.wrong_codes = wrong;
            c.last_wrong_time = Some(now);
            if block {
                c.unblock_at = Some(now + LOCKOUT_COOLDOWN);
            }
        });
        return Ok(());
    }
    world.entity_mut(l).insert(NetworkDirty);
    let who = user(world, player);
    if is_code {
        if !c.whitelist.contains(&who) {
            effect(world, l, f.effect_code_changed.as_deref());
            with_code(world, l, |c| {
                c.whitelist.push(who);
                c.wrong_codes = 0;
            });
            mark_group_upkeep_dirty(world, l);
        }
    } else if is_guest && !c.guests.contains(&who) {
        effect(world, l, f.effect_code_changed.as_deref());
        with_code(world, l, |c| c.guests.push(who));
        mark_group_upkeep_dirty(world, l);
    }
    Ok(())
}

/// `BasePlayer.Hurt(amount, ElectricShock, lock, useProtection: false)`.
fn shock(world: &mut World, player: Entity, l: Entity, amount: f32) {
    let at = crate::entity::bounds::position(world, player).unwrap_or_default();
    let from = crate::entity::bounds::position(world, l).unwrap_or_default();
    let t = crate::truth::fields::damage_type("ElectricShock").unwrap_or(20);
    let mut info = HitInfo::new_damage(Some(l), player, t, amount, at, from);
    info.use_protection = false;
    crate::combat::player::hurt(world, player, &mut info);
}

/// port: CodeLock.ClearCodeEntryBlocked — the lockout invoke, every frame.
#[crate::probe::hit]
pub fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let due: Vec<Entity> = world
        .query::<(Entity, &LockState)>()
        .iter(world)
        .filter(|(_, s)| matches!(&s.kind, Kind::Code(c) if c.unblock_at.is_some_and(|t| t <= now)))
        .map(|(e, _)| e)
        .collect();
    for l in due {
        flags::set(world, l, RESERVED11, false);
        with_code(world, l, |c| {
            c.unblock_at = None;
            c.wrong_codes = 0;
        });
    }
}

/// port: CodeLock.Save (network) — `hasCode`, `hasGuestCode`, the viewer's `hasAuth`/`hasGuestAuth`.
#[crate::probe::hit]
pub fn save(world: &World, l: Entity, viewer: ConnId, msg: &mut ProtoEntity) {
    let Some(c) = code(world, l) else {
        return;
    };
    let uid = super::viewer_userid(world, viewer);
    msg.code_lock = Some(Box::new(ProtoCodeLock {
        has_code: !c.code.is_empty(),
        has_guest_code: !c.guest_code.is_empty(),
        has_auth: c.whitelist.contains(&uid),
        has_guest_auth: c.guests.contains(&uid),
        pv: None,
    }));
}
