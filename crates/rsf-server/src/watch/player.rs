//! BasePlayer / BaseCombatEntity fields by vanilla name (crate::vector): `unHostileTime` of a
//! non-player, `sleepStartTime`, an NPC's `lastTickTime`, `lifeStory` counters (read only), the last
//! noise, `playerFlags`.

use bevy_ecs::prelude::{Entity, World};

use crate::combat::health_port::{ActionVolume, Noise};
use crate::entity::player::Player;
use crate::entity::player_flags;
use crate::entity::sleep_time::SleepStart;
use crate::probe::{V, inventory};

/// `as BasePlayer`: a player or a player-type NPC.
fn base_player(w: &World, e: Entity) -> bool {
    w.get::<Player>(e).is_some() || crate::npc::is(w, e)
}

fn float(v: &serde_json::Value) -> Result<f32, String> {
    rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))
}

inventory::submit! {
    super::Field {
        path: "blockHeldInputTimer",
        read: |w, e| w.get::<Player>(e).map(|p| V::F32(p.gesture.block_held_input_timer)),
        set: Some(|w, e, v| {
            let t = float(v)?;
            w.get_mut::<Player>(e).ok_or(crate::vector::fields::UNMODELLED)?.gesture.block_held_input_timer = t;
            Ok(())
        }),
    }
}

inventory::submit! {
    super::Field {
        path: "unHostileTime",
        read: |w, e| {
            let s = w.get::<crate::combat::state::CombatState>(e).map_or(0.0, |s| s.un_hostile);
            match w.get::<Player>(e) {
                Some(_) => Some(V::F32(0.0)),
                None => crate::deployable::ctx::is(w, e, "BaseCombatEntity").then_some(V::F32(s)),
            }
        },
        set: Some(|w, e, v| {
            let t = float(v)?;
            // a player's field stays 0: BasePlayer's hostility is State.unHostileTimestamp
            if w.get::<Player>(e).is_some() {
                return if t == 0.0 { Ok(()) } else { Err("not settable (a player's is State.unHostileTimestamp)".into()) };
            }
            crate::combat::state::state(w, e).un_hostile = t;
            Ok(())
        }),
    }
}

fn combat(w: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(w, e, "BaseCombatEntity")
}

fn noise(w: &World, e: Entity) -> Noise {
    w.get::<Noise>(e).copied().unwrap_or(Noise { position: rsf_physics::Vec3::ZERO, volume: Default::default(), time: 0.0 })
}

fn set_noise(w: &mut World, e: Entity, f: impl FnOnce(&mut Noise)) -> Result<(), String> {
    if !combat(w, e) {
        return Err(crate::vector::fields::UNMODELLED.into());
    }
    let mut n = noise(w, e);
    f(&mut n);
    w.entity_mut(e).insert(n);
    Ok(())
}

inventory::submit! {
    super::Field {
        path: "<LastNoisePosition>k__BackingField",
        read: |w, e| combat(w, e).then(|| V::from(noise(w, e).position)),
        set: Some(|w, e, v| {
            let p = <rsf_physics::Vec3 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("not a Vector3: {v}"))?;
            set_noise(w, e, |n| n.position = p)
        }),
    }
}

const VOLUMES: [ActionVolume; 3] = [ActionVolume::Quiet, ActionVolume::Normal, ActionVolume::Loud];

inventory::submit! {
    super::Field {
        path: "<LastNoiseVolume>k__BackingField",
        read: |w, e| combat(w, e).then(|| V::Int(VOLUMES.iter().position(|v| *v == noise(w, e).volume).unwrap_or(0) as i64)),
        set: Some(|w, e, v| {
            let vol = v.as_u64().and_then(|i| VOLUMES.get(i as usize)).copied().ok_or_else(|| format!("not an ActionVolume: {v}"))?;
            set_noise(w, e, |n| n.volume = vol)
        }),
    }
}

// ours ports no SetTutorialAllowance: a loaded player's saved value, else `None` (0)
inventory::submit! {
    super::Field {
        path: "<CurrentTutorialAllowance>k__BackingField",
        read: |w, e| {
            let loaded = w.get::<crate::persist::disk::DiskOnly>(e).and_then(|d| d.0.base_player.as_deref()).map_or(0, |b| b.tutorial_allowance);
            base_player(w, e).then_some(V::Int(loaded.into()))
        },
        set: None,
    }
}

inventory::submit! {
    super::Field {
        path: "lastNoiseTime",
        read: |w, e| combat(w, e).then(|| V::F32(noise(w, e).time)),
        set: Some(|w, e, v| {
            let t = float(v)?;
            set_noise(w, e, |n| n.time = t)
        }),
    }
}

// `float.NegativeInfinity` until first wounded: ours' None
inventory::submit! {
    super::Field {
        path: "lastWoundedStartTime",
        read: |w, e| w.get::<Player>(e).map(|_| V::F32(crate::combat::wounded::wounded_start(w, e).unwrap_or(f32::NEG_INFINITY))),
        set: Some(|w, e, v| {
            let t = float(v)?;
            if w.get::<Player>(e).is_none() {
                return Err(crate::vector::fields::UNMODELLED.into());
            }
            crate::combat::state::state(w, e).wounding.started = (t != f32::NEG_INFINITY).then_some(t);
            Ok(())
        }),
    }
}

// a node's save holds the disk form (no Wounded, Connected, …): the live flags come from here
inventory::submit! {
    super::Field {
        path: "playerFlags",
        read: |w, e| player_flags::get(w, e).map(|f| V::Int(f.into())),
        set: Some(|w, e, v| {
            let want = v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or_else(|| format!("not an i32: {v}"))?;
            if player_flags::put(w, e, want) { Ok(()) } else { Err(crate::vector::fields::UNMODELLED.into()) }
        }),
    }
}

