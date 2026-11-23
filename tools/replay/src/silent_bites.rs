//! Predator bites on livestock that drew nothing, for captures without `HitInfo.Init` probes.
//!
//! `rand_bites` finds a bite by the victim's `SenseComponent.Hurt` draw. A LivestockAnimal refuses
//! to target what it isn't sore at (`RefusesToTarget` = `!IsSoreAt`), and `RememberAggressor` runs
//! after `base.Hurt`, so a predator's first bite on it draws nothing (livestock-hurtdraw-r14). Other
//! animals draw on every hit, so only livestock victims (those with `herd_*` clock records) are
//! inferred here, and the attack itself says when the bite lands:
//! - `OnStateEnter` invokes `DoDamage` after [`hit_delay`], and `OnStateExit` (FSM Update) cancels it.
//! - `InvokeHandlerBase` (LateUpdate) fires it on the first frame whose `Time.time` reaches entry + delay.
//!
//! A hit can still miss (`State_AnimalBite`'s `Range`: a bear on a boar fleeing out of reach, r14).
//! Soreness separates the undrawn ones ([`landed`]). The one case it can't separate is a missed
//! first bite before a silent one landed.
//!
//! With probes, the inference is checked against `HitInfo.Init` (same pair, same frame) and logged,
//! and nothing is added.

use std::collections::{HashMap, HashSet};

use crate::animals::{BITE, Bite};
use crate::clock_ticks::Rec;
use crate::draws;

/// A bite already pinned on the victim this close is that hit (rand_bites' SAME_HIT).
const SAME_HIT: f64 = 1.0;
const HURT_SITE: &str = "SenseComponent.Hurt";
/// `Livestock.grudgeDuration` (ConVar/Livestock.cs: 45f).
const GRUDGE: f64 = 45.0;

/// `AI.defaultInterpolationDelay` (ConVar/AI.cs: `public static float defaultInterpolationDelay = 0.1f`).
const INTERP: f32 = 0.1;

/// The `DoDamage` delay of the species' one attack state (gen2.json, 26139947); crocodiles (four
/// attack states) and others: None.
/// port: Rust.Ai.Gen2.State_Attack.OnStateEnter (`Delay + AI.defaultInterpolationDelay`, Delay 0.5) and
/// State_AnimalBite.ScheduleDamage (attack-1 2.45833325 s, PlaybackSpeed 2, DamageAtClipFraction 0.35).
pub fn hit_delay(prefab: &str) -> Option<f32> {
    Some(match prefab.rsplit('/').next()? {
        "wolf2.prefab" | "panther.prefab" | "tiger.prefab" => 0.5 + INTERP,
        "bear.prefab" | "polarbear.prefab" => {
            let w = f64::from;
            let len = (w(2.458_333_3_f32) / w(2.0_f32)) as f32;
            let a = (w(len) * w(0.35_f32) + w(INTERP)) as f32;
            a.min(0f32.max(len - 0.25))
        }
        _ => return None,
    })
}

/// Each frame with a clock record, by time: `(Time.time, first record's capture time, last one's)`.
struct Frames(Vec<(f32, f64, f64)>);

impl Frames {
    fn new(clocks: &[Rec]) -> Self {
        let mut v: Vec<(f64, f32)> = clocks.iter().filter_map(|r| Some((r.t, f32::from_bits(r.tt?)))).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<(f32, f64, f64)> = Vec::new();
        for (t, tt) in v {
            match out.last_mut() {
                Some(last) if last.0 == tt => last.2 = t,
                _ => out.push((tt, t, t)),
            }
        }
        Self(out)
    }

    /// The frame running at capture time `t`: the last one begun by then.
    fn at(&self, t: f64) -> Option<f32> {
        let i = self.0.partition_point(|f| f.1 <= t);
        i.checked_sub(1).map(|i| self.0[i].0)
    }

    /// The first frame whose `Time.time` reaches `due` (DoTick skips `time < due`): `(Time.time,
    /// its last record's capture time)`, the latest moment known inside it (invokes run in LateUpdate).
    fn reaching(&self, due: f32) -> Option<(f32, f64)> {
        self.0.iter().find(|f| f.0 >= due).map(|f| (f.0, f.2))
    }
}

/// A predicted hit: attacker, victim, the hit frame's `Time.time`, a capture time inside it.
type Hit = (u64, u64, f32, f64);

fn livestock(clocks: &[Rec]) -> HashSet<u64> {
    clocks.iter().filter(|r| r.clock.starts_with("herd_")).filter_map(|r| r.ent).collect()
}

