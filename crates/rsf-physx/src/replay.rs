//! Rebuilds a DropOracle case (oracle.rs) in PhysX and steps it, with knobs for the mapping
//! experiments of research/physx-spike.md.

use crate::oracle::{BodyDump, Case, Collider, hex};
use crate::statics::{StaticActor, ground_box, material};
use crate::{Body, Pair, SceneCfg, Shape, State, World, batch, body_flag, scene_flag};

pub const BASE_FLAGS: u32 = scene_flag::ENABLE_PCM | scene_flag::ENABLE_CCD;

/// Where the body's mass frame comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mass {
    /// rb.mass / inertiaTensor / centerOfMass as Unity reads them back.
    Readback,
    /// PxRigidBodyExt::setMassAndUpdateInertia over the shapes with rb.mass.
    Computed,
}

#[derive(Clone, Debug)]
pub struct Setup {
    pub flags: u32,
    pub wake: f32,
    pub mass: Mass,
    /// Overrides the ground's rotation (default: the dumped transform.rotation).
    pub ground_q: Option<[f32; 4]>,
    /// Body flag bits for ContinuousDynamic / Continuous.
    pub ccd_dynamic: u32,
    /// Round shape offsets through the body's world position, as Unity derives a collider's local
    /// pose: `f32(f32(pos + offset) - pos)`. Vanilla's centerOfMass read-back shows it.
    pub world_round: bool,
    pub ccd_max_passes: u32,
    pub ccd_threshold: f32,
    /// Collider lossy scale: 0 as dumped, 1 / 2 every axis = the largest / smallest component.
    pub scale_mode: u8,
    /// Unity's layer collision matrix (`statics::matrix`); all ones = everything collides.
    pub collides: [u32; 32],
    /// What the filter makes of an ignored layer pair (`SceneCfg::ignored`).
    pub ignored: u32,
    /// `SceneCfg::friction_offset_threshold`, `friction_correlation_distance`.
    pub friction: (f32, f32),
    /// `batch::add_partners`: awake bodies elsewhere in the scene (vanilla's world has some).
    pub partners: u32,
    /// `batch::hold_ids`: RigidSim IDs freed after the case body joins, for later bodies to reuse.
    pub free_ids: u32,
    /// Give each body vanilla's recorded RigidSim ID (`Case::rigid_ids`, `ids::force_vanilla`).
    pub vanilla_ids: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            flags: BASE_FLAGS,
            wake: 0.4,
            mass: Mass::Computed,
            ground_q: None,
            ccd_dynamic: body_flag::ENABLE_CCD,
            world_round: true,
            ccd_max_passes: 1,
            // Any value in 1e-4..=0.1 matches vanilla; PhysX's FLT_MAX culls the backpack's sweep.
            ccd_threshold: 0.01,
            scale_mode: 0,
            collides: [u32::MAX; 32],
            ignored: crate::IGNORED_SUPPRESS,
            friction: (0.04, 0.025),
            partners: 0,
            free_ids: 0,
            vanilla_ids: false,
        }
    }
}

pub fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let u = [x, y, z];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let t = cross(u, v).map(|c| c * 2.0);
    let ut = cross(u, t);
    [0, 1, 2].map(|i| v[i] + w * t[i] + ut[i])
}

/// `v` rotated through Unity's `Matrix4x4.Rotate(q)` (Quaternion → matrix, then row products).
pub fn mat_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let (x2, y2, z2) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx, yy, zz, xy, xz, yz, wx, wy, wz) = (x * x2, y * y2, z * z2, x * y2, x * z2, y * z2, w * x2, w * y2, w * z2);
    let m = [[1.0 - (yy + zz), xy - wz, xz + wy], [xy + wz, 1.0 - (xx + zz), yz - wx], [xz - wy, yz + wx, 1.0 - (xx + yy)]];
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

