//! HorizontalOrVerticalLayoutGroup (HorizontalLayoutGroup and VerticalLayoutGroup differ by `is_vertical` alone).

use rsf_unity::mathf;

use crate::group::GroupKind;
use crate::tree::{CompId, NodeId, Ui};
use crate::utility::lerp;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HorizontalOrVerticalLayoutGroup {
    /// VerticalLayoutGroup when set.
    pub is_vertical: bool,
    pub spacing: f32,
    pub child_force_expand_width: bool,
    pub child_force_expand_height: bool,
    pub child_control_width: bool,
    pub child_control_height: bool,
    pub child_scale_width: bool,
    pub child_scale_height: bool,
    pub reverse_arrangement: bool,
}

impl HorizontalOrVerticalLayoutGroup {
    pub fn new(is_vertical: bool) -> Self {
        Self {
            is_vertical,
            spacing: 0.0,
            child_force_expand_width: true,
            child_force_expand_height: true,
            child_control_width: true,
            child_control_height: true,
            child_scale_width: false,
            child_scale_height: false,
            reverse_arrangement: false,
        }
    }
}

impl Ui {
    fn hv(&self, c: CompId) -> HorizontalOrVerticalLayoutGroup {
        match self.group(c).kind {
            GroupKind::HorizontalOrVertical(hv) => hv,
            GroupKind::Grid(_) => panic!("component {c:?} is not a HorizontalOrVerticalLayoutGroup"),
        }
    }

    /// port: HorizontalOrVerticalLayoutGroup.CalcAlongAxis
    pub(crate) fn calc_along_axis(&mut self, c: CompId, axis: usize, is_vertical: bool) {
        let hv = self.hv(c);
        let padding = self.group(c).padding;
        let num = (if axis == 0 { padding.horizontal() } else { padding.vertical() }) as f32;
        let control_size = if axis == 0 { hv.child_control_width } else { hv.child_control_height };
        let flag = if axis == 0 { hv.child_scale_width } else { hv.child_scale_height };
        let child_force_expand = if axis == 0 { hv.child_force_expand_width } else { hv.child_force_expand_height };
        let mut num2 = num;
        let mut num3 = num;
        let mut num4 = 0.0f32;
        let flag2 = is_vertical ^ (axis == 1);
        let rect_children = self.group(c).rect_children.clone();
        for &rect_transform in &rect_children {
            let (mut min, mut preferred, mut flexible) = self.get_child_sizes(rect_transform, axis, control_size, child_force_expand);
            if flag {
                let num5 = self.nodes[rect_transform].rt.local_scale[axis];
                min *= num5;
                preferred *= num5;
                flexible *= num5;
            }
            if flag2 {
                num2 = mathf::max(min + num, num2);
                num3 = mathf::max(preferred + num, num3);
                num4 = mathf::max(flexible, num4);
            } else {
                num2 += min + hv.spacing;
                num3 += preferred + hv.spacing;
                num4 += flexible;
            }
        }
        if !flag2 && !rect_children.is_empty() {
            num2 -= hv.spacing;
            num3 -= hv.spacing;
        }
        num3 = mathf::max(num2, num3);
        self.group_mut(c).set_layout_input_for_axis(num2, num3, num4, axis);
    }

    /// port: HorizontalOrVerticalLayoutGroup.SetChildrenAlongAxis
    pub(crate) fn set_children_along_axis(&mut self, c: CompId, axis: usize, is_vertical: bool) {
        let hv = self.hv(c);
        let padding = self.group(c).padding;
        let num = self.rect(c.node).size()[axis];
        let flag = if axis == 0 { hv.child_control_width } else { hv.child_control_height };
        let flag2 = if axis == 0 { hv.child_scale_width } else { hv.child_scale_height };
        let child_force_expand = if axis == 0 { hv.child_force_expand_width } else { hv.child_force_expand_height };
        let alignment_on_axis = self.group(c).get_alignment_on_axis(axis);
        let rect_children = self.group(c).rect_children.clone();
        let order: Vec<NodeId> = if hv.reverse_arrangement { rect_children.iter().rev().copied().collect() } else { rect_children };
        if is_vertical ^ (axis == 1) {
            let value = num - (if axis == 0 { padding.horizontal() } else { padding.vertical() }) as f32;
            for rect_transform in order {
                let (min, preferred, flexible) = self.get_child_sizes(rect_transform, axis, flag, child_force_expand);
                let num6 = if flag2 { self.nodes[rect_transform].rt.local_scale[axis] } else { 1.0 };
                let num7 = mathf::clamp(value, min, if flexible > 0.0 { num } else { preferred });
                let start_offset = self.get_start_offset(c, axis, num7 * num6);
                if flag {
                    self.set_child_along_axis_with_scale_and_size(rect_transform, axis, start_offset, num7, num6);
                    continue;
                }
                let num8 = (num7 - self.nodes[rect_transform].rt.size_delta[axis]) * alignment_on_axis;
                self.set_child_along_axis_with_scale(rect_transform, axis, start_offset + num8, num6);
            }
            return;
        }
        let total_min = self.group(c).total_min_size[axis];
        let total_preferred = self.group(c).total_preferred_size[axis];
        let total_flexible = self.group(c).total_flexible_size[axis];
        let mut num9 = (if axis == 0 { padding.left } else { padding.top }) as f32;
        let mut num10 = 0.0f32;
        let num11 = num - total_preferred;
        if num11 > 0.0 {
            if total_flexible == 0.0 {
                num9 = self.get_start_offset(c, axis, total_preferred - (if axis == 0 { padding.horizontal() } else { padding.vertical() }) as f32);
            } else if total_flexible > 0.0 {
                num10 = num11 / total_flexible;
            }
        }
        let mut t = 0.0f32;
        if total_min != total_preferred {
            t = mathf::clamp01((num - total_min) / (total_preferred - total_min));
        }
        for rect_transform2 in order {
            let (min2, preferred2, flexible2) = self.get_child_sizes(rect_transform2, axis, flag, child_force_expand);
            let num12 = if flag2 { self.nodes[rect_transform2].rt.local_scale[axis] } else { 1.0 };
            let mut num13 = lerp(min2, preferred2, t);
            num13 += flexible2 * num10;
            if flag {
                self.set_child_along_axis_with_scale_and_size(rect_transform2, axis, num9, num13, num12);
            } else {
                let num14 = (num13 - self.nodes[rect_transform2].rt.size_delta[axis]) * alignment_on_axis;
                self.set_child_along_axis_with_scale(rect_transform2, axis, num9 + num14, num12);
            }
            num9 += num13 * num12 + hv.spacing;
        }
    }

    /// port: HorizontalOrVerticalLayoutGroup.GetChildSizes
    fn get_child_sizes(&self, child: NodeId, axis: usize, control_size: bool, child_force_expand: bool) -> (f32, f32, f32) {
        let (min, preferred, mut flexible);
        if !control_size {
            min = self.nodes[child].rt.size_delta[axis];
            preferred = min;
            flexible = 0.0;
        } else {
            min = self.get_min_size(child, axis);
            preferred = self.get_preferred_size(child, axis);
            flexible = self.get_flexible_size(child, axis);
        }
        if child_force_expand {
            flexible = mathf::max(flexible, 1.0);
        }
        (min, preferred, flexible)
    }
}
