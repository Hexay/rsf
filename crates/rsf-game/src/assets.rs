//! The player's client install, mapped once for the life of the process. The library, resolver
//! and catalog are leaked on purpose: they live until exit anyway, and `'static` borrows let
//! loader threads read the mmap'd bundles without owning or copying them.

use bevy::prelude::Resource;
use rsf_assets::catalog::{self, Catalog};
use rsf_assets::{Library, Resolver};
use std::io;
use std::path::Path;

#[derive(Resource, Clone, Copy)]
pub struct AssetDb {
    pub res: &'static Resolver<'static>,
    pub catalog: &'static Catalog<'static>,
}

impl AssetDb {
    /// Maps every bundle under `dir`, indexes it and builds the prefab catalog, leaking all three.
    pub fn open_leaked(dir: &Path) -> io::Result<Self> {
        let lib: &'static Library = Box::leak(Box::new(Library::open_dir(dir)?));
        let res: &'static Resolver<'static> = Box::leak(Box::new(Resolver::new(lib)));
        let catalog: &'static Catalog<'static> = Box::leak(Box::new(catalog::build(res)));
        Ok(Self { res, catalog })
    }
}
