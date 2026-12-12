//! FlexElement: a single-line flex container; the main axis (grow/shrink) is here, the cross axis in cross.rs.
//! The decompile prints IL `neg` as `0f - x`; that is `-x` here (they differ on a zero's sign).

use rsf_unity::mathf;

use crate::base::calculate_length_value;
use crate::style::{FlexAlign, FlexDirection, FlexJustify, FlexPadding};
use crate::tree::{Kind, NodeId, Tree, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlexElement {
    pub flex_direction: FlexDirection,
    pub justify_content: FlexJustify,
    pub align_items: FlexAlign,
    pub padding: FlexPadding,
    pub gap: f32,
}

impl Default for FlexElement {
    fn default() -> Self {
        Self { flex_direction: FlexDirection::Row, justify_content: FlexJustify::Start, align_items: FlexAlign::Stretch, padding: FlexPadding::default(), gap: 0.0 }
    }
}

#[derive(Clone, Copy)]
struct ChildSizingParameters {
    size: f32,
    min_size: f32,
    max_size: f32,
    is_flexible: bool,
    scale: f32,
    grow: i32,
    shrink: i32,
}

impl FlexElement {
    /// port: FlexElement.IsHorizontal
    pub(crate) fn is_horizontal(&self) -> bool {
        if self.flex_direction != FlexDirection::Row {
            return self.flex_direction == FlexDirection::RowReverse;
        }
        true
    }

    /// port: FlexElement.IsReversed
    pub(crate) fn is_reversed(&self) -> bool {
        if self.flex_direction != FlexDirection::RowReverse {
            return self.flex_direction == FlexDirection::ColumnReverse;
        }
        true
    }
}

/// port: FlexElement.LayoutMainAxis.TakeGrowth
fn take_growth(value: &mut f32, max_value: f32, scale: f32, grow: i32, grow_sum: &mut i32, growth_allowance: &mut f32) -> bool {
    let max = grow as f32 / *grow_sum as f32 * *growth_allowance;
    let num14 = mathf::clamp(max_value - *value, 0.0, max);
    *value += if scale > 0.0 { num14 / scale } else { 0.0 };
    *growth_allowance -= num14;
    *grow_sum -= grow;
    num14 <= mathf::EPSILON
}

/// port: FlexElement.LayoutMainAxis.TakeShrink
fn take_shrink(value: &mut f32, min_value: f32, scale: f32, shrink: i32, shrink_sum: &mut i32, shrink_allowance: &mut f32) -> bool {
    let max2 = shrink as f32 / *shrink_sum as f32 * *shrink_allowance;
    let num15 = mathf::clamp(*value - min_value, 0.0, max2);
    *value -= if scale > 0.0 { num15 / scale } else { 0.0 };
    *shrink_allowance -= num15;
    *shrink_sum -= shrink;
    num15 <= mathf::EPSILON
}

/// port: FlexElement.LayoutMainAxis.GetMainAxisStart
/// Everything one grow/shrink pass reads and writes: a pass that leaves it unchanged repeats forever.
fn pass_state(child_sizes: &[ChildSizingParameters], growth_allowance: f32, shrink_allowance: f32, still_sizing: i32) -> impl Iterator<Item = u32> + '_ {
    [growth_allowance.to_bits(), shrink_allowance.to_bits(), still_sizing as u32].into_iter().chain(child_sizes.iter().map(|c| c.size.to_bits()))
}

fn get_main_axis_start(el: &FlexElement, is_horizontal: bool, is_reversed: bool, inner_size: f32, actual_main_size: f32, extra_offset: f32) -> f32 {
    let padding = el.padding;
    match el.justify_content {
        FlexJustify::Start | FlexJustify::SpaceBetween | FlexJustify::SpaceAround | FlexJustify::SpaceEvenly => {
            if !is_horizontal {
                return -if is_reversed { inner_size - actual_main_size + padding.top + extra_offset } else { padding.top + extra_offset };
            }
            if !is_reversed {
                return padding.left + extra_offset;
            }
            inner_size - actual_main_size + padding.left + extra_offset
        }
        FlexJustify::End => {
            if !is_horizontal {
                return -if is_reversed { padding.top } else { inner_size - actual_main_size + padding.top };
            }
            if !is_reversed {
                return inner_size - actual_main_size + padding.left;
            }
            padding.left
        }
        FlexJustify::Center => {
            if !is_horizontal {
                return -((inner_size - actual_main_size) / 2.0) - padding.top;
            }
            (inner_size - actual_main_size) / 2.0 + padding.left
        }
    }
}

