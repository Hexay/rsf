//! BodyTap `launch` records (`clock_ticks.launch`: vanilla's uid, spawn time and pose of each
//! dropped item, bag and corpse) over what the client's stream implies. A body first sent in a
//! later group snapshot (its client not yet subscribed where it spawned) reads there as saved or
//! as a fresh spawn at that time and place, so ours' launch of it matched nothing. Its
//! `item_tracks`, `impacts` and `merges` get the launch's time and spawn position.

use serde_json::{Value, json};

fn position(bits: &Value) -> Option<[f32; 3]> {
    let b = bits.as_array()?;
    let f = |i: usize| b.get(i)?.as_u64().map(|x| f32::from_bits(x as u32));
    Some([f(0)?, f(1)?, f(2)?])
}

fn rows<'a>(pins: &'a mut Value, key: &str) -> impl Iterator<Item = &'a mut Value> {
    pins[key].as_array_mut().into_iter().flatten()
}

/// `saved`: the window save's uids. Those launched before it are saved bodies, claimed by uid
/// (`at` none); a launch time would make their tracks fresh ones nothing claims (hunt-15 s6).
pub fn apply(pins: &mut Value, saved: &std::collections::HashSet<u64>) {
    let Some(launches) = pins["clock_ticks"]["launch"].as_object().cloned() else { return };
    let mut fixed = 0;
    for (uid, ticks) in launches {
        let Ok(uid) = uid.parse::<u64>() else { continue };
        if saved.contains(&uid) {
            continue;
        }
        let Some(first) = ticks.as_array().and_then(|a| a.first()) else { continue };
        let (Some(t), Some(pos)) = (first["t"].as_f64(), position(&first["pos"])) else { continue };
        let mut prefab = None;
        for k in rows(pins, "item_tracks").filter(|k| k["uid"] == uid) {
            fixed += usize::from(k["at"].as_f64() != Some(t));
            (k["at"], k["spawn"]) = (json!(t), json!(pos));
            prefab = k["prefab"].as_u64();
        }
        let item = first["item"].as_i64().unwrap_or(0);
        if let Some(list) = pins["impacts"].as_array_mut() {
            match list.iter().position(|i| i["uid"] == uid) {
                Some(i) => (list[i]["at"], list[i]["pos"]) = (json!(t), json!(pos)),
                None if item != 0 && prefab.is_some() => {
                    list.push(json!({ "uid": uid, "prefab": prefab, "itemid": item, "pos": pos, "at": t, "signals": [] }));
                }
                None => {}
            }
        }
        for m in rows(pins, "merges") {
            for (id, fresh) in [("from", "from_fresh"), ("into", "into_fresh")] {
                if m[id] == uid {
                    m[fresh] = json!(true);
                }
            }
        }
    }
    if let Some(list) = pins["impacts"].as_array_mut() {
        list.sort_by(|a, b| a["at"].as_f64().unwrap_or(0.0).total_cmp(&b["at"].as_f64().unwrap_or(0.0)));
    }
    if fixed > 0 {
        tracing::info!("launches: {fixed} recorded bodies' spawn time and place taken from BodyTap");
    }
}
