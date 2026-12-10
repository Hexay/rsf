//! `CombatLog`: each player's queue of attack events and the `combatlog` table (CombatLog.cs).
//! The static `players` map is [`CombatLogs`]; `realtimeSinceStartup` is passed in as `now`.
//! Breadth pass: unwired (conn/console.rs `combatlog` still has the TODO).

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;

use crate::console::text::TextTable;

const SELFNAME: &str = "you";
const NONAME: &str = "N/A";

/// `CombatLog.Event`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    pub time: f32,
    pub attacker_id: u64,
    pub target_id: u64,
    pub attacker: String,
    pub target: String,
    pub weapon: String,
    pub ammo: String,
    pub bone: String,
    pub area: i32,
    pub distance: f32,
    pub health_old: f32,
    pub health_new: f32,
    pub info: String,
    pub proj_hits: i32,
    pub proj_integrity: f32,
    pub proj_travel: f32,
    pub proj_mismatch: f32,
    pub desync: i32,
    pub attacker_dead: bool,
}

/// `CombatLog.players`: every user's queue, kept across reconnects.
#[derive(Resource, Debug, Default)]
pub struct CombatLogs(pub HashMap<u64, VecDeque<Event>>);

/// One player's `CombatLog` (`player.userID`, `LastActive`); the queue lives in [`CombatLogs`].
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct CombatLog {
    pub user_id: u64,
    pub last_active: f32,
    /// `storage != null` (set by `Init`).
    pub initialized: bool,
}

/// port: CombatLog.Get(UInt64) — the user's queue, created empty on first use.
#[crate::probe::hit]
pub fn storage_for(logs: &mut CombatLogs, id: u64) -> &mut VecDeque<Event> {
    logs.0.entry(id).or_default()
}

impl CombatLog {
    /// port: CombatLog.Init — `LastActive` is the newest event's time (0 when empty).
    #[crate::probe::hit]
    pub fn init(&mut self, logs: &mut CombatLogs) {
        let storage = storage_for(logs, self.user_id);
        self.initialized = true;
        self.last_active = storage.back().map_or(0.0, |e| e.time);
    }

    /// port: CombatLog.set_LastActive
    #[crate::probe::hit]
    pub fn set_last_active(&mut self, v: f32) {
        self.last_active = v;
    }

    /// port: CombatLog.Log(Event) — queued, oldest dropped past `server.combatlogsize`.
    #[crate::probe::hit]
    pub fn log_event(&mut self, logs: &mut CombatLogs, val: Event, now: f32, combatlogsize: i32) {
        self.set_last_active(now);
        if !self.initialized {
            return;
        }
        let storage = storage_for(logs, self.user_id);
        storage.push_back(val);
        let num = combatlogsize.max(0) as usize;
        while storage.len() > num {
            storage.pop_front();
        }
    }
}

/// The parts of an attack `CombatLog.Log` reads, resolved by the caller.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogParty {
    /// `net.ID.Value` (0 without a networkable).
    pub net_id: u64,
    pub short_prefab_name: String,
    /// It is the log owner (`player == attacker` / `player == hitEntity`).
    pub is_self: bool,
}

/// The `HitInfo` fields `CombatLog.Log` reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogHit {
    pub is_projectile: bool,
    pub projectile_distance: f32,
    /// `Vector3.Distance(PointStart, HitPositionWorld)`.
    pub point_distance: f32,
    /// The initiator is a player, not the hit entity, and dead or wounded.
    pub attacker_dead: bool,
    pub bone_name: Option<String>,
    pub bone_area: i32,
    pub projectile_hits: i32,
    pub projectile_integrity: f32,
    pub projectile_travel_time: f32,
    pub projectile_trajectory_mismatch: f32,
}

/// `CombatLog.Log(BaseEntity,AttackEntity,BaseCombatEntity,…)`'s arguments.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogArgs {
    pub attacker: Option<LogParty>,
    /// `weapon.name`.
    pub weapon: Option<String>,
    /// The hit combat entity and its `Health()`.
    pub hit_entity: Option<(LogParty, f32)>,
    pub description: Option<String>,
    /// `projectilePrefab.name`.
    pub projectile_prefab: Option<String>,
    pub health_old: f32,
    pub hit: Option<LogHit>,
    /// `firedProjectiles[projectileId].desyncLifeTime` when the attacker is a player.
    pub desync_life_time: Option<f32>,
}