impl Tree {
    pub(crate) fn element(&self, id: NodeId) -> FlexElement {
        match &self.flex(id).kind {
            Kind::Element(_, el) => *el,
            _ => panic!("node {id} is not a FlexElement"),
        }
    }

    /// port: FlexElement.MeasureHorizontalImpl
    pub(crate) fn element_measure_horizontal_impl(&mut self, id: NodeId) {
        if self.element(id).is_horizontal() { self.measure_main_axis(id) } else { self.measure_cross_axis(id) }
    }

    /// port: FlexElement.LayoutHorizontalImpl
    pub(crate) fn element_layout_horizontal_impl(&mut self, id: NodeId, max_width: f32, max_height: f32) {
        if self.element(id).is_horizontal() { self.layout_main_axis(id, max_width, max_height) } else { self.layout_cross_axis(id, max_width, max_height) }
    }

    /// port: FlexElement.MeasureVerticalImpl
    pub(crate) fn element_measure_vertical_impl(&mut self, id: NodeId) {
        if self.element(id).is_horizontal() { self.measure_cross_axis(id) } else { self.measure_main_axis(id) }
    }

    /// port: FlexElement.LayoutVerticalImpl
    pub(crate) fn element_layout_vertical_impl(&mut self, id: NodeId, max_width: f32, max_height: f32) {
        if self.element(id).is_horizontal() { self.layout_cross_axis(id, max_width, max_height) } else { self.layout_main_axis(id, max_width, max_height) }
    }

    /// port: FlexElement.MeasureMainAxis
    fn measure_main_axis(&mut self, id: NodeId) {
        let el = self.element(id);
        let is_horizontal = el.is_horizontal();
        let num = if is_horizontal { el.padding.left + el.padding.right } else { el.padding.top + el.padding.bottom };
        let mut num2 = 0.0f32;
        let mut flag = true;
        for child in self.base(id).children.clone() {
            if self.is_dirty(child) {
                if is_horizontal { self.measure_horizontal(child) } else { self.measure_vertical(child) }
            }
            let (scale_x, scale_y) = self.get_scale(child);
            let (preferred_width, preferred_height) = self.get_preferred_size(child);
            let num3 = if flag { 0.0 } else { el.gap };
            num2 = if !is_horizontal { num2 + (preferred_height * scale_y + num3) } else { num2 + (preferred_width * scale_x + num3) };
            flag = false;
        }
        let item = self.item(id);
        let flex_length = if is_horizontal { item.min_width } else { item.min_height };
        let flex_length2 = if is_horizontal { item.max_width } else { item.max_height };
        let b = item.basis.pixels_or(0.0);
        let a = flex_length.pixels_or(0.0);
        let max = flex_length2.pixels_or(f32::INFINITY);
        let mut reference = mathf::clamp(num2 + num, mathf::max(a, b), max);
        let base = self.base(id);
        if base.is_absolute {
            let rect = self.rect_size(id);
            if is_horizontal && !base.auto_size_x {
                reference = rect.x;
            } else if !is_horizontal && !base.auto_size_y {
                reference = rect.y;
            }
        }
        let base = self.base_mut(id);
        if is_horizontal { base.pref_width = reference } else { base.pref_height = reference }
    }