/// Each attack on a livestock animal that ran to its hit.
fn hits(clocks: &[Rec], frames: &Frames, delay_of: &HashMap<u64, f32>) -> Vec<Hit> {
    let livestock = livestock(clocks);
    let states: Vec<&Rec> = clocks.iter().filter(|r| r.clock == "gen2_state" && r.tt.is_some()).collect();
    let tt = |r: &Rec| f32::from_bits(r.tt.unwrap_or(0));
    let mut out: Vec<Hit> = Vec::new();
    for a in states.iter().filter(|r| r.state.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("attack"))) {
        let (Some(attacker), Some(victim)) = (a.ent, a.other.filter(|v| livestock.contains(v))) else { continue };
        let Some(&delay) = delay_of.get(&attacker) else { continue };
        let Some((hit, t)) = frames.reaching(tt(a) + delay) else { continue };
        let exit = states.iter().filter(|r| r.ent == Some(attacker) && tt(r) > tt(a)).map(|r| tt(r)).fold(f32::INFINITY, f32::min);
        if exit > hit && !out.iter().any(|h| (h.0, h.1, h.2) == (attacker, victim, hit)) {
            out.push((attacker, victim, hit, t));
        }
    }
    out
}

/// The hits that landed, and whether each drew, by vanilla's soreness:
/// - A hit drew iff the victim was sore at the biter. One remembered aggressor
///   (`RememberAggressor` after each hit), kept for `Livestock.grudgeDuration` (45 s).
/// - So a drawn hit landed.
/// - An undrawn one landed only if the victim wasn't sore at the biter (silent).
/// - Otherwise it missed (`Range`, a lost target).
/// - Herd distress soreness is not modelled.
fn landed(hits: &[Hit], frames: &Frames, draws: &[draws::Rec]) -> Vec<(Hit, bool)> {
    let mut events: Vec<(f64, Option<Hit>, u64)> = hits.iter().map(|h| (h.3, Some(*h), h.1)).collect();
    let drawn = |h: &Hit, d: &draws::Rec| d.ent == Some(h.1) && frames.at(d.t) == Some(h.2);
    for d in draws.iter().filter(|d| d.site == HURT_SITE && !hits.iter().any(|h| drawn(h, d))) {
        events.extend(d.ent.map(|v| (d.t, None, v)));
    }
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut sore: HashMap<u64, (u64, f64)> = HashMap::new();
    let mut out = Vec::new();
    for (t, hit, victim) in events {
        let Some(h) = hit else {
            sore.insert(victim, (0, t));
            continue;
        };
        let did_draw = draws.iter().any(|d| d.site == HURT_SITE && drawn(&h, d));
        let sore_at = sore.get(&victim).is_some_and(|&(a, at)| a == h.0 && t - at <= GRUDGE);
        if did_draw || !sore_at {
            sore.insert(victim, (h.0, t));
            out.push((h, did_draw));
        }
    }
    out
}

/// The world's biters: `(delay, damage)` by net id.
fn biters(world: &serde_json::Value) -> HashMap<u64, (f32, f32)> {
    let entries = world.as_array().into_iter().flatten();
    entries
        .filter_map(|e| {
            let path = e["path"].as_str()?;
            Some((e["uid"].as_u64()?, (hit_delay(path)?, crate::animals::species_bite(path)?)))
        })
        .collect()
}

