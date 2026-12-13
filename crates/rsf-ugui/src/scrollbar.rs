//! Scrollbar: value, size and step count, and the handle anchors they drive. Pointer input: drag_controls.rs.

use rsf_unity::mathf;

use crate::selectable::Selectable;
use crate::slider::Direction;
use crate::tree::{CompId, Kind, NodeId, Ui, ValueChanged};
use crate::utility::{round, set_struct};

#[derive(Clone, Debug)]
pub struct Scrollbar {
    pub selectable: Selectable,
    pub handle_rect: Option<NodeId>,
    pub direction: Direction,
    /// `m_Value`, stored as given: [`Scrollbar::value`] snaps it to the steps.
    pub raw_value: f32,
    pub size: f32,
    pub number_of_steps: i32,
    pub(crate) container_rect: Option<NodeId>,
    /// `onValueChanged`'s ScrollRect listeners in the order added: (ScrollRect, its axis).
    pub(crate) listeners: Vec<(CompId, usize)>,
    pub drag: crate::drag_controls::ScrollbarDrag,
}

impl Default for Scrollbar {
    fn default() -> Self {
        Self { selectable: Selectable::default(), handle_rect: None, direction: Direction::LeftToRight, raw_value: 0.0, size: 0.2, number_of_steps: 0, container_rect: None, listeners: Vec::new(), drag: Default::default() }
    }
}

impl Scrollbar {
    /// port: Scrollbar.get_value
    pub fn value(&self) -> f32 {
        let mut num = self.raw_value;
        if self.number_of_steps > 1 {
            num = round(num * (self.number_of_steps - 1) as f32) / (self.number_of_steps - 1) as f32;
        }
        num
    }
}

impl Ui {
    pub fn scrollbar(&self, c: CompId) -> &Scrollbar {
        match &self.comp(c).kind {
            Kind::Scrollbar(scrollbar) => scrollbar,
            _ => panic!("component {c:?} is not a Scrollbar"),
        }
    }

    pub(crate) fn scrollbar_mut(&mut self, c: CompId) -> &mut Scrollbar {
        match &mut self.comp_mut(c).kind {
            Kind::Scrollbar(scrollbar) => scrollbar,
            _ => panic!("component {c:?} is not a Scrollbar"),
        }
    }

    /// port: Scrollbar.OnEnable
    pub(crate) fn scrollbar_on_enable(&mut self, c: CompId) {
        self.scrollbar_update_cached_references(c);
        let value = self.scrollbar(c).raw_value;
        self.scrollbar_set(c, value, false);
        self.scrollbar_update_visuals(c);
    }

    /// port: Scrollbar.OnRectTransformDimensionsChange
    pub(crate) fn scrollbar_on_rect_transform_dimensions_change(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            self.scrollbar_update_visuals(c);
        }
    }

    /// port: Scrollbar.UpdateCachedReferences
    fn scrollbar_update_cached_references(&mut self, c: CompId) {
        let container_rect = self.scrollbar(c).handle_rect.and_then(|handle_rect| self.nodes[handle_rect].parent);
        self.scrollbar_mut(c).container_rect = container_rect;
    }

    /// port: Scrollbar.Set
    pub(crate) fn scrollbar_set(&mut self, c: CompId, input: f32, send_callback: bool) {
        let num = self.scrollbar(c).raw_value;
        self.scrollbar_mut(c).raw_value = input;
        if num != self.scrollbar(c).value() {
            self.scrollbar_update_visuals(c);
            if send_callback {
                let value = self.scrollbar(c).value();
                self.events.push(ValueChanged::Float(c.node, value));
                for (scroll_rect, axis) in self.scrollbar(c).listeners.clone() {
                    self.scroll_on_scrollbar_value(scroll_rect, axis, value);
                }
            }
        }
    }

    /// port: Scrollbar.UpdateVisuals
    fn scrollbar_update_visuals(&mut self, c: CompId) {
        let (Some(_), Some(handle_rect)) = (self.scrollbar(c).container_rect, self.scrollbar(c).handle_rect) else { return };
        let scrollbar = self.scrollbar(c);
        let axis = scrollbar.direction.axis();
        let mut zero = [0.0f32; 2];
        let mut one = [1.0f32; 2];
        let num = mathf::clamp01(scrollbar.value()) * (1.0 - scrollbar.size);
        if scrollbar.direction.reverse_value() {
            zero[axis] = 1.0 - num - scrollbar.size;
            one[axis] = 1.0 - num;
        } else {
            zero[axis] = num;
            one[axis] = num + scrollbar.size;
        }
        self.set_anchor_min(handle_rect, zero);
        self.set_anchor_max(handle_rect, one);
    }

    /// port: Scrollbar.set_value
    pub fn scrollbar_set_value(&mut self, c: CompId, value: f32) {
        self.scrollbar_set(c, value, true);
    }

    /// port: Scrollbar.SetValueWithoutNotify
    pub fn scrollbar_set_value_without_notify(&mut self, c: CompId, input: f32) {
        self.scrollbar_set(c, input, false);
    }

    /// port: Scrollbar.set_size
    pub fn scrollbar_set_size(&mut self, c: CompId, value: f32) {
        if set_struct(&mut self.scrollbar_mut(c).size, mathf::clamp01(value)) {
            self.scrollbar_update_visuals(c);
        }
    }

    /// port: Scrollbar.set_numberOfSteps
    pub fn scrollbar_set_number_of_steps(&mut self, c: CompId, value: i32) {
        if self.scrollbar(c).number_of_steps != value {
            self.scrollbar_mut(c).number_of_steps = value;
            let value = self.scrollbar(c).raw_value;
            self.scrollbar_set(c, value, true);
            self.scrollbar_update_visuals(c);
        }
    }

    /// port: Scrollbar.set_direction
    pub fn scrollbar_set_direction(&mut self, c: CompId, value: Direction) {
        if self.scrollbar(c).direction != value {
            self.scrollbar_mut(c).direction = value;
            self.scrollbar_update_visuals(c);
        }
    }

    /// port: Scrollbar.set_handleRect
    pub fn scrollbar_set_handle_rect(&mut self, c: CompId, value: Option<NodeId>) {
        if self.scrollbar(c).handle_rect != value {
            self.scrollbar_mut(c).handle_rect = value;
            self.scrollbar_update_cached_references(c);
            self.scrollbar_update_visuals(c);
        }
    }
}
