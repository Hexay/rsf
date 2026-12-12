//! FlexElement's cross axis (see element.rs for the `neg` note).

use rsf_unity::mathf;

use crate::base::calculate_length_value;
use crate::style::{FlexAlign, FlexPadding};
use crate::tree::{NodeId, Tree, Vec2};

/// port: FlexElement.LayoutCrossAxis.GetCrossAxis
fn get_cross_axis(padding: FlexPadding, inner_size: f32, align: FlexAlign, is_horizontal: bool, child_width: f32, child_height: f32) -> f32 {
    match align {
        FlexAlign::Start | FlexAlign::Stretch => {
            if !is_horizontal {
                return padding.left;
            }
            -padding.top
        }
        FlexAlign::End => {
            if !is_horizontal {
                return inner_size + padding.left - child_width;
            }
            -inner_size - padding.top + child_height
        }
        FlexAlign::Center => {
            if !is_horizontal {
                return inner_size / 2.0 - child_width / 2.0 + padding.left;
            }
            -(inner_size / 2.0 - child_height / 2.0 + padding.top)
        }
    }
}

impl Tree {
    /// port: FlexElement.MeasureCrossAxis
    pub(crate) fn measure_cross_axis(&mut self, id: NodeId) {
        let el = self.element(id);
        let is_horizontal = el.is_horizontal();
        let num = if is_horizontal { el.padding.top + el.padding.bottom } else { el.padding.left + el.padding.right };
        let mut num2 = 0.0f32;
        for child in self.base(id).children.clone() {
            if self.is_dirty(child) {
                if is_horizontal { self.measure_vertical(child) } else { self.measure_horizontal(child) }
            }
            let (scale_x, scale_y) = self.get_scale(child);
            let (preferred_width, preferred_height) = self.get_preferred_size(child);
            num2 = if !is_horizontal { mathf::max(num2, preferred_width * scale_x) } else { mathf::max(num2, preferred_height * scale_y) };
        }
        let base = self.base(id);
        let reference = if base.is_absolute && !base.auto_size_y && is_horizontal {
            self.rect_size(id).y
        } else if base.is_absolute && !base.auto_size_x && !is_horizontal {
            self.rect_size(id).x
        } else {
            let item = self.item(id);
            let flex_length = if is_horizontal { item.min_height } else { item.min_width };
            let flex_length2 = if is_horizontal { item.max_height } else { item.max_width };
            let min = flex_length.pixels_or(0.0);
            let max = flex_length2.pixels_or(f32::INFINITY);
            mathf::clamp(num2 + num, min, max)
        };
        let base = self.base_mut(id);
        if is_horizontal { base.pref_height = reference } else { base.pref_width = reference }
    }

    /// port: FlexElement.LayoutCrossAxis
    pub(crate) fn layout_cross_axis(&mut self, id: NodeId, max_width: f32, max_height: f32) {
        let el = self.element(id);
        let is_horizontal2 = el.is_horizontal();
        let inner_size = if is_horizontal2 { max_height - el.padding.top - el.padding.bottom } else { max_width - el.padding.left - el.padding.right };
        for child in self.base(id).children.clone() {
            let (scale_x, scale_y) = self.get_scale(child);
            let (preferred_width, preferred_height) = self.get_preferred_size(child);
            let num = if is_horizontal2 { scale_y } else { scale_x };
            let num2 = if num > 0.0 { inner_size / num } else { 0.0 };
            let item = self.item(child);
            let value_or_default = item.align_self.get_value_or_default(el.align_items);
            let min = calculate_length_value(if is_horizontal2 { item.min_height } else { item.min_width }, num2, 0.0);
            let max = calculate_length_value(if is_horizontal2 { item.max_height } else { item.max_width }, num2, f32::INFINITY);
            let num3 = if is_horizontal2 { preferred_height } else { preferred_width };
            let num4 = mathf::clamp(if value_or_default == FlexAlign::Stretch { num2 } else { num3 }, min, max);
            let num5 = if is_horizontal2 { f32::INFINITY } else { num4 };
            let num6 = if is_horizontal2 { num4 } else { f32::INFINITY };
            if is_horizontal2 {
                self.layout_vertical(child, num5, num6);
            } else {
                self.layout_horizontal(child, num5, num6);
            }
            let num7 = get_cross_axis(el.padding, inner_size, value_or_default, is_horizontal2, num5 * scale_x, num6 * scale_y);
            let size_delta = self.nodes[child].rt.size_delta;
            self.set_size_delta(child, if is_horizontal2 { Vec2::new(size_delta.x, num4) } else { Vec2::new(num4, size_delta.y) });
            let rect_transform = &mut self.nodes[child].rt;
            let anchored_position = rect_transform.anchored_position;
            rect_transform.anchored_position = if is_horizontal2 { Vec2::new(anchored_position.x, num7) } else { Vec2::new(num7, anchored_position.y) };
        }
    }
}
