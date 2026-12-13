//! Navigation between selectables: `Selectable.FindSelectable`'s scoring over the static list, the four
//! FindSelectableOn*, `OnMove` on Selectable / Slider / Scrollbar. Transform.rotation is the identity in the
//! native model (UI-PORT.md § Native model); the quaternion products are kept as the DLL evaluates them.

use rsf_unity::mathf;

use crate::execute_events::{EventData, EventPayload, MoveDirection};
use crate::scroll_math::Vec3;
use crate::scrollbar::Scrollbar;
use crate::slider::Slider;
use crate::tree::{CompId, Kind, NodeId, Rect, Ui, Vec2};

/// `Navigation.Mode` (flags: Horizontal 1, Vertical 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationMode {
    None = 0,
    Horizontal = 1,
    Vertical = 2,
    #[default]
    Automatic = 3,
    Explicit = 4,
}

/// `Navigation`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Navigation {
    pub mode: NavigationMode,
    pub wrap_around: bool,
    pub select_on_up: Option<CompId>,
    pub select_on_down: Option<CompId>,
    pub select_on_left: Option<CompId>,
    pub select_on_right: Option<CompId>,
}

impl Navigation {
    /// port: Navigation.Equals — wrapAround is not compared.
    pub fn equals(&self, other: &Navigation) -> bool {
        self.mode == other.mode && self.select_on_up == other.select_on_up && self.select_on_down == other.select_on_down && self.select_on_left == other.select_on_left && self.select_on_right == other.select_on_right
    }
}

/// port: Vector3.Normalize
pub(crate) fn normalized(value: Vec3) -> Vec3 {
    let num = f64::from(value[0] * value[0] + value[1] * value[1] + value[2] * value[2]).sqrt() as f32;
    if num > 1e-5 { value.map(|v| v / num) } else { [0.0; 3] }
}

/// port: Quaternion.op_Multiply — by the identity rotation, the only one the native model has.
pub(crate) fn rotate(point: Vec3) -> Vec3 {
    let (x, y, z, w) = (0.0_f32, 0.0_f32, 0.0_f32, 1.0_f32);
    let (num, num2, num3) = (x * 2.0, y * 2.0, z * 2.0);
    let (num4, num5, num6) = (x * num, y * num2, z * num3);
    let (num7, num8, num9) = (x * num2, x * num3, y * num3);
    let (num10, num11, num12) = (w * num, w * num2, w * num3);
    [
        (1.0 - (num5 + num6)) * point[0] + (num7 - num12) * point[1] + (num8 + num11) * point[2],
        (num7 + num12) * point[0] + (1.0 - (num4 + num6)) * point[1] + (num9 - num10) * point[2],
        (num8 - num11) * point[0] + (num9 + num10) * point[1] + (1.0 - (num4 + num5)) * point[2],
    ]
}

