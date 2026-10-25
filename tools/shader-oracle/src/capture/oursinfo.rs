//! `oursinfo --drawlist <shot-dir>/passes/<scene>/drawlist.json [--out ours-info.json]`: resolves
//! each rsf-game draw's mesh and material against the client install so `fidelity drawmatch` can
//! key our draws by shader + geometry (docs/client/FIDELITY.md § Draw matching). No D3D: it reads
//! the material's shader name, colours and bound texture slots, and the submesh index count only.

use crate::assets::{self, Res};
use fidelity::drawlist::{AssetKey, DrawList};
use fidelity::oursinfo::{OursDraw, OursInfo};
use rsf_assets::shader;
use rsf_assets::typed::{self, Material};
use rsf_assets::{Located, Resolver};
use std::collections::HashMap;
use std::path::Path;

/// Resolved once per material: shader name, Color properties, bound texture slot names.
struct MatInfo {
    shader: String,
    name: String,
    colors: Vec<(String, [f32; 4])>,
    textures: Vec<String>,
}

fn material_info<'a>(res: &'a Resolver<'a>, key: &AssetKey) -> Res<MatInfo> {
    let id = res.cab(&key.cab).ok_or("material section not in the install")?;
    let fm = assets::material(res, id, key.path_id)?;
    let m: &Material<'_> = &fm.material;
    let shader = match res.resolve(fm.at, m.shader)? {
        Some(Located { section, object }) => shader::read(res.section(section)?, object)?.name,
        None => String::new(),
    };
    let mut textures: Vec<String> = m
        .tex_envs
        .iter()
        .filter(|(_, e)| !e.texture.is_null())
        .map(|(n, _)| n.to_string())
        .collect();
    textures.sort();
    textures.dedup();
    Ok(MatInfo {
        shader,
        name: m.name.to_string(),
        colors: m.colors.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
        textures,
    })
}

fn index_count(res: &Resolver<'_>, key: &AssetKey, submesh: u32) -> Option<u32> {
    let id = res.cab(&key.cab)?;
    let object = res.object(id, key.path_id).ok()??;
    let m: typed::Mesh = res
        .typed(Located {
            section: id,
            object,
        })
        .ok()?;
    m.submeshes.get(submesh as usize).map(|s| s.index_count)
}

pub fn run(drawlist: &Path, out: &Path) -> Res<bool> {
    let dir = drawlist.parent().unwrap_or(Path::new("."));
    let list = DrawList::read(dir)?;
    let scene = dir
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let lib = assets::open()?;
    let res = Resolver::new(&lib);

    let mut mats: HashMap<AssetKey, MatInfo> = HashMap::new();
    let mut counts: HashMap<(AssetKey, u32), u32> = HashMap::new();
    let mut draws = Vec::with_capacity(list.draws.len());
    for d in &list.draws {
        let mesh = &list.meshes[d.mesh as usize];
        let mkey = &list.materials[d.material as usize];
        if !mats.contains_key(mkey) {
            match material_info(&res, mkey) {
                Ok(mi) => {
                    mats.insert(mkey.clone(), mi);
                }
                Err(e) => eprintln!("oursinfo: material {}:{}: {e}", mkey.cab, mkey.path_id),
            }
        }
        let ckey = (mesh.mesh.clone(), mesh.submesh);
        let ic = *counts
            .entry(ckey)
            .or_insert_with(|| index_count(&res, &mesh.mesh, mesh.submesh).unwrap_or(0));
        let mi = mats.get(mkey);
        draws.push(OursDraw {
            world: d.world,
            kind: d.kind.clone(),
            shader: mi.map_or(String::new(), |m| m.shader.clone()),
            material: mi.map_or(String::new(), |m| m.name.clone()),
            mat_path_id: mkey.path_id,
            mesh_cab: mesh.mesh.cab.clone(),
            mesh_path_id: mesh.mesh.path_id,
            submesh: mesh.submesh,
            index_count: ic,
            colors: mi.map_or_else(Vec::new, |m| m.colors.clone()),
            textures: mi.map_or_else(Vec::new, |m| m.textures.clone()),
        });
    }
    let info = OursInfo {
        scene,
        camera: list.camera.clone(),
        draws,
        skipped: list.skipped,
        terrain: list.terrain,
        ocean: list.ocean.is_some(),
    };
    info.write(out)?;
    println!(
        "oursinfo: {} draws, {} materials resolved -> {}",
        info.draws.len(),
        mats.len(),
        out.display()
    );
    Ok(true)
}
