//! A mesh's cooked PhysX 4.1 BV4 midphase (quantized, swizzled, precomputed node sort) and its
//! ordered sweep traversal (`BV4_ProcessStreamKajiyaOrderedQ<1, …>`, GuBV4_Slabs_KajiyaOrdered.h).
//! Which triangle wins among `keepTriangle`'s near ties depends on the order PhysX visits them and
//! on the ray it shrinks on the way, so mesh sweeps replay this traversal over the tree PhysX
//! cooked (`rsf-physx bv4-bake` → `<colliders>.bv4`, loaded beside the library).

use crate::math::{Vec3, v3};

/// `GU_EPSILON_SAME_DISTANCE`.
const SAME_DISTANCE: f32 = 1e-3;
/// `GU_BV4_CHILD_OFFSET_SHIFT_COUNT`.
const CHILD_OFFSET_SHIFT: u32 = 11;

/// One cooked mesh: the triangles in tree order and the tree over them.
#[derive(Debug, Clone, Default)]
pub struct Bv4 {
    /// `BVDataSwizzledQ`s as u32: `mX[4] mY[4] mZ[4]` (i16 min | i16 max << 16), `mData[4]`.
    /// Child offsets count 4-u32 `BVDataPackedQ` units. Empty: no tree, every triangle is tested.
    pub nodes: Vec<u32>,
    pub init_data: u32,
    pub min_coeff: Vec3,
    pub max_coeff: Vec3,
    pub vertices: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Cooked triangle → input triangle.
    pub remap: Vec<u32>,
}

/// `_mm_max_ps` / `_mm_min_ps` lane semantics.
fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

fn min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// `_mm_rcp_ps` of one lane: hardware-approximate, as PhysX's `V4RecipFast`.
pub(crate) fn rcp_fast(x: f32) -> f32 {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::{_mm_cvtss_f32, _mm_rcp_ss, _mm_set_ss};
        // SAFETY: SSE is baseline on x86_64.
        unsafe { _mm_cvtss_f32(_mm_rcp_ss(_mm_set_ss(x))) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        1.0 / x
    }
}

/// `getNbPrimitives`: a leaf's packed primitive → (first triangle, count).
fn leaf_range(prim: u32) -> (u32, u32) {
    (prim >> 4, prim & 15)
}

impl Bv4 {
    pub fn triangle(&self, i: u32) -> [Vec3; 3] {
        self.triangles[i as usize].map(|v| self.vertices[v as usize])
    }

    /// The unordered traversal (`BV4_ProcessStreamSwizzledNoOrderQ`): `meets` gets each child's doubled centre
    /// and extents, `leaf` each cooked triangle under a child that passes, until it returns true.
    pub fn overlap(&self, meets: impl Fn([f32; 3], [f32; 3]) -> bool, mut leaf: impl FnMut(u32) -> bool) -> bool {
        let mut run_leaf = |prim: u32| {
            let (first, count) = leaf_range(prim);
            (first..first + count).any(&mut leaf)
        };
        if self.nodes.is_empty() {
            return run_leaf(self.triangles.len() as u32);
        }
        let coeff = ([self.min_coeff.x, self.min_coeff.y, self.min_coeff.z], [self.max_coeff.x, self.max_coeff.y, self.max_coeff.z]);
        let mut stack = Vec::with_capacity(64);
        stack.push(self.init_data);
        while let Some(child) = stack.pop() {
            let base = ((child >> CHILD_OFFSET_SHIFT) * 4) as usize;
            let n = &self.nodes[base..base + 16];
            let children = 2 + ((child >> 1) & 3).min(2) as usize;
            for x in (0..children).rev() {
                let lo: [f32; 3] = std::array::from_fn(|a| f32::from(n[a * 4 + x] as i16) * coeff.0[a]);
                let hi: [f32; 3] = std::array::from_fn(|a| f32::from((n[a * 4 + x] >> 16) as i16) * coeff.1[a]);
                if !meets(std::array::from_fn(|a| hi[a] + lo[a]), std::array::from_fn(|a| hi[a] - lo[a])) {
                    continue;
                }
                let data = n[12 + x];
                if data & 1 == 0 {
                    stack.push(data);
                } else if run_leaf(data >> 1) {
                    return true;
                }
            }
        }
        false
    }

