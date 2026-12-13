//! Selectable's state machine (pointer, selection, CanvasGroup interactability) and the colour-tint
//! transition; Button on top of it. SpriteSwap and Animation transitions change nothing modelled here.
//! Navigation: navigation.rs; the EventSystem's side of selection: event_system.rs.

use crate::color_block::ColorBlock;
use crate::graphic::Color;
use crate::scrollbar::Scrollbar;
use crate::slider::Slider;
use crate::toggle::Toggle;
use crate::tree::{CompId, Kind, Ui};

/// `Selectable.Transition`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transition {
    None,
    #[default]
    ColorTint,
    SpriteSwap,
    Animation,
}

/// `Selectable.SelectionState`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionState {
    Normal,
    Highlighted,
    Pressed,
    Selected,
    Disabled,
}

#[derive(Clone, Debug)]
pub struct Selectable {
    pub interactable: bool,
    pub transition: Transition,
    pub colors: ColorBlock,
    pub target_graphic: Option<CompId>,
    pub navigation: crate::navigation::Navigation,
    /// A `Button`: clicks and submits raise `ValueChanged::Click`.
    pub button: bool,
    pub(crate) is_pointer_inside: bool,
    pub(crate) is_pointer_down: bool,
    pub(crate) has_selection: bool,
    pub(crate) groups_allow_interaction: bool,
    pub(crate) enable_called: bool,
}

impl Default for Selectable {
    fn default() -> Self {
        Self {
            interactable: true,
            transition: Transition::default(),
            colors: ColorBlock::default(),
            target_graphic: None,
            navigation: Default::default(),
            button: false,
            is_pointer_inside: false,
            is_pointer_down: false,
            has_selection: false,
            groups_allow_interaction: true,
            enable_called: false,
        }
    }
}

impl Selectable {
    /// port: Selectable.IsInteractable
    pub fn is_interactable(&self) -> bool {
        self.groups_allow_interaction && self.interactable
    }

    /// port: Selectable.get_currentSelectionState
    pub fn current_selection_state(&self) -> SelectionState {
        if !self.is_interactable() {
            SelectionState::Disabled
        } else if self.is_pointer_down {
            SelectionState::Pressed
        } else if self.has_selection {
            SelectionState::Selected
        } else if self.is_pointer_inside {
            SelectionState::Highlighted
        } else {
            SelectionState::Normal
        }
    }

    /// isPointerInside, isPointerDown, hasSelection, m_GroupsAllowInteraction.
    pub fn flags(&self) -> [bool; 4] {
        [self.is_pointer_inside, self.is_pointer_down, self.has_selection, self.groups_allow_interaction]
    }
}

impl Kind {
    /// Selectable, Button, or a control deriving from Selectable.
    pub fn is_selectable(&self) -> bool {
        matches!(self, Kind::Selectable(_) | Kind::Toggle(_) | Kind::Slider(_) | Kind::Scrollbar(_))
    }
}

impl Ui {
    pub fn selectable(&self, c: CompId) -> &Selectable {
        match &self.comp(c).kind {
            Kind::Selectable(s) | Kind::Toggle(Toggle { selectable: s, .. }) | Kind::Slider(Slider { selectable: s, .. }) | Kind::Scrollbar(Scrollbar { selectable: s, .. }) => s,
            _ => panic!("not a Selectable"),
        }
    }

    pub fn selectable_mut(&mut self, c: CompId) -> &mut Selectable {
        match &mut self.comp_mut(c).kind {
            Kind::Selectable(s) | Kind::Toggle(Toggle { selectable: s, .. }) | Kind::Slider(Slider { selectable: s, .. }) | Kind::Scrollbar(Scrollbar { selectable: s, .. }) => s,
            _ => panic!("not a Selectable"),
        }
    }

    /// port: Selectable.Awake
    pub(crate) fn selectable_awake(&mut self, c: CompId) {
        if self.selectable(c).target_graphic.is_none() {
            self.selectable_mut(c).target_graphic = self.components_where(c.node, |k| matches!(k, Kind::Graphic(_))).first().copied();
        }
    }

    /// port: Selectable.ParentGroupAllowsInteraction
    fn selectable_parent_group_allows_interaction(&self, c: CompId) -> bool {
        let mut parent = Some(c.node);
        while let Some(node) = parent {
            for component in &self.nodes[node].components {
                if let Kind::CanvasGroup(group) = &component.kind {
                    if component.enabled && !group.interactable {
                        return false;
                    }
                    if group.ignore_parent_groups {
                        return true;
                    }
                }
            }
            parent = self.nodes[node].parent;
        }
        true
    }

    /// port: Selectable.OnCanvasGroupChanged
    /// port: Selectable.OnTransformParentChanged
    pub(crate) fn selectable_on_canvas_group_changed(&mut self, c: CompId) {
        let flag = self.selectable_parent_group_allows_interaction(c);
        if flag != self.selectable(c).groups_allow_interaction {
            self.selectable_mut(c).groups_allow_interaction = flag;
            self.selectable_on_set_property(c);
        }
    }

