//! Compiles PhysX 4.1.2 from `PHYSX_SRC` (default `<repo>/out/physx/src`, fetched by
//! `tools/physx-fetch.sh`) plus `cpp/shim.cpp` into one static library.
//! Flags: see research/physx-spike.md § Build.

use std::path::{Path, PathBuf};

const MODULES: &[&str] = &[
    "foundation", "common", "geomutils", "lowlevel", "lowlevelaabb", "lowleveldynamics",
    "simulationcontroller", "scenequery", "physx", "physxcooking", "physxextensions", "task", "pvd",
    "fastxml", "filebuf", "physxmetadata", "physxvehicle",
];
const SKIP_DIRS: &[&str] = &["windows", "gpu", "device", "neon"];

/// (file, prepended declarations, (anchor, replacement) edits): compiled from patched copies in OUT_DIR.
type Patch = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

/// Unity's broadphase pairing (cpp/bvh_broadphase.cpp): AABBManager::finalizeUpdate hands the
/// broadphase the boxes rsfpx_bvh_boxes returns.
const BP_PATCH: &[Patch] = &[
    (
        "lowlevelaabb/src/BpAABBManager.cpp",
        "#include \"foundation/PxBounds3.h\"\nvoid rsfpx_bvh_boxes(const void*, const physx::PxBounds3*, const float*, const unsigned*, const unsigned*, unsigned, const unsigned*, unsigned, unsigned, const physx::PxBounds3**, const float**);\n",
        &[
            (
                "const BroadPhaseUpdateData updateData(",
                "const PxBounds3* rsfBounds = mBoundsArray.begin(); const PxReal* rsfCd = mContactDistance.begin();\n\trsfpx_bvh_boxes(this, rsfBounds, rsfCd, reinterpret_cast<const PxU32*>(mGroups.begin()), mAddedHandles.begin(), mAddedHandles.size(), mUpdatedHandles.begin(), mUpdatedHandles.size(), mBoundsArray.getCapacity(), &rsfBounds, &rsfCd);\n\tconst BroadPhaseUpdateData updateData(",
            ),
            ("mBoundsArray.begin(), mGroups.begin(),", "rsfBounds, mGroups.begin(),"),
            ("mContactDistance.begin(), mBoundsArray.getCapacity(),", "rsfCd, mBoundsArray.getCapacity(),"),
        ],
    ),
    // A region's 16-bit indices drop every collider past 64K, which a 4000 map has; 32 bits keep the pairs' order.
    (
        "lowlevelaabb/src/BpBroadPhaseMBP.cpp",
        "",
        &[
            ("#include \"BpBroadPhaseMBP.h\"", "#include \"BpBroadPhaseMBP.h\"\n#undef MBP_USE_WORDS\n#define MBP_Index PxU32"),
            ("PxU16\tmHandle;", "PxU32\tmHandle;"),
            (
                "regions[regionIndex].mBP->addObject(box, handle, isStatic!=0);\n\t\tnewHandles[nbNewHandles].mHandle = Ps::to16(BPHandle);",
                "regions[regionIndex].mBP->addObject(box, handle, isStatic!=0);\n\t\tnewHandles[nbNewHandles].mHandle = BPHandle;",
            ),
            (
                "addedRegion->addObject(box, handle, isStatic!=0);\n\t\tnewHandles[nbNewHandles].mHandle = Ps::to16(BPHandle);",
                "addedRegion->addObject(box, handle, isStatic!=0);\n\t\tnewHandles[nbNewHandles].mHandle = BPHandle;",
            ),
        ],
    ),
    (
        "geomutils/src/pcm/GuPCMTriangleContactGen.cpp",
        "",
        &[(
            "bool points1In0Penetration[3];",
            // GuPCMTriangleContactGen.cpp:877 TODO(exact): vanilla reads stale stack floats here, see PHYSICS.md
            "bool points1In0Penetration[3] = {false, false, false};",
        )],
    ),
    // port: PhysX-Custom's fast-moving threshold of a pair (UnityPlayer 0x1fe9c3c, 0x1fea4e2, 0x1fecdf0): the smaller
    // of the two shapes', a mesh's zero left out; NVIDIA's adds them.
    (
        "lowlevel/software/src/PxsCCD.cpp",
        "static float rsfpx_fast_moving(float a, float b, float cap) {\n\ta = a < 1e-5f ? 3.402823466e+38f : a;\n\tb = b < 1e-5f ? 3.402823466e+38f : b;\n\ta = a < b ? a : b;\n\treturn a < cap ? a : cap;\n}\n",
        &[
            (
                "PxMin(fastMovingThresh0 + fastMovingThresh1, ccdThreshold);\n\n\tPxReal toi = Gu::SweepShapeShape(",
                "rsfpx_fast_moving(fastMovingThresh0, fastMovingThresh1, ccdThreshold);\n\n\tPxReal toi = Gu::SweepShapeShape(",
            ),
            (
                "PxMin(fastMovingThresh0 + fastMovingThresh1, ccdThreshold);\n\n\tmToiType = eEstimate;",
                "rsfpx_fast_moving(fastMovingThresh0, fastMovingThresh1, ccdThreshold);\n\n\tmToiType = eEstimate;",
            ),
            ("PxMin(threshold0 + threshold1, mCCDThreshold);", "rsfpx_fast_moving(threshold0, threshold1, mCCDThreshold);"),
        ],
    ),
];

/// Writes each patched file into `out` and swaps it into `cpp`.
fn apply_patches(source: &Path, out: &Path, cpp: &mut [PathBuf]) {
    for (file, decl, edits) in BP_PATCH {
        let orig = source.join(file);
        let mut text = std::fs::read_to_string(&orig).unwrap();
        for (find, with) in *edits {
            assert_eq!(text.matches(find).count(), 1, "{file}: patch anchor {find:?} not unique");
            text = text.replacen(find, with, 1);
        }
        let stem = orig.file_stem().unwrap().to_string_lossy();
        let patched = out.join(format!("{stem}.rsf.cpp"));
        std::fs::write(&patched, format!("{decl}{text}")).unwrap();
        for p in cpp.iter_mut().filter(|p| **p == orig) {
            *p = patched.clone();
        }
    }
}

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
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    apply_patches(&source, &out, &mut cpp);
    // cpp/core/: our code PhysX itself calls, compiled into the core (the shim links before it).
    let core_own = manifest.join("cpp/core/bvh_broadphase.cpp");
    let core_own_text = std::fs::read_to_string(&core_own).unwrap();
    cpp.push(core_own);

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
    let stamp = out.join("physx-core.stamp");
    let key = format!("{}\n{MODULES:?}\n{extra}\n{BP_PATCH:?}\n{core_own_text}", src.display());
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