    /// The sweep traversal: a box of half-size `extents` from `origin` along `dir` (mesh space)
    /// up to `max`. `leaf(triangle, stabbed)` runs per cooked triangle in PhysX's order; it may
    /// change `stabbed` (`mStabbedFace.mDistance`), which culls the rest, and returns true to stop.
    pub fn sweep(&self, origin: Vec3, dir: Vec3, extents: Vec3, max_dist: f32, mut leaf: impl FnMut(u32, &mut f32) -> bool) {
        let mut stabbed = max_dist;
        let mut run_leaf = |prim: u32, stabbed: &mut f32| {
            let (first, count) = leaf_range(prim);
            (first..first + count).any(|t| leaf(t, stabbed))
        };
        if self.nodes.is_empty() {
            // `doBruteForceTests(nbTris)`: the count goes through the leaf encoding.
            run_leaf(self.triangles.len() as u32, &mut stabbed);
            return;
        }

        let fat = [extents.x + 1e-7, extents.y + 1e-7, extents.z + 1e-7];
        // SLABS_INIT.
        let (o, d) = ([origin.x, origin.y, origin.z], [dir.x, dir.y, dir.z]);
        let mut inv = [0f32; 3];
        let mut p_inv = [0f32; 3];
        for a in 0..3 {
            let sign = d[a].to_bits() & 0x8000_0000;
            let dd = f32::from_bits(sign | max(d[a].abs(), 1e-9).to_bits());
            let r = rcp_fast(dd);
            inv[a] = r * (2.0 - dd * r);
            p_inv[a] = 0.0 - inv[a] * o[a];
        }
        let coeff = ([self.min_coeff.x, self.min_coeff.y, self.min_coeff.z], [self.max_coeff.x, self.max_coeff.y, self.max_coeff.z]);
        let dir_mask = 1u32 << (3 + ((d[2].to_bits() >> 31) | ((d[1].to_bits() >> 31) << 1) | ((d[0].to_bits() >> 31) << 2)));

        let mut max_t = stabbed;
        let mut stack = Vec::with_capacity(64);
        stack.push(self.init_data);
        while let Some(child) = stack.pop() {
            let base = ((child >> CHILD_OFFSET_SHIFT) * 4) as usize;
            let n = &self.nodes[base..base + 16];
            let mut near = [f32::MIN; 4];
            let mut far = [f32::MAX; 4];
            for a in 0..3 {
                for l in 0..4 {
                    let q = n[a * 4 + l];
                    // OPC_DEQ4, then the extents fattening.
                    let lo = ((q as i32) << 16 >> 16) as f32 * coeff.0[a] - fat[a];
                    let hi = ((q as i32) >> 16) as f32 * coeff.1[a] + fat[a];
                    let t0 = lo * inv[a] + p_inv[a];
                    let t1 = hi * inv[a] + p_inv[a];
                    near[l] = if a == 0 { min(t0, t1) } else { max(near[l], min(t0, t1)) };
                    far[l] = if a == 0 { max(t0, t1) } else { min(far[l], max(t0, t1)) };
                }
            }
            let mut code = 0u32;
            for l in 0..4 {
                let ignore = 1e-9 > far[l] || near[l] > max_t;
                code |= u32::from(near[l] > far[l] || ignore) << l;
            }
            if code == 15 {
                continue;
            }
            let data = &n[12..16];
            let node_type = (child >> 1) & 3;
            let mut code2 = 0u32;
            for x in [3usize, 2, 1, 0] {
                let present = match x {
                    3 => node_type > 1,
                    2 => node_type > 0,
                    _ => true,
                };
                let open = code & (1 << x) == 0 && present && near[x] < stabbed + SAME_DISTANCE;
                if !open {
                    continue;
                }
                if data[x] & 1 != 0 {
                    if run_leaf(data[x] >> 1, &mut stabbed) {
                        return;
                    }
                    max_t = stabbed;
                } else {
                    code2 |= 1 << x;
                }
            }
            if code2 != 0 {
                let bit = |i: usize| data[i] & dir_mask != 0;
                let order: [usize; 4] = match (bit(0), bit(1), bit(2)) {
                    (true, true, true) => [3, 2, 1, 0],
                    (true, true, false) => [2, 3, 1, 0],
                    (true, false, true) => [3, 2, 0, 1],
                    (true, false, false) => [2, 3, 0, 1],
                    (false, true, true) => [1, 0, 3, 2],
                    (false, true, false) => [1, 0, 2, 3],
                    (false, false, true) => [0, 1, 3, 2],
                    (false, false, false) => [0, 1, 2, 3],
                };
                stack.extend(order.into_iter().filter(|&i| code2 & (1 << i) != 0).map(|i| data[i]));
            }
        }
    }
}

/// `v3` over an array, for the codec.
fn vec(a: [f32; 3]) -> Vec3 {
    v3(a[0], a[1], a[2])
}

pub use codec::{entry_at, mesh_hash, read_sidecar, scan_sidecar, write_sidecar};

mod codec {
    use super::{Bv4, vec};
    use crate::mesh::TriMesh;

    const MAGIC: &[u8; 8] = b"RSFBV4\x00\x01";

