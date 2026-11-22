//! The window's HerdTap records, read from the rand.jsonl beside the replay's save (the shadow
//! leaves the pins and run dir alone): each animal's `herd_last` + `herd_mind` at the mark the
//! window opens on (its restore), and every later `herd_state` (vanilla's entries, the trace's
//! reference and the navmesh-ready pin).

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value};

/// One vanilla `herd_state`: `Time.time` and the state entered.
#[derive(Debug, Clone)]
pub struct Entry {
    pub tt: f32,
    pub state: String,
}

/// An animal's FSM as the window's opening mark wrote it.
#[derive(Debug, Clone)]
pub struct Start {
    /// The mark's `Time.time`.
    pub at: f32,
    /// The mark's unix time (the draw records' clock).
    pub t: f64,
    /// `herd_last`: its last state entry (`state`, `tt`, `pos`, `rot`, `s0`, `fsm`, `sense`).
    pub last: Map<String, Value>,
    /// `herd_mind`'s `mind`: the FSM's fields, its states' and transitions', `owner.*`.
    pub mind: Map<String, Value>,
}

#[derive(Debug, Default)]
pub struct Records {
    pub start: HashMap<u64, Start>,
    pub entries: HashMap<u64, Vec<Entry>>,
    /// `fsm_skip`: the frames (`Time.time`) vanilla's queue budget left each FSM untouched.
    pub skips: HashMap<u64, Vec<f32>>,
    /// RandTap's calls by `ent`, in order: (unix `t`, site, `s0` ++ `s1`). A single-session window's
    /// pins carry no draw tags (tools/replay `draws::tags_for_life` is multi-session only).
    pub calls: HashMap<u64, Vec<(f64, String, [u32; 8])>>,
}

fn call_of(j: &Value) -> Option<(u64, f64, String, [u32; 8])> {
    let ent = j.get("ent")?.as_u64().filter(|&e| e != 0)?;
    let word = |k: &str, i: usize| j.get(k)?.get(i)?.as_u64().map(|w| w as u32);
    let mut s = [0u32; 8];
    for i in 0..4 {
        s[i] = word("s0", i)?;
        s[i + 4] = word("s1", i)?;
    }
    Some((ent, j.get("t")?.as_f64()?, j.get("site")?.as_str()?.to_owned(), s))
}

fn tt(j: &Value) -> Option<f32> {
    j.get("tt")?.as_u64().map(|b| f32::from_bits(b as u32))
}

/// `rand.jsonl` beside `save`; `opened` = the save's `Time.time`. Vanilla entries between the
/// save and an animal's mark are kept: the shadow can't make them (it starts at the mark).
pub fn read(save: &Path, opened: f32) -> Records {
    let path = save.with_file_name("rand.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        tracing::warn!("rsf.livestock.shadow: no {}", path.display());
        return Records::default();
    };
    let mut r = Records::default();
    let mut last: HashMap<u64, Map<String, Value>> = HashMap::new();
    let wanted = |l: &&str| l.contains("\"clock\":\"herd_") || l.contains("\"clock\":\"fsm_skip\"") || (l.contains("\"site\":") && l.contains("\"ent\":"));
    for line in text.lines().filter(wanted) {
        let Ok(j) = serde_json::from_str::<Value>(line) else { continue };
        if j.get("site").is_some() {
            if let Some((ent, t, site, s)) = call_of(&j) {
                r.calls.entry(ent).or_default().push((t, site, s));
            }
            continue;
        }
        if let (Some(t), Some(ids)) = (tt(&j), j.get("ids").and_then(Value::as_array)) {
            for id in ids.iter().filter_map(Value::as_u64) {
                r.skips.entry(id).or_default().push(t);
            }
            continue;
        }
        let (Some(clock), Some(ent)) = (j.get("clock").and_then(Value::as_str), j.get("ent").and_then(Value::as_u64)) else { continue };
        match clock {
            "herd_last" => {
                if let Some(o) = j.as_object() {
                    last.insert(ent, o.clone());
                }
            }
            // the first mark from the save on opens the window (its start mark follows the save)
            "herd_mind" if tt(&j).is_some_and(|t| t >= opened - 0.05) && !r.start.contains_key(&ent) => {
                let (Some(l), Some(m)) = (last.remove(&ent), j.get("mind").and_then(Value::as_object)) else { continue };
                let t = j.get("t").and_then(Value::as_f64).unwrap_or(0.0);
                r.start.insert(ent, Start { at: tt(&j).unwrap_or(opened), t, last: l, mind: m.clone() });
            }
            "herd_state" => {
                if let (Some(t), Some(s)) = (tt(&j), j.get("state").and_then(Value::as_str)) {
                    r.entries.entry(ent).or_default().push(Entry { tt: t, state: s.to_owned() });
                }
            }
            _ => {}
        }
    }
    for e in r.entries.values_mut() {
        e.retain(|x| x.tt > opened);
    }
    r
}

/// A `herd_mind` value's f32 bits / f64 bits / bool / int.
pub fn f32_of(m: &Map<String, Value>, k: &str) -> Option<f32> {
    m.get(k)?.as_u64().map(|b| f32::from_bits(b as u32))
}

pub fn f64_of(m: &Map<String, Value>, k: &str) -> Option<f64> {
    m.get(k)?.as_u64().map(f64::from_bits)
}

pub fn bool_of(m: &Map<String, Value>, k: &str) -> Option<bool> {
    m.get(k)?.as_bool()
}

pub fn v3_of(m: &Map<String, Value>, k: &str) -> Option<[f32; 3]> {
    let a = m.get(k)?.as_array()?;
    Some([0, 1, 2].map(|i| a.get(i).and_then(Value::as_u64).map_or(0.0, |b| f32::from_bits(b as u32))))
}

/// An `EntityRef`'s uid (0 = none).
pub fn ent_of(m: &Map<String, Value>, k: &str) -> Option<u64> {
    m.get(&format!("{k}.entityRef"))?.as_u64().filter(|&u| u != 0)
}
