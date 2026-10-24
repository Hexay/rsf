//! Vanilla's sun shadow in `reference`: every casting draw's `ShadowCaster` pass (the client's
//! DXBC, with Unity's caster bias constants) into a 4096² atlas of 2x2 cascade tiles, fitted as
//! rsf-game fitted them (drawlist `sun_shadow`), then the globals and buffers RRP's Directional
//! Lighting PS reads. Port notes: out/fidelity/shadows/SPEC.md (b), (d), (e).

use super::bind::View;
use super::camera::{M4, affine_inverse, mul};
use super::material::{self, Ctx, GMaterial, PassKind};
use super::mesh::Meshes;
use super::terrain::Terrain;
use crate::assets::Res;
use crate::d3d::pipeline::Geometry;
use crate::d3d::shadowmap::{Atlas, structured};
use crate::values;
use fidelity::drawlist::{Cascade, DrawList, SunShadow, world_matrix};
use std::collections::HashMap;

pub const KEYWORDS: [&str; 2] = ["_SHADOW_FILTER_HIGH", "_SOFT_CASCADE_BLEND"];
const ATLAS: u32 = 4096;
const TILE: u32 = 2048;
/// Pipeline asset / sun Light / NGSS_Directional values: SPEC (a).
const FILTER_TEXELS: f32 = 4.0;
const SHADOW_BIAS: f32 = 0.05;
const NORMAL_BIAS: f32 = 0.4;
const MAX_DISTANCE: f32 = 1000.0;
const DISTANCE_FADE: f32 = 0.1;
const CASCADE_FADE: f32 = 0.497;
const NGSS: [(&str, f32); 3] = [
    ("NGSS_PCSS_GLOBAL_SOFTNESS", 0.01),
    ("NGSS_PCSS_FILTER_DIR_MIN", 0.07),
    ("NGSS_PCSS_FILTER_DIR_MAX", 0.30),
];
/// NGSS's High disk table lives only in Facepunch's C#; read from the local decompile, never
/// copied into tracked files.
const DISKS_CS: &str =
    "out/decomp/renderpipeline/Rust.RenderPipeline.Runtime.Passes.Lighting/NGSSPoissonDisks.cs";

/// Global values by name, to set on the scene's globals.
pub type GlobalList = Vec<(String, Vec<[f32; 4]>)>;

#[derive(Default, Debug)]
pub struct Stats {
    pub casters: usize,
    pub drawn: usize,
    pub skipped: usize,
}

