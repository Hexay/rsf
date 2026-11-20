//! Traps: `BaseTrap` and its deployables — `BearTrap` (armed at ServerInit, springs on whoever enters
//! its trigger, re-armed by `RPC_Arm`) and `Landmine` (arms 1.5 s after ServerInit, a player entering
//! triggers it, leaving explodes it; `RPC_Disarm`'s 15 % roll). The trigger volume, corpse lookup,
//! damage and explosion are the engine's ([`TrapEnv`]); docs/server/DEPLOYABLES.md § Traps.

mod bear;
mod landmine;

pub use bear::{base_arm, delayed_fire, fire, on_attacked, radial_reset_corpses, rpc_arm};
pub use landmine::{EXPLOSION_LAYERS, explode, on_died, on_empty, rpc_disarm, save, trigger, try_explode};

use crate::env::{Env, traced};

/// `BaseEntity.Flags` the traps read: `On` = armed, `Open` = a landmine's triggered.
pub mod flags {
    pub const ON: i32 = 0x2;
    pub const OPEN: i32 = 0x8;
}

/// `Rust.DamageType` indices the traps use.
pub mod damage {
    pub const GENERIC: usize = 0;
    pub const SLASH: usize = 10;
    pub const BLUNT: usize = 11;
    pub const BITE: usize = 14;
    pub const STAB: usize = 15;
    /// `DamageTypeList.types.Length`
    pub const COUNT: usize = 28;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    BearTrap,
    Landmine,
}

impl Kind {
    pub fn class(self) -> &'static str {
        match self {
            Kind::BearTrap => "BearTrap",
            Kind::Landmine => "Landmine",
        }
    }
}

/// A landmine prefab's explosion fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LandmineDef {
    pub min_radius: f32,
    pub radius: f32,
    /// `damageTypes`: (DamageType, amount).
    pub damage: Vec<(i32, f32)>,
    pub vibration_level: i32,
}

/// A trap's server state.
#[derive(Debug, Clone, PartialEq)]
pub struct Trap {
    pub id: u64,
    pub kind: Kind,
    pub flags: i32,
    /// `transform.position`
    pub pos: [f32; 3],
    /// `BearTrap.hurtTarget`: the entered entity's net id.
    pub hurt_target: Option<u64>,
    /// `Landmine.blocked`: entered before it armed.
    pub blocked: bool,
    /// `Landmine.triggerPlayerID`
    pub trigger_player: u64,
}

impl Trap {
    pub fn new(id: u64, kind: Kind, pos: [f32; 3]) -> Self {
        Self { id, kind, flags: 0, pos, hurt_target: None, blocked: false, trigger_player: 0 }
    }

    pub fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }
}

/// What the trap ports ask the engine besides [`Env`].
pub trait TrapEnv: Env {
    /// `SetFlagLocal(flag, on)` / a `FlagsUpdateScope.Set`: `t.flags` and the engine's `OnFlagsChanged`.
    fn set_flag(&mut self, t: &mut Trap, flag: i32, on: bool);
    /// `SendNetworkUpdate()`
    fn send_network_update(&mut self, ent: u64);
    /// `Invoke(method, delay)` on the trap.
    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32);
    fn cancel_invoke(&mut self, ent: u64, method: &'static str);
    /// `Vis.Entities<BaseCorpse>(position, 5, Ragdoll)` → `ResetRemovalTime(duration)` on each.
    fn reset_corpses(&mut self, t: &Trap, duration: f32);
    /// `hurtTarget.ToBaseEntity()` still resolves (a live entity).
    fn alive(&mut self, ent: u64) -> bool;
    /// The `OnAttacked` override `ent`'s runtime type dispatches to (`BasePlayer.OnAttacked`, …).
    fn on_attacked_fn(&mut self, ent: u64) -> String;
    /// `target.OnAttacked(new HitInfo(trap, target, …))` with these damage types at `pos`.
    fn attack(&mut self, target: u64, trap: u64, types: &[f32; damage::COUNT], pos: [f32; 3]);
    /// `BaseCombatEntity.Hurt(amount)`: Generic, no attacker, with protection.
    fn hurt(&mut self, ent: u64, amount: f32);
    /// `base.OnAttacked(info)` of a bear trap (`BaseCombatEntity.OnAttacked`: notify, Hurt).
    fn base_on_attacked(&mut self, ent: u64);
    /// `CenterPoint()`
    fn center_point(&mut self, t: &Trap) -> [f32; 3];
    /// `Landmine.Explode`'s engine part: `health = +∞`, the effect, `DamageUtil.RadiusDamage(this,
    /// LookupPrefab(), center, …, EXPLOSION_LAYERS, useLineOfSight)`.
    fn radius_damage(&mut self, t: &Trap, def: &LandmineDef, center: [f32; 3]);
    /// `SeismicSensor.Notify(center, vibration)`
    fn seismic_notify(&mut self, center: [f32; 3], vibration: i32);
    fn is_destroyed(&mut self, ent: u64) -> bool;
    /// `Kill()`
    fn kill(&mut self, ent: u64);
    /// `player.GiveItem(ItemManager.CreateByName("trap.landmine"), PickedUp)`.
    fn give_landmine(&mut self, player: u64);
    /// `UnityEngine.Random.Range(int, int)`
    fn random_range_int(&mut self, min: i32, max: i32) -> i32;
    /// `UnityEngine.Random.Range(float, float)`
    fn random_range(&mut self, min: f32, max: f32) -> f32;
    /// The `OnTrapTrigger(trap, gameObject)` plugin hook: true = non-null, the trap does nothing.
    fn on_trigger(&mut self, _trap: u64, _ent: u64) -> bool {
        false
    }
}