pub fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] + a[1] * b[3] + a[2] * b[0] - a[0] * b[2],
        a[3] * b[2] + a[2] * b[3] + a[0] * b[1] - a[1] * b[0],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// A body's shapes plus the mesh buffers their `verts`/`tris` point into; drop it only after
/// `add_dynamic` has cooked them.
pub struct BodyShapes {
    pub shapes: Vec<Shape>,
    _meshes: Vec<(Vec<f32>, Vec<u32>)>,
}

/// A dumped MeshCollider's params (DropOracle.Col): convex, cookingOptions, name, nverts, verts, ntris, indices.
fn mesh_collider(c: &Collider) -> Result<(Shape, Vec<f32>, Vec<u32>), String> {
    let p = &c.params;
    let what = || format!("MeshCollider {}", p.get(2).map_or("?", |s| s.as_str()));
    if p.len() < 4 || p[0] != "1" {
        return Err(format!("{}: only readable convex meshes are supported ({:?})", what(), &p[..4.min(p.len())]));
    }
    let cook: u32 = p[1].parse().map_err(|e| format!("{}: {e}", what()))?;
    let nv: usize = p[3].parse().map_err(|e| format!("{}: {e}", what()))?;
    let verts = p.get(4..4 + 3 * nv).ok_or_else(|| format!("{}: short verts", what()))?.iter().map(|w| hex(w)).collect::<Result<Vec<f32>, _>>()?;
    let nt: usize = p.get(4 + 3 * nv).ok_or_else(|| format!("{}: no tris", what()))?.parse().map_err(|e| format!("{}: {e}", what()))?;
    let tris = p.get(5 + 3 * nv..5 + 3 * nv + 3 * nt).ok_or_else(|| format!("{}: short tris", what()))?.iter().map(|w| w.parse::<u32>().map_err(|e| format!("{}: {e}", what()))).collect::<Result<Vec<u32>, _>>()?;
    let mut s = Shape::new(Shape::CONVEX, 0.0, 0.0, 0.0);
    s.scale = c.lossy;
    s.cook_flags = cook;
    s.nverts = nv as u32;
    s.ntris = nt as u32;
    Ok((s, verts, tris))
}

