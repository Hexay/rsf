//! Compiles PhysX 4.1.2 from `PHYSX_SRC` (default `<repo>/out/physx/src`, fetched by
//! `tools/physx-fetch.sh`) plus `cpp/shim.cpp` into one static library.
//! Flags: see research/physx-spike.md § Build.

use std::path::{Path, PathBuf};

const MODULES: &[&str] = &[
    "foundation", "common", "geomutils", "lowlevel", "lowlevelaabb", "lowleveldynamics",
    "simulationcontroller", "scenequery", "physx", "physxcooking", "physxextensions", "task", "pvd",
    "fastxml", "filebuf", "physxmetadata",
];
const SKIP_DIRS: &[&str] = &["windows", "gpu", "device", "neon"];

fn walk(dir: &Path, cpp: &mut Vec<PathBuf>, inc: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
    entries.sort();
    let mut has_header = false;
    for p in entries {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(&p, cpp, inc);
            }
        } else if name.ends_with(".cpp") {
            cpp.push(p);
        } else if name.ends_with(".h") {
            has_header = true;
        }
    }
    if has_header {
        inc.push(dir.to_path_buf());
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=PHYSX_SRC");
    println!("cargo:rerun-if-changed=cpp");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = std::env::var("PHYSX_SRC")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest.join("../../out/physx/src"));
    let source = src.join("physx/source");
    assert!(source.is_dir(), "no PhysX source at {}: run tools/physx-fetch.sh or set PHYSX_SRC", src.display());

    let (mut cpp, mut inc) = (Vec::new(), Vec::new());
    for m in MODULES {
        walk(&source.join(m), &mut cpp, &mut inc);
    }
    // Linux device code: only the unix variants.
    cpp.push(source.join("physx/src/device/linux/PhysXIndicatorLinux.cpp"));
    inc.push(source.join("physx/src/device"));

    // `PHYSX_FLAGS`: extra compiler flags for codegen experiments (part of the core's rebuild key).
    println!("cargo:rerun-if-env-changed=PHYSX_FLAGS");
    let extra = std::env::var("PHYSX_FLAGS").unwrap_or_default();
    let build = || {
        let mut b = cc::Build::new();
        b.cpp(true)
            .compiler("clang++")
            .opt_level(3)
            .debug(false)
            .warnings(false)
            .include(src.join("physx/include"))
            .include(src.join("pxshared/include"))
            .includes(&inc)
            .define("NDEBUG", None)
            .define("PX_SUPPORT_PVD", "0")
            .define("PX_PHYSX_STATIC_LIB", None)
            .define("PX_COOKING", None)
            .define("DISABLE_CUDA_PHYSX", None);
        for f in [
            "-std=c++11", "-fno-rtti", "-fno-exceptions", "-fno-strict-aliasing", "-w",
            "-msse2", "-mno-fma", "-ffp-contract=off", "-fno-fast-math",
        ] {
            b.flag(f);
        }
        for f in extra.split_whitespace() {
            b.flag(f);
        }
        b
    };
    let mut shim: Vec<PathBuf> = std::fs::read_dir(manifest.join("cpp")).unwrap().flatten().map(|e| e.path()).collect();
    shim.retain(|p| p.extension().is_some_and(|e| e == "cpp"));
    shim.sort();
    build().files(&shim).compile("rsfphysx_shim");
    // PhysX itself (~4 min) only when OUT_DIR has no copy built from this source path; the shim
    // links first so its references resolve against it.
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let stamp = out.join("physx-core.stamp");
    let key = format!("{}\n{extra}", src.display());
    if std::fs::read_to_string(&stamp).ok().as_deref() != Some(key.as_str()) || !out.join("librsfphysx_core.a").is_file() {
        build().files(&cpp).compile("rsfphysx_core");
        std::fs::write(&stamp, key).unwrap();
    } else {
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=rsfphysx_core");
    }
    println!("cargo:rustc-link-lib=stdc++");
    println!("cargo:rustc-link-lib=pthread");
    println!("cargo:rustc-link-lib=dl");
}
