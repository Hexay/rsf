//! placebake `--extra` data (`extra.json` beside placement.json): the `Deployable` of prefabs a
//! `Deployer` places into a slot (locks), and `ItemBlueprint`s the truth dump lacks (`door.key`:
//! not user craftable, so not in blueprints.json).

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value as Json;

use crate::Error;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprint;

/// `Deployable` fields `Deployer.DoDeploy` reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SlotDeployable {
    pub to_slot: bool,
    /// `BaseEntity.Slot`.
    pub slot: i32,
    pub place_effect: Option<String>,
}

/// A fire's `TriggerTemperature` / `TriggerComfort` children (root-space position; toggled
/// with `Flags.On` by the prefab's `EntityFlag_Toggle`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Heat {
    /// (Temperature, triggerSize, minSize, position).
    pub temperature: Option<(f32, f32, f32, [f32; 3])>,
    /// (triggerSize, baseComfort, minComfortRange, position).
    pub comfort: Option<(f32, f32, f32, [f32; 3])>,
}

#[derive(Debug, Clone, Default)]
pub struct BaseDefs {
    /// By lowercase prefab path.
    pub deployables: HashMap<String, SlotDeployable>,
    pub blueprints: Vec<Blueprint>,
    /// By lowercase prefab path.
    pub heat: HashMap<String, Heat>,
}

fn num(v: &Json) -> f32 {
    v.as_f64().unwrap_or(0.0) as f32
}

fn pos(b: &Json) -> [f32; 3] {
    let p = |i: usize| num(&b["pos"][i]);
    [p(0), p(1), p(2)]
}

fn int(v: &Json) -> i64 {
    v.as_i64().or_else(|| v.as_bool().map(i64::from)).unwrap_or(0)
}

impl BaseDefs {
    /// `extra.json` in `placement`'s directory; missing → none (with a warning).
    pub fn read_beside(placement: &Path, items: &ItemDefinitions) -> Result<Self, Error> {
        let p = placement.with_file_name("extra.json");
        match std::fs::read_to_string(&p) {
            Ok(text) => Self::parse(&text, items),
            Err(_) => {
                tracing::warn!(
                    "{} missing (placebake --extra, docs/server/BASE.md): no locks deploy",
                    p.display()
                );
                Ok(Self::default())
            }
        }
    }

    pub fn parse(text: &str, items: &ItemDefinitions) -> Result<Self, Error> {
        let doc: Json = serde_json::from_str(text).map_err(|e| format!("extra.json: {e}"))?;
        let mut out = Self::default();
        for p in doc["prefabs"].as_array().into_iter().flatten() {
            let path = p["path"].as_str().unwrap_or_default().to_ascii_lowercase();
            let of = |t: &str| {
                p["behaviours"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|b| b["type"] == t && b["node"] == 0)
                    .map(|b| &b["fields"])
            };
            if let Some(d) = of("Deployable") {
                out.deployables.insert(
                    path.clone(),
                    SlotDeployable {
                        to_slot: int(&d["toSlot"]) != 0,
                        slot: int(&d["slot"]) as i32,
                        place_effect: d["placeEffect"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                    },
                );
            }
            let any = |t: &str| {
                p["behaviours"].as_array().into_iter().flatten().find(|b| b["type"] == t)
            };
            let heat = Heat {
                temperature: any("TriggerTemperature").map(|b| {
                    let f = &b["fields"];
                    (num(&f["Temperature"]), num(&f["triggerSize"]), num(&f["minSize"]), pos(b))
                }),
                comfort: any("TriggerComfort").map(|b| {
                    let f = &b["fields"];
                    (num(&f["triggerSize"]), num(&f["baseComfort"]), num(&f["minComfortRange"]), pos(b))
                }),
            };
            if heat != Heat::default() {
                out.heat.insert(path.clone(), heat);
            }
            if let (Some(def), Some(bp)) = (of("ItemDefinition"), of("ItemBlueprint")) {
                out.blueprints.push(blueprint(def, bp, items));
            }
        }
        Ok(out)
    }
}

/// The `ItemBlueprint` on an item prefab, its ingredients resolved by shortname.
fn blueprint(def: &Json, bp: &Json, items: &ItemDefinitions) -> Blueprint {
    let ingredients = bp["ingredients"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let name = i["itemDef"].as_str()?.strip_prefix("item:")?;
            Some((items.by_name(name)?.itemid, i["amount"].as_f64()? as f32))
        })
        .collect();
    let time = bp["time"].as_f64().unwrap_or(0.0) as f32;
    Blueprint {
        itemid: int(&def["itemid"]) as i32,
        ingredients,
        user_craftable: int(&bp["userCraftable"]) != 0,
        workbench_level_required: int(&bp["workbenchLevelRequired"]) as i32,
        time,
        amount_to_create: int(&bp["amountToCreate"]) as i32,
        force_this_craft_time: int(&bp["ForceThisCraftTime"]) != 0,
        needs_steam_item: int(&bp["NeedsSteamItem"]) != 0,
        require_unlocked_item: None,
        era_override: None,
        dumped_craft_time: time,
    }
}
