//! Objects in the client's loose `RustClient_Data/resources.assets` (no type trees; the Rust
//! Render Pipeline's pass shaders and LUTs live there, not in the bundles).

use crate::serialized::CLASS_TEXTURE2D;
use crate::typed::{Cursor, Decode, StreamInfo, Texture2D};
use crate::upload::{self, GpuTexture, Role};
use crate::{Resolver, install};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

fn data_dir() -> io::Result<PathBuf> {
    let dir = install::client_bundles()
        .ok_or_else(|| io::Error::other("no Rust client install found"))?;
    Ok(dir
        .parent()
        .ok_or_else(|| io::Error::other("bundles dir has no parent"))?
        .join("RustClient_Data"))
}

/// The bytes of `resources.assets`.
pub fn resources_assets() -> io::Result<Vec<u8>> {
    data_file("resources.assets")
}

/// The bytes of a file in `RustClient_Data` (`resources.assets`, `globalgamemanagers.assets`).
pub fn data_file(name: &str) -> io::Result<Vec<u8>> {
    let path = data_dir()?.join(name);
    std::fs::read(&path).map_err(|e| io::Error::other(format!("{}: {e}", path.display())))
}

fn read_range(path: &std::path::Path, offset: u64, size: usize) -> io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(path)?;
    f.seek(SeekFrom::Start(offset))?;
    let mut out = vec![0; size];
    f.read_exact(&mut out)?;
    Ok(out)
}

/// A Texture2D by name from `resources.assets` (`data`; streamed bytes from the `.resS` beside
/// it), uploaded as stored (`Role::Color`, every mip). `res` lends a bundle for the decoder.
pub fn texture(res: &Resolver<'_>, data: &[u8], name: &str) -> io::Result<GpuTexture> {
    let sf = crate::serialized::read(data)?;
    let any = res
        .ids()
        .next()
        .ok_or_else(|| io::Error::other("empty library"))?;
    let mut last_err = String::new();
    for o in sf.objects.iter().filter(|o| o.class_id == CLASS_TEXTURE2D) {
        // No type trees here, so no tree hash to check: the bundles' decoder (same Unity build)
        // is trusted, with the exact-consumption check as the guard.
        let decoded = Cursor::new(data, o.start, o.start + o.size as usize).and_then(|mut c| {
            let t = Texture2D::decode(&mut c)?;
            c.finish()?;
            Ok(t)
        });
        let t = match decoded {
            Ok(t) => t,
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        if t.name != name {
            continue;
        }
        let bytes = if t.stream.is_streamed() {
            let path = data_dir()?.join(t.stream.path.as_ref());
            read_range(&path, t.stream.offset, t.stream.size as usize)?
        } else {
            t.image_data.to_vec()
        };
        let inline = Texture2D {
            image_data: &bytes,
            stream: StreamInfo {
                offset: 0,
                size: 0,
                path: "".into(),
            },
            ..t
        };
        return upload::texture2d(&inline, res.bundle(any), Role::Color);
    }
    Err(io::Error::other(format!(
        "no Texture2D {name:?} in resources.assets (last decode error: {last_err})"
    )))
}
