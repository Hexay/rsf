//! Senses' inputs from vanilla's records: an entity's facts from a `SenseComponent.CanTarget`
//! record's argument node, the sense state at each FSM tick from the tick's entry snapshot.

use serde_json::{Map, Value};

use super::record::{Rec, f32_hex, f64_hex};
use crate::senses::{Facts, Senses, Stance, Team};

/// Types the probes saw that are `BasePlayer`s (`ToPlayer() != null`): captures with `userID`
/// in the CanTarget probe answer it directly.
fn is_player(ty: &str, v: &Map<String, Value>) -> bool {
    v.contains_key("userID") || matches!(ty, "BasePlayer" | "NPCPlayer" | "ScientistNPC2" | "ScientistNPC" | "HumanNPC")
}

/// The argument's facts (None: `entity` was null or had no `net`).
pub fn facts(r: &Rec) -> Option<Facts> {
    let nodes = r.pre_nodes()?;
    let n = nodes.iter().find(|n| n.get("id").and_then(Value::as_u64).is_some())?;
    let ty = n.get("type").and_then(Value::as_str).unwrap_or("");
    let empty = Map::new();
    let v = n.get("v").and_then(Value::as_object).unwrap_or(&empty);
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    Some(Facts {
        id: n.get("id").and_then(Value::as_u64)?,
        player: is_player(ty, v),
        npc: b("IsNpc"),
        destroyed: b("IsDestroyed"),
        transfer_protected: b("IsTransferProtected()"),
        dead: v.get("lifestate").and_then(Value::as_i64) == Some(1),
        in_safe_zone: b("InSafeZone()"),
        team: v.get("~SenseComponent.team.name").and_then(Value::as_str).map(str::to_owned),
        position: v.get("transform.position").and_then(super::record::v3).unwrap_or_default(),
        plugin_refused: false,
        ignored: false,
    })
}

fn names(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default()
}

/// The senses as an FSM tick found them (targeting runs between ticks, outside the FSM).
pub fn at_tick(t: &Rec, ignore_players: bool) -> Senses {
    let p = &t.pre;
    let i = |k: &str| p.get(k).and_then(Value::as_i64).unwrap_or(0);
    let team = p.get("Senses.team.name").and_then(Value::as_str).map(|name| Team {
        name: name.into(),
        players: Stance::from_i64(i("Senses.team.players")),
        attackers: Stance::from_i64(i("Senses.team.attackers")),
        attacks: names(p.get("Senses.team.attacks.*.name")),
        fears: names(p.get("Senses.team.fears.*.name")),
    });
    let keys = p.get("Senses.recentAttackers.*.Key").and_then(Value::as_array);
    let vals = p.get("Senses.recentAttackers.*.Value").and_then(Value::as_array);
    let recent = keys
        .into_iter()
        .flatten()
        .zip(vals.into_iter().flatten())
        .filter_map(|(k, v)| Some((k.as_u64()?, f64_hex(v)?)))
        .collect();
    Senses {
        team,
        target: p.get("Senses.Target").and_then(Value::as_u64),
        last_target_time: p.get("Senses.lastTargetTime").and_then(f64_hex),
        last_switch_to_aggressor: p.get("Senses.lastTimeSwitchedTargetToFocusAggressor").and_then(f64_hex),
        recent_attackers: recent,
        forget_after: p.get("Senses.timeToForgetSightings.Value").and_then(f32_hex).unwrap_or(30.0),
        ignore_players,
        ..Default::default()
    }
}
