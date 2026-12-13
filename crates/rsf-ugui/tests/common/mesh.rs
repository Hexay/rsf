//! uioracle's `mesh` scenarios (MeshGen / MeshKind): graphics' meshes from sprite and texture metric tables.

use rsf_ugui::*;
use serde_json::{Value, json};

use super::controls::hex;
use super::{apply, build, fields, flag, float, int, list, node, xy};

enum Kind {
    Canvas { reference_pixels_per_unit: f32 },
    Image(Image),
    RawImage(RawImage),
    Effect(MeshEffect),
}

struct Comp {
    kind: Kind,
    enabled: bool,
    /// `Graphic.color`
    color: Color,
}

fn vec4(v: &Value) -> [f32; 4] {
    [0, 1, 2, 3].map(|i| float(&v[i]))
}

fn color(v: &Value) -> Color {
    ["r", "g", "b", "a"].map(|channel| float(&v[channel]))
}

fn rect(v: &Value) -> Rect {
    Rect { x: float(&v["m_XMin"]), y: float(&v["m_YMin"]), width: float(&v["m_Width"]), height: float(&v["m_Height"]) }
}

fn asset<T: Clone>(table: &[T], v: &Value) -> Option<T> {
    usize::try_from(v.as_i64().unwrap()).ok().map(|i| table[i].clone())
}

fn image_type(v: &Value) -> ImageType {
    [ImageType::Simple, ImageType::Sliced, ImageType::Tiled, ImageType::Filled][int(v) as usize]
}

fn fill_method(v: &Value) -> FillMethod {
    [FillMethod::Horizontal, FillMethod::Vertical, FillMethod::Radial90, FillMethod::Radial180, FillMethod::Radial360][int(v) as usize]
}

struct Assets {
    textures: Vec<Texture>,
    sprites: Vec<Sprite>,
}

fn assets(pre: &Value) -> Assets {
    let textures: Vec<Texture> = pre["textures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| Texture { width: int(&t["size"][0]), height: int(&t["size"][1]), texel_size: [float(&t["texel"][0]), float(&t["texel"][1])], wrap_repeat: int(&t["wrap"]) == 0 })
        .collect();
    let sprites = pre["sprites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let r = vec4(&s["rect"]);
            Sprite {
                rect: Rect { x: r[0], y: r[1], width: r[2], height: r[3] },
                border: vec4(&s["border"]),
                pixels_per_unit: float(&s["ppu"]),
                texture: asset(&textures, &s["texture"]),
                packed: flag(&s["packed"]),
                outer_uv: vec4(&s["outer"]),
                inner_uv: vec4(&s["inner"]),
                padding: vec4(&s["padding"]),
            }
        })
        .collect();
    Assets { textures, sprites }
}

fn shadow(c: &Value) -> Shadow {
    let mut shadow = Shadow::default();
    for (name, v) in fields(c) {
        match name.as_str() {
            "m_EffectColor" => shadow.effect_color = color(v),
            "m_EffectDistance" => shadow.effect_distance = xy(v),
            "m_UseGraphicAlpha" => shadow.use_graphic_alpha = flag(v),
            _ => panic!("Shadow has no field {name}"),
        }
    }
    shadow
}

fn comp(c: &Value, assets: &Assets) -> Comp {
    let mut tint = [1.0; 4];
    let kind = match c["t"].as_str().unwrap() {
        "Canvas" => Kind::Canvas { reference_pixels_per_unit: c.get("set").map_or(100.0, |set| float(&set["referencePixelsPerUnit"])) },
        "Image" => {
            let mut image = Image::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_Color" => tint = color(v),
                    "m_Sprite" => image.sprite = asset(&assets.sprites, v),
                    "m_Type" => image.image_type = image_type(v),
                    "m_PreserveAspect" => image.preserve_aspect = flag(v),
                    "m_FillCenter" => image.fill_center = flag(v),
                    "m_FillMethod" => image.fill_method = fill_method(v),
                    "m_FillAmount" => image.fill_amount = float(v),
                    "m_FillClockwise" => image.fill_clockwise = flag(v),
                    "m_FillOrigin" => image.fill_origin = int(v),
                    "m_PixelsPerUnitMultiplier" => image.pixels_per_unit_multiplier = float(v),
                    "m_UseSpriteMesh" => assert!(!flag(v), "the sprite-mesh path is not ported"),
                    _ => panic!("Image has no field {name}"),
                }
            }
            Kind::Image(image)
        }
        "RawImage" => {
            let mut raw = RawImage::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_Color" => tint = color(v),
                    "m_Texture" => raw.texture = asset(&assets.textures, v),
                    "m_UVRect" => raw.uv_rect = rect(v),
                    _ => panic!("RawImage has no field {name}"),
                }
            }
            Kind::RawImage(raw)
        }
        "Shadow" => Kind::Effect(MeshEffect::Shadow(shadow(c))),
        "Outline" => Kind::Effect(MeshEffect::Outline(shadow(c))),
        "PositionAsUV1" => Kind::Effect(MeshEffect::PositionAsUv1),
        other => panic!("component {other}"),
    };
    Comp { kind, enabled: c.get("enabled").is_none_or(flag), color: tint }
}

