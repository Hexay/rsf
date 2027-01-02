//! A scientist prefab's serialized `SenseComponent` and FSM states (truth gen2.json) and
//! `NpcShootingComponent` (npcshooting.json) fields.

use std::collections::HashMap;
use std::path::Path;

use rsf_ai::animal::env::Gait;
use rsf_ai::scientist::Voiceline;
use rsf_ai::scientist::flank::Flank;
use rsf_ai::scientist::graph::Class;
use rsf_ai::scientist::grenade::Grenade;
use rsf_ai::scientist::hide::Hide;
use rsf_ai::scientist::peek::Peek;
use rsf_ai::scientist::rush::Rush;
use rsf_ai::scientist::search::Search;
use rsf_ai::scientist::shooting::Shooting;
use rsf_ai::scientist::surprised::Surprised;
use rsf_ai::sense::detect::Detect;
use rsf_ai::senses::{Senses, Stance, Team};
use rsf_ai::vision::Params;
use serde_json::Value;

use super::backpack::Backpack;

const SHOOTING_FILE: &str = "npcshooting.json";

/// The components as their `InitShared` finds them.
#[derive(Debug, Clone, Default)]
pub struct Fields {
    pub senses: Senses,
    pub sight: Params,
    pub detect: Detect,
    pub shooting: Shooting,
    pub surprised: Surprised,
    pub hide: Hide,
    pub peek: Peek,
    pub rush: Rush,
    pub search: Search,
    pub flank: Flank,
    pub grenade: Grenade,
    pub class: Class,
    pub backpack: Option<Backpack>,
}

fn class(p: &Value) -> Option<Class> {
    Some(match p.get("fsmType")?.as_str()? {
        "Scientist2FSM" => Class::Plain,
        "Scientist2FSM_Shotgun" => Class::Shotgun,
        "Scientist2FSM_Heavy" => Class::Heavy,
        _ => return None,
    })
}

fn backpack(fsm: &Value) -> Option<Backpack> {
    Some(Backpack { health: num(fsm, "backPackHealth")?, explosion: fsm.get("explosionPrefab")?.as_str()?.to_owned() })
}

/// An `NPCTeam:<name>` reference's name.
fn team_name(v: &Value) -> Option<String> {
    Some(v.as_str()?.trim_start_matches("NPCTeam:").to_owned())
}

fn team(teams: &Value, name: String) -> Option<Team> {
    let t = teams.get(&name)?;
    let stance = |k: &str| match t.get(k).and_then(Value::as_str) {
        Some("Attack") => Stance::Attack,
        Some("Fear") => Stance::Fear,
        _ => Stance::Ignore,
    };
    let list = |k: &str| t.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(team_name).collect();
    Some(Team { players: stance("players"), attackers: stance("attackers"), attacks: list("attacks"), fears: list("fears"), name })
}

fn num(v: &Value, k: &str) -> Option<f32> {
    v.get(k).and_then(Value::as_f64).map(|x| x as f32)
}

fn prefab_id(p: &Value) -> Option<u32> {
    u32::try_from(p.get("prefabID")?.as_u64()?).ok()
}

fn prefabs(j: &Value) -> impl Iterator<Item = &Value> {
    j.get("prefabs").and_then(Value::as_array).into_iter().flatten()
}

fn shooting(p: &Value) -> Option<Shooting> {
    let axis = |i: usize| p.get("offset")?.get(i)?.as_f64().map(|x| x as f32);
    Some(Shooting { damage_modifier: num(p, "damageModifier")?, offset: [axis(0)?, axis(1)?, axis(2)?], ..Shooting::default() })
}

fn surprised(s: &Value) -> Option<Surprised> {
    Some(Surprised {
        angular_speed_override: num(s, "angularSpeedOverride")?,
        time_before_turning: num(s, "timeBeforeTurning")?,
        min_time_before_shooting: num(s, "minTimeBeforeShooting")?,
        shooting_duration: num(s, "shootingDuration")?,
        max_duration: num(s, "maxDuration")?,
        voiceline: match s.get("voicelineCategory")?.as_str()? {
            "SurprisedHeavy" => Voiceline::SurprisedHeavy,
            _ => Voiceline::Surprise,
        },
        ..Surprised::default()
    })
}

/// See [`hide`] for `None`.
fn peek(s: Option<&Value>) -> Option<Peek> {
    let Some(s) = s else { return Some(Peek::default()) };
    Some(Peek { search_radius: num(s, "searchRadius")?, ..Peek::default() })
}

/// A state's `speed`.
fn gait(s: &Value) -> Option<Gait> {
    let speed = s.get("speed")?.as_str()?;
    let gaits = ["Sneak", "Walk", "Jog", "Run", "Sprint", "FullSprint"];
    Gait::try_from(gaits.iter().position(|g| *g == speed)?).ok()
}

