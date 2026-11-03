//! See tools/replay/build.rs.
fn main() {
    if std::env::var("TARGET").is_ok_and(|t| t.contains("linux")) {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    }
}
