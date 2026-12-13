//! Toggle and ToggleGroup: the on/off state, the one-on rule and the fade of `Toggle.graphic`.

use crate::selectable::Selectable;
use crate::tree::{CompId, Kind, Ui, ValueChanged};

#[derive(Clone, Debug)]
pub struct Toggle {
    pub selectable: Selectable,
    pub group: Option<CompId>,
    pub is_on: bool,
    pub graphic: Option<CompId>,
    /// `toggleTransition == ToggleTransition.Fade`
    pub fade: bool,
}

impl Default for Toggle {
    fn default() -> Self {
        Self { selectable: Selectable::default(), group: None, is_on: false, graphic: None, fade: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToggleGroup {
    pub allow_switch_off: bool,
    pub(crate) toggles: Vec<CompId>,
}

impl ToggleGroup {
    /// `m_Toggles.Count`
    pub fn registered(&self) -> usize {
        self.toggles.len()
    }
}

impl Ui {
    pub fn toggle(&self, c: CompId) -> &Toggle {
        match &self.comp(c).kind {
            Kind::Toggle(toggle) => toggle,
            _ => panic!("component {c:?} is not a Toggle"),
        }
    }

    fn toggle_mut(&mut self, c: CompId) -> &mut Toggle {
        match &mut self.comp_mut(c).kind {
            Kind::Toggle(toggle) => toggle,
            _ => panic!("component {c:?} is not a Toggle"),
        }
    }

    pub fn toggle_group(&self, c: CompId) -> &ToggleGroup {
        match &self.comp(c).kind {
            Kind::ToggleGroup(group) => group,
            _ => panic!("component {c:?} is not a ToggleGroup"),
        }
    }

    pub fn toggle_group_mut(&mut self, c: CompId) -> &mut ToggleGroup {
        match &mut self.comp_mut(c).kind {
            Kind::ToggleGroup(group) => group,
            _ => panic!("component {c:?} is not a ToggleGroup"),
        }
    }

    /// port: Toggle.OnEnable
    pub(crate) fn toggle_on_enable(&mut self, c: CompId) {
        self.selectable_on_enable(c);
        let group = self.toggle(c).group;
        self.set_toggle_group(c, group, false);
        self.toggle_play_effect(c, true);
    }

    /// port: Toggle.OnDisable
    pub(crate) fn toggle_on_disable(&mut self, c: CompId) {
        self.set_toggle_group(c, None, false);
        self.selectable_on_disable(c);
    }

    /// port: Toggle.PlayEffect
    /// port: Toggle.Start
    pub(crate) fn toggle_play_effect(&mut self, c: CompId, instant: bool) {
        let toggle = self.toggle(c);
        if let Some(graphic) = toggle.graphic {
            self.graphic_cross_fade_alpha(graphic, if toggle.is_on { 1.0 } else { 0.0 }, if instant { 0.0 } else { 0.1 });
        }
    }

    /// port: Toggle.set_group
    pub fn toggle_set_group(&mut self, c: CompId, value: Option<CompId>) {
        self.set_toggle_group(c, value, true);
    }

    /// port: Toggle.SetToggleGroup
    fn set_toggle_group(&mut self, c: CompId, new_group: Option<CompId>, set_member_value: bool) {
        if let Some(group) = self.toggle(c).group {
            // port: ToggleGroup.UnregisterToggle
            self.toggle_group_mut(group).toggles.retain(|&t| t != c);
        }
        if set_member_value {
            self.toggle_mut(c).group = new_group;
        }
        let Some(new_group) = new_group else { return };
        if self.is_active_and_enabled(c) {
            // port: ToggleGroup.RegisterToggle
            let toggles = &mut self.toggle_group_mut(new_group).toggles;
            if !toggles.contains(&c) {
                toggles.push(c);
            }
        }
        if self.toggle(c).is_on && self.is_active_and_enabled(c) {
            self.notify_toggle_on(new_group, c, true);
        }
    }

    /// port: Toggle.set_isOn
    pub fn toggle_set_is_on(&mut self, c: CompId, value: bool) {
        self.toggle_set(c, value, true);
    }

    /// port: Toggle.SetIsOnWithoutNotify
    pub fn toggle_set_is_on_without_notify(&mut self, c: CompId, value: bool) {
        self.toggle_set(c, value, false);
    }

    /// port: Toggle.Set
    fn toggle_set(&mut self, c: CompId, value: bool, send_callback: bool) {
        if self.toggle(c).is_on == value {
            return;
        }
        self.toggle_mut(c).is_on = value;
        if let Some(group) = self.toggle(c).group
            && self.is_active_and_enabled(group)
            && self.is_active_and_enabled(c)
            && (self.toggle(c).is_on || (!self.any_toggles_on(group) && !self.toggle_group(group).allow_switch_off))
        {
            self.toggle_mut(c).is_on = true;
            self.notify_toggle_on(group, c, send_callback);
        }
        let instant = !self.toggle(c).fade;
        self.toggle_play_effect(c, instant);
        if send_callback {
            self.events.push(ValueChanged::Bool(c.node, self.toggle(c).is_on));
        }
    }

    /// port: Toggle.InternalToggle
    /// port: Toggle.OnSubmit
    pub fn toggle_on_submit(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) && self.selectable(c).is_interactable() {
            let value = !self.toggle(c).is_on;
            self.toggle_set(c, value, true);
        }
    }

    /// port: Toggle.OnPointerClick
    pub fn toggle_on_pointer_click(&mut self, c: CompId, left: bool) {
        if left {
            self.toggle_on_submit(c);
        }
    }

    /// port: ToggleGroup.NotifyToggleOn
    /// port: ToggleGroup.ValidateToggleIsInGroup
    fn notify_toggle_on(&mut self, group: CompId, toggle: CompId, send_callback: bool) {
        if !self.toggle_group(group).toggles.contains(&toggle) {
            // ArgumentException in the DLL. Every caller registers the toggle first; counted so a test would see it.
            self.logged_exceptions += 1;
            return;
        }
        let mut i = 0;
        while i < self.toggle_group(group).toggles.len() {
            let other = self.toggle_group(group).toggles[i];
            if other != toggle {
                self.toggle_set(other, false, send_callback);
            }
            i += 1;
        }
    }

    /// port: ToggleGroup.AnyTogglesOn
    pub fn any_toggles_on(&self, group: CompId) -> bool {
        self.toggle_group(group).toggles.iter().any(|&t| self.toggle(t).is_on)
    }

    /// port: ToggleGroup.EnsureValidState
    /// port: ToggleGroup.OnEnable
    /// port: ToggleGroup.Start
    /// port: ToggleGroup.ActiveToggles
    /// port: ToggleGroup.GetFirstActiveToggle
    pub fn ensure_valid_state(&mut self, group: CompId) {
        if !self.toggle_group(group).allow_switch_off && !self.any_toggles_on(group) && !self.toggle_group(group).toggles.is_empty() {
            let first = self.toggle_group(group).toggles[0];
            self.toggle_set(first, true, true);
            let first = self.toggle_group(group).toggles[0];
            self.notify_toggle_on(group, first, true);
        }
        let on = |ui: &Ui, i: usize| ui.toggle(ui.toggle_group(group).toggles[i]).is_on;
        let count = self.toggle_group(group).toggles.len();
        if (0..count).filter(|&i| on(self, i)).count() <= 1 {
            return;
        }
        let first_active_toggle = (0..count).find(|&i| on(self, i)).map(|i| self.toggle_group(group).toggles[i]);
        // `ActiveToggles()` is a lazy Where: each toggle is tested when the loop reaches it.
        for i in 0..count {
            if !on(self, i) {
                continue;
            }
            let item = self.toggle_group(group).toggles[i];
            if Some(item) != first_active_toggle {
                self.toggle_set(item, false, true);
            }
        }
    }

    /// port: ToggleGroup.SetAllTogglesOff
    pub fn set_all_toggles_off(&mut self, group: CompId, send_callback: bool) {
        let flag = self.toggle_group(group).allow_switch_off;
        self.toggle_group_mut(group).allow_switch_off = true;
        let mut i = 0;
        while i < self.toggle_group(group).toggles.len() {
            let toggle = self.toggle_group(group).toggles[i];
            self.toggle_set(toggle, false, send_callback);
            i += 1;
        }
        self.toggle_group_mut(group).allow_switch_off = flag;
    }
}
