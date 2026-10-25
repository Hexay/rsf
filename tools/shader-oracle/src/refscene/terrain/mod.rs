//! Terrain in the reference: the C#-set globals and textures vanilla's terrain shaders read
//! (`config`: TerrainConfig; `maps`: the dump's `.map`), so both `Rust/Standard Terrain` and
//! Terrain Blend prefabs render, and the terrain mesh drawn with its material's G-buffer pass.
//! Shore wetness is switched off (`_SHOREWETNESSLAYER_ON` needs the runtime shore vector map,
//! which rsf-game does not model either). README § Reference scenes.

mod config;
mod maps;

pub use config::SplatColors;

use super::globals::SceneGlobals;
use super::material::{self, Ctx, PassKind};
use super::texcache::TexCache;
use crate::assets::Res;
use crate::d3d::device::Dx;
use crate::d3d::pipeline::Geometry;
use crate::d3d::scene::SceneTargets;
use crate::scene::IDENTITY;
use fidelity::drawlist::DrawList;
use rsf_assets::{Resolver, SectionId};

const DROPPED_KEYWORDS: [&str; 1] = ["_SHOREWETNESSLAYER_ON"];

pub struct Terrain {
    geometry: Geometry,
    material: (SectionId, i64),
    pub summary: String,
}

/// Sets the terrain globals and textures from the dump's map; None when it drew no terrain.
pub fn setup<'a>(
    dx: &Dx,
    res: &'a Resolver<'a>,
    list: &DrawList,
    globals: &mut SceneGlobals,
    textures: &mut TexCache,
    colors: SplatColors,
) -> Res<Option<Terrain>> {
    let Some(path) = list.terrain_map.as_deref().filter(|_| list.terrain) else {
        return Ok(None);
    };
    let t = std::time::Instant::now();
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let map = rustmap_format::parse(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let heights = rsf_physics::Terrain::from_map(&map)?;
    let cfg = config::read(res, colors)?;
    for (name, v) in &cfg.globals {
        globals.set(name, vec![*v]);
    }
    layer_globals(res, &cfg, globals)?;
    let size = map.world.size as f32;
    let (pos, sz) = ([-size * 0.5, -500.0, -size * 0.5, 0.0], [size, 1000.0, size, 0.0]);
    let rcp = [1.0 / sz[0], 1.0 / sz[1], 1.0 / sz[2], 0.0];
    for (name, v) in [
        ("Terrain_Position", pos),
        ("Terrain_Size", sz),
        ("Terrain_RcpSize", rcp),
        ("Terrain_Global_Position", pos),
        ("Terrain_Global_Size", sz),
        ("Terrain_Global_RcpSize", rcp),
        ("_Terrain_HeightParams", [pos[1], sz[1], rcp[1], 0.0]),
    ] {
        globals.set(name, vec![v]);
    }
    // World-space terrain: the shaders subtract Terrain_Position after this transform.
    for name in ["Terrain_WorldToLocal", "Terrain_Global_WorldToLocal"] {
        globals.set(name, crate::values::mat(IDENTITY));
    }
    let m = maps::textures(&map, &heights)?;
    for (name, img) in [
        ("Terrain_Control0", &m.control0),
        ("Terrain_Control1", &m.control1),
        ("Terrain_Biome", &m.biome),
        ("Terrain_Alpha", &m.alpha),
        ("Terrain_Normal", &m.normal),
        ("Terrain_TextureArray0", &cfg.albedo),
        ("Terrain_TextureArray1", &cfg.normal),
        ("Terrain_AlbedoArray", &cfg.albedo),
        ("Terrain_NormalArray", &cfg.normal),
    ] {
        textures.set_global(dx, name, img)?;
    }
    let (vertices, indices) = maps::mesh(&map)?;
    let geometry = Geometry::new(dx, &vertices, &indices)?;
    let material = (cfg.material.section, cfg.material.object.path_id);
    Ok(Some(Terrain {
        geometry,
        material,
        summary: format!(
            "terrain {} m, {} triangles, splat colours {colors:?}, arrays {}x{}x{} ({:.1}s)",
            size,
            indices.len() / 3,
            cfg.albedo.width,
            cfg.albedo.height,
            cfg.albedo.layers,
            t.elapsed().as_secs_f64()
        ),
    }))
}

/// The terrain material's meld values republished as same-named globals, as the client's
/// TerrainTexturing does (Terrain Blend materials carry none); see research/il2cpp/terrain-meld.md.
fn layer_globals<'a>(
    res: &'a Resolver<'a>,
    cfg: &config::TerrainConfig<'_>,
    globals: &mut SceneGlobals,
) -> Res<()> {
    let m = crate::assets::material(res, cfg.material.section, cfg.material.object.path_id)?.material;
    let mut float = |name: String| {
        let f = m.float(&name).unwrap_or(0.0);
        globals.set(&name, vec![[f, 0.0, 0.0, 0.0]]);
    };
    for i in 0..8 {
        for p in ["Metallic", "Factor", "Falloff", "Smoothness", "SpecularReflectivity"] {
            float(format!("_Layer{i}_{p}"));
        }
    }
    float("_LayerFallback_Metallic".into());
    float("_LayerFallback_Smoothness".into());
    // Raw: SetGlobalColor uploads as given, unlike the material's own linearised copy.
    let albedo = m.color("_LayerFallback_Albedo").unwrap_or([0.0; 4]);
    globals.set("_LayerFallback_Albedo", vec![albedo]);
    Ok(())
}

impl Terrain {
    pub fn geometry(&self) -> &Geometry {
        &self.geometry
    }

    /// The terrain material's `ShadowCaster` pass (TerrainConfig.CastShadows is on).
    pub fn caster(&self, c: &mut Ctx<'_, '_>) -> Res<material::GMaterial> {
        let (id, path_id) = self.material;
        let mut m = material::load_without(c, id, path_id, PassKind::Caster, &DROPPED_KEYWORDS)?;
        m.set_object(c.dx, &IDENTITY);
        Ok(m)
    }
}

/// Draws the terrain's G-buffer pass; returns the material's shader name.
pub fn draw(c: &mut Ctx<'_, '_>, t: &SceneTargets, terrain: &Terrain) -> Res<String> {
    let (id, path_id) = terrain.material;
    let mut m = material::load_without(c, id, path_id, PassKind::GBuffer, &DROPPED_KEYWORDS)?;
    m.set_object(c.dx, &IDENTITY);
    let n = m.pass.targets.len().min(super::gbuffer::GBUFFER_TARGETS);
    t.draw(c.dx, &m.pass.program, &m.bind, &terrain.geometry, m.cull, &m.pass.targets[..n]);
    Ok(format!("{} | {}", m.shader, m.name))
}
