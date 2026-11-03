//! libsteam_api.so beside the binary resolves (`$ORIGIN`): built with rsf-client/rsf-server in one
//! invocation, feature unification turns their `steam` on and this binary links it.
fn main() {
    if std::env::var("TARGET").is_ok_and(|t| t.contains("linux")) {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    }
}
