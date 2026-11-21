//! A held entity's visibility states (in the owner's hand, on its holster bone) and the shield a
//! backpack slot holds, as a rack's mounted weapon and the owner's held item switch them.

use crate::env::{Env, traced};

/// `BaseEntity.Flags` the held-entity ports set.
pub mod flags {
    pub const DISABLED: i32 = 0x40;
    /// held
    pub const RESERVED4: i32 = 0x400;
    /// shield in hand
    pub const RESERVED13: i32 = 0x400000;
}

/// `HeldEntity.heldEntityVisState`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisState {
    #[default]
    Unset,
    Invis,
    Hand,
    Holster,
    GenericVis,
}

/// A held entity's server state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Held {
    pub id: u64,
    pub flags: i32,
    pub vis: VisState,
    /// `limitNetworking`
    pub limit_networking: bool,
    /// `canBeUsedWithShield`
    pub can_be_used_with_shield: bool,
    /// `handBone`
    pub hand_bone: String,
    /// `holsterInfo.holsterBone`
    pub holster_bone: String,
}

/// `player.inventory.GetAnyBackpack()` as UpdateShieldState reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backpack {
    /// `info.TryGetComponent<ItemModShield>`
    pub shield: bool,
    /// `isBroken`
    pub broken: bool,
    /// `GetHeldEntity() as HeldEntity` (net id).
    pub held: Option<u64>,
}

pub trait HeldEnv: Env {
    /// `HeldEntity.GetOwnerPlayer()` (net id; a dead or non-player parent: none).
    fn owner_player(&mut self, held: u64) -> Option<u64>;
    /// `GetBone(name)`: the bone id on the entity's model.
    fn get_bone(&mut self, held: u64, name: &str) -> u32;
    /// `SetParent(parent, bone)`.
    fn set_parent(&mut self, held: u64, parent: Option<u64>, bone: u32);
    /// `OnFlagsChanged(old, h.flags)` + `SendNetworkUpdate` (a `SendNetworkUpdate` scope's end).
    fn flags_changed(&mut self, h: &Held, old: i32);
    fn backpack(&mut self, player: u64) -> Option<Backpack>;
    /// `BasePlayer.WantsShieldOnBack()`.
    fn wants_shield_on_back(&mut self, player: u64) -> bool;
    /// The held entity `id` out of the world for a port to change ([`HeldEnv::put_held`] returns it).
    fn take_held(&mut self, id: u64) -> Option<Held>;
    fn put_held(&mut self, h: Held);
}

/// A `StartSetFlags(SendNetworkUpdate)` scope's end: a change runs OnFlagsChanged and the send.
fn end_scope(env: &mut dyn HeldEnv, h: &Held, old: i32) {
    if h.flags != old {
        env.flags_changed(h, old);
    }
}

fn set(h: &mut Held, flag: i32, on: bool) {
    h.flags = if on { h.flags | flag } else { h.flags & !flag };
}

/// The shared body of the Hand / Holster switches.
fn show_on_bone(env: &mut dyn HeldEnv, h: &mut Held, state: VisState, bone: &str) -> bool {
    if h.vis == state {
        return false;
    }
    h.vis = state;
    h.limit_networking = false;
    let old = h.flags;
    set(h, flags::DISABLED, false);
    end_scope(env, h, old);
    let owner = env.owner_player(h.id);
    let bone = env.get_bone(h.id, bone);
    env.set_parent(h.id, owner, bone);
    true
}

/// port: HeldEntity.UpdateVisibility_Hand
pub fn update_visibility_hand(env: &mut dyn HeldEnv, h: &mut Held) -> bool {
    traced(env, "HeldEntity.UpdateVisibility_Hand", h.id, &[], |env| {
        let bone = h.hand_bone.clone();
        show_on_bone(env, h, VisState::Hand, &bone)
    })
}

/// port: HeldEntity.UpdateVisiblity_Holster
pub fn update_visibility_holster(env: &mut dyn HeldEnv, h: &mut Held) -> bool {
    traced(env, "HeldEntity.UpdateVisiblity_Holster", h.id, &[], |env| {
        let bone = h.holster_bone.clone();
        show_on_bone(env, h, VisState::Holster, &bone)
    })
}

/// port: HeldEntity.UpdateShieldState — the backpack's shield in hand (Reserved13 on `h`, Reserved4
/// on the shield) when `h` is held and takes one, else on the back.
pub fn update_shield_state(env: &mut dyn HeldEnv, h: &mut Held, held: bool) {
    let args = [("bHeld", serde_json::Value::Bool(held))];
    traced(env, "HeldEntity.UpdateShieldState", h.id, &args, |env| {
        let Some(owner) = env.owner_player(h.id) else { return };
        let old = h.flags;
        shield_state_body(env, h, owner, held);
        end_scope(env, h, old);
    })
}

