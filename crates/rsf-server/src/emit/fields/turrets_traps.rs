//! The `turrets_traps` group's hand field entries: out/emit/fields/turrets_traps/ (research/emit/FIELDS.md).
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::{Quat, Vec3};

use crate::autoturret::Brain;
use crate::building::block_port::BlockState;
use crate::deployable::turrets::GunTrapState;
use crate::deployable::turrets::flame::FlameState;
use crate::probe::{V, inventory};
use crate::vector::fields::UNMODELLED;
use crate::vector::{FromValue, Json};

fn decode<T: FromValue>(v: &Json) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

fn flame(w: &World, e: Entity, f: fn(&FlameState) -> V) -> Option<V> {
    w.get::<FlameState>(e).map(f)
}

fn set_flame<T: FromValue>(w: &mut World, e: Entity, v: &Json, put: fn(&mut FlameState, T)) -> Result<(), String> {
    let x = decode(v)?;
    put(&mut *w.get_mut::<FlameState>(e).ok_or(UNMODELLED)?, x);
    Ok(())
}

/// field: FlameTurret.turnDir
inventory::submit! {
    crate::watch::Field {
        path: "turnDir",
        read: |w, e| flame(w, e, |s| V::Int(i64::from(s.turn_dir))),
        set: Some(|w, e, v| set_flame(w, e, v, |s, x: i32| s.turn_dir = x)),
    }
}

/// field: FlameTurret.lastMovementUpdate
inventory::submit! {
    crate::watch::Field {
        path: "lastMovementUpdate",
        read: |w, e| flame(w, e, |s| V::F32(s.last_movement_update)),
        set: Some(|w, e, v| set_flame(w, e, v, |s, x: f32| s.last_movement_update = x)),
    }
}

/// field: FlameTurret.lastServerThink
inventory::submit! {
    crate::watch::Field {
        path: "lastServerThink",
        read: |w, e| flame(w, e, |s| V::F32(s.last_server_think)),
        set: Some(|w, e, v| set_flame(w, e, v, |s, x: f32| s.last_server_think = x)),
    }
}

/// field: FlameTurret.triggeredTime
inventory::submit! {
    crate::watch::Field {
        path: "triggeredTime",
        read: |w, e| flame(w, e, |s| V::F32(s.triggered_time)),
        set: Some(|w, e, v| set_flame(w, e, v, |s, x: f32| s.triggered_time = x)),
    }
}

/// field: FlameTurret.aimDir
inventory::submit! {
    crate::watch::Field {
        path: "aimDir",
        read: |w, e| flame(w, e, |s| V::from(Vec3 { x: s.aim_dir[0], y: s.aim_dir[1], z: s.aim_dir[2] })),
        set: Some(|w, e, v| set_flame(w, e, v, |s, d: Vec3| s.aim_dir = [d.x, d.y, d.z])),
    }
}

// a gun trap's state is inserted on its first queue run: absent reads as the defaults
fn gun_trap(w: &World, e: Entity) -> Option<GunTrapState> {
    crate::deployable::ctx::prefab(w, e)?.fields.base.gun_trap.as_ref()?;
    Some(w.get::<GunTrapState>(e).copied().unwrap_or_default())
}

fn set_gun_trap<T: FromValue>(w: &mut World, e: Entity, v: &Json, put: fn(&mut GunTrapState, T)) -> Result<(), String> {
    let mut s = gun_trap(w, e).ok_or(UNMODELLED)?;
    put(&mut s, decode(v)?);
    w.entity_mut(e).insert(s);
    Ok(())
}

/// field: GunTrap.triggerCooldown
inventory::submit! {
    crate::watch::Field {
        path: "triggerCooldown",
        read: |w, e| gun_trap(w, e).map(|s| V::F32(s.trigger_cooldown)),
        set: Some(|w, e, v| set_gun_trap(w, e, v, |s, x: f32| s.trigger_cooldown = x)),
    }
}

/// field: GunTrap.triggeredTime
inventory::submit! {
    crate::watch::Field {
        path: "triggeredTime",
        read: |w, e| gun_trap(w, e).map(|s| V::F32(s.triggered_time)),
        set: Some(|w, e, v| set_gun_trap(w, e, v, |s, x: f32| s.triggered_time = x)),
    }
}

// rsf_deploy::turrets::gun_trap's TRIGGER_COOLDOWN: vanilla's readonly initializer
/// field: GunTrap.triggerCooldownDuration
inventory::submit! {
    crate::watch::Field { path: "triggerCooldownDuration", read: |w, e| gun_trap(w, e).map(|_| V::F32(0.5)), set: None }
}

fn turret_node<R>(w: &mut World, e: Entity, f: impl FnOnce(&mut rsf_io::kind::Turret) -> R) -> Option<R> {
    let id = crate::io::node_id(w, e)?;
    match &mut w.get_resource_mut::<crate::io::IoState>()?.into_inner().io.nodes.get_mut(&id)?.kind {
        rsf_io::kind::Kind::AutoTurret(t) => Some(f(t)),
        _ => None,
    }
}

