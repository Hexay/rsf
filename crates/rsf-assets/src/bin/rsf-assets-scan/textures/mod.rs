//! Texture modes. `--verify-crunch`: a census of every texture's format, an upload dry-run of the
//! non-crunched ones, and every crunched Texture2D unpacked to BC blocks by `rsf_assets::crunch`,
//! decoded and compared with texture2ddecoder's direct crunch -> RGBA decode.
//! `--array-check <dir>`: Texture2DArray slices decoded as BC3 and as BC7 (see `arrays`).

mod arrays;
mod census;
mod crunch;
mod png;

use rsf_assets::serialized::Object;
use rsf_assets::{Bundle, Section};
use std::error::Error;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One object of interest: (bundle, section, object).
pub struct Item<'s, 'a> {
    pub bundle: &'s Bundle,
    pub section: &'s Section<'a>,
    pub object: &'s Object,
}

/// Every object of `class` across all sections.
fn items<'s, 'a>(
    bundles: &[&'s Bundle],
    sections: &'s [(usize, Section<'a>)],
    class: i32,
) -> Vec<Item<'s, 'a>> {
    sections
        .iter()
        .flat_map(|(bi, s)| {
            s.sf.objects
                .iter()
                .filter(move |o| o.class_id == class)
                .map(move |o| Item {
                    bundle: bundles[*bi],
                    section: s,
                    object: o,
                })
        })
        .collect()
}

/// Runs `f` over `items` on every core, merging per-thread `T`s with `merge`.
fn par<I: Sync, T: Default + Send>(
    items: &[I],
    f: impl Fn(&I, &mut T) + Sync,
    merge: impl Fn(&mut T, T) + Sync,
) -> T {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let out = Mutex::new(T::default());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                let mut local = T::default();
                while let Some(i) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    f(i, &mut local);
                }
                if let Ok(mut o) = out.lock() {
                    merge(&mut o, local);
                }
            });
        }
    });
    out.into_inner().unwrap_or_default()
}

pub fn verify_crunch(
    bundles: &[&Bundle],
    sections: &[(usize, Section<'_>)],
) -> Result<(), Box<dyn Error>> {
    census::run(bundles, sections);
    crunch::run(bundles, sections)
}

pub fn array_check(
    bundles: &[&Bundle],
    sections: &[(usize, Section<'_>)],
    out_dir: &Path,
) -> Result<(), Box<dyn Error>> {
    arrays::run(bundles, sections, out_dir)
}
