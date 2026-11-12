//! The attack helicopter's rocket pod (`AttackHelicopterRockets`) and flare fields, from
//! entities.json; muzzle and flare poses are components.json's (`truth::components`).

use serde_json::Value;

use super::fields::ref_name;

#[derive(Debug, Clone, Default)]
pub struct AttackFields {
    pub rockets: Option<RocketPod>,
    /// `AttackHelicopter.flareFireFX`, `pilotFlare`, `flareLaunchVel`.
    pub flare_fx: Option<String>,
    pub pilot_flare: Option<String>,
    pub flare_launch_vel: f32,
}

#[derive(Debug, Clone, Default)]
pub struct RocketPod {
    pub time_between_rockets: f32,
    pub time_between_flares: f32,
    pub reload_time: f32,
    pub rockets_per_reload: i32,
    /// Item shortnames.
    pub hv: String,
    pub incendiary: String,
    pub flare: String,
    pub tube_fx: Option<String>,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<AttackFields> {
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(|p| ref_name(p).to_owned());
    if chain.iter().any(|c| c == "AttackHelicopterRockets") {
        return Some(AttackFields {
            rockets: Some(RocketPod {
                time_between_rockets: f("timeBetweenRockets", 0.5),
                time_between_flares: f("timeBetweenFlares", 30.0),
                reload_time: f("reloadTime", 8.0),
                rockets_per_reload: f("rocketsPerReload", 6.0) as i32,
                hv: s("hvRocketDef")?,
                incendiary: s("incendiaryRocketDef")?,
                flare: s("flareItemDef")?,
                tube_fx: s("rocketFireTubeFX"),
            }),
            ..Default::default()
        });
    }
    chain.iter().any(|c| c == "AttackHelicopter").then(|| AttackFields {
        rockets: None,
        flare_fx: s("flareFireFX"),
        pilot_flare: s("pilotFlare"),
        flare_launch_vel: f("flareLaunchVel", 10.0),
    })
}
