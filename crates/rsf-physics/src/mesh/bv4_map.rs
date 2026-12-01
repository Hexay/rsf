//! The `.bv4` sidecar mapped read-only, each mesh's tree parsed on its first sweep: every
//! concurrent replay shares the file's pages instead of holding its own ~75 MiB of trees
//! (research/speed/agent-time.md § Replay memory). Installs must replace the file by rename
//! (docs/physics/PHYSICS.md § Installing a bake); [`Mapped::check`] catches an in-place rewrite.

use std::fs::{File, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use super::TriMesh;
use super::bv4::{self, Bv4};
use crate::math::Aabb;

pub struct Mapped {
    map: memmap2::Mmap,
    file: File,
    path: PathBuf,
    id: (u64, u64, Option<SystemTime>),
}

/// One mesh's entry in a [`Mapped`] sidecar.
pub struct Lazy {
    file: Arc<Mapped>,
    at: usize,
}

fn id(m: &Metadata) -> (u64, u64, Option<SystemTime>) {
    #[cfg(unix)]
    let ino = std::os::unix::fs::MetadataExt::ino(m);
    #[cfg(not(unix))]
    let ino = 0;
    (ino, m.len(), m.modified().ok())
}

impl Mapped {
    pub fn open(path: &Path) -> io::Result<Arc<Self>> {
        let file = File::open(path)?;
        let id = id(&file.metadata()?);
        // SAFETY: a read-only map; the file is only ever replaced by rename (PHYSICS.md), which
        // leaves this inode's pages intact, and `check` refuses to parse after an in-place write.
        let map = unsafe { memmap2::Mmap::map(&file)? };
        Ok(Arc::new(Self { map, file, path: path.to_owned(), id }))
    }

    /// Attaches every entry whose hash matches its mesh, unparsed; returns how many did and how
    /// many entries carried a tree (as [`bv4::read_sidecar`]).
    pub fn attach(self: &Arc<Self>, meshes: &[Arc<TriMesh>]) -> Result<(usize, usize), String> {
        bv4::scan_sidecar(&self.map, meshes, |mesh, b, at| {
            mesh.set_bv4_lazy(Lazy { file: self.clone(), at }, Aabb::of_points(b.vertices.iter().copied()))
        })
    }

    /// Panics when the mapped file's inode, size or mtime changed since [`Self::open`]: its
    /// pages may no longer hold the trees the load checked.
    fn check(&self) {
        let now = self.file.metadata().map(|m| id(&m));
        if now.as_ref().ok() != Some(&self.id) {
            panic!(
                "{}: rewritten in place while mapped (was {:?}, now {now:?}); install bakes by rename only (docs/physics/PHYSICS.md § Installing a bake)",
                self.path.display(),
                self.id
            );
        }
    }
}

impl std::fmt::Debug for Lazy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Lazy({} @ {})", self.file.path.display(), self.at)
    }
}

impl Lazy {
    pub fn parse(&self) -> Bv4 {
        self.file.check();
        match bv4::entry_at(&self.file.map, self.at) {
            Some(b) => b,
            None => panic!("{}: entry at {} no longer parses", self.file.path.display(), self.at),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    fn mesh(dx: f32) -> Option<Arc<TriMesh>> {
        TriMesh::new(vec![v3(dx, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)], &[0, 1, 2]).map(Arc::new)
    }

    #[test]
    fn a_mapped_tree_parses_as_the_read_one_and_refuses_a_rewrite() -> Result<(), String> {
        let (a, b) = (mesh(0.0).ok_or("mesh")?, mesh(0.5).ok_or("mesh")?);
        let tree = |m: &TriMesh| Bv4 { nodes: vec![7, 8], init_data: 3, vertices: m.vertices().to_vec(), triangles: vec![[0, 1, 2]], remap: vec![0], ..Bv4::default() };
        let bytes = bv4::write_sidecar(&[(bv4::mesh_hash(&a), Some(tree(&a))), (bv4::mesh_hash(&b), Some(tree(&b)))]);
        let path = std::env::temp_dir().join(format!("rsf-bv4map-{}.bv4", std::process::id()));
        std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        let (ea, eb) = (mesh(0.0).ok_or("mesh")?, mesh(0.5).ok_or("mesh")?);
        assert_eq!(bv4::read_sidecar(&bytes, &[ea.clone(), eb.clone()])?, (2, 2));
        let mapped = Mapped::open(&path).map_err(|e| e.to_string())?;
        assert_eq!(mapped.attach(&[a.clone(), b.clone()])?, (2, 2));
        assert_eq!(a.local_bounds(), ea.local_bounds());
        assert_eq!(format!("{:?}", a.bv4()), format!("{:?}", ea.bv4()));
        std::fs::write(&path, [bytes.as_slice(), b"x"].concat()).map_err(|e| e.to_string())?;
        let rewritten = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b.bv4().is_some()));
        assert!(rewritten.is_err(), "an in-place rewrite must panic, not parse");
        _ = std::fs::remove_file(&path);
        Ok(())
    }
}
