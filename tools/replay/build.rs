//! libsteam_api.so beside the binary resolves (`$ORIGIN`): built with rsf-client/rsf-server in one
//! invocation, feature unification turns their `steam` on and this binary links it.
//! Also stamps the commit and cargo profile for `replay --build-info` (botfarm's binary archive).
use std::path::PathBuf;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn main() {
    if std::env::var("TARGET").is_ok_and(|t| t.contains("linux")) {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    }
    let commit = git(&["rev-parse", "HEAD"]).unwrap_or_default();
    // Dirty as of this script's run: a later source edit relinks without re-running it (see archive.rs).
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_none_or(|s| !s.is_empty());
    println!("cargo:rustc-env=RSF_GIT_COMMIT={commit}");
    println!("cargo:rustc-env=RSF_GIT_DIRTY={dirty}");
    // OUT_DIR = <target>/<profile>/build/replay-<hash>/out.
    let profile = std::env::var("OUT_DIR")
        .ok()
        .and_then(|d| PathBuf::from(d).ancestors().nth(3).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    println!("cargo:rustc-env=RSF_BUILD_PROFILE={profile}");
    let paths = |a: &[&str]| git(a).map(PathBuf::from);
    if let (Some(dir), Some(common)) = (paths(&["rev-parse", "--absolute-git-dir"]), paths(&["rev-parse", "--path-format=absolute", "--git-common-dir"])) {
        let branch = git(&["symbolic-ref", "-q", "HEAD"]).map(|r| common.join(r));
        // A missing path would re-run this every build.
        for p in [dir.join("HEAD"), dir.join("index"), common.join("packed-refs")].into_iter().chain(branch).filter(|p| p.exists()) {
            println!("cargo:rerun-if-changed={}", p.display());
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
