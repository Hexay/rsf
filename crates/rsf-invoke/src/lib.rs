//! The vector bench of the engine-free crates (docs/net/PROBES.md § Vectors): every `/// port:` fn of
//! them has a row in [`invokers`], an invoker or the reason it has none. Nothing per fn is written
//! by hand; tools/invokers generates the rows from the crates' sources.

mod dec;
mod port;
mod run;

pub use port::InvokePort;
pub use run::Invoker;

macro_rules! tables {
    ($($m:ident $f:literal),*) => {
        $(#[allow(clippy::all, clippy::clone_on_copy, unused_mut, unused_variables, unreachable_patterns)]
        mod $m {
            include!(concat!(env!("OUT_DIR"), "/", $f, ".rs"));
        })*

        /// Every engine-free port's row.
        pub fn invokers() -> impl Iterator<Item = &'static Invoker> {
            [$($m::INVOKERS),*].into_iter().flatten()
        }
    };
}

tables!(ai "rsf-ai", vehicle "rsf-vehicle", npc "rsf-npc", io "rsf-io", nav "rsf-nav", deploy "rsf-deploy", farm "rsf-farm");