    /// port: Selectable.OnEnable
    pub(crate) fn selectable_on_enable(&mut self, c: CompId) {
        if self.selectable(c).enable_called {
            return;
        }
        self.selectable_register(c);
        self.selectable_mut(c).is_pointer_down = false;
        let allows = self.selectable_parent_group_allows_interaction(c);
        self.selectable_mut(c).groups_allow_interaction = allows;
        let state = self.selectable(c).current_selection_state();
        self.selectable_do_state_transition(c, state, true);
        self.selectable_mut(c).enable_called = true;
    }

    /// port: Selectable.OnDisable
    pub(crate) fn selectable_on_disable(&mut self, c: CompId) {
        if !self.selectable(c).enable_called {
            return;
        }
        self.selectable_unregister(c);
        self.selectable_instant_clear_state(c);
        self.selectable_mut(c).enable_called = false;
    }

    /// port: Selectable.OnSetProperty
    pub(crate) fn selectable_on_set_property(&mut self, c: CompId) {
        let state = self.selectable(c).current_selection_state();
        self.selectable_do_state_transition(c, state, false);
    }

    /// port: Selectable.InstantClearState
    fn selectable_instant_clear_state(&mut self, c: CompId) {
        let s = self.selectable_mut(c);
        s.is_pointer_inside = false;
        s.is_pointer_down = false;
        s.has_selection = false;
        if s.transition == Transition::ColorTint {
            self.selectable_start_color_tween(c, [1.0; 4], true);
        }
    }

    /// port: Selectable.DoStateTransition
    pub(crate) fn selectable_do_state_transition(&mut self, c: CompId, state: SelectionState, instant: bool) {
        if !self.active_in_hierarchy(c.node) {
            return;
        }
        let s = self.selectable(c);
        let color = match state {
            SelectionState::Normal => s.colors.normal_color,
            SelectionState::Highlighted => s.colors.highlighted_color,
            SelectionState::Pressed => s.colors.pressed_color,
            SelectionState::Selected => s.colors.selected_color,
            SelectionState::Disabled => s.colors.disabled_color,
        };
        if s.transition == Transition::ColorTint {
            let multiplier = s.colors.color_multiplier;
            self.selectable_start_color_tween(c, color.map(|v| v * multiplier), instant);
        }
    }

    /// port: Selectable.StartColorTween
    fn selectable_start_color_tween(&mut self, c: CompId, target_color: Color, instant: bool) {
        let s = self.selectable(c);
        if let Some(graphic) = s.target_graphic {
            let duration = if instant { 0.0 } else { s.colors.fade_duration };
            self.graphic_cross_fade_color(graphic, target_color, duration, true, true);
        }
    }

    /// port: Selectable.EvaluateAndTransitionToSelectionState
    fn selectable_evaluate_and_transition(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) && self.selectable(c).is_interactable() {
            self.selectable_on_set_property(c);
        }
    }

    /// port: Selectable.OnPointerDown — `left`: the event's button is the left one.
    pub fn selectable_on_pointer_down(&mut self, c: CompId, left: bool) {
        if left {
            if self.selectable(c).is_interactable()
                && self.selectable(c).navigation.mode != crate::navigation::NavigationMode::None
                && let Some(current) = self.event_system_current()
            {
                self.event_system_set_selected_game_object(current, Some(c.node));
            }
            self.selectable_mut(c).is_pointer_down = true;
            self.selectable_evaluate_and_transition(c);
        }
    }

    /// port: Selectable.OnPointerUp
    pub fn selectable_on_pointer_up(&mut self, c: CompId, left: bool) {
        if left {
            self.selectable_mut(c).is_pointer_down = false;
            self.selectable_evaluate_and_transition(c);
        }
    }

    /// port: Selectable.OnPointerEnter
    /// port: Selectable.OnPointerExit
    pub fn selectable_on_pointer_inside(&mut self, c: CompId, inside: bool) {
        self.selectable_mut(c).is_pointer_inside = inside;
        self.selectable_evaluate_and_transition(c);
    }

    /// port: Selectable.OnSelect
    /// port: Selectable.OnDeselect
    pub fn selectable_on_selection(&mut self, c: CompId, selected: bool) {
        self.selectable_mut(c).has_selection = selected;
        self.selectable_evaluate_and_transition(c);
    }

    /// port: Selectable.set_interactable
    pub fn selectable_set_interactable(&mut self, c: CompId, value: bool) {
        if self.selectable(c).interactable != value {
            self.selectable_mut(c).interactable = value;
            if !value && self.current_selected_game_object() == Some(c.node) {
                let current = self.event_system_current().expect("a selection has its system");
                self.event_system_set_selected_game_object(current, None);
            }
            self.selectable_on_set_property(c);
        }
    }

    /// port: Selectable.set_transition
    pub fn selectable_set_transition(&mut self, c: CompId, value: Transition) {
        if self.selectable(c).transition != value {
            self.selectable_mut(c).transition = value;
            self.selectable_on_set_property(c);
        }
    }

    /// port: Selectable.set_colors
    pub fn selectable_set_colors(&mut self, c: CompId, value: ColorBlock) {
        if !self.selectable(c).colors.equals(&value) {
            self.selectable_mut(c).colors = value;
            self.selectable_on_set_property(c);
        }
    }

    /// port: Selectable.set_targetGraphic
    pub fn selectable_set_target_graphic(&mut self, c: CompId, value: Option<CompId>) {
        if self.selectable(c).target_graphic != value {
            self.selectable_mut(c).target_graphic = value;
            self.selectable_on_set_property(c);
        }
    }
}
