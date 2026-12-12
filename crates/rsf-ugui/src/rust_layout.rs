//! Rust.UI's RustLayout: an ILayoutGroup and ILayoutController that is no ILayoutElement, so it lays
//! its children out from their current sizes, on enable and whenever a rebuild reaches it.

use rsf_unity::mathf;

use crate::group::RectOffset;
use crate::rebuild::LayoutException;
use crate::rect_transform::Edge;
use crate::tree::{CompId, Kind, NodeId, Ui};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutMode {
    #[default]
    Top,
    Left,
    Right,
    Bottom,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RustLayout {
    pub mode: LayoutMode,
    pub reverse_order: bool,
    pub spacing: f32,
    pub padding: RectOffset,
    pub children_fill: bool,
    pub resize_to_children: bool,
    pub resize_to_children_opposite: bool,
    pub ignore_layout: Vec<NodeId>,
    pub max_height: i32,
    pub(crate) parent_layout: Option<CompId>,
    pub(crate) doing_layout: bool,
    pub(crate) changed_size: bool,
}

impl RustLayout {
    /// port: RustLayout.Ignoring
    fn ignoring(&self, child: NodeId) -> bool {
        self.ignore_layout.contains(&child)
    }
}

impl Ui {
    fn rust_layout_mut(&mut self, c: CompId) -> &mut RustLayout {
        match &mut self.comp_mut(c).kind {
            Kind::RustLayout(layout) => layout,
            _ => panic!("component {c:?} is not a RustLayout"),
        }
    }

    /// port: RustLayout.Awake
    /// port: RustLayout.OnTransformParentChanged
    pub(crate) fn rust_layout_awake(&mut self, c: CompId) {
        let parent_layout = self.nodes[c.node].parent.and_then(|parent| {
            let index = self.nodes[parent].components.iter().position(|x| matches!(x.kind, Kind::RustLayout(_)))?;
            Some(CompId { node: parent, index })
        });
        self.rust_layout_mut(c).parent_layout = parent_layout;
    }

    /// port: RustLayout.DoLayout
    /// port: RustLayout.OnEnable
    /// port: RustLayout.SetLayoutHorizontal
    /// port: RustLayout.SetLayoutVertical
    pub fn rust_layout_do_layout(&mut self, c: CompId) -> Result<(), LayoutException> {
        if self.rust_layout_mut(c).doing_layout {
            return Ok(());
        }
        self.rust_layout_mut(c).doing_layout = true;
        let result = self.rust_layout_run(c);
        self.rust_layout_mut(c).doing_layout = false;
        result
    }

    fn rust_layout_run(&mut self, c: CompId) -> Result<(), LayoutException> {
        self.rust_layout_mut(c).changed_size = false;
        match self.rust_layout_mut(c).mode {
            LayoutMode::Top => self.do_top_layout(c, Edge::Top)?,
            LayoutMode::Bottom => self.do_top_layout(c, Edge::Bottom)?,
            LayoutMode::Left => self.do_horizontal_layout(c, Edge::Left)?,
            LayoutMode::Right => self.do_horizontal_layout(c, Edge::Right)?,
        }
        let layout = self.rust_layout_mut(c);
        if let Some(parent_layout) = layout.parent_layout.filter(|_| layout.changed_size) {
            self.rust_layout_do_layout(parent_layout)?;
        }
        Ok(())
    }

    /// The children `DoHorizontalLayout` / `DoTopLayout` visit, in their order.
    fn rust_layout_children(&self, c: CompId, layout: &RustLayout) -> Vec<NodeId> {
        let children = &self.nodes[c.node].children;
        let child_count = children.len();
        (0..child_count).map(|i| children[if layout.reverse_order { child_count - i - 1 } else { i }]).collect()
    }

    /// The tail both layouts share: `GetComponentInParent<ILayoutGroup>()` finds this object's own first group before any ancestor's.
    fn rust_layout_notify_group(&mut self, c: CompId) -> Result<(), LayoutException> {
        if let Some(component_in_parent) = self.component_in_parent(c.node, Kind::is_layout_group) {
            self.set_layout_horizontal(component_in_parent)?;
            self.set_layout_vertical(component_in_parent)?;
        }
        Ok(())
    }

    /// port: RustLayout.DoHorizontalLayout
    fn do_horizontal_layout(&mut self, c: CompId, edge: Edge) -> Result<(), LayoutException> {
        let layout = self.rust_layout_mut(c).clone();
        let padding = layout.padding;
        let rect_transform = c.node;
        let size = self.rect(rect_transform).size();
        let mut num = 0.0f32;
        let mut num2 = (if edge == Edge::Left { padding.left } else { padding.right }) as f32;
        let mut num3 = 0.0f32;
        for rect_transform2 in self.rust_layout_children(c, &layout) {
            if self.nodes[rect_transform2].active_self && !layout.ignoring(rect_transform2) {
                let size2 = self.rect(rect_transform2).size();
                self.set_inset_and_size_from_parent_edge(rect_transform2, edge, num2, size2[0]);
                if layout.children_fill {
                    self.set_inset_and_size_from_parent_edge(rect_transform2, Edge::Top, padding.top as f32, size[1] - padding.vertical() as f32);
                } else {
                    self.set_inset_and_size_from_parent_edge(rect_transform2, Edge::Top, padding.top as f32, size2[1]);
                }
                num2 += size2[0] + layout.spacing;
                num3 = layout.spacing;
                if size2[1] > num {
                    num = size2[1];
                }
            }
        }
        num2 -= num3;
        num2 += padding.right as f32;
        let mut flag = false;
        if layout.resize_to_children && size[0] != num2 {
            self.rust_layout_mut(c).changed_size = true;
            self.set_width(rect_transform, num2);
            flag = true;
        }
        if layout.resize_to_children_opposite && !layout.children_fill && size[1] != num {
            self.rust_layout_mut(c).changed_size = true;
            self.set_height(rect_transform, padding.top as f32 + num + padding.bottom as f32);
            flag = true;
        }
        if flag {
            self.rust_layout_notify_group(c)?;
        }
        Ok(())
    }

    /// port: RustLayout.DoTopLayout
    fn do_top_layout(&mut self, c: CompId, edge: Edge) -> Result<(), LayoutException> {
        let layout = self.rust_layout_mut(c).clone();
        let padding = layout.padding;
        let rect_transform = c.node;
        let size = self.rect(rect_transform).size();
        let mut num = 0.0f32;
        let mut num2 = (if edge == Edge::Top { padding.top } else { padding.bottom }) as f32;
        let mut num3 = 0.0f32;
        for rect_transform2 in self.rust_layout_children(c, &layout) {
            if self.nodes[rect_transform2].active_self && !layout.ignoring(rect_transform2) {
                let size2 = self.rect(rect_transform2).size();
                self.set_inset_and_size_from_parent_edge(rect_transform2, edge, num2, size2[1]);
                if layout.children_fill {
                    self.set_inset_and_size_from_parent_edge(rect_transform2, Edge::Left, padding.left as f32, size[0] - padding.horizontal() as f32);
                } else {
                    self.set_inset_and_size_from_parent_edge(rect_transform2, Edge::Left, padding.left as f32, size2[0]);
                }
                num2 += size2[1] + layout.spacing;
                num3 = layout.spacing;
                if size2[0] > num {
                    num = size2[0];
                }
            }
        }
        num2 -= num3;
        num2 += padding.bottom as f32;
        if layout.max_height > 0 {
            num2 = mathf::min(layout.max_height as f32, num2);
        }
        let mut flag = false;
        if layout.resize_to_children && size[1] != num2 {
            self.rust_layout_mut(c).changed_size = true;
            self.set_height(rect_transform, num2);
            flag = true;
        }
        if layout.resize_to_children_opposite && !layout.children_fill && size[0] != num {
            self.rust_layout_mut(c).changed_size = true;
            self.set_width(rect_transform, padding.left as f32 + num + padding.right as f32);
            flag = true;
        }
        if flag {
            self.rust_layout_notify_group(c)?;
        }
        Ok(())
    }

    /// port: RustLayout.SetDirty
    /// port: RustLayout.OnRectTransformDimensionsChange
    pub(crate) fn rust_layout_set_dirty(&mut self, c: CompId) {
        if self.is_active_and_enabled(c) {
            self.mark_layout_for_rebuild(c.node);
        }
    }
}
