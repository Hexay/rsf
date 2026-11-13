//! `ResourceGatherItemConfig` (components.json `resourceGatherItemConfig`): the tools that
//! bypass a resource type's hotspot game, with their `hotspotGatherBonusScale`.

use std::collections::HashMap;

use serde_json::Value;

use super::components::GatherType;
use super::items::ItemDefinitions;

#[derive(Debug, Clone, Default)]
pub struct HotspotBypass(HashMap<(GatherType, i32), f32>);

impl HotspotBypass {
    /// port: ResourceGatherItemConfig.FillHotspotBypassItemsLookup — the first entry per
    /// resource type; each item's redirects (`ItemManager.redirectPerItem`) share its scale.
    #[crate::probe::hit]
    pub fn parse(config: Option<&Value>, items: &ItemDefinitions) -> Self {
        let mut map = HashMap::new();
        let entries = config.and_then(|c| c.get("itemDataEntries")).and_then(Value::as_array);
        let mut seen = Vec::new();
        for e in entries.into_iter().flatten() {
            let Some(t) = e.get("resourceType").and_then(gather_type) else { continue };
            if seen.contains(&t) {
                continue;
            }
            seen.push(t);
            for d in e.get("hotspotBypassItems").and_then(Value::as_array).into_iter().flatten() {
                let name = d.get("item").and_then(Value::as_str).map(|s| s.strip_prefix("item:").unwrap_or(s));
                let Some(def) = name.and_then(|n| items.by_name(n)) else { continue };
                let scale = d.get("hotspotGatherBonusScale").and_then(Value::as_f64).map_or(1.0, |x| x as f32);
                map.insert((t, def.itemid), scale);
                for r in items.iter().filter(|r| r.redirect_of == Some(def.itemid)) {
                    map.insert((t, r.itemid), scale);
                }
            }
        }
        Self(map)
    }

    /// port: ResourceGatherItemConfig.CanItemBypassHotspotGathering — the item's
    /// `hotspotGatherBonusScale` when it bypasses `t`'s hotspots.
    #[crate::probe::hit]
    pub fn scale(&self, t: GatherType, itemid: i32) -> Option<f32> {
        self.0.get(&(t, itemid)).copied()
    }
}

fn gather_type(v: &Value) -> Option<GatherType> {
    match v.as_str()? {
        "Tree" => Some(GatherType::Tree),
        "Ore" => Some(GatherType::Ore),
        "Flesh" => Some(GatherType::Flesh),
        _ => None,
    }
}