/// port: CombatLog.Log(BaseEntity,AttackEntity,BaseCombatEntity,String,Projectile,Int32,Single,HitInfo)
/// — the event it builds (then `Log(Event)`).
#[crate::probe::hit]
pub fn build_event(a: &LogArgs, now: f32) -> Event {
    let mut val = Event::default();
    let mut distance = 0.0;
    if let Some(h) = &a.hit {
        distance = if h.is_projectile { h.projectile_distance } else { h.point_distance };
        val.attacker_dead = h.attacker_dead;
    }
    let health_new = a.hit_entity.as_ref().map_or(0.0, |(_, hp)| *hp);
    val.time = now;
    val.attacker_id = a.attacker.as_ref().map_or(0, |p| p.net_id);
    val.target_id = a.hit_entity.as_ref().map_or(0, |(p, _)| p.net_id);
    let name = |p: Option<&LogParty>| match p {
        Some(p) if p.is_self => SELFNAME.to_owned(),
        Some(p) => p.short_prefab_name.clone(),
        None => NONAME.to_owned(),
    };
    val.attacker = name(a.attacker.as_ref());
    val.target = name(a.hit_entity.as_ref().map(|(p, _)| p));
    val.weapon = a.weapon.clone().unwrap_or_else(|| NONAME.to_owned());
    val.ammo = a.projectile_prefab.clone().unwrap_or_else(|| NONAME.to_owned());
    val.bone = a.hit.as_ref().and_then(|h| h.bone_name.clone()).unwrap_or_else(|| NONAME.to_owned());
    val.area = a.hit.as_ref().map_or(0, |h| h.bone_area);
    val.distance = distance;
    val.health_old = if a.health_old == -1.0 { 0.0 } else { a.health_old };
    val.health_new = health_new;
    val.info = a.description.clone().unwrap_or_default();
    val.proj_hits = a.hit.as_ref().map_or(0, |h| h.projectile_hits);
    val.proj_integrity = a.hit.as_ref().map_or(0.0, |h| h.projectile_integrity);
    val.proj_travel = a.hit.as_ref().map_or(0.0, |h| h.projectile_travel_time);
    val.proj_mismatch = a.hit.as_ref().map_or(0.0, |h| h.projectile_trajectory_mismatch);
    if a.projectile_prefab.is_some()
        && let Some(d) = a.desync_life_time
    {
        val.desync = crate::math::cast::f64_i32(f64::from(d) * 1000.0);
    }
    val
}

/// port: CombatLog.LogInvalid(BasePlayer,AttackEntity,String) — no hit entity, no hit info.
#[crate::probe::hit]
pub fn log_invalid_player(attacker: Option<LogParty>, weapon: Option<String>, description: &str) -> LogArgs {
    LogArgs { attacker, weapon, description: Some(description.to_owned()), health_old: -1.0, ..Default::default() }
}

/// port: CombatLog.LogInvalid(HitInfo,String) — `healthOld` -1.
#[crate::probe::hit]
pub fn log_invalid(mut from_hit: LogArgs, description: &str) -> LogArgs {
    from_hit.description = Some(description.to_owned());
    from_hit.health_old = -1.0;
    from_hit
}

/// port: CombatLog.LogAttack
#[crate::probe::hit]
pub fn log_attack(mut from_hit: LogArgs, description: &str, old_health: f32) -> LogArgs {
    from_hit.description = Some(description.to_owned());
    from_hit.health_old = old_health;
    from_hit
}

/// port: HitAreaUtil.Format — `HitArea`'s `[Flags]` `ToString`.
#[crate::probe::hit]
pub fn format_area(area: i32) -> String {
    const NAMES: [(i32, &str); 7] =
        [(1, "Head"), (2, "Chest"), (4, "Stomach"), (8, "Arm"), (0x10, "Hand"), (0x20, "Leg"), (0x40, "Foot")];
    match area {
        0 => "None".to_owned(),
        -1 => "Generic".to_owned(),
        _ if area & !0x7f != 0 => area.to_string(),
        _ => NAMES.iter().filter(|(b, _)| area & b != 0).map(|(_, n)| *n).collect::<Vec<_>>().join(", "),
    }
}

