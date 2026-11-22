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

/// Ours keeps a non-player's `unHostileTime` on the sim clock, vanilla on realtime.
fn skew(w: &World) -> f32 {
    w.get_resource::<crate::sim::RealTimeSkew>().map_or(0.0, |s| s.0)
}

inventory::submit! {
    super::Field {
        path: "unHostileTime",
        read: |w, e| {
            let s = w.get::<crate::combat::state::CombatState>(e).map_or(0.0, |s| s.un_hostile);
            (w.get::<Player>(e).is_none() && crate::deployable::ctx::is(w, e, "BaseCombatEntity")).then(|| V::F32(if s == 0.0 { 0.0 } else { s + skew(w) }))
        },
        set: Some(|w, e, v| {
            if w.get::<Player>(e).is_some() {
                return Err("not settable (a player's is State.unHostileTimestamp)".into());
            }
            let t = float(v)?;
            let sim = if t == 0.0 { 0.0 } else { t - skew(w) };
            crate::combat::state::state(w, e).un_hostile = sim;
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
