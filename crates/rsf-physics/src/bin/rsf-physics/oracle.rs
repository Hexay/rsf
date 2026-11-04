//! The oracle's files: `sample`'s probes and vanilla's answers (tools/truth `PhysicsOracle`).

use rsf_physics::{Vec3, v3};

use crate::bench::{PROBE_BYTES, Probe};

pub(crate) struct Answer {
    /// distance, point, layer
    pub hit: Option<(f32, Vec3, i32)>,
    pub height: f32,
    pub normal: Vec3,
    pub name: String,
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

pub(crate) fn read_probes(b: &[u8]) -> Vec<Probe> {
    b.as_chunks::<PROBE_BYTES>()
        .0
        .iter()
        .map(|c| {
            let f = |k: usize| f32_at(c, k * 4);
            Probe {
                origin: v3(f(0), f(1), f(2)),
                dir: v3(f(3), f(4), f(5)),
                max: f(6),
                radius: f(7),
                mask: i32::from_le_bytes([c[32], c[33], c[34], c[35]]),
            }
        })
        .collect()
}

pub(crate) fn read_answers(b: &[u8]) -> Result<Vec<Answer>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let need = 1 + 4 + 12 + 12 + 4 + 4 + 12 + 2;
        if at + need > b.len() {
            return Err("truncated answers".into());
        }
        let f = |k: usize| f32_at(b, at + 1 + k * 4);
        let hit = (b[at] == 1).then(|| {
            (
                f(0),
                v3(f(1), f(2), f(3)),
                i32::from_le_bytes([b[at + 29], b[at + 30], b[at + 31], b[at + 32]]),
            )
        });
        let (height, normal) = (f(8), v3(f(9), f(10), f(11)));
        let len = u16::from_le_bytes([b[at + 49], b[at + 50]]) as usize;
        let name = String::from_utf8_lossy(b.get(at + 51..at + 51 + len).ok_or("truncated name")?)
            .into_owned();
        out.push(Answer {
            hit,
            height,
            normal,
            name,
        });
        at += 51 + len;
    }
    Ok(out)
}
