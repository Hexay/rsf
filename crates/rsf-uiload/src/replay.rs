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

/// uioracle's `MeshKind.Mesh`
fn encode(vh: &rsf_ugui::VertexHelper) -> String {
    let indices: Vec<String> = vh.indices.iter().map(i32::to_string).collect();
    let mut s = format!("{};{};P", vh.positions.len(), indices.join(","));
    s.extend(vh.positions.iter().map(|p| hex(p)));
    s += ";C";
    s.extend(vh.colors.iter().flatten().map(|b| format!("{b:02x}")));
    let mut stream = |tag: &str, values: Vec<&[f32]>, standard: Option<&[f32]>| {
        if standard.is_some_and(|d| values.iter().all(|v| hex(v) == hex(d))) {
            return;
        }
        s += &format!(";{tag}");
        s.extend(values.into_iter().map(hex));
    };
    stream("0", vh.uv0s.iter().map(|v| &v[..]).collect(), None);
    stream("1", vh.uv1s.iter().map(|v| &v[..]).collect(), Some(&[0.0; 4]));
    stream("2", vh.uv2s.iter().map(|v| &v[..]).collect(), Some(&[0.0; 4]));
    stream("3", vh.uv3s.iter().map(|v| &v[..]).collect(), Some(&[0.0; 4]));
    stream("N", vh.normals.iter().map(|v| &v[..]).collect(), Some(&[0.0, 0.0, -1.0]));
    stream("T", vh.tangents.iter().map(|v| &v[..]).collect(), Some(&[1.0, 0.0, 0.0, -1.0]));
    s
}

/// The `Prefab.Graphics` scenario's records (`PrefabKind.Draws`): the draw list in scene order.
pub fn graphics(prefab: &Prefab, screen: [f32; 2]) -> Vec<String> {
    let mut instance = instantiate(prefab, screen);
    layout_pass(&mut instance, screen);
    let mut draws = crate::draw::draw_list(&instance.ui, prefab);
    draws.sort_by_key(|d| d.node);
    let record = |d: &crate::draw::Draw| {
        let rsf_ugui::Kind::Graphic(g) = &instance.ui.nodes[d.node].components[d.component].kind else { unreachable!() };
        let texture = g.rendered.texture.map_or(-2, |t| if t.id == u32::MAX { -1 } else { i64::from(t.id) });
        let clip = d.clip.map_or("-".to_owned(), |c| hex(&[c.rect.x, c.rect.y, c.rect.width, c.rect.height, c.softness[0], c.softness[1]]));
        format!("{};{texture};{clip};{}", d.node, encode(&d.mesh))
    };
    draws.iter().map(record).collect()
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

/// `TransitionKind.Pass`
fn transition_pass(ts: &mut flex::Transitions) -> Vec<String> {
    let mut record = flex_pass(&mut ts.tree);
    for id in 0..ts.tree.nodes.len() {
        let mut s = format!("p{}", hex(&ts.local_scale(id)));
        match &ts.tree.nodes[id].flex {
            Some(flex::FlexNode { item, kind: flex::Kind::Element(_, el), .. }) => {
                let p = el.padding;
                s += &hex(&[p.left, p.right, p.top, p.bottom, el.gap, item.min_width.value, item.min_height.value, item.max_width.value, item.max_height.value]);
            }
            Some(flex::FlexNode { kind: flex::Kind::Text(..), .. }) => s += &hex(&ts.text_color(id)),
            _ => {}
        }
        record.push(s);
    }
    for t in &ts.list {
        record.push(format!("t{}{}{}", u8::from(t.current_state), u8::from(t.has_switched_state), t.pending_ids.len()));
    }
    record.push(if ts.lean_tween.initialized() { format!("s{}:{}", ts.lean_tween.tween_max_search, ts.lean_tween.tweens_running()) } else { "s-".to_string() });
    record
}

/// The transition scenario's `post` (`scenario::transition`): the first screen, then one pass per frame.
pub fn transition(prefab: &Prefab, screen: [f32; 2]) -> Vec<Vec<String>> {
    let mut sized = prefab.clone();
    sized.nodes[0].rt.size_delta = screen;
    let (mut ts, _) = crate::instantiate::instantiate_transitions(&sized, Some(FLEX_PASS_CAP));
    let mut post = vec![transition_pass(&mut ts)];
    for (i, dt) in crate::scenario::TRANSITION_FRAMES.iter().enumerate() {
        (ts.time.unscaled_delta_time, ts.time.delta_time) = (*dt, *dt);
        for t in 0..ts.list.len() {
            match i {
                0 => ts.switch_state_animated(t, true),
                crate::scenario::TRANSITION_TOGGLE_AT => ts.toggle_state(t),
                _ => {}
            }
        }
        ts.frame();
        post.push(transition_pass(&mut ts));
    }
    post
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
