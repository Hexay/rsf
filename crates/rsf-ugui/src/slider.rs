//! Slider: the value and the fill and handle anchors it drives. Pointer input: drag_controls.rs; moves:
//! navigation.rs.

use rsf_unity::mathf;

use crate::image::ImageType;
use crate::selectable::Selectable;
use crate::tree::{CompId, Kind, NodeId, Ui, ValueChanged};
use crate::utility::{inverse_lerp, lerp, round, set_struct};

/// `Slider.Direction` and `Scrollbar.Direction`: the same four members in the same order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    LeftToRight,
    RightToLeft,
    BottomToTop,
    TopToBottom,
}

impl Direction {
    /// port: Slider.get_axis
    /// port: Scrollbar.get_axis
    pub(crate) fn axis(self) -> usize {
        usize::from(!matches!(self, Direction::LeftToRight | Direction::RightToLeft))
    }

    /// port: Slider.get_reverseValue
    /// port: Scrollbar.get_reverseValue
    pub(crate) fn reverse_value(self) -> bool {
        matches!(self, Direction::RightToLeft | Direction::TopToBottom)
    }
}

#[derive(Clone, Debug)]
pub struct Slider {
    pub selectable: Selectable,
    pub fill_rect: Option<NodeId>,
    pub handle_rect: Option<NodeId>,
    pub direction: Direction,
    pub min_value: f32,
    pub max_value: f32,
    pub whole_numbers: bool,
    /// `m_Value`: what [`Slider::value`] rounds when `whole_numbers`.
    pub raw_value: f32,
    pub(crate) fill_container_rect: Option<NodeId>,
    /// `m_FillImage`: the fill rect's Image, whatever its type is when the visuals update.
    pub(crate) fill_image: Option<CompId>,
    pub(crate) handle_container_rect: Option<NodeId>,
    /// `m_Offset`: where on the handle a press took hold.
    pub offset: [f32; 2],
}

impl Default for Slider {
    fn default() -> Self {
        Self {
            selectable: Selectable::default(),
            fill_rect: None,
            handle_rect: None,
            direction: Direction::LeftToRight,
            min_value: 0.0,
            max_value: 1.0,
            whole_numbers: false,
            raw_value: 0.0,
            fill_container_rect: None,
            fill_image: None,
            handle_container_rect: None,
            offset: [0.0; 2],
        }
    }
}

impl Slider {
    /// port: Slider.get_value
    pub fn value(&self) -> f32 {
        if !self.whole_numbers {
            return self.raw_value;
        }
        round(self.raw_value)
    }

    /// port: Slider.get_normalizedValue
    pub fn normalized_value(&self) -> f32 {
        if mathf::approximately(self.min_value, self.max_value) {
            return 0.0;
        }
        inverse_lerp(self.min_value, self.max_value, self.value())
    }

    /// port: Slider.ClampValue
    fn clamp_value(&self, input: f32) -> f32 {
        let mut num = mathf::clamp(input, self.min_value, self.max_value);
        if self.whole_numbers {
            num = round(num);
        }
        num
    }
}

impl Ui {
    pub fn slider(&self, c: CompId) -> &Slider {
        match &self.comp(c).kind {
            Kind::Slider(slider) => slider,
            _ => panic!("component {c:?} is not a Slider"),
        }
    }

    pub(crate) fn slider_mut(&mut self, c: CompId) -> &mut Slider {
        match &mut self.comp_mut(c).kind {
            Kind::Slider(slider) => slider,
            _ => panic!("component {c:?} is not a Slider"),
        }
    }

    /// port: Slider.OnEnable
    pub(crate) fn slider_on_enable(&mut self, c: CompId) {
        self.slider_update_cached_references(c);
        let value = self.slider(c).raw_value;
        self.slider_set(c, value, false);
        self.slider_update_visuals(c);
    }