fn shield_state_body(env: &mut dyn HeldEnv, h: &mut Held, owner: u64, mut held: bool) {
    let Some(bp) = env.backpack(owner).filter(|b| b.shield) else {
        set(h, flags::RESERVED13, false);
        return;
    };
    let shield = bp.held.and_then(|id| env.take_held(id));
    if bp.broken {
        held = false;
    }
    let Some(mut s) = shield else { return };
    if h.can_be_used_with_shield && held && !env.wants_shield_on_back(owner) {
        let old = s.flags;
        update_visibility_hand(env, &mut s);
        set(&mut s, flags::RESERVED4, true);
        set(h, flags::RESERVED13, true);
        end_scope(env, &s, old);
    } else {
        update_visibility_holster(env, &mut s);
        let old = s.flags;
        set(&mut s, flags::RESERVED4, false);
        end_scope(env, &s, old);
        set(h, flags::RESERVED13, false);
    }
    env.put_held(s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct T {
        owner: Option<u64>,
        backpack: Option<Backpack>,
        on_back: bool,
        shield: Option<Held>,
        parents: Vec<(u64, Option<u64>, u32)>,
        changes: Vec<(u64, i32, i32)>,
    }

    impl Env for T {
        fn can_build(&mut self, _: u64) -> bool {
            false
        }
    }

    impl HeldEnv for T {
        fn owner_player(&mut self, _: u64) -> Option<u64> {
            self.owner
        }
        fn get_bone(&mut self, _: u64, name: &str) -> u32 {
            name.len() as u32
        }
        fn set_parent(&mut self, h: u64, p: Option<u64>, b: u32) {
            self.parents.push((h, p, b));
        }
        fn flags_changed(&mut self, h: &Held, old: i32) {
            self.changes.push((h.id, old, h.flags));
        }
        fn backpack(&mut self, _: u64) -> Option<Backpack> {
            self.backpack
        }
        fn wants_shield_on_back(&mut self, _: u64) -> bool {
            self.on_back
        }
        fn take_held(&mut self, _: u64) -> Option<Held> {
            self.shield.take()
        }
        fn put_held(&mut self, h: Held) {
            self.shield = Some(h);
        }
    }

    fn held(id: u64) -> Held {
        Held { id, hand_bone: "r_prop".into(), holster_bone: "spine3".into(), flags: flags::DISABLED, ..Held::default() }
    }

    #[test]
    fn hand_once_then_noop() {
        let mut env = T { owner: Some(7), ..T::default() };
        let mut h = held(1);
        assert!(update_visibility_hand(&mut env, &mut h));
        assert!(!update_visibility_hand(&mut env, &mut h));
        assert_eq!(h.flags, 0);
        assert_eq!(env.parents, [(1, Some(7), 6)]);
        assert_eq!(env.changes, [(1, flags::DISABLED, 0)]);
    }

    #[test]
    fn shield_to_hand_when_held() {
        let bp = Backpack { shield: true, broken: false, held: Some(2) };
        let mut env = T { owner: Some(7), backpack: Some(bp), shield: Some(held(2)), ..T::default() };
        let mut h = Held { can_be_used_with_shield: true, ..held(1) };
        update_shield_state(&mut env, &mut h, true);
        let s = env.shield.clone().unwrap_or_default();
        assert_eq!((s.vis, s.flags), (VisState::Hand, flags::RESERVED4));
        assert_eq!(h.flags, flags::DISABLED | flags::RESERVED13);
        assert_eq!(env.changes, [(2, flags::DISABLED, 0), (2, flags::DISABLED, flags::RESERVED4), (1, flags::DISABLED, h.flags)]);
    }

    #[test]
    fn broken_shield_holsters() {
        let bp = Backpack { shield: true, broken: true, held: Some(2) };
        let mut env = T { owner: Some(7), backpack: Some(bp), shield: Some(held(2)), ..T::default() };
        let mut h = Held { can_be_used_with_shield: true, flags: flags::RESERVED13, ..held(1) };
        update_shield_state(&mut env, &mut h, true);
        assert_eq!(env.shield.map(|s| s.vis), Some(VisState::Holster));
        assert_eq!(h.flags & flags::RESERVED13, 0);
    }

    #[test]
    fn no_owner_does_nothing() {
        let mut env = T::default();
        let mut h = Held { flags: flags::RESERVED13, ..held(1) };
        update_shield_state(&mut env, &mut h, false);
        assert_eq!(h.flags, flags::RESERVED13);
        assert!(env.changes.is_empty());
    }
}
