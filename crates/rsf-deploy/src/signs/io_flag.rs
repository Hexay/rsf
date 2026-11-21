//! A frame's IO child driving the frame: its `EntityFlag_ToggleNotify` → `IFlagNotify`. The
//! ShutterFrame side is `sync::shutter_flag_toggled`.

use serde_json::Value;

use super::Sign;
use crate::env::{Env, traced};

/// An `EntityFlag_Toggle` (or its `EntityFlag_ToggleNotify`) on an entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toggle {
    pub flag: i32,
    /// `flagCheck == Any`.
    pub any: bool,
    pub not_flag: i32,
    pub run_serverside: bool,
    /// `EntityFlag_ToggleNotify.UseEntityParent`; `None` for a plain `EntityFlag_Toggle`.
    pub notify: Option<bool>,
    pub has_run_once: bool,
    pub last_on: bool,
}

/// The notified `IFlagNotify`: the entity itself (`false`) or its parent (`true`), and the state.
pub type Notify<'a> = &'a mut dyn FnMut(&mut dyn Env, bool, bool);

/// port: EntityFlag_Toggle.OnSendNetworkUpdate
pub fn on_send_network_update(env: &mut dyn Env, host: u64, t: &mut Toggle, flags: i32, notify: Notify) {
    traced(env, "EntityFlag_Toggle.OnSendNetworkUpdate", host, &[("entity", Value::from(host))], |env| {
        if t.run_serverside {
            do_update(env, host, t, flags, notify);
        }
    })
}

/// port: EntityFlag_Toggle.DoUpdate — the first run, then each change of the flag test.
pub fn do_update(env: &mut dyn Env, host: u64, t: &mut Toggle, flags: i32, notify: Notify) {
    traced(env, "EntityFlag_Toggle.DoUpdate", host, &[("entity", Value::from(host))], |env| {
        let on = if t.any { flags & t.flag != 0 } else { flags & t.flag == t.flag } && flags & t.not_flag == 0;
        if t.has_run_once && on == t.last_on {
            return;
        }
        t.has_run_once = true;
        t.last_on = on;
        if let Some(parent) = t.notify {
            on_state_toggled(env, host, parent, on, notify);
        }
    })
}

/// port: EntityFlag_ToggleNotify.OnStateToggled
pub fn on_state_toggled(env: &mut dyn Env, host: u64, parent: bool, state: bool, notify: Notify) {
    traced(env, "EntityFlag_ToggleNotify.OnStateToggled", host, &[("state", Value::from(state))], |env| {
        notify(env, parent, state)
    })
}

/// `flagsToToggle` as the dump writes it: the int, or the one flag's enum name.
pub fn flags_value(v: &Value) -> Option<i32> {
    v.as_i64().map(|x| x as i32).or_else(|| (v.as_str() == Some("On")).then_some(crate::flags::ON))
}

/// port: FlagTogglePhotoFrame.OnFlagToggled — `flagsToToggle` set to `state`; a change sends the
/// update ([`send_network_update`]).
pub fn photo_flag_toggled(env: &mut dyn Env, s: &mut Sign, flags_to_toggle: i32, state: bool) {
    traced(env, "FlagTogglePhotoFrame.OnFlagToggled", s.id, &[("state", Value::from(state))], |env| {
        let old = s.flags;
        s.flags = if state { s.flags | flags_to_toggle } else { s.flags & !flags_to_toggle };
        if s.flags != old {
            send_network_update(env, s);
        }
    })
}

/// `SendNetworkUpdate()`'s `OnSendNetworkUpdate` on the sign's own toggle (client effects only),
/// traced; the caller sends the update.
pub fn send_network_update(env: &mut dyn Env, s: &Sign) {
    if s.has_toggle {
        traced(env, "EntityFlag_Toggle.OnSendNetworkUpdate", s.id, &[("entity", Value::from(s.id))], |_| ());
    }
}
