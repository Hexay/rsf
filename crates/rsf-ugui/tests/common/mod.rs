//! uioracle's `ugui` and `scaler` scenarios built on rsf-ugui and run the way `UguiKind` / `ScalerKind` run them.

use rsf_ugui::*;
use serde_json::Value;

pub fn float(v: &Value) -> f32 {
    match v {
        Value::String(s) => f32::from_bits(u32::from_str_radix(&s[2..], 16).unwrap()),
        _ => v.as_f64().unwrap() as f32,
    }
}

fn vec2(v: &Value) -> Vec2 {
    [float(&v[0]), float(&v[1])]
}

fn xy(v: &Value) -> Vec2 {
    [float(&v["x"]), float(&v["y"])]
}

fn int(v: &Value) -> i32 {
    i32::try_from(v.as_i64().unwrap()).unwrap()
}

fn flag(v: &Value) -> bool {
    v.as_bool().unwrap()
}

fn fields(c: &Value) -> impl Iterator<Item = (&String, &Value)> {
    c.get("f").and_then(Value::as_object).into_iter().flatten()
}

fn group(c: &Value, t: &str) -> LayoutGroup {
    let mut hv = HorizontalOrVerticalLayoutGroup::new(t == "VerticalLayoutGroup");
    let mut grid = GridLayoutGroup::default();
    let is_grid = t == "GridLayoutGroup";
    let mut group = LayoutGroup::new(GroupKind::Grid(grid));
    for (name, v) in fields(c) {
        match (name.as_str(), is_grid) {
            ("m_Padding", _) => group.padding = RectOffset { left: int(&v["left"]), right: int(&v["right"]), top: int(&v["top"]), bottom: int(&v["bottom"]) },
            ("m_ChildAlignment", _) => group.child_alignment = int(v),
            ("m_Spacing", false) => hv.spacing = float(v),
            ("m_ChildForceExpandWidth", false) => hv.child_force_expand_width = flag(v),
            ("m_ChildForceExpandHeight", false) => hv.child_force_expand_height = flag(v),
            ("m_ChildControlWidth", false) => hv.child_control_width = flag(v),
            ("m_ChildControlHeight", false) => hv.child_control_height = flag(v),
            ("m_ChildScaleWidth", false) => hv.child_scale_width = flag(v),
            ("m_ChildScaleHeight", false) => hv.child_scale_height = flag(v),
            ("m_ReverseArrangement", false) => hv.reverse_arrangement = flag(v),
            ("m_StartCorner", true) => grid.start_corner = int(v),
            ("m_StartAxis", true) => grid.start_axis_horizontal = int(v) == 0,
            ("m_CellSize", true) => grid.cell_size = xy(v),
            ("m_Spacing", true) => grid.spacing = xy(v),
            ("m_Constraint", true) => grid.constraint = [Constraint::Flexible, Constraint::FixedColumnCount, Constraint::FixedRowCount][int(v) as usize],
            ("m_ConstraintCount", true) => grid.constraint_count = int(v),
            _ => panic!("{t} has no field {name}"),
        }
    }
    group.kind = if is_grid { GroupKind::Grid(grid) } else { GroupKind::HorizontalOrVertical(hv) };
    group
}

