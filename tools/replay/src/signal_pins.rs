//! Vanilla's unseen tunnel track users, pinned by their effect: the train signals Red (occupied)
//! in the window's start save and in its end save. Their occupants (unsaved workcarts or
//! barricades, alive before the window) are in neither save and no client saw them
//! (data/pins.toml [none]; rsf-server `vehicle::engine::train_phantom`).

use capdiff::names::Names;
use rsf_proto::generated::protobuf::Entity;
use serde_json::{Value, json};

/// `TrainSignal`'s `Flag_Red` (`Flags.Reserved1`).
const RED: i32 = 0x80;
const SIGNAL: &str = "train_signal_lights";

/// The uids of the Red signals among `entities`, ascending.
pub fn red(entities: &[Entity], names: &Names) -> Vec<u64> {
    let mut out: Vec<u64> = entities
        .iter()
        .filter(|e| e.base_entity.as_ref().is_some_and(|b| b.flags & RED != 0))
        .filter_map(|e| e.base_networkable.as_ref())
        .filter(|n| names.get(n.prefab_id).contains(SIGNAL))
        .map(|n| n.uid.0)
        .collect();
    out.sort_unstable();
    out
}

/// Sets `pins["signals"]`: `red_start`, and with an end save `red_end` and its time `end_at`
/// on the pins' clock (`at` absolute, `origin` the clock's).
pub fn pin(pins: &mut Value, red_start: Vec<u64>, end: Option<(&std::path::Path, Option<f64>)>, origin: f64, names: &Names) {
    let mut v = json!({ "red_start": red_start });
    if let Some((path, Some(at))) = end
        && let Ok(save) = rsf_server::world::sav::load(path)
    {
        v["red_end"] = json!(red(&save.entities, names));
        v["end_at"] = json!(at - origin);
    }
    pins["signals"] = v;
}
