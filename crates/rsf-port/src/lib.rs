//! `#[port]` on a `/// port: Type.Method` function of rsf-server: each call becomes a function
//! probe (`crate::probe`, docs/net/PROBES.md § Ours) — the parameters that convert to a probe
//! value under their camelCase names, and the return value. Off (no `+rsf.probes`), a call costs
//! one thread-local read.
//!
//! `#[port(this = <Entity>, player = <Entity>, world = <&World>, ent = <Option<u64>>,
//! user = <Option<u64>>, tag = "Type.Method")]`, all optional, expressions over the parameters:
//! `this` = vanilla's `this` (record `ent` = its net id), `player` = its first BasePlayer
//! parameter (`user`; without one, `this` when it is a player — vanilla's rule), `world` = how to
//! reach the world (default `world`); `ent`/`user` set the values directly (`ent = None` for a
//! static or non-networkable `this`; its `Entity` params then never stand in for `ent`). A record without both is `loose` (paired on fn and order
//! only). `tag` overrides the doc line's.
//!
//! `#[hit]`: the coverage bit (`crate::probe::hit`, docs/net/replay/REGRESS.md § Selective gate), the
//! `stack` frame, and a `+rsf.trace` record when armed (params and result as `#[port]`'s plus
//! `Entity` ones, loose; docs/net/PROBES.md § Trace); `#[port]` does all three too. Every non-const `/// port:` fn of rsf-server carries one
//! of the two (`porttags lint`). Both also register the fn's vector invoker (`invoker`), and one
//! per later `/// port:` line (`invoker::alias`).

mod cover;
mod invoker;
mod methods;
mod trace;

/// `#[trace_locals]`: stepdiff's per-statement log (`trace`; docs/oracle/STEPDIFF.md).
#[proc_macro_attribute]
pub fn trace_locals(attr: TokenStream, item: TokenStream) -> TokenStream {
    let f = parse_macro_input!(item as ItemFn);
    let ret = if attr.is_empty() {
        None
    } else {
        match syn::parse::<MetaNameValue>(attr) {
            Ok(MetaNameValue { path, value: Expr::Lit(ExprLit { lit: Lit::Str(s), .. }), .. }) if path.is_ident("ret") => Some(s.value()),
            _ => return Error::new(proc_macro2::Span::call_site(), "expected `ret = \"<vanilla field>\"`").to_compile_error().into(),
        }
    };
    trace::expand(f, ret).into()
}

use invoker::Opt;
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{ToTokens, quote};
use syn::punctuated::Punctuated;
use syn::{Error, Expr, ExprLit, FnArg, ItemFn, Lit, Meta, MetaNameValue, Pat, ReturnType, Token, Type, parse_macro_input};

#[proc_macro_attribute]
pub fn port(attr: TokenStream, item: TokenStream) -> TokenStream {
    let opts = parse_macro_input!(attr with Punctuated::<MetaNameValue, Token![,]>::parse_terminated);
    let f = parse_macro_input!(item as ItemFn);
    expand(opts, f).unwrap_or_else(Error::into_compile_error).into()
}

