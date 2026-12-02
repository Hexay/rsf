//! Delay-loads steam_api64.dll so the binary starts without it (`+rsf.auth dev` and the tests
//! never need it) and `SteamAuth` can report a missing DLL instead of the loader killing the process.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // tools/rustc-wrap.sh reads it; this makes cargo rebuild the crate when it flips
    println!("cargo:rerun-if-env-changed=RSF_LTO");
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows-msvc") && std::env::var_os("CARGO_FEATURE_STEAM").is_some() {
        println!("cargo:rustc-link-arg=/DELAYLOAD:steam_api64.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
        // LNK4199: targets that never call Steam (the test harnesses) import nothing from it.
        println!("cargo:rustc-link-arg=/IGNORE:4199");
    }
    // ELF has no delay-load: libsteam_api.so must sit beside the binary (cargo run/test set the path).
    if target.contains("linux") && std::env::var_os("CARGO_FEATURE_STEAM").is_some() {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    }
}