    /// FNV-1a over a mesh's vertex bits and triangle indices: which input a cooked entry is for.
    pub fn mesh_hash(mesh: &TriMesh) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut eat = |x: u32| {
            for b in x.to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        };
        for v in mesh.vertices() {
            [v.x, v.y, v.z].into_iter().for_each(|c| eat(c.to_bits()));
        }
        for t in 0..mesh.triangle_count() as u32 {
            mesh.triangle_indices(t).into_iter().for_each(&mut eat);
        }
        h
    }

    fn put(out: &mut Vec<u8>, xs: impl IntoIterator<Item = u32>) {
        for x in xs {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }

    /// Per library mesh: its hash and its cooked BV4 (`None`: cooking failed, fall back).
    pub fn write_sidecar(entries: &[(u64, Option<Bv4>)]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        put(&mut out, [entries.len() as u32]);
        for (hash, b) in entries {
            out.extend_from_slice(&hash.to_le_bytes());
            let Some(b) = b else {
                put(&mut out, [0]);
                continue;
            };
            put(&mut out, [1, b.nodes.len() as u32, b.init_data, b.vertices.len() as u32, b.triangles.len() as u32]);
            put(&mut out, [b.min_coeff, b.max_coeff].iter().flat_map(|c| [c.x, c.y, c.z]).map(f32::to_bits));
            put(&mut out, b.nodes.iter().copied());
            put(&mut out, b.vertices.iter().flat_map(|v| [v.x, v.y, v.z]).map(f32::to_bits));
            put(&mut out, b.triangles.iter().flatten().copied());
            put(&mut out, b.remap.iter().copied());
        }
        out
    }

    struct Reader<'a>(&'a [u8]);

    impl Reader<'_> {
        fn u32(&mut self) -> Option<u32> {
            let (h, t) = self.0.split_first_chunk::<4>()?;
            self.0 = t;
            Some(u32::from_le_bytes(*h))
        }

        fn f32(&mut self) -> Option<f32> {
            self.u32().map(f32::from_bits)
        }

        fn u32s(&mut self, n: usize) -> Option<Vec<u32>> {
            let (h, t) = self.0.split_at_checked(n.checked_mul(4)?)?;
            self.0 = t;
            Some(h.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect())
        }
    }

    /// Attaches every entry whose hash matches its mesh; returns how many did and how many
    /// entries carried a tree.
    pub fn read_sidecar(bytes: &[u8], meshes: &[std::sync::Arc<TriMesh>]) -> Result<(usize, usize), String> {
        scan_sidecar(bytes, meshes, |mesh, b, _| mesh.set_bv4(b))
    }

    /// [`read_sidecar`] calling `attach(mesh, tree, entry offset in bytes)` instead of attaching.
    pub fn scan_sidecar(bytes: &[u8], meshes: &[std::sync::Arc<TriMesh>], mut attach: impl FnMut(&TriMesh, Bv4, usize) -> bool) -> Result<(usize, usize), String> {
        let body = bytes.strip_prefix(MAGIC.as_slice()).ok_or("not a bv4 sidecar")?;
        let mut r = Reader(body);
        let bad = || "truncated bv4 sidecar".to_string();
        let count = r.u32().ok_or_else(bad)? as usize;
        let (mut attached, mut cooked) = (0, 0);
        for i in 0..count {
            let hash = u64::from(r.u32().ok_or_else(bad)?) | (u64::from(r.u32().ok_or_else(bad)?) << 32);
            if r.u32().ok_or_else(bad)? == 0 {
                continue;
            }
            cooked += 1;
            let at = bytes.len() - r.0.len();
            let b = entry(&mut r).ok_or_else(bad)?;
            let Some(mesh) = meshes.get(i).filter(|m| mesh_hash(m) == hash) else { continue };
            attached += usize::from(attach(mesh, b, at));
        }
        Ok((attached, cooked))
    }

    /// The tree of the entry [`scan_sidecar`] gave offset `at`.
    pub fn entry_at(bytes: &[u8], at: usize) -> Option<Bv4> {
        entry(&mut Reader(bytes.get(at..)?))
    }

    fn entry(r: &mut Reader) -> Option<Bv4> {
        let [nn, init_data, nv, nt] = [(); 4].map(|_| r.u32());
        let (nn, init_data, nv, nt) = (nn? as usize, init_data?, nv? as usize, nt? as usize);
        let c: Vec<f32> = (0..6).map(|_| r.f32()).collect::<Option<_>>()?;
        let nodes = r.u32s(nn)?;
        let verts = r.u32s(nv * 3)?;
        let tris = r.u32s(nt * 3)?;
        let remap = r.u32s(nt)?;
        Some(Bv4 {
            nodes,
            init_data,
            min_coeff: vec([c[0], c[1], c[2]]),
            max_coeff: vec([c[3], c[4], c[5]]),
            vertices: verts.as_chunks::<3>().0.iter().map(|v| vec(v.map(f32::from_bits))).collect(),
            triangles: tris.as_chunks::<3>().0.to_vec(),
            remap,
        })
    }
}
