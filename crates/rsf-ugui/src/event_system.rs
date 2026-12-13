//! EventSystem: the list of enabled systems (`current` = the first), the selected object and its guard, and
//! Selectable's side of it (the static selectable list, `Select`). No input module runs: `execute_events`
//! takes the events a module would send.

use crate::execute_events::{EventData, Handler};
use crate::tree::{CompId, Kind, NodeId, Ui, ValueChanged};

#[derive(Clone, Debug)]
pub struct EventSystem {
    /// Read by input modules only.
    pub first_selected: Option<NodeId>,
    pub send_navigation_events: bool,
    pub drag_threshold: i32,
    pub(crate) current_selected: Option<NodeId>,
    pub(crate) selection_guard: bool,
}

impl Default for EventSystem {
    fn default() -> Self {
        Self { first_selected: None, send_navigation_events: true, drag_threshold: 10, current_selected: None, selection_guard: false }
    }
}

impl EventSystem {
    /// port: EventSystem.get_currentSelectedGameObject
    pub fn current_selected_game_object(&self) -> Option<NodeId> {
        self.current_selected
    }

    /// port: EventSystem.get_alreadySelecting
    pub fn already_selecting(&self) -> bool {
        self.selection_guard
    }
}

/// What a script's select / deselect handler does besides being told: nothing, `target.Select()`, or
/// `SetSelectedGameObject(target's object)` on the current EventSystem.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reentry {
    #[default]
    None,
    Select,
    SetSelected,
}

/// A script's ISelectHandler / IDeselectHandler: raises `ValueChanged::Selected` and may re-enter the selection.
#[derive(Clone, Debug, Default)]
pub struct SelectProbe {
    pub on_select: Reentry,
    pub on_deselect: Reentry,
    pub target: Option<CompId>,
}

/// What the DLL keeps in statics.
#[derive(Clone, Debug, Default)]
pub struct InputState {
    /// EventSystem.m_EventSystems: the enabled systems, `current` first.
    pub(crate) event_systems: Vec<CompId>,
    /// Selectable.s_Selectables
    pub(crate) selectables: Vec<CompId>,
    /// Errors the EventSystem logged (selection guard, unknown `current`).
    pub logged_errors: u32,
    /// Scrollbar.ClickRepeat routines waiting on WaitForEndOfFrame, in the order started: (scrollbar, screen position).
    pub(crate) click_repeats: Vec<(CompId, crate::tree::Vec2)>,
}

impl Ui {
    pub fn event_system(&self, c: CompId) -> &EventSystem {
        match &self.comp(c).kind {
            Kind::EventSystem(e) => e,
            _ => panic!("component {c:?} is not an EventSystem"),
        }
    }

    fn event_system_mut(&mut self, c: CompId) -> &mut EventSystem {
        match &mut self.comp_mut(c).kind {
            Kind::EventSystem(e) => e,
            _ => panic!("component {c:?} is not an EventSystem"),
        }
    }

    /// port: EventSystem.get_current
    pub fn event_system_current(&self) -> Option<CompId> {
        self.input.event_systems.first().copied()
    }

    /// port: EventSystem.set_current
    pub fn event_system_set_current(&mut self, value: CompId) {
        match self.input.event_systems.iter().position(|&e| e == value) {
            Some(0) => {}
            Some(num) => {
                self.input.event_systems.remove(num);
                self.input.event_systems.insert(0, value);
            }
            None => self.input.logged_errors += 1,
        }
    }

    /// port: EventSystem.OnEnable
    pub(crate) fn event_system_on_enable(&mut self, c: CompId) {
        self.input.event_systems.push(c);
    }

    /// port: EventSystem.OnDisable
    pub(crate) fn event_system_on_disable(&mut self, c: CompId) {
        self.input.event_systems.retain(|&e| e != c);
    }

    /// `EventSystem.current.currentSelectedGameObject`, None without a system too.
    pub(crate) fn current_selected_game_object(&self) -> Option<NodeId> {
        self.event_system_current().and_then(|e| self.event_system(e).current_selected)
    }

    /// port: EventSystem.SetSelectedGameObject
    pub fn event_system_set_selected_game_object(&mut self, c: CompId, selected: Option<NodeId>) {
        if self.event_system(c).selection_guard {
            self.input.logged_errors += 1;
            return;
        }
        self.event_system_mut(c).selection_guard = true;
        if selected == self.event_system(c).current_selected {
            self.event_system_mut(c).selection_guard = false;
            return;
        }
        let current = self.event_system(c).current_selected;
        self.execute(current, &mut EventData::base(Some(c)), Handler::Deselect);
        self.event_system_mut(c).current_selected = selected;
        self.execute(selected, &mut EventData::base(Some(c)), Handler::Select);
        self.event_system_mut(c).selection_guard = false;
    }

    /// port: Selectable.Select
    pub fn selectable_select(&mut self, c: CompId) {
        if let Some(current) = self.event_system_current()
            && !self.event_system(current).selection_guard
        {
            self.event_system_set_selected_game_object(current, Some(c.node));
        }
    }

    /// Selectable.OnEnable's half that lists it in `s_Selectables` and takes back a selection it still holds.
    pub(crate) fn selectable_register(&mut self, c: CompId) {
        if self.current_selected_game_object() == Some(c.node) {
            self.selectable_mut(c).has_selection = true;
        }
        self.input.selectables.push(c);
    }

    /// Selectable.OnDisable's half: the last listed selectable takes the freed slot.
    pub(crate) fn selectable_unregister(&mut self, c: CompId) {
        if let Some(current_index) = self.input.selectables.iter().position(|&s| s == c) {
            self.input.selectables.swap_remove(current_index);
        }
    }

    /// port: Selectable.get_allSelectablesArray
    pub fn all_selectables(&self) -> &[CompId] {
        &self.input.selectables
    }

    pub(crate) fn select_probe_handle(&mut self, c: CompId, selected: bool) {
        let Kind::SelectProbe(probe) = &self.comp(c).kind else { return };
        let (action, target) = (if selected { probe.on_select } else { probe.on_deselect }, probe.target);
        self.events.push(ValueChanged::Selected(c.node, selected, self.current_selected_game_object()));
        match action {
            Reentry::None => {}
            Reentry::Select => {
                if let Some(target) = target {
                    self.selectable_select(target);
                }
            }
            Reentry::SetSelected => {
                if let Some(current) = self.event_system_current() {
                    self.event_system_set_selected_game_object(current, target.map(|t| t.node));
                }
            }
        }
    }
}
