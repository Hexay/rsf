//! The vector invoker of a `/// port:` fn (`crate::vector::Invoker`, research/port-harness-design.md
//! § 2.3): each parameter decoded from the vector's args by its camelCase name (`&mut World` /
//! `&World` = the bench; an `Entity` not among the args = vanilla's `this`), the fn called, its
//! return encoded. Generated when every parameter is the world, `&str`, an owned type or a plain
//! `&T`/`&mut T` (a part of `this`, put back after) without `impl`/`dyn`/`Self`/nested references;
//! a method's `&self`/`&mut self` likewise when `recv` names its type (`#[methods]` on the impl),
//! decoded as `this`. `vector = skip("why")` opts out, `vector = path::f` registers a
//! hand-written `fn(&mut World, &Vector) -> Result<Option<Json>, String>` instead.

use proc_macro2::TokenStream as Tokens;
use quote::{ToTokens, format_ident, quote};
use syn::{Expr, FnArg, ItemFn, Pat, ReturnType, Type};

pub enum Opt {
    Auto,
    Skip,
    Hand(Box<Expr>),
}

impl Opt {
    /// `skip("why")` or a path.
    pub fn parse(e: &Expr) -> syn::Result<Self> {
        match e {
            Expr::Call(c) if c.func.to_token_stream().to_string() == "skip" => Ok(Self::Skip),
            Expr::Path(_) => Ok(Self::Hand(Box::new(e.clone()))),
            _ => Err(syn::Error::new_spanned(e, "vector = skip(\"why\") | path::invoker")),
        }
    }
}

/// A method's receiver type and the fields it reaches (`a,b`), when `#[methods]` could tell.
pub struct Recv {
    pub ty: Type,
    pub reads: Option<String>,
}

/// Why a signature has no invoker, as rsf-vectors `reason` spells it.
fn no_invoker(what: &impl ToTokens, at: &str) -> String {
    format!("no-invoker: {} | {at}", words(what).replace(' ', ""))
}

