//! BasePlayer / BaseCombatEntity fields by vanilla name (crate::vector): `unHostileTime` of a
//! non-player, `sleepStartTime`, an NPC's `lastTickTime`, `lifeStory` counters (read only).

use bevy_ecs::prelude::{Entity, World};

use crate::entity::player::Player;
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

// a node's save holds the disk form (no Wounded, Connected, …): the live flags come from here
inventory::submit! {
    super::Field {
        path: "playerFlags",
        read: |w, e| w.get::<Player>(e).map(|p| V::Int(p.flags.into())),
        set: Some(|w, e, v| {
            let want = v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or_else(|| format!("not an i32: {v}"))?;
            w.get_mut::<Player>(e).ok_or(crate::vector::fields::UNMODELLED)?.flags = want;
            Ok(())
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

// ours derives the collider from the current state (`PlayerShape::of`); vanilla's is the last refresh's
inventory::submit! {
    super::Field {
        path: "hasUprightCollider",
        read: |w, e| {
            w.get::<Player>(e)?;
            let mounted = w.get::<crate::vehicle::Mounted>(e).is_some();
            Some(V::Bool(!mounted && crate::entity::colliders::PlayerShape::of(w, e) == crate::entity::colliders::PlayerShape::Standing))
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

crate::default_fields!(crate::entity::player_stall::Stall, Player {
    "lastStallTime" => |h| h.last_stall_time;
    "stallProtectionTime" => |h| h.stall_protection_time;
});