inventory::submit! {
    super::Field {
        path: "sleepStartTime",
        read: |w, e| base_player(w, e).then(|| V::F32(w.get::<SleepStart>(e).map_or(-1.0, |s| s.0))),
        set: Some(|w, e, v| {
            let t = float(v)?;
            let mut em = w.entity_mut(e);
            if t == -1.0 {
                em.remove::<SleepStart>();
            } else {
                em.insert(SleepStart(t));
            }
            Ok(())
        }),
    }
}

fn life_story(w: &World, e: Entity, f: fn(&crate::entity::life_story::LifeStory) -> f32) -> Option<V> {
    w.get::<Player>(e)?.life_story.as_ref().map(|s| V::F32(f(s)))
}

inventory::submit! {
    super::Field { path: "lifeStory.secondsAlive", read: |w, e| life_story(w, e, |s| s.seconds_alive), set: None }
}

inventory::submit! {
    super::Field { path: "lifeStory.secondsSleeping", read: |w, e| life_story(w, e, |s| s.seconds_sleeping), set: None }
}

inventory::submit! {
    super::Field { path: "lifeStory.secondsWilderness", read: |w, e| life_story(w, e, |s| s.seconds_wilderness), set: None }
}

crate::default_fields!(crate::entity::player_model::WeaponDrawnDuration, Player {
    "weaponDrawnDuration" => |h| h.0;
});

crate::default_fields!(crate::notify::relationship_port::Reputation, Player {
    "<requestingReputationUpdate>k__BackingField" => |h| h.requesting_update;
});

crate::default_fields!(crate::entity::player_clothing::ClothingState, Player {
    "clothingAccuracyBonus" => |h| h.clothing_accuracy_bonus;
    "clothingBlocksAiming" => |h| h.clothing_blocks_aiming;
    "equippingBlocked" => |h| h.equipping_blocked;
    "eggVision" => |h| h.egg_vision;
    "<Weight>k__BackingField" => |h| h.weight;
});

// a player's `_health` is the raw field (no Combat component; `combat::state::health`)
inventory::submit! {
    super::Field {
        path: "_health",
        read: |w, e| w.get::<Player>(e).map(|p| V::F32(p.health)),
        set: Some(|w, e, v| {
            let h = float(v)?;
            w.get_mut::<Player>(e).ok_or("no Player")?.health = h;
            Ok(())
        }),
    }
}

inventory::submit! {
    super::Field {
        path: "lifestate",
        read: |w, e| w.get::<Player>(e).map(|p| V::Int(p.lifestate.into())),
        set: Some(|w, e, v| {
            let s = v.as_i64().and_then(|s| i32::try_from(s).ok()).ok_or_else(|| format!("not an int: {v}"))?;
            w.get_mut::<Player>(e).ok_or("no Player")?.lifestate = s;
            Ok(())
        }),
    }
}

// BaseEntity.Weight: only BasePlayer.UpdateMoveSpeedFromClothing writes it, so any other entity's stays 0
inventory::submit! {
    super::Field {
        path: "<Weight>k__BackingField",
        read: |w, e| (w.get::<Player>(e).is_none() && w.get::<crate::entity::Networkable>(e).is_some()).then_some(V::F32(0.0)),
        set: Some(|_, _, v| {
            let x = float(v)?;
            if x == 0.0 { Ok(()) } else { Err(format!("{x} on a non-player (ours keeps 0)")) }
        }),
    }
}

crate::default_fields!(crate::entity::player_move::MoveScales, Player {
    "clothingMoveSpeedReduction" => |h| h.clothing_move_speed_reduction;
    "clothingWaterSpeedBonus" => |h| h.clothing_water_speed_bonus;
});

crate::default_fields!(crate::combat::state::CombatState, Player {
    "healingWhileCrawling" => |h| h.wounding.healing_while_crawling;
});

inventory::submit! {
    super::Field {
        path: "hasUprightCollider",
        read: |w, e| {
            w.get::<Player>(e)?;
            let mounted = w.get::<crate::vehicle::Mounted>(e).is_some();
            Some(V::Bool(!mounted && crate::entity::colliders::PlayerShape::current(w, e).upright()))
        },
        set: None,
    }
}

// a player-type NPC never ticks (`OnReceiveTick`): its `lastTickTime` stays 0
inventory::submit! {
    super::Field {
        path: "lastTickTime",
        read: |w, e| match w.get::<Player>(e) {
            Some(p) => Some(V::F32(p.last_tick_time.unwrap_or(0.0))),
            None => crate::npc::is(w, e).then_some(V::F32(0.0)),
        },
        set: Some(|w, e, v| {
            let t = float(v)?;
            let Some(mut p) = w.get_mut::<Player>(e) else {
                return if t == 0.0 { Ok(()) } else { Err("not settable (an NPC never ticks)".into()) };
            };
            p.last_tick_time = (t != 0.0).then_some(t);
            Ok(())
        }),
    }
}

macro_rules! stall_field {
    ($path:literal, $field:ident) => {
        inventory::submit! {
            super::Field {
                path: $path,
                read: |w, e| w.get::<Player>(e).map(|p| V::F32(p.$field)),
                set: Some(|w, e, v| {
                    let t = float(v)?;
                    let Some(mut p) = w.get_mut::<Player>(e) else {
                        return if t == 0.0 { Ok(()) } else { Err("not settable (an NPC never stalls)".into()) };
                    };
                    p.$field = t;
                    Ok(())
                }),
            }
        }
    };
}

stall_field!("lastStallTime", last_stall_time);
stall_field!("stallProtectionTime", stall_protection_time);