/// port: Rect.get_center
pub(crate) fn rect_center(rect: Rect) -> Vec2 {
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

/// port: Selectable.GetPointOnRectEdge
fn get_point_on_rect_edge(rect: Rect, mut dir: Vec2) -> Vec3 {
    // port: Vector2.op_Inequality (against zero)
    if !(dir[0] * dir[0] + dir[1] * dir[1] < 9.999_999_4e-11) {
        let (a, b) = (dir[0].abs(), dir[1].abs());
        let max = if a > b { a } else { b };
        dir = [dir[0] / max, dir[1] / max];
    }
    let center = rect_center(rect);
    [center[0] + rect.width * (dir[0] * 0.5), center[1] + rect.height * (dir[1] * 0.5), 0.0]
}

impl Ui {
    /// `Transform.TransformPoint`: the native model's affine map (translation and scale).
    pub(crate) fn transform_point(&self, transform: NodeId, position: Vec3) -> Vec3 {
        let m = self.local_to_world_matrix(transform);
        [m[0] * position[0] + m[12], m[5] * position[1] + m[13], position[2]]
    }

    /// port: Selectable.set_navigation
    pub fn selectable_set_navigation(&mut self, c: CompId, value: Navigation) {
        if !self.selectable(c).navigation.equals(&value) {
            self.selectable_mut(c).navigation = value;
            self.selectable_on_set_property(c);
        }
    }

    /// port: Selectable.FindSelectable
    pub fn selectable_find_selectable(&self, c: CompId, dir: Vec3) -> Option<CompId> {
        let dir = normalized(dir);
        let vector = rotate(dir);
        let vector2 = self.transform_point(c.node, get_point_on_rect_edge(self.rect(c.node), [vector[0], vector[1]]));
        let mut num = f32::NEG_INFINITY;
        let mut num2 = f32::NEG_INFINITY;
        let navigation = self.selectable(c).navigation;
        let flag = navigation.wrap_around && matches!(navigation.mode, NavigationMode::Vertical | NavigationMode::Horizontal);
        let mut selectable = None;
        let mut result = None;
        for &selectable2 in &self.input.selectables {
            if selectable2 == c || !self.selectable(selectable2).is_interactable() || self.selectable(selectable2).navigation.mode == NavigationMode::None {
                continue;
            }
            let center = rect_center(self.rect(selectable2.node));
            let position = self.transform_point(selectable2.node, [center[0], center[1], 0.0]);
            let rhs = [position[0] - vector2[0], position[1] - vector2[1], position[2] - vector2[2]];
            let num4 = dir[0] * rhs[0] + dir[1] * rhs[1] + dir[2] * rhs[2];
            let sqr_magnitude = rhs[0] * rhs[0] + rhs[1] * rhs[1] + rhs[2] * rhs[2];
            if flag && num4 < 0.0 {
                let num3 = -num4 * sqr_magnitude;
                if num3 > num2 {
                    num2 = num3;
                    result = Some(selectable2);
                }
            } else if !(num4 <= 0.0) {
                let num3 = num4 / sqr_magnitude;
                if num3 > num {
                    num = num3;
                    selectable = Some(selectable2);
                }
            }
        }
        if flag && selectable.is_none() {
            return result;
        }
        selectable
    }

    /// port: Selectable.FindSelectableOnLeft
    /// port: Selectable.FindSelectableOnRight
    /// port: Selectable.FindSelectableOnUp
    /// port: Selectable.FindSelectableOnDown
    /// port: Slider.FindSelectableOnLeft
    /// port: Slider.FindSelectableOnRight
    /// port: Slider.FindSelectableOnUp
    /// port: Slider.FindSelectableOnDown
    /// port: Scrollbar.FindSelectableOnLeft
    /// port: Scrollbar.FindSelectableOnRight
    /// port: Scrollbar.FindSelectableOnUp
    /// port: Scrollbar.FindSelectableOnDown
    pub fn selectable_find_selectable_on(&self, c: CompId, side: MoveDirection) -> Option<CompId> {
        let navigation = self.selectable(c).navigation;
        let (explicit, flags, direction, side_axis) = match side {
            MoveDirection::Left => (navigation.select_on_left, NavigationMode::Horizontal, [-1.0, 0.0, 0.0], 0),
            MoveDirection::Right => (navigation.select_on_right, NavigationMode::Horizontal, [1.0, 0.0, 0.0], 0),
            MoveDirection::Up => (navigation.select_on_up, NavigationMode::Vertical, [0.0, 1.0, 0.0], 1),
            MoveDirection::Down => (navigation.select_on_down, NavigationMode::Vertical, [0.0, -1.0, 0.0], 1),
            MoveDirection::None => return None,
        };
        let axis = match &self.comp(c).kind {
            Kind::Slider(Slider { direction, .. }) | Kind::Scrollbar(Scrollbar { direction, .. }) => Some(direction.axis()),
            _ => None,
        };
        if navigation.mode == NavigationMode::Automatic && axis == Some(side_axis) {
            return None;
        }
        if navigation.mode == NavigationMode::Explicit {
            return explicit;
        }
        if navigation.mode as u8 & flags as u8 != 0 {
            return self.selectable_find_selectable(c, rotate(direction));
        }
        None
    }

    /// port: Selectable.Navigate
    fn selectable_navigate(&mut self, event_data: &EventData, sel: Option<CompId>) {
        if let Some(sel) = sel.filter(|&sel| self.is_active_and_enabled(sel)) {
            // port: BaseEventData.set_selectedObject
            match event_data.event_system {
                Some(event_system) => self.event_system_set_selected_game_object(event_system, Some(sel.node)),
                None => self.logged_exceptions += 1,
            }
        }
    }

    /// port: Selectable.OnMove
    pub fn selectable_on_move(&mut self, c: CompId, event_data: &EventData) {
        let EventPayload::Axis(axis) = event_data.payload else { return };
        if axis.move_dir != MoveDirection::None {
            let sel = self.selectable_find_selectable_on(c, axis.move_dir);
            self.selectable_navigate(event_data, sel);
        }
    }

    /// port: Slider.OnMove
    /// port: Scrollbar.OnMove
    fn value_control_on_move(&mut self, c: CompId, event_data: &EventData) {
        let EventPayload::Axis(axis) = event_data.payload else { return };
        if !self.is_active_and_enabled(c) || !self.selectable(c).is_interactable() {
            return self.selectable_on_move(c, event_data);
        }
        // Whether the direction raises the value where the control is not reversed.
        let (move_axis, up) = match axis.move_dir {
            MoveDirection::Left => (0, false),
            MoveDirection::Right => (0, true),
            MoveDirection::Up => (1, true),
            MoveDirection::Down => (1, false),
            MoveDirection::None => return,
        };
        let (direction, value, step_size) = match &self.comp(c).kind {
            Kind::Slider(s) => (s.direction, s.value(), s.step_size()),
            Kind::Scrollbar(s) => (s.direction, s.value(), s.step_size()),
            _ => return,
        };
        if direction.axis() == move_axis && self.selectable_find_selectable_on(c, axis.move_dir).is_none() {
            let input = if direction.reverse_value() != up { value + step_size } else { value - step_size };
            match self.comp(c).kind {
                Kind::Slider(_) => self.slider_set(c, input, true),
                _ => self.scrollbar_set(c, mathf::clamp01(input), true),
            }
        } else {
            self.selectable_on_move(c, event_data);
        }
    }

    /// `IMoveHandler.OnMove` on whichever Selectable subclass the component is.
    pub(crate) fn dispatch_move(&mut self, c: CompId, event_data: &EventData) {
        match self.comp(c).kind {
            Kind::Slider(_) | Kind::Scrollbar(_) => self.value_control_on_move(c, event_data),
            _ => self.selectable_on_move(c, event_data),
        }
    }
}

impl Slider {
    /// port: Slider.get_stepSize
    fn step_size(&self) -> f32 {
        if !self.whole_numbers {
            return (self.max_value - self.min_value) * 0.1;
        }
        1.0
    }
}

impl Scrollbar {
    /// port: Scrollbar.get_stepSize
    fn step_size(&self) -> f32 {
        if self.number_of_steps <= 1 {
            return 0.1;
        }
        1.0 / (self.number_of_steps - 1) as f32
    }
}