/// The registration, inside the fn's body (nested items see the module's).
pub fn register(tag: &str, f: &ItemFn, opt: &Opt, recv: Option<&Recv>) -> Tokens {
    let refuse = |why: &str| quote! { crate::probe::inventory::submit! { crate::vector::Refused { tag: #tag, why: #why } } };
    let (item, call, params) = match opt {
        Opt::Skip => return Tokens::new(),
        Opt::Hand(p) => (Tokens::new(), p.to_token_stream(), quote! { None }),
        Opt::Auto => match auto(tag, f, recv) {
            Ok((item, names)) => (item, quote! { __rsf_invoke }, quote! { Some(&[#(#names),*]) }),
            Err(why) => return refuse(&why),
        },
    };
    let name = f.sig.ident.to_string();
    let by_value = recv.is_some() && f.sig.receiver().is_some();
    quote! {
        #item
        crate::probe::inventory::submit! {
            crate::vector::Invoker { tag: #tag, site: concat!(module_path!(), "::", #name), params: #params, by_value: #by_value, call: #call }
        }
    }
}

/// The invoker under a later `/// port:` line of the fn (rsf-server `vector::Alias`): it runs only
/// a tag no port carries as its own; a signature with no invoker registers nothing.
pub fn alias(tag: &str, f: &ItemFn, recv: Option<&Recv>) -> Tokens {
    let Ok((item, names)) = auto(tag, f, recv) else { return Tokens::new() };
    let name = f.sig.ident.to_string();
    let by_value = recv.is_some() && f.sig.receiver().is_some();
    quote! {
        const _: () = {
            #item
            crate::probe::inventory::submit! {
                crate::vector::Alias(crate::vector::Invoker { tag: #tag, site: concat!(module_path!(), "::", #name), params: Some(&[#(#names),*]), by_value: #by_value, call: __rsf_invoke })
            }
        };
    }
}

/// `T` of `Option<&T>`, a shared borrow with no lifetime and no reference inside `T`.
fn opt_ref(ty: &Type) -> Option<&Type> {
    let Type::Path(p) = ty else { return None };
    let seg = p.path.segments.last().filter(|s| s.ident == "Option")?;
    let syn::PathArguments::AngleBracketed(a) = &seg.arguments else { return None };
    let [syn::GenericArgument::Type(Type::Reference(r))] = a.args.iter().collect::<Vec<_>>()[..] else { return None };
    let unsized_ = ["str", "Path", "OsStr", "CStr"].iter().any(|u| words(&r.elem).rsplit("::").next().map(str::trim) == Some(*u));
    let plain = r.mutability.is_none() && r.lifetime.is_none() && !words(&r.elem).contains('&');
    (plain && !unsized_ && !matches!(&*r.elem, Type::Slice(_) | Type::TraitObject(_))).then_some(&*r.elem)
}

pub(crate) fn words(t: &impl ToTokens) -> String {
    t.to_token_stream().to_string()
}

pub(crate) fn has_word(s: &str, w: &str) -> bool {
    s.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|x| x == w)
}

/// The invoker item and the args it decodes (by camelCase name, else vanilla's name in that
/// position: rsf-server `vector::arg_names`), for overload choice.
fn auto(tag: &str, f: &ItemFn, recv: Option<&Recv>) -> Result<(Tokens, Vec<String>), String> {
    let sig = &f.sig;
    if sig.asyncness.is_some() || sig.constness.is_some() || sig.unsafety.is_some() || !sig.generics.params.is_empty() || sig.variadic.is_some() {
        return Err("no-invoker: generic, const, async or unsafe fn".into());
    }
    let out = match &sig.output {
        ReturnType::Default => None,
        ReturnType::Type(_, t) => Some(&**t),
    };
    if let Some(t) = out.filter(|t| has_word(&words(t), "Self") || matches!(t, Type::Never(_))) {
        return Err(no_invoker(t, "return"));
    }
    let (mut this, mut decs, mut args, mut puts, mut names) = (Tokens::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, a) in sig.inputs.iter().enumerate() {
        if let FnArg::Receiver(r) = a {
            let Some(Recv { ty: recv, reads }) = recv else { return Err("no-invoker: self | no #[methods] on the impl".into()) };
            // a borrow of the receiver can't outlive the put after the call
            if r.reference.is_none() || r.colon_token.is_some() || out.is_some_and(|t| words(t).contains('&')) {
                return Err(no_invoker(recv, "self taken or lent out"));
            }
            let reads = reads.as_ref().map(|r| {
                let r = r.split(',').filter(|f| !f.is_empty());
                quote! { __cx.reads = Some(&[#(#r),*]); }
            });
            this = quote! {
                #reads
                let mut __this = (&crate::vector::Dec::<#recv>::new()).dec(&mut __cx, "this")?;
            };
            if r.mutability.is_some() {
                args.push(quote! { &mut __this });
                puts.push(quote! { (&crate::vector::Dec::<#recv>::new()).put(&mut *__w, __v, __this)?; });
            } else {
                args.push(quote! { &__this });
            }
            continue;
        }
        let FnArg::Typed(t) = a else { continue };
        let refused = |at: &str| Err(no_invoker(&t.ty, &format!("param {at}")));
        let Pat::Ident(p) = &*t.pat else { return refused("by pattern") };
        let (name, var) = (super::camel(&p.ident.to_string()), format_ident!("__a{i}"));
        let s = words(&t.ty);
        if ["Self", "impl", "dyn"].iter().any(|w| has_word(&s, w)) {
            return refused(&name);
        }
        match &*t.ty {
            Type::Reference(r) if words(&r.elem).rsplit("::").next().map(str::trim) == Some("World") => {
                args.push(if r.mutability.is_some() { quote! { &mut *__w } } else { quote! { &*__w } });
            }
            Type::Reference(r) if words(&r.elem) == "str" && r.lifetime.is_none() && !name.is_empty() => {
                decs.push(quote! { let #var = (&crate::vector::Dec::<String>::new()).dec(&mut __cx, #name)?; });
                args.push(quote! { #var.as_str() });
            }
            // a part of `this` (`&mut PatrolHeli`, `&mut Gun`) or a borrowed value: decoded owned,
            // lent to the call, a `&mut` one put back after (`vector::ToWorld`)
            // unsized std types can't decode owned (a `dyn` alias needs `vector = skip`)
            Type::Reference(r) if ["Path", "OsStr", "CStr"].iter().any(|u| words(&r.elem).rsplit("::").next().map(str::trim) == Some(*u)) => return refused(&name),
            Type::Reference(r) if r.lifetime.is_none() && !words(&r.elem).contains('&') && !matches!(&*r.elem, Type::Slice(_)) && !name.is_empty() => {
                let elem = &r.elem;
                decs.push(quote! { let mut #var = (&crate::vector::Dec::<#elem>::new()).dec(&mut __cx, #name)?; });
                if r.mutability.is_some() {
                    args.push(quote! { &mut #var });
                    puts.push(quote! { (&crate::vector::Dec::<#elem>::new()).put(&mut *__w, __v, #var)?; });
                } else {
                    args.push(quote! { &#var });
                }
            }
            // `Option<&T>` (a singleton that may be missing: `Option<&Climate>`): decoded as `Option<T>`, lent `as_ref`
            ty if !name.is_empty() && opt_ref(ty).is_some() => {
                let elem = opt_ref(ty);
                decs.push(quote! { let #var = (&crate::vector::Dec::<Option<#elem>>::new()).dec(&mut __cx, #name)?; });
                args.push(quote! { #var.as_ref() });
            }
            ty if !s.contains('&') && !name.is_empty() => {
                decs.push(quote! { let #var = (&crate::vector::Dec::<#ty>::new()).dec(&mut __cx, #name)?; });
                args.push(quote! { #var });
            }
            _ => return refused(&name),
        }
        if decs.len() > names.len() {
            names.push(name);
        }
    }
    // `self::`: a parameter may share the fn's name (`fn motd(motd: &str)`).
    let ident = &sig.ident;
    let ident = match recv {
        Some(Recv { ty, .. }) if !this.is_empty() => quote! { <#ty>::#ident },
        _ => quote! { self::#ident },
    };
    let call = if out.is_some_and(super::recordable) {
        quote! {
            let __r = #ident(#(#args),*);
            #(#puts)*
            Ok(crate::vector::ret_json(&*__w, (&crate::probe::Arg(&__r)).probe_arg().or_else(|| (&crate::probe::EntOf(&__r)).probe_ent())))
        }
    } else {
        quote! {
            let _ = #ident(#(#args),*);
            #(#puts)*
            Ok(None)
        }
    };
    let item = quote! {
        #[allow(unused_mut, unused_variables, clippy::let_unit_value, clippy::unit_arg)]
        fn __rsf_invoke(__w: &mut crate::vector::World, __v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
            #[allow(unused_imports)]
            use crate::vector::{DecArg as _, DecSkip as _, PutArg as _, PutSkip as _};
            #[allow(unused_imports)]
            use crate::probe::{RecArg as _, RecEnt as _, SkipArg as _, SkipEnt as _};
            let mut __cx = crate::vector::Cx::new(&*__w, __v).named(#tag, &[#(#names),*]);
            #this
            #(#decs)*
            #call
        }
    };
    Ok((item, names))
}