/// `MeshKind`'s ops: property writes by C# name.
fn op(c: &mut Comp, member: &str, arg: &Value, assets: &Assets) {
    match (&mut c.kind, member) {
        (Kind::Image(_) | Kind::RawImage(_), "color") => c.color = color(arg),
        (Kind::Image(i), "fillAmount") => i.set_fill_amount(float(arg)),
        (Kind::Image(i), "fillMethod") => i.set_fill_method(fill_method(arg)),
        (Kind::Image(i), "fillOrigin") => i.fill_origin = int(arg),
        (Kind::Image(i), "fillClockwise") => i.fill_clockwise = flag(arg),
        (Kind::Image(i), "fillCenter") => i.fill_center = flag(arg),
        (Kind::Image(i), "type") => i.image_type = image_type(arg),
        (Kind::Image(i), "preserveAspect") => i.preserve_aspect = flag(arg),
        (Kind::Image(i), "pixelsPerUnitMultiplier") => i.set_pixels_per_unit_multiplier(float(arg)),
        (Kind::Image(i), "sprite") => i.sprite = asset(&assets.sprites, arg),
        (Kind::Image(i), "overrideSprite") => i.override_sprite = asset(&assets.sprites, arg),
        (Kind::RawImage(r), "uvRect") => r.set_uv_rect(rect(arg)),
        (Kind::RawImage(r), "texture") => r.texture = asset(&assets.textures, arg),
        (Kind::Effect(MeshEffect::Shadow(s) | MeshEffect::Outline(s)), "effectDistance") => s.set_effect_distance(xy(arg)),
        (Kind::Effect(MeshEffect::Shadow(s) | MeshEffect::Outline(s)), "effectColor") => s.effect_color = color(arg),
        (Kind::Effect(MeshEffect::Shadow(s) | MeshEffect::Outline(s)), "useGraphicAlpha") => s.use_graphic_alpha = flag(arg),
        (_, other) => panic!("op {other}"),
    }
}

/// `MeshKind.Mesh`
fn encode(vh: &VertexHelper) -> String {
    let floats = |v: &[f32]| v.iter().copied().map(hex).collect::<String>();
    let indices: Vec<String> = vh.indices.iter().map(i32::to_string).collect();
    let mut s = format!("{};{};P", vh.positions.len(), indices.join(","));
    s.extend(vh.positions.iter().map(|p| floats(p)));
    s += ";C";
    s.extend(vh.colors.iter().flatten().map(|b| format!("{b:02x}")));
    let mut stream = |tag: &str, values: Vec<&[f32]>, standard: Option<&[f32]>| {
        if standard.is_some_and(|d| values.iter().all(|v| floats(v) == floats(d))) {
            return;
        }
        s += &format!(";{tag}");
        s.extend(values.into_iter().map(floats));
    };
    stream("0", vh.uv0s.iter().map(|v| &v[..]).collect(), None);
    stream("1", vh.uv1s.iter().map(|v| &v[..]).collect(), Some(&[0.0; 4]));
    stream("2", vh.uv2s.iter().map(|v| &v[..]).collect(), Some(&[0.0; 4]));
    stream("3", vh.uv3s.iter().map(|v| &v[..]).collect(), Some(&[0.0; 4]));
    stream("N", vh.normals.iter().map(|v| &v[..]).collect(), Some(&[0.0, 0.0, -1.0]));
    stream("T", vh.tangents.iter().map(|v| &v[..]).collect(), Some(&[1.0, 0.0, 0.0, -1.0]));
    s
}

/// `Graphic.CacheCanvas`: the nearest enabled Canvas, the object's own first (every node is active here).
fn canvas(ui: &Ui, comps: &[Vec<Comp>], mut at: Option<NodeId>) -> Option<f32> {
    while let Some(n) = at {
        let found = comps[n].iter().find_map(|c| match c.kind {
            Kind::Canvas { reference_pixels_per_unit } if c.enabled => Some(reference_pixels_per_unit),
            _ => None,
        });
        if found.is_some() {
            return found;
        }
        at = ui.nodes[n].parent;
    }
    None
}