    /// port: Slider.OnRectTransformDimensionsChange
    pub(crate) fn slider_on_rect_transform_dimensions_change(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            self.slider_update_visuals(c);
        }
    }

    /// port: Slider.UpdateCachedReferences
    fn slider_update_cached_references(&mut self, c: CompId) {
        let Slider { fill_rect, handle_rect, .. } = *self.slider(c);
        if let Some(fill_transform) = fill_rect.filter(|&rect| rect != c.node) {
            self.slider_mut(c).fill_image = self.components_where(fill_transform, |k| matches!(k, Kind::Graphic(g) if g.image().is_some())).first().copied();
            // A rect without a parent leaves the last container in place.
            if let Some(parent) = self.nodes[fill_transform].parent {
                self.slider_mut(c).fill_container_rect = Some(parent);
            }
        } else {
            self.slider_mut(c).fill_rect = None;
            self.slider_mut(c).fill_container_rect = None;
            self.slider_mut(c).fill_image = None;
        }
        if let Some(handle_transform) = handle_rect.filter(|&rect| rect != c.node) {
            if let Some(parent) = self.nodes[handle_transform].parent {
                self.slider_mut(c).handle_container_rect = Some(parent);
            }
        } else {
            self.slider_mut(c).handle_rect = None;
            self.slider_mut(c).handle_container_rect = None;
        }
    }

    /// port: Slider.Set
    pub(crate) fn slider_set(&mut self, c: CompId, input: f32, send_callback: bool) {
        let num = self.slider(c).clamp_value(input);
        if self.slider(c).raw_value != num {
            self.slider_mut(c).raw_value = num;
            self.slider_update_visuals(c);
            if send_callback {
                self.events.push(ValueChanged::Float(c.node, num));
            }
        }
    }

    /// port: Slider.UpdateVisuals
    fn slider_update_visuals(&mut self, c: CompId) {
        let axis = self.slider(c).direction.axis();
        let reverse_value = self.slider(c).direction.reverse_value();
        if let (Some(_), Some(fill_rect)) = (self.slider(c).fill_container_rect, self.slider(c).fill_rect) {
            let mut zero = [0.0f32; 2];
            let mut one = [1.0f32; 2];
            let filled = self.slider(c).fill_image.filter(|&i| matches!(&self.comp(i).kind, Kind::Graphic(g) if g.image().is_some_and(|image| image.image_type == ImageType::Filled)));
            if let Some(fill_image) = filled {
                let normalized_value = self.slider(c).normalized_value();
                self.image_set_fill_amount(fill_image, normalized_value);
            } else if reverse_value {
                zero[axis] = 1.0 - self.slider(c).normalized_value();
            } else {
                one[axis] = self.slider(c).normalized_value();
            }
            self.set_anchor_min(fill_rect, zero);
            self.set_anchor_max(fill_rect, one);
        }
        if let (Some(_), Some(handle_rect)) = (self.slider(c).handle_container_rect, self.slider(c).handle_rect) {
            let mut zero2 = [0.0f32; 2];
            let mut one2 = [1.0f32; 2];
            let normalized_value = self.slider(c).normalized_value();
            let num2 = if reverse_value { 1.0 - normalized_value } else { normalized_value };
            one2[axis] = num2;
            zero2[axis] = num2;
            self.set_anchor_min(handle_rect, zero2);
            self.set_anchor_max(handle_rect, one2);
        }
    }

    /// port: Slider.set_value
    pub fn slider_set_value(&mut self, c: CompId, value: f32) {
        self.slider_set(c, value, true);
    }

    /// port: Slider.SetValueWithoutNotify
    pub fn slider_set_value_without_notify(&mut self, c: CompId, input: f32) {
        self.slider_set(c, input, false);
    }

    /// port: Slider.set_normalizedValue
    pub fn slider_set_normalized_value(&mut self, c: CompId, value: f32) {
        let slider = self.slider(c);
        let value = lerp(slider.min_value, slider.max_value, value);
        self.slider_set(c, value, true);
    }

    /// port: Slider.set_minValue
    pub fn slider_set_min_value(&mut self, c: CompId, value: f32) {
        if set_struct(&mut self.slider_mut(c).min_value, value) {
            self.slider_reclamp(c);
        }
    }

    /// port: Slider.set_maxValue
    pub fn slider_set_max_value(&mut self, c: CompId, value: f32) {
        if set_struct(&mut self.slider_mut(c).max_value, value) {
            self.slider_reclamp(c);
        }
    }

    /// port: Slider.set_wholeNumbers
    pub fn slider_set_whole_numbers(&mut self, c: CompId, value: bool) {
        if self.slider(c).whole_numbers != value {
            self.slider_mut(c).whole_numbers = value;
            self.slider_reclamp(c);
        }
    }

    /// What the three range setters do after a change: `Set(m_Value); UpdateVisuals();`
    fn slider_reclamp(&mut self, c: CompId) {
        let value = self.slider(c).raw_value;
        self.slider_set(c, value, true);
        self.slider_update_visuals(c);
    }

    /// port: Slider.set_direction
    pub fn slider_set_direction(&mut self, c: CompId, value: Direction) {
        if self.slider(c).direction != value {
            self.slider_mut(c).direction = value;
            self.slider_update_visuals(c);
        }
    }

    /// port: Slider.set_fillRect
    pub fn slider_set_fill_rect(&mut self, c: CompId, value: Option<NodeId>) {
        if self.slider(c).fill_rect != value {
            self.slider_mut(c).fill_rect = value;
            self.slider_update_cached_references(c);
            self.slider_update_visuals(c);
        }
    }

    /// port: Slider.set_handleRect
    pub fn slider_set_handle_rect(&mut self, c: CompId, value: Option<NodeId>) {
        if self.slider(c).handle_rect != value {
            self.slider_mut(c).handle_rect = value;
            self.slider_update_cached_references(c);
            self.slider_update_visuals(c);
        }
    }
}
