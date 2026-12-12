//! HitchTrough: its two hitch spots' entity refs, saved in `ioEntity.genericEntRef1/2`. The water
//! storage child is spawned by the server's children (truth children.json).

/// The `hitchSpots[0..2].hitchableEntRef` uids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hitch {
    pub refs: [u64; 2],
}

/// port: HitchTrough.Save — (`genericEntRef1`, `genericEntRef2`).
pub fn save_hitch(h: &Hitch) -> (u64, u64) {
    crate::env::mark("HitchTrough.Save");
    (h.refs[0], h.refs[1])
}

/// port: HitchTrough.Load — only a record with an `ioEntity`.
pub fn load_hitch(h: &mut Hitch, io: Option<(u64, u64)>) {
    if let Some((a, b)) = io {
        h.refs = [a, b];
    }
}
