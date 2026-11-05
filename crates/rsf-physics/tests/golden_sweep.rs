//! The PhysX-exact mesh sphere sweep (`mesh::sweep_sphere_physx`) against PhysX 4.1 itself:
//! answers of `sweepCapsule_MeshGeom_BV4`'s sphere path built from the PhysX source (SSE2, no
//! FMA; docs/physics/PHYSICS.md § Sphere sweeps), one per kind of contact, and a vanilla
//! Ballista's mount-anchor cast onto a foundation (hunt-7 s12, equal to the game's probe).
//! Lines: hex f32 bits, as `rsf-physics sweep-check` reads and writes them.

use rsf_physics::mesh::{TriMesh, sweep_sphere_physx};
use rsf_physics::{Vec3, quat, v3};

const CASES: &[(&str, &str)] = &[
    // miss
    ("bea484c4 4003a629 3ee859ae 3d4ccccd 00000000 bf800000 00000000 40229760 00000000 00000000 00000000 3f5d7b5e 3ed8c930 be36df0b 3e4da025 2 c0082647 bf32c3e6 c0082647 c0082647 bf32c3e6 40082647 40082647 bf32c3e6 40082647 c0082647 bf32c3e6 c0082647 40082647 bf32c3e6 40082647 40082647 bf32c3e6 c0082647", "0"),
    // edge
    ("44252bd1 41c592f0 433213f3 3d4ccccd 00000000 bf800000 00000000 401532ef 4424fec6 41a83817 43340b6c 3badadf1 3f0f6bd2 3dec8076 bf51fa41 3 bf90d96c 3f3e12eb 3f2efb3b bf8585bf 3fdf8635 3f152cd6 bf01fa3d 3ec2a89f 40223812 3f20c657 becf99ed 3fcb1458 bf147572 bd93366f 3ececded c001d707 beb1a789 bf1e0625 c0041528 3fefa645 bf921264 c020679b 3fa0389f bf927803 bf90d371 3c75ecba bf909ad2", "1 3fefd9b4 44252b23 41b6771a 43320806 3e59769d 3e97207a 3f6e79b4 2"),
    // edge
    ("c3e20bf8 41894a39 c40f58ab 3e4ccccd 00000000 bf800000 00000000 3fe6920f c3e1e238 417cf41e c40f73c4 bd76d98d 3f7680a5 3e7dd48f bdb43e4c 2 bfcfb768 3f3b750b bfcfb768 bfcfb768 3f3b750b 3fcfb768 3fcfb768 3f3b750b 3fcfb768 bfcfb768 3f3b750b bfcfb768 3fcfb768 3f3b750b 3fcfb768 3fcfb768 3f3b750b bfcfb768", "1 3f0b68cd c3e20a1d 41838aa5 c40f5eea bd946e9e 3f5eaeac 3ef9d5ab 1"),
    // edge
    ("c3accd9b 417bb571 c3c6adcd 3dcccccd 00000000 bf800000 00000000 407a6625 c3acaddd 415efd6f c3c6be10 3f08f44f 3eb8ce55 bed4478e 3f243e0b 2 bf51378f be2cde56 bf51378f bf51378f be2cde56 3f51378f 3f51378f be2cde56 3f51378f bf51378f be2cde56 bf51378f 3f51378f be2cde56 3f51378f 3f51378f be2cde56 bf51378f", "1 3f5fd5a8 c3acd559 416c76d8 c3c6af90 3f1ada0e 3f48c96b 3e0cf1df 1"),
    // ident
    ("3f2ed90a 3e2d4011 bef61534 3e4ccccd 00000000 bf800000 00000000 400e9089 00000000 00000000 00000000 00000000 00000000 00000000 3f800000 2 bf902587 bf4b6e21 bf902587 bf902587 bf4b6e21 3f902587 3f902587 bf4b6e21 3f902587 bf902587 bf4b6e21 bf902587 3f902587 bf4b6e21 3f902587 3f902587 bf4b6e21 bf902587", "1 3f438af2 3f2ed909 bf4b6e21 bef61536 34a00001 3f800000 34a00001 1"),
    // flat-rot
    ("c31f7b8e 41f30423 42ec852a 3dcccccd 00000000 bf800000 00000000 4056c22c c31e91f3 41ea5983 42ecf9ad 00000000 00000000 00000000 3f800000 2 bffe4f81 be91b3ee bffe4f81 bffe4f81 be91b3ee 3ffe4f81 3ffe4f81 be91b3ee 3ffe4f81 bffe4f81 be91b3ee bffe4f81 3ffe4f81 be91b3ee 3ffe4f81 3ffe4f81 be91b3ee bffe4f81", "1 3fa24a2f c31f7b8e 41e812b3 42ec852a 00000000 3f800000 00000000 0"),
    // flat-rot
    ("424fcc67 41e4cbd8 43880b50 3d4ccccd 00000000 bf800000 00000000 40216eb1 424b77ca 41d3de56 43878741 00000000 00000000 00000000 3f800000 2 c016cac9 3f617611 c016cac9 c016cac9 3f617611 4016cac9 4016cac9 3f617611 4016cac9 c016cac9 3f617611 c016cac9 4016cac9 3f617611 4016cac9 4016cac9 3f617611 c016cac9", "1 3f97b6b3 424fcc67 41daea07 43880b50 00000000 3f800000 00000000 1"),
    // tilted-dir
    ("c3cd4400 4269057e c4196859 3f000000 3d479a18 bf6260db 3eedc436 4047c690 c3cdbd33 42681703 c4193522 3e7c1338 3ee243e6 3da5d62f bf5bdab6 2 c0254b72 3d827ae7 c0254b72 c0254b72 3d827ae7 40254b72 40254b72 3d827ae7 40254b72 c0254b72 3d827ae7 c0254b72 40254b72 3d827ae7 40254b72 40254b72 3d827ae7 c0254b72", "1 3e9038bc c3cd5911 42664b2e c41954bd 3eb6985a 3f5d9fed beb3d059 1"),
    // tilted-dir
    ("43bf212e 4011be48 43d0359d 3d4ccccd 3f2b1e14 bf0326eb bf0a093b 3f8fec2c 43bf04f1 3f829c50 43cfd074 00000000 00000000 00000000 3f800000 2 bfb47113 3f4c1872 bfb47113 bfb47113 3f4c1872 3fb47113 3fb47113 3f4c1872 3fb47113 bfb47113 3f4c1872 bfb47113 3fb47113 3f4c1872 3fb47113 3fb47113 3f4c1872 bfb47113", "1 3f4cac40 43bf6596 3fe8a889 43cffe6f 00000000 3f800000 00000000 1"),
    // vanilla: BallistaGun.MoveMountAnchor's SphereCast, hunt-7 s12 gun 34333 (foundation tris 106-109)
    ("c33e17cb 40f35a2a 43e9f0d6 3d4ccccd 00000000 bf800000 00000000 40000000 c33e399b 40d91488 43e98115 00000000 3d999d5f 00000000 3f7f4763 4 bfc481b8 3dcccdc2 bfc2abeb 3fc442c2 3dccccf5 bfc2abe9 3fd51c12 bd6a4deb bfd2f418 3fc442c2 3dccccf5 bfc2abe9 3fd51c12 bd6a4deb 3fd2f367 3fd51c12 bd6a4deb bfd2f418 3fc442c1 3dccccf5 3fc33973 bfc481b8 3dcccdc2 bfc2abeb bfc481bb 3dccccf5 3fc33977 3fc442c1 3dccccf5 3fc33973 bfc481bb 3dccccf5 3fc33977 bfd329c7 bd6a4deb 3fd2f369", "1 3f2bc69d c33e17cb 40dc47bd 43e9f0d6 00000000 3f800000 00000000 2"),
];