/// Rows of the light's axes (right, up, forward) from a Unity quaternion.
fn light_axes([x, y, z, w]: [f32; 4]) -> [[f32; 3]; 3] {
    let rot = |v: [f32; 3]| {
        let q = [x, y, z];
        let cross = |a: [f32; 3], b: [f32; 3]| {
            [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
        };
        let t = cross(q, v).map(|c| 2.0 * c);
        let u = cross(q, t);
        [0, 1, 2].map(|i| v[i] + w * t[i] + u[i])
    };
    [rot([1.0, 0.0, 0.0]), rot([0.0, 1.0, 0.0]), rot([0.0, 0.0, 1.0])]
}

/// The cascade's view (`worldToCameraMatrix`, -z forward) and Unity GL ortho projection.
fn view_and_gl_proj(c: &Cascade, axes: &[[f32; 3]; 3]) -> (M4, M4) {
    let [r, u, f] = *axes;
    let o = c.origin;
    let to_world = [
        [r[0], u[0], f[0], o[0]],
        [r[1], u[1], f[1], o[1]],
        [r[2], u[2], f[2], o[2]],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut view = affine_inverse(&to_world);
    view[2] = view[2].map(|v| -v);
    let (k, d) = (1.0 / c.radius, c.range);
    let gl = [
        [k, 0.0, 0.0, 0.0],
        [0.0, k, 0.0, 0.0],
        [0.0, 0.0, -2.0 / d, -1.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    (view, gl)
}

/// `GL.GetGPUProjectionMatrix(p, true)` for D3D11 reversed Z: y flipped, z_gl -1..1 -> 1..0.
fn gpu_proj(gl: &M4) -> M4 {
    let mut p = *gl;
    p[1] = gl[1].map(|v| -v);
    p[2] = [0, 1, 2, 3].map(|i| -0.5 * gl[2][i] + 0.5 * gl[3][i]);
    p
}

/// RRP's `ConvertToAtlasMatrix(P·V)` for tile `i`: xy -> atlas uv, z -> reversed depth.
fn atlas_matrix(gl_vp: &M4, i: usize) -> M4 {
    let (tx, ty) = ((i % 2) as f32, (i / 2) as f32);
    let t = [
        [0.25, 0.0, 0.0, 0.25 + 0.5 * tx],
        [0.0, 0.25, 0.0, 0.25 + 0.5 * ty],
        [0.0, 0.0, -0.5, 0.5],
        [0.0, 0.0, 0.0, 1.0],
    ];
    mul(&t, gl_vp)
}

fn disks(repo: &std::path::Path) -> Res<Vec<[f32; 4]>> {
    let text = std::fs::read_to_string(repo.join(DISKS_CS))
        .map_err(|e| format!("{DISKS_CS}: {e} (needs `task rsre` decompile of the client)"))?;
    let high = text.split("highQualityDisks").nth(1).ok_or("no highQualityDisks")?;
    let out: Vec<[f32; 4]> = high
        .split("new Vector2(")
        .skip(1)
        .take(32)
        .filter_map(|s| {
            let (a, rest) = s.split_once(',')?;
            let b = rest.split(')').next()?;
            let n = |v: &str| v.trim().trim_end_matches('f').parse::<f32>().ok();
            Some([n(a)?, n(b)?, 0.0, 0.0])
        })
        .collect();
    if out.len() != 32 {
        return Err(format!("{DISKS_CS}: {} High disks, want 32", out.len()).into());
    }
    Ok(out)
}

/// Caster-side globals set before the caster materials load (their buffers are filled once).
pub fn caster_globals(s: &SunShadow) -> GlobalList {
    let f = light_axes(s.light_rotation)[2];
    vec![
        ("_WorldSpaceLightPos0".into(), vec![[-f[0], -f[1], -f[2], 0.0]]),
        ("global_ViewModelFeetPosition".into(), vec![[0.0, -1e5, 0.0, 0.0]]),
    ]
}

/// Draws every caster into the atlas; returns the lighting pass's extra globals and views.
pub fn render(
    c: &mut Ctx<'_, '_>,
    list: &DrawList,
    s: &SunShadow,
    repo: &std::path::Path,
    ground: Option<&Terrain>,
) -> Res<(GlobalList, HashMap<String, View>, Stats)> {
    let atlas = Atlas::new(c.dx, ATLAS)?;
    let mut ground = ground.and_then(|g| match g.caster(c) {
        Ok(m) => Some((m, g.geometry())),
        Err(e) => {
            eprintln!("reference: terrain casts no shadow ({e})");
            None
        }
    });
    let axes = light_axes(s.light_rotation);
    let mut stats = Stats::default();
    let mut mats: HashMap<u32, Option<GMaterial>> = HashMap::new();
    let mut geos: HashMap<u32, Option<Geometry>> = HashMap::new();
    let mut meshes = Meshes::default();
    let mut cascades = Vec::new();
    let mut matrices = Vec::new();
    for (i, cas) in s.cascades.iter().enumerate().take(4) {
        let (view, gl) = view_and_gl_proj(cas, &axes);
        let vp = mul(&gpu_proj(&gl), &view);
        let filter = cas.texel * FILTER_TEXELS;
        let fields = [
            ("unity_MatrixVP", values::mat(vp)),
            (
                "unity_LightShadowBias",
                vec![[-2.0 * SHADOW_BIAS / cas.range, 1.0, NORMAL_BIAS * filter, 0.0]],
            ),
        ];
        for d in list.draws.iter().filter(|d| d.casts_shadows) {
            if i == 0 {
                stats.casters += 1;
            }
            let m = mats.entry(d.material).or_insert_with(|| {
                let key = &list.materials[d.material as usize];
                let id = c.res.cab(&key.cab)?;
                material::load(c, id, key.path_id, PassKind::Caster).ok()
            });
            let geo = geos.entry(d.mesh).or_insert_with(|| {
                let r = &list.meshes[d.mesh as usize];
                let data = meshes.get(c.res, &r.mesh)?;
                let idx = data.submeshes.get(r.submesh as usize).filter(|i| !i.is_empty())?;
                Geometry::new(c.dx, &data.vertices, idx).ok()
            });
            let (Some(m), Some(geo)) = (m, geo) else {
                stats.skipped += usize::from(i == 0);
                continue;
            };
            m.set_fields(c.dx, &fields);
            m.set_object(c.dx, &world_matrix(&d.world));
            let tile = ((i % 2) as u32, (i / 2) as u32);
            atlas.draw(c.dx, &m.pass.program, &m.bind, geo, m.cull, tile, TILE);
            stats.drawn += usize::from(i == 0);
        }
        if let Some((m, geo)) = &mut ground {
            m.set_fields(c.dx, &fields);
            let tile = ((i % 2) as u32, (i / 2) as u32);
            atlas.draw(c.dx, &m.pass.program, &m.bind, geo, m.cull, tile, TILE);
        }
        let r = cas.radius - filter;
        let sc = cas.sphere_centre;
        cascades.extend([sc[0], sc[1], sc[2], r * r, 1.0 / (r * r), filter, 0.0, 0.0]);
        matrices.extend(values::mat(atlas_matrix(&mul(&gl, &view), i)).into_iter().flatten());
    }
    let bytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let mut views = HashMap::new();
    views.insert("_DirectionalShadowAtlas".to_string(), atlas.srv.clone());
    views.insert(
        "_DirectionalShadowCascades".to_string(),
        structured(&c.dx.device, &bytes(&cascades), 32)?,
    );
    views.insert(
        "_DirectionalShadowMatrices".to_string(),
        structured(&c.dx.device, &bytes(&matrices), 64)?,
    );
    let size = atlas.size as f32;
    let mut globals: GlobalList = vec![
        ("_CascadeCount".into(), vec![[s.cascades.len().min(4) as f32, 0.0, 0.0, 0.0]]),
        ("_ShadowAtlasSize".into(), vec![[size, 1.0 / size, size, 1.0 / size]]),
        (
            "_ShadowDistanceFade".into(),
            vec![[
                1.0 / MAX_DISTANCE,
                1.0 / DISTANCE_FADE,
                1.0 / (1.0 - (1.0 - CASCADE_FADE).powi(2)),
                0.0,
            ]],
        ),
        ("_LightShadowData".into(), vec![[s.strength, 0.0, NORMAL_BIAS, 0.0]]),
        ("_NGSSPoissonDisks".into(), disks(repo)?),
        ("global_BlueNoiseRcpSize".into(), vec![[1.0, 0.0, 0.0, 0.0]]),
    ];
    globals.extend(NGSS.iter().map(|(n, v)| (n.to_string(), vec![[*v, 0.0, 0.0, 0.0]])));
    Ok((globals, views, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &M4, p: [f32; 3]) -> [f32; 4] {
        let v = [p[0], p[1], p[2], 1.0];
        [0, 1, 2, 3].map(|r| (0..4).map(|k| m[r][k] * v[k]).sum())
    }

    #[test]
    fn caster_depth_and_atlas_depth_agree() {
        // Sun shining straight down (+z rotated onto -y).
        let h = std::f32::consts::FRAC_PI_4;
        let s = [h.sin(), 0.0, 0.0, h.cos()];
        let axes = light_axes(s);
        assert!((axes[2][1] + 1.0).abs() < 1e-5, "{:?}", axes[2]);
        let cas = Cascade {
            sphere_centre: [0.0; 3],
            radius: 100.0,
            texel: 0.1,
            origin: [0.0, 100.2, 0.0],
            range: 200.2,
        };
        let (view, gl) = view_and_gl_proj(&cas, &axes);
        let caster = apply(&mul(&gpu_proj(&gl), &view), [10.0, 0.0, 0.0]);
        let atlas = apply(&atlas_matrix(&mul(&gl, &view), 3), [10.0, 0.0, 0.0]);
        let want = 1.0 - 100.2 / 200.2;
        assert!((caster[2] - want).abs() < 1e-5 && (atlas[2] - want).abs() < 1e-5);
        // Tile 3 is the lower-right quarter; x = +10 m sits right of its centre.
        assert!(atlas[0] > 0.75 && atlas[1] > 0.5 && atlas[1] < 1.0, "{atlas:?}");
    }
}
