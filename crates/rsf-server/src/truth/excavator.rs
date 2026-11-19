//! `ExcavatorArm` and `DieselEngine` prefab fields (entities.json).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExcavatorArmFields {
    pub yaw1: f32,
    pub yaw2: f32,
    pub turn_speed: f32,
    pub resource_production_tick_rate: f32,
    pub time_for_full_resources: f32,
    /// `resourcesToMine`: (item shortname, amount).
    pub resources_to_mine: Vec<(String, f32)>,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

pub fn parse_arm(v: &Value, chain: &[String]) -> Option<ExcavatorArmFields> {
    chain.iter().any(|c| c == "ExcavatorArm").then(|| ExcavatorArmFields {
        yaw1: f(v, "yaw1", 0.0),
        yaw2: f(v, "yaw2", 0.0),
        turn_speed: f(v, "turnSpeed", 0.1),
        resource_production_tick_rate: f(v, "resourceProductionTickRate", 3.0),
        time_for_full_resources: f(v, "timeForFullResources", 120.0),
        resources_to_mine: v
            .get("resourcesToMine")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|r| Some((r.get("itemDef")?.as_str()?.trim_start_matches("item:").to_owned(), f(r, "amount", 0.0))))
            .collect(),
    })
}

/// `DieselEngine.runningTimePerFuelUnit`.
pub fn parse_engine(v: &Value, chain: &[String]) -> Option<f32> {
    chain.iter().any(|c| c == "DieselEngine").then(|| f(v, "runningTimePerFuelUnit", 120.0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn arm_fields_parse_resources_in_order() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"yaw1":-4.0,"yaw2":132.3,"turnSpeed":0.05,"resourceProductionTickRate":1.0,"timeForFullResources":120.0,
            "resourcesToMine":[{"amount":100.0,"itemDef":"item:hq.metal.ore"},{"amount":2000.0,"itemDef":"item:sulfur.ore"}]}"#,
        )
        .unwrap();
        let a = super::parse_arm(&v, &["ExcavatorArm".into()]).unwrap();
        assert_eq!(a.resources_to_mine, vec![("hq.metal.ore".into(), 100.0), ("sulfur.ore".into(), 2000.0)]);
        assert_eq!((a.yaw2, a.turn_speed, a.resource_production_tick_rate), (132.3, 0.05, 1.0));
        assert_eq!(super::parse_engine(&v, &["DieselEngine".into()]), Some(120.0));
    }
}
