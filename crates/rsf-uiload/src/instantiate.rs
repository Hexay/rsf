//! A loaded prefab as live trees: `rsf_ugui::Ui` for the uGUI / Rust.UI components, `rsf_flexbox::Tree` for
//! the Flexbox ones. Node ids are the prefab's node indices in both.

use std::collections::HashMap;

use rsf_flexbox as flex;
use rsf_ugui::{Canvas, CanvasScaler, Component, Kind, RectTransform, Ui};
use rsf_unity::mathf;

use crate::fields::Fields;
use crate::model::{PComp, PNode, Port, Prefab, TextShim};
use crate::{kinds, kinds_flex, kinds_rust};

/// `Screen.dpi` as the oracle's stand-in gives it.
const SCREEN_DPI: f32 = 96.0;

pub struct Instance {
    pub ui: Ui,
    /// The root canvas's scaler and the native Canvas state it writes.
    pub scaler: Option<CanvasScaler>,
    pub canvas: Canvas,
}

fn rect(n: &PNode) -> RectTransform {
    let mut rt = RectTransform::default();
    (rt.anchor_min, rt.anchor_max, rt.pivot) = (n.rt.anchor_min, n.rt.anchor_max, n.rt.pivot);
    (rt.size_delta, rt.anchored_position, rt.local_scale) = (n.rt.size_delta, n.rt.anchored_position, n.rt.local_scale);
    rt
}

/// The scaler the root canvas runs: node 0's own, when that is the prefab's canvas and both are on.
pub fn root_scaler(prefab: &Prefab) -> Option<&PComp> {
    let root = &prefab.nodes[0];
    root.comps.iter().find(|c| c.port == Port::Scaler).filter(|c| !prefab.host && c.enabled && root.active)
}

/// Builds the tree and activates it; no frame has run.
pub fn instantiate(prefab: &Prefab, screen: [f32; 2]) -> Instance {
    let (classes, tables) = (kinds_rust::classes(prefab), crate::assets::tables(prefab));
    let mut ui = Ui::new();
    ui.styles = prefab.styles.iter().map(|s| kinds_rust::style(&mut s.clone())).collect();
    for n in &prefab.nodes {
        let mut components = Vec::new();
        for c in n.slots() {
            if let Some(mut kind) = kinds_rust::build(&c.class, &mut c.fields.clone(), c.text, &classes, &tables) {
                if let Kind::Canvas(canvas) = &mut kind {
                    // TODO: a nested Canvas's own render mode; the root's is the prefab's.
                    canvas.world_space = prefab.world;
                }
                let mut component = Component::new(kind);
                component.enabled = c.enabled;
                components.push(component);
            }
        }
        let at = ui.add(n.parent, rect(n), components);
        ui.nodes[at].active_self = n.active;
        ui.nodes[at].name.clone_from(&n.name);
    }
    let mut scaler = root_scaler(prefab).map(|c| kinds::scaler(&mut Fields::new(&mut c.fields.clone(), &classes)));
    let mut canvas = Canvas { world_space: prefab.world, rendering_display_size: screen, dpi: SCREEN_DPI, ..Canvas::default() };
    if let Some(scaler) = &mut scaler {
        scaler.on_enable(&mut canvas);
    }
    ui.activate(0);
    Instance { ui, scaler, canvas }
}

/// The oracle's TMP stand-in measure (tools/uioracle/shim), per FlexText node.
struct ShimText(HashMap<flex::NodeId, TextShim>);

impl flex::TextMeasure for ShimText {
    fn preferred_values(&self, node: flex::NodeId, width: f32, _height: f32) -> flex::Vec2 {
        let text = self.0.get(&node).copied().unwrap_or(TextShim { width: 0.0, line_height: 0.0, spacing: 0.0 });
        let w = mathf::min(text.width, width);
        let lines = if w > 0.0 { mathf::ceil(text.width / w) } else { 1.0 };
        flex::Vec2::new(w, lines * text.line_height)
    }
}

/// The node's first Flexbox component: the one `IFlexNode` a GameObject answers with.
pub fn flex_comp(n: &PNode) -> Option<&PComp> {
    n.comps.iter().find(|c| c.port == Port::Flex)
}

/// The flex tree with the prefab's FlexTransitions awake, in node order; `.1` = each one's node.
pub fn instantiate_transitions(prefab: &Prefab, cap: Option<u32>) -> (flex::Transitions, Vec<usize>) {
    let mut ts = flex::Transitions::new(instantiate_flex(prefab, cap));
    let mut nodes = Vec::new();
    for (n, c) in prefab.nodes.iter().enumerate().flat_map(|(n, node)| node.comps.iter().filter(|c| c.port == Port::Transition).map(move |c| (n, c))) {
        ts.list.push(kinds_flex::transition(&mut c.fields.clone()));
        nodes.push(n);
        if ts.tree.active_in_hierarchy(n) {
            let t = ts.list.len() - 1;
            ts.awake(t);
            if c.enabled {
                ts.on_enable(t);
            }
        }
    }
    (ts, nodes)
}

/// The Flexbox half, activated; `cap` as `rsf_flexbox::Tree::with_main_axis_pass_cap`.
pub fn instantiate_flex(prefab: &Prefab, cap: Option<u32>) -> flex::Tree {
    let texts = prefab.nodes.iter().enumerate().filter_map(|(id, n)| Some((id, flex_comp(n)?.text?))).collect();
    let text = Box::new(ShimText(texts));
    let mut tree = match cap {
        Some(cap) => flex::Tree::with_main_axis_pass_cap(text, cap),
        None => flex::Tree::new(text),
    };
    for n in &prefab.nodes {
        let v = |a: [f32; 2]| flex::Vec2::new(a[0], a[1]);
        let rt = flex::RectTransform { anchor_min: v(n.rt.anchor_min), anchor_max: v(n.rt.anchor_max), pivot: v(n.rt.pivot), size_delta: v(n.rt.size_delta), anchored_position: v(n.rt.anchored_position), local_scale: v(n.rt.local_scale) };
        let node = flex_comp(n).and_then(|c| kinds_flex::build(&c.class, &mut c.fields.clone(), c.enabled));
        let id = tree.add(n.parent, rt, node);
        tree.nodes[id].active_self = n.active;
    }
    tree.activate();
    tree
}