/// field: AutoTurret.PowerOrder
inventory::submit! {
    crate::watch::Field {
        path: "PowerOrder",
        read: |w, e| {
            let id = crate::io::node_id(w, e)?;
            match &w.get_resource::<crate::io::IoState>()?.io.nodes.get(&id)?.kind {
                rsf_io::kind::Kind::AutoTurret(t) => Some(V::Int(i64::from(t.power_order))),
                _ => None,
            }
        },
        set: Some(|w, e, v| {
            let x: i32 = decode(v)?;
            turret_node(w, e, |t| t.power_order = x).ok_or_else(|| UNMODELLED.to_owned())
        }),
    }
}

// an NPCAutoTurret has no rsf-io node and never boots (vanilla's stays false)
/// field: AutoTurret.booting
inventory::submit! {
    crate::watch::Field {
        path: "booting",
        read: |w, e| {
            let Some(id) = crate::io::node_id(w, e) else {
                return w.get::<Brain>(e).filter(|b| !b.player).map(|_| V::Bool(false));
            };
            match &w.get_resource::<crate::io::IoState>()?.io.nodes.get(&id)?.kind {
                rsf_io::kind::Kind::AutoTurret(t) => Some(V::Bool(t.booting)),
                _ => None,
            }
        },
        set: Some(|w, e, v| {
            let x: bool = decode(v)?;
            if crate::io::node_id(w, e).is_none() && !x && w.get::<Brain>(e).is_some_and(|b| !b.player) {
                return Ok(());
            }
            turret_node(w, e, |t| t.booting = x).ok_or_else(|| UNMODELLED.to_owned())
        }),
    }
}

// ours keeps 0 for "never powered"; the first `OnTurretPowerChanged` reads it as vanilla's initial 1
/// field: AutoTurret.GlobalPowerCounter
inventory::submit! {
    crate::watch::Static {
        path: "AutoTurret.GlobalPowerCounter",
        read: |w| w.get_resource::<crate::io::IoState>().map_or(V::Int(1), |s| V::Int(i64::from(s.io.world.turret_power_counter.max(1)))),
        set: Some(|w, v| {
            let x: i32 = decode(v)?;
            w.get_resource_mut::<crate::io::IoState>().ok_or(UNMODELLED)?.io.world.turret_power_counter = x;
            Ok(())
        }),
    }
}

// sentries only: a player turret's Merged rig keeps the local `gunAimPitchOrTotalRotLS` instead
/// field: AutoTurret.gunAimTotalRotWS
inventory::submit! {
    crate::watch::Field {
        path: "gunAimTotalRotWS",
        read: |w, e| w.get::<Brain>(e).filter(|b| !b.player).map(|b| V::from(crate::clocks::sentry::geom::gun_or(b.gun_ws, b.aim_dir))),
        set: Some(|w, e, v| {
            let q: Quat = decode(v)?;
            let mut b = w.get_mut::<Brain>(e).filter(|b| !b.player).ok_or(UNMODELLED)?;
            b.gun_ws = Some(q);
            Ok(())
        }),
    }
}

/// field: GlobalNetworkHandler.server
inventory::submit! {
    crate::watch::Static {
        path: "GlobalNetworkHandler.server",
        read: |w| w.get_resource::<crate::entity::global::GlobalNetworkHandler>().map_or(V::Null, |g| V::ent(w, g.0)),
        set: Some(|w, v| {
            match crate::vector::net_entity(w, v)? {
                Some(e) => w.insert_resource(crate::entity::global::GlobalNetworkHandler(e)),
                None => {
                    w.remove_resource::<crate::entity::global::GlobalNetworkHandler>();
                }
            }
            Ok(())
        }),
    }
}

/// field: RelationshipManager.maxTeamSize_Internal
inventory::submit! {
    crate::watch::Static {
        path: "RelationshipManager.maxTeamSize_Internal",
        read: |_| V::Int(crate::teams::MAX_TEAM_SIZE as i64),
        set: None,
    }
}

/// field: BasePrefab.prefabID
inventory::submit! {
    crate::watch::Field {
        path: "prefabID",
        read: |w, e| w.get::<crate::entity::Networkable>(e).map(|n| V::Int(i64::from(n.prefab_id))),
        set: None,
    }
}

/// field: BuildingBlock.<wallpaperID>k__BackingField
inventory::submit! {
    crate::watch::Field {
        path: "<wallpaperID>k__BackingField",
        read: |w, e| w.get::<BlockState>(e).map(|s| V::from(s.wallpaper_id)),
        set: Some(|w, e, v| {
            let x: u64 = decode(v)?;
            w.get_mut::<BlockState>(e).ok_or(UNMODELLED)?.wallpaper_id = x;
            Ok(())
        }),
    }
}

/// field: BuildingBlock.<wallpaperID2>k__BackingField
inventory::submit! {
    crate::watch::Field {
        path: "<wallpaperID2>k__BackingField",
        read: |w, e| w.get::<BlockState>(e).map(|s| V::from(s.wallpaper_id2)),
        set: Some(|w, e, v| {
            let x: u64 = decode(v)?;
            w.get_mut::<BlockState>(e).ok_or(UNMODELLED)?.wallpaper_id2 = x;
            Ok(())
        }),
    }
}
