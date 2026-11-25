//! `rsre emit` pilot (research/emit/PILOT.md): vanilla bodies generated from IL into out/emit/rsf-io
//! (untracked until the user approves committing generated code), bound to [`crate::graph::Io`] in
//! [`bind`]. `cargo test -p rsf-io --features emit --test emit_vectors` compares them with the hand ports.
//! Regenerate: `task rsre -- emit 26139947 --crate rsf-io --bind crates/rsf-io/src/emit --bind-type 'crate::emit::bind::IoCx<'"'"'_>'`.

#[allow(non_snake_case, non_camel_case_types, unused_variables, clippy::all)]
pub mod traits {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-io/traits.rs"));
}

#[allow(
    non_snake_case,
    unused_mut,
    unused_variables,
    unused_labels,
    unused_assignments,
    unreachable_code,
    unused_parens,
    unused_braces,
    clippy::all
)]
pub mod emitted {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-io/emitted.rs"));
}

#[allow(non_camel_case_types)]
mod defaults {
    use super::traits::*;
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-io/defaults.rs"));
}

pub mod bind;
pub mod harness;
