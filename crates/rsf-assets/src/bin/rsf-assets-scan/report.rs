//! One-screen summary printing and process memory figures.

use crate::stats::Stats;

pub struct BundleRow {
    pub name: String,
    pub bytes: u64,
    pub sections: usize,
    pub section_errors: usize,
    /// Bytes of 0x200 padding before block 0 (what the old reader called "skew").
    pub pad: u64,
    pub stats: Stats,
}

fn class_name(id: i32) -> &'static str {
    match id {
        1 => "GameObject",
        4 => "Transform",
        21 => "Material",
        23 => "MeshRenderer",
        28 => "Texture2D",
        33 => "MeshFilter",
        43 => "Mesh",
        48 => "Shader",
        49 => "TextAsset",
        64 => "MeshCollider",
        65 => "BoxCollider",
        72 => "ComputeShader",
        74 => "AnimationClip",
        83 => "AudioClip",
        89 => "Cubemap",
        90 => "Avatar",
        91 => "AnimatorController",
        95 => "Animator",
        108 => "Light",
        114 => "MonoBehaviour",
        115 => "MonoScript",
        117 => "Texture3D",
        137 => "SkinnedMeshRenderer",
        142 => "AssetBundle",
        187 => "Texture2DArray",
        198 => "ParticleSystem",
        199 => "ParticleSystemRenderer",
        205 => "LODGroup",
        213 => "Sprite",
        222 => "CanvasRenderer",
        224 => "RectTransform",
        _ => "",
    }
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / 1e9
}

pub fn print(rows: &[BundleRow], total: &Stats, open_secs: f64, total_secs: f64, parse: bool) {
    println!(
        "{:<34} {:>7} {:>4} {:>10} {:>6} {:>3}",
        "bundle", "GB", "SFs", "objects", "fails", "pad"
    );
    for r in rows {
        let err = if r.section_errors > 0 {
            format!("  {} SF errors", r.section_errors)
        } else {
            String::new()
        };
        println!(
            "{:<34} {:>7.2} {:>4} {:>10} {:>6} {:>3}{err}",
            r.name,
            gb(r.bytes),
            r.sections,
            r.stats.total_objects(),
            r.stats.total_failures(),
            r.pad
        );
    }
    let bytes: u64 = rows.iter().map(|r| r.bytes).sum();
    let sections: usize = rows.iter().map(|r| r.sections).sum();
    println!(
        "{:<34} {:>7.2} {:>4} {:>10} {:>6}\n",
        format!("TOTAL ({} bundles)", rows.len()),
        gb(bytes),
        sections,
        total.total_objects(),
        total.total_failures()
    );

    let mut classes: Vec<(&i32, &u64)> = total.objects.iter().collect();
    classes.sort_by(|a, b| b.1.cmp(a.1));
    println!("top classes ({} distinct):", classes.len());
    for chunk in classes.chunks(3).take(8) {
        let cells: Vec<String> = chunk
            .iter()
            .map(|(id, n)| format!("{:>5} {:<20} {:>9}", id, class_name(**id), n))
            .collect();
        println!("  {}", cells.join("  "));
    }

    if parse {
        println!("\ntypetree failures by class:");
        for (id, n) in &total.failures {
            let first = total.first_error.get(id).map_or("", String::as_str);
            println!("  {:>5} {:<16} {:>6}  e.g. {first}", id, class_name(*id), n);
        }
        if let Some(content) = rows.iter().find(|r| r.name.ends_with("content.bundle")) {
            let mono = |m: &std::collections::BTreeMap<i32, u64>| m.get(&114).copied().unwrap_or(0);
            println!(
                "content.bundle MonoBehaviours: {} ({} failed)",
                mono(&content.stats.objects),
                mono(&content.stats.failures)
            );
        }
        println!(
            "mesh AABB check (sampled): {}/{} match, {} streamed from .resS",
            total.meshes_matched, total.meshes_checked, total.meshes_streamed
        );
    }

    let (ws, private) = peak_memory();
    println!(
        "\nelapsed {total_secs:.1}s (open+index {open_secs:.1}s); peak working set {:.2} GB \
         (mostly mapped file pages), peak private {:.2} GB",
        gb(ws),
        gb(private)
    );
}

/// (peak working set, peak private commit) in bytes; zeros where unsupported.
#[cfg(windows)]
fn peak_memory() -> (u64, u64) {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>();
    // SAFETY: POD out-struct of the size passed; the pseudo-handle needs no closing.
    unsafe {
        let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size as u32) == 0 {
            return (0, 0);
        }
        (c.PeakWorkingSetSize as u64, c.PeakPagefileUsage as u64)
    }
}

#[cfg(not(windows))]
fn peak_memory() -> (u64, u64) {
    (0, 0)
}
