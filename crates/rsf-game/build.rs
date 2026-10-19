//! Delay-loads steam_api64.dll (pulled in by rsf-client's `steam` feature), as rsf-client's own
//! build.rs does for its binary: the viewer must start without it; only `--auth steam` loads it.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("TARGET")
        .unwrap_or_default()
        .contains("windows-msvc")
    {
        println!("cargo:rustc-link-arg=/DELAYLOAD:steam_api64.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
        // LNK4199: the test harness imports nothing from it.
        println!("cargo:rustc-link-arg=/IGNORE:4199");
    }
}
