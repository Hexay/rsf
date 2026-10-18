//! The PhysX mesh raycast against the game's own answers: rust-seed-reversal's
//! `traces/25675327-raycast-oracle` (`probe/RaycastTrace.cs` run in a vanilla 25675327 server).
//! Every cast must agree bit for bit on hit/miss, distance, point and triangle.
//! Set `RSF_RAYCAST_TRACE` to the trace directory; it defaults to the sibling checkout.

use std::path::PathBuf;

use rsf_physics::mesh::{TriMesh, raycast_physx};
use rsf_physics::{Quat, Vec3, quat, v3};

const CAST: usize = 72;
const ANSWER: usize = 73;
const GROUPS: [&str; 4] = ["end", "rocks", "rocks-unit", "rocks-flat"];

struct Cast {
    mesh: usize,
    rotation: Quat,
    scale: Vec3,
    origin: Vec3,
    direction: Vec3,
    max: f32,
}

struct Answer {
    hit: Option<(f32, Vec3, i32)>,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
}

struct Reader<'a>(&'a [u8], usize);

impl Reader<'_> {
    fn i32(&mut self) -> i32 {
        let b = &self.0[self.1..self.1 + 4];
        self.1 += 4;
        i32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }
    fn f32(&mut self) -> f32 {
        f32::from_bits(self.i32() as u32)
    }
    fn v3(&mut self) -> Vec3 {
        v3(self.f32(), self.f32(), self.f32())
    }
    fn quat(&mut self) -> Quat {
        quat(self.f32(), self.f32(), self.f32(), self.f32())
    }
}

fn trace_dir() -> PathBuf {
    std::env::var_os("RSF_RAYCAST_TRACE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../rust-map-explorer/rust-seed-reversal/traces/25675327-raycast-oracle"
            ))
        })
}

#[test]
fn physx_mesh_raycast_is_bit_exact_against_the_game() {
    let dir = trace_dir();
    let (Ok(input), Ok(output)) = (
        std::fs::read(dir.join("ray-in.bin")),
        std::fs::read(dir.join("ray-out.bin")),
    ) else {
        eprintln!("skipped: no raycast trace at {}", dir.display());
        return;
    };
    let mut r = Reader(&input, 0);
    let mut meshes = Vec::new();
    for _ in 0..r.i32() {
        let vertices: Vec<Vec3> = (0..r.i32()).map(|_| r.v3()).collect();
        let indices: Vec<u32> = (0..r.i32()).map(|_| r.i32() as u32).collect();
        meshes.push(
            TriMesh::new(vertices, &indices).unwrap_or_else(|| panic!("mesh {}", meshes.len())),
        );
    }
    let mut casts = Vec::new();
    while r.1 + CAST <= input.len() {
        let mesh = r.i32() as usize;
        let (_position, rotation, scale) = (r.v3(), r.quat(), r.v3());
        casts.push(Cast {
            mesh,
            rotation,
            scale,
            origin: r.v3(),
            direction: r.v3(),
            max: r.f32(),
        });
    }
    assert_eq!(output.len(), casts.len() * ANSWER);
    let answers: Vec<Answer> = output
        .as_chunks::<ANSWER>()
        .0
        .iter()
        .map(|c| {
            let mut r = Reader(&c[1..], 0);
            let (distance, point, triangle) = (r.f32(), r.v3(), r.i32());
            let _barycentric = r.v3();
            Answer {
                hit: (c[0] == 1).then_some((distance, point, triangle)),
                position: r.v3(),
                rotation: r.quat(),
                scale: r.v3(),
            }
        })
        .collect();

    // Unity re-reads `PxMeshScale` from `lossyScale` only when `localScale` changes.
    let mut held = vec![(Vec3::ONE, Vec3::ONE); meshes.len()];
    let mut tally = [[0usize; 5]; 4]; // casts, both, hit/miss, distance off, point/triangle off
    for (cast, answer) in casts.iter().zip(&answers) {
        let (local, physx) = &mut held[cast.mesh];
        if cast.scale != *local {
            (*local, *physx) = (cast.scale, answer.scale);
        }
        let group = match cast.mesh {
            0 => 0,
            _ if cast.scale != Vec3::ONE => 1,
            _ if cast.rotation == Quat::IDENTITY => 3,
            _ => 2,
        };
        let t = &mut tally[group];
        t[0] += 1;
        let ours = raycast_physx(
            &meshes[cast.mesh],
            answer.position,
            answer.rotation,
            *physx,
            cast.origin,
            cast.direction,
            cast.max,
        );
        match (ours, answer.hit) {
            (Some(h), Some((distance, point, triangle))) => {
                t[1] += 1;
                t[3] += usize::from(h.distance.to_bits() != distance.to_bits());
                let bits = |v: Vec3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
                t[4] += usize::from(bits(h.point) != bits(point) || h.triangle as i32 != triangle);
            }
            (None, None) => {}
            _ => t[2] += 1,
        }
    }
    for (name, t) in GROUPS.iter().zip(&tally) {
        eprintln!(
            "{name:<10} casts {:>6} both {:>6} hit/miss {} distance-off {} point/triangle-off {}",
            t[0], t[1], t[2], t[3], t[4]
        );
    }
    for (name, t) in GROUPS.iter().zip(&tally) {
        assert!(t[1] > 0, "{name}: no hits scored");
        assert_eq!((t[2], t[3], t[4]), (0, 0, 0), "{name}");
    }
}
