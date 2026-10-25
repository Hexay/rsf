//! The foliage set the client grows on procedural maps: every `FoliageSpawn` in the
//! "Procedural Map" scene names a `FoliagePlacement` asset (rules, material, three LOD meshes).
//! Read from the player's install; the materials' Core/Foliage (grass) and Rust/Standard (splat
//! rocks) inputs are reduced to what `assets/shaders/rust_grass.wesl` uses.

use super::rules::{Filter, Rule};
use crate::assets::AssetDb;
use crate::material::{base_color_multiplier, srgb_to_linear};
use fidelity::drawlist::AssetKey;
use rsf_assets::object::{AssetRef, Value};
use rsf_assets::serialized::CLASS_MONOBEHAVIOUR;
use rsf_assets::typed::Material;
use rsf_assets::{Located, SectionId, behaviour, shader};

/// The scene whose shared assets hold the procedural map's `FoliageSpawn` list.
const SCENE: &str = "BuildPlayer-Procedural Map.sharedAssets";

pub struct PlacementDef {
    pub name: String,
    pub rule: Rule,
    /// Index into the material list.
    pub material: usize,
    /// mesh0..2 (LOD by distance); a missing one repeats the previous.
    pub meshes: [Located<'static>; 3],
    pub keys: GrassKeys,
}

/// Install identity of a placement's material and LOD meshes (`--dump-passes` draw list).
#[derive(Debug, Clone)]
pub struct GrassKeys {
    pub material: AssetKey,
    pub meshes: [AssetKey; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Core/Foliage: cutout, translucency map, two-sided.
    Foliage,
    /// Rust/Standard (splat rocks): opaque, metallic/gloss map, biome-layer tint.
    Standard,
}

pub struct MaterialDef {
    pub name: String,
    pub kind: Kind,
    /// Albedo, normal, and the translucency (foliage) or metallic/gloss (standard) map.
    pub textures: [Option<Located<'static>>; 3],
    /// Linear albedo multiplier.
    pub tint: [f32; 3],
    /// Core/Foliage `_TintEnabled`: per-instance blend of `_TintColor1/2` (linear).
    pub tint_range: Option<([f32; 3], [f32; 3])>,
    /// `_BiomeLayer_TintSplatIndex` (standard): albedo times that splat's biome colour.
    pub biome_splat: Option<usize>,
    /// x clip, y normal scale, z roughness (foliage) / gloss (standard), w specular / metallic.
    pub surface: [f32; 4],
    /// x occlusion strength, y edge-mask contrast, z translucency strength, w `_TwoSided`.
    pub shading: [f32; 4],
    /// x height-bend amplitude, y height-bend frequency, z flutter frequency, w branch amplitude.
    pub wind: [f32; 4],
}

fn f(v: &Value<'_>, k: &str) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn i(v: &Value<'_>, k: &str) -> i32 {
    v.get(k).and_then(Value::as_i64).unwrap_or(-1) as i32
}

/// The client's IL2CPP `string.GetHashCode` (legacy non-randomized, two interleaved djb2 lanes
/// over UTF-16 units; read from GameAssembly 26140533).
fn dotnet_string_hash(s: &str) -> u32 {
    let (mut h1, mut h2) = (5381u32, 5381u32);
    let units: Vec<u16> = s.encode_utf16().collect();
    for pair in units.chunks(2) {
        h1 = h1.wrapping_mul(33) ^ pair[0] as u32;
        if let Some(&c) = pair.get(1) {
            h2 = h2.wrapping_mul(33) ^ c as u32;
        }
    }
    h1.wrapping_add(h2.wrapping_mul(1_566_083_941))
}

/// `FoliagePlacement.baseSeed`: `FoliageSpawn.Awake` sets it to Thomas Wang's hash of the
/// asset name's `GetHashCode` (client 26140533; the other writers in the binary are unreferenced).
fn name_seed(name: &str) -> u32 {
    let mut k = dotnet_string_hash(name);
    k = (k ^ 61) ^ (k >> 16);
    k = k.wrapping_mul(9);
    k ^= k >> 4;
    k = k.wrapping_mul(0x27d4_eb2d);
    k ^ (k >> 15)
}

fn rule(v: &Value<'_>, name: &str) -> Option<Rule> {
    let filt = v.get("Filter")?;
    let range = v.get("Range")?;
    Some(Rule {
        filter: Filter {
            splat: i(filt, "SplatType"),
            biome: i(filt, "BiomeType"),
            topology_any: i(filt, "TopologyAny"),
            topology_all: i(filt, "TopologyAll").max(0),
            topology_not: i(filt, "TopologyNot").max(0),
        },
        density: f(v, "Density"),
        height_offset: f(v, "HeightOffset"),
        cutoff: f(v, "FilterCutoff"),
        fade: f(v, "FilterFade"),
        filter_scaling: f(v, "FilterScaling"),
        random_scaling: f(v, "RandomScaling"),
        range: (f(range, "x"), f(range, "y")),
        range_fade: f(v, "RangeFade"),
        distance_scaling: f(v, "DistanceScaling"),
        seed: name_seed(name),
    })
}

fn resolve(db: AssetDb, from: SectionId, v: Option<&Value<'_>>) -> Option<Located<'static>> {
    let r: AssetRef = v?.as_asset_ref()?;
    db.res.resolve(from, r).ok().flatten()
}

fn lin(c: [f32; 4]) -> [f32; 3] {
    [c[0], c[1], c[2]].map(srgb_to_linear)
}

fn material_def(db: AssetDb, at: Located<'static>) -> Option<MaterialDef> {
    let m: Material = db.res.typed(at).ok()?;
    let sh = db.res.resolve(at.section, m.shader).ok()??;
    let shader_name = shader::read(db.res.section(sh.section).ok()?, sh.object)
        .ok()?
        .name;
    let kind = if shader_name == "Core/Foliage" {
        Kind::Foliage
    } else {
        Kind::Standard
    };
    let tex = |slot: &str| {
        let t = m.texture(slot)?;
        db.res.resolve(at.section, t.texture).ok().flatten()
    };
    let keyword = |k: &str| m.valid_keywords.iter().any(|w| w == k);
    let fl = |k: &str, d: f32| m.float(k).unwrap_or(d);
    let def = match kind {
        Kind::Foliage => MaterialDef {
            name: m.name.to_string(),
            kind,
            textures: [
                tex("_BaseColorMap"),
                tex("_NormalMap"),
                tex("_TranslucencyMap"),
            ],
            tint: m
                .color("_BaseColor")
                .map_or([1.0; 3], |c| [c[0], c[1], c[2]].map(base_color_multiplier)),
            // Mask source BLACK = the `_TintBase` pair alone (Core/Foliage PS); TEXTURE's mask
            // lerp toward `_TintColor` is not modelled.
            tint_range: keyword("_TINTENABLED_ON").then(|| {
                let c = |k: &str| lin(m.color(k).unwrap_or([1.0; 4]));
                if keyword("_TINTMASKSOURCE_BLACK") {
                    (c("_TintBase1"), c("_TintBase2"))
                } else {
                    (c("_TintColor1"), c("_TintColor2"))
                }
            }),
            biome_splat: None,
            surface: [
                fl("_OpacityMaskClip", 0.5),
                fl("_NormalScale", 1.0),
                fl("_Roughness", 1.0),
                fl("_Specular", 0.01),
            ],
            shading: [
                fl("_VertexOcclusionStrength", 0.0),
                fl("_EdgeMaskContrast", 1.0),
                m.color("_Translucency")
                    .map_or(0.0, |c| (c[0] + c[1] + c[2]) / 3.0),
                fl("_TwoSided", 0.0),
            ],
            wind: [
                fl("_WindHeightBendAmplitude", 0.0) * fl("_WindEnabled", 0.0),
                fl("_WindHeightBendFrequency", 0.0),
                fl("_WindFlutterFrequency", 0.0),
                fl("_WindBranchAmplitude", 0.0) * fl("_WindEnabled", 0.0),
            ],
        },
        Kind::Standard => MaterialDef {
            name: m.name.to_string(),
            kind,
            textures: [tex("_MainTex"), tex("_BumpMap"), tex("_MetallicGlossMap")],
            tint: lin(m.color("_Color").unwrap_or([1.0; 4])),
            tint_range: None,
            biome_splat: keyword("_BIOMELAYER_ON")
                .then(|| fl("_BiomeLayer_TintSplatIndex", -1.0))
                .filter(|&s| (0.0..8.0).contains(&s))
                .map(|s| s as usize),
            surface: [
                0.0,
                fl("_BumpScale", 1.0),
                fl("_Glossiness", 0.5),
                fl("_Metallic", 0.0),
            ],
            shading: [0.0; 4],
            wind: [0.0; 4],
        },
    };
    Some(def)
}

/// The procedural map's placements and their materials; empty when the scene isn't found.
pub fn read_placements(db: AssetDb) -> (Vec<PlacementDef>, Vec<MaterialDef>, Vec<String>) {
    let mut warnings = Vec::new();
    let (mut placements, mut materials) = (Vec::new(), Vec::<MaterialDef>::new());
    let mut material_at: Vec<(SectionId, i64)> = Vec::new();
    let res = db.res;
    let Some(id) = res.ids().find(|&id| res.name(id) == SCENE) else {
        warnings.push(format!("no {SCENE} section"));
        return (placements, materials, warnings);
    };
    let Ok(s) = res.section(id) else {
        return (placements, materials, warnings);
    };
    for o in
        s.sf.objects
            .iter()
            .filter(|o| o.class_id == CLASS_MONOBEHAVIOUR)
    {
        let at = Located {
            section: id,
            object: o,
        };
        let Ok(Some(b)) = behaviour::behaviour(res, at) else {
            continue;
        };
        if b.script != "FoliageSpawn" {
            continue;
        }
        let Some(p) = behaviour::fields(res, at)
            .ok()
            .and_then(|v| resolve(db, id, v.get("Placement")))
        else {
            continue;
        };
        let Ok(v) = behaviour::fields(res, p) else {
            continue;
        };
        let name = v
            .get("m_Name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        let meshes: Vec<Option<Located<'static>>> = ["mesh0", "mesh1", "mesh2"]
            .iter()
            .map(|k| resolve(db, p.section, v.get(k)))
            .collect();
        let (Some(rule), Some(m0), Some(mat)) = (
            rule(&v, &name),
            meshes[0],
            resolve(db, p.section, v.get("material")),
        ) else {
            warnings.push(format!("placement {name}: missing rule, mesh0 or material"));
            continue;
        };
        let m1 = meshes[1].unwrap_or(m0);
        let lods = [m0, m1, meshes[2].unwrap_or(m1)];
        let akey = |at: Located<'_>| AssetKey {
            cab: res.name(at.section).to_string(),
            path_id: at.object.path_id,
        };
        let keys = GrassKeys {
            material: akey(mat),
            meshes: lods.map(akey),
        };
        let key = (mat.section, mat.object.path_id);
        let material = match material_at.iter().position(|k| *k == key) {
            Some(i) => i,
            None => match material_def(db, mat) {
                Some(d) => {
                    material_at.push(key);
                    materials.push(d);
                    materials.len() - 1
                }
                None => {
                    warnings.push(format!("placement {name}: material unreadable"));
                    continue;
                }
            },
        };
        placements.push(PlacementDef {
            name,
            rule,
            material,
            meshes: lods,
            keys,
        });
    }
    (placements, materials, warnings)
}
