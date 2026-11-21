//! A frame's IO child driving the frame (`EntityFlag_ToggleNotify` → `IFlagNotify`); the
//! ShutterFrame side is `sync::shutter_flag_toggled`.

use serde_json::Value;

use super::Sign;
use crate::env::{Env, traced};

/// `flagsToToggle` as the dump writes it: the int, or the one flag's enum name.
pub fn flags_value(v: &Value) -> Option<i32> {
    v.as_i64().map(|x| x as i32).or_else(|| (v.as_str() == Some("On")).then_some(crate::flags::ON))
}

/// port: FlagTogglePhotoFrame.OnFlagToggled — `flagsToToggle` set to `state` (the caller sends
/// the update when they changed).
pub fn photo_flag_toggled(env: &mut dyn Env, s: &mut Sign, flags_to_toggle: i32, state: bool) {
    traced(env, "FlagTogglePhotoFrame.OnFlagToggled", s.id, &[("state", Value::from(state))], |_| {
        s.flags = if state { s.flags | flags_to_toggle } else { s.flags & !flags_to_toggle };
    })
}
