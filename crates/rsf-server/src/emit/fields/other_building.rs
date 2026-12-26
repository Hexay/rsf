//! `other` group, area building (Construction*, BuildingBlock, StabilityEntity, BuildingPrivlidge, Workbench, Socket_*,
//! DecayEntity, DroppedItem*): hand field entries (research/emit/FIELDS.md). Owner: fields-ai.
//! Unported rows: out/fields-ai/UNPORTED.md.
#![allow(unused_doc_comments)]

use crate::building::block::{Block, Decay};
use crate::building::block_port::BlockState;
use crate::building::wallpaper::place::is_planner;
use crate::deployable::signs::spray::WallpaperMode;
use crate::privilege::{DecayState, Privilege};
use crate::stability::Stability;

/// Bare-path `watch::Field`s on `$comp`, read and set only on entities whose class chain holds `$class`
/// (a bare path is read on every recorded entity; an unguarded `None` compares null and fails the vector).
/// Leaf values by default; `as id` for u64.
macro_rules! class_fields {
    (@to id $w:ident, $x:expr) => { $crate::probe::V::from($x) };
    (@to $w:ident, $x:expr) => { $crate::vector::Leaf::to_v(&$x, $w) };
    (@from id $w:ident, $v:ident) => {
        <u64 as $crate::vector::FromValue>::from_value($v).ok_or_else(|| format!("can't decode {}", $v))
    };
    (@from $w:ident, $v:ident) => { $crate::vector::Leaf::from_json($v, $w) };
    ($class:literal, $comp:ty { $($path:literal $(as $id:ident)? => |$c:ident| $place:expr;)* }) => {$(
        $crate::probe::inventory::submit! {
            $crate::watch::Field {
                path: $path,
                read: |w, e| {
                    if !$crate::deployable::ctx::is(w, e, $class) {
                        return None;
                    }
                    w.get::<$comp>(e).map(|$c| super::other_building::class_fields!(@to $($id)? w, $place))
                },
                set: Some(|w, e, v| {
                    let x = super::other_building::class_fields!(@from $($id)? w, v)?;
                    if !$crate::deployable::ctx::is(w, e, $class) {
                        return Err($crate::vector::fields::UNMODELLED.into());
                    }
                    let mut c = w.get_mut::<$comp>(e).ok_or($crate::vector::fields::UNMODELLED)?;
                    let $c = &mut *c;
                    $place = x;
                    Ok(())
                }),
            }
        }
    )*};
}
pub(super) use class_fields;

/// field: BuildingBlock.lastGrade
/// field: BuildingBlock.lastSkinID
class_fields!("BuildingBlock", BlockState {
    "lastGrade" => |s| s.last_grade;
    "lastSkinID" as id => |s| s.last_skin_id;
});

/// field: BuildingBlock.<modelState>k__BackingField
/// field: BuildingBlock.<customColour>k__BackingField
/// field: BuildingBlock.<wallpaperID>k__BackingField
/// field: BuildingBlock.<wallpaperID2>k__BackingField
/// field: BuildingBlock.wallpaperHealth
/// field: BuildingBlock.wallpaperHealth2
/// field: BuildingBlock.wallpaperRotation
/// field: BuildingBlock.wallpaperRotation2
class_fields!("BuildingBlock", Block {
    "wallpaperHealth" => |b| b.paper[0].health;
    "wallpaperHealth2" => |b| b.paper[1].health;
    "wallpaperRotation" => |b| b.paper[0].rotation;
    "wallpaperRotation2" => |b| b.paper[1].rotation;
    "<wallpaperID>k__BackingField" as id => |b| b.paper[0].id;
    "<wallpaperID2>k__BackingField" as id => |b| b.paper[1].id;
    "<modelState>k__BackingField" as id => |b| b.model_state;
    "<customColour>k__BackingField" => |b| b.custom_colour;
});

/// field: WallpaperPlanner.currentMode
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "currentMode",
        read: |w, e| {
            let mode = w.get::<WallpaperMode>(e).map_or(-1, |m| m.0);
            is_planner(w, e).then(|| crate::probe::V::from(mode))
        },
        set: Some(|w, e, v| {
            if !is_planner(w, e) {
                return Err(crate::vector::fields::UNMODELLED.into());
            }
            let mode = <i32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            let mut planner = w.entity_mut(e);
            if mode == -1 {
                planner.remove::<WallpaperMode>();
            } else {
                planner.insert(WallpaperMode(mode));
            }
            Ok(())
        }),
    }
}

/// field: BuildingPrivlidge.cachedGroupUpkeepMultiplier
/// field: BuildingPrivlidge.cachedGroupAuthCount
/// field: BuildingPrivlidge.cachedProtectedMinutes
/// field: BuildingPrivlidge.nextProtectedCalcTime
class_fields!("BuildingPrivlidge", Privilege {
    "cachedGroupUpkeepMultiplier" => |p| p.group_multiplier;
    "cachedGroupAuthCount" => |p| p.group_auth_count;
    "cachedProtectedMinutes" => |p| p.protected_minutes;
    "nextProtectedCalcTime" => |p| p.next_protected_calc;
});

/// field: DecayEntity.decayVariance
/// field: DecayEntity.lastDecayTick
class_fields!("DecayEntity", DecayState {
    "decayVariance" => |d| d.variance;
    "lastDecayTick" => |d| d.last_decay_tick;
});

/// field: DecayEntity.timePlaced
class_fields!("DecayEntity", Decay {
    "timePlaced" => |d| d.time_placed;
});

/// field: StabilityEntity.stabilityUpdateDepth
/// field: StabilityEntity.dirty
/// field: StabilityEntity.stabilityStrikes
class_fields!("StabilityEntity", Stability {
    "stabilityUpdateDepth" => |s| s.update_depth;
    "dirty" => |s| s.dirty;
    "stabilityStrikes" => |s| s.strikes;
});