    /// port: FlexElement.LayoutMainAxis
    fn layout_main_axis(&mut self, id: NodeId, max_width: f32, max_height: f32) {
        let el = self.element(id);
        let is_horizontal2 = el.is_horizontal();
        let is_reversed2 = el.is_reversed();
        let inner_size = if is_horizontal2 { max_width - el.padding.left - el.padding.right } else { max_height - el.padding.top - el.padding.bottom };
        let children = self.base(id).children.clone();
        let num = mathf::max_int(children.len() as i32 - 1, 0);
        let fill_value = inner_size - el.gap * num as f32;
        let mut sizing_children: Vec<bool> = Vec::with_capacity(children.len());
        let mut child_sizes: Vec<ChildSizingParameters> = Vec::with_capacity(children.len());
        let mut num2 = 0;
        let mut num3 = 0;
        let mut num4 = 0.0f32;
        let mut num5 = 0;
        let mut flag = true;
        for &flex_node in &children {
            let item = self.item(flex_node);
            let num6 = calculate_length_value(if is_horizontal2 { item.min_width } else { item.min_height }, fill_value, 0.0);
            let num7 = calculate_length_value(if is_horizontal2 { item.max_width } else { item.max_height }, fill_value, f32::INFINITY);
            let flag2 = num6 < num7;
            let (preferred_width, preferred_height) = self.get_preferred_size(flex_node);
            let default_value = if is_horizontal2 { preferred_width } else { preferred_height };
            let (scale_x, scale_y) = self.get_scale(flex_node);
            let num8 = if is_horizontal2 { scale_x } else { scale_y };
            let grow2 = item.grow;
            let shrink2 = item.shrink;
            num2 += grow2;
            num3 += shrink2;
            let num9 = mathf::clamp(calculate_length_value(item.basis, fill_value, default_value), num6, num7);
            child_sizes.push(ChildSizingParameters { size: num9, min_size: num6, max_size: num7, is_flexible: flag2, scale: num8, grow: grow2, shrink: shrink2 });
            sizing_children.push(flag2);
            if flag2 {
                num5 += 1;
            }
            num4 += num9 * num8;
            if flag {
                flag = false;
            } else {
                num4 += el.gap;
            }
        }
        let mut growth_allowance = mathf::max(inner_size - num4, 0.0);
        let mut shrink_allowance = mathf::max(num4 - inner_size, 0.0);
        // Vanilla never leaves this loop when a scaled child's step is absorbed by rounding; only the client's cap does (see docs/client/UI-PORT.md § Flexbox guard).
        let mut passes = 0u32;
        let mut before: Vec<u32> = Vec::new();
        while num5 > 0 {
            if self.main_axis_pass_cap.is_some_and(|cap| passes >= cap) || pass_state(&child_sizes, growth_allowance, shrink_allowance, num5).eq(before.iter().copied()) {
                self.guard_trips += 1;
                break;
            }
            if self.main_axis_pass_cap.is_some() {
                before.clear();
                before.extend(pass_state(&child_sizes, growth_allowance, shrink_allowance, num5));
            }
            passes += 1;
            self.max_main_axis_passes = self.max_main_axis_passes.max(passes);
            let mut grow_sum = num2;
            let mut shrink_sum = num3;
            for j in 0..sizing_children.len() {
                if !sizing_children[j] {
                    continue;
                }
                let reference2 = &mut child_sizes[j];
                let mut flag3 = true;
                if growth_allowance > 0.0 && reference2.grow > 0 && reference2.is_flexible {
                    flag3 = take_growth(&mut reference2.size, reference2.max_size, reference2.scale, reference2.grow, &mut grow_sum, &mut growth_allowance);
                } else if shrink_allowance > 0.0 && reference2.shrink > 0 && reference2.is_flexible {
                    flag3 = take_shrink(&mut reference2.size, reference2.min_size, reference2.scale, reference2.shrink, &mut shrink_sum, &mut shrink_allowance);
                }
                if flag3 {
                    sizing_children[j] = false;
                    num5 -= 1;
                }
            }
        }
        let mut actual_main_size = el.gap * num as f32;
        for sizes in &child_sizes {
            actual_main_size += sizes.size * sizes.scale;
        }
        actual_main_size = mathf::min(actual_main_size, inner_size);
        let mut num10 = 0.0f32;
        let mut extra_offset = 0.0f32;
        if el.justify_content == FlexJustify::SpaceBetween && num > 0 {
            num10 = (inner_size - actual_main_size) / num as f32;
            actual_main_size = inner_size;
        } else if el.justify_content == FlexJustify::SpaceAround {
            num10 = (inner_size - actual_main_size) / (num + 1) as f32;
            extra_offset = num10 / 2.0;
            actual_main_size = inner_size;
        } else if el.justify_content == FlexJustify::SpaceEvenly {
            extra_offset = (inner_size - actual_main_size) / (num + 2) as f32;
            num10 = extra_offset;
            actual_main_size = inner_size;
        }
        let num11 = el.gap + num10;
        let mut num12 = get_main_axis_start(&el, is_horizontal2, is_reversed2, inner_size, actual_main_size, extra_offset);
        for (l, &flex_node2) in children.iter().enumerate() {
            let reference3 = child_sizes[l];
            if is_horizontal2 {
                self.layout_horizontal(flex_node2, reference3.size, f32::INFINITY);
            } else {
                self.layout_vertical(flex_node2, f32::INFINITY, reference3.size);
            }
            let size_delta = self.nodes[flex_node2].rt.size_delta;
            self.set_size_delta(flex_node2, if is_horizontal2 { Vec2::new(reference3.size, size_delta.y) } else { Vec2::new(size_delta.x, reference3.size) });
            let rect_transform = &mut self.nodes[flex_node2].rt;
            let anchored_position = rect_transform.anchored_position;
            rect_transform.anchored_position = if is_horizontal2 { Vec2::new(num12, anchored_position.y) } else { Vec2::new(anchored_position.x, num12) };
            let num13 = reference3.size * reference3.scale;
            num12 += if is_horizontal2 { num13 + num11 } else { -num13 - num11 };
        }
    }
}
