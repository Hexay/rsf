//! Loading off the main thread. One loader thread owns the caches (`state`) and walks prefabs,
//! which is cheap and sequential; each mesh conversion and texture decode it queues runs as a
//! rayon task (`jobs`). Everything returns to the main thread as [`Loaded`] messages, which
//! `receive` moves into Bevy's asset storages a frame budget at a time.

pub mod jobs;
pub mod receive;
pub mod state;

use crate::assets::AssetDb;
use crate::prefab::walk::{self, WalkOptions};
use crate::terrain::binding::TerrainBinding;
use bevy::asset::Handle;
use bevy::image::Image;
use bevy::prelude::Resource;
use crossbeam_channel::{Receiver, Sender, unbounded};
use jobs::{Loaded, TextureJob, run_mesh, run_texture};
use state::{Jobs, LoadState, Providers};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub enum Request {
    Prefab(String),
    /// Re-decode a texture at another size (streaming).
    Texture(TextureJob),
}

/// The main thread's end of the loader.
#[derive(Resource, Clone)]
pub struct LoaderLink {
    tx: Sender<Request>,
    pub rx: Receiver<Loaded>,
    /// Requests and jobs not finished yet.
    busy: Arc<AtomicUsize>,
}

impl LoaderLink {
    pub fn request(&self, r: Request) {
        self.busy.fetch_add(1, Ordering::SeqCst);
        if self.tx.send(r).is_err() {
            self.busy.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Nothing requested is still being loaded or waiting to be received.
    pub fn is_idle(&self) -> bool {
        self.busy.load(Ordering::SeqCst) == 0 && self.rx.is_empty()
    }
}

pub struct LoaderConfig {
    pub providers: Providers,
    pub white: Handle<Image>,
    /// Initial texture size cap (`u32::MAX`: full chains).
    pub start_dim: u32,
    pub everything: bool,
    /// Material name substring rendered grey (fidelity self-test).
    pub grey: Option<String>,
    /// Opaque materials render into the RRP G-buffer (`crate::rrp`) instead of forward PBR.
    pub deferred: bool,
    /// Which shaders draw through their translated pass (deferred only).
    pub materials: crate::mat_xlate::route::Force,
    pub terrain: TerrainBinding,
}

/// Starts the loader thread; it runs until every [`LoaderLink`] is dropped.
pub fn spawn_loader_thread(db: AssetDb, cfg: LoaderConfig) -> io::Result<LoaderLink> {
    let (tx, requests) = unbounded::<Request>();
    let (out, rx) = unbounded::<Loaded>();
    let busy = Arc::new(AtomicUsize::new(0));
    let link = LoaderLink {
        tx,
        rx,
        busy: busy.clone(),
    };
    let mut st = LoadState::new(db, cfg.providers, cfg.white, cfg.terrain, cfg.start_dim);
    st.grey = cfg.grey;
    st.deferred = cfg.deferred;
    st.xlate.force = cfg.materials;
    std::thread::Builder::new()
        .name("rsf-loader".into())
        .spawn(move || serve_requests(st, &requests, &out, &busy, cfg.everything))?;
    Ok(link)
}

fn serve_requests(
    mut st: LoadState,
    requests: &Receiver<Request>,
    out: &Sender<Loaded>,
    busy: &Arc<AtomicUsize>,
    everything: bool,
) {
    for req in requests {
        match req {
            Request::Prefab(path) => {
                let msg = match st.db.catalog.find(&path) {
                    Some(root) => {
                        let mut def = walk::build(&mut st, &path, root, WalkOptions { everything });
                        def.warnings.append(&mut st.xlate.warnings);
                        Loaded::Prefab(Arc::new(def))
                    }
                    None => Loaded::PrefabMissing(path, "not in the catalog".into()),
                };
                _ = out.send(msg);
                dispatch_jobs(st.take_jobs(), st.db, out, busy);
            }
            Request::Texture(job) => {
                dispatch_jobs(
                    Jobs {
                        textures: vec![job],
                        ..Jobs::default()
                    },
                    st.db,
                    out,
                    busy,
                );
            }
        }
        busy.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Sends ready materials now and runs every mesh and texture job on the rayon pool.
fn dispatch_jobs(jobs: Jobs, db: AssetDb, out: &Sender<Loaded>, busy: &Arc<AtomicUsize>) {
    for m in jobs.materials {
        _ = out.send(Loaded::Material(Box::new(m)));
    }
    let run = |work: Box<dyn FnOnce() -> Loaded + Send>| {
        busy.fetch_add(1, Ordering::SeqCst);
        let (out, busy) = (out.clone(), busy.clone());
        rayon::spawn(move || {
            _ = out.send(work());
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    };
    for job in jobs.meshes {
        run(Box::new(move || run_mesh(db, job)));
    }
    for job in jobs.textures {
        run(Box::new(move || run_texture(db, job)));
    }
}
