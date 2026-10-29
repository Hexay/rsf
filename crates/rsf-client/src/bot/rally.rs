//! Rally spots: open, build-OK ground precomputed once per map (`rsf-client rallies`), so no bot
//! time goes on no-build toasts, and the assignment of spots to bot groups at least
//! [`GROUP_SEPARATION`] apart.

use std::path::{Path, PathBuf};

use rsf_physics::layers::{bit, layer};
use rsf_physics::library::ColliderLibrary;
use rsf_physics::{PhysicsWorld, QueryFilter, Volume, v3};

use super::ground::Ground;
use crate::error::{ClientError, Result};

/// Groups this far apart do not interact: a bot acts on what is within 40 m (`view::NEARBY`),
/// and vanilla networks players to cells within 2 of their own (32 m cells: under ~100 m,
/// roaming included). The 1000-size test island is ~400 m across, so 300 m fits two groups.
pub const GROUP_SEPARATION: f32 = 130.0;
/// Grid step of the search and the least spacing between listed spots, m.
const STEP: f32 = 10.0;
const SPACING: f32 = 30.0;
/// No river, water or beach texel this close (m): the roam radius plus a placement ahead.
const TOPOLOGY_CLEAR: f32 = 12.0;
/// `TerrainTopology.Enum`: Beachside, Beach, Ocean, Oceanside, Swamp, River, Riverside, Lake,
/// Lakeside, Offshore. Not Monument, Building or Cliff(side): they cover most of the test island;
/// vanilla blocks building by the monuments' Prevent_Building colliders, and [`MAX_RELIEF`] keeps
/// off steep ground.
const BAD_TOPOLOGY: i32 = 0x8 | 0x10 | 0x80 | 0x100 | 0x2000 | 0x4000 | 0x8000 | 0x1_0000 | 0x2_0000 | 0x4_0000;
/// Road and Rail texels only this close: vanilla's road check reaches 3 m past a deployable, and
/// what is not Harbor's on the test island lies along its one road (Roadside covers it all).
const ROAD_TOPOLOGY: i32 = 0x800 | 0x8_0000;
const ROAD_CLEAR: f32 = 6.0;
/// A monument's Prevent_Building volume this close fails every placement ("Cannot build this
/// close to Harbor"); rocks and monument meshes (World/Default) this close get walks corrected.
const PREVENT_CLEAR: f32 = 20.0;
const MESH_CLEAR: f32 = 6.0;
/// Slopes up to this much height change over 8 m (~20°): boxes follow the terrain normal.
const MAX_RELIEF: f32 = 3.0;

/// The `.map`'s topology layer: one LE i32 per texel, row-major from the map's -x,-z corner.
struct Topology {
    res: usize,
    size: f32,
    data: Vec<i32>,
}

impl Topology {
    fn of(map: &rustmap_format::Map) -> Option<Self> {
        let bytes = map.layer("topology")?;
        let res = ((bytes.len() / 4) as f64).sqrt() as usize;
        let data: Vec<i32> = bytes.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b)).collect();
        (res > 0 && data.len() == res * res).then_some(Self { res, size: map.world.size as f32, data })
    }

    fn texel(&self, w: f32) -> i64 {
        (((w + self.size * 0.5) / self.size) * self.res as f32).floor() as i64
    }

    /// Every flag within `r` m of (x, z).
    fn around(&self, x: f32, z: f32, r: f32) -> i32 {
        let per = self.res as f32 / self.size;
        let (cx, cz, n) = (self.texel(x), self.texel(z), (r * per).ceil() as i64);
        let mut out = 0;
        for tz in (cz - n).max(0)..=(cz + n).min(self.res as i64 - 1) {
            for tx in (cx - n).max(0)..=(cx + n).min(self.res as i64 - 1) {
                let (dx, dz) = ((tx - cx) as f32 / per, (tz - cz) as f32 / per);
                if dx * dx + dz * dz <= r * r {
                    out |= self.data[tz as usize * self.res + tx as usize];
                }
            }
        }
        out
    }
}