/// Adds the silent bites at or after `origin` to `pins["animals"]["bites"]`. `probes`: the
/// capture's `HitInfo.Init` bites (probe_bites, pins' clock), which every inferred hit must match
/// (pair and frame); nothing is added then.
pub fn pin(pins: &mut serde_json::Value, clocks: &[Rec], draws: &[draws::Rec], origin: f64, probes: Option<&[Bite]>) {
    let biters = biters(&pins["world"]);
    let delay_of: HashMap<u64, f32> = biters.iter().map(|(&u, &(d, _))| (u, d)).collect();
    let frames = Frames::new(clocks);
    let hits = hits(clocks, &frames, &delay_of);
    let landed: Vec<(Hit, bool)> = landed(&hits, &frames, draws).into_iter().filter(|l| l.0.3 >= origin).collect();
    let ran = hits.iter().filter(|h| h.3 >= origin).count();
    let silent: Vec<&Hit> = landed.iter().filter(|l| !l.1).map(|l| &l.0).collect();
    let counts = format!("{ran} livestock attacks ran to their hit, {} landed, {} of them silent", landed.len(), silent.len());
    if let Some(probes) = probes {
        let victims = livestock(clocks);
        let livestock_victim = |b: &&Bite| b.damage_type == BITE && biters.contains_key(&b.attacker) && victims.contains(&b.target);
        let probe: Vec<&Bite> = probes.iter().filter(livestock_victim).collect();
        let same = |h: &Hit, b: &Bite| (h.0, h.1) == (b.attacker, b.target) && frames.at(b.t + origin) == Some(h.2);
        let missed: Vec<_> = probe.iter().filter(|b| !landed.iter().any(|l| same(&l.0, b))).map(|b| (b.attacker, b.target, b.t)).collect();
        let extra: Vec<_> = landed.iter().filter(|l| !probe.iter().any(|b| same(&l.0, b))).map(|l| (l.0.0, l.0.1, l.0.3 - origin)).collect();
        tracing::info!("silent bites vs HitInfo.Init: {counts}; {} probed, missed {missed:?}, extra {extra:?}", probe.len());
        return;
    }
    let Some(list) = pins["animals"]["bites"].as_array_mut() else { return };
    let known: Vec<(u64, f64)> = list.iter().filter_map(|b| Some((b["target"].as_u64()?, b["t"].as_f64()? + origin))).collect();
    let new: Vec<Bite> = silent
        .iter()
        .filter(|h| !known.iter().any(|k| k.0 == h.1 && (k.1 - h.3).abs() <= SAME_HIT))
        .map(|h| Bite { t: h.3 - origin, attacker: h.0, target: h.1, userid: 0, damage: biters[&h.0].1, damage_type: BITE, pos: None, victim: 0 })
        .collect();
    tracing::info!("silent bites: {counts}, {} with no bite pinned within {SAME_HIT} s", new.len());
    if new.is_empty() {
        return;
    }
    list.extend(new.iter().filter_map(|b| serde_json::to_value(b).ok()));
    list.sort_by(|a, b| a["t"].as_f64().unwrap_or(0.0).total_cmp(&b["t"].as_f64().unwrap_or(0.0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: f64, tt: f32, ent: u64, state: &str, other: u64) -> Rec {
        Rec { t, tt: Some(tt.to_bits()), clock: "gen2_state".into(), ent: Some(ent), state: Some(state.into()), other: Some(other), ..Default::default() }
    }

    fn frames_and_herd() -> Vec<Rec> {
        let mut v: Vec<Rec> = (0..40)
            .map(|i| Rec { t: 100.0 + f64::from(i) * 0.05, tt: Some((10.0 + i as f32 * 0.05).to_bits()), clock: "spoil".into(), ..Default::default() })
            .collect();
        v.push(Rec { t: 100.0, tt: Some(10.0_f32.to_bits()), clock: "herd_state".into(), ent: Some(9), ..Default::default() });
        v
    }

    #[test]
    fn delays_are_vanillas() {
        assert_eq!(hit_delay("assets/rust.ai/agents/wolf2/wolf2.prefab"), Some(0.6));
        let bear = hit_delay("assets/rust.ai/agents/bear/bear.prefab").unwrap_or(0.0);
        assert!((bear - 0.530_208_3).abs() < 1e-6, "{bear}");
        assert_eq!(hit_delay("crocodile.prefab"), None);
    }

    #[test]
    fn an_attack_on_livestock_hits_on_the_frame_reaching_its_due_unless_it_exits_first() {
        let delay = HashMap::from([(7, 0.6)]);
        let mut clocks = frames_and_herd();
        clocks.push(rec(100.0, 10.0, 7, "Attack", 9));
        clocks.push(rec(100.0, 10.0, 7, "Attack", 4));
        clocks.push(rec(101.0, 11.0, 7, "Leap away", 9));
        let h = hits(&clocks, &Frames::new(&clocks), &delay);
        assert_eq!(h.len(), 1, "4 is no livestock: its hits draw");
        assert_eq!((h[0].0, h[0].1), (7, 9));
        assert!(h[0].2 >= 10.0 + 0.6 && h[0].2 < 10.66, "{}", h[0].2);
        clocks.push(rec(100.3, 10.3, 7, "Chase", 9));
        assert!(hits(&clocks, &Frames::new(&clocks), &delay).is_empty(), "OnStateExit cancels DoDamage");
    }

    #[test]
    fn an_undrawn_hit_lands_only_while_the_victim_isnt_sore_at_the_biter() {
        let clocks = frames_and_herd();
        let frames = Frames::new(&clocks);
        let hit = |t: f64, a: u64| (a, 9, frames.at(t).unwrap_or(f32::NAN), t);
        let draw = |t: f64| draws::Rec { t, site: HURT_SITE.into(), depth: 0, s0: [0; 4], s1: [0; 4], ent: Some(9), tag: 9 };
        let hits = [hit(100.5, 7), hit(100.8, 7), hit(101.1, 7), hit(101.4, 8), hit(101.7, 7)];
        let got: Vec<(u64, f64, bool)> = landed(&hits, &frames, &[draw(101.1)]).iter().map(|(h, d)| (h.0, h.3, *d)).collect();
        assert_eq!(got, [(7, 100.5, false), (7, 101.1, true), (8, 101.4, false), (7, 101.7, false)], "100.8: sore at 7, no draw, a miss");
    }
}