/// What `CombatLog.Get(Int32,…)` reads besides the queue.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GetArgs {
    pub count: i32,
    /// `filterByAttacker.Value` when valid.
    pub filter_by_attacker: Option<u64>,
    pub json: bool,
    pub is_admin: bool,
    pub requesting_user: u64,
    /// The log owner `IsAdmin || IsDeveloper`.
    pub owner_privileged: bool,
    /// The log owner is not destroyed.
    pub owner_alive: bool,
    pub owner_user_id: u64,
    /// `server.combatlogdelay`.
    pub combatlogdelay: i32,
    /// The active game mode's `returnValidCombatlog` (`None`: no game mode).
    pub return_valid_combatlog: Option<bool>,
    pub now: f32,
}

/// port: CombatLog.Get(Int32,NetworkableId,Boolean,Boolean,UInt64) — the table text.
/// TODO(exact): .NET "0.00" formats round half away from zero on the exact value; Rust's `{:.2}`
/// rounds half to even.
#[crate::probe::hit]
pub fn get(storage: Option<&VecDeque<Event>>, a: &GetArgs) -> String {
    let Some(storage) = storage else { return String::new() };
    if storage.is_empty() && !a.json {
        return "Combat log empty.".to_owned();
    }
    let mut cols = vec!["time", "attacker"];
    if a.is_admin {
        cols.push("id");
    }
    cols.push("target");
    if a.is_admin {
        cols.push("id");
    }
    cols.extend([
        "weapon", "ammo", "area", "distance", "old_hp", "new_hp", "info", "hits", "integrity", "travel", "mismatch",
        "desync",
    ]);
    // TODO(exact): `ShouldPadColumns = !json` — console::text::TextTable always pads.
    let mut table = TextTable::new(&cols);
    let mut num = storage.len() as i32 - a.count;
    let num2 = if !a.owner_privileged { a.combatlogdelay } else { 0 };
    let mut num3 = 0;
    for item in storage {
        if num > 0 {
            num -= 1;
            continue;
        }
        if a.filter_by_attacker.is_some_and(|f| item.attacker_id != f)
            || (a.return_valid_combatlog == Some(false) && !a.is_admin && item.proj_hits > 0)
        {
            continue;
        }
        let num4 = a.now - item.time;
        if num4 >= num2 as f32 {
            let text2 = item.attacker_id.to_string();
            let mut text3 = item.attacker.clone();
            if text3 == "player" && !a.is_admin {
                text3 = format!("player_{text2}");
            }
            let text4 = item.target_id.to_string();
            let mut text5 = item.target.clone();
            if text5 == "player" && !a.is_admin {
                text5 = format!("player_{text4}");
            }
            let mut text10 = item.info.clone();
            if a.owner_alive && a.owner_user_id == a.requesting_user && item.attacker_dead {
                text10 = format!("you died first ({text10})");
            }
            let mut row = vec![format!("{num4:.2}s"), text3];
            if a.is_admin {
                row.push(text2);
            }
            row.push(text5);
            if a.is_admin {
                row.push(text4);
            }
            row.extend([
                item.weapon.clone(),
                item.ammo.clone(),
                format_area(item.area).to_lowercase(),
                format!("{:.1}m", item.distance),
                format!("{:.1}", item.health_old),
                format!("{:.1}", item.health_new),
                text10,
                item.proj_hits.to_string(),
                format!("{:.2}", item.proj_integrity),
                format!("{:.2}s", item.proj_travel),
                format!("{:.2}m", item.proj_mismatch),
                item.desync.to_string(),
            ]);
            table.add_row(row);
        } else {
            num3 += 1;
        }
    }
    if a.json {
        return table.to_json(&[]);
    }
    let mut text16 = table.to_string();
    if num3 > 0 {
        text16 += &format!("+ {num3} {}", if num3 > 1 { "events" } else { "event" });
        text16 += &format!(" in the last {num2} {}", if num2 > 1 { "seconds" } else { "second" });
    }
    text16
}