/// Grid points that pass every check, at least [`SPACING`] apart, best (most open) first.
pub fn find(map: &rustmap_format::Map, ground: &Ground, world: &PhysicsWorld) -> Vec<(f32, f32)> {
    let Some(topo) = Topology::of(map) else {
        tracing::warn!("the map has no topology layer");
        return Vec::new();
    };
    let half = map.world.size as f32 * 0.5 - 60.0;
    let prevent = QueryFilter::mask(bit(layer::PREVENT_BUILDING));
    let meshes = QueryFilter::mask(bit(layer::WORLD) | bit(layer::DEFAULT) | bit(layer::PREVENT_MOVEMENT));
    let mut ok = Vec::new();
    // Points that failed each check in turn: standable, topology, no-build volume, meshes.
    let mut failed = [0u32; 4];
    let mut x = -half;
    while x <= half {
        let mut z = -half;
        while z <= half {
            let h = ground.height(x, z);
            let fail = if !(1.5..=80.0).contains(&h) || ground.relief(x, z) >= MAX_RELIEF {
                Some(0)
            } else if topo.around(x, z, TOPOLOGY_CLEAR) & BAD_TOPOLOGY != 0
                || topo.around(x, z, ROAD_CLEAR) & ROAD_TOPOLOGY != 0
            {
                Some(1)
            } else if world.check_sphere(v3(x, h, z), PREVENT_CLEAR, &prevent) {
                Some(2)
            } else if world.check_sphere(v3(x, h + 1.0, z), MESH_CLEAR, &meshes) {
                Some(3)
            } else {
                None
            };
            if let Some(i) = fail {
                failed[i] += 1;
            } else {
                // Buildable first (seed 12345 has none: Harbor's volume covers what roads leave),
                // then roomier: flags further out still count against a spot.
                let buildable = world.prevent_building(&no_build(x, h, z)).is_empty();
                let room = [60.0, 40.0, 25.0].iter().filter(|r| topo.around(x, z, **r) & BAD_TOPOLOGY == 0).count();
                ok.push(((buildable, room), x, z));
            }
            z += STEP;
        }
        x += STEP;
    }
    tracing::info!(
        passed = ok.len(),
        buildable = ok.iter().filter(|s| s.0.0).count(),
        not_standable = failed[0],
        topology = failed[1],
        solid_no_build = failed[2],
        meshes = failed[3],
        "rally grid"
    );
    ok.sort_by_key(|s| std::cmp::Reverse(s.0));
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (_, x, z) in ok {
        if out.iter().all(|s| (s.0 - x).hypot(s.1 - z) >= SPACING) {
            out.push((x, z));
        }
    }
    out
}

/// The sphere a rally's placements fall in. Gotcha: most monument no-build volumes are triggers,
/// which `check_sphere` skips; only the PRVB list (`prevent_building`) has them.
fn no_build(x: f32, h: f32, z: f32) -> Volume {
    Volume::Sphere { center: v3(x, h, z), radius: PREVENT_CLEAR }
}

fn min_dist(p: (f32, f32), others: &[(f32, f32)]) -> f32 {
    others.iter().map(|o| (o.0 - p.0).hypot(o.1 - p.1)).fold(f32::INFINITY, f32::min)
}

/// One spot per group: the first listed, then each next the spot farthest from those taken
/// (farthest-point), so as many groups as the map allows are [`GROUP_SEPARATION`] apart.
pub fn assign(spots: &[(f32, f32)], groups: usize) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::new();
    for _ in 0..groups.min(spots.len()) {
        let next = spots
            .iter()
            .filter(|s| !out.contains(s))
            .copied()
            .max_by(|a, b| min_dist(*a, &out).total_cmp(&min_dist(*b, &out)));
        out.extend(next);
    }
    out
}

/// The least distance between two of `spots` (infinite for fewer than two).
pub fn closest_pair(spots: &[(f32, f32)]) -> f32 {
    (0..spots.len()).map(|i| min_dist(spots[i], &spots[i + 1..])).fold(f32::INFINITY, f32::min)
}

pub fn load(path: &Path) -> Result<Vec<(f32, f32)>> {
    let err = |e: String| ClientError::Protocol(format!("{}: {e}", path.display()));
    let s = std::fs::read_to_string(path).map_err(|e| err(e.to_string()))?;
    serde_json::from_str(&s).map_err(|e| err(e.to_string()))
}

pub const RALLIES_USAGE: &str = "usage: rsf-client rallies --map F.map [--colliders out/physics/26139947/colliders.bin] --out rallies.json";

/// `rsf-client rallies`: writes the spot list (JSON `[[x, z], …]`, best first) for `--rallies`.
pub fn main(mut args: impl Iterator<Item = String>) -> Result<()> {
    let usage = || ClientError::Protocol(RALLIES_USAGE.into());
    let (mut map, mut out) = (None, None);
    let mut colliders = PathBuf::from("out/physics/26139947/colliders.bin");
    while let Some(flag) = args.next() {
        let v = args.next().ok_or_else(usage)?;
        match flag.as_str() {
            "--map" => map = Some(PathBuf::from(v)),
            "--colliders" => colliders = v.into(),
            "--out" => out = Some(PathBuf::from(v)),
            _ => return Err(usage()),
        }
    }
    let (Some(map_path), Some(out)) = (map, out) else { return Err(usage()) };
    let err = |p: &Path, e: String| ClientError::Protocol(format!("{}: {e}", p.display()));
    let bytes = std::fs::read(&map_path).map_err(|e| err(&map_path, e.to_string()))?;
    let map = rustmap_format::parse(&bytes).map_err(|e| err(&map_path, format!("{e:?}")))?;
    let ground = super::ground::from_map(&map).map_err(|e| err(&map_path, e))?;
    let library = ColliderLibrary::load(&colliders).map_err(|e| err(&colliders, e.to_string()))?;
    let (world, _) = PhysicsWorld::from_map(&map, &library).map_err(|e| err(&map_path, e))?;
    let spots = find(&map, &ground, &world);
    let groups = assign(&spots, usize::MAX);
    let fit = groups.iter().enumerate().take_while(|(i, s)| *i == 0 || min_dist(**s, &groups[..*i]) >= GROUP_SEPARATION).count();
    let json = serde_json::to_string(&spots).map_err(|e| err(&out, e.to_string()))?;
    std::fs::write(&out, json).map_err(|e| err(&out, e.to_string()))?;
    println!("{} rally spots, room for {fit} groups {GROUP_SEPARATION} m apart → {}", spots.len(), out.display());
    Ok(())
}
