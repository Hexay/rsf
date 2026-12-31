//! Flags map classes set in `Spawn`/`ServerInit` on a fresh spawn (a loaded one keeps its saved
//! flags). Checked against truth `mapspawn.json`'s post-spawn flags (docs/server/SERVER.md
//! § Fresh world).

use bevy_ecs::prelude::*;

use crate::base::flags::{ON, RESERVED1, RESERVED2, RESERVED3, RESERVED8, set_local};
use crate::deployable::ctx;

fn field_i64(world: &World, e: Entity, name: &str) -> Option<i64> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)?.as_i64()
}

fn field_bool(world: &World, e: Entity, name: &str) -> bool {
    ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(name)?.as_bool()).unwrap_or(false)
}

/// After the IO node exists (its flags are the entity's from then on).
pub fn server_init(world: &mut World, e: Entity) {
    if world.contains_resource::<crate::stability::LoadingSave>() {
        return;
    }
    card_reader(world, e);
    npc_auto_turret(world, e);
    elevator_static(world, e);
}

/// port: CardReader.ServerInit — `AccessLevel1..3` (Reserved1..3) from `accessLevel`.
#[crate::probe::hit]
fn card_reader(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "CardReader") {
        return;
    }
    let level = field_i64(world, e, "accessLevel").unwrap_or(0);
    for (k, flag) in [RESERVED1, RESERVED2, RESERVED3].into_iter().enumerate() {
        set_local(world, e, flag, level == k as i64 + 1);
    }
}

/// CardReader's AccessLevel1..3.
pub const ACCESS_LEVELS: [i32; 3] = [RESERVED1, RESERVED2, RESERVED3];

/// A map card reader's scene `accessLevel` (not in truth's prefab fields): its AccessLevel flags as
/// vanilla's spawn left them (`dumped`, mapspawn.json).
pub fn scene_access_level(world: &mut World, e: Entity, dumped: i32) {
    if ctx::is(world, e, "CardReader") {
        let mut level = 0;
        for (k, flag) in ACCESS_LEVELS.into_iter().enumerate() {
            set_local(world, e, flag, dumped & flag != 0);
            if dumped & flag != 0 {
                level = k as i32 + 1;
            }
        }
        // CardReader.Save's accessLevel
        if let Some(mut p) = world.get_mut::<crate::io::spawn::IoProto>(e) {
            p.0.generic_int1 = level;
        }
    }
}

/// port: NPCShopKeeper.PostInitShared on a fresh spawn — `GetMachineAtPosition(1 m)`, the ref,
/// then `SetAttachedNPC`: the machine's Reserved11. After every map entity spawned (ours spawns in
/// key order, the machine may come later).
#[crate::probe::hit]
pub fn attach_shopkeepers(world: &mut World, placed: &[Entity]) {
    let at = |world: &World, e: Entity| world.get::<super::Transform>(e).map(|t| rsf_physics::Vec3::from(t.position));
    let machines: Vec<Entity> = placed.iter().copied().filter(|&e| ctx::is(world, e, "InvisibleVendingMachine")).collect();
    let keepers: Vec<Entity> = placed.iter().copied().filter(|&e| ctx::is(world, e, "NPCShopKeeper")).collect();
    for k in keepers {
        let Some(p) = at(world, k) else { continue };
        let m = machines.iter().copied().find(|&m| at(world, m).is_some_and(|q| (q - p).length() < 1.0));
        if let Some(m) = m {
            world.entity_mut(k).insert(crate::npc::shopkeeper::VendingRef(m));
            crate::deployable::display::vending_invisible::set_attached_npc(world, m, k);
        }
    }
}

/// port: NPCAutoTurret.ServerInit — `SetOnline` (On) and `SetPeacekeepermode(true)` (Reserved1);
/// their effects play to nobody at boot.
#[crate::probe::hit]
fn npc_auto_turret(world: &mut World, e: Entity) {
    if ctx::is(world, e, "NPCAutoTurret") {
        set_local(world, e, ON, true);
        set_local(world, e, RESERVED1, true);
    }
}

/// port: ElevatorStatic.Spawn — Reserved8 (powered) always, Reserved1 (top) = `StaticTop`.
#[crate::probe::hit]
fn elevator_static(world: &mut World, e: Entity) {
    if ctx::is(world, e, "ElevatorStatic") {
        set_local(world, e, RESERVED8, true);
        let top = field_bool(world, e, "StaticTop");
        set_local(world, e, RESERVED1, top);
    }
}
