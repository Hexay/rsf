//! `sweep-check`: `sweep_sphere_physx` on queries from stdin, for diffing against PhysX 4.1 built
//! from source (docs/physics/PHYSICS.md § Sphere sweeps). All floats are f32 bits in hex.
//!
//! in:  cx cy cz r dx dy dz dist px py pz qx qy qz qw n, then n×9 mesh-local vertex floats
//! out: hit dist px py pz nx ny nz tri

use std::io::{BufRead, Write};
use std::str::SplitWhitespace;

use rsf_physics::mesh::{TriMesh, sweep_sphere_physx};
use rsf_physics::{Vec3, quat, v3};

struct Tokens<'a>(SplitWhitespace<'a>);

impl Tokens<'_> {
    fn word(&mut self) -> Result<&str, String> {
        self.0.next().ok_or_else(|| "short line".to_string())
    }
    fn f(&mut self) -> Result<f32, String> {
        let s = self.word()?;
        u32::from_str_radix(s, 16).map(f32::from_bits).map_err(|e| format!("{s}: {e}"))
    }
    fn vec(&mut self) -> Result<Vec3, String> {
        Ok(v3(self.f()?, self.f()?, self.f()?))
    }
}

fn answer(line: &str) -> Result<String, String> {
    let mut t = Tokens(line.split_whitespace());
    let center = t.vec()?;
    let radius = t.f()?;
    let dir = t.vec()?;
    let max = t.f()?;
    let position = t.vec()?;
    let rotation = quat(t.f()?, t.f()?, t.f()?, t.f()?);
    let n = t.word()?.parse::<u32>().map_err(|e| e.to_string())?;
    let vertices = (0..n * 3).map(|_| t.vec()).collect::<Result<Vec<_>, _>>()?;
    let indices: Vec<u32> = (0..n * 3).collect();
    let hit = TriMesh::new(vertices, &indices)
        .and_then(|mesh| sweep_sphere_physx(&mesh, position, rotation, Vec3::ONE, center, radius, dir, max));
    let b = |x: f32| format!("{:08x}", x.to_bits());
    Ok(match hit {
        Some(h) => format!(
            "1 {} {} {} {} {} {} {} {}",
            b(h.distance), b(h.point.x), b(h.point.y), b(h.point.z), b(h.normal.x), b(h.normal.y), b(h.normal.z), h.triangle
        ),
        None => "0".into(),
    })
}

pub fn run() -> Result<(), String> {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if !line.trim().is_empty() {
            writeln!(out, "{}", answer(&line)?).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
