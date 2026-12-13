//! A UI prefab as the install serializes it: the hierarchy, every component, and the fields of the
//! ported ones in uioracle's scenario form (docs/client/UI-PORT.md § Vectors).

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json};

/// Where a component lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// A `rsf_ugui::Kind` in the node's component list.
    Ui,
    /// CanvasScaler: beside the tree (rsf-ugui keeps it out of `Kind`).
    Scaler,
    /// The node's component in `rsf_flexbox::Tree`.
    Flex,
    /// FlexTransition: beside the flex tree (`rsf_flexbox::Transitions::list`). Its definitions on a FlexElement
    /// or a flex text run; the ones on an Image, CanvasGroup, Transform or FlexGraphicTransform hold no object.
    Transition,
    /// CanvasRenderer: the graphic kinds hold its state.
    Implicit,
    /// Kept by name only.
    Opaque,
}

#[derive(Clone, Debug)]
pub struct Rt {
    pub anchor_min: [f32; 2],
    pub anchor_max: [f32; 2],
    pub pivot: [f32; 2],
    pub size_delta: [f32; 2],
    pub anchored_position: [f32; 2],
    pub local_scale: [f32; 2],
}

/// The stand-in text measure's inputs (UI-PORT.md § Native model, TMP stand-in).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextShim {
    pub width: f32,
    pub line_height: f32,
    pub spacing: f32,
}

#[derive(Clone, Debug)]
pub struct PComp {
    /// Class name without its namespace.
    pub class: String,
    /// `Namespace.Class`; a native component's class name.
    pub script: String,
    /// The DLL, "" for a native component.
    pub assembly: String,
    pub enabled: bool,
    pub port: Port,
    /// The serialized fields the port reads, by C# name; references as node / [node, slot] indices.
    pub fields: Map<String, Json>,
    pub text: Option<TextShim>,
}

#[derive(Clone, Debug)]
pub struct PNode {
    pub parent: Option<usize>,
    pub name: String,
    pub active: bool,
    pub rt: Rt,
    pub comps: Vec<PComp>,
}

impl PNode {
    /// The `Port::Ui` components, in order: a component reference's slot indexes this.
    pub fn slots(&self) -> impl Iterator<Item = &PComp> {
        self.comps.iter().filter(|c| c.port == Port::Ui)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    /// Object references by what they name ("node", "component", "outside: Sprite", …).
    pub refs: BTreeMap<String, usize>,
    /// Nodes on a plain Transform, and nodes with a rotation: neither is modelled.
    pub plain_transforms: usize,
    pub rotated: usize,
    /// An unported script's serialized fields as `name:shape`, from its first instance (`uicensus --scripts`).
    pub shapes: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug)]
pub struct Prefab {
    pub path: String,
    /// Pre-order. Node 0 is screen sized: the root when it has a Canvas, else a synthetic host canvas.
    pub nodes: Vec<PNode>,
    pub host: bool,
    /// The root canvas renders in world space (`CanvasScaler` then takes its world branch).
    pub world: bool,
    /// Rust.UI StyleAssets the components name by index.
    pub styles: Vec<Json>,
    /// The metric tables its graphics name by index (`assets`), in scenario form, and where each entry lives.
    pub sprites: Vec<Json>,
    pub textures: Vec<Json>,
    pub handles: crate::assets::Handles,
    /// (node, overrideSorting, sortingOrder) of every Canvas: the draw list sorts by it.
    pub canvas_sorting: Vec<(usize, bool, i32)>,
    pub stats: Stats,
}

impl Prefab {
    /// The prefab's own nodes (the host left out).
    pub fn own_nodes(&self) -> &[PNode] {
        &self.nodes[usize::from(self.host)..]
    }

    pub fn has(&self, port: Port) -> bool {
        self.own_nodes().iter().any(|n| n.comps.iter().any(|c| c.port == port))
    }
}
