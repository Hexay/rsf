//! A `RidableHorse` node ↔ [`Horse`]: gait, stamina, the rider's inputs, the double tap.

use rsf_vectors::Node;
use rsf_vectors::format::f32_val;
use serde_json::Value;

use super::build::{bool_of, f32_of, i64_of};
use crate::horse::Horse;

pub fn horse_of(n: &Node) -> Result<Horse, String> {
    let f = |k: &str| f32_of(n, k).ok_or_else(|| format!("{k} not recorded"));
    let b = |k: &str| bool_of(n, k).ok_or_else(|| format!("{k} not recorded"));
    Ok(Horse {
        gait: i64_of(n, "currentGait").ok_or("currentGait not recorded")? as u8,
        stamina: f("currentStamina")?,
        max_stamina: f("currentMaxStamina")?,
        throttle: f("throttleInput")?,
        steer: f("steerInput")?,
        steer_down: f("steerInputDownTime")?,
        sprint_hold: f("sprintInputHoldTime")?,
        last_duck_tap: f("lastDuckTapTime")?,
        duck_double_tapped: b("duckDoubleTapped")?,
        duck_down: b("duckInputDown")?,
        forward_down: b("forwardInputDown")?,
        backward_down: b("backwardInputDown")?,
        on_ideal: b("onIdealTerrain")?,
        breed: i64_of(n, "currentBreedIndex").unwrap_or(-1) as i32,
        ..Default::default()
    })
}

pub fn horse_fields(h: &Horse) -> Vec<(&'static str, Value)> {
    vec![
        ("currentGait", Value::from(h.gait)),
        ("currentStamina", f32_val(h.stamina)),
        ("currentMaxStamina", f32_val(h.max_stamina)),
        ("throttleInput", f32_val(h.throttle)),
        ("steerInput", f32_val(h.steer)),
        ("steerInputDownTime", f32_val(h.steer_down)),
        ("sprintInputHoldTime", f32_val(h.sprint_hold)),
        ("lastDuckTapTime", f32_val(h.last_duck_tap)),
        ("duckDoubleTapped", Value::Bool(h.duck_double_tapped)),
        ("duckInputDown", Value::Bool(h.duck_down)),
        ("forwardInputDown", Value::Bool(h.forward_down)),
        ("backwardInputDown", Value::Bool(h.backward_down)),
    ]
}
