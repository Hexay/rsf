//! Who may edit, lock and unlock a sign.

use serde_json::Value;

use super::{Class, Player, Sign};
use crate::env::{self, Env, traced};
use crate::flags::RESERVED3;

const ON: i32 = 0x2;

fn fn_name(s: &Sign, m: &str) -> String {
    format!("{}.{m}", s.class.name())
}

fn player_arg(p: &Player) -> [(&'static str, Value); 1] {
    [("player", Value::from(p.id))]
}

/// `HeldEntityCheck`: a `RequiredHeldEntity` must be the held item.
fn held_check(s: &Sign, p: &Player) -> bool {
    s.required_held.is_none_or(|need| p.held_item == Some(need))
}

/// port: Signage.CanUpdateSign
/// port: CarvablePumpkin.CanUpdateSign
/// port: PhotoFrame.CanUpdateSign
/// — Signage's admin pass is gated by `AdminsCanAlwaysUpdateSigns` and it also checks the held item
/// and a rentable shop parent.
pub fn can_update_sign(env: &mut dyn Env, s: &Sign, p: &Player, admins_always: bool) -> bool {
    traced(env, &fn_name(s, "CanUpdateSign"), s.id, &player_arg(p), |env| {
        let signage = s.class == Class::Signage;
        if (!signage || admins_always) && p.admin_or_dev() {
            return true;
        }
        if !env::can_build(env, p.id) {
            return false;
        }
        if s.locked() {
            return p.userid == s.owner_id;
        }
        if !signage {
            return true;
        }
        if !held_check(s, p) {
            return false;
        }
        match s.rentable_shop_owner {
            Some(shop_owner) => s.flags & ON != 0 && shop_owner == p.owner_id,
            None => true,
        }
    })
}

/// `CanUpdateSign` as a callee (see `Env::answer`).
fn update_check(env: &mut dyn Env, s: &Sign, p: &Player, admins_always: bool) -> bool {
    let f = fn_name(s, "CanUpdateSign");
    match env.answer(&f).and_then(|v| v.as_bool()) {
        Some(b) => traced(env, &f, s.id, &player_arg(p), |_| b),
        None => can_update_sign(env, s, p, admins_always),
    }
}

/// port: Signage.CanUnlockSign
/// port: CarvablePumpkin.CanUnlockSign
/// port: PhotoFrame.CanUnlockSign
/// — Signage's `Reserved3` (`BlockUnlocking`) keeps it locked.
pub fn can_unlock_sign(env: &mut dyn Env, s: &Sign, p: &Player, admins_always: bool) -> bool {
    traced(env, &fn_name(s, "CanUnlockSign"), s.id, &player_arg(p), |env| {
        if !s.locked() {
            return false;
        }
        if s.class == Class::Signage && (s.flags & RESERVED3 != 0 || !held_check(s, p)) {
            return false;
        }
        update_check(env, s, p, admins_always)
    })
}

/// port: Signage.CanLockSign
/// port: CarvablePumpkin.CanLockSign
/// port: PhotoFrame.CanLockSign
pub fn can_lock_sign(env: &mut dyn Env, s: &Sign, p: &Player, admins_always: bool) -> bool {
    traced(env, &fn_name(s, "CanLockSign"), s.id, &player_arg(p), |env| {
        if s.locked() || (s.class == Class::Signage && !held_check(s, p)) {
            return false;
        }
        update_check(env, s, p, admins_always)
    })
}