fn component(c: &Value) -> Component {
    let t = c["t"].as_str().unwrap();
    let kind = match t {
        "HorizontalLayoutGroup" | "VerticalLayoutGroup" | "GridLayoutGroup" => Kind::Group(group(c, t)),
        "LayoutElement" => {
            let mut e = LayoutElement::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_IgnoreLayout" => e.ignore_layout = flag(v),
                    "m_MinWidth" => e.min_width = float(v),
                    "m_MinHeight" => e.min_height = float(v),
                    "m_PreferredWidth" => e.preferred_width = float(v),
                    "m_PreferredHeight" => e.preferred_height = float(v),
                    "m_FlexibleWidth" => e.flexible_width = float(v),
                    "m_FlexibleHeight" => e.flexible_height = float(v),
                    "m_LayoutPriority" => e.layout_priority = int(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::LayoutElement(e)
        }
        "ContentSizeFitter" => {
            let fit = |v: &Value| [FitMode::Unconstrained, FitMode::MinSize, FitMode::PreferredSize][int(v) as usize];
            let mut f = ContentSizeFitter::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_HorizontalFit" => f.horizontal_fit = fit(v),
                    "m_VerticalFit" => f.vertical_fit = fit(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::ContentSizeFitter(f)
        }
        "AspectRatioFitter" => {
            use AspectMode::*;
            let mut a = AspectRatioFitter::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_AspectMode" => a.aspect_mode = [None, WidthControlsHeight, HeightControlsWidth, FitInParent, EnvelopeParent][int(v) as usize],
                    "m_AspectRatio" => a.aspect_ratio = float(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::AspectRatioFitter(a)
        }
        "RustLayout" => {
            let mut l = RustLayout::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "Mode" => l.mode = [LayoutMode::Top, LayoutMode::Left, LayoutMode::Right, LayoutMode::Bottom][int(v) as usize],
                    "ReverseOrder" => l.reverse_order = flag(v),
                    "Spacing" => l.spacing = float(v),
                    "Padding" => l.padding = RectOffset { left: int(&v["left"]), right: int(&v["right"]), top: int(&v["top"]), bottom: int(&v["bottom"]) },
                    "ChildrenFill" => l.children_fill = flag(v),
                    "ResizeToChildren" => l.resize_to_children = flag(v),
                    "ResizeToChildrenOpposite" => l.resize_to_children_opposite = flag(v),
                    "IgnoreLayout" => l.ignore_layout = v.as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as usize).collect(),
                    "MaxHeight" => l.max_height = int(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::RustLayout(l)
        }
        "RustLayoutOrder" => {
            let mut o = RustLayoutOrder::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "Order" => o.order = v.as_array().unwrap().iter().map(|i| usize::try_from(i.as_i64().unwrap()).ok()).collect(),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::RustLayoutOrder(o)
        }
        other => panic!("component {other}"),
    };
    let mut component = Component::new(kind);
    component.enabled = c.get("enabled").is_none_or(flag);
    component
}

fn build(scenario: &Value) -> Ui {
    let mut ui = Ui::new();
    let mut roots = Vec::new();
    for n in scenario["pre"]["nodes"].as_array().unwrap() {
        let mut rt = RectTransform::default();
        for (name, v) in n.get("rt").and_then(Value::as_object).into_iter().flatten() {
            match name.as_str() {
                "anchorMin" => rt.anchor_min = vec2(v),
                "anchorMax" => rt.anchor_max = vec2(v),
                "pivot" => rt.pivot = vec2(v),
                "sizeDelta" => rt.size_delta = vec2(v),
                "anchoredPosition" => rt.anchored_position = vec2(v),
                "localScale" => rt.local_scale = vec2(v),
                other => panic!("rt.{other}"),
            }
        }
        let components = n.get("c").and_then(Value::as_array).into_iter().flatten().map(component).collect();
        let parent = usize::try_from(n["p"].as_i64().unwrap()).ok();
        let id = ui.add(parent, rt, components);
        ui.nodes[id].active_self = n.get("active").is_none_or(flag);
        if parent.is_none() {
            roots.push(id);
        }
    }
    for root in roots {
        ui.activate(root);
    }
    ui
}

/// `UguiKind.Pass`: one frame, then one record per node.
fn pass(ui: &mut Ui) -> Vec<String> {
    ui.frame();
    (0..ui.nodes.len())
        .map(|id| {
            let rt = &ui.nodes[id].rt;
            let r = ui.rect(id);
            let floats = [
                rt.anchored_position[0], rt.anchored_position[1], rt.size_delta[0], rt.size_delta[1], rt.anchor_min[0], rt.anchor_min[1], rt.anchor_max[0], rt.anchor_max[1],
                r.x, r.y, r.width, r.height,
                ui.get_min_width(id), ui.get_min_height(id), ui.get_preferred_width(id), ui.get_preferred_height(id), ui.get_flexible_width(id), ui.get_flexible_height(id),
            ];
            let mut s: String = floats.iter().map(|f| format!("{:08x}", f.to_bits())).collect();
            s.extend(ui.nodes[id].components.iter().map(|c| if c.enabled { '1' } else { '0' }));
            s
        })
        .collect()
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, Ui) {
    let mut ui = build(scenario);
    let mut post = vec![pass(&mut ui)];
    let list = |step: &'_ Value, key: &str| step.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    for step in scenario["steps"].as_array().unwrap() {
        for r in list(step, "rt") {
            let id = r[0].as_u64().unwrap() as usize;
            // One property per entry (UguiGen): a JSON object's key order never matters here.
            let (name, v) = r[1].as_object().unwrap().iter().next().unwrap();
            match name.as_str() {
                "sizeDelta" => ui.set_size_delta(id, vec2(v)),
                "pivot" => ui.set_pivot(id, vec2(v)),
                other => panic!("step rt.{other}"),
            }
        }
        for a in list(step, "active") {
            ui.set_active(a[0].as_u64().unwrap() as usize, int(&a[1]) != 0);
        }
        for e in list(step, "enabled") {
            ui.set_enabled(CompId { node: e[0].as_u64().unwrap() as usize, index: e[1].as_u64().unwrap() as usize }, int(&e[2]) != 0);
        }
        for s in list(step, "sibling") {
            ui.set_sibling_index(s[0].as_u64().unwrap() as usize, int(&s[1]));
        }
        for p in list(step, "parent") {
            ui.set_parent(p[0].as_u64().unwrap() as usize, usize::try_from(p[1].as_i64().unwrap()).ok());
        }
        for i in list(step, "dirty") {
            ui.mark_layout_for_rebuild(i.as_u64().unwrap() as usize);
        }
        post.push(pass(&mut ui));
    }
    (post, ui)
}

fn scaler_fields(scaler: &mut CanvasScaler, f: &Value) {
    for (name, v) in f.as_object().unwrap() {
        match name.as_str() {
            "m_UiScaleMode" => scaler.ui_scale_mode = [ScaleMode::ConstantPixelSize, ScaleMode::ScaleWithScreenSize, ScaleMode::ConstantPhysicalSize][int(v) as usize],
            "m_ReferencePixelsPerUnit" => scaler.reference_pixels_per_unit = float(v),
            "m_ScaleFactor" => scaler.scale_factor = float(v),
            "m_ReferenceResolution" => scaler.reference_resolution = xy(v),
            "m_ScreenMatchMode" => scaler.screen_match_mode = [ScreenMatchMode::MatchWidthOrHeight, ScreenMatchMode::Expand, ScreenMatchMode::Shrink][int(v) as usize],
            "m_MatchWidthOrHeight" => scaler.match_width_or_height = float(v),
            "m_PhysicalUnit" => scaler.physical_unit = [Unit::Centimeters, Unit::Millimeters, Unit::Inches, Unit::Points, Unit::Picas][int(v) as usize],
            "m_FallbackScreenDPI" => scaler.fallback_screen_dpi = float(v),
            "m_DefaultSpriteDPI" => scaler.default_sprite_dpi = float(v),
            "m_DynamicPixelsPerUnit" => scaler.dynamic_pixels_per_unit = float(v),
            // Editor-only state.
            "m_PresetInfoIsWorld" => {}
            _ => panic!("CanvasScaler has no field {name}"),
        }
    }
}

/// `ScalerKind.Run`: enable, a frame, then per step its changes and a frame.
pub fn replay_scaler(scenario: &Value) -> Vec<String> {
    let pre = &scenario["pre"];
    let mut canvas = Canvas { is_root_canvas: !pre.get("nested").is_some_and(flag), world_space: pre.get("world").is_some_and(flag), ..Canvas::default() };
    let screen = |canvas: &mut Canvas, e: &Value| {
        if let Some(s) = e.get("screen") {
            canvas.rendering_display_size = vec2(s);
        }
        if let Some(dpi) = e.get("dpi") {
            canvas.dpi = float(dpi);
        }
    };
    let snapshot = |canvas: &Canvas| format!("{:08x}{:08x}", canvas.scale_factor.to_bits(), canvas.reference_pixels_per_unit.to_bits());
    screen(&mut canvas, pre);
    let mut scaler = CanvasScaler::default();
    scaler_fields(&mut scaler, &pre["f"]);
    let mut enabled = true;
    scaler.on_enable(&mut canvas);
    let mut post = vec![snapshot(&canvas)];
    scaler.handle(&mut canvas);
    post.push(snapshot(&canvas));
    for step in scenario["steps"].as_array().unwrap() {
        screen(&mut canvas, step);
        if let Some(f) = step.get("f") {
            scaler_fields(&mut scaler, f);
        }
        if let Some(value) = step.get("enabled").map(flag)
            && value != enabled
        {
            enabled = value;
            if value { scaler.on_enable(&mut canvas) } else { scaler.on_disable(&mut canvas) }
        }
        if enabled {
            scaler.handle(&mut canvas);
        }
        post.push(snapshot(&canvas));
    }
    post
}