/// The body's enabled, non-trigger colliders as PhysX shapes in the actor frame; `round_at` = the
/// body's world pose for Setup::world_round (`local_pose::unity`).
pub fn shapes(colliders: &[Collider], round_at: Option<([f32; 3], [f32; 4])>, scale_mode: u8) -> Result<BodyShapes, String> {
    let mut out = Vec::new();
    let mut meshes = Vec::new();
    for c in colliders.iter().filter(|c| c.enabled && !c.trigger) {
        if c.kind == "MeshCollider" {
            let (mut s, verts, tris) = mesh_collider(c)?;
            let p = match round_at {
                Some((at, q)) => crate::local_pose::unity(at, q, c.rel_p),
                None => c.rel_p,
            };
            s.pose = [p[0], p[1], p[2], c.rel_q[0], c.rel_q[1], c.rel_q[2], c.rel_q[3]];
            s.contact_offset = c.contact_offset;
            s.layer = c.layer;
            material(&mut s, c.material);
            (s.verts, s.tris) = (verts.as_ptr(), tris.as_ptr());
            meshes.push((verts, tris));
            out.push(s);
            continue;
        }
        let p: Vec<f32> = c.params.iter().take(6).filter_map(|w| hex(w).ok()).collect();
        let mut ls = c.lossy.map(f32::abs);
        match scale_mode {
            1 => ls = [ls.iter().copied().fold(0.0, f32::max); 3],
            2 => ls = [ls.iter().copied().fold(f32::MAX, f32::min); 3],
            _ => {}
        }
        let center = [p[0] * c.lossy[0], p[1] * c.lossy[1], p[2] * c.lossy[2]];
        let mut local_q = c.rel_q;
        let mut s = match c.kind.as_str() {
            "BoxCollider" => Shape::new(Shape::BOX, p[3] * ls[0] * 0.5, p[4] * ls[1] * 0.5, p[5] * ls[2] * 0.5),
            "SphereCollider" => Shape::new(Shape::SPHERE, p[3] * ls[0].max(ls[1]).max(ls[2]), 0.0, 0.0),
            "CapsuleCollider" => {
                let dir: usize = c.params[5].parse().map_err(|e| format!("{e}"))?;
                let (r, h) = (hex(&c.params[3])?, hex(&c.params[4])?);
                let others = [0, 1, 2].into_iter().filter(|&i| i != dir).map(|i| ls[i]).fold(0.0f32, f32::max);
                let radius = r * others;
                let half = (h * ls[dir] * 0.5 - radius).max(0.0);
                let h2 = std::f32::consts::FRAC_1_SQRT_2;
                let turn = match dir {
                    1 => [0.0, 0.0, h2, h2],
                    2 => [0.0, -h2, 0.0, h2],
                    _ => [0.0, 0.0, 0.0, 1.0],
                };
                local_q = qmul(local_q, turn);
                Shape::new(Shape::CAPSULE, radius, half, 0.0)
            }
            other => return Err(format!("{other} not supported ({:?})", &c.params[..3.min(c.params.len())])),
        };
        let off = rotate(c.rel_q, center);
        let mut p = [0, 1, 2].map(|i| c.rel_p[i] + off[i]);
        if let Some((at, q)) = round_at {
            p = crate::local_pose::unity(at, q, p);
        }
        s.pose = [p[0], p[1], p[2], local_q[0], local_q[1], local_q[2], local_q[3]];
        s.contact_offset = c.contact_offset;
        s.layer = c.layer;
        material(&mut s, c.material);
        out.push(s);
    }
    Ok(BodyShapes { shapes: out, _meshes: meshes })
}

/// Adds `statics` (DropOracle's ground box when empty) and the body; returns the world and the body's id.
pub fn build(case: &Case, setup: &Setup, bounce: f32, statics: &[StaticActor]) -> Result<(World, u32), String> {
    let cfg = SceneCfg { bounce_threshold: bounce, scene_flags: setup.flags, wake_counter_reset: setup.wake, broadphase: 1, ccd_max_passes: setup.ccd_max_passes, ccd_threshold: setup.ccd_threshold, collides: setup.collides, ignored: setup.ignored, friction_offset_threshold: setup.friction.0, friction_correlation_distance: setup.friction.1, ..SceneCfg::default() };
    let mut world = World::new(&cfg).ok_or("scene creation failed")?;
    if setup.vanilla_ids {
        world.rigid_base(crate::ids::UNFORCED_BASE);
    }
    let ground;
    let statics = if statics.is_empty() {
        ground = [ground_box(case, setup.ground_q)];
        &ground[..]
    } else {
        statics
    };
    for a in statics {
        if a.kinematic {
            world.add_dynamic(a.pose, &[a.shape()], &Body::kinematic()).map_err(|e| format!("{}: {e}", a.what))?;
        } else {
            world.add_static(a.pose, &[a.shape()]).map_err(|e| format!("{}: {e}", a.what))?;
        }
    }

    // `RSF_CHURN=N`: island-manager history before the case (batch::churn).
    let churn = std::env::var("RSF_CHURN").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    batch::churn(&mut world, churn, 1.0 / 16.0)?;
    let held = batch::hold_ids(&mut world, setup.free_ids)?;
    // `RSF_PARTNER_FIRST=1`: partners join before the body, so its constraint takes the last lane.
    let first = std::env::var_os("RSF_PARTNER_FIRST").is_some();
    if first {
        batch::add_partners(&mut world, setup.partners)?;
    }
    crate::ids::force_vanilla(&mut world, case, 0, setup);
    let id = add_body(&mut world, &case.body, &case.colliders, case.states[0], setup)?;
    batch::free_ids(&mut world, held);
    if !first {
        batch::add_partners(&mut world, setup.partners)?;
    }
    Ok((world, id))
}

