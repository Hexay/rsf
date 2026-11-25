//! `--features check`: type-checks every emitted rsf-server body (out/emit/rsf-server, untracked)
//! against its generated traits, unbound: the emitter's compile gate (`tools/emit-server.sh`).

#[allow(non_snake_case, non_camel_case_types, unused_variables, clippy::all)]
pub mod traits {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-server/traits.rs"));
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
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-server/emitted.rs"));
}
