//! Button: a click or a submit on top of Selectable.

use crate::selectable::SelectionState;
use crate::tree::{CompId, Routine, Ui, ValueChanged};

impl Ui {
    /// port: Button.Press
    fn button_press(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) && self.selectable(c).is_interactable() {
            self.events.push(ValueChanged::Click(c.node));
        }
    }

    /// port: Button.OnPointerClick
    pub fn button_on_pointer_click(&mut self, c: CompId, left: bool) {
        if left {
            self.button_press(c);
        }
    }

    /// port: Button.OnSubmit
    pub fn button_on_submit(&mut self, c: CompId) {
        self.button_press(c);
        if self.is_active_and_enabled(c) && self.selectable(c).is_interactable() {
            self.selectable_do_state_transition(c, SelectionState::Pressed, false);
            let id = self.next_routine_id();
            let (mut fade_time, mut elapsed_time) = (self.selectable(c).colors.fade_duration, 0.0);
            if self.button_finish_submit_step(c, &mut fade_time, &mut elapsed_time) {
                self.coroutines.push((c, id, Routine::FinishSubmit { fade_time, elapsed_time }));
            }
        }
    }

    /// port: Button.OnFinishSubmit — one MoveNext; false once it has run out.
    pub(crate) fn button_finish_submit_step(&mut self, c: CompId, fade_time: &mut f32, elapsed_time: &mut f32) -> bool {
        if *elapsed_time < *fade_time {
            *elapsed_time += self.unscaled_delta_time;
            return true;
        }
        self.selectable_on_set_property(c);
        false
    }
}
