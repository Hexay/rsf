//! The hierarchy the layout runs on: what Unity's GameObject / RectTransform hold for it.
//! `rect_size` and `set_size_with_current_anchors` model native Unity; they mirror
//! tools/uioracle's shim and no vector judges them against the engine (research/client/exp-ui-transpile.md § Shim).

use crate::columns::FlexColumnsElement;
use crate::element::FlexElement;
use crate::leaf::{FlexAspectRatio, FlexText};
use crate::style::{FlexValue, ItemStyle};

pub type NodeId = usize;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectTransform {
    pub anchor_min: Vec2,
    pub anchor_max: Vec2,
    pub pivot: Vec2,
    pub size_delta: Vec2,
    pub anchored_position: Vec2,
    pub local_scale: Vec2,
}

impl Default for RectTransform {
    fn default() -> Self {
        let half = Vec2::new(0.5, 0.5);
        Self { anchor_min: half, anchor_max: half, pivot: half, size_delta: Vec2::new(100.0, 100.0), anchored_position: Vec2::default(), local_scale: Vec2::new(1.0, 1.0) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// FlexElementBase's own fields (the `IFlexNode` style is [`ItemStyle`]).
#[derive(Clone, Debug, Default)]
pub struct ElementBase {
    pub override_preferred_width: FlexValue,
    pub override_preferred_height: FlexValue,
    pub is_absolute: bool,
    pub auto_size_x: bool,
    pub auto_size_y: bool,
    pub is_dirty: bool,
    pub is_doing_layout: bool,
    pub pref_width: f32,
    pub pref_height: f32,
    pub children: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Element(ElementBase, FlexElement),
    Columns(ElementBase, FlexColumnsElement),
    AspectRatio(FlexAspectRatio),
    Text(FlexText),
}

#[derive(Clone, Debug)]
pub struct FlexNode {
    pub item: ItemStyle,
    pub kind: Kind,
    pub enabled: bool,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub active_self: bool,
    pub rt: RectTransform,
    pub flex: Option<FlexNode>,
}

/// TMP's `GetPreferredValues(width, height)` for a FlexText node: the text engine is the caller's.
pub trait TextMeasure {
    fn preferred_values(&self, node: NodeId, width: f32, height: f32) -> Vec2;
}

pub struct Tree {
    pub nodes: Vec<Node>,
    pub text: Box<dyn TextMeasure>,
    pub(crate) dirty_elements: Vec<NodeId>,
}

impl Tree {
    pub fn new(text: Box<dyn TextMeasure>) -> Self {
        Self { nodes: Vec::new(), text, dirty_elements: Vec::new() }
    }

    pub fn add(&mut self, parent: Option<NodeId>, rt: RectTransform, flex: Option<FlexNode>) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(Node { parent, children: Vec::new(), active_self: true, rt, flex });
        if let Some(p) = parent {
            self.nodes[p].children.push(id);
        }
        id
    }

    pub fn active_in_hierarchy(&self, id: NodeId) -> bool {
        let mut at = Some(id);
        while let Some(n) = at {
            if !self.nodes[n].active_self {
                return false;
            }
            at = self.nodes[n].parent;
        }
        true
    }

    /// `Behaviour.isActiveAndEnabled` of the node's flex component (= `UIBehaviour.IsActive()`).
    pub fn is_active_and_enabled(&self, id: NodeId) -> bool {
        self.nodes[id].flex.as_ref().is_some_and(|f| f.enabled) && self.active_in_hierarchy(id)
    }

    /// `transform.parent.TryGetComponent<IFlexNode>`.
    pub fn flex_parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent.filter(|&p| self.nodes[p].flex.is_some())
    }

    /// `RectTransform.rect`'s width and height.
    pub fn rect_size(&self, id: NodeId) -> Vec2 {
        let ps = self.parent_size(id);
        let rt = &self.nodes[id].rt;
        Vec2::new(rt.size_delta.x + ps.x * (rt.anchor_max.x - rt.anchor_min.x), rt.size_delta.y + ps.y * (rt.anchor_max.y - rt.anchor_min.y))
    }

    pub fn set_size_with_current_anchors(&mut self, id: NodeId, axis: Axis, size: f32) {
        let ps = self.parent_size(id);
        let rt = &mut self.nodes[id].rt;
        match axis {
            Axis::Horizontal => rt.size_delta.x = size - ps.x * (rt.anchor_max.x - rt.anchor_min.x),
            Axis::Vertical => rt.size_delta.y = size - ps.y * (rt.anchor_max.y - rt.anchor_min.y),
        }
    }

    fn parent_size(&self, id: NodeId) -> Vec2 {
        self.nodes[id].parent.map_or(Vec2::default(), |p| self.rect_size(p))
    }

    pub(crate) fn flex(&self, id: NodeId) -> &FlexNode {
        match &self.nodes[id].flex {
            Some(f) => f,
            None => panic!("node {id} has no flex component"),
        }
    }

    pub(crate) fn item(&self, id: NodeId) -> ItemStyle {
        self.flex(id).item
    }

    pub(crate) fn base(&self, id: NodeId) -> &ElementBase {
        match &self.flex(id).kind {
            Kind::Element(b, _) | Kind::Columns(b, _) => b,
            _ => panic!("node {id} is not a FlexElementBase"),
        }
    }

    pub(crate) fn base_mut(&mut self, id: NodeId) -> &mut ElementBase {
        match self.nodes[id].flex.as_mut().map(|f| &mut f.kind) {
            Some(Kind::Element(b, _) | Kind::Columns(b, _)) => b,
            _ => panic!("node {id} is not a FlexElementBase"),
        }
    }

    pub(crate) fn kind_mut(&mut self, id: NodeId) -> &mut Kind {
        match self.nodes[id].flex.as_mut() {
            Some(f) => &mut f.kind,
            None => panic!("node {id} has no flex component"),
        }
    }
}
