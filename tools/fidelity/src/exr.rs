//! Minimal OpenEXR writer (scanline, uncompressed, 32-bit float RGBA): rsf-game's pass dumps
//! without an image-codec dependency. Reading (RenderDoc's EXRs too) goes through `image`'s
//! EXR decoder (`passes::load_exr`).

use std::io::{self, Write};
use std::path::Path;

fn attr(out: &mut Vec<u8>, name: &str, ty: &str, value: &[u8]) {
    out.extend_from_slice(name.as_bytes());
    out.push(0);
    out.extend_from_slice(ty.as_bytes());
    out.push(0);
    out.extend_from_slice(&(value.len() as i32).to_le_bytes());
    out.extend_from_slice(value);
}

fn box2i(w: u32, h: u32) -> Vec<u8> {
    [0i32, 0, w as i32 - 1, h as i32 - 1]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

/// Encodes `w` x `h` RGBA pixels (row-major, top row first) as an EXR file image.
pub fn encode_rgba(w: u32, h: u32, px: &[[f32; 4]]) -> Vec<u8> {
    assert_eq!(px.len(), (w * h) as usize, "pixel count");
    let mut out = vec![0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0];
    // Channels are stored in alphabetical order.
    let order = [("A", 3usize), ("B", 2), ("G", 1), ("R", 0)];
    let mut ch = Vec::new();
    for (n, _) in order {
        ch.extend_from_slice(n.as_bytes());
        ch.push(0);
        ch.extend_from_slice(&2i32.to_le_bytes()); // FLOAT
        ch.extend_from_slice(&[0, 0, 0, 0]); // pLinear + reserved
        ch.extend_from_slice(&1i32.to_le_bytes());
        ch.extend_from_slice(&1i32.to_le_bytes());
    }
    ch.push(0);
    attr(&mut out, "channels", "chlist", &ch);
    attr(&mut out, "compression", "compression", &[0]);
    attr(&mut out, "dataWindow", "box2i", &box2i(w, h));
    attr(&mut out, "displayWindow", "box2i", &box2i(w, h));
    attr(&mut out, "lineOrder", "lineOrder", &[0]);
    attr(&mut out, "pixelAspectRatio", "float", &1f32.to_le_bytes());
    attr(&mut out, "screenWindowCenter", "v2f", &[0; 8]);
    attr(&mut out, "screenWindowWidth", "float", &1f32.to_le_bytes());
    out.push(0);
    let line_bytes = 8 + 16 * w as u64;
    let table_end = out.len() as u64 + 8 * h as u64;
    for y in 0..h as u64 {
        out.extend_from_slice(&(table_end + y * line_bytes).to_le_bytes());
    }
    for y in 0..h as usize {
        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&((16 * w) as i32).to_le_bytes());
        let row = &px[y * w as usize..(y + 1) * w as usize];
        for (_, c) in order {
            for p in row {
                out.extend_from_slice(&p[c].to_le_bytes());
            }
        }
    }
    out
}

pub fn write_rgba(path: &Path, w: u32, h: u32, px: &[[f32; 4]]) -> io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::File::create(path)?.write_all(&encode_rgba(w, h, px))
}

#[cfg(all(test, feature = "compare"))]
mod tests {
    #[test]
    fn image_crate_reads_it_back() -> Result<(), String> {
        let px: Vec<[f32; 4]> = (0..6)
            .map(|i| [i as f32, -0.5, 1e-3 * i as f32, 1.0])
            .collect();
        let bytes = super::encode_rgba(3, 2, &px);
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::OpenExr)
            .map_err(|e| e.to_string())?
            .into_rgba32f();
        assert_eq!(img.dimensions(), (3, 2));
        for (i, p) in img.pixels().enumerate() {
            assert_eq!(p.0, px[i], "pixel {i}");
        }
        Ok(())
    }
}
