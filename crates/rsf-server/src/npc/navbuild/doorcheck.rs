//! `+rsf.navtiles` door-flag check: ours' `SetDoorPolyFlags` writes against vanilla's recorded
//! ones (default navmesh), matched by frame, inputs' bits and changed-poly count.

use std::collections::HashMap;

use rsf_nav::edit::DoorObb;
use rsf_nav::replay::{f, v3};

/// One write's identity: frame, area, state, centre/half-extents/axis/owner bits, owners, out.
type Key = (u64, i32, i32, [u32; 3], [u32; 3], [u32; 2], [u32; 3], usize, usize);

fn bits(v: [f32; 3]) -> [u32; 3] {
    v.map(f32::to_bits)
}

fn key(frame: u64, d: &DoorObb, out: usize) -> Key {
    let axis = [d.axis[0].to_bits(), d.axis[1].to_bits()];
    (frame, d.area, d.state, bits(d.center), bits(d.half_extents), axis, bits(d.owner), d.owners.len(), out)
}

#[derive(Default)]
pub struct DoorCheck {
    want: HashMap<Key, usize>,
    /// Vanilla's write count per (frame, owner bits): to tell a missing write from a differing one.
    by_door: HashMap<(u64, [u32; 3]), Vec<Key>>,
    recorded: usize,
    pub equal: usize,
    /// Ours' writes vanilla made for the same door in the same frame, inputs or count differing.
    pub differ: usize,
    pub extra: usize,
}

impl DoorCheck {
    pub fn load(recs: &[rsf_nav::replay::NavRec]) -> Self {
        let mut c = Self::default();
        for r in recs.iter().filter(|r| r.name == "SetDoorPolyFlags") {
            let v = &r.v;
            let (Some(center), Some(half), Some(owner), Some(a)) = (v3(v.get("center")), v3(v.get("halfExtents")), v3(v.get("ownerPos")), v.get("axis").and_then(|a| a.as_array())) else { continue };
            let int = |k: &str| v.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
            let owners = v.get("owners").and_then(|o| o.as_array()).map_or(0, Vec::len);
            let axis = [a.first().and_then(f).unwrap_or(0.0), a.get(1).and_then(f).unwrap_or(0.0)];
            let d = DoorObb { center, half_extents: half, axis, state: int("state") as i32, area: int("area") as i32, owner, owners: vec![[0.0; 3]; owners], max_out: 0 };
            let frame = r.frame.unwrap_or(0);
            let k = key(frame, &d, int("outRefCount").max(0) as usize);
            *c.want.entry(k).or_default() += 1;
            c.by_door.entry((frame, bits(owner))).or_default().push(k);
            c.recorded += 1;
        }
        c
    }

    /// Ours wrote `d` at det frame `frame`, changing `out` polys.
    pub fn write(&mut self, frame: u64, d: &DoorObb, out: usize) {
        let k = key(frame, d, out);
        let door = self.by_door.get_mut(&(frame, bits(d.owner))).filter(|v| !v.is_empty());
        let verdict = match (self.want.get_mut(&k).filter(|n| **n > 0), door) {
            (Some(n), Some(v)) => {
                *n -= 1;
                if let Some(i) = v.iter().position(|x| *x == k) {
                    v.remove(i);
                }
                self.equal += 1;
                "equal".to_owned()
            }
            (_, Some(v)) => {
                // the same area's write, else the door's first left
                let i = v.iter().position(|x| x.1 == k.1).unwrap_or(0);
                let w = v.remove(i);
                self.differ += 1;
                format!("differ: vanilla {w:?}, ours {k:?}")
            }
            _ => {
                self.extra += 1;
                "ours only".to_owned()
            }
        };
        tracing::debug!(target: "rsf_server::navbuild", "door check f{frame} {:?} area {} state {} out {out}: {verdict}", d.owner, d.area, d.state);
    }

    pub fn summary(&self) -> String {
        let missing: usize = self.by_door.values().map(Vec::len).sum();
        let inert = self.by_door.values().flatten().filter(|k| k.8 == 0).count();
        format!("door writes: {} equal, {} differ, {} ours-only, {} vanilla-only ({inert} changing no polys), of {} recorded", self.equal, self.differ, self.extra, missing, self.recorded)
    }
}
