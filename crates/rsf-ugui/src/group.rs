//! LayoutGroup: what HorizontalOrVerticalLayoutGroup and GridLayoutGroup share.

use crate::grid::GridLayoutGroup;
use crate::hv::HorizontalOrVerticalLayoutGroup;
use crate::tree::{CompId, Kind, NodeId, Ui, Vec2};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RectOffset {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

impl RectOffset {
    pub fn horizontal(&self) -> i32 {
        self.left + self.right
    }

    pub fn vertical(&self) -> i32 {
        self.top + self.bottom
    }
}

#[derive(Clone, Debug)]
pub enum GroupKind {
    HorizontalOrVertical(HorizontalOrVerticalLayoutGroup),
    Grid(GridLayoutGroup),
}

#[derive(Clone, Debug)]
pub struct LayoutGroup {
    pub padding: RectOffset,
    /// `TextAnchor`: 0 UpperLeft … 8 LowerRight.
    pub child_alignment: i32,
    pub kind: GroupKind,
    pub(crate) total_min_size: Vec2,
    pub(crate) total_preferred_size: Vec2,
    pub(crate) total_flexible_size: Vec2,
    pub(crate) rect_children: Vec<NodeId>,
}

impl LayoutGroup {
    pub fn new(kind: GroupKind) -> Self {
        Self { padding: RectOffset::default(), child_alignment: 0, kind, total_min_size: [0.0; 2], total_preferred_size: [0.0; 2], total_flexible_size: [0.0; 2], rect_children: Vec::new() }
    }

    /// port: LayoutGroup.GetAlignmentOnAxis
    pub(crate) fn get_alignment_on_axis(&self, axis: usize) -> f32 {
        if axis == 0 {
            return (self.child_alignment % 3) as f32 * 0.5;
        }
        (self.child_alignment / 3) as f32 * 0.5
    }

    /// port: LayoutGroup.SetLayoutInputForAxis
    pub(crate) fn set_layout_input_for_axis(&mut self, total_min: f32, total_preferred: f32, total_flexible: f32, axis: usize) {
        self.total_min_size[axis] = total_min;
        self.total_preferred_size[axis] = total_preferred;
        self.total_flexible_size[axis] = total_flexible;
    }
}

impl Ui {
    pub(crate) fn group(&self, c: CompId) -> &LayoutGroup {
        match &self.comp(c).kind {
            Kind::Group(g) => g,
            _ => panic!("component {c:?} is not a LayoutGroup"),
        }
    }

    pub(crate) fn group_mut(&mut self, c: CompId) -> &mut LayoutGroup {
        match &mut self.comp_mut(c).kind {
            Kind::Group(g) => g,
            _ => panic!("component {c:?} is not a LayoutGroup"),
        }
    }

    /// port: LayoutGroup.get_isRootLayoutGroup
    fn is_root_layout_group(&self, c: CompId) -> bool {
        match self.nodes[c.node].parent {
            None => true,
            Some(parent) => !self.nodes[parent].components.iter().any(|x| x.kind.is_layout_group()),
        }
    }

    /// port: LayoutGroup.CalculateLayoutInputHorizontal
    pub(crate) fn group_calculate_layout_input_horizontal(&mut self, c: CompId) {
        let mut rect_children = Vec::new();
        for &rect_transform in &self.nodes[c.node].children {
            if !self.active_in_hierarchy(rect_transform) {
                continue;
            }
            // `ILayoutIgnorer` is LayoutElement alone; a disabled one still answers.
            let mut ignorers = self.nodes[rect_transform].components.iter().filter_map(|x| match &x.kind {
                Kind::LayoutElement(e) => Some(e.ignore_layout),
                _ => None,
            });
            let Some(first) = ignorers.next() else {
                rect_children.push(rect_transform);
                continue;
            };
            if !first || ignorers.any(|ignore| !ignore) {
                rect_children.push(rect_transform);
            }
        }
        self.group_mut(c).rect_children = rect_children;
    }

    /// port: LayoutGroup.OnEnable
    pub(crate) fn group_on_enable(&mut self, c: CompId) {
        self.nodes[c.node].rt.send_child_dimensions_change = true;
        self.group_set_dirty(c);
    }

    /// port: LayoutGroup.OnDisable
    pub(crate) fn group_on_disable(&mut self, c: CompId) {
        self.mark_layout_for_rebuild(c.node);
        self.nodes[c.node].rt.send_child_dimensions_change = false;
    }

    /// port: LayoutGroup.GetStartOffset
    pub(crate) fn get_start_offset(&self, c: CompId, axis: usize, required_space_without_padding: f32) -> f32 {
        let group = self.group(c);
        let num = required_space_without_padding + (if axis == 0 { group.padding.horizontal() } else { group.padding.vertical() }) as f32;
        let num2 = self.rect(c.node).size()[axis] - num;
        let alignment_on_axis = group.get_alignment_on_axis(axis);
        (if axis == 0 { group.padding.left } else { group.padding.top }) as f32 + num2 * alignment_on_axis
    }

    /// port: LayoutGroup.SetChildAlongAxisWithScale(RectTransform,int,float,float)
    pub(crate) fn set_child_along_axis_with_scale(&mut self, rect: NodeId, axis: usize, pos: f32, scale_factor: f32) {
        self.set_anchor_min(rect, [0.0, 1.0]);
        self.set_anchor_max(rect, [0.0, 1.0]);
        let rt = &self.nodes[rect].rt;
        let mut anchored_position = rt.anchored_position;
        anchored_position[axis] =
            if axis == 0 { pos + rt.size_delta[axis] * rt.pivot[axis] * scale_factor } else { -pos - rt.size_delta[axis] * (1.0 - rt.pivot[axis]) * scale_factor };
        self.set_anchored_position(rect, anchored_position);
    }

    /// port: LayoutGroup.SetChildAlongAxisWithScale(RectTransform,int,float,float,float)
    pub(crate) fn set_child_along_axis_with_scale_and_size(&mut self, rect: NodeId, axis: usize, pos: f32, size: f32, scale_factor: f32) {
        self.set_anchor_min(rect, [0.0, 1.0]);
        self.set_anchor_max(rect, [0.0, 1.0]);
        let mut size_delta = self.nodes[rect].rt.size_delta;
        size_delta[axis] = size;
        self.set_size_delta(rect, size_delta);
        let rt = &self.nodes[rect].rt;
        let mut anchored_position = rt.anchored_position;
        anchored_position[axis] = if axis == 0 { pos + size * rt.pivot[axis] * scale_factor } else { -pos - size * (1.0 - rt.pivot[axis]) * scale_factor };
        self.set_anchored_position(rect, anchored_position);
    }

    /// port: LayoutGroup.SetChildAlongAxis(RectTransform,int,float,float)
    pub(crate) fn set_child_along_axis(&mut self, rect: NodeId, axis: usize, pos: f32, size: f32) {
        self.set_child_along_axis_with_scale_and_size(rect, axis, pos, size, 1.0);
    }

    /// port: LayoutGroup.OnRectTransformDimensionsChange
    pub(crate) fn group_on_rect_transform_dimensions_change(&mut self, c: CompId) {
        if self.is_root_layout_group(c) {
            self.group_set_dirty(c);
        }
    }

    /// port: LayoutGroup.OnChildRectTransformDimensionsChange
    pub(crate) fn group_on_child_rect_transform_dimensions_change(&mut self, c: CompId) {
        if !self.performing_layout_update {
            self.group_set_dirty(c);
        }
    }

    /// port: LayoutGroup.SetDirty
    /// port: LayoutGroup.DelayedSetDirty
    pub(crate) fn group_set_dirty(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            if !self.performing_layout_update {
                self.mark_layout_for_rebuild(c.node);
            } else {
                self.start_delayed_set_dirty(c, c.node);
            }
        }
    }
}