/// Adds a dumped body (its Rigidbody, colliders and first state `s0`) to `world`.
pub fn add_body(world: &mut World, b: &BodyDump, colliders: &[Collider], s0: [f32; 13], setup: &Setup) -> Result<u32, String> {
    let ccd = match b.ccd.as_str() {
        "ContinuousSpeculative" => body_flag::ENABLE_SPECULATIVE_CCD,
        "Continuous" | "ContinuousDynamic" => setup.ccd_dynamic,
        _ => 0,
    };
    let r = b.inertia_rot;
    let body = Body {
        mass: b.mass,
        inertia: b.inertia,
        com_pose: [b.com[0], b.com[1], b.com[2], r[0], r[1], r[2], r[3]],
        linear_damping: b.linear_damping,
        angular_damping: b.angular_damping,
        sleep_threshold: b.sleep_threshold,
        stabilization_threshold: 0.01 * 10.0 * 10.0,
        max_angular_velocity: b.max_angular_velocity,
        max_depenetration_velocity: b.max_depenetration_velocity,
        pos_iters: b.pos_iters,
        vel_iters: b.vel_iters,
        body_flags: ccd,
        lin_vel: [s0[7], s0[8], s0[9]],
        ang_vel: [s0[10], s0[11], s0[12]],
        wake_counter: -1.0,
        compute_mass: u32::from(setup.mass == Mass::Computed),
    };
    let round_at = setup.world_round.then_some(([s0[0], s0[1], s0[2]], [s0[3], s0[4], s0[5], s0[6]]));
    let shapes = shapes(colliders, round_at, setup.scale_mode)?;
    world.add_dynamic([s0[0], s0[1], s0[2], s0[3], s0[4], s0[5], s0[6]], &shapes.shapes, &body)
}

pub fn run(case: &Case, setup: &Setup, bounce: f32, dt: f32, statics: &[StaticActor]) -> Result<Vec<State>, String> {
    run_traced(case, setup, bounce, dt, statics).map(|r| r.0)
}

/// `run` plus the body's pairs after each step (`World::pairs`).
pub fn run_traced(case: &Case, setup: &Setup, bounce: f32, dt: f32, statics: &[StaticActor]) -> Result<(Vec<State>, Vec<(u32, Vec<Pair>)>), String> {
    let (mut world, id) = build(case, setup, bounce, statics)?;
    let mut out = vec![world.state(id)];
    let mut pairs = vec![world.pairs(id)];
    for _ in 1..case.states.len() {
        world.step(dt);
        out.push(world.state(id));
        pairs.push(world.pairs(id));
    }
    Ok((out, pairs))
}

pub fn flat(s: &State) -> [f32; 13] {
    [s.p[0], s.p[1], s.p[2], s.q[0], s.q[1], s.q[2], s.q[3], s.v[0], s.v[1], s.v[2], s.w[0], s.w[1], s.w[2]]
}

pub fn ulps(a: f32, b: f32) -> u64 {
    let k = |x: f32| {
        let i = x.to_bits() as i32;
        if i < 0 { i64::from(i32::MIN) - i64::from(i) } else { i64::from(i) }
    };
    (k(a) - k(b)).unsigned_abs()
}

/// First step whose 13 floats differ from vanilla's, with the worst ulp distance there.
pub fn first_diff(case: &Case, ours: &[State]) -> Option<(usize, u64)> {
    (0..case.states.len()).find_map(|k| {
        let (a, b) = (case.states[k], flat(&ours[k]));
        (0..13).any(|i| a[i].to_bits() != b[i].to_bits()).then(|| (k, (0..13).map(|i| ulps(a[i], b[i])).max().unwrap()))
    })
}