/// port: BearTrap.Armed
/// port: Landmine.Armed
pub fn armed(env: &mut dyn TrapEnv, t: &Trap) -> bool {
    let f = format!("{}.Armed", t.kind.class());
    traced(env, &f, t.id, &[], |_| t.has(flags::ON))
}

/// port: Landmine.Triggered
pub fn triggered(env: &mut dyn TrapEnv, t: &Trap) -> bool {
    traced(env, "Landmine.Triggered", t.id, &[], |_| t.has(flags::OPEN))
}

/// port: BearTrap.ServerInit — after the server's `DecayEntity.ServerInit`
/// (the landmine's flags scope runs before it in vanilla; nothing it reads differs).
/// port: Landmine.ServerInit
pub fn server_init(env: &mut dyn TrapEnv, t: &mut Trap) {
    let f = format!("{}.ServerInit", t.kind.class());
    traced(env, &f, t.id, &[], |env| match t.kind {
        Kind::BearTrap => arm(env, t),
        Kind::Landmine => {
            set_flag_scope(env, t, flags::ON, false);
            env.invoke(t.id, "Arm", 1.5);
        }
    })
}

/// port: BearTrap.Arm
/// port: Landmine.Arm
pub fn arm(env: &mut dyn TrapEnv, t: &mut Trap) {
    match t.kind {
        Kind::BearTrap => traced(env, "BearTrap.Arm", t.id, &[], |env| {
            base_arm(env, t);
            radial_reset_corpses(env, t, 120.0);
        }),
        Kind::Landmine => traced(env, "Landmine.Arm", t.id, &[], |env| {
            env.set_flag(t, flags::ON, true);
            env.send_network_update(t.id);
        }),
    }
}

/// port: BearTrap.ObjectEntered — `ent`: the entered entity; `player`:
/// its userID when it is a `BasePlayer`.
/// port: Landmine.ObjectEntered
pub fn object_entered(env: &mut dyn TrapEnv, t: &mut Trap, ent: u64, player: Option<u64>) {
    let player = player.map(|u| (ent, u));
    let f = format!("{}.ObjectEntered", t.kind.class());
    traced(env, &f, t.id, &[], |env| match t.kind {
        Kind::BearTrap => {
            if armed(env, t) && !env.on_trigger(t.id, ent) {
                t.hurt_target = Some(ent);
                env.invoke(t.id, "DelayedFire", 0.05);
            }
        }
        Kind::Landmine => {
            if !armed(env, t) {
                env.cancel_invoke(t.id, "Arm");
                t.blocked = true;
            } else if !env.on_trigger(t.id, ent) {
                trigger(env, t, player);
            }
        }
    })
}

/// A `FlagsUpdateScope(SendNetworkUpdate).Set`: the update only when the flag changed.
fn set_flag_scope(env: &mut dyn TrapEnv, t: &mut Trap, flag: i32, on: bool) {
    if t.has(flag) != on {
        env.set_flag(t, flag, on);
        env.send_network_update(t.id);
    }
}