fn floats(s: &str) -> Vec<f32> {
    s.split_whitespace().map(|w| f32::from_bits(u32::from_str_radix(w, 16).unwrap_or_else(|e| panic!("{w}: {e}")))).collect()
}

fn answer(line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let head = floats(&words[..15].join(" "));
    let n: u32 = words[15].parse().unwrap_or_else(|e| panic!("{e}"));
    let verts: Vec<Vec3> = floats(&words[16..].join(" ")).chunks(3).map(|c| v3(c[0], c[1], c[2])).collect();
    assert_eq!(verts.len() as u32, n * 3);
    let indices: Vec<u32> = (0..n * 3).collect();
    let mesh = TriMesh::new(verts, &indices).unwrap_or_else(|| panic!("mesh"));
    let hit = sweep_sphere_physx(
        &mesh,
        v3(head[8], head[9], head[10]),
        quat(head[11], head[12], head[13], head[14]),
        Vec3::ONE,
        v3(head[0], head[1], head[2]),
        head[3],
        v3(head[4], head[5], head[6]),
        head[7],
    );
    let b = |x: f32| format!("{:08x}", x.to_bits());
    match hit {
        Some(h) => format!(
            "1 {} {} {} {} {} {} {} {}",
            b(h.distance), b(h.point.x), b(h.point.y), b(h.point.z), b(h.normal.x), b(h.normal.y), b(h.normal.z), h.triangle
        ),
        None => "0".into(),
    }
}

#[test]
fn sphere_sweeps_equal_physx() {
    for (i, (input, physx)) in CASES.iter().enumerate() {
        assert_eq!(answer(input), *physx, "case {i}");
    }
}
