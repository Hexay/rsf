//! The AssetBundle object (class 142): container of project path -> path id, the only place
//! original asset paths survive. Read by hand layout because `m_PreloadTable` can hold millions
//! of PPtrs that a `Value` tree would box one by one.

use crate::reader::{Reader, bad};
use crate::serialized::{CLASS_ASSETBUNDLE, Object};
use crate::{Located, Resolver, SectionId};
use std::io;

/// The object some section's AssetBundle container lists under `path` (lowercase project path).
pub fn find<'a>(res: &'a Resolver<'a>, path: &str) -> Option<Located<'a>> {
    let ids: Vec<SectionId> = res.ids().collect();
    ids.into_iter().find_map(|id| {
        let s = res.section(id).ok()?;
        let path_id =
            s.sf.objects
                .iter()
                .filter(|o| o.class_id == CLASS_ASSETBUNDLE)
                .filter_map(|o| read(&s.data, o).ok())
                .flatten()
                .find(|e| e.path == path)?
                .path_id;
        let object = res.object(id, path_id).ok()??;
        Some(Located {
            section: id,
            object,
        })
    })
}

pub struct Entry {
    pub path: String,
    pub path_id: i64,
}

fn string(r: &mut Reader<'_>) -> io::Result<String> {
    let len = r.i32_le()?;
    if !(0..=4096).contains(&len) {
        return Err(bad("implausible string length"));
    }
    let s = String::from_utf8_lossy(r.take(len as usize)?).into_owned();
    r.align(4)?;
    Ok(s)
}

/// `data` is the whole serialized file holding `o`.
pub fn read(data: &[u8], o: &Object) -> io::Result<Vec<Entry>> {
    let mut r = Reader::window(data, o.start, o.start + o.size as usize)?;
    let _name = string(&mut r)?;
    let preload = r.i32_le()?;
    if !(0..=50_000_000).contains(&preload) {
        return Err(bad("implausible preload table size"));
    }
    r.skip(preload as usize * 12)?; // PPtr { fileID i32, pathID i64 }, packed

    let count = r.i32_le()?;
    if !(0..=1_000_000).contains(&count) {
        return Err(bad("implausible container size"));
    }
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let path = string(&mut r)?;
        r.skip(12)?; // preloadIndex, preloadSize, fileID
        let path_id = r.i64_le()?;
        // Keys are lowercase project paths; anything else means the layout drifted.
        if !path.starts_with("assets/") {
            return Err(bad("container entry is not an asset path"));
        }
        out.push(Entry { path, path_id });
    }
    Ok(out)
}
