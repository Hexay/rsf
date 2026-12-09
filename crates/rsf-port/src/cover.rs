//! `#[cover]` on a `/// port:` fn of an engine-free crate (rsf-unity): its tag goes to
//! `rsf_vectors::cover` on the fn's first call, so the selective gate maps a body change to the
//! entries that reached it (docs/net/replay/REGRESS.md § Selective gate). No probe, frame or trace:
//! a per-fn flag keeps every later call to one relaxed load.

use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{Error, ItemFn};

pub fn expand(attr: &Tokens, f: &ItemFn) -> Result<Tokens, Error> {
    if !attr.is_empty() {
        return Err(Error::new_spanned(attr, "#[cover]: takes no arguments"));
    }
    let tag = super::doc_tag(f).ok_or_else(|| Error::new_spanned(&f.sig.ident, "#[cover]: no `/// port: Type.Method` doc line"))?;
    let f = super::trace::select(&tag, f.clone());
    let (attrs, vis, sig, block) = (&f.attrs, &f.vis, &f.sig, &f.block);
    let env_dep = super::trace::env_dep();
    Ok(quote! {
        #(#attrs)* #vis #sig {
            #env_dep
            {
                static HIT: ::std::sync::atomic::AtomicBool = ::std::sync::atomic::AtomicBool::new(false);
                if !HIT.load(::std::sync::atomic::Ordering::Relaxed) {
                    HIT.store(true, ::std::sync::atomic::Ordering::Relaxed);
                    ::rsf_vectors::cover::hit(#tag);
                }
            }
            #block
        }
    })
}
