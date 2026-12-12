//! `EntityFlag_TOD` (a flag on at night or by day) and `EntityFlag_Toggle` (flag-driven events)
//! entity components (EntityFlag_TOD.cs, EntityFlag_Toggle.cs). Breadth pass: unwired.

/// `EntityFlag_TOD`'s prefab fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagTod {
    pub desired_flag: i32,
    pub on_at_night: bool,
}

/// An `EntityFlag_TOD` invoke.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TodInvoke {
    /// `Invoke(Initialize, 1)`.
    Initialize { delay: f32 },
    /// `InvokeRandomized(DoTimeCheck, 0, 5, 1)`.
    DoTimeCheck { delay: f32, repeat: f32, random: f32 },
}

/// port: EntityFlag_TOD.Start
#[crate::probe::hit]
pub fn tod_start() -> TodInvoke {
    TodInvoke::Initialize { delay: 1.0 }
}

/// port: EntityFlag_TOD.Initialize — server entities only.
#[crate::probe::hit]
pub fn tod_initialize(has_server_entity: bool) -> Option<TodInvoke> {
    has_server_entity.then_some(TodInvoke::DoTimeCheck { delay: 0.0, repeat: 5.0, random: 1.0 })
}

/// port: EntityFlag_TOD.WantsOn — `is_night` = `TOD_Sky.Instance?.IsNight` (None: no sky).
#[crate::probe::hit]
pub fn tod_wants_on(t: &FlagTod, is_night: Option<bool>) -> bool {
    is_night.is_some_and(|n| t.on_at_night == n)
}

/// port: EntityFlag_TOD.DoTimeCheck — the entity's new flags when they change (a
/// `SendNetworkUpdate` scope set). `HasFlag` of a multi-bit flag means all bits.
#[crate::probe::hit]
pub fn tod_do_time_check(t: &FlagTod, flags: i32, is_night: Option<bool>) -> Option<i32> {
    let has = flags & t.desired_flag == t.desired_flag;
    let want = tod_wants_on(t, is_night);
    (has != want).then_some(if want { flags | t.desired_flag } else { flags & !t.desired_flag })
}

/// `EntityFlag_Toggle.FlagCheck`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagCheck {
    All,
    Any,
}

/// `EntityFlag_Toggle`'s fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagToggle {
    pub run_clientside: bool,
    pub run_serverside: bool,
    pub flag: i32,
    pub flag_check: FlagCheck,
    pub not_flag: i32,
    pub has_run_once: bool,
    pub last_toggle_on: bool,
}

/// port: EntityFlag_Toggle.OnDisable
#[crate::probe::hit]
pub fn toggle_on_disable(t: &mut FlagToggle) {
    t.has_run_once = false;
    t.last_toggle_on = false;
}

/// port: EntityFlag_Toggle.OnStateToggled — empty on the base component.
#[crate::probe::hit]
pub fn toggle_on_state_toggled(_state: bool) {}

/// port: EntityFlag_Toggle.DoUpdate — the new state when it toggles (or on the first run): the
/// caller fires `onFlagEnabled` / `onFlagDisabled`, then `OnStateToggled`.
#[crate::probe::hit]
pub fn toggle_do_update(t: &mut FlagToggle, flags: i32) -> Option<bool> {
    let mut on = match t.flag_check {
        FlagCheck::All => flags & t.flag == t.flag,
        FlagCheck::Any => flags & t.flag != 0,
    };
    if flags & t.not_flag != 0 {
        on = false;
    }
    if t.has_run_once && on == t.last_toggle_on {
        return None;
    }
    t.has_run_once = true;
    t.last_toggle_on = on;
    toggle_on_state_toggled(on);
    Some(on)
}

/// port: EntityFlag_Toggle.OnSendNetworkUpdate
#[crate::probe::hit]
pub fn toggle_on_send_network_update(t: &mut FlagToggle, flags: i32) -> Option<bool> {
    if t.run_serverside { toggle_do_update(t, flags) } else { None }
}

/// port: EntityFlag_Toggle.PreProcess — whether the component is removed from the prefab.
#[crate::probe::hit]
pub fn toggle_pre_process(t: &FlagToggle, serverside: bool, clientside: bool) -> bool {
    (!clientside || !t.run_clientside) && (!serverside || !t.run_serverside)
}
