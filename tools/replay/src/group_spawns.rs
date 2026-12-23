//! Vanilla's unseen in-window train cars: the tunnel stations' `WorkCartSpawner` groups
//! (`SpawnGroup.SpawnRepeating`) place workcarts no client sees, and no record has their pose.
//! Pinned from the tap's `spawn` record (uid, prefab, time); ours places each at its group's free
//! point (rsf-server `spawn_group::pinned`).

use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::Spawn;
use serde_json::Value;

use crate::world::WorldPin;

const TRAINS: &str = "assets/content/vehicles/trains/";
const ROOT: &str = ".entity.prefab";

/// The unseen in-window train car spawns (uid past `uid_base`, at or after `origin`) as group
/// spawn pins, `at` on the pins' clock.
pub fn pins(world: &[Value], spawns: &[Spawn], origin: f64, uid_base: u64, names: &Names) -> Vec<WorldPin> {
    let known: HashSet<u64> = world.iter().filter_map(|p| p["uid"].as_u64()).collect();
    spawns
        .iter()
        .filter(|s| !s.load && s.uid > uid_base && s.t >= origin && !known.contains(&s.uid))
        .filter_map(|s| {
            let path = names.get(s.prefab);
            (path.starts_with(TRAINS) && path.ends_with(ROOT)).then(|| WorldPin {
                uid: s.uid,
                prefab: s.prefab,
                path,
                pos: [0.0; 3],
                rot: [0.0; 3],
                at: Some(s.t - origin),
                sink: None,
                sink_group: Vec::new(),
                sunk: false,
                unsaved: false,
                snapshot: String::new(),
                children: Vec::new(),
                population: None,
                group_spawn: true,
            })
        })
        .collect()
}

/// Adds [`pins`] to the pins' `world`, kept in uid order.
pub fn merge(world: &mut Vec<Value>, spawns: &[Spawn], origin: f64, uid_base: u64, names: &Names) {
    let new = pins(world, spawns, origin, uid_base, names);
    if new.is_empty() {
        return;
    }
    tracing::info!("group spawns: {} unseen train car spawns pinned", new.len());
    world.extend(new.iter().filter_map(|p| serde_json::to_value(p).ok()));
    world.sort_by_key(|p| p["uid"].as_u64().unwrap_or(0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unseen_in_window_roots() {
        let names = Names::from_pairs([
            (1, "assets/content/vehicles/trains/workcart/workcart.entity.prefab".into()),
            (2, "assets/content/vehicles/trains/workcart/subents/workcart_fuel_storage.prefab".into()),
        ]);
        let sp = |t: f64, uid: u64, prefab: u32| Spawn { t, uid, prefab, load: false, pop: None };
        let spawns = [sp(9.0, 5, 1), sp(11.0, 20, 1), sp(11.0, 21, 2), sp(12.0, 30, 1)];
        let seen = [serde_json::json!({ "uid": 30 })];
        let out = pins(&seen, &spawns, 10.0, 10, &names);
        assert_eq!(out.iter().map(|p| (p.uid, p.at)).collect::<Vec<_>>(), [(20, Some(1.0))]);
        assert!(out[0].group_spawn);
    }
}