/// `MeshKind.Pass`; the flag: a mesh logged where the DLL (whose logging scenarios are dropped) did not.
fn pass(ui: &Ui, comps: &mut [Vec<Comp>]) -> (Vec<String>, bool) {
    let (mut record, mut logged) = (Vec::new(), false);
    for n in 0..comps.len() {
        let reference = canvas(ui, comps, Some(n));
        let effects: Vec<(MeshEffect, bool)> = comps[n].iter().filter_map(|c| if let Kind::Effect(e) = &c.kind { Some((e.clone(), c.enabled)) } else { None }).collect();
        let modifiers: Vec<(&MeshEffect, bool)> = effects.iter().map(|(e, active)| (e, *active)).collect();
        for c in &mut comps[n] {
            let g = GraphicGeometry { rect: ui.rect(n), pixel_adjusted_rect: ui.rect(n), pivot: ui.nodes[n].rt.pivot, color: c.color, canvas_reference_pixels_per_unit: reference };
            let mut vh = VertexHelper::default();
            match &mut c.kind {
                Kind::Image(image) => {
                    logged |= do_mesh_generation(MeshSource::Image(image), &g, &modifiers, &mut vh);
                    record.push(encode(&vh));
                    let size = [0, 1].map(|axis| hex(image.preferred_size(axis, reference)));
                    let per_unit = hex(image.pixels_per_unit(reference));
                    record.push(format!("{}{}{per_unit}{}{}{}{}", size[0], size[1], hex(image.fill_amount), hex(image.pixels_per_unit_multiplier), u8::from(image.has_border()), image.fill_origin));
                }
                Kind::RawImage(raw) => {
                    do_mesh_generation(MeshSource::RawImage(raw), &g, &modifiers, &mut vh);
                    record.push(encode(&vh));
                }
                Kind::Effect(MeshEffect::Shadow(s) | MeshEffect::Outline(s)) => record.push(hex(s.effect_distance[0]) + &hex(s.effect_distance[1])),
                Kind::Effect(MeshEffect::PositionAsUv1) | Kind::Canvas { .. } => {}
            }
        }
    }
    (record, logged)
}

/// The first record that differs, down to the stream (`;`-separated) and the character in it.
pub fn difference(want: &Value, got: &[Vec<String>]) -> Option<String> {
    for (p, (want_pass, got_pass)) in want.as_array().unwrap().iter().zip(got).enumerate() {
        let want_pass = want_pass.as_array().unwrap();
        if want_pass.len() != got_pass.len() {
            return Some(format!("pass {p}: vanilla has {} records, ours {}", want_pass.len(), got_pass.len()));
        }
        for (n, (w, g)) in want_pass.iter().zip(got_pass).enumerate() {
            let w = w.as_str().unwrap();
            if w == g {
                continue;
            }
            let (ws, gs): (Vec<&str>, Vec<&str>) = (w.split(';').collect(), g.split(';').collect());
            let Some(part) = (0..ws.len().min(gs.len())).find(|&i| ws[i] != gs[i]) else {
                return Some(format!("pass {p} record {n}: vanilla has {} streams, ours {}", ws.len(), gs.len()));
            };
            let at = ws[part].bytes().zip(gs[part].bytes()).position(|(a, b)| a != b).unwrap_or(0);
            let cut = |s: &str| s[at.saturating_sub(at % 8).min(s.len())..].chars().take(40).collect::<String>();
            return Some(format!("pass {p} record {n} stream {part} at {at} (of {} / {}): vanilla {} ours {}", ws[part].len(), gs[part].len(), cut(ws[part]), cut(gs[part])));
        }
    }
    None
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, bool) {
    let assets = assets(&scenario["pre"]);
    let mut bare = scenario.clone();
    let mut comps: Vec<Vec<Comp>> = Vec::new();
    for n in bare["pre"]["nodes"].as_array_mut().unwrap() {
        let declared = n.as_object_mut().unwrap().remove("c").unwrap();
        comps.push(declared.as_array().unwrap().iter().map(|c| comp(c, &assets)).collect());
    }
    let mut ui = build(&bare);
    let (first, mut logged) = pass(&ui, &mut comps);
    let mut post = vec![first];
    for step in scenario["steps"].as_array().unwrap() {
        apply(&mut ui, &json!({ "rt": list(step, "rt") }));
        for e in list(step, "enabled") {
            comps[node(&e[0])][node(&e[1])].enabled = int(&e[2]) != 0;
        }
        for o in list(step, "ops") {
            op(&mut comps[node(&o[0])][node(&o[1])], o[2].as_str().unwrap(), &o[3], &assets);
        }
        let (record, step_logged) = pass(&ui, &mut comps);
        logged |= step_logged;
        post.push(record);
    }
    (post, logged)
}
