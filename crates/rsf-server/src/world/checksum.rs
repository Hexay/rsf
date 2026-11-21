//! `World.Checksum`: an MD5 over every prefab's id and transform, as the server computes it on
//! load and sends in `Approved`.

use md5::{Digest, Md5};
use rsf_proto::generated::protobuf::PrefabData;

/// port: WorldSerialization.Hash
#[crate::probe::hit]
pub fn world_checksum(prefabs: &[PrefabData]) -> String {
    let mut c = Checksum::default();
    for p in prefabs {
        c.add_u32(p.id);
        for v in [&p.position, &p.rotation, &p.scale] {
            c.add_f32(v.x, 3);
            c.add_f32(v.y, 3);
            c.add_f32(v.z, 3);
        }
    }
    c.md5()
}

/// Vanilla's Checksum (Facepunch.System).
#[derive(Debug, Default)]
pub struct Checksum(Vec<u8>);

impl Checksum {
    /// `Add(float, bytes)`: the top `bytes` bytes of the little-endian float, low to high.
    pub fn add_f32(&mut self, f: f32, bytes: usize) {
        let b = if f == 0.0 { 0f32 } else { f }.to_le_bytes();
        let skip = 4 - bytes.min(4);
        self.0.extend_from_slice(&b[skip..]);
    }

    pub fn add_u32(&mut self, u: u32) {
        self.0.extend_from_slice(&u.to_le_bytes());
    }

    /// Lowercase hex, as `BytesToString`.
    pub fn md5(&self) -> String {
        Md5::digest(&self.0)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}
