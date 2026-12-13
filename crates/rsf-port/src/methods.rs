//! `#[methods]`: an impl block's `#[hit]` attributes get `recv = <the impl's type>`.

use proc_macro2::TokenStream as Tokens;
use quote::ToTokens;
use syn::{ImplItem, ItemImpl, LitStr, Meta, parse_quote};

pub fn expand(mut imp: ItemImpl) -> Tokens {
    let ty = imp.self_ty.clone();
    for it in &mut imp.items {
        let ImplItem::Fn(f) = it else { continue };
        for a in f.attrs.iter_mut().filter(|a| a.path().segments.last().is_some_and(|s| s.ident == "hit")) {
            let path = a.path().clone();
            a.meta = match &a.meta {
                Meta::List(l) => match syn::parse2::<LitStr>(l.tokens.clone()) {
                    Ok(t) => parse_quote! { #path(tag = #t, recv = #ty) },
                    Err(_) => {
                        let tokens = &l.tokens;
                        parse_quote! { #path(#tokens, recv = #ty) }
                    }
                },
                _ => parse_quote! { #path(recv = #ty) },
            };
        }
    }
    imp.into_token_stream()
}