/// `None`: the prefab's graph has no such state.
fn hide(s: Option<&Value>) -> Option<Hide> {
    let Some(s) = s else { return Some(Hide::default()) };
    Some(Hide {
        search_radius: num(s, "searchRadius")?,
        walk_before_sprint: num(s, "walkDurationBeforeSprint")?,
        speed: gait(s)?,
        ..Hide::default()
    })
}

fn rush(s: &Value) -> Option<Rush> {
    Some(Rush { speed: gait(s)?, suppressive: s.get("useSuppressiveFire")?.as_bool()? })
}

/// See [`hide`] for `None`.
fn flank(s: Option<&Value>) -> Option<Flank> {
    let Some(s) = s else { return Some(Flank::default()) };
    Some(Flank { speed: gait(s)?, ..Flank::default() })
}

/// See [`hide`] for `None`.
fn grenade(s: Option<&Value>) -> Option<Grenade> {
    let Some(s) = s else { return Some(Grenade::default()) };
    Some(Grenade { prefab: s.get("deployedGrenadePrefab")?.as_str()?.to_owned(), cooldown: num(s, "cooldown")?, ..Grenade::default() })
}

fn search(s: &Value) -> Option<Search> {
    Some(Search {
        radius: num(s, "searchRadius")?,
        speed: gait(s)?,
        close_searches: u32::try_from(s.get("numCloseSearchesBeforeExpanding")?.as_u64()?).ok()?,
        ..Search::default()
    })
}

fn fields(p: &Value, teams: &Value, shooting: Shooting) -> Option<Fields> {
    let s = p.get("senses")?;
    let (cone, long) = (s.get("ShortRangeVisionCone")?, s.get("LongRangeVisionRectangle")?);
    Some(Fields {
        class: class(p)?,
        backpack: backpack(p.get("fsm")?),
        shooting,
        surprised: surprised(p.get("fsm")?.get("surprised")?)?,
        hide: hide(p.get("fsm")?.get("goHide"))?,
        peek: peek(p.get("fsm")?.get("popOut"))?,
        rush: rush(p.get("fsm")?.get("chase")?)?,
        search: search(p.get("fsm")?.get("search")?)?,
        flank: flank(p.get("fsm")?.get("flank"))?,
        grenade: grenade(p.get("fsm")?.get("throwGrenade"))?,
        senses: Senses {
            team: team(teams, team_name(s.get("team")?)?),
            forget_after: num(s.get("timeToForgetSightings")?, "defaultValue")?,
            targeting_cooldown: num(s, "TargetingCooldown")?,
            switch_cooldown: num(s, "SwitchTargetToFocusAggressorCooldown")?,
            ..Senses::default()
        },
        sight: Params {
            long_rect: [num(long, "x")?, num(long, "y")?, num(long, "z")?],
            cone_half_angle: num(cone, "halfAngle")?,
            cone_range: num(cone, "range")?,
            touch_distance: num(s, "touchDistance")?,
            ..Params::default()
        },
        detect: Detect {
            noise_range_multiplier: num(s, "noiseRangeMultiplier")?,
            hearing_range: num(s, "hearingRange")?,
            food_range: num(s, "foodDetectionRange")?,
            fire_range: num(s, "fireDetectionRange")?,
            ..Detect::default()
        },
    })
}

/// Every `ScientistNPC2` prefab's [`Fields`] by prefab id; one without all of them is left out.
pub fn load(truth: &Path, gen2_json: &str) -> HashMap<u32, Fields> {
    let Ok(j) = serde_json::from_str::<Value>(gen2_json) else { return HashMap::new() };
    let Some(teams) = j.get("teams") else { return HashMap::new() };
    let guns = std::fs::read_to_string(truth.join(SHOOTING_FILE)).unwrap_or_default();
    let guns: Value = serde_json::from_str(&guns).unwrap_or_default();
    let guns: HashMap<u32, Shooting> = prefabs(&guns).filter_map(|p| Some((prefab_id(p)?, shooting(p)?))).collect();
    let mut out = HashMap::new();
    for p in prefabs(&j).filter(|p| p.get("type").and_then(Value::as_str) == Some("ScientistNPC2")) {
        let Some(id) = prefab_id(p) else { continue };
        match guns.get(&id).and_then(|g| fields(p, teams, g.clone())) {
            Some(f) => _ = out.insert(id, f),
            None => tracing::error!("scientist prefab {id}: no fields in gen2.json or {SHOOTING_FILE}; it won't see or shoot"),
        }
    }
    out
}
