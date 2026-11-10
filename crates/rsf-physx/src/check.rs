//! Checks a `world@` case's dumped geometry (DropWorld.cs) against what the server builds from
//! the `.map` and colliders.bin, before any stepping.

use rsf_physics::{ColliderRef, Geom, QueryFilter, v3};

use crate::oracle::{Case, hex};
use crate::statics::WorldSrc;

fn bits(v: &[f32]) -> Vec<String> {
    v.iter().map(|f| format!("{:08x}", f.to_bits())).collect()
}

pub fn world(case: &Case, src: &WorldSrc) {
    let Some(s) = &case.surface else { return };
    println!("  surface {} {:?} layer {} at {:?} n {:?}; {} near", s.kind, s.name, s.layer, s.point, s.normal, case.near.len());
    for (kind, name, layer, b) in &case.near {
        println!("    near {kind} {name} layer {layer} {:?}..{:?}", &b[..3], &b[3..]);
    }
    let ray = src.physics.raycast(v3(s.point[0], 1000.0, s.point[2]), v3(0.0, -1.0, 0.0), 2000.0, &QueryFilter::mask(!0));
    match &ray {
        Some(h) => {
            let p = [h.point.x, h.point.y, h.point.z];
            let same = bits(&p) == bits(&s.point);
            println!("  ours hit {:?} layer {:?} at {:?} ({})", h.collider, h.layer, p, if same { "bit-exact" } else { "differs" });
        }
        None => println!("  ours: no hit under the drop"),
    }
    entities(case, src);
    if let Some(t) = &case.terrain {
        terrain(t, src);
    }
    if let (Some(c), Some(h)) = (&case.surface_collider, &ray) {
        let ColliderRef::Static(i) = h.collider else { return };
        let Some(Geom::Mesh { mesh, position, rotation, scale, convex }) = src.physics.static_collider(i).map(|c| &c.geom) else {
            println!("  ours hit static {i}, not a mesh");
            return;
        };
        println!("  vanilla pose {:?} {:?} lossy {:?} params {:?}", bits(&c.rel_p), bits(&c.rel_q), bits(&c.lossy), &c.params[..3.min(c.params.len())]);
        println!(
            "  ours    pose {:?} {:?} scale {:?} convex {convex} verts {} tris {}",
            bits(&[position.x, position.y, position.z]),
            bits(&[rotation.x, rotation.y, rotation.z, rotation.w]),
            bits(&[scale.x, scale.y, scale.z]),
            mesh.vertices().len(),
            mesh.triangle_count()
        );
        let n: usize = c.params.get(3).and_then(|w| w.parse().ok()).unwrap_or(0);
        let theirs: Vec<f32> = c.params.iter().skip(4).take(n * 3).filter_map(|w| hex(w).ok()).collect();
        let ours: Vec<f32> = mesh.vertices().iter().flat_map(|v| [v.x, v.y, v.z]).collect();
        let same = theirs.len() == ours.len() && theirs.iter().zip(&ours).all(|(a, b)| a.to_bits() == b.to_bits());
        println!("  mesh vertices: vanilla {n}, bit-equal to ours: {same}");
    }
}

const DEFAULT_MAT: [f32; 5] = [0.6, 0.6, 0.0, 0.0, 0.0];

/// Each dumped entity collider against the same entity's colliders instantiated from the library.
pub fn entities(case: &Case, src: &WorldSrc) {
    for (o, c) in &case.ncol {
        let Some(o) = o else { continue };
        let Some(&id) = src.ids.get(&o.prefab.to_lowercase()) else { continue };
        let parts = src.lib.placed_parts(id, v3(o.p[0], o.p[1], o.p[2]), rsf_physics::quat(o.q[0], o.q[1], o.q[2], o.q[3]), v3(o.scale[0], o.scale[1], o.scale[2]));
        let Some(pp) = parts.iter().find(|pp| u32::from(pp.part.layer) == c.layer && (pp.position.x - c.rel_p[0]).abs() < 1e-3) else {
            println!("    entity {} {}: no part of ours at its collider", o.prefab, c.kind);
            continue;
        };
        let (p, q, s) = (pp.position, pp.rotation, pp.lossy);
        let eq = |a: &[f32], b: &[f32]| bits(a) == bits(b);
        let verts = match &pp.geom {
            Geom::Mesh { mesh, .. } => {
                let n: usize = c.params.get(3).and_then(|w| w.parse().ok()).unwrap_or(0);
                let theirs: Vec<f32> = c.params.iter().skip(4).take(n * 3).filter_map(|w| hex(w).ok()).collect();
                let ours: Vec<f32> = mesh.vertices().iter().flat_map(|v| [v.x, v.y, v.z]).collect();
                let tris: Vec<u32> = (0..mesh.triangle_count() as u32).flat_map(|t| mesh.triangle_indices(t)).collect();
                let their_tris: Vec<u32> = c.params.iter().skip(5 + n * 3).filter_map(|w| w.parse().ok()).collect();
                format!(
                    " verts {}/{} equal {} tris {}/{} equal {} co {}",
                    ours.len() / 3,
                    n,
                    eq(&ours, &theirs),
                    tris.len() / 3,
                    their_tris.len() / 3,
                    tris == their_tris,
                    c.contact_offset
                )
            }
            _ => String::new(),
        };
        println!(
            "    entity {} {}: position {} rotation {} lossy {} (ours {:?} vanilla {:?}) material {}{verts}",
            o.prefab.rsplit('/').next().unwrap_or_default(),
            c.kind,
            eq(&[p.x, p.y, p.z], &c.rel_p),
            eq(&[q.x, q.y, q.z, q.w], &c.rel_q),
            eq(&[s.x, s.y, s.z], &c.lossy),
            bits(&[s.x, s.y, s.z]),
            bits(&c.lossy),
            pp.material.map(crate::statics::baked).unwrap_or(DEFAULT_MAT) == c.material.unwrap_or(DEFAULT_MAT)
        );
    }
}

fn terrain(t: &crate::oracle::TerrainDump, src: &WorldSrc) {
    let raw = src.map.layer("terrain").unwrap_or_default();
    let res = ((raw.len() / 2) as f64).sqrt() as u32;
    println!("  terrain pos {:?} size {:?} res {} (map {res}) co {} mat {:?}", t.position, t.size, t.res, t.contact_offset, t.material);
    let (mut n, mut exact, mut holes) = (0, 0, 0);
    for j in 0..t.h {
        for i in 0..t.w {
            let (x, z) = (t.x0 + i, t.z0 + j);
            let k = ((z * res + x) * 2) as usize;
            let short = i16::from_le_bytes([raw[k], raw[k + 1]]);
            let theirs = t.heights[(j * t.w + i) as usize];
            n += 1;
            if (short as f32 / 32766.0).to_bits() == theirs.to_bits() {
                exact += 1;
            } else if n - exact <= 3 {
                println!("    sample ({x},{z}): vanilla {theirs} ({:.2} × 32766), map {short}", theirs * 32766.0);
            }
        }
    }
    holes += t.solid.iter().filter(|s| !**s).count();
    println!("  patch {}x{} at ({},{}): {exact}/{n} samples = map short / 32766; {holes} hole cells", t.w, t.h, t.x0, t.z0);
}
