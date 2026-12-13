//! A scenario's passes on the loaded trees, recorded as uioracle's PrefabKind / FlexKind record them.

use rsf_flexbox as flex;

use crate::instantiate::{Instance, instantiate, instantiate_flex};
use crate::model::Prefab;

/// What the client runs with (docs/client/UI-PORT.md § Flexbox guard).
const FLEX_PASS_CAP: u32 = 1 << 26;

fn hex(floats: &[f32]) -> String {
    floats.iter().map(|f| format!("{:08x}", f.to_bits())).collect()
}

/// `PrefabKind.Pass`: a frame at the new screen, the root canvas resized to it, a frame, one record per node.
fn layout_pass(instance: &mut Instance, screen: [f32; 2]) -> Vec<String> {
    for resize in [true, false] {
        instance.canvas.rendering_display_size = screen;
        if let Some(scaler) = &mut instance.scaler {
            scaler.handle(&mut instance.canvas);
        }
        instance.ui.frame();
        if resize {
            let scale = instance.canvas.scale_factor;
            instance.ui.nodes[0].rt.local_scale = [scale; 2];
            instance.ui.set_size_delta(0, [screen[0] / scale, screen[1] / scale]);
        }
    }
    let ui = &instance.ui;
    (0..ui.nodes.len())
        .map(|id| {
            let (rt, r) = (&ui.nodes[id].rt, ui.rect(id));
            let mut s = hex(&[
                rt.anchored_position[0], rt.anchored_position[1], rt.size_delta[0], rt.size_delta[1], rt.anchor_min[0], rt.anchor_min[1], rt.anchor_max[0], rt.anchor_max[1],
                r.x, r.y, r.width, r.height,
                ui.get_min_width(id), ui.get_min_height(id), ui.get_preferred_width(id), ui.get_preferred_height(id), ui.get_flexible_width(id), ui.get_flexible_height(id),
            ]);
            s.extend(ui.nodes[id].components.iter().map(|c| if c.enabled { '1' } else { '0' }));
            s
        })
        .collect()
}

/// The `Prefab.Layout` scenario's `post`, and the exceptions the layout logged.
pub fn layout(prefab: &Prefab, screens: &[[f32; 2]]) -> (Vec<Vec<String>>, u32) {
    let mut instance = instantiate(prefab, screens[0]);
    let post = screens.iter().map(|s| layout_pass(&mut instance, *s)).collect();
    (post, instance.ui.logged_exceptions)
}

/// `FlexKind.Pass`
fn flex_pass(tree: &mut flex::Tree) -> Vec<String> {
    for id in 0..tree.nodes.len() {
        let Some(flex::Kind::Element(base, _) | flex::Kind::Columns(base, _)) = tree.nodes[id].flex.as_ref().map(|f| &f.kind) else { continue };
        if tree.active_in_hierarchy(id) && (base.is_absolute || tree.flex_parent(id).is_none()) {
            tree.perform_layout(id);
        }
    }
    (0..tree.nodes.len())
        .map(|id| {
            let rt = &tree.nodes[id].rt;
            let (pref, dirty) = match tree.nodes[id].flex.as_ref().map(|f| &f.kind) {
                Some(flex::Kind::Element(base, _) | flex::Kind::Columns(base, _)) => ((base.pref_width, base.pref_height), base.is_dirty),
                Some(flex::Kind::AspectRatio(aspect)) => ((aspect.preferred_width, aspect.preferred_height), true),
                Some(flex::Kind::Text(text)) => ((text.preferred_width, text.preferred_height), text.is_dirty),
                None => ((0.0, 0.0), false),
            };
            let corner = flex::Vec2::new(0.0, 1.0);
            let set_up = rt.pivot == corner && rt.anchor_min == corner && rt.anchor_max == corner;
            format!("{}{}{}", hex(&[rt.anchored_position.x, rt.anchored_position.y, rt.size_delta.x, rt.size_delta.y, pref.0, pref.1]), u8::from(dirty), u8::from(set_up))
        })
        .collect()
}

/// The Flexbox scenario's `post`: node 0 at each screen's size in turn.
pub fn flex(prefab: &Prefab, screens: &[[f32; 2]]) -> Vec<Vec<String>> {
    let mut sized = prefab.clone();
    sized.nodes[0].rt.size_delta = screens[0];
    let mut tree = instantiate_flex(&sized, Some(FLEX_PASS_CAP));
    let mut post = vec![flex_pass(&mut tree)];
    for screen in &screens[1..] {
        tree.set_size_delta(0, flex::Vec2::new(screen[0], screen[1]));
        post.push(flex_pass(&mut tree));
    }
    post
}