/// `#[hit]`, `#[hit("Type.Method")]` or `#[hit(tag = "…", vector = …, host = true, recv = Type)]`
/// (`invoker::Opt`; `host`: vanilla's `this` is a component of the current host, `crate::probe::host`;
/// `recv`, `reads`: the method's receiver type and the fields it reaches, set by [`methods`]).
#[proc_macro_attribute]
pub fn hit(attr: TokenStream, item: TokenStream) -> TokenStream {
    let f = parse_macro_input!(item as ItemFn);
    let (mut tag, mut vector, mut host, mut recv, mut reads) = (None, Opt::Auto, false, None, None);
    if let Ok(s) = syn::parse::<syn::LitStr>(attr.clone()) {
        tag = Some(s.value());
    } else if !attr.is_empty() {
        let opts = parse_macro_input!(attr with Punctuated::<MetaNameValue, Token![,]>::parse_terminated);
        for nv in opts {
            let r = match nv.path.get_ident().map(ToString::to_string).as_deref() {
                Some("tag") => lit_str(&nv.value).map(|t| tag = Some(t)),
                Some("vector") => Opt::parse(&nv.value).map(|o| vector = o),
                Some("host") => lit_bool(&nv.value).map(|b| host = b),
                Some("recv") => syn::parse2::<Type>(nv.value.to_token_stream()).map(|t| recv = Some(t)),
                Some("reads") => lit_str(&nv.value).map(|r| reads = Some(r)),
                _ => Err(Error::new_spanned(nv.path, "#[hit]: expected tag, vector, host, recv or reads")),
            };
            if let Err(e) = r {
                return e.into_compile_error().into();
            }
        }
    }
    let Some(tag) = tag.or_else(|| doc_tag(&f)) else {
        return Error::new_spanned(&f.sig.ident, "#[hit]: no `/// port: Type.Method` doc line").into_compile_error().into();
    };
    let f = trace::select(&tag, f);
    let ent = host.then(|| quote! { crate::probe::host() });
    let recv = recv.map(|ty| invoker::Recv { ty, reads });
    let site = Site { loose: true, ent, user: None, prefab: quote! { None }, plain: None, recv };
    let body = wrap(&tag, &f, &site, false, &vector);
    let (attrs, vis, sig) = (&f.attrs, &f.vis, &f.sig);
    quote! { #(#attrs)* #vis #sig #body }.into()
}

/// `#[methods]` on an `impl Type { … }`: its `#[hit]` methods get `recv = Type`, so a `&self` /
/// `&mut self` one has a vector invoker (`Type: FromProbe`, put back via `ToWorld`).
#[proc_macro_attribute]
pub fn methods(_: TokenStream, item: TokenStream) -> TokenStream {
    methods::expand(parse_macro_input!(item as syn::ItemImpl)).into()
}

/// `#[cover]`: the coverage bit alone, for `/// port:` fns outside rsf-server (`cover.rs`).
#[proc_macro_attribute]
pub fn cover(attr: TokenStream, item: TokenStream) -> TokenStream {
    let f = parse_macro_input!(item as ItemFn);
    cover::expand(&attr.into(), &f).unwrap_or_else(Error::into_compile_error).into()
}

/// `#[invoker("Type.Method")]`: the vector invoker alone, no coverage bit, frame or trace, on an
/// rsf-server bench wrapper over a port in another crate (rsf-server `vector::foreign`).
#[proc_macro_attribute]
pub fn invoker(attr: TokenStream, item: TokenStream) -> TokenStream {
    let tag = parse_macro_input!(attr as syn::LitStr).value();
    let f = parse_macro_input!(item as ItemFn);
    let reg = invoker::register(&tag, &f, &Opt::Auto, None);
    let (attrs, vis, sig, block) = (&f.attrs, &f.vis, &f.sig, &f.block);
    quote! { #(#attrs)* #vis #sig { #reg #block } }.into()
}

/// What a `#[port]` knows of the call beyond its params (`#[hit]`: nothing).
struct Site {
    loose: bool,
    ent: Option<Tokens>,
    user: Option<Tokens>,
    prefab: Tokens,
    /// `ent = None`'s world: `Entity` params resolve at entry, so `+rsf.trace` leaves `ent` null.
    plain: Option<Tokens>,
    /// A method's receiver (`#[hit(recv = …, reads = …)]`).
    recv: Option<invoker::Recv>,
}

/// The fn's body inside its coverage bit and frame (`crate::probe::Hit`, registered once per fn),
/// with a `+rsf.trace` record when armed and, for `#[port]`, a probe record.
fn wrap(tag: &str, f: &ItemFn, site: &Site, port: bool, vector: &Opt) -> Tokens {
    let (loose, prefab) = (site.loose, &site.prefab);
    let ent = site.ent.as_ref().map(|e| quote! { __rsf_site.ent = #e; });
    let user = site.user.as_ref().map(|u| quote! { __rsf_site.user = #u; });
    let pushes = pushes(f, site.plain.as_ref());
    let fill = quote! {
        |__rsf_site: &mut crate::probe::Site| {
            #[allow(unused_imports)]
            use crate::probe::{RecArg as _, RecEnt as _, RecHost as _, SkipArg as _, SkipEnt as _, SkipHost as _};
            #ent #user #(#pushes)*
        }
    };
    let opener = if is_part(tag, f) { quote! { open_part } } else { quote! { open } };
    let open = |trace: bool| quote! { crate::probe::#opener(#tag, #trace, #loose, || #prefab, #fill) };
    let (probe, trace) = (port.then(|| open(false)), open(true));
    let mut calls = vec![quote! { __rsf_trace }];
    let probe = probe.map(|p| {
        calls.push(quote! { __rsf_probe });
        quote! { let __rsf_probe = #p; }
    });
    let block = &f.block;
    let invoker = invoker::register(tag, f, vector, site.recv.as_ref());
    let aliases: Vec<Tokens> = match vector {
        Opt::Auto => doc_tags(f).iter().filter(|t| *t != tag).map(|t| invoker::alias(t, f, site.recv.as_ref())).collect(),
        _ => Vec::new(),
    };
    let inlines = doc_inlines(f);
    let env_dep = trace::env_dep();
    let reg = quote! {
        #env_dep
        static __RSF_HIT: crate::probe::Hit = crate::probe::Hit::new(#tag).inlining(&[#(#inlines),*]);
        crate::probe::inventory::submit! { crate::probe::HitRef(&__RSF_HIT) }
        #invoker
        #(#aliases)*
    };
    if f.sig.asyncness.is_some() {
        // a frame would pop on whichever thread resumes it
        return quote! {{ #reg __RSF_HIT.set(); #block }};
    }
    let body = match &f.sig.output {
        ReturnType::Type(_, ty) if f.sig.unsafety.is_none() && recordable(ty) => quote! {
            #[allow(clippy::redundant_closure_call)]
            let __rsf_ret: #ty = (move || -> #ty #block)();
            #(crate::probe::exit(#calls, || {
                #[allow(unused_imports)]
                use crate::probe::{RecArg as _, RecEnt as _, SkipArg as _, SkipEnt as _};
                (&crate::probe::Arg(&__rsf_ret)).probe_arg().or_else(|| (&crate::probe::EntOf(&__rsf_ret)).probe_ent())
            });)*
            __rsf_ret
        },
        _ => quote! { #block },
    };
    quote! {{
        #reg
        let __rsf_frame = __RSF_HIT.enter();
        #probe
        let __rsf_trace = if __RSF_HIT.armed() { #trace } else { None };
        #body
    }}
}

/// One push per parameter that is a plain name: its value, when it converts; a part of a host
/// (`crate::probe::ProbeHost`) sets a missing `ent` to the host's.
fn pushes(f: &ItemFn, plain: Option<&Tokens>) -> Vec<Tokens> {
    let resolve = plain.map(|w| quote! { let v = v.resolved(&*#w); });
    f.sig
        .inputs
        .iter()
        .filter_map(|a| {
            let FnArg::Typed(t) = a else { return None };
            let Pat::Ident(p) = &*t.pat else { return None };
            let (id, name) = (&p.ident, camel(&p.ident.to_string()));
            let resolve = resolve.as_ref().filter(|_| invoker::has_word(&invoker::words(&t.ty), "Entity"));
            (!name.is_empty()).then(|| quote! {
                if let Some(v) = (&crate::probe::Arg(&#id)).probe_arg().or_else(|| (&crate::probe::EntOf(&#id)).probe_ent()) {
                    #resolve
                    __rsf_site.v.push((#name, v));
                }
                if __rsf_site.ent.is_none() && (&crate::probe::HostOf(&#id)).probe_host() {
                    __rsf_site.ent = crate::probe::host();
                }
            })
        })
        .collect()
}

fn expand(opts: Punctuated<MetaNameValue, Token![,]>, f: ItemFn) -> syn::Result<Tokens> {
    let (mut tag, mut ent, mut user, mut this, mut player, mut world) = (None, None, None, None, None, None);
    let mut vector = Opt::Auto;
    for nv in opts {
        let v = Some(nv.value.to_token_stream());
        match nv.path.get_ident().map(ToString::to_string).as_deref() {
            Some("ent") => ent = v,
            Some("user") => user = v,
            Some("this") => this = v,
            Some("player") => player = v,
            Some("world") => world = v,
            Some("tag") => tag = Some(lit_str(&nv.value)?),
            Some("vector") => vector = Opt::parse(&nv.value)?,
            _ => return Err(Error::new_spanned(nv.path, "#[port]: expected this, player, world, ent, user, tag or vector")),
        }
    }
    let w = world.unwrap_or_else(|| quote! { world });
    let prefab = this.as_ref().map_or_else(|| quote! { None }, |t| quote! { crate::probe::prefab(&*#w, #t) });
    let ent = ent.or_else(|| this.as_ref().map(|t| quote! { crate::probe::ent(&*#w, #t) }));
    let user = user.or_else(|| player.or(this).map(|p| quote! { crate::probe::user(&*#w, #p) }));
    if f.sig.constness.is_some() || f.sig.asyncness.is_some() {
        return Err(Error::new_spanned(&f.sig, "#[port] needs a non-const, non-async fn"));
    }
    let tag = match tag.or_else(|| doc_tag(&f)) {
        Some(t) => t,
        None => return Err(Error::new_spanned(&f.sig.ident, "#[port]: no `/// port: Type.Method` doc line")),
    };
    let f = trace::select(&tag, f);
    let plain = ent.as_ref().is_some_and(|e| e.to_string() == "None").then(|| w.clone());
    let site = Site { loose: ent.is_none() || user.is_none(), ent, user, prefab, plain, recv: None };
    let body = wrap(&tag, &f, &site, true, &vector);
    let (attrs, vis, sig) = (&f.attrs, &f.vis, &f.sig);
    Ok(quote! {
        #(#attrs)* #vis #sig {
            crate::probe::inventory::submit! { crate::probe::Port(#tag) }
            #body
        }
    })
}

fn lit_bool(e: &Expr) -> syn::Result<bool> {
    match e {
        Expr::Lit(ExprLit { lit: Lit::Bool(b), .. }) => Ok(b.value),
        _ => Err(Error::new_spanned(e, "#[hit]: expected true or false")),
    }
}

fn lit_str(e: &Expr) -> syn::Result<String> {
    match e {
        Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) => Ok(s.value()),
        _ => Err(Error::new_spanned(e, "#[port]: expected a string")),
    }
}

/// The tag of the first `/// port:` line.
fn doc_tag(f: &ItemFn) -> Option<String> {
    doc_tags(f).into_iter().next()
}

/// The tags of the `/// port:` lines, as rsre's ledger reads them (tools/rsre/PortTags.cs), each once.
fn doc_tags(f: &ItemFn) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for (t, _) in port_lines(f) {
        if !tags.contains(&t) {
            tags.push(t);
        }
    }
    tags
}

/// Whether every `/// port:` line of `tag` is a possessive (`T.M's …`): the fn is a part of that
/// method's body, not a call of it (rsf-server `probe::open_part`).
fn is_part(tag: &str, f: &ItemFn) -> bool {
    let mut own = port_lines(f).into_iter().filter(|(t, _)| t == tag).map(|(_, part)| part).peekable();
    own.peek().is_some() && own.all(|part| part)
}

/// Each `/// port:` line's tag, and whether `'s` follows it.
fn port_lines(f: &ItemFn) -> Vec<(String, bool)> {
    let lines = f.attrs.iter().filter(|a| a.path().is_ident("doc")).filter_map(|a| {
        let Meta::NameValue(nv) = &a.meta else { return None };
        let line = lit_str(&nv.value).ok()?;
        let rest = line.trim_start().strip_prefix("port:")?.trim_start();
        if !rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            return None;
        }
        // `+`: nested types (`CritterAnimalFSM+Trans_NoPlayerConnectionsInRange.EvaluateInternal`)
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+'))).unwrap_or(rest.len());
        Some((rest[..end].trim_end_matches('.').to_owned(), rest[end..].starts_with("'s ")))
    });
    lines.collect()
}

/// The `/// inlines: Type.Method, …` lines: vanilla callees this fn's body does itself
/// (docs/net/replay/CALLDIFF.md § Inlined callees).
fn doc_inlines(f: &ItemFn) -> Vec<String> {
    f.attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .filter_map(|a| {
            let Meta::NameValue(nv) = &a.meta else { return None };
            let line = lit_str(&nv.value).ok()?;
            Some(line.trim_start().strip_prefix("inlines:")?.split(',').map(|t| t.trim().trim_end_matches('.').to_owned()).filter(|t| !t.is_empty()).collect::<Vec<_>>())
        })
        .flatten()
        .collect()
}

/// A Rust parameter name as C# spells it: `deploy_pos` → `deployPos`; `_` alone → empty.
fn camel(s: &str) -> String {
    let mut out = String::new();
    // a raw ident (`r#type`) is vanilla's keyword-named parameter
    for (i, part) in s.trim_start_matches("r#").split('_').filter(|p| !p.is_empty()).enumerate() {
        let mut cs = part.chars();
        if i > 0
            && let Some(c) = cs.next()
        {
            out.extend(c.to_uppercase());
        }
        out.push_str(cs.as_str());
    }
    out
}

/// Whether the return type can annotate the wrapping closure: no references, `impl` or `'_`.
fn recordable(ty: &Type) -> bool {
    let s = ty.to_token_stream().to_string();
    !s.split_whitespace().any(|w| w == "impl" || w == "!" || w.starts_with('&') || w.contains("'_"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_go_camel_case() {
        assert_eq!(super::camel("deploy_pos"), "deployPos");
        assert_eq!(super::camel("_unused_arg"), "unusedArg");
        assert_eq!(super::camel("dt"), "dt");
        assert_eq!(super::camel("_"), "");
    }

    #[test]
    fn the_tag_is_the_first_dotted_token() {
        let f: syn::ItemFn = syn::parse_quote! {
            /// Something first.
            /// port: BallistaGun.TryRotate(Transform,Quaternion) — prose.
            fn f() {}
        };
        assert_eq!(super::doc_tag(&f).as_deref(), Some("BallistaGun.TryRotate"));
        let nested: syn::ItemFn = syn::parse_quote! {
            /// port: Rust.Ai.Gen2.CritterAnimalFSM+Trans_NoPlayerConnectionsInRange.EvaluateInternal
            fn g() {}
        };
        assert_eq!(super::doc_tag(&nested).as_deref(), Some("Rust.Ai.Gen2.CritterAnimalFSM+Trans_NoPlayerConnectionsInRange.EvaluateInternal"));
    }

    #[test]
    fn every_port_line_is_a_tag_once() {
        let f: syn::ItemFn = syn::parse_quote! {
            /// port: Elevator.Load — prose.
            /// port: ElevatorLift.Load
            /// port: Elevator.Load
            fn f() {}
        };
        assert_eq!(super::doc_tags(&f), ["Elevator.Load", "ElevatorLift.Load"]);
    }

    #[test]
    fn a_possessive_port_line_is_a_part() {
        let part: syn::ItemFn = syn::parse_quote! {
            /// port: MagnetCrane.VehicleFixedUpdate's `ResetInertiaTensor`.
            fn f() {}
        };
        assert_eq!(super::doc_tags(&part), ["MagnetCrane.VehicleFixedUpdate"]);
        assert!(super::is_part("MagnetCrane.VehicleFixedUpdate", &part));
        let whole: syn::ItemFn = syn::parse_quote! {
            /// port: MagnetCrane.VehicleFixedUpdate — with BaseVehicle's parts.
            fn g() {}
        };
        assert!(!super::is_part("MagnetCrane.VehicleFixedUpdate", &whole));
    }
}
