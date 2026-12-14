//! `World.Size` for a vector recorded on another map than the bench's: the copies ours holds
//! (`WorldInfo.size`, `HeightMap.size`, `TerrainLayers.size`) take it together. The samples would
//! still be the bench map's, so the resized maps hold none, and a fn that reads one can't run
//! (`no_samples`). The spawn handler's own layers and the physics terrain stay the bench's.

use std::any::Any;
use std::cell::RefCell;

use super::World;
use super::fields::UNMODELLED;
use crate::probe::{V, inventory};
use crate::watch::Static;
use crate::world::height::NO_SAMPLES;
use crate::world::layers::TerrainLayers;
use crate::world::{HeightMap, WorldInfo};

struct BenchMap {
    size: u32,
    height: HeightMap,
    layers: Option<TerrainLayers>,
}

thread_local! {
    static BENCH: RefCell<Option<BenchMap>> = const { RefCell::new(None) };
}

inventory::submit! {
    Static {
        path: "World._size",
        // null when the copies differ
        read: |w| w.get_resource::<WorldInfo>().filter(|i| i.height.size() == i.size as f32).map_or(V::Null, |i| V::Int(i.size.into())),
        set: Some(|w, v| set(w, v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|&n| n > 0).ok_or_else(|| format!("not a map size: {v}"))?)),
    }
}

pub fn set(w: &mut World, size: u32) -> Result<(), String> {
    let mut info = w.get_resource_mut::<WorldInfo>().ok_or(UNMODELLED)?;
    if info.size == size {
        return Ok(());
    }
    let resized = info.height.without_samples(size);
    let (size_was, height) = (std::mem::replace(&mut info.size, size), std::mem::replace(&mut info.height, resized));
    let layers = w.remove_resource::<TerrainLayers>();
    if let Some(l) = &layers {
        w.insert_resource(l.without_samples(size));
    }
    BENCH.with(|b| _ = b.borrow_mut().get_or_insert(BenchMap { size: size_was, height, layers }));
    Ok(())
}

/// The bench's own size and samples again.
pub fn restore(w: &mut World) {
    let Some(b) = BENCH.take() else { return };
    if let Some(mut info) = w.get_resource_mut::<WorldInfo>() {
        (info.size, info.height) = (b.size, b.height);
    }
    if let Some(l) = b.layers {
        w.insert_resource(l);
    }
}

/// A port's panic from reading a sample the resized maps lack: the skip reason.
pub fn no_samples(panic: &(dyn Any + Send)) -> Option<String> {
    let text = panic.downcast_ref::<String>()?;
    text.starts_with(NO_SAMPLES).then(|| rsf_vectors::reason::unrecorded("the terrain of the recorded map"))
}
